//! Claude 专项运行状态，只提供脱敏健康事实，不提供映射内容或密钥读取。

use super::{
    AdminAuth, AdminEnvelope, AdminError, AdminJson, AdminQuery, AdminResponse,
    wire::map_admin_service_error,
};
use axum::{
    Router,
    extract::State,
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;

pub(super) fn router() -> Router<crate::ApiState> {
    Router::new()
        .route("/api/admin/claude/privacy", get(privacy))
        .route("/api/admin/claude/privacy/status", get(privacy_status))
        .route("/api/admin/claude/privacy/rules", get(privacy_rules))
        .route(
            "/api/admin/claude/settings",
            get(settings).post(update_settings),
        )
        .route("/api/admin/claude/models", get(client_models))
        .route("/api/admin/prompt-guard/settings", get(guard_settings))
        .route(
            "/api/admin/prompt-guard/settings/update",
            post(update_guard_settings),
        )
        .route("/api/admin/prompt-guard/records", get(guard_records))
        .route(
            "/api/admin/prompt-guard/records/list",
            get(guard_record_page),
        )
        .route(
            "/api/admin/prompt-guard/records/{request_id}",
            get(guard_record),
        )
        .route("/api/admin/prompt-guard/policy", get(guard_policy))
        .route("/api/admin/prompt-guard/rules", get(guard_rules))
        .route("/api/admin/prompt-guard/rules/stats", get(guard_rule_stats))
        .route(
            "/api/admin/prompt-guard/candidates/{id}",
            get(guard_candidate),
        )
        .route("/api/admin/prompt-guard/evaluate", post(guard_evaluate))
        .route("/api/admin/prompt-guard/candidates", get(guard_candidates))
        .route(
            "/api/admin/prompt-guard/candidates/save",
            post(guard_candidate_save),
        )
        .route(
            "/api/admin/prompt-guard/candidates/action",
            post(guard_candidate_action),
        )
        .route(
            "/api/admin/prompt-guard/candidates/metadata",
            post(guard_candidate_metadata),
        )
        .route("/api/admin/prompt-guard/profiles", get(guard_profiles))
        .route("/api/admin/prompt-guard/locks", get(guard_locks))
        .route("/api/admin/prompt-guard/locks/release", post(guard_release))
        .route(
            "/api/admin/prompt-guard/records/disposition",
            post(guard_dispose),
        )
        .route(
            "/api/admin/prompt-guard/records/{request_id}/history",
            get(guard_history),
        )
}

async fn settings(
    _auth: AdminAuth,
    State(state): State<crate::ApiState>,
) -> Result<impl IntoResponse, AdminError> {
    let current = state
        .admin
        .settings()
        .load()
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(
            json!({"configRevision": current.config_revision.get(), "publicUrl": current.values.claude_public_url}),
        ),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ClaudeSettingsUpdate {
    config_revision: u64,
    public_url: String,
}

async fn update_settings(
    auth: AdminAuth,
    State(state): State<crate::ApiState>,
    AdminJson(input): AdminJson<ClaudeSettingsUpdate>,
) -> Result<impl IntoResponse, AdminError> {
    let revision = gateway_admin::model::Revision::new(input.config_revision)
        .map_err(|_| AdminError::bad_request("configRevision 无效"))?;
    let current = state
        .admin
        .settings()
        .update_domain(
            &auth.context().mutation_context(),
            revision,
            gateway_admin::model::settings::DomainSettingsUpdate::ClaudePublicUrl(input.public_url),
        )
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(
            json!({"configRevision": current.config_revision.get(), "publicUrl": current.values.claude_public_url}),
        ),
    ))
}

