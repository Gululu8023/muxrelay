//! Prompt 审查的候选、会话锁；请求评分仍使用现有根请求账本。

use async_trait::async_trait;
use gateway_admin::{
    model::{AdminError, MutationContext, audit::MutationAuditOperation},
    ports::prompt_guard::*,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgPool, Row, types::Json};

mod disposition;

type RuleStatsCache = std::collections::BTreeMap<Option<String>, (std::time::Instant, Value)>;

#[derive(Clone)]
pub struct PgPromptGuardStore {
    pool: PgPool,
    profiles: std::sync::Arc<
        tokio::sync::Mutex<std::collections::BTreeMap<Option<String>, ProfileSnapshot>>,
    >,
    rule_stats: std::sync::Arc<tokio::sync::Mutex<RuleStatsCache>>,
}

struct ProfileSnapshot {
    stored_at: std::time::Instant,
    observed_at: chrono::DateTime<chrono::Utc>,
    items: Vec<Value>,
}

impl PgPromptGuardStore {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            profiles: Default::default(),
            rule_stats: Default::default(),
        }
    }
}

async fn audit(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    context: &MutationContext,
    operation: MutationAuditOperation,
    id: i64,
    fields: Vec<String>,
    before: serde_json::Map<String, Value>,
) -> Result<(), AdminError> {
    let after = safe_candidate_snapshot(tx, operation.classification().1, id).await?;
    let mut event =
        super::admin_security_audit::mutation_audit(context, operation, &id.to_string(), fields);
    event.set_safe_diff(before, after);
    super::append_admin_audit_event_in_transaction(tx, event, None)
        .await
        .map_err(|error| AdminError::unavailable("审查操作审计写入失败").with_source(error))
}

async fn safe_candidate_snapshot(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    entity: &str,
    id: i64,
) -> Result<serde_json::Map<String, Value>, AdminError> {
    super::admin_security_audit::safe_snapshot(tx, entity, &id.to_string())
        .await
        .map_err(|error| AdminError::unavailable("guard.audit_unavailable").with_source(error))
}

fn unavailable(error: sqlx::Error) -> AdminError {
    if error
        .as_database_error()
        .is_some_and(|e| e.is_unique_violation())
    {
        return AdminError::conflict("规则标识已存在，请刷新后重试");
    }
    AdminError::unavailable("Prompt 审查存储不可用").with_source(error)
}

#[derive(sqlx::FromRow, Deserialize)]
struct CandidateRow {
    id: i64,
    revision: i64,
    status: String,
    source: String,
    protocol: String,
    evidence_count: i64,
    evidence: Option<String>,
    evidence_blocks: Option<Json<Vec<String>>>,
    evidence_quality: String,
    rule_json: Option<Value>,
    rationale: String,
    last_seen_at: chrono::DateTime<chrono::Utc>,
}
impl CandidateRow {
    fn into_model(self) -> Result<RuleCandidate, AdminError> {
        let blocks = self.evidence_blocks.map(|Json(blocks)| blocks);
        Ok(RuleCandidate {
            id: self.id,
            revision: self.revision,
            status: self.status,
            source: self.source,
            protocol: self.protocol,
            evidence_count: self.evidence_count,
            evidence: blocks
                .as_ref()
                .map(|blocks| blocks.join("\n"))
                .or(self.evidence),
            evidence_blocks: blocks,
            evidence_quality: self.evidence_quality,
            rule: self
                .rule_json
                .map(serde_json::from_value)
                .transpose()
                .map_err(|_| AdminError::internal("候选规则格式无效"))?,
            rationale: self.rationale,
            last_seen_at: self.last_seen_at,
        })
    }
}

async fn candidate_edit_conflict(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: i64,
    revision: i64,
    allowed: &[&str],
    message: &'static str,
) -> AdminError {
    // 写前审计快照已锁住候选行。只在写入未命中时核实版本，状态不符或记录消失不能重提。
    let current = sqlx::query_scalar::<_, i64>(
        "select revision from prompt_guard_candidates where id=$1 and status=any($2)",
    )
    .bind(id)
    .bind(allowed)
    .fetch_optional(&mut **tx)
    .await;
    match current {
        Ok(Some(current)) if revision > 0 && revision < current => {
            AdminError::stale_revision(message)
        }
        Ok(_) => AdminError::conflict(message),
        Err(error) => unavailable(error),
    }
}

