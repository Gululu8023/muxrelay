//! Runtime settings、独立隐私配置与明文 Admin API Key wire

use crate::auth::SessionState;

use std::{collections::BTreeMap, fmt};

use axum::{
    Router,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use gateway_admin::model::settings::{
    ModelMappings as DomainModelMappings, ReplaceRuntimeSettings, RotationStrategy, RuntimeSettings,
};
use gateway_core::routing::{PublicModelId, UpstreamModelId};
use gateway_core::settings::QualityCheckTimeouts;
use serde::{Deserialize, Serialize};

use super::{
    AdminAuth, AdminEnvelope, AdminError, AdminJson, AdminQuery, AdminResponse,
    WireValidationError, wire::map_admin_service_error,
};

/// 客户端模型到上游模型的全局精确映射
pub type ModelMappings = BTreeMap<String, String>;
pub type ProviderRequestProfiles = BTreeMap<String, serde_json::Map<String, serde_json::Value>>;
pub type ProviderRequestProfileUpdates =
    BTreeMap<String, Option<serde_json::Map<String, serde_json::Value>>>;

// 旧客户端可省略新增项。显式 null 或小数不等于未填写。
fn provided_timeout<'de, D: serde::Deserializer<'de>>(value: D) -> Result<Option<u32>, D::Error> {
    u32::deserialize(value).map(Some)
}

/// HTTP 读写共用的设置字段；仅保留 wire 数值类型与命名
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSettingsFields {
    pub request_location_enabled: bool,
    pub request_location: gateway_core::account::RequestLocation,
    pub anthropic_model_mappings: BTreeMap<String, String>,
    pub refresh_margin_seconds: u64,
    pub refresh_concurrency: u64,
    pub max_concurrent_per_account: u64,
    pub max_waiting_per_key: u32,
    pub max_waiting_per_account: u32,
    pub key_queue_timeout_seconds: u32,
    pub account_queue_timeout_seconds: u32,
    pub switch_account_on_queue_failure: bool,
    pub max_retry_after_seconds: u32,
    #[serde(default, deserialize_with = "provided_timeout")]
    pub quality_check_first_response_timeout_seconds: Option<u32>,
    #[serde(default, deserialize_with = "provided_timeout")]
    pub quality_check_idle_timeout_seconds: Option<u32>,
    pub openai_guardian_reserved_concurrency: u32,
    pub openai_account_affinity: gateway_core::account::AccountAffinity,
    pub anthropic_account_affinity: gateway_core::account::AccountAffinity,
    pub max_account_rotations: u32,
    pub openai_session_affinity_ttl_hours: u32,
    pub anthropic_session_affinity_ttl_hours: u32,
    pub responses_max_decompressed_body_bytes: u64,
    pub smart_scheduling: gateway_core::account::SmartSchedulingConfig,
    pub quota_reset_window_weights: gateway_core::account::ResetWindowWeights,
    pub min_codex_desktop_version: Option<String>,
    pub min_codex_cli_version: Option<String>,
    pub min_claude_code_version: Option<String>,
    pub usage_retention_days: u64,
    pub ops_event_retention_days: u64,
    pub audit_retention_days: u64,
    pub account_warmup_enabled: bool,
    pub account_warmup_cron: String,
    pub account_warmup_model: Option<String>,
    #[serde(default)]
    pub anthropic_account_warmup_enabled: bool,
    #[serde(default)]
    pub anthropic_account_warmup_cron: String,
    #[serde(default)]
    pub anthropic_account_warmup_model: Option<String>,
    #[serde(default)]
    pub reset_credit_on_low_weekly_quota: bool,
    pub reset_credit_lead_minutes: u32,
    pub reset_credit_max_weekly_remaining_percent: Option<u32>,
}

/// 运行配置投影与设置页字段的聚合响应
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSettingsView {
    #[serde(flatten)]
    pub values: RuntimeSettingsFields,
    pub config_revision: u64,
    pub smart_scheduling_defaults: gateway_core::account::SmartSchedulingConfig,
    pub quota_reset_window_weights_defaults: gateway_core::account::ResetWindowWeights,
    pub provider_request_profiles: ProviderRequestProfiles,
    pub model_mappings: ModelMappings,
    pub rotation_strategy: String,
    pub updated_at: DateTime<Utc>,
    pub updated_at_display: String,
}

/// 原子替换全局运行参数的请求
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateRuntimeSettingsRequest {
    #[serde(flatten)]
    pub values: RuntimeSettingsFields,
    pub config_revision: u64,
    #[serde(default)]
    pub provider_request_profiles: ProviderRequestProfileUpdates,
    pub model_mappings: ModelMappings,
    pub rotation_strategy: String,
}

impl UpdateRuntimeSettingsRequest {
    /// 校验公共运行参数
    pub fn validate(&self) -> Result<(), WireValidationError> {
        validate_model_mappings(&self.model_mappings)?;
        if RotationStrategy::parse(&self.rotation_strategy).is_none() {
            return Err(WireValidationError::new("rotationStrategy"));
        }
        self.values
            .clone()
            .into_values(Default::default())
            .map(|_| ())
    }

    fn into_command(
        self,
        timeouts: QualityCheckTimeouts,
    ) -> Result<ReplaceRuntimeSettings, WireValidationError> {
        validate_model_mappings(&self.model_mappings)?;
        let request_profile_updates =
            normalize_request_profile_updates(self.provider_request_profiles)?;
        Ok(ReplaceRuntimeSettings {
            expected_revision: gateway_admin::model::Revision::new(self.config_revision)
                .map_err(|_| WireValidationError::new("configRevision"))?,
            request_profile_updates,
            model_mappings: domain_model_mappings(self.model_mappings)?,
            rotation_strategy: RotationStrategy::parse(&self.rotation_strategy)
                .ok_or_else(|| WireValidationError::new("rotationStrategy"))?,
            values: self.values.into_values(timeouts)?,
        })
    }
}

impl From<(RuntimeSettings, crate::time::TimePresenter)> for RuntimeSettingsView {
    fn from((settings, time): (RuntimeSettings, crate::time::TimePresenter)) -> Self {
        let provider_request_profiles = settings
            .request_profiles
            .into_iter()
            .map(|(provider, profile)| (provider.as_str().to_owned(), profile.into_inner()))
            .collect::<ProviderRequestProfiles>();
        Self {
            config_revision: settings.config_revision.get(),
            provider_request_profiles,
            model_mappings: wire_model_mappings(settings.model_mappings),
            smart_scheduling_defaults: gateway_core::account::SmartSchedulingConfig::default(),
            quota_reset_window_weights_defaults: gateway_core::account::ResetWindowWeights::default(
            ),
            rotation_strategy: settings.rotation_strategy.as_str().to_owned(),
            updated_at_display: time.datetime(&settings.updated_at),
            updated_at: settings.updated_at,
            values: settings.values.into(),
        }
    }
}

/// 管理 API Key 状态；状态读取不回显完整值
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminApiKeyStatus {
    pub exists: bool,
}

/// 管理 API Key 重新生成响应
#[derive(Serialize)]
pub struct RegeneratedAdminApiKey {
    pub key: String,
}

impl fmt::Debug for RegeneratedAdminApiKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RegeneratedAdminApiKey")
            .field("key", &"[REDACTED]")
            .finish()
    }
}

