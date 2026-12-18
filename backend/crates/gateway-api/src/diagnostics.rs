//! 数据面 HTTP 入口诊断；执行前失败进入运维事件，不伪造模型请求或上游状态

use std::{
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll},
};

use axum::{
    body::{Body, Bytes},
    extract::{MatchedPath, Request, State},
    http::StatusCode,
    middleware::Next,
    response::Response,
};
use gateway_core::diagnostics::{
    MAX_REQUEST_DUMP_INSPECTION_BYTES, OperationalDiagnostics, OperationalFailure, TraceContext,
    request_dump_body_is_safe, request_dump_header_is_safe, request_dump_header_value_is_safe,
};
use http_body::{Body as _, Frame, SizeHint};
use serde_json::json;
use tower_http::request_id::RequestId;

use crate::client_error::{AccessRejection, ProtocolError, ProtocolErrorBody};

pub(crate) async fn record_ingress(
    State(diagnostics): State<Arc<dyn OperationalDiagnostics>>,
    mut request: Request,
    next: Next,
) -> Response {
    if request.uri().path() != "/v1" && !request.uri().path().starts_with("/v1/") {
        return next.run(request).await;
    }
    let correlation_id = request
        .extensions()
        .get::<RequestId>()
        .and_then(|id| id.header_value().to_str().ok())
        .map(str::to_owned);
    let endpoint = request
        .extensions()
        .get::<MatchedPath>()
        .map(|path| path.as_str().to_owned());
    let method = request.method().clone();
    let model_json = matches!(
        request.uri().path(),
        "/v1/responses" | "/v1/chat/completions" | "/v1/alpha/search"
    );
    // 媒体响应包含签名上传地址或原始音视频，显式开启正文诊断也不能转储这些路径。
    let sensitive_media = request.uri().path() == "/v1/media/videos"
        || request.uri().path().starts_with("/v1/media/videos/")
        || request.uri().path().starts_with("/v1/images/")
        || request.uri().path().starts_with("/v1/providers/")
            && request.uri().path().split('/').nth(4) == Some("http")
            && request
                .uri()
                .path()
                .split('/')
                .nth(5)
                .is_some_and(|segment| {
                    [
                        "media_video_create",
                        "media_video_complete",
                        "media_video_read",
                    ]
                    .iter()
                    .any(|endpoint| path_segment_matches(segment, endpoint))
                });
    let dump = if !sensitive_media
        && tracing::enabled!(target: "request_dump", tracing::Level::INFO)
    {
        let trace = TraceContext::new(correlation_id.as_deref().unwrap_or("ingress"));
        trace.dump(
            "ingress.request",
            &serde_json::to_vec(&json!({
                "method":method.as_str(),
                "uri": if model_json { request.uri().path().to_owned() } else { request.uri().to_string() },
            }))
            .unwrap_or_default(),
        );
        trace.headers(
            "ingress.request.headers",
            json!({}),
            request
                .headers()
                .iter()
                .filter(|(name, value)| {
                    !model_json || model_header_is_safe(name.as_str(), value.as_bytes())
                })
                .map(|(name, value)| (name.as_str(), value.as_bytes())),
        );
        let allowed = model_json.then(|| Arc::new(AtomicBool::new(false)));
        let encoded = request
            .headers()
            .get_all(axum::http::header::CONTENT_ENCODING)
            .iter()
            .any(|encoding| !encoding.as_bytes().eq_ignore_ascii_case(b"identity"));
        let body = std::mem::replace(request.body_mut(), Body::empty());
        let mut body = DumpBody::new(body, trace.clone(), "ingress.request.body");
        if let Some(allowed) = &allowed {
            body.deferred = Some(DeferredDump {
                bytes: (!encoded).then(Vec::new),
                allowed: Arc::clone(allowed),
            });
        }
        *request.body_mut() = Body::new(body);
        Some((trace, allowed))
    } else {
        None
    };
    let mut response = if endpoint.is_none() {
        // 数据面未知路径不能落入 SPA fallback，否则会把协议错误伪装成 HTML 成功
        crate::openai::error::protocol_error_response(
            StatusCode::NOT_FOUND,
            ProtocolErrorBody {
                error: ProtocolError {
                    kind: "invalid_request_error",
                    code: "unknown_endpoint",
                    message: "The requested API endpoint does not exist.".into(),
                    param: None,
                },
            },
        )
    } else {
        next.run(request).await
    };
    let protocol = response.extensions_mut().remove::<ProtocolErrorBody>();
    let gateway = response
        .extensions_mut()
        .remove::<gateway_core::error::GatewayError>();
    let access = response.extensions_mut().remove::<AccessRejection>();
    let execution_observed = response
        .extensions_mut()
        .remove::<crate::client_error::ExecutionObserved>()
        .is_some();
    let status = response.status();
    if status.is_client_error() || status.is_server_error() {
        let code = access
            .map(|error| error.0)
            .or_else(|| protocol.as_ref().map(|body| body.error.code))
            .or_else(|| gateway.as_ref().map(|error| error.kind().as_str()))
            .unwrap_or(match status {
                StatusCode::UNAUTHORIZED => "invalid_api_key",
                StatusCode::METHOD_NOT_ALLOWED => "method_not_allowed",
                StatusCode::NOT_FOUND => "not_found",
                _ => "http_rejection",
            });
        // 未知参数名可由客户端任意构造，只保留 decoder 生成的已知参数路径
        let parameter = protocol
            .as_ref()
            .filter(|body| body.error.code != "unknown_parameter")
            .and_then(|body| body.error.param.as_deref())
            .filter(|path| {
                path.len() <= 256
                    && path.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'[' | b']')
                    })
            });
        let endpoint = endpoint.as_deref().unwrap_or("/v1/<unmatched>");
        let model_request_id = execution_observed
            .then(|| {
                response
                    .headers()
                    .get("x-gateway-request-id")
                    .and_then(|id| id.to_str().ok())
            })
            .flatten();
        tracing::info!(target: "request_trace", stage="ingress.rejected", status=status.as_u16(),
            code, parameter, endpoint, model_request_id, method=method.as_str(), "Data-plane HTTP request rejected");
        if !execution_observed {
            let mut failure = OperationalFailure::new(
                "api",
                "http_ingress",
                code,
                json!({"method":method.as_str(), "endpoint":endpoint, "status":status.as_u16(),
                    "code":code, "param":parameter})
                .to_string(),
            );
            failure.correlation_id = correlation_id;
            failure.details = gateway.as_ref().and_then(|error| error.error_details());
            if diagnostics.record_failure(failure).await.is_err() {
                tracing::warn!("HTTP ingress diagnostic could not be recorded");
            }
        }
    }
    if let Some((trace, allowed)) = dump {
        trace.dump(
            "ingress.response",
            &serde_json::to_vec(&json!({"status":status.as_u16()})).unwrap_or_default(),
        );
        trace.headers(
            "ingress.response.headers",
            json!({"status":status.as_u16()}),
            response
                .headers()
                .iter()
                .filter(|(name, value)| {
                    !model_json || model_header_is_safe(name.as_str(), value.as_bytes())
                })
                .map(|(name, value)| (name.as_str(), value.as_bytes())),
        );
        if allowed
            .as_ref()
            .is_none_or(|allowed| allowed.load(Ordering::Acquire))
        {
            let body = std::mem::replace(response.body_mut(), Body::empty());
            *response.body_mut() = Body::new(DumpBody::new(body, trace, "ingress.response.body"));
        }
    }
    response
}