async fn save_candidate_in_transaction(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    context: &MutationContext,
    update: CandidateUpdate,
) -> Result<RuleCandidate, AdminError> {
    let before = safe_candidate_snapshot(tx, "prompt_guard_candidate", update.id).await?;
    let rule =
        Json(serde_json::to_value(&update.rule).map_err(|_| AdminError::invalid("规则无效"))?);
    let row = if update.id == 0 {
        // 手工规则和学习规则都先进入待审核区，不直接改运行规则。
        sqlx::query_as::<_, CandidateRow>("insert into prompt_guard_candidates(fingerprint, source, protocol, evidence_quality, rule_json, rationale) values('manual:' || $1,'manual','', 'manual',$2,$3) returning *")
            .bind(&update.rule.id).bind(rule).bind(&update.rationale).fetch_one(&mut **tx).await.map_err(unavailable)?
    } else {
        const EDITABLE: &[&str] = &["pending", "disabled"];
        let Some(row) = sqlx::query_as::<_, CandidateRow>("update prompt_guard_candidates set rule_json=$1, rationale=$2, revision=revision+1 where id=$3 and revision=$4 and status=any($5) returning *")
            .bind(rule).bind(&update.rationale).bind(update.id).bind(update.revision).bind(EDITABLE)
            .fetch_optional(&mut **tx).await.map_err(unavailable)?
        else {
            return Err(candidate_edit_conflict(
                tx,
                update.id,
                update.revision,
                EDITABLE,
                "候选已更新或正在生效，请刷新后重试",
            )
            .await);
        };
        row
    };
    audit(
        tx,
        context,
        MutationAuditOperation::PromptGuardRuleSave,
        row.id,
        vec!["rule".into(), "rationale".into()],
        before,
    )
    .await?;
    row.into_model()
}

async fn transition_in_transaction(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    context: &MutationContext,
    action: CandidateAction,
    editing_metadata: bool,
) -> Result<RuleCandidate, AdminError> {
    let (target, allowed): (&str, &[&str]) = match action.action.as_str() {
        "publish" => ("published", &["pending", "disabled"]),
        "dismiss" => ("dismissed", &["pending"]),
        "disable" => ("disabled", &["published"]),
        "reopen" => ("pending", &["dismissed"]),
        _ => return Err(AdminError::invalid("候选操作无效")),
    };
    // 所有发布/停用先锁规则代次，跨进程保持规则内容与代次一致。
    sqlx::query("select revision from prompt_guard_rule_revision where id=1 for update")
        .execute(&mut **tx)
        .await
        .map_err(unavailable)?;
    if target == "published" {
        let count: i64 = sqlx::query_scalar(
            "select count(*) from prompt_guard_candidates where status='published'",
        )
        .fetch_one(&mut **tx)
        .await
        .map_err(unavailable)?;
        if count >= 256 {
            return Err(AdminError::invalid("生效自定义规则最多 256 条"));
        }
    }
    let before = safe_candidate_snapshot(tx, "prompt_guard_candidate", action.id).await?;
    let Some(row) = sqlx::query_as::<_, CandidateRow>("update prompt_guard_candidates set status=$1, revision=revision+1 where id=$2 and revision=$3 and status=any($4) and ($1 <> 'published' or rule_json is not null) returning *")
        .bind(target).bind(action.id).bind(action.revision).bind(allowed).fetch_optional(&mut **tx).await.map_err(unavailable)?
    else {
        const MESSAGE: &str = "候选状态或版本已变化，证据记录须先形成规则草稿";
        // 仅编辑已发布规则的首步使用外部草稿版本，独立的状态操作始终交给管理员确认。
        if editing_metadata {
            return Err(candidate_edit_conflict(tx, action.id, action.revision, allowed, MESSAGE).await);
        }
        return Err(AdminError::conflict(MESSAGE));
    };
    if matches!(target, "published" | "disabled") {
        sqlx::query("update prompt_guard_rule_revision set revision=revision+1 where id=1")
            .execute(&mut **tx)
            .await
            .map_err(unavailable)?;
    }
    audit(
        tx,
        context,
        MutationAuditOperation::PromptGuardRuleTransition,
        row.id,
        vec![format!("status:{target}")],
        before,
    )
    .await?;
    row.into_model()
}