/// 管理 API Key 删除响应
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DeletedAdminApiKey {
    pub message: &'static str,
}

impl Default for DeletedAdminApiKey {
    fn default() -> Self {
        Self {
            message: "Admin API key deleted",
        }
    }
}

/// 构造固定 GET/POST 设置路由
pub fn router<S>() -> Router<S>
where
    S: SessionState + Clone + Send + Sync + 'static,
{
    Router::new()
        .route("/api/admin/settings/pricing", get(pricing::<S>))
        .route("/api/admin/settings/pricing/model", get(pricing_model::<S>))
        .route(
            "/api/admin/settings/pricing/update",
            post(update_pricing::<S>),
        )
        .route(
            "/api/admin/settings/pricing/sync/preview",
            post(preview_pricing_sync::<S>),
        )
        .route("/api/admin/settings/pricing/sync", post(sync_pricing::<S>))
        .route("/api/admin/settings", get(settings::<S>))
        .route(
            "/api/admin/settings/location/detect",
            post(detect_location::<S>),
        )
        .route(
            "/api/admin/settings/client-profiles/{provider}",
            get(client_profile_options::<S>),
        )
        .route(
            "/api/admin/settings/client-profiles/{provider}/preview",
            post(preview_client_profile::<S>),
        )
        .route("/api/admin/settings/update", post(update_settings::<S>))
        .route(
            "/api/admin/settings/admin-api-key",
            get(admin_api_key_status::<S>),
        )
        .route(
            "/api/admin/settings/admin-api-key/delete",
            post(delete_admin_api_key::<S>),
        )
        .route(
            "/api/admin/settings/admin-api-key/regenerate",
            post(regenerate_admin_api_key::<S>),
        )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PricingUpdateRequest {
    config_revision: u64,
    provider: String,
    models: Vec<String>,
    change: PricingChangeRequest,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
enum PricingChangeRequest {
    Replace {
        pricing: gateway_core::metering::ModelPriceOverride,
    },
    Multiplier {
        #[serde(rename = "multiplierBps")]
        multiplier_bps: u32,
    },
    Reset {},
    Delete {},
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PricingListQuery {
    page: usize,
    page_size: usize,
    provider: Option<String>,
    search: Option<String>,
    source: Option<String>,
}
impl PricingListQuery {
    fn validate(&self) -> Result<(), AdminError> {
        if self.page == 0
            || self.page_size == 0
            || self.page_size > 100
            || self.page.saturating_mul(self.page_size) > 100_000
            || self.provider.as_ref().is_some_and(|v| v.len() > 128)
            || self.search.as_ref().is_some_and(|v| v.len() > 128)
            || self
                .source
                .as_deref()
                .is_some_and(|v| !matches!(v, "builtin" | "synced" | "manual"))
        {
            return Err(AdminError::bad_request("pricing.invalid_query"));
        }
        Ok(())
    }
    fn matches(&self, provider: &str, model: &str, source: &str) -> bool {
        self.provider.as_deref().is_none_or(|v| v == provider)
            && self.source.as_deref().is_none_or(|v| v == source)
            && self
                .search
                .as_ref()
                .is_none_or(|v| model.to_lowercase().contains(&v.trim().to_lowercase()))
    }
}

fn pricing_source(
    catalog: &gateway_admin::model::pricing::PricingCatalog,
    provider: &str,
    model: &str,
) -> &'static str {
    if catalog
        .overrides
        .get(provider)
        .is_some_and(|models| models.contains_key(model))
    {
        "manual"
    } else if catalog
        .synced
        .get(provider)
        .is_some_and(|models| models.contains_key(model))
    {
        "synced"
    } else {
        "builtin"
    }
}

async fn pricing<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<PricingListQuery>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    query.validate()?;
    let directory = state
        .admin_services()
        .settings()
        .pricing_directory()
        .await
        .map_err(map_service_error)?;
    let catalog = &directory.catalog;
    let mut rows = Vec::new();
    for (provider, models) in &directory.prices {
        for (model, pricing) in models {
            let source = pricing_source(catalog, provider, model);
            if query.matches(provider, model, source) {
                rows.push((provider, model, pricing, source));
            }
        }
    }
    // 先对完整目录筛选和分页，只为当前页构建展示 JSON；档位详情仍按需读取。
    let total = rows.len();
    let items: Vec<_> = rows.into_iter().skip((query.page - 1) * query.page_size).take(query.page_size)
        .map(|(provider, model, pricing, source)| serde_json::json!({
            "id": format!("{provider}:{model}"), "provider": provider, "model": model,
            "source": source, "standard": pricing.bands.get("standard"),
            "cacheWritePrices": directory.cache_write_prices.get(provider).and_then(|models| models.get(model)),
            "sourceStandard": (source == "manual").then(|| directory.source_prices.get(provider)
                .and_then(|models| models.get(model)).and_then(|pricing| pricing.bands.get("standard"))).flatten(),
            "multiplierBps": pricing.multiplier_bps, "image": pricing.bands.contains_key("image"),
            "deletable": !catalog.defaults.get(provider).is_some_and(|models| models.contains_key(model)),
        })).collect();
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(serde_json::json!({
            "items": items, "total": total, "page": query.page, "pageSize": query.page_size,
            "configRevision": catalog.config_revision, "syncedAt": catalog.synced_at,
            "providers": catalog.defaults.keys().collect::<Vec<_>>(),
        })),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PricingModelQuery {
    provider: String,
    model: String,
}

async fn pricing_model<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<PricingModelQuery>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let directory = state
        .admin_services()
        .settings()
        .pricing_directory()
        .await
        .map_err(map_service_error)?;
    let catalog = &directory.catalog;
    let price = directory
        .prices
        .get(&query.provider)
        .and_then(|models| models.get(&query.model))
        .ok_or_else(|| AdminError::not_found("pricing.model_not_found"))?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(serde_json::json!({
            "configRevision": catalog.config_revision, "provider": query.provider, "model": query.model,
            "pricing": price,
            "sourcePricing": directory.source_prices.get(&query.provider).and_then(|models| models.get(&query.model)),
            "override": catalog.overrides.get(&query.provider).and_then(|models| models.get(&query.model)),
            "deletable": !catalog.defaults.get(&query.provider).is_some_and(|models| models.contains_key(&query.model)),
        })),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PricingPreviewRequest {
    query: PricingListQuery,
    preview: Option<gateway_admin::model::pricing::PricingSyncPreview>,
}
async fn preview_pricing_sync<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminJson(request): AdminJson<PricingPreviewRequest>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    request.query.validate()?;
    let preview = match request.preview {
        Some(value) => value,
        None => state
            .admin_services()
            .settings()
            .preview_pricing_sync()
            .await
            .map_err(map_service_error)?,
    };
    let catalog = state
        .admin_services()
        .settings()
        .pricing()
        .await
        .map_err(map_service_error)?;
    let mut rows = Vec::new();
    let providers: std::collections::BTreeSet<_> =
        preview.prices.keys().chain(catalog.synced.keys()).collect();
    for provider in providers {
        if !catalog.defaults.contains_key(provider) {
            continue;
        }
        let models: std::collections::BTreeSet<_> = preview
            .prices
            .get(provider)
            .into_iter()
            .flat_map(|v| v.keys())
            .chain(
                catalog
                    .synced
                    .get(provider)
                    .into_iter()
                    .flat_map(|v| v.keys()),
            )
            .collect();
        for model in models {
            let before = catalog.synced.get(provider).and_then(|v| v.get(model));
            let after = preview.prices.get(provider).and_then(|v| v.get(model));
            let source = pricing_source(&catalog, provider, model);
            if before != after && request.query.matches(provider, model, source) {
                rows.push(serde_json::json!({
                    "id": format!("{provider}:{model}"), "provider": provider, "model": model,
                    "before": before, "after": after, "hasOverride": source == "manual",
                }));
            }
        }
    }
    let total = rows.len();
    // 从完整差异集合生成跨页选择名单，不能将当前页或来源全目录当作可同步集合。
    // 同步只更新来源价目；人工覆盖仍按档位优先，不能因此屏蔽同模型的其他来源档位。
    let selectable: Vec<_> = rows.iter().map(|row|
        serde_json::json!({ "id": row["id"], "provider": row["provider"], "model": row["model"] })).collect();
    let items: Vec<_> = rows
        .into_iter()
        .skip((request.query.page - 1) * request.query.page_size)
        .take(request.query.page_size)
        .collect();
    // 客户端携带的预览仅用于翻页；提交时仍重新获取来源并完整比对，不能凭此写入任意价格。
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(serde_json::json!({
            "preview": preview, "items": items, "total": total, "selectable": selectable,
            "page": request.query.page, "pageSize": request.query.page_size,
            "configRevision": catalog.config_revision,
        })),
    ))
}

