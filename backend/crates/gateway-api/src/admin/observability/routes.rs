//! 固定 `/api/admin` 观测路由与 handler

use crate::auth::SessionState;

use super::*;

pub fn router<S>() -> Router<S>
where
    S: SessionState + Clone + Send + Sync + 'static,
{
    Router::new()
        .route("/api/admin/dashboard/runtime", get(dashboard_runtime::<S>))
        .route("/api/admin/dashboard/models", get(dashboard_models::<S>))
        .route(
            "/api/admin/dashboard/wire-profiles",
            get(dashboard_wire_profiles::<S>),
        )
        .route("/api/admin/dashboard/summary", get(dashboard_summary::<S>))
        .route("/api/admin/dashboard/trend", get(dashboard_trend::<S>))
        .route("/api/admin/usage/records", get(usage_records::<S>))
        .route(
            "/api/admin/usage/records/clear",
            get(usage_clear_boundary::<S>).post(usage_clear::<S>),
        )
        .route(
            "/api/admin/usage/records/detail",
            get(usage_record_detail::<S>),
        )
        .route(
            "/api/admin/usage/records/summary",
            get(usage_records_summary::<S>),
        )
        .route(
            "/api/admin/usage/insights/overview",
            get(usage_insights_overview::<S>),
        )
        .route("/api/admin/usage/insights/health", get(usage_health::<S>))
        .route(
            "/api/admin/usage/insights/performance",
            get(usage_performance::<S>),
        )
        .route("/api/admin/usage/insights/cost", get(usage_cost::<S>))
        .route(
            "/api/admin/usage/insights/diagnostics",
            get(usage_insights_diagnostics::<S>),
        )
        .route("/api/admin/operations/errors", get(ops_errors::<S>))
        .route(
            "/api/admin/diagnostics/export",
            get(super::export::download::<S>),
        )
}

async fn dashboard_runtime<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<DashboardQuery>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let timezone = state.admin_services().timezone();
    let range = dashboard_today_range(
        query.start_time.as_deref(),
        query.end_time.as_deref(),
        query.period.as_deref(),
        query.as_of,
        timezone,
    )
    .map_err(map_wire_error)?;
    let value = state
        .admin_services()
        .observability()
        .dashboard_runtime(range, non_empty(query.provider))
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(dashboard_runtime_view(
            value,
            crate::time::TimePresenter::new(timezone),
        )),
    ))
}

async fn dashboard_models<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<DashboardQuery>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let timezone = state.admin_services().timezone();
    let range = dashboard_today_range(
        query.start_time.as_deref(),
        query.end_time.as_deref(),
        query.period.as_deref(),
        query.as_of,
        timezone,
    )
    .map_err(map_wire_error)?;
    let value = state
        .admin_services()
        .observability()
        .dashboard_model_rankings(range, non_empty(query.provider))
        .await
        .map_err(map_service_error)?;
    let items = value.items.into_iter().map(|item| serde_json::json!({
        "model": item.model, "providers": item.providers, "requestCount": item.request_count, "requestShare": item.request_share,
        "totalTokens": item.total_tokens, "estimatedCost": item.estimated_cost.map(|amount| amount.as_str().to_owned()),
    })).collect::<Vec<_>>();
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(serde_json::json!({
            "items": items, "totalRequestCount": value.total_request_count,
            "analytics": analytics_view(value.analytics, crate::time::TimePresenter::new(timezone)),
        })),
    ))
}

async fn dashboard_wire_profiles<S>(
    _auth: AdminAuth,
    State(state): State<S>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let value = state
        .admin_services()
        .observability()
        .wire_profiles()
        .await
        .map_err(map_service_error)?;
    let time = crate::time::TimePresenter::new(state.admin_services().timezone());
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(
            serde_json::json!({ "wireProfiles": value.into_iter().map(|profile| wire_profile_view(profile, time)).collect::<Vec<_>>() }),
        ),
    ))
}