#[async_trait]
impl PromptGuardStore for PgPromptGuardStore {
    async fn dispose(
        &self,
        context: &MutationContext,
        input: GuardDisposition,
    ) -> Result<(), AdminError> {
        self.dispose_records(context, input).await
    }
    async fn disposition_history(&self, request_id: &str) -> Result<Value, AdminError> {
        self.record_history(request_id).await
    }
    async fn rules(&self) -> Result<RuleSnapshot, AdminError> {
        let (revision, Json(rules)) = sqlx::query_as::<_, (i64, Json<Vec<GuardRule>>)>(
            "select revision, coalesce((select jsonb_agg(rule_json order by id) from prompt_guard_candidates where status = 'published'), '[]'::jsonb) from prompt_guard_rule_revision where id = 1")
            .fetch_one(&self.pool).await.map_err(unavailable)?;
        Ok(RuleSnapshot { revision, rules })
    }

    async fn is_locked(
        &self,
        key: &str,
        protocol: &str,
        scopes: &[String],
    ) -> Result<bool, AdminError> {
        sqlx::query_scalar("select exists(select 1 from prompt_guard_locks where client_key_id = $1 and protocol = $2 and scope = any($3) and expires_at > now())")
            .bind(key).bind(protocol).bind(scopes).fetch_one(&self.pool).await.map_err(unavailable)
    }