async fn sync_pricing<S>(
    auth: AdminAuth,
    State(state): State<S>,
    AdminJson(command): AdminJson<gateway_admin::model::pricing::SyncPricing>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let revision = state
        .admin_services()
        .settings()
        .sync_pricing(&auth.context().mutation_context(), command)
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(serde_json::json!({"saved": true, "configRevision": revision.get()})),
    ))
}

async fn update_pricing<S>(
    auth: AdminAuth,
    State(state): State<S>,
    AdminJson(request): AdminJson<PricingUpdateRequest>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    use gateway_admin::model::pricing::{PricingChange, UpdatePricing};
    let change = match request.change {
        PricingChangeRequest::Replace { pricing } => PricingChange::Replace(pricing),
        PricingChangeRequest::Multiplier { multiplier_bps } => {
            PricingChange::Multiplier(multiplier_bps)
        }
        PricingChangeRequest::Reset {} => PricingChange::Reset,
        PricingChangeRequest::Delete {} => PricingChange::Delete,
    };
    let revision = state
        .admin_services()
        .settings()
        .update_pricing(
            &auth.context().mutation_context(),
            UpdatePricing {
                config_revision: request.config_revision,
                provider: request.provider,
                models: request.models,
                change,
            },
        )
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(serde_json::json!({"saved": true, "configRevision": revision.get()})),
    ))
}

