//! 原生视频使用持久资源绑定；上传后续步骤永远不能迁移账号或 OAuth 身份。

use super::*;
use crate::credential::{CODEX_AUTHENTICATION_KIND_OAUTH, CodexSelectionModel};
use crate::transport::video::{
    CodexVideoContent, CodexVideoCreateRequest, CodexVideoError, CodexVideoReference,
    CodexVideoViewRequest,
};
use gateway_core::operation::{ProviderHttpMethod, ProviderHttpRequest};
use gateway_core::provider_ports::ProviderEphemeralResource;
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

const VIDEO_TTL: Duration = Duration::from_secs(3600);
// MCP 初始化与工具阶段各有 90 秒预算，另有清理窗口；旧调用结束后才能重认领。
const METADATA_CLAIM_SECONDS: u64 = 300;
const CREATE: &str = "media_video_create";
const COMPLETE: &str = "media_video_complete";
const READ: &str = "media_video_read";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateInput {
    filename: String,
    size_bytes: u64,
    mime_type: String,
    model: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CompleteInput {
    video_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadInput {
    video_id: String,
    start_seconds: f64,
    end_seconds: f64,
    #[serde(default = "default_fps")]
    fps: f64,
    resolution: Option<Value>,
    #[serde(default = "default_modalities")]
    modalities: Vec<String>,
    cursor: Option<String>,
}

fn default_fps() -> f64 {
    1.0
}
fn default_modalities() -> Vec<String> {
    vec!["frames".to_owned(), "audio".to_owned()]
}

enum VideoAction {
    Create(CreateInput),
    Complete(String),
    Read(ReadInput),
}

// 不实现 Debug：pending 的下载地址和上游 file id 不能进入日志、history 或 trace。
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct VideoBinding {
    client_key_id: String,
    account_id: String,
    oauth_identity: String,
    model: String,
    file_id: String,
    expires_at: u64,
    state: VideoState,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
enum VideoState {
    UploadPending,
    Confirming {
        started_at: u64,
    },
    MetadataPending {
        reference: CodexVideoReference,
    },
    MetadataChecking {
        reference: CodexVideoReference,
        started_at: u64,
    },
    Ready {
        metadata: Value,
    },
    Failed,
    Expired,
}

impl VideoBinding {
    fn decode(resource: &ProviderEphemeralResource) -> Result<Self, ProviderError> {
        let binding: Self =
            serde_json::from_str(resource.payload()).map_err(|_| video_store_error())?;
        if binding.client_key_id.is_empty()
            || binding.account_id.is_empty()
            || binding.oauth_identity.len() != 64
            || binding.model.is_empty()
            || binding.file_id.is_empty()
            || binding.expires_at <= unix_seconds()
        {
            return Err(video_expired());
        }
        Ok(binding)
    }

    fn encode(&self) -> Result<String, ProviderError> {
        serde_json::to_string(self).map_err(|_| video_store_error())
    }

    fn response(&self, video_id: &str) -> Value {
        match &self.state {
            VideoState::Ready { metadata } => {
                json!({"video_id":video_id,"status":"ready","metadata":metadata})
            }
            VideoState::Failed => json!({"video_id":video_id,"status":"failed"}),
            VideoState::Expired => json!({"video_id":video_id,"status":"expired"}),
            _ => json!({"video_id":video_id,"status":"processing"}),
        }
    }
}

impl CodexProvider {
    pub(super) async fn execute_video(
        self: Arc<Self>,
        request: &ProviderHttpRequest,
        upstream_model: Option<&UpstreamModelId>,
        context: AttemptContext,
    ) -> Result<ProviderStream, ProviderError> {
        let action = parse_action(request)?;
        let provider = ProviderKind::new(PROVIDER_NAME).map_err(|_| video_store_error())?;
        let mut stored = None;
        let mut binding = None;
        let mut resource_key = None;
        let mut owner = None;
        let model = match &action {
            VideoAction::Create(input) => {
                let model = upstream_model.ok_or_else(video_invalid)?;
                if input.model != model.as_str() {
                    return Err(video_invalid());
                }
                model.as_str().to_owned()
            }
            VideoAction::Complete(video_id) | VideoAction::Read(ReadInput { video_id, .. }) => {
                if upstream_model.is_some() {
                    return Err(video_invalid());
                }
                let key = video_key(context.client_api_key_ref().as_str(), video_id)?;
                let resource = self
                    .selector
                    .resource_store()
                    .load_resource(&provider, &key)
                    .await
                    .map_err(|_| video_store_error())?
                    .ok_or_else(video_expired)?;
                let decoded = VideoBinding::decode(&resource)?;
                if decoded.client_key_id != context.client_api_key_ref().as_str() {
                    return Err(video_expired());
                }
                let account =
                    gateway_core::account::ProviderAccountId::new(decoded.account_id.clone())
                        .map_err(|_| video_store_error())?;
                // 冻结范围检查在选号前执行；删除组权限和模型权限即时阻止资源访问。
                if context
                    .account_scope()
                    .is_none_or(|scope| !scope.allows_model(&account, &decoded.model))
                {
                    return Err(video_expired());
                }
                let model = decoded.model.clone();
                owner = Some(account);
                stored = Some(resource);
                resource_key = Some(key);
                binding = Some(decoded);
                model
            }
        };
        let selection = CodexSelectionModel::Video(&model);
        if context
            .account_scope()
            .is_some_and(|scope| scope.groups_deny_model(Some(&model)))
        {
            return Err(video_invalid());
        }
        let selection_started = Instant::now();
        let lease = self
            .selector
            .select_for_video_endpoint(
                &SelectCodexProviderEndpointCredential {
                    request_url: &self.responses_url,
                    attempt: &context,
                    session_affinity: None,
                    model: selection,
                },
                owner.as_ref(),
            )
            .await
            .map_err(|error| map_selection_error(error).with_retry_prohibited())?;
        if lease.authentication().oauth().is_none()
            || lease.account().authentication_kind() != CODEX_AUTHENTICATION_KIND_OAUTH
            || !selection.allows_account(lease.account())
            || binding
                .as_ref()
                .is_some_and(|binding| binding.oauth_identity != lease.resource_identity())
        {
            return Err(video_expired());
        }
        let transport =
            UpstreamTransport::new(HTTP_JSON_TRANSPORT).map_err(|_| video_store_error())?;
        let metadata = match upstream_model {
            Some(model) => ProviderCallMetadata::new(
                provider.clone(),
                model.clone(),
                lease.account_id().clone(),
                transport,
            ),
            None => ProviderCallMetadata::for_provider_endpoint(
                provider.clone(),
                lease.account_id().clone(),
                transport,
            ),
        }
        .with_credential_revision(lease.account().revision())
        .with_outbound_proxy(lease.account().outbound_proxy())
        .with_account_snapshot(Some(
            gateway_core::account::AccountHistorySnapshot::from_account(lease.account()),
        ))
        .with_selection_observation(
            ProviderSelectionObservation::new(
                u64::try_from(selection_started.elapsed().as_millis()).unwrap_or(u64::MAX),
                lease.capacity_snapshot(),
            )
            .with_queue_wait_ms(lease.queue_wait_ms()),
        );
        let client = self
            .client_for_request(&context)?
            .for_account(lease.account())
            .map_err(|_| video_store_error())?;
        let lease = Arc::new(lease);
        let request = ColdVideo {
            owner: self,
            client,
            provider,
            context,
            lease: Arc::clone(&lease),
            action,
            model,
            resource_key,
            stored,
            binding,
        };
        Ok(ProviderStream::new(
            metadata,
            cold_video_stream(request),
            lease,
        ))
    }
}

struct ColdVideo {
    owner: Arc<CodexProvider>,
    client: CodexBackendClient,
    provider: ProviderKind,
    context: AttemptContext,
    lease: Arc<CodexCredentialLease>,
    action: VideoAction,
    model: String,
    resource_key: Option<ProviderSessionAffinityKey>,
    stored: Option<ProviderEphemeralResource>,
    binding: Option<VideoBinding>,
}

fn cold_video_stream(request: ColdVideo) -> EventStream {
    Box::pin(async_stream::try_stream! {
        let value = tokio::select! {
            biased;
            () = request.context.cancellation().cancelled() => Err(video_failure(ProviderErrorKind::Cancelled, UpstreamSendState::NotSent)),
            () = request.context.deadline().wait() => Err(video_failure(ProviderErrorKind::Timeout, UpstreamSendState::Sent)),
            result = run_video(&request) => result,
        }?;
        let response = ResponseMeta::for_provider_endpoint(request.context.request_id().as_str());
        yield ProviderEvent::canonical(GatewayEvent::Started(response.clone()));
        let body = serde_json::to_vec(&value).map_err(|_| video_store_error())?;
        yield ProviderEvent::wire(ProtocolWireEvent::raw_json(PROVIDER_NAME, Bytes::from(body)).map_err(|_| video_store_error())?);
        yield ProviderEvent::canonical(GatewayEvent::Completed(response.with_finish_reason(FinishReason::Stop)));
    })
}

async fn run_video(request: &ColdVideo) -> Result<Value, ProviderError> {
    if let Some(binding) = &request.binding {
        ensure_binding_unexpired(binding)?;
    }
    let authorization = request
        .lease
        .authentication()
        .authorization_header()
        .map_err(|_| video_invalid())?;
    let request_id = request.context.request_id().as_str();
    // 视频控制与工具响应含短期 URL/媒体；不绑定透明代理 trace 或转发客户端 headers。
    let context = CodexRequestContext::auxiliary(
        authorization.expose_secret(),
        request.lease.account().upstream_account_id(),
        request_id,
        None,
    );
    let store = request.owner.selector.resource_store();
    match &request.action {
        VideoAction::Create(input) => {
            let upload = request
                .client
                .create_video_upload(
                    &CodexVideoCreateRequest {
                        filename: input.filename.clone(),
                        size_bytes: input.size_bytes,
                        mime_type: input.mime_type.clone(),
                        model: request.model.clone(),
                    },
                    context,
                )
                .await
                .map_err(video_upstream_error)?;
            let video_id = format!("video_{}", Uuid::new_v4().simple());
            let key = video_key(request.context.client_api_key_ref().as_str(), &video_id)?;
            let binding = VideoBinding {
                client_key_id: request.context.client_api_key_ref().as_str().to_owned(),
                account_id: request.lease.account_id().as_str().to_owned(),
                oauth_identity: request.lease.resource_identity().to_owned(),
                model: request.model.clone(),
                file_id: upload.file_id,
                expires_at: unix_seconds() + VIDEO_TTL.as_secs(),
                state: VideoState::UploadPending,
            };
            store
                .create_resource(&request.provider, &key, &binding.encode()?, VIDEO_TTL)
                .await
                .map_err(|_| video_store_error())?
                .ok_or_else(video_store_error)?;
            Ok(
                json!({"video_id":video_id,"upload_url":upload.upload_url,"upload_headers":upload.upload_headers}),
            )
        }
        VideoAction::Complete(video_id) => {
            let key = request
                .resource_key
                .as_ref()
                .ok_or_else(video_store_error)?;
            let mut resource = request.stored.clone().ok_or_else(video_store_error)?;
            let mut binding = request.binding.clone().ok_or_else(video_store_error)?;
            if matches!(&binding.state, VideoState::Confirming { started_at } if unix_seconds().saturating_sub(*started_at) >= 120)
            {
                // 取消或进程退出后无法判断外部确认是否已成功；超过确认窗口只收敛为失败，不能重放。
                binding.state = VideoState::Failed;
                if store
                    .compare_exchange_resource(
                        &request.provider,
                        key,
                        &resource,
                        &binding.encode()?,
                    )
                    .await
                    .map_err(|_| video_store_error())?
                    .is_none()
                {
                    return current_response(request, key, video_id).await;
                }
                return Ok(binding.response(video_id));
            }
            if matches!(binding.state, VideoState::UploadPending) {
                binding.state = VideoState::Confirming {
                    started_at: unix_seconds(),
                };
                let Some(claim) = store
                    .compare_exchange_resource(
                        &request.provider,
                        key,
                        &resource,
                        &binding.encode()?,
                    )
                    .await
                    .map_err(|_| video_store_error())?
                else {
                    return current_response(request, key, video_id).await;
                };
                resource = claim;
                // 认领先于外部确认。模糊失败、取消或进程退出不重放 uploaded，避免重复副作用；
                // 明确的官方 retry 才允许恢复到 UploadPending。资源按原始 TTL 到期。
                ensure_binding_unexpired(&binding)?;
                match request
                    .client
                    .complete_video_upload(&binding.file_id, context)
                    .await
                {
                    Ok(Some(reference)) => {
                        binding.state = VideoState::MetadataPending { reference }
                    }
                    Ok(None) => binding.state = VideoState::UploadPending,
                    Err(error) => {
                        binding.state = VideoState::Failed;
                        store
                            .compare_exchange_resource(
                                &request.provider,
                                key,
                                &resource,
                                &binding.encode()?,
                            )
                            .await
                            .map_err(|_| video_store_error())?;
                        return Err(video_upstream_error(error));
                    }
                }
                let Some(next) = store
                    .compare_exchange_resource(
                        &request.provider,
                        key,
                        &resource,
                        &binding.encode()?,
                    )
                    .await
                    .map_err(|_| video_store_error())?
                else {
                    return current_response(request, key, video_id).await;
                };
                resource = next;
            }
            let reference = match &binding.state {
                VideoState::MetadataPending { reference } => Some(reference.clone()),
                VideoState::MetadataChecking {
                    reference,
                    started_at,
                } if unix_seconds().saturating_sub(*started_at) >= METADATA_CLAIM_SECONDS => {
                    Some(reference.clone())
                }
                _ => None,
            };
            if let Some(reference) = reference {
                binding.state = VideoState::MetadataChecking {
                    reference: reference.clone(),
                    started_at: unix_seconds(),
                };
                let Some(claim) = store
                    .compare_exchange_resource(
                        &request.provider,
                        key,
                        &resource,
                        &binding.encode()?,
                    )
                    .await
                    .map_err(|_| video_store_error())?
                else {
                    return current_response(request, key, video_id).await;
                };
                resource = claim;
                ensure_binding_unexpired(&binding)?;
                let result = request
                    .client
                    .video_metadata(&reference, context)
                    .await
                    .and_then(|metadata| metadata_state(&metadata, reference.clone()));
                let mut failure = None;
                binding.state = match result {
                    Ok(state) => state,
                    Err(CodexVideoError::Tool) => VideoState::Failed,
                    Err(error) => {
                        failure = Some(error);
                        VideoState::MetadataPending { reference }
                    }
                };
                // Ready/Failed 只保留脱敏结果，不续期，也不保留下载 URL。
                if store
                    .compare_exchange_resource(
                        &request.provider,
                        key,
                        &resource,
                        &binding.encode()?,
                    )
                    .await
                    .map_err(|_| video_store_error())?
                    .is_none()
                {
                    return current_response(request, key, video_id).await;
                }
                if let Some(error) = failure {
                    return Err(video_upstream_error(error));
                }
            }
            Ok(binding.response(video_id))
        }
        VideoAction::Read(input) => {
            let binding = request.binding.as_ref().ok_or_else(video_store_error)?;
            if !matches!(binding.state, VideoState::Ready { .. }) {
                return Err(video_failure(
                    ProviderErrorKind::InvalidRequest,
                    UpstreamSendState::NotSent,
                )
                .with_client_visible_upstream_error(
                    ClientVisibleUpstreamError::new(
                        "The video is not ready for reading.",
                        Some("video_not_ready".to_owned()),
                        None,
                    ),
                ));
            }
            let cursor_scope = cursor::VideoCursorScope::new(
                request.context.client_api_key_ref().as_str(),
                binding,
                input,
            );
            let upstream_cursor = match input.cursor.as_deref() {
                Some(token) => Some(
                    cursor_scope
                        .consume(store, &request.provider, token)
                        .await?,
                ),
                None => None,
            };
            let response = request
                .client
                .video_view(
                    &binding.file_id,
                    &CodexVideoViewRequest {
                        start_seconds: input.start_seconds,
                        end_seconds: input.end_seconds,
                        fps: Some(input.fps),
                        resolution: input.resolution.clone(),
                        modalities: input.modalities.clone(),
                        cursor: upstream_cursor,
                    },
                    context,
                )
                .await
                .map_err(video_upstream_error)?;
            let next_cursor = match response.upstream_cursor.as_deref() {
                Some(upstream) => Some(
                    cursor_scope
                        .issue(store, &request.provider, upstream)
                        .await
                        // The upstream read already completed even when Redis or
                        // the video's remaining lifetime prevents cursor issuance.
                        .map_err(|error| error.with_observed_send_state(UpstreamSendState::Sent))?,
                ),
                None => None,
            };
            let mut content = response.content;
            for item in &mut content {
                if let CodexVideoContent::Text { text } = item {
                    *text = text
                        .replace(&format!("sediment://{}", binding.file_id), &input.video_id)
                        .replace(&binding.file_id, &input.video_id);
                }
            }
            Ok(
                json!({"video_id":input.video_id,"content":content,"has_more":response.has_more,"next_cursor":next_cursor}),
            )
        }
    }
}

async fn current_response(
    request: &ColdVideo,
    key: &ProviderSessionAffinityKey,
    video_id: &str,
) -> Result<Value, ProviderError> {
    let resource = request
        .owner
        .selector
        .resource_store()
        .load_resource(&request.provider, key)
        .await
        .map_err(|_| video_store_error())?
        .ok_or_else(video_expired)?;
    Ok(VideoBinding::decode(&resource)?.response(video_id))
}

fn parse_action(request: &ProviderHttpRequest) -> Result<VideoAction, ProviderError> {
    if request.method() != ProviderHttpMethod::Post
        || request.query().is_some()
        || request.payload().protocol() != PROVIDER_NAME
        || request.payload().body().len() > 16 * 1024
        || request
            .payload()
            .body()
            .iter()
            .find(|byte| !byte.is_ascii_whitespace())
            != Some(&b'{')
        || request.headers().iter().any(|header| {
            !header.name().eq_ignore_ascii_case("content-type")
                || header.value().as_ref() != b"application/json"
        })
    {
        return Err(video_invalid());
    }
    match request.endpoint() {
        CREATE => {
            let input: CreateInput =
                serde_json::from_slice(request.payload().body()).map_err(|_| video_invalid())?;
            if input.filename.trim().is_empty()
                || matches!(input.filename.as_str(), "." | "..")
                || input.filename.len() > 255
                || input
                    .filename
                    .chars()
                    .any(|ch| ch.is_control() || matches!(ch, '/' | '\\'))
                || input.size_bytes == 0
                || input.mime_type.len() > 127
                || !input
                    .mime_type
                    .strip_prefix("video/")
                    .is_some_and(|subtype| {
                        !subtype.is_empty()
                            && subtype.bytes().all(|byte| {
                                byte.is_ascii_alphanumeric() || b"!#$&^_.+-".contains(&byte)
                            })
                    })
                || input.model.is_empty()
            {
                return Err(video_invalid());
            }
            Ok(VideoAction::Create(input))
        }
        COMPLETE => {
            let input: CompleteInput =
                serde_json::from_slice(request.payload().body()).map_err(|_| video_invalid())?;
            if !valid_video_id(&input.video_id) {
                return Err(video_expired());
            }
            Ok(VideoAction::Complete(input.video_id))
        }
        READ => {
            let input: ReadInput =
                serde_json::from_slice(request.payload().body()).map_err(|_| video_invalid())?;
            if !valid_video_id(&input.video_id) {
                return Err(video_expired());
            }
            if !input.start_seconds.is_finite()
                || !input.end_seconds.is_finite()
                || input.start_seconds < 0.0
                || input.end_seconds <= input.start_seconds
                || input.end_seconds - input.start_seconds > 60.0
                || !input.fps.is_finite()
                || input.fps <= 0.0
                || input.fps > 30.0
                || ((input.end_seconds - input.start_seconds) * input.fps).ceil() > 60.0
                || input.modalities.is_empty()
                || input.modalities.len() > 2
                || input
                    .modalities
                    .iter()
                    .any(|value| !matches!(value.as_str(), "frames" | "audio"))
                || (input.modalities.len() == 2 && input.modalities[0] == input.modalities[1])
                || input
                    .resolution
                    .as_ref()
                    .is_some_and(|resolution| match resolution {
                        Value::Number(number) => number
                            .as_u64()
                            .is_none_or(|value| value == 0 || value > 4096),
                        Value::String(value) => {
                            value.is_empty()
                                || value.len() > 32
                                || !value.bytes().all(|byte| {
                                    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')
                                })
                        }
                        _ => true,
                    })
            {
                return Err(video_invalid());
            }
            if input
                .cursor
                .as_deref()
                .is_some_and(|token| !cursor::valid_gateway_cursor(token))
            {
                return Err(cursor::invalid_cursor());
            }
            Ok(VideoAction::Read(input))
        }
        _ => Err(video_failure(
            ProviderErrorKind::Unsupported,
            UpstreamSendState::NotSent,
        )),
    }
}

fn valid_video_id(value: &str) -> bool {
    value.strip_prefix("video_").is_some_and(|suffix| {
        suffix.len() == 32
            && suffix
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}

fn video_key(client: &str, video_id: &str) -> Result<ProviderSessionAffinityKey, ProviderError> {
    let mut hash = Sha256::new();
    for part in ["openai-native-video-v1", client, video_id] {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part.as_bytes());
    }
    ProviderSessionAffinityKey::try_new(hex::encode(hash.finalize()))
        .map_err(|_| video_store_error())
}

fn safe_metadata(metadata: &Value) -> Value {
    let mut safe = Map::new();
    for key in [
        "duration",
        "duration_seconds",
        "width",
        "height",
        "fps",
        "frame_rate",
        "has_audio",
        "audio_channels",
        "sample_rate",
        "format",
        "mime_type",
    ] {
        if let Some(value) = metadata.get(key).filter(|value| match key {
            "duration" | "duration_seconds" => value
                .as_f64()
                .is_some_and(|value| value.is_finite() && value >= 0.0),
            "fps" | "frame_rate" => value
                .as_f64()
                .is_some_and(|value| value.is_finite() && value > 0.0),
            "width" | "height" | "audio_channels" | "sample_rate" => {
                value.as_u64().is_some_and(|value| value > 0)
            }
            "has_audio" => value.is_boolean(),
            "format" | "mime_type" => value.as_str().is_some_and(|value| {
                !value.is_empty()
                    && value.len() <= 64
                    && value
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"/_-.".contains(&byte))
            }),
            _ => false,
        }) {
            safe.insert(key.to_owned(), value.clone());
        }
    }
    Value::Object(safe)
}

fn metadata_state(
    metadata: &Value,
    reference: CodexVideoReference,
) -> Result<VideoState, CodexVideoError> {
    let safe = safe_metadata(metadata);
    match metadata.get("status") {
        Some(Value::String(status)) if matches!(status.as_str(), "failed" | "error") => {
            Ok(VideoState::Failed)
        }
        Some(Value::String(status)) if status == "expired" => Ok(VideoState::Expired),
        _ if metadata.get("error").is_some_and(|error| !error.is_null()) => {
            Err(CodexVideoError::Protocol)
        }
        Some(Value::String(status)) if matches!(status.as_str(), "processing" | "pending") => {
            Ok(VideoState::MetadataPending { reference })
        }
        Some(Value::String(status))
            if matches!(status.as_str(), "ready" | "success" | "completed") =>
        {
            Ok(VideoState::Ready { metadata: safe })
        }
        None if safe.as_object().is_some_and(|safe| !safe.is_empty()) => {
            Ok(VideoState::Ready { metadata: safe })
        }
        // 未知状态和无可识别数据的成功 HTTP 响应不能销毁可供后续轮询的引用。
        _ => Err(CodexVideoError::Protocol),
    }
}

fn ensure_binding_unexpired(binding: &VideoBinding) -> Result<(), ProviderError> {
    if binding.expires_at <= unix_seconds() {
        Err(video_expired())
    } else {
        Ok(())
    }
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn video_failure(kind: ProviderErrorKind, sent: UpstreamSendState) -> ProviderError {
    provider_error(kind, sent).with_retry_prohibited()
}
fn video_invalid() -> ProviderError {
    video_failure(
        ProviderErrorKind::InvalidRequest,
        UpstreamSendState::NotSent,
    )
}
fn video_expired() -> ProviderError {
    video_invalid().with_client_visible_upstream_error(ClientVisibleUpstreamError::new(
        "The video was not found or has expired.",
        Some("video_expired".to_owned()),
        None,
    ))
}
fn video_store_error() -> ProviderError {
    video_failure(
        ProviderErrorKind::ProviderInfrastructureUnavailable,
        UpstreamSendState::NotSent,
    )
    .with_diagnostic(
        ProviderDiagnostic::new("OpenAI video resource storage is unavailable")
            .with_classification("video", "resource_unavailable"),
    )
}
fn video_upstream_error(error: CodexVideoError) -> ProviderError {
    let kind = match error {
        CodexVideoError::BodyTooLarge | CodexVideoError::MediaTooLarge => return video_failure(ProviderErrorKind::MessageTooBig,UpstreamSendState::Sent)
            .with_client_visible_upstream_error(ClientVisibleUpstreamError::new("The video response exceeded its limit. Shorten the time range, lower fps or read modalities separately.",Some("video_media_limit_exceeded".to_owned()),None)),
        CodexVideoError::UnsupportedAuthentication => ProviderErrorKind::Unsupported,
        CodexVideoError::InvalidRequest => ProviderErrorKind::InvalidRequest,
        CodexVideoError::HttpStatus(401) => ProviderErrorKind::Unauthorized,
        CodexVideoError::HttpStatus(403) => ProviderErrorKind::PermissionDenied,
        CodexVideoError::HttpStatus(429) => ProviderErrorKind::RateLimited,
        CodexVideoError::HttpStatus(_) | CodexVideoError::Tool => ProviderErrorKind::Unavailable,
        CodexVideoError::Transport => ProviderErrorKind::Transport,
        CodexVideoError::Timeout => ProviderErrorKind::Timeout,
        CodexVideoError::Protocol => ProviderErrorKind::Protocol,
    };
    video_failure(kind, UpstreamSendState::Sent).with_diagnostic(
        ProviderDiagnostic::new(error.to_string()).with_classification("video", "upstream_failure"),
    )
}

mod cursor;

#[cfg(test)]
mod tests;