pub(crate) async fn dashboard_summary<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<DashboardQuery>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let time = crate::time::TimePresenter::new(state.admin_services().timezone());
    let kind = query.trend_kind().map_err(map_wire_error)?;
    // 概览与独立趋势使用同一部署日界
    let range = dashboard_today_range(
        query.start_time.as_deref(),
        query.end_time.as_deref(),
        query.period.as_deref(),
        query.as_of,
        state.admin_services().timezone(),
    )
    .map_err(map_wire_error)?;
    let result = state
        .admin_services()
        .observability()
        .dashboard_summary_for_provider(range, domain_trend_kind(kind), non_empty(query.provider))
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(dashboard_view(result, kind, time)),
    ))
}

pub(crate) async fn dashboard_trend<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<DashboardQuery>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let time = crate::time::TimePresenter::new(state.admin_services().timezone());
    let kind = query.trend_kind().map_err(map_wire_error)?;
    let range = dashboard_today_range(
        query.start_time.as_deref(),
        query.end_time.as_deref(),
        query.period.as_deref(),
        query.as_of,
        state.admin_services().timezone(),
    )
    .map_err(map_wire_error)?;
    let result = state
        .admin_services()
        .observability()
        .dashboard_trend_for_provider(range, domain_trend_kind(kind), non_empty(query.provider))
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(trend_view(result, kind, time)),
    ))
}

pub(crate) async fn usage_records<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<UsageQuery>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let time = crate::time::TimePresenter::new(state.admin_services().timezone());
    let command =
        usage_command(&query, state.admin_services().timezone()).map_err(map_wire_error)?;
    let result = state
        .admin_services()
        .observability()
        .usage_records(command)
        .await
        .map_err(map_service_error)?;
    let data = usage_page_view(result, time);
    Ok(AdminResponse::new(StatusCode::OK, AdminEnvelope::ok(data)))
}

pub(crate) async fn usage_record_detail<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<DetailQuery>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let time = crate::time::TimePresenter::new(state.admin_services().timezone());
    query.validate().map_err(map_wire_error)?;
    let result = state
        .admin_services()
        .observability()
        .usage_record_detail(query.id.trim())
        .await
        .map_err(map_service_error)?;
    let execution_context = state
        .admin_services()
        .observability()
        .usage_execution_context(query.id.trim())
        .await
        .map_err(map_service_error)?;
    let mut view = usage_detail_view(result, time);
    view.execution_context = execution_context;
    Ok(AdminResponse::new(StatusCode::OK, AdminEnvelope::ok(view)))
}

pub(crate) async fn usage_records_summary<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<UsageAnalyticsQuery>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let range = usage_range(
        query.start_time.as_deref(),
        query.end_time.as_deref(),
        query.period.as_deref(),
        query.as_of,
        state.admin_services().timezone(),
    )
    .map_err(map_wire_error)?;
    let filter = domain::UsageFilter {
        provider_kind: non_empty(query.provider),
        ..Default::default()
    };
    let result = state
        .admin_services()
        .observability()
        .usage_summary(range, filter)
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(usage_summary_view(
            result,
            crate::time::TimePresenter::new(state.admin_services().timezone()),
        )),
    ))
}

pub(crate) async fn usage_insights_overview<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<UsageOverviewQuery>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let time = crate::time::TimePresenter::new(state.admin_services().timezone());
    let range = usage_range(
        query.start_time.as_deref(),
        query.end_time.as_deref(),
        query.period.as_deref(),
        query.as_of,
        state.admin_services().timezone(),
    )
    .map_err(map_wire_error)?;
    let filter = domain::UsageFilter {
        provider_kind: non_empty(query.provider),
        ..Default::default()
    };
    let result = state
        .admin_services()
        .observability()
        .usage_insights_options(range, filter, query.include_concurrency.unwrap_or(true))
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(usage_insights_view(result, range, time)),
    ))
}

pub(crate) async fn usage_health<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<UsageAnalyticsQuery>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    usage_metric_response(state, query, domain::UsageInsightMetric::Health).await
}

