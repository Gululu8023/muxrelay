//! 视频上传与抽帧的 JSON adapter；签名地址和媒体正文不进入 HTTP 诊断转储。

use std::net::SocketAddr;

use axum::{
    Router,
    body::Bytes,
    extract::{ConnectInfo, DefaultBodyLimit, Extension, Path, State, rejection::BytesRejection},
    http::{HeaderMap, Uri},
    response::{IntoResponse as _, Response},
    routing::post,
};
use gateway_core::{
    engine::execution::AuthenticatedClient,
    error::{GatewayError, GatewayErrorKind},
    operation::{Operation, ProviderHttpMethod, ProviderHttpRequest, RawHttpPayload},
    routing::{ProviderKind, UpstreamModelId},
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{ApiState, middleware::headers::encode_headers};

use super::{
    auth::{authenticate_client, client_access_error_response},
    endpoint::provider_endpoint_response_with_model,
    error::{gateway_error_response, openai_error_response},
    middleware::RequestInput,
    responses::request_client_context,
};

const MAX_MEDIA_BODY_BYTES: usize = 16 * 1024;

pub(super) fn router() -> Router<ApiState> {
    Router::new()
        .route("/v1/media/videos", post(create))
        .route("/v1/media/videos/{video_id}/complete", post(complete))
        .route("/v1/media/videos/{video_id}/read", post(read))
        // 这里只接收控制 JSON；文件字节由客户端直接发送至签名上传地址。
        .layer(DefaultBodyLimit::max(MAX_MEDIA_BODY_BYTES))
}

#[derive(Clone, Copy)]
enum MediaAction {
    Create,
    Complete,
    Read,
}

impl MediaAction {
    const fn endpoint(self) -> &'static str {
        match self {
            Self::Create => "media_video_create",
            Self::Complete => "media_video_complete",
            Self::Read => "media_video_read",
        }
    }
}

async fn create(
    State(state): State<ApiState>,
    connect_info: Option<Extension<ConnectInfo<SocketAddr>>>,
    uri: Uri,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    handle(
        state,
        connect_info,
        uri,
        headers,
        body,
        MediaAction::Create,
        None,
    )
    .await
}

async fn complete(
    State(state): State<ApiState>,
    connect_info: Option<Extension<ConnectInfo<SocketAddr>>>,
    Path(video_id): Path<String>,
    uri: Uri,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    handle(
        state,
        connect_info,
        uri,
        headers,
        body,
        MediaAction::Complete,
        Some(video_id),
    )
    .await
}

async fn read(
    State(state): State<ApiState>,
    connect_info: Option<Extension<ConnectInfo<SocketAddr>>>,
    Path(video_id): Path<String>,
    uri: Uri,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    handle(
        state,
        connect_info,
        uri,
        headers,
        body,
        MediaAction::Read,
        Some(video_id),
    )
    .await
}