async fn guard_settings(
    _auth: AdminAuth,
    State(state): State<crate::ApiState>,
) -> Result<impl IntoResponse, AdminError> {
    let current = state
        .admin
        .settings()
        .load()
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(json!({"configRevision": current.config_revision.get(),
        "config": super::prompt_guard::PromptGuardWire(current.values.prompt_guard), "retentionDays": current.values.usage_retention_days})),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GuardSettingsUpdate {
    config_revision: u64,
    config: super::prompt_guard::PromptGuardWire,
}

async fn update_guard_settings(
    auth: AdminAuth,
    State(state): State<crate::ApiState>,
    AdminJson(input): AdminJson<GuardSettingsUpdate>,
) -> Result<impl IntoResponse, AdminError> {
    let revision = gateway_admin::model::Revision::new(input.config_revision)
        .map_err(|_| AdminError::bad_request("configRevision 无效"))?;
    let mut validation = input.config.0.clone();
    if validation.review_api_key.is_none() {
        validation.review_api_key = state
            .admin
            .settings()
            .load()
            .await
            .map_err(map_admin_service_error)?
            .values
            .prompt_guard
            .review_api_key;
    }
    guard_control(&state)?
        .validate_config(&validation)
        .await
        .map_err(map_admin_service_error)?;
    let current = state
        .admin
        .settings()
        .update_domain(
            &auth.context().mutation_context(),
            revision,
            gateway_admin::model::settings::DomainSettingsUpdate::PromptGuard(Box::new(
                input.config.0,
            )),
        )
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(json!({"configRevision": current.config_revision.get(),
        "config": super::prompt_guard::PromptGuardWire(current.values.prompt_guard), "retentionDays": current.values.usage_retention_days})),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PrivacyRulesQuery {
    page: Option<usize>,
    page_size: Option<usize>,
    search: Option<String>,
    enabled: Option<bool>,
    matcher: Option<String>,
}

async fn privacy(
    _auth: AdminAuth,
    State(state): State<crate::ApiState>,
    AdminQuery(query): AdminQuery<PrivacyRulesQuery>,
) -> Result<impl IntoResponse, AdminError> {
    let runtime = state
        .claude_privacy
        .get()
        .ok_or_else(AdminError::internal)?;
    let mut health = runtime.health().await;
    let rules = privacy_rule_page(health.rules.take(), query)?;
    let mut body = privacy_health_body(health, &state)?;
    body["rules"] = rules;
    Ok(AdminResponse::new(StatusCode::OK, AdminEnvelope::ok(body)))
}

async fn privacy_status(
    _auth: AdminAuth,
    State(state): State<crate::ApiState>,
) -> Result<impl IntoResponse, AdminError> {
    let runtime = state
        .claude_privacy
        .get()
        .ok_or_else(AdminError::internal)?;
    let mut body = privacy_health_body(runtime.health().await, &state)?;
    body.as_object_mut()
        .expect("serialized privacy health")
        .remove("rules");
    Ok(AdminResponse::new(StatusCode::OK, AdminEnvelope::ok(body)))
}

async fn privacy_rules(
    _auth: AdminAuth,
    State(state): State<crate::ApiState>,
    AdminQuery(query): AdminQuery<PrivacyRulesQuery>,
) -> Result<impl IntoResponse, AdminError> {
    let runtime = state
        .claude_privacy
        .get()
        .ok_or_else(AdminError::internal)?;
    let rules = privacy_rule_page(runtime.rules_view(), query)?;
    Ok(AdminResponse::new(StatusCode::OK, AdminEnvelope::ok(rules)))
}

fn privacy_rule_page(
    mut rules: Option<gateway_veil::RulesView>,
    query: PrivacyRulesQuery,
) -> Result<serde_json::Value, AdminError> {
    let page = query.page.unwrap_or(1);
    let page_size = query.page_size.unwrap_or(20);
    if page == 0
        || page_size == 0
        || page_size > 100
        || page.saturating_mul(page_size) > 100_000
        || query
            .search
            .as_ref()
            .is_some_and(|s| s.len() > 256 || s.chars().any(char::is_control))
        || query
            .matcher
            .as_deref()
            .is_some_and(|s| !matches!(s, "regex" | "dictionary" | "ip"))
    {
        return Err(AdminError::bad_request("privacy.invalid_query"));
    }
    let search = query.search.as_deref().unwrap_or("").trim().to_lowercase();
    let mut total = 0;
    if let Some(rules) = &mut rules {
        // 生效规则取自同一次运行时快照；完整筛选后分页，词典内容和映射库始终不参与返回。
        rules.items.retain(|rule| {
            let matcher = match rule.matcher {
                gateway_veil::RuleMatcher::Regex => "regex",
                gateway_veil::RuleMatcher::Dictionary => "dictionary",
                gateway_veil::RuleMatcher::Ip => "ip",
            };
            query.enabled.is_none_or(|enabled| enabled == rule.enabled)
                && query
                    .matcher
                    .as_deref()
                    .is_none_or(|value| value == matcher)
                && (search.is_empty()
                    || [&rule.id, &rule.type_prefix]
                        .iter()
                        .any(|value| value.to_lowercase().contains(&search))
                    || rule
                        .pattern
                        .as_ref()
                        .is_some_and(|value| value.to_lowercase().contains(&search)))
        });
        total = rules.items.len();
        rules.items = std::mem::take(&mut rules.items)
            .into_iter()
            .skip((page - 1) * page_size)
            .take(page_size)
            .collect();
    }
    let mut body = serde_json::to_value(rules).map_err(|_| AdminError::internal())?;
    if !body.is_null() {
        body["total"] = json!(total);
        body["page"] = json!(page);
        body["pageSize"] = json!(page_size);
    }
    Ok(body)
}

fn privacy_health_body(
    health: gateway_veil::Health,
    state: &crate::ApiState,
) -> Result<serde_json::Value, AdminError> {
    let time = crate::time::TimePresenter::new(state.admin.timezone());
    let last_error_at = health
        .last_error_at
        .map(chrono::DateTime::<chrono::Utc>::from);
    let mut body = serde_json::to_value(health).map_err(|_| AdminError::internal())?;
    body["lastErrorAt"] = json!(last_error_at);
    // 时间保持带时区的事实值，展示格式由新管理端按所选语言决定。
    body["observedAt"] = json!(time.now());
    Ok(body)
}

async fn guard_record_page(
    _auth: AdminAuth,
    State(state): State<crate::ApiState>,
    AdminQuery(query): AdminQuery<gateway_admin::model::prompt_guard_records::PromptGuardQuery>,
) -> Result<impl IntoResponse, AdminError> {
    let page = state
        .admin
        .observability()
        .prompt_guard_record_page(query)
        .await
        .map_err(map_admin_service_error)?;
    let page = serde_json::to_value(page).map_err(|_| AdminError::internal())?;
    Ok(guard_list_response(page, &state))
}

async fn guard_records(
    _auth: AdminAuth,
    State(state): State<crate::ApiState>,
    AdminQuery(query): AdminQuery<gateway_admin::model::prompt_guard_records::PromptGuardQuery>,
) -> Result<impl IntoResponse, AdminError> {
    let page = state
        .admin
        .observability()
        .prompt_guard_records(query)
        .await
        .map_err(map_admin_service_error)?;
    let page = serde_json::to_value(page).map_err(|_| AdminError::internal())?;
    Ok(guard_list_response(page, &state))
}

fn guard_list_response(
    mut page: serde_json::Value,
    state: &crate::ApiState,
) -> AdminResponse<AdminEnvelope<serde_json::Value>> {
    let time = crate::time::TimePresenter::new(state.admin.timezone());
    if let Some(items) = page["items"].as_array_mut() {
        for item in items {
            item["startedAtDisplay"] = json!(time.rfc_display(item["startedAt"].as_str()));
            if let Some(workflow) = item["workflow"].as_object_mut() {
                // 列表只携带状态与操作版本，人工备注和操作者按详情读取。
                workflow.retain(|key, _| {
                    matches!(
                        key.as_str(),
                        "eventRequestId"
                            | "needsReview"
                            | "status"
                            | "revision"
                            | "restriction"
                            | "followupCount"
                    )
                });
            }
            // 列表只下发列表事实，完整命中、复审与策略版本通过详情按需读取。
            if let Some(assessment) = item["assessment"].as_object_mut() {
                // 类别列只需要名称，不把完整命中、匹配内容或复审证据带进列表；原因码用于日志说明处置来源。
                let names = assessment
                    .get("categories")
                    .and_then(serde_json::Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|category| {
                        category.get("category").and_then(serde_json::Value::as_str)
                    })
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                assessment.insert("categoryNames".to_owned(), json!(names));
                assessment.retain(|key, _| {
                    matches!(
                        key.as_str(),
                        "action"
                            | "wouldAction"
                            | "mode"
                            | "decisionScore"
                            | "coverage"
                            | "totalMs"
                            | "upstreamPolicy"
                            | "reasonCode"
                            | "categoryNames"
                    )
                });
            }
        }
    }
    page["recordingHealth"] = json!(state.health().observation_buffer_health());
    AdminResponse::new(StatusCode::OK, AdminEnvelope::ok(page))
}

async fn guard_record(
    _auth: AdminAuth,
    State(state): State<crate::ApiState>,
    axum::extract::Path(request_id): axum::extract::Path<String>,
) -> Result<impl IntoResponse, AdminError> {
    let end = chrono::Utc::now();
    // 精确请求 ID 不受页面默认时间窗限制，但仍使用既有鉴权、保留期与服务层校验。
    let query = gateway_admin::model::prompt_guard_records::PromptGuardQuery {
        start: end - chrono::Duration::hours(1),
        end,
        page: 1,
        page_size: 1,
        request_id: Some(request_id),
        client_key_id: None,
        protocol: None,
        model: None,
        action: None,
        processing_status: None,
        events_only: false,
        mode: None,
        category: None,
        policy_version: None,
        review_result: None,
        upstream_policy: None,
        origin: None,
        rule_id: None,
        min_score: None,
        max_score: None,
        include_charts: false,
        sort: None,
        restriction: None,
    };
    let record = state
        .admin
        .observability()
        .prompt_guard_records(query)
        .await
        .map_err(map_admin_service_error)?
        .items
        .into_iter()
        .next()
        .ok_or_else(|| AdminError::not_found("审查记录不存在"))?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(record),
    ))
}

