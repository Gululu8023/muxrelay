//! 管理审计查询及 HTTP 失败边界；从不读取请求正文、查询字符串或认证头。
use super::{
    AdminAuth, AdminEnvelope, AdminError, AdminQuery, AdminResponse, wire::map_admin_service_error,
};
use crate::auth::SessionState;
use axum::{
    Router,
    extract::{FromRequestParts, MatchedPath, Path, Request, State},
    http::{Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::get,
};

pub(super) fn router<S>() -> Router<S>
where
    S: SessionState + Clone + Send + Sync + 'static,
{
    Router::new()
        .route("/api/admin/audit", get(list::<S>))
        .route("/api/admin/audit/{id}", get(detail::<S>))
}
async fn list<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<gateway_admin::model::audit::AuditQuery>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let result = state
        .admin_services()
        .auth()
        .audit_events(query)
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(result),
    ))
}
async fn detail<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let result = state
        .admin_services()
        .auth()
        .audit_detail(&id)
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(result),
    ))
}

pub(crate) async fn record_failed_command<S>(
    State(state): State<S>,
    request: Request,
    next: Next,
) -> Response
where
    S: SessionState + Clone + Send + Sync + 'static,
{
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map(|path| path.as_str().to_owned());
    let Some(route) = route.filter(|path| path.starts_with("/api/admin/") && !path.contains('*'))
    else {
        return next.run(request).await;
    };
    if request.method() != Method::POST {
        return next.run(request).await;
    }
    let (mut parts, body) = request.into_parts();
    let auth = match AdminAuth::from_request_parts(&mut parts, &state).await {
        Ok(auth) => auth,
        Err(error) => return super::no_store(error.into_response()).await,
    };
    let context = auth.context().mutation_context();
    // 复用同次请求的已验证身份，避免处理器重复认证；后台任务仍携带独立 MutationContext。
    parts.extensions.insert(auth.context().clone());
    let response = next.run(Request::from_parts(parts, body)).await;
    if response.status().is_client_error() || response.status().is_server_error() {
        // HTTP 失败可能发生在事务提交之后，不能据此撤销或覆盖已落盘的成功审计。
        if state
            .admin_services()
            .auth()
            .record_command_failure(&context, &route, response.status().as_u16())
            .await
            .is_err()
        {
            tracing::warn!("admin command failure audit write failed");
        }
    }
    response
}
