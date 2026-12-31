//! 首部与最近事件同时保留，流式 delta 合并，所有淘汰均有计数

use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Serialize;
use serde_json::{Value, json};

use crate::error::ProviderError;

#[cfg(test)]
mod tests;

use super::capture::{bounded, diagnostic_event_json, diagnostic_event_type, secret_key};
use super::{ProbeEvent, QualityCapture, body_fingerprint, diagnostic_headers};

/// 完整诊断快照的编码上限，生产者与持久化适配器共用
pub const MAX_TRACE_SNAPSHOT_BYTES: usize = 128 * 1024;

/// 完整请求正文的原文检查上限；超过此范围时保留摘要而不保存原文。
pub const MAX_REQUEST_DUMP_INSPECTION_BYTES: usize = 1024 * 1024;

/// 模型请求的完整 JSON 原文是否可以进入显式 request_dump。
/// 畸形普通 JSON 仍可用于解析排障；无法完成分类的字符串、媒体或签名地址不保存。
#[must_use]
pub fn request_dump_body_is_safe(bytes: &[u8]) -> bool {
    if bytes.len() > MAX_REQUEST_DUMP_INSPECTION_BYTES || std::str::from_utf8(bytes).is_err() {
        return false;
    }
    if let Ok(value) = serde_json::from_slice::<Value>(bytes)
        && !request_dump_value_is_safe(&value)
    {
        return false;
    }
    // 原文还可能含被重复字段覆盖的媒体；无论解析是否成功，都检查完整字符串 token。
    let mut index = 0;
    let mut last_key = None;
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
            return false;
        }
        index += 1;
        let Ok(token) = serde_json::from_slice::<String>(&bytes[start..index]) else {
            return false;
        };
        let key = bytes[index..]
            .iter()
            .find(|byte| !byte.is_ascii_whitespace())
            == Some(&b':');
        let marked = media_token(&token)
            && (key
                || !matches!(token.as_str(), "image" | "audio" | "video")
                || matches!(last_key.as_deref(), Some("type" | "modalities")));
        if marked || media_mime(&token) || sensitive_media_string(&token) {
            return false;
        }
        if key {
            last_key = Some(token);
        }
    }
    true
}

/// 与传输层压缩前的 JSON 判定共用，避免对压缩后字节误判为普通请求。
#[must_use]
pub fn request_dump_value_is_safe(value: &Value) -> bool {
    fn inspect(value: &Value, depth: usize, inspected: &mut usize) -> bool {
        if depth > 128 || *inspected > MAX_REQUEST_DUMP_INSPECTION_BYTES {
            return false;
        }
        match value {
            Value::Object(fields) => fields.iter().all(|(key, value)| {
                *inspected = inspected.saturating_add(key.len());
                if matches!(key.as_str(), "type" | "modalities") {
                    let marked = match value {
                        Value::String(kind) => media_token(kind),
                        Value::Array(kinds) => kinds
                            .iter()
                            .any(|kind| kind.as_str().is_some_and(media_token)),
                        _ => false,
                    };
                    if marked {
                        return false;
                    }
                }
                if media_token(key)
                    || matches!(key.as_str(), "mimeType" | "mime_type")
                        && value.as_str().is_some_and(media_mime)
                {
                    return false;
                }
                inspect(value, depth + 1, inspected)
            }),
            Value::Array(values) => values
                .iter()
                .all(|value| inspect(value, depth + 1, inspected)),
            Value::String(text) => {
                *inspected = inspected.saturating_add(text.len());
                *inspected <= MAX_REQUEST_DUMP_INSPECTION_BYTES && !sensitive_media_string(text)
            }
            _ => true,
        }
    }
    inspect(value, 0, &mut 0)
}

/// 模型 HTTP / WebSocket 的原文头不能保存账号或客户端凭据。
/// 其他非模型显式诊断仍由原有 headers API 决定，不扩大其行为变化。
#[must_use]
pub fn request_dump_header_is_safe(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    !secret_key(&name)
        && !name.contains("credential")
        && !name.contains("signature")
        && !matches!(
            name.as_str(),
            "openai-organization"
                | "openai-project"
                | "openai-account-id"
                | "chatgpt-account-id"
                | "sec-websocket-protocol"
        )
        && !name.ends_with("-url")
}