async fn settings<S>(
    _auth: AdminAuth,
    State(state): State<S>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let time = crate::time::TimePresenter::new(state.admin_services().timezone());
    let result = state
        .admin_services()
        .settings()
        .load()
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(RuntimeSettingsView::from((result, time))),
    ))
}

async fn update_settings<S>(
    auth: AdminAuth,
    State(state): State<S>,
    AdminJson(request): AdminJson<UpdateRuntimeSettingsRequest>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let time = crate::time::TimePresenter::new(state.admin_services().timezone());
    let current = state
        .admin_services()
        .settings()
        .load()
        .await
        .map_err(map_service_error)?;
    // 旧页面未提交的超时值沿用当前配置，同样受原始 revision 保护。
    let mut command = request
        .into_command(current.values.quality_check_timeouts)
        .map_err(map_wire_error)?;
    // 迁出的领域只由专项命令更新，通用页面不能用旧快照覆盖它们；replace 仍校验原 revision。
    command.values.prompt_guard = current.values.prompt_guard;
    command.values.claude_public_url = current.values.claude_public_url;
    let result = state
        .admin_services()
        .settings()
        .replace(&auth.context().mutation_context(), command)
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(RuntimeSettingsView::from((result, time))),
    ))
}

async fn admin_api_key_status<S>(
    _auth: AdminAuth,
    State(state): State<S>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let exists = state
        .admin_services()
        .settings()
        .admin_api_key_exists()
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(AdminApiKeyStatus { exists }),
    ))
}

