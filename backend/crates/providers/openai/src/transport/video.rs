//! OAuth 视频直传与固定视频工具的内部适配；不接受调用者提供的 RPC 名称或 URL。

use std::{collections::BTreeMap, fmt, sync::OnceLock, time::Duration};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use gateway_protocol::openai::sse::SseEventDecoder;
use regex::Regex;
use reqwest::{
    Client, Response,
    header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderValue, USER_AGENT},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

use super::{
    CodexBackendClient, CodexRequestContext,
    client::{OpenAiUpstreamProtocol, build_account_http_client},
    endpoints::endpoint_url,
};

const MCP_VERSION: &str = "2025-06-18";
const CONNECTOR: &str = "connector_openai_video_tool";
const SESSION: &str = "mcp-session-id";
const MAX_CONTROL_BYTES: usize = 1024 * 1024;
pub const MAX_VIDEO_TOOL_BYTES: usize = 32 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(90);

/// 错误不能携带原始响应、签名 URL、OAuth 或媒体内容，亦不复用透明代理的错误正文。
#[derive(Debug, Clone, Copy, Error, PartialEq, Eq)]
pub enum CodexVideoError {
    #[error("video requires OAuth authentication")]
    UnsupportedAuthentication,
    #[error("invalid video request")]
    InvalidRequest,
    #[error("video upstream returned HTTP {0}")]
    HttpStatus(u16),
    #[error("video upstream transport failed")]
    Transport,
    #[error("video upstream timed out")]
    Timeout,
    #[error("invalid video upstream response")]
    Protocol,
    #[error("video upstream response exceeded the size limit")]
    BodyTooLarge,
    #[error("video upstream tool failed")]
    Tool,
}

type Result<T> = std::result::Result<T, CodexVideoError>;