async fn handle(
    state: ApiState,
    connect_info: Option<Extension<ConnectInfo<SocketAddr>>>,
    uri: Uri,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
    action: MediaAction,
    video_id: Option<String>,
) -> Response {
    let mut response = async {
        let service = state.openai();
        let client = match authenticate_client(service, &headers).await {
            Ok(client) => client,
            Err(error) => return client_access_error_response(error),
        };
        let body = match body {
            Ok(body) => body,
            Err(error) => {
                return openai_error_response(
                    error.status(),
                    "Media request body exceeds its limit or could not be read.",
                    "invalid_request_error",
                    "invalid_media_request",
                )
                .into_response();
            }
        };
        if uri.query().is_some() {
            return gateway_error_response(&invalid(
                "Media endpoints do not accept query parameters.",
            ));
        }
        let (client_ip, user_agent) = request_client_context(
            &headers,
            connect_info.map(|Extension(ConnectInfo(address))| address),
        );
        provider_endpoint_response_with_model(
            service.clone(),
            client,
            RequestInput {
                endpoint: uri.path().to_owned(),
                protocol: "openai".to_owned(),
                headers: encode_headers(&headers),
                body,
            },
            client_ip,
            user_agent,
            async move |body, _headers, client| media_operation(action, video_id, &body, &client),
        )
        .await
    }
    .await;
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CreateRequest {
    filename: String,
    size_bytes: u64,
    mime_type: String,
    #[serde(default = "default_model")]
    model: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CompleteRequest {}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum Resolution {
    Pixels(u32),
    Named(String),
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ReadRequest {
    start_seconds: f64,
    end_seconds: f64,
    #[serde(default = "default_fps")]
    fps: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    resolution: Option<Resolution>,
    #[serde(default = "default_modalities")]
    modalities: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cursor: Option<String>,
}

fn default_model() -> String {
    "gpt-6.3-astra".to_owned()
}

const fn default_fps() -> f64 {
    1.0
}

fn default_modalities() -> Vec<String> {
    vec!["frames".to_owned(), "audio".to_owned()]
}

fn media_operation(
    action: MediaAction,
    video_id: Option<String>,
    body: &[u8],
    client: &AuthenticatedClient,
) -> Result<(Operation, Option<UpstreamModelId>), GatewayError> {
    let invalid_json = || invalid("Media request must be a JSON object with valid fields.");
    // Serde 的 struct decoder 也能接受字段序列；HTTP 合同只接受 JSON object。
    if body.iter().find(|byte| !byte.is_ascii_whitespace()) != Some(&b'{') {
        return Err(invalid_json());
    }
    let (value, upstream_model) = match action {
        MediaAction::Create => {
            let mut request: CreateRequest =
                serde_json::from_slice(body).map_err(|_| invalid_json())?;
            let filename = &request.filename;
            if filename.trim().is_empty()
                || filename.len() > 255
                || filename
                    .chars()
                    .any(|ch| ch.is_control() || matches!(ch, '/' | '\\'))
                || matches!(filename.as_str(), "." | "..")
            {
                return Err(invalid(
                    "filename must be a safe, nonempty filename of at most 255 bytes.",
                ));
            }
            if request.size_bytes == 0 {
                return Err(invalid("size_bytes must be a positive integer."));
            }
            let subtype = request.mime_type.strip_prefix("video/").unwrap_or_default();
            if subtype.is_empty()
                || request.mime_type.len() > 127
                || !subtype
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"!#$&^_.+-".contains(&byte))
            {
                return Err(invalid("mime_type must be a video MIME type."));
            }
            if request.model.trim().is_empty() || request.model.chars().any(char::is_control) {
                return Err(invalid("model must be a nonempty model identifier."));
            }
            let provider = ProviderKind::new("openai").map_err(|_| invalid_json())?;
            // 同一次冻结身份中的 alias 映射同时用于正文和 Core 账号模型政策，不能只改正文。
            request.model = client.snapshot().mapped_model(&provider, &request.model);
            let model = UpstreamModelId::from_client_wire(request.model.clone())
                .map_err(|_| invalid("model must be a nonempty model identifier."))?;
            (
                serde_json::to_value(request).map_err(|_| invalid_json())?,
                Some(model),
            )
        }
        MediaAction::Complete | MediaAction::Read => {
            let video_id = video_id
                .filter(|id| valid_video_id(id))
                .ok_or_else(|| invalid("video_id is invalid."))?;
            let value = if matches!(action, MediaAction::Complete) {
                serde_json::from_slice::<CompleteRequest>(body).map_err(|_| invalid_json())?;
                json!({})
            } else {
                let request: ReadRequest =
                    serde_json::from_slice(body).map_err(|_| invalid_json())?;
                validate_read(&request)?;
                serde_json::to_value(request).map_err(|_| invalid_json())?
            };
            let mut value = value.as_object().cloned().ok_or_else(invalid_json)?;
            // video_id 只来自 path；正文同名字段被 deny_unknown_fields 拒绝。
            value.insert("video_id".to_owned(), video_id.into());
            (serde_json::Value::Object(value), None)
        }
    };
    let body = serde_json::to_vec(&value).map_err(|_| invalid_json())?;
    let payload = RawHttpPayload::new("openai", Bytes::from(body)).map_err(|_| invalid_json())?;
    let request = ProviderHttpRequest::new(
        action.endpoint(),
        ProviderHttpMethod::Post,
        None,
        Vec::new(),
        payload,
    )
    .map_err(|_| invalid_json())?;
    Ok((Operation::ProviderHttp(request), upstream_model))
}

fn valid_video_id(id: &str) -> bool {
    id.strip_prefix("video_").is_some_and(|suffix| {
        suffix.len() == 32
            && suffix
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}

fn validate_read(request: &ReadRequest) -> Result<(), GatewayError> {
    let duration = request.end_seconds - request.start_seconds;
    if !request.start_seconds.is_finite()
        || !request.end_seconds.is_finite()
        || request.start_seconds < 0.0
        || duration <= 0.0
        || duration > 60.0
    {
        return Err(invalid(
            "Read range must be positive, nonnegative and at most 60 seconds.",
        ));
    }
    if !request.fps.is_finite()
        || request.fps <= 0.0
        || request.fps > 30.0
        || (duration * request.fps).ceil() > 60.0
    {
        return Err(invalid(
            "fps must be greater than 0 and at most 30, with at most 60 frames.",
        ));
    }
    if let Some(resolution) = &request.resolution {
        let valid = match resolution {
            Resolution::Pixels(pixels) => (1..=4096).contains(pixels),
            Resolution::Named(name) => {
                (1..=32).contains(&name.len())
                    && name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            }
        };
        if !valid {
            return Err(invalid(
                "resolution must be a positive integer up to 4096 or a short resolution name.",
            ));
        }
    }
    if request.cursor.as_deref().is_some_and(|token| {
        !token.strip_prefix("vc_").is_some_and(|suffix| {
            suffix.len() == 32
                && suffix
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        })
    }) {
        return Err(invalid("cursor must be an opaque gateway video cursor."));
    }
    let modalities = &request.modalities;
    if modalities.is_empty()
        || modalities.len() > 2
        || modalities
            .iter()
            .any(|mode| !matches!(mode.as_str(), "frames" | "audio"))
        || modalities.len() == 2 && modalities[0] == modalities[1]
    {
        return Err(invalid(
            "modalities must contain frames, audio, or both without duplicates.",
        ));
    }
    Ok(())
}

fn invalid(message: &'static str) -> GatewayError {
    GatewayError::new(GatewayErrorKind::InvalidRequest, message)
}