async fn guard_policy(
    _auth: AdminAuth,
    State(state): State<crate::ApiState>,
) -> Result<impl IntoResponse, AdminError> {
    let policy = guard_control(&state)?
        .policy()
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(policy),
    ))
}

fn guard_control(
    state: &crate::ApiState,
) -> Result<&std::sync::Arc<dyn gateway_admin::ports::prompt_guard::PromptGuardControl>, AdminError>
{
    state
        .prompt_guard_control
        .get()
        .ok_or_else(AdminError::service_unavailable)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GuardEvaluation {
    text: String,
    origin: String,
}
async fn guard_evaluate(
    _auth: AdminAuth,
    State(state): State<crate::ApiState>,
    AdminJson(input): AdminJson<GuardEvaluation>,
) -> Result<impl IntoResponse, AdminError> {
    let result = guard_control(&state)?
        .evaluate(input.text, input.origin)
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(result),
    ))
}
async fn guard_candidates(
    _auth: AdminAuth,
    State(state): State<crate::ApiState>,
    AdminQuery(query): AdminQuery<gateway_admin::ports::prompt_guard::GuardListQuery>,
) -> Result<impl IntoResponse, AdminError> {
    let result = guard_control(&state)?
        .candidates(query)
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(result),
    ))
}
async fn guard_candidate_save(
    auth: AdminAuth,
    State(state): State<crate::ApiState>,
    AdminJson(input): AdminJson<gateway_admin::ports::prompt_guard::CandidateUpdate>,
) -> Result<impl IntoResponse, AdminError> {
    let result = guard_control(&state)?
        .save_candidate(&auth.context().mutation_context(), input)
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(result),
    ))
}
async fn guard_candidate_metadata(
    auth: AdminAuth,
    State(state): State<crate::ApiState>,
    AdminJson(input): AdminJson<gateway_admin::ports::prompt_guard::CandidateMetadataUpdate>,
) -> Result<impl IntoResponse, AdminError> {
    let result = guard_control(&state)?
        .update_published_metadata(&auth.context().mutation_context(), input)
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(result),
    ))
}

