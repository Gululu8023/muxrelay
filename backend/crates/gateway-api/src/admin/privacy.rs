//! 隐私专项 HTTP 合同；不接受系统设置的全局编辑版本。

use axum::{
    Router,
    extract::State,
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
};
use gateway_admin::model::Revision;
use gateway_core::settings::privacy::{CodexPrivacyPolicy, PrivacyPreviewRequest};
use serde::{Deserialize, Serialize};

use super::{AdminAuth, AdminEnvelope, AdminError, AdminJson, AdminResponse};
use crate::auth::SessionState;

pub fn router<S>() -> Router<S>
where
    S: SessionState + Clone + Send + Sync + 'static,
{
    Router::new()
        .route("/api/admin/privacy/codex", get(load::<S>).post(save::<S>))
        .route("/api/admin/privacy/codex/preview", post(preview::<S>))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PrivacyView {
    revision: u64,
    config_revision: u64,
    policy: CodexPrivacyPolicy,
}

impl From<gateway_admin::model::privacy::PrivacySettings> for PrivacyView {
    fn from(value: gateway_admin::model::privacy::PrivacySettings) -> Self {
        Self {
            revision: value.revision.get(),
            config_revision: value.config_revision.get(),
            policy: value.policy,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SavePrivacy {
    revision: u64,
    policy: CodexPrivacyPolicy,
}

async fn load<S>(_auth: AdminAuth, State(state): State<S>) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let value = state
        .admin_services()
        .privacy()
        .load()
        .await
        .map_err(super::wire::map_admin_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(PrivacyView::from(value)),
    ))
}

async fn save<S>(
    auth: AdminAuth,
    State(state): State<S>,
    AdminJson(input): AdminJson<SavePrivacy>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let revision = Revision::new(input.revision)
        .map_err(|_| AdminError::bad_request("privacy.invalid_revision"))?;
    let value = state
        .admin_services()
        .privacy()
        .save(&auth.context().mutation_context(), revision, input.policy)
        .await
        .map_err(super::wire::map_admin_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(PrivacyView::from(value)),
    ))
}

async fn preview<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminJson(input): AdminJson<PrivacyPreviewRequest>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let value = state
        .admin_services()
        .privacy()
        .preview(input)
        .await
        .map_err(super::wire::map_admin_service_error)?;
    Ok(AdminResponse::new(StatusCode::OK, AdminEnvelope::ok(value)))
}