pub(crate) async fn usage_performance<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<UsageMetricQuery<UsagePerformanceMetricKind>>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let (range, metric) = query.into_parts();
    usage_metric_response(state, range, metric.into()).await
}

pub(crate) async fn usage_cost<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<UsageMetricQuery<UsageCostMetricKind>>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let (range, metric) = query.into_parts();
    usage_metric_response(state, range, metric.into()).await
}

async fn usage_metric_response<S>(
    state: S,
    query: UsageAnalyticsQuery,
    metric: domain::UsageInsightMetric,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let time = crate::time::TimePresenter::new(state.admin_services().timezone());
    let range = usage_range(
        query.start_time.as_deref(),
        query.end_time.as_deref(),
        query.period.as_deref(),
        query.as_of,
        state.admin_services().timezone(),
    )
    .map_err(map_wire_error)?;
    let filter = domain::UsageFilter {
        provider_kind: non_empty(query.provider),
        ..Default::default()
    };
    let result = state
        .admin_services()
        .observability()
        .usage_metric(range, filter, metric)
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(usage_metric_view(result, time)),
    ))
}

pub(crate) async fn usage_insights_diagnostics<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<DiagnosticsQuery>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let current_page = query.current_page.unwrap_or(1);
    let page_size = query.page_size.unwrap_or(20);
    if current_page == 0
        || page_size == 0
        || page_size > 100
        || u64::from(current_page - 1) * u64::from(page_size) > u64::from(u32::MAX)
    {
        return Err(AdminError::bad_request("diagnostics.invalid_page"));
    }
    let dimension = query.dimension().map_err(map_wire_error)?;
    let range = usage_range(
        query.start_time.as_deref(),
        query.end_time.as_deref(),
        query.period.as_deref(),
        query.as_of,
        state.admin_services().timezone(),
    )
    .map_err(map_wire_error)?;
    let filter = domain::UsageFilter {
        provider_kind: non_empty(query.provider),
        model: non_empty(query.model),
        status_code: parse_status(query.status_code).map_err(map_wire_error)?,
        ..domain::UsageFilter::default()
    };
    let mut result = state
        .admin_services()
        .observability()
        .diagnostics(
            range,
            filter,
            domain_diagnostic_dimension(dimension),
            query.sort,
            query.direction,
        )
        .await
        .map_err(map_service_error)?;
    // 排名和占比已基于完整聚合；分页只限制展示投影，不改变分母。
    let total_groups = result.items.len() as u64;
    result.items = result
        .items
        .into_iter()
        .skip((u64::from(current_page - 1) * u64::from(page_size)) as usize)
        .take(usize::from(page_size))
        .collect();
    let data = diagnostics_view(
        result,
        dimension,
        crate::time::TimePresenter::new(state.admin_services().timezone()),
    );
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(DiagnosticsPageView {
            data,
            total_groups,
            current_page,
            page_size,
        }),
    ))
}

pub(crate) async fn ops_errors<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<OpsQuery>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let time = crate::time::TimePresenter::new(state.admin_services().timezone());
    let command = ops_command(&query, state.admin_services().timezone()).map_err(map_wire_error)?;
    let result = state
        .admin_services()
        .observability()
        .ops_errors(command)
        .await
        .map_err(map_service_error)?;
    let data = ops_page_view(result, time);
    Ok(AdminResponse::new(StatusCode::OK, AdminEnvelope::ok(data)))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ClearUsageRequest {
    before: DateTime<Utc>,
}

async fn usage_clear_boundary<S>(_auth: AdminAuth, State(_state): State<S>) -> impl IntoResponse
where
    S: SessionState + Send + Sync,
{
    AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(serde_json::json!({ "before": Utc::now() })),
    )
}
async fn usage_clear<S>(
    auth: AdminAuth,
    State(state): State<S>,
    super::AdminJson(command): crate::admin::extract::AdminJson<ClearUsageRequest>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let deleted = state
        .admin_services()
        .observability()
        .clear_usage_records(command.before, &auth.context().mutation_context())
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(serde_json::json!({ "deleted": deleted })),
    ))
}