async fn guard_candidate_action(
    auth: AdminAuth,
    State(state): State<crate::ApiState>,
    AdminJson(input): AdminJson<gateway_admin::ports::prompt_guard::CandidateAction>,
) -> Result<impl IntoResponse, AdminError> {
    let result = guard_control(&state)?
        .candidate_action(&auth.context().mutation_context(), input)
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(result),
    ))
}
/// 与审查记录一致，按部署时区补充 `{field}_display`，前端不用浏览器时区自行格式化。
fn with_display_time(state: &crate::ApiState, page: &mut serde_json::Value, field: &str) {
    let time = crate::time::TimePresenter::new(state.admin.timezone());
    if let Some(items) = page["items"].as_array_mut() {
        for item in items {
            item[format!("{field}_display")] = json!(time.rfc_display(item[field].as_str()));
        }
    }
}
async fn guard_profiles(
    _auth: AdminAuth,
    State(state): State<crate::ApiState>,
    AdminQuery(query): AdminQuery<gateway_admin::ports::prompt_guard::GuardListQuery>,
) -> Result<impl IntoResponse, AdminError> {
    let mut result = guard_control(&state)?
        .profiles(query)
        .await
        .map_err(map_admin_service_error)?;
    with_display_time(&state, &mut result, "last_triggered_at");
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(result),
    ))
}
async fn guard_rule_stats(
    _auth: AdminAuth,
    State(state): State<crate::ApiState>,
    AdminQuery(query): AdminQuery<gateway_admin::ports::prompt_guard::GuardRuleStatsQuery>,
) -> Result<impl IntoResponse, AdminError> {
    let result = guard_control(&state)?
        .rule_stats(query)
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(result),
    ))
}
async fn guard_locks(
    _auth: AdminAuth,
    State(state): State<crate::ApiState>,
    AdminQuery(query): AdminQuery<gateway_admin::ports::prompt_guard::GuardListQuery>,
) -> Result<impl IntoResponse, AdminError> {
    let mut result = guard_control(&state)?
        .locks(query)
        .await
        .map_err(map_admin_service_error)?;
    with_display_time(&state, &mut result, "expires_at");
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(result),
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GuardRelease {
    id: i64,
    revision: i64,
    request_id: String,
    review_revision: i64,
    reason: String,
}
async fn guard_release(
    auth: AdminAuth,
    State(state): State<crate::ApiState>,
    AdminJson(input): AdminJson<GuardRelease>,
) -> Result<impl IntoResponse, AdminError> {
    guard_control(&state)?
        .dispose(
            &auth.context().mutation_context(),
            gateway_admin::ports::prompt_guard::GuardDisposition {
                targets: vec![gateway_admin::ports::prompt_guard::GuardDispositionTarget {
                    request_id: input.request_id,
                    revision: input.review_revision,
                    lock_id: Some(input.id),
                    lock_revision: Some(input.revision),
                }],
                action: "release".into(),
                reason: input.reason,
            },
        )
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(json!({"released":true})),
    ))
}

