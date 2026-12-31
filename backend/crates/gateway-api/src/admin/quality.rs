//! 质量检测仅管理域可用。SSE 断线后先以数据库和在途回答恢复，再消费新增量。
use super::{
    AdminAuth, AdminEnvelope, AdminError, AdminJson, AdminQuery, AdminResponse,
    wire::map_admin_service_error as map,
};
use crate::auth::SessionState;
use axum::{
    Router,
    extract::{Path, State},
    http::StatusCode,
    response::{
        IntoResponse,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{get, post},
};
use gateway_admin::quality::{BankAction, DraftRequest, History, QualityChecks, Submission};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{convert::Infallible, sync::Arc};

pub(super) fn router<S: SessionState + Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/api/admin/quality-checks/options", get(options::<S>))
        .route("/api/admin/quality-checks/preview", post(preview::<S>))
        .route("/api/admin/quality-checks/resolve", post(resolve::<S>))
        .route(
            "/api/admin/quality-checks/tasks",
            post(submit::<S>).get(history::<S>),
        )
        .route("/api/admin/quality-checks/tasks/{id}", get(detail::<S>))
        .route(
            "/api/admin/quality-checks/tasks/{id}/events",
            get(events::<S>),
        )
        .route("/api/admin/quality-checks/tasks/{id}/stop", post(stop::<S>))
        .route("/api/admin/quality-checks/history", get(history::<S>))
        .route(
            "/api/admin/quality-checks/library",
            get(library::<S>).post(change::<S>),
        )
}
fn service<S: SessionState>(s: &S) -> Result<&Arc<QualityChecks>, AdminError> {
    s.admin_services()
        .quality()
        .ok_or_else(AdminError::forbidden)
}
fn ok<T: Serialize>(value: T) -> impl IntoResponse {
    AdminResponse::new(StatusCode::OK, AdminEnvelope::ok(value))
}
#[derive(Deserialize)]
struct Options {
    provider: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Detail {
    run_id: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    action: BankAction,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Resolve {
    submission_id: String,
}

async fn options<S: SessionState>(
    _auth: AdminAuth,
    State(s): State<S>,
    AdminQuery(q): AdminQuery<Options>,
) -> Result<impl IntoResponse, AdminError> {
    Ok(ok(service(&s)?.options(&q.provider).map_err(map)?))
}
async fn preview<S: SessionState>(
    _auth: AdminAuth,
    State(s): State<S>,
    AdminJson(q): AdminJson<DraftRequest>,
) -> Result<impl IntoResponse, AdminError> {
    Ok(ok(service(&s)?.preview(q).await.map_err(map)?))
}
async fn submit<S: SessionState>(
    _auth: AdminAuth,
    State(s): State<S>,
    AdminJson(q): AdminJson<Submission>,
) -> Result<impl IntoResponse, AdminError> {
    Ok(ok(service(&s)?.submit(q).await.map_err(map)?))
}
async fn resolve<S: SessionState>(
    _auth: AdminAuth,
    State(s): State<S>,
    AdminJson(q): AdminJson<Resolve>,
) -> Result<impl IntoResponse, AdminError> {
    Ok(ok(service(&s)?
        .resolve(&q.submission_id)
        .await
        .map_err(map)?))
}
async fn history<S: SessionState>(
    _auth: AdminAuth,
    State(s): State<S>,
    AdminQuery(q): AdminQuery<History>,
) -> Result<impl IntoResponse, AdminError> {
    Ok(ok(service(&s)?.store.history(q).await.map_err(map)?))
}
async fn detail<S: SessionState>(
    _auth: AdminAuth,
    State(s): State<S>,
    Path(id): Path<String>,
    AdminQuery(q): AdminQuery<Detail>,
) -> Result<impl IntoResponse, AdminError> {
    Ok(ok(service(&s)?
        .detail(&id, q.run_id.as_deref())
        .await
        .map_err(map)?))
}
async fn stop<S: SessionState>(
    _auth: AdminAuth,
    State(s): State<S>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, AdminError> {
    service(&s)?.stop(&id).map_err(map)?;
    Ok(ok(json!({"stopping":true})))
}
async fn library<S: SessionState>(
    _auth: AdminAuth,
    State(s): State<S>,
) -> Result<impl IntoResponse, AdminError> {
    Ok(ok(service(&s)?.bank.status()))
}
async fn change<S: SessionState>(
    _auth: AdminAuth,
    State(s): State<S>,
    AdminJson(q): AdminJson<Change>,
) -> Result<impl IntoResponse, AdminError> {
    Ok(ok(service(&s)?.bank.change(q.action).await.map_err(map)?))
}
async fn events<S: SessionState>(
    _auth: AdminAuth,
    State(s): State<S>,
    Path(id): Path<String>,
    AdminQuery(q): AdminQuery<Detail>,
) -> Result<impl IntoResponse, AdminError> {
    use futures::StreamExt;
    let checks = service(&s)?;
    let rx = checks.events(&id);
    let task = checks.detail(&id, q.run_id.as_deref()).await.map_err(map)?;
    let selected = task.run_id.clone();
    let first = futures::stream::once(async move {
        Ok::<_, Infallible>(
            Event::default().data(json!({"type":"snapshot","task":task}).to_string()),
        )
    });
    let stream = futures::stream::unfold((rx, selected), |(rx, selected)| async move {
        let mut rx = rx?;
        loop {
            let value = rx.recv().await.ok()?;
            if value.get("runId").is_some() && value["runId"].as_str() != selected.as_deref() {
                continue;
            }
            return Some((
                Ok(Event::default().data(value.to_string())),
                (Some(rx), selected),
            ));
        }
    });
    Ok(Sse::new(first.chain(stream)).keep_alive(KeepAlive::default()))
}
