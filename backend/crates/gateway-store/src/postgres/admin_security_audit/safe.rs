//! 审计差异只来自静态白名单投影；新增数据库列不会自动进入日志。
use super::*;
use serde_json::{Map, Value};

fn fields(entity: &str) -> (&'static str, &'static [(&'static str, &'static str)]) {
    match entity {
        "runtime_settings" => (
            "runtime_settings",
            &[
                ("rotation_strategy", "rotation_strategy"),
                ("refresh_margin_seconds", "refresh_margin_seconds"),
                ("refresh_concurrency", "refresh_concurrency"),
                ("max_concurrent_per_account", "max_concurrent_per_account"),
                ("max_waiting_per_key", "max_waiting_per_key"),
                ("max_waiting_per_account", "max_waiting_per_account"),
                (
                    "account_queue_timeout_seconds",
                    "account_queue_timeout_seconds",
                ),
                (
                    "switch_account_on_queue_failure",
                    "switch_account_on_queue_failure",
                ),
                ("usage_retention_days", "usage_retention_days"),
                ("ops_event_retention_days", "ops_event_retention_days"),
                ("audit_retention_days", "audit_retention_days"),
                ("request_location_enabled", "request_location_enabled"),
                ("max_account_rotations", "max_account_rotations"),
                ("max_retry_after_seconds", "max_retry_after_seconds"),
                (
                    "quality_check_first_response_timeout_seconds",
                    "quality_check_first_response_timeout_seconds",
                ),
                (
                    "quality_check_idle_timeout_seconds",
                    "quality_check_idle_timeout_seconds",
                ),
                ("openai_account_affinity", "openai_account_affinity"),
                ("anthropic_account_affinity", "anthropic_account_affinity"),
                (
                    "openai_session_affinity_ttl_hours",
                    "openai_session_affinity_ttl_hours",
                ),
                (
                    "anthropic_session_affinity_ttl_hours",
                    "anthropic_session_affinity_ttl_hours",
                ),
                (
                    "responses_max_decompressed_body_bytes",
                    "responses_max_decompressed_body_bytes",
                ),
                ("account_warmup_enabled", "account_warmup_enabled"),
                ("account_warmup_cron", "account_warmup_cron"),
                (
                    "codex_privacy_enabled",
                    "codex_privacy_policy_json->'enabled'",
                ),
                ("prompt_guard_enabled", "prompt_guard_json->'enabled'"),
                ("prompt_guard_mode", "prompt_guard_json->'mode'"),
                ("prompt_guard_threshold", "prompt_guard_json->'threshold'"),
                (
                    "prompt_guard_learning_enabled",
                    "prompt_guard_json->'learningEnabled'",
                ),
            ],
        ),
        "codex_privacy" => (
            "runtime_settings",
            &[
                ("enabled", "codex_privacy_policy_json->'enabled'"),
                ("on_error", "codex_privacy_policy_json->'onError'"),
                (
                    "rule_count",
                    "jsonb_array_length(codex_privacy_policy_json->'rules')",
                ),
            ],
        ),
        "account_group" => (
            "account_groups",
            &[
                ("name", "name"),
                ("enabled", "enabled"),
                ("color", "color"),
                ("fast_mode", "fast_mode"),
                ("allow_image_generation", "allow_image_generation"),
                ("allow_subagents", "allow_subagents"),
                ("model_access_mode", "model_access_json->'mode'"),
            ],
        ),
        "outbound_proxy" => (
            "outbound_proxies",
            &[
                ("name", "name"),
                ("enabled", "enabled"),
                ("auto_location", "auto_location"),
                ("max_websocket_connections", "max_websocket_connections"),
                ("last_test_success", "last_test_success"),
                ("last_test_latency_ms", "last_test_latency_ms"),
            ],
        ),
        "client_api_key" => (
            "client_api_keys",
            &[
                ("name", "name"),
                ("enabled", "enabled"),
                ("max_concurrency", "max_concurrency"),
                ("requests_per_minute", "requests_per_minute"),
                ("daily_limit_usd", "daily_limit_usd::text"),
                ("weekly_limit_usd", "weekly_limit_usd::text"),
                ("thirty_day_limit_usd", "thirty_day_limit_usd::text"),
                ("lifetime_limit_usd", "lifetime_limit_usd::text"),
                (
                    "daily_start",
                    "(select daily_start from client_api_key_budget_windows where client_api_key_id = client_api_keys.id)",
                ),
                (
                    "daily_end",
                    "(select daily_end from client_api_key_budget_windows where client_api_key_id = client_api_keys.id)",
                ),
                (
                    "daily_used_usd",
                    "(select daily_used_usd::text from client_api_key_budget_windows where client_api_key_id = client_api_keys.id)",
                ),
                (
                    "thirty_day_start",
                    "(select thirty_day_start from client_api_key_budget_windows where client_api_key_id = client_api_keys.id)",
                ),
                (
                    "thirty_day_end",
                    "(select thirty_day_end from client_api_key_budget_windows where client_api_key_id = client_api_keys.id)",
                ),
                (
                    "thirty_day_used_usd",
                    "(select thirty_day_used_usd::text from client_api_key_budget_windows where client_api_key_id = client_api_keys.id)",
                ),
                (
                    "lifetime_start",
                    "(select lifetime_start from client_api_key_budget_windows where client_api_key_id = client_api_keys.id)",
                ),
                (
                    "lifetime_used_usd",
                    "(select lifetime_used_usd::text from client_api_key_budget_windows where client_api_key_id = client_api_keys.id)",
                ),
                (
                    "weekly_start",
                    "(select weekly_start from client_api_key_budget_windows where client_api_key_id = client_api_keys.id)",
                ),
                (
                    "weekly_end",
                    "(select weekly_end from client_api_key_budget_windows where client_api_key_id = client_api_keys.id)",
                ),
                (
                    "weekly_used_usd",
                    "(select weekly_used_usd::text from client_api_key_budget_windows where client_api_key_id = client_api_keys.id)",
                ),
                (
                    "weekly_explicit",
                    "(select weekly_explicit from client_api_key_budget_windows where client_api_key_id = client_api_keys.id)",
                ),
            ],
        ),
        "provider_account" => (
            "provider_accounts",
            &[
                ("name", "name"),
                ("enabled", "enabled"),
                ("provider_kind", "provider_kind"),
                ("authentication_kind", "authentication_kind"),
                ("concurrency_limit", "concurrency_limit"),
                ("weight", "weight"),
                ("outbound_proxy_id", "outbound_proxy_id"),
                ("quota_paused", "quota_paused"),
                ("auto_use_quota_credits", "auto_use_quota_credits"),
                ("quota_limit_window_minutes", "quota_limit_window_minutes"),
                ("credential_state", "credential_state"),
                ("quota_access_state", "quota_access_state"),
            ],
        ),
        "backup_settings" => (
            "backup_settings",
            &[
                ("region", "region"),
                ("bucket", "bucket"),
                ("force_path_style", "force_path_style"),
                ("schedule_enabled", "schedule_enabled"),
                ("cron_expression", "cron_expression"),
                ("retention_days", "retention_days"),
                ("retention_count", "retention_count"),
            ],
        ),
        "prompt_guard_candidate" => (
            "prompt_guard_candidates",
            &[
                ("status", "status"),
                ("rule_name", "rule_json->'name'"),
                ("rule_category", "rule_json->'category'"),
                ("rule_weight", "rule_json->'weight'"),
                ("rule_strict", "rule_json->'strict'"),
            ],
        ),
        // 价格差异由计费类型投影，不按整张配置表序列化。
        "model_pricing" => (
            "",
            &[("multiplier_bps", ""), ("bands", ""), ("source_bands", "")],
        ),
        _ => ("", &[]),
    }
}