async fn regenerate_admin_api_key<S>(
    auth: AdminAuth,
    State(state): State<S>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let result = state
        .admin_services()
        .settings()
        .regenerate_admin_api_key(&auth.context().mutation_context())
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(RegeneratedAdminApiKey {
            key: result.key.expose_for_response().to_owned(),
        }),
    ))
}

async fn delete_admin_api_key<S>(
    auth: AdminAuth,
    State(state): State<S>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    state
        .admin_services()
        .settings()
        .delete_admin_api_key(&auth.context().mutation_context())
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(DeletedAdminApiKey::default()),
    ))
}

fn validate_model_mappings(mappings: &ModelMappings) -> Result<(), WireValidationError> {
    gateway_admin::model::settings::validate_model_mappings(
        mappings
            .iter()
            .map(|(requested, upstream)| (requested.as_str(), upstream.as_str())),
    )
    .map_err(|_| WireValidationError::new("modelMappings"))
}

fn domain_model_mappings(
    mappings: ModelMappings,
) -> Result<DomainModelMappings, WireValidationError> {
    mappings
        .into_iter()
        .map(|(requested, upstream)| {
            Ok((
                PublicModelId::new(requested)
                    .map_err(|_| WireValidationError::new("modelMappings"))?,
                UpstreamModelId::new(upstream)
                    .map_err(|_| WireValidationError::new("modelMappings"))?,
            ))
        })
        .collect()
}

fn wire_model_mappings(mappings: DomainModelMappings) -> ModelMappings {
    mappings
        .into_iter()
        .map(|(requested, upstream)| (requested.to_string(), upstream.to_string()))
        .collect()
}

