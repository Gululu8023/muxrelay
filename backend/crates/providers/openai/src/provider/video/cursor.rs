//! 网关游标只引用固定视频绑定及原始读取参数；原始上游值不出 Provider 边界。

use super::*;
use gateway_core::provider_ports::ProviderSessionAffinityPort;

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct CursorParameters {
    start_seconds: f64,
    end_seconds: f64,
    fps: f64,
    resolution: Option<Value>,
    modalities: Vec<String>,
}

impl CursorParameters {
    fn from_input(input: &ReadInput) -> Self {
        Self {
            start_seconds: input.start_seconds,
            end_seconds: input.end_seconds,
            fps: input.fps,
            resolution: input.resolution.clone(),
            modalities: input.modalities.clone(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CursorRecord {
    schema_version: u32,
    client_key_id: String,
    video_id: String,
    account_id: String,
    oauth_identity: String,
    parameters: CursorParameters,
    expires_at: u64,
    upstream_cursor: Option<String>,
}

pub(super) struct VideoCursorScope<'a> {
    client_key_id: &'a str,
    binding: &'a VideoBinding,
    input: &'a ReadInput,
}

impl<'a> VideoCursorScope<'a> {
    pub(super) fn new(
        client_key_id: &'a str,
        binding: &'a VideoBinding,
        input: &'a ReadInput,
    ) -> Self {
        Self {
            client_key_id,
            binding,
            input,
        }
    }

    pub(super) async fn issue(
        &self,
        store: &dyn ProviderSessionAffinityPort,
        provider: &ProviderKind,
        upstream: &str,
    ) -> Result<String, ProviderError> {
        ensure_binding_unexpired(self.binding)?;
        let token = format!("vc_{}", Uuid::new_v4().simple());
        let key = cursor_key(self.client_key_id, &token)?;
        let remaining = self
            .binding
            .expires_at
            .checked_sub(unix_seconds())
            .filter(|remaining| *remaining > 0)
            .ok_or_else(invalid_cursor)?;
        let record = CursorRecord {
            schema_version: 1,
            client_key_id: self.client_key_id.to_owned(),
            video_id: self.input.video_id.clone(),
            account_id: self.binding.account_id.clone(),
            oauth_identity: self.binding.oauth_identity.clone(),
            parameters: CursorParameters::from_input(self.input),
            expires_at: self.binding.expires_at,
            upstream_cursor: Some(upstream.to_owned()),
        };
        let payload = serde_json::to_string(&record).map_err(|_| video_store_error())?;
        store
            .create_resource(provider, &key, &payload, Duration::from_secs(remaining))
            .await
            .map_err(|_| video_store_error())?
            .ok_or_else(video_store_error)?;
        Ok(token)
    }

    pub(super) async fn consume(
        &self,
        store: &dyn ProviderSessionAffinityPort,
        provider: &ProviderKind,
        token: &str,
    ) -> Result<String, ProviderError> {
        if !valid_gateway_cursor(token) {
            return Err(invalid_cursor());
        }
        let key = cursor_key(self.client_key_id, token)?;
        let snapshot = store
            .load_resource(provider, &key)
            .await
            .map_err(|_| video_store_error())?
            .ok_or_else(invalid_cursor)?;
        let mut record: CursorRecord =
            serde_json::from_str(snapshot.payload()).map_err(|_| invalid_cursor())?;
        if record.schema_version != 1
            || record.expires_at <= unix_seconds()
            || record.expires_at > self.binding.expires_at
            || record.client_key_id != self.client_key_id
            || record.video_id != self.input.video_id
            || record.account_id != self.binding.account_id
            || record.oauth_identity != self.binding.oauth_identity
        {
            return Err(invalid_cursor());
        }
        let upstream = record
            .upstream_cursor
            .take()
            .filter(|value| {
                !value.is_empty() && value.len() <= 8192 && !value.chars().any(char::is_control)
            })
            .ok_or_else(invalid_cursor)?;
        if record.parameters != CursorParameters::from_input(self.input) {
            return Err(video_failure(
                ProviderErrorKind::InvalidRequest,
                UpstreamSendState::NotSent,
            )
            .with_client_visible_upstream_error(ClientVisibleUpstreamError::new(
                "The video cursor does not match these read parameters.",
                Some("video_cursor_parameters_mismatch".to_owned()),
                None,
            )));
        }
        // 外部游标可能仅能消费一次：发送前原子消费，失败及并发重试不能重复读取或计费。
        let payload = serde_json::to_string(&record).map_err(|_| video_store_error())?;
        store
            .compare_exchange_resource(provider, &key, &snapshot, &payload)
            .await
            .map_err(|_| video_store_error())?
            .ok_or_else(invalid_cursor)?;
        Ok(upstream)
    }
}

pub(super) fn valid_gateway_cursor(token: &str) -> bool {
    token.strip_prefix("vc_").is_some_and(|suffix| {
        suffix.len() == 32
            && suffix
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}

pub(super) fn invalid_cursor() -> ProviderError {
    video_failure(
        ProviderErrorKind::InvalidRequest,
        UpstreamSendState::NotSent,
    )
    .with_client_visible_upstream_error(ClientVisibleUpstreamError::new(
        "The video cursor is invalid or has expired.",
        Some("video_cursor_invalid".to_owned()),
        None,
    ))
}

fn cursor_key(client: &str, token: &str) -> Result<ProviderSessionAffinityKey, ProviderError> {
    let mut hash = Sha256::new();
    for part in ["openai-native-video-cursor-v1", client, token] {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part.as_bytes());
    }
    ProviderSessionAffinityKey::try_new(hex::encode(hash.finalize()))
        .map_err(|_| video_store_error())
}

#[cfg(test)]
mod tests;