pub(crate) async fn safe_snapshot(
    transaction: &mut Transaction<'_, Postgres>,
    entity: &str,
    id: &str,
) -> StoreResult<Map<String, Value>> {
    let (table, columns) = fields(entity);
    if table.is_empty() {
        return Ok(Map::new());
    }
    let projection = columns
        .iter()
        .map(|(name, expression)| format!("'{name}', {expression}"))
        .collect::<Vec<_>>()
        .join(", ");
    // 表名和表达式全部来自上方静态白名单；实体 ID 仍使用绑定参数。
    let predicate = if matches!(
        table,
        "runtime_settings" | "backup_settings" | "prompt_guard_candidates"
    ) {
        "id = $1::text::bigint"
    } else {
        "id = $1"
    };
    // Key 预算由另一个事务更新；先取得 Key 锁，再开新语句快照读取窗口，避免等锁后仍读取旧预算。
    let lock = format!("select id from {table} where {predicate} for update");
    sqlx::query(sqlx::AssertSqlSafe(lock))
        .bind(id)
        .fetch_optional(&mut **transaction)
        .await
        .map_err(|source| postgres_unavailable("lock safe audit snapshot", source))?;
    let sql = format!("select jsonb_build_object({projection}) from {table} where {predicate}");
    let value =
        sqlx::query_scalar::<_, sqlx::types::Json<Map<String, Value>>>(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .fetch_optional(&mut **transaction)
            .await
            .map_err(|source| postgres_unavailable("read safe audit snapshot", source))?;
    Ok(value.map(|value| value.0).unwrap_or_default())
}

/// 批量写入按对象留存差异，避免整批共用一个无法筛选的对象标识或超大差异。
pub(crate) async fn safe_snapshots(
    transaction: &mut Transaction<'_, Postgres>,
    entity: &str,
    ids: &[String],
) -> StoreResult<std::collections::BTreeMap<String, Map<String, Value>>> {
    let mut snapshots = std::collections::BTreeMap::new();
    // 去重并固定读取顺序，同一对象在一次批量审计中只读取一次。
    let ordered_ids = std::collections::BTreeSet::from_iter(ids);
    for id in ordered_ids {
        snapshots.insert(id.clone(), safe_snapshot(transaction, entity, id).await?);
    }
    Ok(snapshots)
}

pub(crate) async fn append_safe_audits(
    transaction: &mut Transaction<'_, Postgres>,
    event: AdminAuditEvent,
    before: std::collections::BTreeMap<String, Map<String, Value>>,
    revision: Revision,
) -> StoreResult<()> {
    let single = before.len() == 1;
    let deleting_account = (event.action.as_str(), event.entity_kind.as_str())
        == gateway_admin::model::audit::MutationAuditOperation::ProviderAccountDelete
            .classification();
    for (id, values) in before {
        // 账号删除审计先于 DELETE 写入，差异仍应以删除后的空快照为准。
        let after = if deleting_account {
            Map::new()
        } else {
            safe_snapshot(transaction, &event.entity_kind, &id).await?
        };
        let mut item = event.clone();
        if !single {
            item.id = format!("audit_{}", uuid::Uuid::now_v7().simple());
        }
        item.entity_ref = id;
        item.set_safe_diff(values, after);
        super::append_admin_audit_event_in_transaction(transaction, item, revision).await?;
    }
    Ok(())
}

impl AdminAuditEvent {
    pub(crate) fn set_safe_diff(&mut self, before: Map<String, Value>, after: Map<String, Value>) {
        for (field, _) in fields(&self.entity_kind).1 {
            let old = before.get(*field).unwrap_or(&Value::Null);
            let new = after.get(*field).unwrap_or(&Value::Null);
            if old != new {
                self.before_values.insert((*field).to_owned(), old.clone());
                self.after_values.insert((*field).to_owned(), new.clone());
            }
        }
    }

    pub(super) fn validate_safe_diff(&self) -> StoreResult<()> {
        let allowed = fields(&self.entity_kind).1;
        for values in [&self.before_values, &self.after_values] {
            if values
                .keys()
                .any(|name| !allowed.iter().any(|(field, _)| field == name))
                || serde_json::to_vec(values)
                    .map_err(|_| invalid("invalid safe audit values"))?
                    .len()
                    > 65536
            {
                return Err(invalid(
                    "audit differences must contain bounded safe fields only",
                ));
            }
        }
        Ok(())
    }
}