fn map_wire_error(error: WireValidationError) -> AdminError {
    let message = match error.field() {
        "settingsRefreshConcurrencyOverflow" => "刷新并发数不合法".to_owned(),
        "settingsMaxConcurrencyOverflow" => "单账号并发上限不合法".to_owned(),
        "settingsUsageRetentionOverflow" => "用量记录保留天数不合法".to_owned(),
        "settingsOpsRetentionOverflow" => "运维事件保留天数不合法".to_owned(),
        "settingsAuditRetentionOverflow" => "审计记录保留天数不合法".to_owned(),
        "requestLocation" => "请求位置的国家代码、地区或城市不合法".to_owned(),
        "providerRequestProfiles" => "服务商客户端身份配置无效或字段冲突".to_owned(),
        "minCodexDesktopVersion" => "Codex Desktop 最低版本格式不合法".to_owned(),
        "minCodexCliVersion" => "Codex CLI 最低版本格式不合法".to_owned(),
        field => format!("{field} 字段不合法"),
    };
    AdminError::bad_request(message)
}

fn map_service_error(error: gateway_admin::model::AdminError) -> AdminError {
    map_admin_service_error(error)
}

fn normalize_request_profile_updates(
    profiles: ProviderRequestProfileUpdates,
) -> Result<gateway_admin::model::settings::ProviderRequestProfileUpdates, WireValidationError> {
    profiles
        .into_iter()
        .map(|(provider, profile)| {
            let provider = gateway_core::routing::ProviderKind::new(provider)
                .map_err(|_| WireValidationError::new("providerRequestProfiles"))?;
            Ok((
                provider,
                profile.map(gateway_core::account::OpaqueProviderData::new),
            ))
        })
        .collect()
}

async fn detect_location<S>(
    _auth: AdminAuth,
    State(state): State<S>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let result = state
        .admin_services()
        .proxies()
        .probe(gateway_admin::ports::proxy::ProbeRoute::Direct, true)
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(result.location),
    ))
}

async fn client_profile_options<S>(
    _auth: AdminAuth,
    Path(provider): Path<String>,
    State(state): State<S>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let result = state
        .admin_services()
        .settings()
        .client_profile_options(&provider)
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(client_profile_preview_view(
            result.into_inner(),
            crate::time::TimePresenter::new(state.admin_services().timezone()),
        )),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClientProfilePreviewRequest {
    configuration: Option<serde_json::Map<String, serde_json::Value>>,
}

async fn preview_client_profile<S>(
    _auth: AdminAuth,
    Path(provider): Path<String>,
    State(state): State<S>,
    AdminJson(request): AdminJson<ClientProfilePreviewRequest>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let configuration = request
        .configuration
        .map(gateway_core::account::OpaqueProviderData::new);
    let result = state
        .admin_services()
        .settings()
        .preview_client_profile(&provider, configuration.as_ref())
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(client_profile_preview_view(
            result.into_inner(),
            crate::time::TimePresenter::new(state.admin_services().timezone()),
        )),
    ))
}

fn client_profile_preview_view(
    mut profile: serde_json::Map<String, serde_json::Value>,
    time: crate::time::TimePresenter,
) -> serde_json::Map<String, serde_json::Value> {
    for (raw, display) in [
        ("verifiedAt", "verifiedAtDisplay"),
        ("checkedAt", "checkedAtDisplay"),
    ] {
        let value = time.rfc_display(profile.get(raw).and_then(serde_json::Value::as_str));
        profile.insert(display.to_owned(), serde_json::json!(value));
    }
    profile
}

