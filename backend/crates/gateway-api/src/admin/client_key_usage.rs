//! 管理员查看单个 Key 的只读模型统计；预算调整仍由原有接口处理。

use super::{
    AdminAuth, AdminEnvelope, AdminError, AdminQuery, AdminResponse, client_keys::ClientBudgetView,
    wire::map_admin_service_error,
};
use crate::{auth::SessionState, time::TimePresenter};
use axum::{Router, extract::State, http::StatusCode, response::IntoResponse, routing::get};
use chrono::Utc;
use gateway_admin::model::observability::{
    KeyModelQuery, KeyStatisticsOverview, KeyUsageMetric, ObservabilityPageSize, TimeRange,
};
use gateway_core::policy::ClientApiKeyId;
use serde::{Deserialize, Serialize};

pub(super) fn router<S: SessionState + Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/api/admin/client-keys/statistics", get(statistics::<S>))
        .route("/api/admin/client-keys/statistics/models", get(models::<S>))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StatisticsQuery {
    id: String,
    period: Option<String>,
    #[serde(default)]
    metric: KeyUsageMetric,
    as_of: Option<i64>,
    #[serde(default)]
    include_models: bool,
    page_size: Option<u16>,
}

fn key_id(value: String) -> Result<ClientApiKeyId, AdminError> {
    ClientApiKeyId::new(value).map_err(|_| AdminError::bad_request("API Key ID 无效"))
}

#[derive(Serialize)]
struct Statistics {
    budget: ClientBudgetView,
    dates: Vec<chrono::NaiveDate>,
    #[serde(rename = "asOf")]
    as_of: i64,
    #[serde(flatten)]
    overview: KeyStatisticsOverview,
    #[serde(skip_serializing_if = "Option::is_none")]
    models: Option<gateway_admin::model::observability::KeyModelPage>,
}

async fn statistics<S: SessionState>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<StatisticsQuery>,
) -> Result<impl IntoResponse, AdminError> {
    let services = state.admin_services();
    let id = key_id(query.id.clone())?;
    let tz = services.timezone();
    let range = statistics_range(&query, tz)?;
    let budget = services
        .client_keys()
        .budget(&id)
        .await
        .map_err(map_admin_service_error)?;
    let (overview, models) = if query.include_models {
        let page_size = ObservabilityPageSize::new(query.page_size.unwrap_or(20))
            .map_err(|_| AdminError::bad_request("每页数量为 1–100"))?;
        let snapshot = services
            .observability()
            .client_key_statistics_snapshot(
                range,
                &id,
                KeyModelQuery {
                    page: std::num::NonZeroU32::new(1).expect("first page"),
                    page_size,
                    sort: query.metric,
                },
            )
            .await
            .map_err(map_admin_service_error)?;
        (snapshot.overview, snapshot.models)
    } else {
        (
            services
                .observability()
                .client_key_statistics(range, &id, query.metric)
                .await
                .map_err(map_admin_service_error)?,
            None,
        )
    };
    let end = tz.local(range.end).date_naive();
    let dates = tz
        .local(range.start)
        .date_naive()
        .iter_days()
        .take_while(|date| *date <= end)
        .collect();
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(Statistics {
            budget: ClientBudgetView::from((budget, TimePresenter::new(tz))),
            dates,
            as_of: range.end.timestamp_millis(),
            overview,
            models,
        }),
    ))
}

fn statistics_range(
    query: &StatisticsQuery,
    tz: gateway_core::time::DeploymentTimeZone,
) -> Result<TimeRange, AdminError> {
    let period = query.period.as_deref().unwrap_or("7d");
    if !matches!(period, "7d" | "30d") {
        return Err(AdminError::bad_request("统计周期须为 7 天或 30 天"));
    }
    crate::time::query_range(
        None,
        None,
        Some(period),
        Some(query.as_of.unwrap_or_else(|| Utc::now().timestamp_millis())),
        tz,
        "7d",
    )
    .map_err(|_| AdminError::bad_request("统计时间范围无效"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ModelsQuery {
    id: String,
    period: Option<String>,
    as_of: Option<i64>,
    page: Option<u32>,
    page_size: Option<u16>,
    #[serde(default)]
    sort_by: KeyUsageMetric,
}

async fn models<S: SessionState>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<ModelsQuery>,
) -> Result<impl IntoResponse, AdminError> {
    let services = state.admin_services();
    let page = std::num::NonZeroU32::new(query.page.unwrap_or(1))
        .ok_or_else(|| AdminError::bad_request("页码必须大于 0"))?;
    let page_size = ObservabilityPageSize::new(query.page_size.unwrap_or(20))
        .map_err(|_| AdminError::bad_request("每页数量为 1–100"))?;
    let range = statistics_range(
        &StatisticsQuery {
            id: query.id.clone(),
            period: query.period,
            as_of: query.as_of,
            metric: query.sort_by,
            include_models: false,
            page_size: None,
        },
        services.timezone(),
    )?;
    let id = key_id(query.id)?;
    services
        .client_keys()
        .budget(&id)
        .await
        .map_err(map_admin_service_error)?;
    let items = services
        .observability()
        .client_key_models(
            range,
            &id,
            KeyModelQuery {
                page,
                page_size,
                sort: query.sort_by,
            },
        )
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(StatusCode::OK, AdminEnvelope::ok(items)))
}