pub(crate) fn model_header_is_safe(name: &str, value: &[u8]) -> bool {
    request_dump_header_is_safe(name)
        && (!tracing::enabled!(target: "request_dump", tracing::Level::INFO)
            || request_dump_header_value_is_safe(value))
}

// Axum 解码动态 path 参数；诊断排除必须识别同一端点的百分号编码写法。
fn path_segment_matches(segment: &str, expected: &str) -> bool {
    let mut bytes = segment.bytes();
    expected.bytes().all(|expected| {
        let Some(mut byte) = bytes.next() else {
            return false;
        };
        if byte == b'%' {
            let hex = |byte: u8| char::from(byte).to_digit(16).map(|value| value as u8);
            let Some(high) = bytes.next().and_then(hex) else {
                return false;
            };
            let Some(low) = bytes.next().and_then(hex) else {
                return false;
            };
            byte = high * 16 + low;
        }
        byte == expected
    }) && bytes.next().is_none()
}

struct DumpBody {
    inner: Body,
    trace: TraceContext,
    stage: &'static str,
    complete: bool,
    deferred: Option<DeferredDump>,
}

struct DeferredDump {
    bytes: Option<Vec<u8>>,
    allowed: Arc<AtomicBool>,
}

impl DumpBody {
    fn new(inner: Body, trace: TraceContext, stage: &'static str) -> Self {
        let complete = inner.is_end_stream();
        Self {
            inner,
            trace,
            stage,
            complete,
            deferred: None,
        }
    }
}

impl http_body::Body for DumpBody {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, axum::Error>>> {
        let result = Pin::new(&mut self.inner).poll_frame(cx);
        if let Poll::Ready(Some(Ok(frame))) = &result
            && let Some(bytes) = frame.data_ref()
        {
            if let Some(deferred) = &mut self.deferred {
                if let Some(buffer) = &mut deferred.bytes {
                    if buffer.len().saturating_add(bytes.len()) > MAX_REQUEST_DUMP_INSPECTION_BYTES
                    {
                        deferred.bytes = None;
                    } else {
                        buffer.extend_from_slice(bytes);
                    }
                }
            } else {
                self.trace.dump(self.stage, bytes);
            }
        }
        if matches!(result, Poll::Ready(Some(Err(_)))) {
            self.complete = false;
        } else if matches!(result, Poll::Ready(None)) || self.inner.is_end_stream() {
            self.complete = true;
        }
        result
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }
    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}

impl Drop for DumpBody {
    fn drop(&mut self) {
        if let Some(deferred) = &self.deferred {
            if self.complete
                && let Some(bytes) = &deferred.bytes
                && request_dump_body_is_safe(bytes)
            {
                self.trace.dump(self.stage, bytes);
                deferred.allowed.store(true, Ordering::Release);
            } else {
                self.trace.suppress_media_dumps();
            }
        }
        // 不为诊断主动读取剩余正文；取消或未消费的请求必须明确标出转储不完整
        self.trace.dump(
            "ingress.body.finished",
            &serde_json::to_vec(&json!({
                "stage":self.stage, "complete":self.complete,
            }))
            .unwrap_or_default(),
        );
    }
}