impl RuntimeSettingsFields {
    fn into_values(
        self,
        timeouts: QualityCheckTimeouts,
    ) -> Result<gateway_admin::model::settings::RuntimeSettingsValues, WireValidationError> {
        let values = gateway_admin::model::settings::RuntimeSettingsValues {
            // 专项领域不进入通用 wire；handler 以当前值补全后仍使用原 revision 做 CAS。
            prompt_guard: Default::default(),
            claude_public_url: String::new(),
            codex_privacy_policy: Default::default(),
            request_location_enabled: self.request_location_enabled,
            anthropic_model_mappings: self.anthropic_model_mappings,
            request_location: self
                .request_location
                .normalized()
                .map_err(|_| WireValidationError::new("requestLocation"))?,
            refresh_margin_seconds: self.refresh_margin_seconds,
            refresh_concurrency: u32::try_from(self.refresh_concurrency)
                .map_err(|_| WireValidationError::new("settingsRefreshConcurrencyOverflow"))?,
            max_concurrent_per_account: u32::try_from(self.max_concurrent_per_account)
                .map_err(|_| WireValidationError::new("settingsMaxConcurrencyOverflow"))?,
            max_waiting_per_key: self.max_waiting_per_key,
            max_waiting_per_account: self.max_waiting_per_account,
            key_queue_timeout_seconds: self.key_queue_timeout_seconds,
            account_queue_timeout_seconds: self.account_queue_timeout_seconds,
            switch_account_on_queue_failure: self.switch_account_on_queue_failure,
            max_retry_after_seconds: self.max_retry_after_seconds,
            quality_check_timeouts: QualityCheckTimeouts {
                first_response_seconds: self
                    .quality_check_first_response_timeout_seconds
                    .unwrap_or(timeouts.first_response_seconds),
                idle_seconds: self
                    .quality_check_idle_timeout_seconds
                    .unwrap_or(timeouts.idle_seconds),
            },
            openai_guardian_reserved_concurrency: self.openai_guardian_reserved_concurrency,
            openai_account_affinity: self.openai_account_affinity,
            anthropic_account_affinity: self.anthropic_account_affinity,
            max_account_rotations: self.max_account_rotations,
            openai_session_affinity_ttl_hours: self.openai_session_affinity_ttl_hours,
            anthropic_session_affinity_ttl_hours: self.anthropic_session_affinity_ttl_hours,
            responses_max_decompressed_body_bytes: self.responses_max_decompressed_body_bytes,
            smart_scheduling: self.smart_scheduling,
            quota_reset_window_weights: self.quota_reset_window_weights,
            min_codex_desktop_version: self.min_codex_desktop_version,
            min_codex_cli_version: self.min_codex_cli_version,
            min_claude_code_version: self.min_claude_code_version,
            usage_retention_days: u32::try_from(self.usage_retention_days)
                .map_err(|_| WireValidationError::new("settingsUsageRetentionOverflow"))?,
            ops_event_retention_days: u32::try_from(self.ops_event_retention_days)
                .map_err(|_| WireValidationError::new("settingsOpsRetentionOverflow"))?,
            audit_retention_days: u32::try_from(self.audit_retention_days)
                .map_err(|_| WireValidationError::new("settingsAuditRetentionOverflow"))?,
            account_warmup_enabled: self.account_warmup_enabled,
            account_warmup_cron: self.account_warmup_cron,
            account_warmup_model: self.account_warmup_model,
            anthropic_account_warmup_enabled: self.anthropic_account_warmup_enabled,
            anthropic_account_warmup_cron: self.anthropic_account_warmup_cron,
            anthropic_account_warmup_model: self.anthropic_account_warmup_model,
            reset_credit_on_low_weekly_quota: self.reset_credit_on_low_weekly_quota,
            reset_credit_lead_minutes: self.reset_credit_lead_minutes,
            reset_credit_max_weekly_remaining_percent: self
                .reset_credit_max_weekly_remaining_percent,
        };
        values.validate().map_err(settings_validation_error)?;
        Ok(values)
    }
}

