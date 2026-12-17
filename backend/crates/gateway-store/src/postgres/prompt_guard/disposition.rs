//! 处置与解除限制同事务提交，版本冲突不能覆盖其他管理员的结论。

use super::*;
use gateway_admin::model::MutationActor;

impl PgPromptGuardStore {
    pub(super) async fn record_history(&self, request_id: &str) -> Result<Value, AdminError> {
        sqlx::query_scalar("select coalesce(jsonb_agg(jsonb_build_object('revision', h.revision, 'conclusion', h.conclusion, 'reason', h.reason, 'actor', h.actor, 'handledAt', h.handled_at) order by h.revision desc), '[]'::jsonb)
            from prompt_guard_disposition_history h where h.request_id = coalesce((select guard_event_id from prompt_guard_record_workflow where id=$1), $1)")
            .bind(request_id).fetch_one(&self.pool).await.map_err(unavailable)
    }

    pub(super) async fn dispose_records(
        &self,
        context: &MutationContext,
        input: GuardDisposition,
    ) -> Result<(), AdminError> {
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let mut targets = Vec::new();
        for target in input.targets {
            // 只处置原始事件。观察模式的拟限制仍是独立记录，实际因限制被拦的后续请求不能代替原事件提交。
            let row: Option<(String, String, String)> = sqlx::query_as("select guard_event_id, client_api_key_ref, protocol from prompt_guard_record_workflow
                where id=$1 and guard_event_id=id and outcome <> 'running' and prompt_guard_summary is not null and prompt_guard_action <> 'disabled'
                    and (prompt_guard_action <> 'block' or prompt_guard_summary->>'reasonCode' is distinct from 'prompt_guard_conversation_locked')")
                .bind(&target.request_id).fetch_optional(&mut *tx).await.map_err(unavailable)?;
            let row = if let Some(row) = row {
                row
            } else if matches!(input.action.as_str(), "keep" | "release") {
                // 历史请求已过保留期时，以管理员选中的真实锁作为处置对象。
                sqlx::query_as("select request_id, client_key_id, protocol from prompt_guard_locks where id=$1 and request_id=$2")
                    .bind(target.lock_id).bind(&target.request_id).fetch_optional(&mut *tx).await.map_err(unavailable)?
                    .ok_or_else(|| AdminError::not_found("限制不存在或已被清理"))?
            } else {
                return Err(AdminError::not_found("审查记录不存在或已超过保留期"));
            };
            targets.push((row, target));
        }
        targets.sort_by(|a, b| a.0.cmp(&b.0));
        if targets.windows(2).any(|pair| pair[0].0.0 == pair[1].0.0) {
            return Err(AdminError::invalid(
                "所选记录包含同一事件，请只选择原始触发记录",
            ));
        }
        // 与写锁共用 Key/协议事务锁；先按固定顺序取得全部锁，批量操作不会交叉死锁。
        let keys: std::collections::BTreeSet<_> = targets
            .iter()
            .map(|(row, _)| (row.1.clone(), row.2.clone()))
            .collect();
        for (key, protocol) in keys {
            sqlx::query("select pg_advisory_xact_lock(hashtextextended('prompt-guard:' || $1 || ':' || $2, 0))")
                .bind(key).bind(protocol).execute(&mut *tx).await.map_err(unavailable)?;
        }
        let actor = match &context.actor {
            MutationActor::AdminSession { admin_user_id } => admin_user_id.clone(),
            MutationActor::AdminApiKey => "admin_api_key".to_owned(),
            MutationActor::System => "system".to_owned(),
        };
        for ((event_id, key, protocol), target) in targets {
            sqlx::query("select id from model_requests where id=$1 for update")
                .bind(&event_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(unavailable)?;
            // 锁内重新核对原始事件的处置资格。缺少限制详情时不能把实际有效的锁当作无限制。
            let workflow: Option<Value> = sqlx::query_scalar(
                "select guard_workflow from prompt_guard_record_workflow
                 where id=$1 and guard_needs_review
                   and (not guard_restricted or guard_workflow #>> '{restriction,status}' = 'active')",
            )
            .bind(&event_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(unavailable)?;
            let workflow = if let Some(workflow) = workflow {
                workflow
            } else if matches!(input.action.as_str(), "keep" | "release") {
                // 审查摘要可能未写入成功，已确认存在的有效锁仍必须可以人工解除。
                sqlx::query_scalar("select jsonb_build_object('needsReview', true, 'status', coalesce(d.status,'pending'), 'revision', coalesce(d.revision,0), 'restriction', jsonb_build_object('status', case when l.expires_at>now() then 'active' else 'expired' end, 'lockId', l.id, 'revision', l.revision))
                    from prompt_guard_locks l left join prompt_guard_dispositions d on d.request_id=l.request_id where l.id=$1 and l.request_id=$2")
                    .bind(target.lock_id).bind(&event_id).fetch_optional(&mut *tx).await.map_err(unavailable)?
                    .ok_or_else(|| AdminError::conflict("限制已变化，请刷新后核对"))?
            } else {
                return Err(AdminError::conflict(
                    "此记录无需处置或审查结果尚未写入，请刷新后核对",
                ));
            };
            let valid_status = match input.action.as_str() {
                "keep" | "resolve" => workflow["status"] == "pending",
                "reopen" => workflow["status"] == "processed",
                // 已保留的有效限制也允许直接解除，仍须核对下方的锁 ID 和版本。
                "release" => true,
                _ => false,
            };
            if !valid_status || workflow["revision"].as_i64() != Some(target.revision) {
                return Err(AdminError::conflict("处置状态已变化，请刷新后核对"));
            }
            let active = workflow["restriction"]["status"] == "active";
            if matches!(input.action.as_str(), "keep" | "release") {
                if !active
                    || workflow["restriction"]["lockId"].as_i64() != target.lock_id
                    || workflow["restriction"]["revision"].as_i64() != target.lock_revision
                {
                    return Err(AdminError::conflict("限制已变化或已到期，请刷新后核对"));
                }
            } else if input.action == "resolve" && active {
                return Err(AdminError::conflict(
                    "当前仍有限制，请明确选择保留限制或解除限制",
                ));
            }
            if input.action == "release" {
                sqlx::query("update prompt_guard_locks set expires_at=now(), revision=revision+1 where request_id=$1 and client_key_id=$2 and protocol=$3 and expires_at>now()")
                    .bind(&event_id).bind(&key).bind(&protocol).execute(&mut *tx).await.map_err(unavailable)?;
                sqlx::query(
                    "update prompt_guard_incidents set released_at=now() where request_id=$1",
                )
                .bind(&event_id)
                .execute(&mut *tx)
                .await
                .map_err(unavailable)?;
            }
            let status = if input.action == "reopen" {
                "pending"
            } else {
                "processed"
            };
            let revision: i64 = sqlx::query_scalar("insert into prompt_guard_dispositions(request_id, revision, status, conclusion, reason, actor) values($1,1,$2,$3,$4,$5)
                on conflict(request_id) do update set revision=prompt_guard_dispositions.revision+1, status=excluded.status, conclusion=excluded.conclusion, reason=excluded.reason, actor=excluded.actor, handled_at=now()
                returning revision")
                .bind(&event_id).bind(status).bind(&input.action).bind(&input.reason).bind(&actor)
                .fetch_one(&mut *tx).await.map_err(unavailable)?;
            sqlx::query("insert into prompt_guard_disposition_history(request_id, revision, conclusion, reason, actor) values($1,$2,$3,$4,$5)")
                .bind(&event_id).bind(revision).bind(&input.action).bind(&input.reason).bind(&actor)
                .execute(&mut *tx).await.map_err(unavailable)?;
            let event = super::super::admin_security_audit::mutation_audit(
                context,
                MutationAuditOperation::PromptGuardDisposition,
                &event_id,
                vec![
                    "processing_status".into(),
                    "reason".into(),
                    "restriction".into(),
                ],
            );
            super::super::append_admin_audit_event_in_transaction(&mut tx, event, None)
                .await
                .map_err(|error| {
                    AdminError::unavailable("审查处置审计写入失败").with_source(error)
                })?;
        }
        tx.commit().await.map_err(unavailable)
    }
}