/// 原文头可能由未知字段携带签名或媒体 URI；检查值而不输出其内容。
#[must_use]
pub fn request_dump_header_value_is_safe(value: &[u8]) -> bool {
    !sensitive_media_string(&String::from_utf8_lossy(value))
}

fn media_token(token: &str) -> bool {
    matches!(
        token,
        "input_image"
            | "output_image"
            | "image"
            | "image_url"
            | "image_generation"
            | "image_generation_call"
            | "input_audio"
            | "output_audio"
            | "audio"
            | "audio_url"
            | "input_video"
            | "video"
            | "video_url"
            | "input_file"
            | "file_data"
            | "file_url"
            | "b64_json"
    ) || token.starts_with("response.audio.")
        || token.starts_with("response.output_audio.")
}

fn media_mime(value: &str) -> bool {
    ["image/", "audio/", "video/"].iter().any(|prefix| {
        value
            .as_bytes()
            .get(..prefix.len())
            .is_some_and(|value| value.eq_ignore_ascii_case(prefix.as_bytes()))
    })
}

fn sensitive_media_string(value: &str) -> bool {
    // URI scheme 和 MIME 类型不区分 ASCII 大小写；按冒号定位，避免复制长文本。
    if value.match_indices(':').any(|(separator, _)| {
        let before = &value.as_bytes()[..separator];
        let after = &value[separator + 1..];
        let scheme = |name: &[u8]| {
            before
                .get(before.len().saturating_sub(name.len())..)
                .is_some_and(|value| value.eq_ignore_ascii_case(name))
        };
        scheme(b"data") && (separator == 4 || media_mime(after))
            || scheme(b"sediment") && after.starts_with("//")
    }) {
        return true;
    }
    if !value.contains("://") || !value.contains('?') {
        return false;
    }
    // 文本可能有中文前缀或 Markdown；从 scheme 开始检查，不要求整个词是 URL。
    value.split_whitespace().any(|token| {
        let mut candidates = 0;
        token.match_indices("://").any(|(separator, _)| {
            candidates += 1;
            // 每个词最多检查八个后缀，避免连续 scheme 造成平方级 URL 解析。
            if candidates > 8 {
                return true;
            }
            let prefix = &token[..separator];
            let start = if prefix
                .get(separator.saturating_sub(5)..)
                .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https"))
            {
                separator - 5
            } else if prefix
                .get(separator.saturating_sub(4)..)
                .is_some_and(|scheme| scheme.eq_ignore_ascii_case("http"))
            {
                separator - 4
            } else {
                return false;
            };
            // 括号、引号及 IPv6 方括号可能属于合法 URL；不能在 query 前截断。
            let candidate = &token[start..];
            url::Url::parse(candidate).ok().is_some_and(|url| {
                url.query_pairs().any(|(key, _)| {
                    matches!(
                        key.to_ascii_lowercase().as_str(),
                        "sig"
                            | "signature"
                            | "token"
                            | "x-amz-signature"
                            | "x-goog-signature"
                            | "se"
                            | "sv"
                    )
                })
            })
        })
    })
}

const MAX_EVENTS: usize = 128;
const HEAD_EVENTS: usize = 8;
const MAX_DATA_BYTES: usize = 4096;
const MAX_BUFFER_BYTES: usize = MAX_TRACE_SNAPSHOT_BYTES / 2;
const MAX_EVIDENCE_EVENTS: usize = 64;
const MAX_EVIDENCE_DATA_BYTES: usize = 16 * 1024;
const MAX_EVIDENCE_BUFFER_BYTES: usize = MAX_TRACE_SNAPSHOT_BYTES / 2;

/// 显式传给异步任务的关联上下文；默认值禁用捕获，避免全局请求映射
#[derive(Clone, Default)]
pub struct TraceContext {
    /// 独立于常规诊断时间线，仅质量检测会提供题目白名单和下游观察者。
    pub(crate) quality: Option<Arc<QualityCapture>>,
    state: Option<Arc<Mutex<TraceState>>>,
    attempt_index: u32,
    exchange_id: Option<u64>,
}