impl From<gateway_admin::model::settings::RuntimeSettingsValues> for RuntimeSettingsFields {
    fn from(settings: gateway_admin::model::settings::RuntimeSettingsValues) -> Self {
        crate::admin::settings::RuntimeSettingsFields {
            request_location_enabled: settings.request_location_enabled,
            request_location: settings.request_location,
            anthropic_model_mappings: settings.anthropic_model_mappings,
            refresh_margin_seconds: settings.refresh_margin_seconds,
            refresh_concurrency: u64::from(settings.refresh_concurrency),
            max_concurrent_per_account: u64::from(settings.max_concurrent_per_account),
            max_waiting_per_key: settings.max_waiting_per_key,
            max_waiting_per_account: settings.max_waiting_per_account,
            key_queue_timeout_seconds: settings.key_queue_timeout_seconds,
            account_queue_timeout_seconds: settings.account_queue_timeout_seconds,
            switch_account_on_queue_failure: settings.switch_account_on_queue_failure,
            max_retry_after_seconds: settings.max_retry_after_seconds,
            quality_check_first_response_timeout_seconds: Some(
                settings.quality_check_timeouts.first_response_seconds,
            ),
            quality_check_idle_timeout_seconds: Some(settings.quality_check_timeouts.idle_seconds),
            openai_guardian_reserved_concurrency: settings.openai_guardian_reserved_concurrency,
            openai_account_affinity: settings.openai_account_affinity,
            anthropic_account_affinity: settings.anthropic_account_affinity,
            max_account_rotations: settings.max_account_rotations,
            openai_session_affinity_ttl_hours: settings.openai_session_affinity_ttl_hours,
            anthropic_session_affinity_ttl_hours: settings.anthropic_session_affinity_ttl_hours,
            responses_max_decompressed_body_bytes: settings.responses_max_decompressed_body_bytes,
            smart_scheduling: settings.smart_scheduling,
            quota_reset_window_weights: settings.quota_reset_window_weights,
            min_codex_desktop_version: settings.min_codex_desktop_version,
            min_codex_cli_version: settings.min_codex_cli_version,
            min_claude_code_version: settings.min_claude_code_version,
            usage_retention_days: u64::from(settings.usage_retention_days),
            ops_event_retention_days: u64::from(settings.ops_event_retention_days),
            audit_retention_days: u64::from(settings.audit_retention_days),
            account_warmup_enabled: settings.account_warmup_enabled,
            account_warmup_cron: settings.account_warmup_cron,
            account_warmup_model: settings.account_warmup_model,
            anthropic_account_warmup_enabled: settings.anthropic_account_warmup_enabled,
            anthropic_account_warmup_cron: settings.anthropic_account_warmup_cron,
            anthropic_account_warmup_model: settings.anthropic_account_warmup_model,
            reset_credit_on_low_weekly_quota: settings.reset_credit_on_low_weekly_quota,
            reset_credit_lead_minutes: settings.reset_credit_lead_minutes,
            reset_credit_max_weekly_remaining_percent: settings
                .reset_credit_max_weekly_remaining_percent,
        }
    }
}

fn settings_validation_error(field: &'static str) -> WireValidationError {
    WireValidationError::new(match field {
        "account_warmup_enabled" => "accountWarmupEnabled",
        "account_warmup_model" => "accountWarmupModel",
        "reset_credit_lead_minutes" => "resetCreditLeadMinutes",
        "reset_credit_max_weekly_remaining_percent" => "resetCreditMaxWeeklyRemainingPercent",
        "account_warmup_cron" => "accountWarmupCron",
        "anthropic_account_warmup_cron" => "anthropicAccountWarmupCron",
        "anthropic_account_warmup_model" => "anthropicAccountWarmupModel",
        "audit_retention_days" => "auditRetentionDays",
        "key_queue_timeout_seconds" => "keyQueueTimeoutSeconds",
        "account_queue_timeout_seconds" => "accountQueueTimeoutSeconds",
        "quality_check_first_response_timeout_seconds" => "qualityCheckFirstResponseTimeoutSeconds",
        "quality_check_idle_timeout_seconds" => "qualityCheckIdleTimeoutSeconds",
        "max_account_rotations" => "maxAccountRotations",
        "max_concurrent_per_account" => "maxConcurrentPerAccount",
        "max_waiting_per_account" => "maxWaitingPerAccount",
        "max_waiting_per_key" => "maxWaitingPerKey",
        "min_codex_cli_version" => "minCodexCliVersion",
        "min_claude_code_version" => "minClaudeCodeVersion",
        "min_codex_desktop_version" => "minCodexDesktopVersion",
        "openai_account_affinity" => "openaiAccountAffinity",
        "anthropic_account_affinity" => "anthropicAccountAffinity",
        "anthropic_session_affinity_ttl_hours" => "anthropicSessionAffinityTtlHours",
        "openai_guardian_reserved_concurrency" => "openaiGuardianReservedConcurrency",
        "openai_session_affinity_ttl_hours" => "openaiSessionAffinityTtlHours",
        "ops_event_retention_days" => "opsEventRetentionDays",
        "refresh_concurrency" => "refreshConcurrency",
        "refresh_margin_seconds" => "refreshMarginSeconds",
        "request_location" => "requestLocation",
        "request_location_enabled" => "requestLocationEnabled",
        "responses_max_decompressed_body_bytes" => "responsesMaxDecompressedBodyBytes",
        "smart_scheduling" => "smartScheduling",
        "usage_retention_days" => "usageRetentionDays",
        _ => "settings",
    })
}
