//! 仅保存执行时已经观测到的上下文，出站地址由 Core 先移除认证信息。

use chrono::{DateTime, Utc};
use gateway_core::engine::{
    ModelRequestId,
    budget::{ClientBudgetStatus, ClientBudgetWindow},
    history::{OutboundRouteObservation, RequestExecutionObservation},
};
use serde_json::{Value, json};

use super::PgExecutionStore;

fn budget_window(limit: String, used: Option<String>, window: Option<ClientBudgetWindow>) -> Value {
    json!({
        "limitUsd": limit,
        "usedUsd": used,
        "windowStart": window.map(|window| DateTime::<Utc>::from(window.start)),
        "windowEnd": window.map(|window| DateTime::<Utc>::from(window.end)),
        "explicit": window.map(|window| window.explicit),
    })
}

fn budget_snapshot(status: ClientBudgetStatus) -> Value {
    // 不限额时准入不汇总待结算费用，因此不把不完整的已用金额伪装成完整观测。
    let usage_observed = status.limits.is_limited();
    json!({
        "daily": budget_window(status.limits.daily_usd.canonical(), usage_observed.then(|| status.daily_used_usd.canonical()), status.daily_window),
        "weekly": budget_window(status.limits.weekly_usd.canonical(), usage_observed.then(|| status.weekly_used_usd.canonical()), status.weekly_window),
        "thirtyDay": budget_window(status.limits.thirty_day_usd.canonical(), usage_observed.then(|| status.thirty_day_used_usd.canonical()), status.thirty_day_window),
        "lifetime": {
            "limitUsd": status.limits.lifetime_usd.canonical(),
            "usedUsd": usage_observed.then(|| status.lifetime_used_usd.canonical()),
            "windowStart": status.lifetime_start.map(DateTime::<Utc>::from),
            "windowEnd": null,
            "explicit": false,
        },
    })
}

pub(super) async fn record(
    store: &PgExecutionStore,
    request_id: &ModelRequestId,
    observation: RequestExecutionObservation,
) -> Result<(), gateway_core::error::StoreError> {
    let patch = match observation {
        RequestExecutionObservation::Admission(observation) => json!({
            "admission": {
                "observedAt": DateTime::<Utc>::from(observation.observed_at),
                "keyQueueWaitMs": observation.key_queue_wait_ms,
                "gatewayPreparationMs": observation.gateway_preparation_ms,
                "budget": observation.budget.map(budget_snapshot),
            },
        }),
        RequestExecutionObservation::Attempt {
            index,
            outbound,
            account_selection_ms,
            account_queue_wait_ms,
        } => {
            let outbound = outbound.map(|outbound| match outbound {
                OutboundRouteObservation::Direct => json!({"kind": "direct"}),
                OutboundRouteObservation::Proxy { endpoint } => {
                    json!({"kind": "proxy", "endpoint": endpoint})
                }
            });
            json!({ "attempts": { (index.get().to_string()): {
                "outbound": outbound,
                "accountSelectionMs": account_selection_ms,
                "accountQueueWaitMs": account_queue_wait_ms,
            }}})
        }
    };
    // 同一请求沿原观测 lane 串行写入，按 attempt 序号合并，使重复写入保持幂等。
    sqlx::query(
        "update model_requests set execution_context_json = jsonb_strip_nulls(
            coalesce(execution_context_json, '{}'::jsonb) || $2::jsonb ||
            case when $2::jsonb ? 'attempts' then jsonb_build_object('attempts',
                coalesce(execution_context_json->'attempts', '{}'::jsonb) || ($2::jsonb->'attempts'))
            else '{}'::jsonb end)
         where id = $1",
    )
    .bind(request_id.as_str())
    .bind(sqlx::types::Json(patch))
    .execute(&store.pool)
    .await
    .map_err(|source| crate::core_store_error(crate::postgres_unavailable("record request execution context", source)))?;
    Ok(())
}