impl std::fmt::Debug for TraceContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TraceContext")
            .field("attempt_index", &self.attempt_index)
            .field("exchange_id", &self.exchange_id)
            .finish_non_exhaustive()
    }
}

struct TraceState {
    request_id: String,
    started_at_ms: u128,
    started: Instant,
    sequence: u64,
    exchanges: u64,
    wire_frames: u64,
    wire_bytes: u64,
    media_dumps_suppressed: bool,
    dropped_events: u64,
    dropped_evidence_events: u64,
    bytes: usize,
    evidence_bytes: usize,
    evidence_events: usize,
    stage_counts: BTreeMap<&'static str, u64>,
    stage_count_overflow: u64,
    events: VecDeque<TraceEvent>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TraceEvent {
    sequence: u64,
    last_sequence: u64,
    elapsed_ms: u64,
    last_elapsed_ms: u64,
    attempt_index: u32,
    exchange_id: Option<u64>,
    stage: &'static str,
    count: u64,
    data: Value,
    #[serde(skip)]
    bytes: usize,
    #[serde(skip)]
    evidence: bool,
}

impl TraceContext {
    #[must_use]
    pub fn is_quality_check(&self) -> bool {
        self.quality.is_some()
    }

    pub fn quality_sending(&self) {
        if let Some(capture) = &self.quality {
            (capture.observer)(ProbeEvent::Sending);
        }
    }

    pub fn quality_response(&self, status: Option<u16>) {
        if let Some(capture) = &self.quality {
            (capture.observer)(ProbeEvent::Response(status));
        }
    }

    pub fn quality_progress(&self) {
        if let Some(capture) = &self.quality {
            (capture.observer)(ProbeEvent::Progress);
        }
    }

    /// 仅诊断分支读取上游明示字段，禁止用计费或协议兼容层的回填值代替观测。
    pub fn quality_model(&self, model: Option<&str>) {
        if let Some(capture) = &self.quality
            && let Some(model) = model
                .filter(|m| !m.is_empty() && m.len() <= 256 && !m.chars().any(char::is_control))
        {
            (capture.observer)(ProbeEvent::ResponseModel(model.into()));
        }
    }
    pub fn quality_finish(&self, reason: Option<crate::event::FinishReason>) {
        if let Some(capture) = &self.quality {
            (capture.observer)(ProbeEvent::Completed(reason));
        }
    }
    /// 由 Provider 在 Guard、账号协议适配与隐私处理之后调用，不接收任何 header。
    pub fn quality_body(&self, body: &serde_json::Map<String, Value>) {
        if let Some(capture) = &self.quality {
            capture.observe(body);
        }
    }
    /// 是否已启用请求诊断，供调用方避免构造不会保存的事实
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.state.is_some()
    }