#[derive(Clone)]
pub struct CodexVideoCreateRequest {
    pub filename: String,
    pub size_bytes: u64,
    pub mime_type: String,
    pub model: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CodexVideoUpload {
    pub file_id: String,
    pub upload_url: String,
    #[serde(default)]
    pub upload_headers: BTreeMap<String, String>,
}

/// 仅用于网关内部 pending 状态；不得进入公开响应、历史或诊断。
#[derive(Clone, Serialize, Deserialize)]
pub struct CodexVideoReference {
    pub file_id: String,
    pub download_url: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CodexVideoViewRequest {
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub fps: Option<f64>,
    pub resolution: Option<Value>,
    pub modalities: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CodexVideoContent {
    Text {
        text: String,
    },
    Image {
        #[serde(rename = "mimeType")]
        mime_type: String,
        data: String,
    },
    Audio {
        #[serde(rename = "mimeType")]
        mime_type: String,
        data: String,
    },
}

macro_rules! redacted_debug {
    ($($ty:ty),+ $(,)?) => {$(impl fmt::Debug for $ty {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(concat!(stringify!($ty), "([REDACTED])")) }
    })+};
}
redacted_debug!(
    CodexVideoCreateRequest,
    CodexVideoUpload,
    CodexVideoReference,
    CodexVideoViewRequest,
    CodexVideoContent
);

fn transport_error(error: reqwest::Error) -> CodexVideoError {
    if error.is_timeout() {
        CodexVideoError::Timeout
    } else {
        CodexVideoError::Transport
    }
}

fn valid_file_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn valid_signed_url(value: &str) -> bool {
    url::Url::parse(value).is_ok_and(|url| {
        url.scheme() == "https"
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none()
    })
}

async fn bounded_body(mut response: Response, limit: usize) -> Result<Vec<u8>> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(CodexVideoError::BodyTooLarge);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport_error)? {
        if chunk.len() > limit.saturating_sub(body.len()) {
            return Err(CodexVideoError::BodyTooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn json_body(bytes: &[u8]) -> Result<Value> {
    serde_json::from_slice(bytes).map_err(|_| CodexVideoError::Protocol)
}

impl CodexBackendClient {
    fn video_client(&self) -> Result<Client> {
        if self.protocol != OpenAiUpstreamProtocol::Codex {
            return Err(CodexVideoError::UnsupportedAuthentication);
        }
        // 使用同一账号出口和 CA 配置，并独立保证禁用重定向；凭据不会跟随 3xx 到存储服务。
        build_account_http_client(&self.egress_key, self.outbound_proxy.as_ref())
            .map_err(|_| CodexVideoError::Transport)
    }

    fn video_headers(&self, context: CodexRequestContext<'_>, mcp: bool) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        let mut authorization = HeaderValue::from_str(context.authorization)
            .map_err(|_| CodexVideoError::InvalidRequest)?;
        authorization.set_sensitive(true);
        headers.insert(AUTHORIZATION, authorization);
        if let Some(account_id) = context.account_id {
            headers.insert(
                "chatgpt-account-id",
                HeaderValue::from_str(account_id).map_err(|_| CodexVideoError::InvalidRequest)?,
            );
        }
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        if mcp {
            let profile = self.profile.snapshot();
            headers.insert(
                ACCEPT,
                HeaderValue::from_static("application/json, text/event-stream"),
            );
            headers.insert(
                USER_AGENT,
                HeaderValue::from_str(&format!("codex-mcp-client/{}", profile.codex_version))
                    .map_err(|_| CodexVideoError::InvalidRequest)?,
            );
            headers.insert(
                "originator",
                HeaderValue::from_str(&profile.originator)
                    .map_err(|_| CodexVideoError::InvalidRequest)?,
            );
            headers.insert("x-openai-product-sku", HeaderValue::from_static("codex"));
        }
        Ok(headers)
    }

    /// 返回直传目标；网关不对存储地址发请求，更不向其附带 OAuth 或 Client Key。
    pub async fn create_video_upload(
        &self,
        request: &CodexVideoCreateRequest,
        context: CodexRequestContext<'_>,
    ) -> Result<CodexVideoUpload> {
        if request.filename.is_empty()
            || request.filename.len() > 255
            || request.size_bytes == 0
            || !request.mime_type.starts_with("video/")
            || request.model.is_empty()
        {
            return Err(CodexVideoError::InvalidRequest);
        }
        let client = self.video_client()?;
        let body = json!({"use_case":"codex", "file_name":request.filename,"file_size":request.size_bytes,"mime_type":request.mime_type,"codex_model":request.model,"codex_connector_id":CONNECTOR,"codex_action_name":"get_metadata"});
        let response = video_post(
            &client,
            &endpoint_url(&self.base_url, "/files"),
            &self.video_headers(context, false)?,
            &body,
        )
        .await?;
        let mut upload: CodexVideoUpload =
            serde_json::from_slice(&bounded_body(response, MAX_CONTROL_BYTES).await?)
                .map_err(|_| CodexVideoError::Protocol)?;
        if !valid_file_id(&upload.file_id)
            || !valid_signed_url(&upload.upload_url)
            || upload.upload_headers.len() > 30
            || upload
                .upload_headers
                .iter()
                .any(|(name, value)| !safe_upload_header(name, value, &request.mime_type))
        {
            return Err(CodexVideoError::Protocol);
        }
        // 与独立 MCP 的存储边界保持同一白名单，并消除大小写重复头。
        let mut normalized_headers = BTreeMap::new();
        for (name, value) in upload.upload_headers {
            if normalized_headers
                .insert(name.to_ascii_lowercase(), value)
                .is_some()
            {
                return Err(CodexVideoError::Protocol);
            }
        }
        let destination =
            url::Url::parse(&upload.upload_url).map_err(|_| CodexVideoError::Protocol)?;
        if destination
            .host_str()
            .is_some_and(|host| host.ends_with(".blob.core.windows.net"))
        {
            // Azure 的签名 PUT 仍需 blob type；它不是认证头，不引入网关凭据。
            normalized_headers
                .entry("x-ms-blob-type".to_owned())
                .or_insert_with(|| "BlockBlob".to_owned());
        }
        upload.upload_headers = normalized_headers;
        Ok(upload)
    }

    /// `None` 是官方的 retry 状态；仅成功确认后调用 metadata，轮询不再重放 uploaded。
    pub async fn complete_video_upload(
        &self,
        file_id: &str,
        context: CodexRequestContext<'_>,
    ) -> Result<Option<CodexVideoReference>> {
        if !valid_file_id(file_id) {
            return Err(CodexVideoError::InvalidRequest);
        }
        let client = self.video_client()?;
        let response = video_post(
            &client,
            &endpoint_url(&self.base_url, &format!("/files/{file_id}/uploaded")),
            &self.video_headers(context, false)?,
            &json!({}),
        )
        .await?;
        let body = json_body(&bounded_body(response, MAX_CONTROL_BYTES).await?)?;
        match body["status"].as_str() {
            Some("retry") => Ok(None),
            Some("success") => {
                let download_url = body["download_url"]
                    .as_str()
                    .filter(|value| valid_signed_url(value))
                    .ok_or(CodexVideoError::Protocol)?;
                Ok(Some(CodexVideoReference {
                    file_id: file_id.to_owned(),
                    download_url: download_url.to_owned(),
                }))
            }
            _ => Err(CodexVideoError::Protocol),
        }
    }

    pub async fn video_metadata(
        &self,
        reference: &CodexVideoReference,
        context: CodexRequestContext<'_>,
    ) -> Result<Value> {
        validate_reference(reference)?;
        let result = self
            .video_tool(
                VideoTool::Metadata,
                json!({"path":{"file_id":reference.file_id,"download_url":reference.download_url}}),
                context,
            )
            .await?;
        if let Some(value) = result
            .get("structuredContent")
            .filter(|value| value.is_object())
        {
            return Ok(value.clone());
        }
        let content = result["content"]
            .as_array()
            .ok_or(CodexVideoError::Protocol)?;
        let texts: Vec<_> = content
            .iter()
            .filter(|item| item["type"] == "text")
            .filter_map(|item| item["text"].as_str())
            .collect();
        if texts.len() != 1 {
            return Err(CodexVideoError::Protocol);
        }
        let metadata = json_body(texts[0].as_bytes())?;
        if !metadata.is_object() {
            return Err(CodexVideoError::Protocol);
        }
        Ok(metadata)
    }

    pub async fn video_view(
        &self,
        file_id: &str,
        request: &CodexVideoViewRequest,
        context: CodexRequestContext<'_>,
    ) -> Result<Vec<CodexVideoContent>> {
        if !valid_file_id(file_id) {
            return Err(CodexVideoError::InvalidRequest);
        }
        validate_view_request(request)?;
        let mut arguments = json!({"source_ref":format!("sediment://{file_id}"),"start":request.start_seconds,"end":request.end_seconds,"modalities":request.modalities});
        if let Some(fps) = request.fps {
            arguments["fps"] = json!(fps);
        }
        if let Some(resolution) = &request.resolution {
            arguments["resolution"] = resolution.clone();
        }
        let result = self.video_tool(VideoTool::View, arguments, context).await?;
        let content: Vec<CodexVideoContent> = serde_json::from_value(result["content"].clone())
            .map_err(|_| CodexVideoError::Protocol)?;
        if content.len() > 128 {
            return Err(CodexVideoError::Protocol);
        }
        let mut frames = 0usize;
        for item in &content {
            match item {
                CodexVideoContent::Image { mime_type, data }
                    if matches!(
                        mime_type.as_str(),
                        "image/jpeg" | "image/png" | "image/webp" | "image/gif"
                    ) && request.modalities.iter().any(|value| value == "frames") =>
                {
                    frames += 1;
                    if frames > 60 {
                        return Err(CodexVideoError::Protocol);
                    }
                    validate_base64(data)?
                }
                CodexVideoContent::Audio { mime_type, data }
                    if matches!(
                        mime_type.as_str(),
                        "audio/wav"
                            | "audio/mpeg"
                            | "audio/flac"
                            | "audio/ogg"
                            | "audio/aac"
                            | "audio/mp4"
                            | "audio/webm"
                    ) && request.modalities.iter().any(|value| value == "audio") =>
                {
                    validate_base64(data)?
                }
                CodexVideoContent::Text { text } if safe_video_text(text) => {}
                _ => return Err(CodexVideoError::Protocol),
            }
        }
        Ok(content)
    }

    async fn video_tool(
        &self,
        tool: VideoTool,
        arguments: Value,
        context: CodexRequestContext<'_>,
    ) -> Result<Value> {
        let client = self.video_client()?;
        let endpoint = endpoint_url(&self.base_url, "/ps/mcp");
        let mut headers = self.video_headers(context, true)?;
        let profile = self.profile.snapshot();
        let response = video_post(&client, &endpoint, &headers, &json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":MCP_VERSION,"capabilities":{"elicitation":{"form":{},"url":{}}},"clientInfo":{"name":"codex-mcp-client","title":"Codex","version":profile.codex_version}}})).await?;
        if let Some(value) = response.headers().get(SESSION) {
            let mut value = value.clone();
            value.set_sensitive(true);
            headers.insert(SESSION, value);
        }
        let result = tokio::time::timeout(REQUEST_TIMEOUT, async {
            let initialized = rpc_result(&client, &endpoint, &headers, response, 0).await?;
            if initialized["protocolVersion"] != MCP_VERSION { return Err(CodexVideoError::Protocol); }
            headers.insert("mcp-protocol-version", HeaderValue::from_static(MCP_VERSION));
            let notification = video_post(&client, &endpoint, &headers, &json!({"jsonrpc":"2.0","method":"notifications/initialized"})).await?;
            bounded_body(notification, MAX_CONTROL_BYTES).await?;
            let response = video_post(&client, &endpoint, &headers, &json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":tool.name(),"arguments":arguments,"_meta":{"_codex_apps":{"resource_uri":format!("/{CONNECTOR}/implicit_link::{CONNECTOR}/{}",tool.action()),"contains_mcp_source":true,"call_id":format!("call_{}",uuid::Uuid::new_v4())}}}})).await?;
            rpc_result(&client, &endpoint, &headers, response, 1).await
        }).await.map_err(|_| CodexVideoError::Timeout).and_then(std::convert::identity);
        if headers.contains_key(SESSION) {
            // 会话清理失败不改变工具终态，更不能触发工具重放。
            let _ = client
                .delete(&endpoint)
                .headers(headers)
                .timeout(Duration::from_secs(5))
                .send()
                .await;
        }
        result
    }
}

#[derive(Clone, Copy)]
enum VideoTool {
    Metadata,
    View,
}
impl VideoTool {
    const fn name(self) -> &'static str {
        match self {
            Self::Metadata => "video_understanding.get_metadata",
            Self::View => "video_understanding.video_view",
        }
    }
    const fn action(self) -> &'static str {
        match self {
            Self::Metadata => "get_metadata",
            Self::View => "video_view",
        }
    }
}

fn validate_reference(reference: &CodexVideoReference) -> Result<()> {
    if valid_file_id(&reference.file_id) && valid_signed_url(&reference.download_url) {
        Ok(())
    } else {
        Err(CodexVideoError::InvalidRequest)
    }
}

fn validate_view_request(request: &CodexVideoViewRequest) -> Result<()> {
    let valid_resolution = request.resolution.as_ref().is_none_or(|value| {
        value.as_u64().is_some_and(|n| (1..=4096).contains(&n))
            || value.as_str().is_some_and(|s| {
                !s.is_empty()
                    && s.len() <= 32
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            })
    });
    if !request.start_seconds.is_finite()
        || !request.end_seconds.is_finite()
        || request.start_seconds < 0.0
        || request.end_seconds <= request.start_seconds
        || request
            .fps
            .is_some_and(|fps| !fps.is_finite() || fps <= 0.0 || fps > 60.0)
        || !valid_resolution
        || request.modalities.is_empty()
        || request.modalities.len() > 2
        || request
            .modalities
            .iter()
            .any(|value| !matches!(value.as_str(), "frames" | "audio"))
        || request.modalities.len() == 2 && request.modalities[0] == request.modalities[1]
    {
        return Err(CodexVideoError::InvalidRequest);
    }
    Ok(())
}

fn validate_base64(data: &str) -> Result<()> {
    // 不接受 URL 或 data URI；这里只允许 MCP 的原生 base64 媒体块。
    if data.is_empty() || STANDARD.decode(data).is_err() {
        return Err(CodexVideoError::Protocol);
    }
    Ok(())
}

fn safe_upload_header(name: &str, value: &str, mime_type: &str) -> bool {
    let name = name.to_ascii_lowercase();
    reqwest::header::HeaderName::from_bytes(name.as_bytes()).is_ok()
        && HeaderValue::from_str(value).is_ok()
        && value.len() <= 4096
        && value.bytes().all(|byte| (0x20..=0x7e).contains(&byte))
        && (matches!(name.as_str(), "content-type" | "content-md5" | "digest")
            || ["x-amz-", "x-goog-", "x-ms-"].iter().any(|prefix| {
                name.strip_prefix(prefix).is_some_and(|suffix| {
                    !suffix.is_empty()
                        && suffix.bytes().all(|byte| {
                            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
                        })
                })
            }))
        && (name != "content-type" || value == mime_type)
}

fn safe_video_text(text: &str) -> bool {
    if text.len() > 262_144 {
        return false;
    }
    // 工具可能把 JSON 再编码成 text，或嵌入自然语言；逐层解码检查，不能只查 wire 拼写。
    let mut pending = vec![Value::String(text.to_owned())];
    let mut byte_budget = 1024 * 1024usize;
    let mut node_budget = 65_536usize;
    while let Some(value) = pending.pop() {
        let Some(remaining) = node_budget.checked_sub(1) else {
            return false;
        };
        node_budget = remaining;
        match value {
            Value::Object(fields) => {
                for (key, value) in fields {
                    if sensitive_video_text_key(&key) {
                        return false;
                    }
                    pending.push(Value::String(key));
                    pending.push(value);
                }
            }
            Value::Array(values) => pending.extend(values),
            Value::String(value) => {
                let Some(remaining) = byte_budget.checked_sub(value.len()) else {
                    return false;
                };
                byte_budget = remaining;
                if !safe_video_text_literal(&value) {
                    return false;
                }
                if let Ok(parsed) = serde_json::from_str::<Value>(&value) {
                    pending.push(parsed);
                    continue;
                }
                // 非 JSON 的普通说明可含 JSON 片段；仅解码完整引号 token，识别转义键及链接。
                let bytes = value.as_bytes();
                let mut index = 0;
                while index < bytes.len() {
                    if bytes[index] != b'"' {
                        index += 1;
                        continue;
                    }
                    let start = index;
                    index += 1;
                    while index < bytes.len() && bytes[index] != b'"' {
                        if bytes[index] == b'\\' {
                            index += 1;
                        }
                        index += 1;
                    }
                    if index >= bytes.len() {
                        break;
                    }
                    index += 1;
                    if let Ok(decoded) = serde_json::from_slice::<String>(&bytes[start..index]) {
                        let mut next = index;
                        while next < bytes.len() && bytes[next].is_ascii_whitespace() {
                            next += 1;
                        }
                        if bytes.get(next) == Some(&b':') && sensitive_video_text_key(&decoded) {
                            return false;
                        }
                        pending.push(Value::String(decoded));
                    }
                }
            }
            _ => {}
        }
        if pending.len() > node_budget {
            return false;
        }
    }
    true
}

fn sensitive_video_text_key(key: &str) -> bool {
    let normalized: String = key
        .chars()
        .filter(|ch| !ch.is_ascii_whitespace() && !matches!(*ch, '-' | '_'))
        .map(|ch| ch.to_ascii_lowercase())
        .collect();
    matches!(
        normalized.as_str(),
        "sig"
            | "signature"
            | "accesstoken"
            | "token"
            | "authorization"
            | "cookie"
            | "sourceref"
            | "downloadurl"
            | "uploadurl"
            | "sourceurl"
            | "signedurl"
            | "signeddata"
            | "url"
            | "uri"
            | "href"
            | "src"
    ) || normalized.starts_with("xamz")
        || normalized.starts_with("xgoog")
}

fn safe_video_text_literal(text: &str) -> bool {
    // 与 MCP safeText 的明文边界一致：ASCII 词边界避免误伤 Metadata:，
    // 同时识别中文前缀后的凭据键。Regex 为线性匹配，输入仍受外层解码预算约束。
    static UNSAFE_TEXT: OnceLock<Regex> = OnceLock::new();
    let unsafe_text = UNSAFE_TEXT.get_or_init(|| Regex::new(
        r#"(?i)(?:^|[^A-Za-z0-9_])(?:(?:https?|ftp|file|data|sediment):|www\.|(?:href|src)\s*=|(?:sig(?:nature)?|access_token|token|authorization|cookie|source_ref|download_url|upload_url|source_url|signed_url|signed_data|x-amz-[a-z0-9-]{1,128}|x-goog-[a-z0-9-]{1,128})(?:\s*["']\s*|\s*)[:=]|Bearer\s+\S+)|\]\s*\("#,
    ).expect("static video text safety pattern"));
    !text.contains("://") && !unsafe_text.is_match(text)
}

async fn video_post(
    client: &Client,
    endpoint: &str,
    headers: &HeaderMap,
    body: &Value,
) -> Result<Response> {
    let response = client
        .post(endpoint)
        .headers(headers.clone())
        .json(body)
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await
        .map_err(transport_error)?;
    if !response.status().is_success() {
        return Err(CodexVideoError::HttpStatus(response.status().as_u16()));
    }
    Ok(response)
}

async fn rpc_result(
    client: &Client,
    endpoint: &str,
    headers: &HeaderMap,
    mut response: Response,
    id: u64,
) -> Result<Value> {
    let is_sse = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value
                .split(';')
                .next()
                .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("text/event-stream"))
        });
    if !is_sse {
        let envelope = json_body(&bounded_body(response, MAX_VIDEO_TOOL_BYTES).await?)?;
        return match rpc_message(&envelope, id)? {
            RpcMessage::Result(result) => Ok(result),
            _ => Err(CodexVideoError::Protocol),
        };
    }
    let mut decoder = SseEventDecoder::default();
    let mut total = 0usize;
    loop {
        let chunk = response.chunk().await.map_err(transport_error)?;
        let eof = chunk.is_none();
        let events = if let Some(chunk) = chunk {
            total = total
                .checked_add(chunk.len())
                .filter(|total| *total <= MAX_VIDEO_TOOL_BYTES)
                .ok_or(CodexVideoError::BodyTooLarge)?;
            decoder
                .push(&chunk)
                .map_err(|_| CodexVideoError::Protocol)?
        } else {
            decoder.finish().map_err(|_| CodexVideoError::Protocol)?
        };
        for event in events {
            let message = json_body(event.data.as_bytes())?;
            match rpc_message(&message, id)? {
                RpcMessage::Result(result) => return Ok(result),
                RpcMessage::Elicitation(remote_id) => {
                    let response = video_post(
                        client,
                        endpoint,
                        headers,
                        &json!({"jsonrpc":"2.0","id":remote_id,"result":{"action":"cancel"}}),
                    )
                    .await?;
                    bounded_body(response, MAX_CONTROL_BYTES).await?;
                }
                RpcMessage::Ignore => {}
            }
        }
        if eof {
            return Err(CodexVideoError::Protocol);
        }
    }
}

enum RpcMessage {
    Result(Value),
    Elicitation(Value),
    Ignore,
}

fn rpc_message(message: &Value, id: u64) -> Result<RpcMessage> {
    if message["jsonrpc"] != "2.0" {
        return Err(CodexVideoError::Protocol);
    }
    if let Some(method) = message.get("method") {
        return if method == "elicitation/create" && message.get("id").is_some() {
            Ok(RpcMessage::Elicitation(message["id"].clone()))
        } else if message.get("id").is_none() {
            Ok(RpcMessage::Ignore)
        } else {
            Err(CodexVideoError::Protocol)
        };
    }
    if message["id"] != id {
        return Ok(RpcMessage::Ignore);
    }
    if message.get("error").is_some() {
        return Err(CodexVideoError::Tool);
    }
    let result = message
        .get("result")
        .filter(|value| value.is_object())
        .ok_or(CodexVideoError::Protocol)?;
    if result["isError"] == true {
        return Err(CodexVideoError::Tool);
    }
    Ok(RpcMessage::Result(result.clone()))
}