    async fn record_incident(
        &self,
        incident: GuardIncident,
        lock_hours: Option<u32>,
    ) -> Result<(), AdminError> {
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        sqlx::query(
            "select pg_advisory_xact_lock(hashtextextended('prompt-guard:' || $1 || ':' || $2, 0))",
        )
        .bind(&incident.client_key_id)
        .bind(&incident.protocol)
        .execute(&mut *tx)
        .await
        .map_err(unavailable)?;
        if incident.code == "conversation_locked" {
            // 只关联已有事件，重试不会重新写锁、延长有效期或增加学习证据。
            sqlx::query("insert into prompt_guard_incidents(request_id, client_key_id, protocol, model, code, parent_request_id)
                select $1,$2,$3,$4,$5,request_id from prompt_guard_locks
                where client_key_id=$2 and protocol=$3 and scope=any($6) and expires_at>now() and request_id<>$1
                order by expires_at desc, id desc limit 1 on conflict(request_id) do nothing")
                .bind(&incident.request_id).bind(&incident.client_key_id).bind(&incident.protocol).bind(&incident.model)
                .bind(&incident.code).bind(&incident.lock_scopes).execute(&mut *tx).await.map_err(unavailable)?;
            return tx.commit().await.map_err(unavailable);
        }
        let inserted = sqlx::query("insert into prompt_guard_incidents(request_id, client_key_id, protocol, model, code) values($1,$2,$3,$4,$5) on conflict(request_id) do nothing")
            .bind(&incident.request_id).bind(&incident.client_key_id).bind(&incident.protocol).bind(&incident.model).bind(&incident.code)
            .execute(&mut *tx).await.map_err(unavailable)?.rows_affected() != 0;
        // 同一根请求的重复终态不能增加证据数，也不能延长已经人工解除的锁。
        if inserted {
            if incident.learning_enabled {
                let id: i64 = sqlx::query_scalar("insert into prompt_guard_candidates(fingerprint, source, protocol, evidence_count, evidence_blocks, evidence_quality) values($1,$5,$2,1,$3,$4)
                    on conflict(fingerprint) do update set evidence_count = prompt_guard_candidates.evidence_count + 1, last_seen_at = now(),
                        evidence_blocks = coalesce(prompt_guard_candidates.evidence_blocks, excluded.evidence_blocks),
                        evidence_quality = case when prompt_guard_candidates.evidence_blocks is null and prompt_guard_candidates.evidence is null then excluded.evidence_quality else prompt_guard_candidates.evidence_quality end,
                        revision = prompt_guard_candidates.revision + case when prompt_guard_candidates.evidence_blocks is null and excluded.evidence_blocks is not null then 1 else 0 end returning id")
                    .bind(&incident.fingerprint).bind(&incident.protocol).bind(incident.evidence.as_ref().map(Json)).bind(&incident.evidence_quality)
                    .bind(format!("upstream_{}", incident.code))
                    .fetch_one(&mut *tx).await.map_err(unavailable)?;
                sqlx::query(
                    "update prompt_guard_incidents set candidate_id = $1 where request_id = $2",
                )
                .bind(id)
                .bind(&incident.request_id)
                .execute(&mut *tx)
                .await
                .map_err(unavailable)?;
            }
            if let Some(hours) = lock_hours {
                let session = incident
                    .lock_scopes
                    .iter()
                    .any(|scope| scope.starts_with("session:"));
                let prompt = incident
                    .lock_scopes
                    .iter()
                    .any(|scope| scope.starts_with("prompt:"));
                let scope = if session && prompt {
                    "session_and_prompt"
                } else if session {
                    "session"
                } else {
                    "prompt"
                };
                sqlx::query("update prompt_guard_incidents set lock_scope=$2 where request_id=$1")
                    .bind(&incident.request_id)
                    .bind(scope)
                    .execute(&mut *tx)
                    .await
                    .map_err(unavailable)?;
                for scope in &incident.lock_scopes {
                    sqlx::query("insert into prompt_guard_locks(client_key_id, protocol, scope, request_id, expires_at) values($1,$2,$3,$4,now() + $5 * interval '1 hour')
                        on conflict(client_key_id, protocol, scope) do update set request_id = excluded.request_id, revision = prompt_guard_locks.revision + 1, expires_at = greatest(prompt_guard_locks.expires_at, excluded.expires_at)")
                        .bind(&incident.client_key_id).bind(&incident.protocol).bind(scope).bind(&incident.request_id).bind(i64::from(hours))
                        .execute(&mut *tx).await.map_err(unavailable)?;
                }
                // 重放锁可能延续更长的旧期限，事件展示使用实际写入后的截止时间。
                sqlx::query("update prompt_guard_incidents set lock_expires_at=(select max(expires_at) from prompt_guard_locks where request_id=$1 and client_key_id=$2 and protocol=$3) where request_id=$1")
                    .bind(&incident.request_id).bind(&incident.client_key_id).bind(&incident.protocol)
                    .execute(&mut *tx).await.map_err(unavailable)?;
            }
        }
        tx.commit().await.map_err(unavailable)
    }

    async fn candidates(&self, query: GuardListQuery) -> Result<CandidatePage, AdminError> {
        query.validate()?;
        let row = sqlx::query("with filtered as materialized (select id, revision, status, source, protocol, evidence_count as \"evidenceCount\", evidence_quality as \"evidenceQuality\", left(rationale, 512) as \"rationalePreview\", last_seen_at as \"lastSeenAt\", case when rule_json is not null then jsonb_build_object('id', rule_json->>'id', 'name', coalesce(rule_json->>'name', ''), 'category', rule_json->>'category', 'weight', rule_json->'weight') end as rule from prompt_guard_candidates where ($1::text is null or protocol = $1) and ($2::text is null or status = $2) and ($5::text is null or rule_json->>'id' = $5)),
            page as (select * from filtered order by \"lastSeenAt\" desc, id desc limit $3 offset $4)
            select (select count(*) from filtered) as total, coalesce((select jsonb_agg(to_jsonb(page) order by \"lastSeenAt\" desc, id desc) from page), '[]'::jsonb) as items")
            .bind(&query.protocol).bind(&query.status).bind(i64::from(query.page_size)).bind(i64::from(query.page - 1) * i64::from(query.page_size)).bind(&query.rule_id)
            .fetch_one(&self.pool).await.map_err(unavailable)?;
        let rows: Vec<CandidateSummary> =
            serde_json::from_value(row.try_get("items").map_err(unavailable)?)
                .map_err(|_| AdminError::internal("候选记录格式无效"))?;
        Ok(CandidatePage {
            items: rows,
            total: row.try_get("total").map_err(unavailable)?,
            page: query.page,
            page_size: query.page_size,
        })
    }

    async fn candidate(&self, id: i64) -> Result<RuleCandidate, AdminError> {
        sqlx::query_as::<_, CandidateRow>("select * from prompt_guard_candidates where id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(unavailable)?
            .ok_or_else(|| AdminError::not_found("候选不存在"))?
            .into_model()
    }

    async fn save_candidate(
        &self,
        context: &MutationContext,
        update: CandidateUpdate,
    ) -> Result<RuleCandidate, AdminError> {
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let candidate = save_candidate_in_transaction(&mut tx, context, update).await?;
        tx.commit().await.map_err(unavailable)?;
        Ok(candidate)
    }

    async fn transition(
        &self,
        context: &MutationContext,
        action: CandidateAction,
    ) -> Result<RuleCandidate, AdminError> {
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let candidate = transition_in_transaction(&mut tx, context, action, false).await?;
        tx.commit().await.map_err(unavailable)?;
        Ok(candidate)
    }

    async fn update_published_metadata(
        &self,
        context: &MutationContext,
        update: CandidateMetadataUpdate,
    ) -> Result<RuleCandidate, AdminError> {
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        // 三步共用事务及规则代次锁；版本冲突、重新发布或审计失败都整体回滚。
        let disabled = transition_in_transaction(
            &mut tx,
            context,
            CandidateAction {
                id: update.id,
                revision: update.revision,
                action: "disable".into(),
            },
            true,
        )
        .await?;
        let mut rule = disabled
            .rule
            .ok_or_else(|| AdminError::internal("已发布候选缺少规则"))?;
        // 只替换展示信息，匹配内容与原有 rationale 保持发布时的事实。
        rule.name = update.name;
        rule.summary = update.summary;
        let saved = save_candidate_in_transaction(
            &mut tx,
            context,
            CandidateUpdate {
                id: disabled.id,
                revision: disabled.revision,
                rule,
                rationale: disabled.rationale,
            },
        )
        .await?;
        let published = transition_in_transaction(
            &mut tx,
            context,
            CandidateAction {
                id: saved.id,
                revision: saved.revision,
                action: "publish".into(),
            },
            false,
        )
        .await?;
        tx.commit().await.map_err(unavailable)?;
        Ok(published)
    }

    async fn profiles(&self, query: GuardListQuery) -> Result<Value, AdminError> {
        query.validate()?;
        // 只汇总根请求事实，不因历史/工具文本命中给密钥记违规，也不自动封禁密钥。
        // 规则拦截与限制拦截分开计数：后续请求被既有限制拦下不是新的违规；模型拒答不证明违反上游策略，单独计数。
        let (mut items, total, observed_at) = {
            // 协议校验把缓存限制为三个目录；同一快照复用完整 30 日聚合，翻页不重扫请求事实。
            // 锁覆盖首轮查询，避免多个分页请求同时重建；会话锁仍由独立实时查询读取。
            let mut cache = self.profiles.lock().await;
            if cache.get(&query.protocol).is_none_or(|snapshot| {
                snapshot.stored_at.elapsed() >= std::time::Duration::from_secs(60)
            }) {
                let observed_at = chrono::Utc::now();
                let row = sqlx::query("with profiles as (
                    select client_api_key_ref as key, protocol, count(*)::bigint as requests,
                        count(*) filter(where prompt_guard_action='block' and prompt_guard_summary->>'reasonCode' is distinct from 'prompt_guard_conversation_locked')::bigint as rule_blocked,
                        count(*) filter(where prompt_guard_action='block' and prompt_guard_summary->>'reasonCode'='prompt_guard_conversation_locked')::bigint as restriction_blocked,
                        count(*) filter(where prompt_guard_action='warn')::bigint as warned,
                        count(*) filter(where prompt_guard_summary->'upstreamPolicy'->>'code' in ('cyber_policy', 'content_policy_violation'))::bigint as policy_rejections,
                        count(*) filter(where prompt_guard_summary->'upstreamPolicy'->>'code'='refusal')::bigint as refusals,
                        max(prompt_guard_decision_score)::bigint as maximum_score,
                        max(started_at) filter(where prompt_guard_action in ('block', 'warn') or prompt_guard_summary->'upstreamPolicy'->>'code' is not null) as last_triggered_at
                    from model_request_observations where started_at >= $2::timestamptz - interval '30 days' and started_at < $2
                        and outcome <> 'running' and prompt_guard_action <> 'disabled'
                        and ($1::text is null or protocol=$1) group by client_api_key_ref, protocol)
                    select coalesce(jsonb_agg(to_jsonb(profiles) order by policy_rejections desc, rule_blocked desc, last_triggered_at desc nulls last, key, protocol), '[]'::jsonb) as items from profiles")
                    .bind(&query.protocol).bind(observed_at).fetch_one(&self.pool).await.map_err(unavailable)?;
                let items =
                    serde_json::from_value(row.try_get::<Value, _>("items").map_err(unavailable)?)
                        .map_err(|_| AdminError::internal("画像聚合格式无效"))?;
                cache.insert(
                    query.protocol.clone(),
                    ProfileSnapshot {
                        stored_at: std::time::Instant::now(),
                        observed_at,
                        items,
                    },
                );
            }
            let snapshot = cache.get(&query.protocol).expect("loaded profile snapshot");
            let items = snapshot
                .items
                .iter()
                .skip((query.page as usize - 1) * usize::from(query.page_size))
                .take(usize::from(query.page_size))
                .cloned()
                .collect::<Vec<_>>();
            (items, snapshot.items.len(), snapshot.observed_at)
        };
        // 名称仅对当前页查询，不缓存可编辑名称；Key 删除后仍保留历史计数和原始引用。
        let keys: Vec<_> = items
            .iter()
            .filter_map(|item| item["key"].as_str().map(str::to_owned))
            .collect();
        let names = sqlx::query("select id, name from client_api_keys where id = any($1)")
            .bind(&keys)
            .fetch_all(&self.pool)
            .await
            .map_err(unavailable)?
            .into_iter()
            .map(|row| {
                Ok((
                    row.try_get::<String, _>("id").map_err(unavailable)?,
                    row.try_get::<String, _>("name").map_err(unavailable)?,
                ))
            })
            .collect::<Result<std::collections::BTreeMap<_, _>, AdminError>>()?;
        for item in &mut items {
            item["client_key_name"] = item["key"]
                .as_str()
                .and_then(|key| names.get(key))
                .map_or(Value::Null, |name| json!(name));
        }
        Ok(
            json!({"items": items, "total": total, "page": query.page, "pageSize": query.page_size, "windowDays": 30, "observedAt": observed_at}),
        )
    }

    async fn rule_stats(&self, query: GuardRuleStatsQuery) -> Result<Value, AdminError> {
        query.validate()?;
        // 与画像相同，按协议缓存 60 秒，规则页翻页和筛选不重复展开命中数组。
        // 每个请求对同一规则只计一次；拦截指最终处置为 block，观察指观察模式下拟告警或拟拦截。
        let mut cache = self.rule_stats.lock().await;
        if let Some((stored_at, body)) = cache.get(&query.protocol)
            && stored_at.elapsed() < std::time::Duration::from_secs(60)
        {
            return Ok(body.clone());
        }
        let observed_at = chrono::Utc::now();
        let row = sqlx::query("select coalesce(jsonb_agg(jsonb_build_object('ruleId', rule_id, 'hits', hits, 'blocked', blocked, 'observed', observed) order by hits desc, rule_id), '[]'::jsonb) as items from (
                select hit->>'ruleId' as rule_id, count(distinct o.id)::bigint as hits,
                    count(distinct o.id) filter(where o.prompt_guard_action='block')::bigint as blocked,
                    count(distinct o.id) filter(where o.prompt_guard_mode='observe' and o.prompt_guard_summary->>'wouldAction' in ('warn', 'block'))::bigint as observed
                from model_request_observations o cross join lateral jsonb_array_elements(o.prompt_guard_summary->'hits') hit
                where o.started_at >= $2::timestamptz - interval '24 hours' and o.started_at < $2
                    and o.outcome <> 'running' and o.prompt_guard_summary is not null and o.prompt_guard_action <> 'disabled'
                    and ($1::text is null or o.protocol=$1)
                group by 1) stats")
            .bind(&query.protocol)
            .bind(observed_at)
            .fetch_one(&self.pool)
            .await
            .map_err(unavailable)?;
        let body = json!({"items": row.try_get::<Value, _>("items").map_err(unavailable)?, "windowHours": 24, "observedAt": observed_at});
        cache.insert(
            query.protocol.clone(),
            (std::time::Instant::now(), body.clone()),
        );
        Ok(body)
    }

    async fn locks(&self, query: GuardListQuery) -> Result<Value, AdminError> {
        query.validate()?;
        // 一次拒绝的会话锁和指纹锁合并为一行；总数和分页使用同一快照，解除仍覆盖整次事件。
        let row = sqlx::query("with incidents as materialized (
                select distinct on (l.client_key_id, l.protocol, l.request_id) l.id, l.revision, l.client_key_id, l.protocol, l.request_id, l.expires_at,
                    coalesce(d.revision, 0) as review_revision,
                    case when bool_or(l.scope like 'session:%') over(partition by l.client_key_id,l.protocol,l.request_id)
                              and bool_or(l.scope like 'prompt:%') over(partition by l.client_key_id,l.protocol,l.request_id) then 'session_and_prompt'
                         when bool_or(l.scope like 'session:%') over(partition by l.client_key_id,l.protocol,l.request_id) then 'session' else 'prompt' end as scope,
                    i.observed_at as locked_at, coalesce(i.code, 'unknown') as code,
                    exists(select 1 from model_request_observations m where m.id=l.request_id and m.outcome<>'running' and m.prompt_guard_summary is not null and m.prompt_guard_action<>'disabled') as record_available
                from prompt_guard_locks l left join prompt_guard_incidents i on i.request_id=l.request_id
                    left join prompt_guard_dispositions d on d.request_id=l.request_id
                where l.expires_at > now() and ($1::text is null or l.protocol=$1)
                order by l.client_key_id, l.protocol, l.request_id, l.expires_at desc, l.id desc),
            page_ids as (select * from incidents order by expires_at desc, id desc limit $2 offset $3),
            page as (select p.*, k.name as client_key_name from page_ids p left join client_api_keys k on k.id=p.client_key_id)
            select (select count(*) from incidents) as total,
                coalesce((select jsonb_agg(to_jsonb(page) order by expires_at desc, id desc) from page),'[]'::jsonb) as items")
            .bind(&query.protocol).bind(i64::from(query.page_size)).bind(i64::from(query.page - 1) * i64::from(query.page_size))
            .fetch_one(&self.pool).await.map_err(unavailable)?;
        Ok(
            json!({"items":row.try_get::<Value,_>("items").map_err(unavailable)?, "total":row.try_get::<i64,_>("total").map_err(unavailable)?,
            "page":query.page,"pageSize":query.page_size}),
        )
    }

    async fn release_lock(
        &self,
        context: &MutationContext,
        id: i64,
        revision: i64,
    ) -> Result<(), AdminError> {
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let (key, protocol): (String, String) =
            sqlx::query_as("select client_key_id, protocol from prompt_guard_locks where id=$1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(unavailable)?
                .ok_or_else(|| AdminError::conflict("会话锁已过期或不存在"))?;
        // 与上游反馈共用 Key/协议事务锁，避免同时更新会话锁和指纹锁时交叉持锁。
        sqlx::query(
            "select pg_advisory_xact_lock(hashtextextended('prompt-guard:' || $1 || ':' || $2, 0))",
        )
        .bind(key)
        .bind(protocol)
        .execute(&mut *tx)
        .await
        .map_err(unavailable)?;
        // 一次拒绝同时产生会话锁和指纹锁；解除必须覆盖该事件的全部锁。
        let changed = sqlx::query("with selected as (select client_key_id, protocol, request_id from prompt_guard_locks where id=$1 and revision=$2 and expires_at>now() for update)
            update prompt_guard_locks l set expires_at=now(), revision=l.revision+1 from selected s where l.client_key_id=s.client_key_id and l.protocol=s.protocol and l.request_id=s.request_id")
            .bind(id).bind(revision).execute(&mut *tx).await.map_err(unavailable)?.rows_affected();
        if changed == 0 {
            return Err(AdminError::conflict("会话锁已变化或已解除，请刷新"));
        }
        sqlx::query("update prompt_guard_incidents set released_at=now() where request_id=(select request_id from prompt_guard_locks where id=$1)")
            .bind(id).execute(&mut *tx).await.map_err(unavailable)?;
        audit(
            &mut tx,
            context,
            MutationAuditOperation::PromptGuardLockRelease,
            id,
            vec!["expires_at".into()],
            Default::default(),
        )
        .await?;
        tx.commit().await.map_err(unavailable)?;
        Ok(())
    }
}