async fn guard_dispose(
    auth: AdminAuth,
    State(state): State<crate::ApiState>,
    AdminJson(input): AdminJson<gateway_admin::ports::prompt_guard::GuardDisposition>,
) -> Result<impl IntoResponse, AdminError> {
    guard_control(&state)?
        .dispose(&auth.context().mutation_context(), input)
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(json!({"processed": true})),
    ))
}

async fn guard_history(
    _auth: AdminAuth,
    State(state): State<crate::ApiState>,
    axum::extract::Path(request_id): axum::extract::Path<String>,
) -> Result<impl IntoResponse, AdminError> {
    let history = guard_control(&state)?
        .disposition_history(&request_id)
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(history),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ClientModelsQuery {
    key_id: String,
}

async fn client_models(
    _auth: AdminAuth,
    State(state): State<crate::ApiState>,
    AdminQuery(query): AdminQuery<ClientModelsQuery>,
) -> Result<impl IntoResponse, AdminError> {
    state
        .claude_privacy
        .get()
        .ok_or_else(AdminError::internal)?
        .ensure_ready()
        .map_err(|_| AdminError::service_unavailable())?;
    let key = gateway_core::policy::ClientApiKeyId::new(query.key_id)
        .map_err(|_| AdminError::bad_request("keyId 无效"))?;
    let models = state
        .execution
        .inspect_client_model_catalog(&key, "anthropic")
        .await
        .map_err(|error| match error.kind() {
            gateway_core::error::GatewayErrorKind::Unauthorized => {
                AdminError::not_found("Key 不存在")
            }
            gateway_core::error::GatewayErrorKind::PolicyDenied => AdminError::forbidden(),
            _ => AdminError::service_unavailable(),
        })?;
    let data = models
        .into_iter()
        .filter_map(|model| match model {
            gateway_core::routing::PublicModelDescriptor::Native { payload, .. }
                if payload.protocol() == "anthropic" =>
            {
                Some(
                    serde_json::from_slice::<serde_json::Value>(payload.body())
                        .map_err(|_| AdminError::internal()),
                )
            }
            _ => None,
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(json!({"models": data, "scope": "client_key", "keyId": key.as_str()})),
    ))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GuardRulesQuery {
    page: usize,
    page_size: usize,
    search: Option<String>,
    category: Option<String>,
    source: Option<String>,
    enabled: Option<bool>,
}

async fn guard_rules(
    _auth: AdminAuth,
    State(state): State<crate::ApiState>,
    AdminQuery(query): AdminQuery<GuardRulesQuery>,
) -> Result<impl IntoResponse, AdminError> {
    if query.page == 0
        || query.page_size == 0
        || query.page_size > 100
        || query.page.saturating_mul(query.page_size) > 100_000
        || query.search.as_ref().is_some_and(|s| s.len() > 256)
        || query.category.as_ref().is_some_and(|s| s.len() > 128)
        || query
            .source
            .as_deref()
            .is_some_and(|s| !matches!(s, "builtin" | "custom"))
    {
        return Err(AdminError::bad_request("规则分页或筛选条件无效"));
    }
    let mut policy = guard_control(&state)?
        .policy()
        .await
        .map_err(map_admin_service_error)?;
    let all = policy["rules"]
        .take()
        .as_array()
        .cloned()
        .ok_or_else(AdminError::internal)?;
    let categories: std::collections::BTreeSet<_> = all
        .iter()
        .filter_map(|rule| rule["category"].as_str().map(str::to_owned))
        .collect();
    let search = query.search.as_deref().unwrap_or("").trim().to_lowercase();
    // 规则目录来自同一次运行时快照；先对完整目录筛选，再分页，不在客户端筛当前页。
    let filtered: Vec<_> = all
        .into_iter()
        .filter(|rule| {
            query
                .enabled
                .is_none_or(|enabled| rule["enabled"].as_bool() == Some(enabled))
                && query
                    .category
                    .as_ref()
                    .is_none_or(|category| rule["category"].as_str() == Some(category))
                && query
                    .source
                    .as_ref()
                    .is_none_or(|source| rule["source"].as_str() == Some(source))
                && (search.is_empty()
                    || ["id", "name", "summary", "pattern"].iter().any(|field| {
                        rule[*field]
                            .as_str()
                            .is_some_and(|value| value.to_lowercase().contains(&search))
                    }))
        })
        .collect();
    let total = filtered.len();
    let items: Vec<_> = filtered
        .into_iter()
        .skip((query.page - 1) * query.page_size)
        .take(query.page_size)
        .collect();
    policy
        .as_object_mut()
        .ok_or_else(AdminError::internal)?
        .remove("rules");
    policy["items"] = json!(items);
    policy["total"] = json!(total);
    policy["categories"] = json!(categories);
    policy["page"] = json!(query.page);
    policy["pageSize"] = json!(query.page_size);
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(policy),
    ))
}

async fn guard_candidate(
    _auth: AdminAuth,
    State(state): State<crate::ApiState>,
    axum::extract::Path(id): axum::extract::Path<i64>,
) -> Result<impl IntoResponse, AdminError> {
    let value = guard_control(&state)?
        .candidate(id)
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(StatusCode::OK, AdminEnvelope::ok(value)))
}