    /// 一个模型请求只创建一次，所有 attempt 共享同一有界时间线
    #[must_use]
    pub fn new(request_id: &str) -> Self {
        Self {
            state: Some(Arc::new(Mutex::new(TraceState {
                request_id: bounded(request_id, 128),
                started_at_ms: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis(),
                started: Instant::now(),
                sequence: 0,
                exchanges: 0,
                wire_frames: 0,
                wire_bytes: 0,
                media_dumps_suppressed: false,
                dropped_events: 0,
                dropped_evidence_events: 0,
                bytes: 0,
                evidence_bytes: 0,
                evidence_events: 0,
                stage_counts: BTreeMap::new(),
                stage_count_overflow: 0,
                events: VecDeque::new(),
            }))),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn attempt(&self, attempt_index: u32) -> Self {
        Self {
            state: self.state.clone(),
            quality: self.quality.clone(),
            attempt_index,
            exchange_id: None,
        }
    }

    /// 一个 attempt 中的每次实际 transport exchange 也有独立编号
    #[must_use]
    pub fn exchange(&self, transport: &'static str) -> Self {
        let mut context = self.clone();
        if let Some(state) = &self.state {
            let mut state = state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state.exchanges += 1;
            context.exchange_id = Some(state.exchanges);
        }
        context.record("upstream.exchange.started", json!({"transport": transport}));
        context
    }

    /// details 只允许调用方构造的诊断事实；不接收原始请求/响应正文
    pub fn record(&self, stage: &'static str, data: Value) {
        self.push(stage, data, false);
    }

    /// 仅接收 owner 提取的有界安全事实，预留预算避免被常规流事件挤掉
    pub fn record_evidence(&self, stage: &'static str, data: Value) {
        self.push_with_retention(stage, data, false, true, MAX_EVIDENCE_DATA_BYTES);
    }

    /// 诊断正文与导出分类来自同一失败，导出路径不接收任意 JSON 或上游文案
    pub fn record_provider_failure(&self, error: &ProviderError) {
        if !self.is_enabled() {
            return;
        }
        let data = json!({
            "kind": error.kind().as_str(), "sendState": error.send_state().as_str(),
            "recovery": {
                "replaySafe": error.replay_is_safe(),
                "retryProhibited": error.retry_is_prohibited(),
                "sameAccountRetryBlocked": error.same_account_retry_blocked(),
                "sameAccountCredentialRetry": error.retries_same_account(),
                "intent": error.pre_delivery_retry().map(|intent| format!("{intent:?}")),
                "continuationFailure": error.continuation_failure().map(|failure| format!("{failure:?}")),
                "continuationDisposition": error.continuation_recovery_disposition().map(|disposition| format!("{disposition:?}")),
                "retryAfterMs": error.retry_after().map(|delay| delay.as_millis()),
            },
            "diagnostic": error.diagnostic().map(|diagnostic| json!({
                "stage": diagnostic.stage(), "code": diagnostic.code(), "message": diagnostic.as_str(),
            })),
            "upstreamStatus": error.upstream_status(),
            "upstreamRequestId": error.upstream_request_id().map(|id| id.as_str()),
        });
        self.push("attempt.failed", data, false);
    }

    /// 同一个头部边界只采集一次：默认脱敏，显式开启 dump 时另存完整字节
    /// facts 必须为调用方构造的安全对象；仅受控诊断头可明文保留，完整头部另存 dump
    pub fn headers<'a>(
        &self,
        stage: &'static str,
        mut facts: Value,
        headers: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    ) {
        if self.state.is_none() {
            return;
        }
        let Some(facts_object) = facts.as_object_mut() else {
            return;
        };
        let headers: Vec<_> = headers.into_iter().collect();
        let summary = diagnostic_headers(
            headers
                .iter()
                .map(|(name, value)| (*name, std::str::from_utf8(value).unwrap_or("<binary>"))),
        );
        facts_object.insert("headers".to_owned(), summary);
        self.record(stage, facts);
        if tracing::enabled!(target: "request_dump", tracing::Level::INFO) {
            let values: Vec<_> = headers
                .iter()
                .filter(|(_, value)| request_dump_header_value_is_safe(value))
                .map(|(name, value)| json!({"name": name, "valueBase64": STANDARD.encode(value)}))
                .collect();
            if let Ok(bytes) = serde_json::to_vec(&json!({"headers": values})) {
                self.dump(stage, &bytes);
            }
        }
    }

    /// 入站 JSON 先记录再解析业务语义，包括未知事件和 metadata
    /// 原文仅在现有 request_dump 开关打开时写入其独立文件
    pub fn capture(&self, stage: &'static str, bytes: &[u8]) {
        self.dump(stage, bytes);
        self.capture_event(stage, bytes);
    }

    /// 模型媒体仅保留既有安全摘要，不把内联音视频或签名地址送入原文日志。
    pub fn capture_model_request(&self, stage: &'static str, bytes: &[u8]) {
        if self.state.is_none() || !tracing::enabled!(target: "request_dump", tracing::Level::INFO)
        {
            self.capture_event(stage, bytes);
            return;
        }
        if request_dump_body_is_safe(bytes) {
            self.dump(stage, bytes);
        } else {
            self.suppress_media_dumps();
        }
        self.capture_event(stage, bytes);
    }

    /// 一旦模型输入含媒体，所有 attempt / exchange 共享禁录状态，防上游响应回显。
    /// 安全摘要仍保留；普通文本及其他显式原文诊断不受影响。
    pub fn suppress_media_dumps(&self) {
        if let Some(state) = &self.state {
            state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .media_dumps_suppressed = true;
        }
    }

    /// StreamCapture 已转储原始 chunk 时，只提取完整事件的安全摘要
    pub fn capture_event(&self, stage: &'static str, bytes: &[u8]) {
        self.capture_named_event(stage, bytes, None);
    }

    pub fn capture_named_event(&self, stage: &'static str, bytes: &[u8], name: Option<&str>) {
        if self.state.is_none() {
            return;
        }
        let fingerprint = body_fingerprint(bytes);
        if bytes.len() > 128 * 1024 {
            self.record("capture.gap", json!({"reason": "json_inspection_size_limit", "stage": stage, "body": fingerprint}));
            return;
        }
        let parsed = serde_json::from_slice::<Value>(bytes).ok();
        let event_type = parsed
            .as_ref()
            .and_then(|v| v.get("type"))
            .and_then(Value::as_str)
            .or(name);
        // 后缀只用于观测合并，不授予明文权限；未知事件用摘要区分，避免合并成同一类
        let delta = event_type.is_some_and(|kind| kind.ends_with(".delta"));
        let data = json!({
            "body": fingerprint,
            "eventType": event_type.map(diagnostic_event_type),
            "jsonValid": parsed.is_some(),
            "metadata": parsed.as_ref().filter(|_| !delta)
                .map(|value| diagnostic_event_json(value, stage)),
        });
        self.push(stage, data, delta);
    }

    /// 只记录业务解析边界；metadata 已由 transport 在解析前捕获
    pub fn wire_event(&self, protocol: &str, event_type: Option<&str>) {
        let delta = event_type.is_some_and(|kind| kind.ends_with(".delta"));
        self.push(
            "provider.event",
            json!({
                "protocol": protocol,
                "eventType": event_type.map(diagnostic_event_type),
            }),
            delta,
        );
    }

    /// 完整报文捕获与摘要使用相同 request / attempt / exchange ID
    pub fn dump(&self, stage: &'static str, bytes: &[u8]) {
        if !tracing::enabled!(target: "request_dump", tracing::Level::INFO) {
            return;
        }
        if let Some(state) = &self.state {
            let mut state = state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if state.media_dumps_suppressed {
                return;
            }
            state.wire_frames += 1;
            state.wire_bytes = state.wire_bytes.saturating_add(bytes.len() as u64);
            let wire_sequence = state.wire_frames;
            let chunk_count = bytes.len().div_ceil(32 * 1024).max(1);
            // 图像或大型 WebSocket 帧也必须遵守单条日志的大小上限
            for chunk_index in 0..chunk_count {
                let start = chunk_index * 32 * 1024;
                let chunk = &bytes[start..bytes.len().min(start + 32 * 1024)];
                tracing::info!(target: "request_dump", request_id = %state.request_id,
                    attempt_index = self.attempt_index, exchange_id = self.exchange_id,
                    stage, wire_sequence, chunk_index, chunk_count,
                    body_bytes = bytes.len(), body_base64 = %STANDARD.encode(chunk),
                    contains_sensitive_data = true, "diagnostic wire capture");
            }
        }
    }

    /// 与请求终态原子持久化；旧记录没有此字段，不伪造历史时间线
    #[must_use]
    pub fn snapshot(&self) -> Option<Value> {
        let mut state = self
            .state
            .as_ref()?
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        loop {
            let snapshot = state.snapshot();
            if snapshot.to_string().len() <= MAX_TRACE_SNAPSHOT_BYTES {
                return Some(snapshot);
            }
            // 完整编码还包含计数与外层字段，超限时先淘汰普通事件并保留丢弃计数
            // 元数据本身无法容纳时省略诊断，不能让辅助观测阻断请求终态写入
            let index =
                regular_eviction_index(&state).or_else(|| evidence_eviction_index(&state))?;
            remove_event(&mut state, index);
        }
    }

    fn push(&self, stage: &'static str, data: Value, coalesce: bool) {
        self.push_with_retention(
            stage,
            data,
            coalesce,
            important_stage(stage),
            MAX_DATA_BYTES,
        );
    }

    fn push_with_retention(
        &self,
        stage: &'static str,
        mut data: Value,
        coalesce: bool,
        evidence: bool,
        data_limit: usize,
    ) {
        let Some(state) = &self.state else { return };
        let mut encoded = serde_json::to_vec(&data).unwrap_or_default();
        if encoded.len() > data_limit {
            let mut summary = json!({"truncated": true, "summary": body_fingerprint(&encoded),
                "eventType": data.get("eventType"), "body": data.get("body"),
                "jsonValid": data.get("jsonValid"),
            });
            if stage == "attempt.failed" {
                // 过长诊断的指纹不能挤掉已经由 Provider 分类的失败原因
                // 保持有界，完整诊断仍由终态错误记录保存
                summary = json!({"truncated": true, "summary": body_fingerprint(&encoded)});
                for key in ["kind", "sendState"] {
                    if let Some(value) = data.get(key).and_then(Value::as_str) {
                        summary[key] = json!(bounded(value, 64));
                    }
                }
                summary["upstreamStatus"] =
                    json!(data.get("upstreamStatus").and_then(Value::as_u64));
                if let Some(recovery) = data.get("recovery") {
                    let mut kept = json!({});
                    for key in [
                        "replaySafe",
                        "retryProhibited",
                        "sameAccountRetryBlocked",
                        "sameAccountCredentialRetry",
                    ] {
                        kept[key] = json!(recovery.get(key).and_then(Value::as_bool));
                    }
                    for key in ["intent", "continuationFailure", "continuationDisposition"] {
                        kept[key] = json!(
                            recovery
                                .get(key)
                                .and_then(Value::as_str)
                                .map(|value| bounded(value, 256))
                        );
                    }
                    kept["retryAfterMs"] =
                        json!(recovery.get("retryAfterMs").and_then(Value::as_u64));
                    summary["recovery"] = kept;
                }
                if let Some(diagnostic) = data.get("diagnostic").and_then(Value::as_object) {
                    let mut kept = json!({});
                    for (key, limit) in [("stage", 96), ("code", 96), ("message", 256)] {
                        if let Some(value) = diagnostic.get(key).and_then(Value::as_str) {
                            kept[key] = json!(bounded(value, limit));
                            if value.chars().count() > limit {
                                kept["truncated"] = json!(true);
                            }
                        }
                    }
                    summary["diagnostic"] = kept;
                }
            }
            data = summary;
            encoded = serde_json::to_vec(&data).unwrap_or_default();
        }
        let mut state = state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.sequence += 1;
        if state.stage_counts.contains_key(stage) || state.stage_counts.len() < 64 {
            *state.stage_counts.entry(stage).or_default() += 1;
        } else {
            state.stage_count_overflow += 1;
        }
        let sequence = state.sequence;
        let elapsed_ms = u64::try_from(state.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        if coalesce
            && let Some(last) = state.events.iter_mut().rev().find(|event| {
                !event.evidence
                    && event.stage == stage
                    && event.attempt_index == self.attempt_index
                    && event.exchange_id == self.exchange_id
            })
            && last.stage == stage
            && last.attempt_index == self.attempt_index
            && last.exchange_id == self.exchange_id
            && last.data.get("eventType") == data.get("eventType")
        {
            last.count += 1;
            last.last_sequence = sequence;
            last.last_elapsed_ms = elapsed_ms;
            return;
        }
        // 普通日志只输出有界安全事实；进程意外退出时仍可按 ID 检索已发生阶段
        tracing::info!(target: "request_trace", request_id = %state.request_id,
            attempt_index = self.attempt_index, exchange_id = self.exchange_id,
            sequence, elapsed_ms, stage, data = %data, "request trace");
        let bytes = encoded.len() + 256;
        state.bytes += bytes;
        if evidence {
            state.evidence_bytes += bytes;
            state.evidence_events += 1;
        }
        state.events.push_back(TraceEvent {
            sequence,
            last_sequence: sequence,
            elapsed_ms,
            last_elapsed_ms: elapsed_ms,
            attempt_index: self.attempt_index,
            exchange_id: self.exchange_id,
            stage,
            count: 1,
            data,
            bytes,
            evidence,
        });
        while state.events.len() > MAX_EVENTS
            || state.bytes.saturating_sub(state.evidence_bytes) > MAX_BUFFER_BYTES
            || state.evidence_bytes > MAX_EVIDENCE_BUFFER_BYTES
            || state.evidence_events > MAX_EVIDENCE_EVENTS
        {
            if state.evidence_bytes > MAX_EVIDENCE_BUFFER_BYTES
                || state.evidence_events > MAX_EVIDENCE_EVENTS
            {
                if let Some(index) = evidence_eviction_index(&state) {
                    remove_event(&mut state, index);
                }
                continue;
            }
            // 相比流中间的常规事件，优先保留失败与重试决策
            // 关键事实使用独立预算，只有自身超限才会淘汰
            if let Some(index) = regular_eviction_index(&state) {
                remove_event(&mut state, index);
            } else {
                break;
            }
        }
    }
}

impl TraceState {
    fn snapshot(&self) -> Value {
        json!({
            "schemaVersion": 3, "requestId": self.request_id,
            "startedAtUnixMs": self.started_at_ms, "totalEvents": self.sequence,
            "droppedEvents": self.dropped_events, "maxEvents": MAX_EVENTS,
            "captureMode": "sanitized", "events": self.events,
            "wireDumpEnabled": tracing::enabled!(target: "request_dump", tracing::Level::INFO),
            "wireFrames": self.wire_frames, "wireBytes": self.wire_bytes,
            "mediaDumpsSuppressed": self.media_dumps_suppressed,
            "maxBufferBytes": MAX_BUFFER_BYTES + MAX_EVIDENCE_BUFFER_BYTES, "headEvents": HEAD_EVENTS,
            "maxEvidenceEvents": MAX_EVIDENCE_EVENTS,
            "maxEvidenceDataBytes": MAX_EVIDENCE_DATA_BYTES,
            "maxEvidenceBufferBytes": MAX_EVIDENCE_BUFFER_BYTES,
            "droppedEvidenceEvents": self.dropped_evidence_events,
            "stageCounts": self.stage_counts,
            "stageCountOverflow": self.stage_count_overflow,
            "snapshotBoundary": "execution_finalization",
        })
    }
}

fn regular_eviction_index(state: &TraceState) -> Option<usize> {
    (HEAD_EVENTS..state.events.len().saturating_sub(8))
        .find(|index| !state.events[*index].evidence)
        .or_else(|| {
            (HEAD_EVENTS..state.events.len())
                .chain(0..HEAD_EVENTS.min(state.events.len()))
                .find(|index| !state.events[*index].evidence)
        })
}

fn evidence_eviction_index(state: &TraceState) -> Option<usize> {
    state
        .events
        .iter()
        .position(|event| event.evidence && event.stage != "request.routed")
        .or_else(|| state.events.iter().position(|event| event.evidence))
}

fn remove_event(state: &mut TraceState, index: usize) {
    if let Some(event) = state.events.remove(index) {
        state.bytes = state.bytes.saturating_sub(event.bytes);
        state.dropped_events += event.count;
        if event.evidence {
            state.evidence_bytes = state.evidence_bytes.saturating_sub(event.bytes);
            state.evidence_events = state.evidence_events.saturating_sub(1);
            state.dropped_evidence_events += event.count;
        }
    }
}

fn important_stage(stage: &str) -> bool {
    matches!(
        stage,
        "request.routed"
            | "attempt.started"
            | "account.selection"
            | "account.selected"
            | "attempt.failed"
            | "retry.decided"
            | "retry.policy"
            | "request.finished"
            | "upstream.exchange.started"
            | "upstream.response.headers"
            | "upstream.close"
            | "upstream.read.failed"
            | "upstream.payload.sent"
            | "capture.gap"
    )
}

impl Drop for TraceState {
    fn drop(&mut self) {
        tracing::info!(target: "request_trace", request_id = %self.request_id,
            stage = "request.trace.closed", total_events = self.sequence,
            dropped_events = self.dropped_events, wire_frames = self.wire_frames,
            wire_bytes = self.wire_bytes, "request diagnostic capture closed");
    }
}
