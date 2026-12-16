//! 审计分页只读取摘要；安全字段差异通过单条详情按需读取。
use super::*;
use gateway_admin::model::audit::{AuditDetail, AuditPage, AuditQuery, AuditResult, AuditSummary};
use sqlx::{FromRow, QueryBuilder, Row};

#[derive(serde::Deserialize, sqlx::FromRow)]
struct AuditRow {
    id: String,
    actor_kind: String,
    actor_ref: String,
    admin_request_id: Option<String>,
    action: String,
    entity_kind: String,
    entity_ref: String,
    entity_label: Option<String>,
    config_revision: Option<i64>,
    changed_fields: Vec<String>,
    result: String,
    source_ip: Option<String>,
    client_ip: Option<String>,
    ip_source: Option<String>,
    attempted_username: Option<String>,
    created_at: DateTime<Utc>,
}
impl AuditRow {
    fn into_model(self) -> StoreResult<AuditSummary> {
        let result = match self.result.as_str() {
            "succeeded" => AuditResult::Succeeded,
            "failed" => AuditResult::Failed,
            "conflict" => AuditResult::Conflict,
            _ => return Err(invalid("invalid audit result")),
        };
        Ok(AuditSummary {
            id: self.id,
            actor_kind: self.actor_kind,
            actor_ref: self.actor_ref,
            request_id: self.admin_request_id,
            action: self.action,
            entity_kind: self.entity_kind,
            entity_ref: self.entity_ref,
            entity_label: self.entity_label,
            config_revision: self.config_revision,
            result,
            source_ip: self.source_ip,
            client_ip: self.client_ip,
            ip_source: self.ip_source,
            attempted_username: self.attempted_username,
            changed_fields: self.changed_fields,
            created_at: self.created_at,
        })
    }
}

impl PgAdminSecurityAuditRepository {
    pub(crate) async fn audit_events(&self, input: AuditQuery) -> StoreResult<AuditPage> {
        let mut query = QueryBuilder::<Postgres>::new(
            "with filtered as materialized (select id, created_at from admin_audit_events where true",
        );
        if let Some(search) = &input.search {
            // 原型搜索是字面子串匹配；绑定参数且不用 LIKE，避免把 % 和 _ 当通配符。
            query
                .push(" and strpos(lower(concat_ws(' ', actor_ref, attempted_username, action, entity_ref, entity_label, host(client_ip), host(source_ip))), lower(")
                .push_bind(search)
                .push(")) > 0");
        }
        for (field, value) in [
            ("actor_ref", &input.actor),
            ("action", &input.action),
            ("entity_kind", &input.entity_kind),
            ("entity_ref", &input.entity_ref),
            ("admin_request_id", &input.request_id),
        ] {
            if let Some(value) = value {
                query.push(" and ").push(field).push(" = ").push_bind(value);
            }
        }
        if let Some(result) = input.result {
            query.push(" and result = ").push_bind(result.as_str());
        }
        if let Some(start) = input.start {
            query.push(" and created_at >= ").push_bind(start);
        }
        if let Some(end) = input.end {
            query.push(" and created_at < ").push_bind(end);
        }
        // 同一语句固定计数和当前页快照；不读取全量差异 JSON，也不在客户端筛当前页。
        query.push("), page_ids as (select id from filtered order by created_at desc, id desc limit ")
            .push_bind(i64::from(input.page_size)).push(" offset ").push_bind(i64::from(input.page - 1) * i64::from(input.page_size))
            .push("), page as (select e.id, e.actor_kind, e.actor_ref, e.admin_request_id, e.action, e.entity_kind, e.entity_ref, e.entity_label, e.config_revision, e.changed_fields, e.result, host(e.source_ip) as source_ip, host(e.client_ip) as client_ip, e.ip_source, e.attempted_username, e.created_at from admin_audit_events e join page_ids using(id)) select (select count(*) from filtered)::bigint as total, coalesce((select jsonb_agg(to_jsonb(page) order by created_at desc, id desc) from page), '[]'::jsonb) as items");
        let row = query
            .build()
            .fetch_one(&self.pool)
            .await
            .map_err(|source| postgres_unavailable("list audit events", source))?;
        let records: Vec<AuditRow> = serde_json::from_value(
            row.try_get("items")
                .map_err(|source| postgres_unavailable("decode audit page", source))?,
        )
        .map_err(|_| invalid("invalid audit page"))?;
        let items = records
            .into_iter()
            .map(AuditRow::into_model)
            .collect::<StoreResult<Vec<_>>>()?;
        let mut entity_kinds = self.audit_entity_kinds().await?;
        // 新类别若已出现在本页，立即纳入选项；历史类别目录最多缓存一分钟。
        entity_kinds.extend(items.iter().map(|item| item.entity_kind.clone()));
        entity_kinds.sort();
        entity_kinds.dedup();
        Ok(AuditPage {
            items,
            entity_kinds,
            total: row
                .try_get("total")
                .map_err(|source| postgres_unavailable("decode audit total", source))?,
            page: input.page,
            page_size: input.page_size,
        })
    }

    async fn audit_entity_kinds(&self) -> StoreResult<Vec<String>> {
        let mut cache = self.entity_kinds.lock().await;
        if cache
            .as_ref()
            .is_none_or(|(stored_at, _)| stored_at.elapsed() >= std::time::Duration::from_secs(60))
        {
            let kinds = sqlx::query_scalar(
                "select distinct entity_kind from admin_audit_events order by entity_kind",
            )
            .fetch_all(&self.pool)
            .await
            .map_err(|source| postgres_unavailable("list audit categories", source))?;
            *cache = Some((std::time::Instant::now(), kinds));
        }
        Ok(cache.as_ref().expect("loaded audit categories").1.clone())
    }

    pub(crate) async fn audit_detail(&self, id: &str) -> StoreResult<Option<AuditDetail>> {
        let row = sqlx::query("select id, actor_kind, actor_ref, admin_request_id, action, entity_kind, entity_ref, entity_label, config_revision, changed_fields, result, host(source_ip) as source_ip, host(client_ip) as client_ip, ip_source, attempted_username, created_at, before_values, after_values from admin_audit_events where id = $1")
            .bind(id).fetch_optional(&self.pool).await.map_err(|source| postgres_unavailable("read audit detail", source))?;
        row.map(|row| {
            let record = AuditRow::from_row(&row)
                .map_err(|source| postgres_unavailable("decode audit detail", source))?
                .into_model()?;
            let before: sqlx::types::Json<serde_json::Map<String, serde_json::Value>> = row
                .try_get("before_values")
                .map_err(|source| postgres_unavailable("decode audit before values", source))?;
            let after: sqlx::types::Json<serde_json::Map<String, serde_json::Value>> = row
                .try_get("after_values")
                .map_err(|source| postgres_unavailable("decode audit after values", source))?;
            Ok(AuditDetail {
                record,
                before_values: before.0,
                after_values: after.0,
            })
        })
        .transpose()
    }
}
