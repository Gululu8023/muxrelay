//! 连接测试与后台账号预热共用的真实执行链端口

use std::fmt;

use bytes::Bytes;
use futures::future::BoxFuture;

pub(crate) use crate::diagnostics::QualityCapture;
pub use crate::diagnostics::{ProbeEvent, ProbeObserver};
use crate::error::{
    ClientVisibleUpstreamResponse, GatewayError, GatewayErrorKind, OpaqueUpstreamValue,
    ProviderError, ProviderErrorKind, ProxyConnectionHint,
};
use crate::identity::ProviderKind;
use crate::routing::{UpstreamModelId, snapshot::QualityModelRejection};
use crate::{
    account::{AccountEligibilityPolicy, ProviderAccountId},
    operation::Operation,
    upstream::UpstreamSendState,
};

/// 探测始终固定账号
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountProbeTarget {
    ConnectionTest(ProviderAccountId),
    /// 后台预热固定账号，但必须遵守正常的启用、额度与冷却限制。
    Warmup(ProviderAccountId),
    /// 质量检测只允许正常可调度账号，不重放已发送或发送状态未知的请求。
    QualityCheck(ProviderAccountId),
}

/// 单个账号同时进行的检测题目上限，也是独立检测容量池的大小。
pub const QUALITY_CHECK_MAX_PARALLEL: u32 = 10;

impl AccountProbeTarget {
    pub fn account_id(&self) -> &ProviderAccountId {
        match self {
            Self::ConnectionTest(account) | Self::Warmup(account) | Self::QualityCheck(account) => {
                account
            }
        }
    }

    pub(super) fn into_selection(self) -> (ProviderAccountId, AccountEligibilityPolicy) {
        match self {
            Self::ConnectionTest(account) => {
                (account, AccountEligibilityPolicy::BypassForDiagnostic)
            }
            Self::Warmup(account) | Self::QualityCheck(account) => {
                (account, AccountEligibilityPolicy::Enforce)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AccountProbeRequest {
    pub target: AccountProbeTarget,
    pub provider_kind: ProviderKind,
    pub upstream_model: UpstreamModelId,
    pub operation: Operation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountProbeResult {
    pub text: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountProbeStage {
    pub stage: String,
    pub elapsed_ms: u64,
    pub duration_ms: u64,
    pub succeeded: bool,
    pub guard: Option<AccountProbeGuardDecision>,
    pub client_profile: Option<AccountProbeClientProfile>,
}

/// Provider 显式投影的客户端事实；不包含配置种子、设备或会话身份。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccountProbeClientProfile {
    pub mode: String,
    pub version: String,
    pub user_agent: String,
    pub entry: String,
    pub platform: String,
    pub arch: String,
    pub sdk_version: String,
    pub runtime_version: String,
    pub template_revision: String,
    pub version_source: String,
    pub verified_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountProbeGuardDecision {
    pub mode: String,
    pub action: super::prompt_guard::GuardAction,
    pub would_action: super::prompt_guard::GuardAction,
}

pub struct AccountProbeReport {
    pub result: Result<AccountProbeResult, AccountProbeError>,
    pub stages: Vec<AccountProbeStage>,
}

/// 仅供当前管理端连接测试展示的原始上游失败响应
///
/// 正文不进入 `Debug`、日志或持久化；Core 只在探测终态从原始 Provider 错误显式复制
#[derive(PartialEq, Eq)]
pub struct AccountProbeUpstreamResponse {
    status: u16,
    content_type: Option<Vec<u8>>,
    body: Bytes,
}

impl AccountProbeUpstreamResponse {
    pub(crate) fn from_client_response(response: &ClientVisibleUpstreamResponse) -> Self {
        Self {
            status: response.status(),
            content_type: response.content_type().map(<[u8]>::to_vec),
            body: response.body().clone(),
        }
    }

    #[must_use]
    pub const fn status(&self) -> u16 {
        self.status
    }

    #[must_use]
    pub fn content_type(&self) -> Option<&[u8]> {
        self.content_type.as_deref()
    }

    #[must_use]
    pub const fn body(&self) -> &Bytes {
        &self.body
    }
}

impl fmt::Debug for AccountProbeUpstreamResponse {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AccountProbeUpstreamResponse")
            .field("status", &self.status)
            .field(
                "content_type",
                &self.content_type.as_ref().map(|_| "<present>"),
            )
            .field("body", &"<redacted>")
            .finish()
    }
}

/// 连接测试失败发生的稳定责任边界
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountProbeErrorSource {
    Gateway,
    Provider,
    Upstream,
}

impl AccountProbeErrorSource {
    /// 返回管理端 wire 使用的稳定值
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Gateway => "gateway",
            Self::Provider => "provider",
            Self::Upstream => "upstream",
        }
    }
}

/// 只向质量检测交付可验证的同账号重试依据，不从错误文本、下游映射码或空回答推断。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeRetry {
    Prohibited,
    Unproven,
    NotSent,
    Rejected429,
}

impl ProbeRetry {
    pub(super) fn from_provider(error: &ProviderError) -> Self {
        // 未发送仅能证明重放安全，不能说明目标账号会恢复资格。空池和固定的
        // 本地拒绝没有可等待的容量或冷却证据，重新选择同一账号也无法补救。
        if error.retry_is_prohibited()
            || error.same_account_retry_blocked()
            || matches!(
                error.kind(),
                ProviderErrorKind::NoEligibleAccount | ProviderErrorKind::AccountPoolUnavailable
            )
        {
            return Self::Prohibited;
        }
        match error.send_state() {
            UpstreamSendState::NotSent
                if error.upstream_status().is_none()
                    && error.client_visible_upstream_response().is_none()
                    && error.upstream_failure_fields().is_none()
                    && error.upstream_code().is_none()
                    && matches!(
                        error.kind(),
                        ProviderErrorKind::Transport
                            | ProviderErrorKind::Timeout
                            | ProviderErrorKind::AccountCapacityUnavailable
                            | ProviderErrorKind::ConcurrencyQueueFull
                            | ProviderErrorKind::ConcurrencyQueueTimeout
                            | ProviderErrorKind::RateLimited
                            | ProviderErrorKind::Unavailable
                    ) =>
            {
                Self::NotSent
            }
            // 成功流内的限流事件不等价于完整 HTTP 拒绝，已发送时必须同时具备两项证明。
            UpstreamSendState::Sent
                if error.kind() == ProviderErrorKind::RateLimited
                    && error.replay_is_safe()
                    && error.upstream_status() == Some(429)
                    && error
                        .client_visible_upstream_response()
                        .is_some_and(|r| r.status() == 429) =>
            {
                Self::Rejected429
            }
            _ => Self::Unproven,
        }
    }
}

/// 管理端连接测试的终态错误
///
/// `gateway` 保留稳定分类，`upstream_response` 只面向本次认证管理请求展示源响应
#[derive(Debug)]
pub struct AccountProbeError {
    gateway: GatewayError,
    proxy_hint: Option<ProxyConnectionHint>,
    retry: ProbeRetry,
    provider_kind: Option<ProviderErrorKind>,
    connection_failed: bool,
    quality_rejection: Option<QualityModelRejection>,
    upstream_code: Option<OpaqueUpstreamValue>,
    upstream_status: Option<u16>,
    source: AccountProbeErrorSource,
    send_state: Option<UpstreamSendState>,
    upstream_response: Option<Box<AccountProbeUpstreamResponse>>,
}

impl AccountProbeError {
    #[must_use]
    pub fn new(
        gateway: GatewayError,
        source: AccountProbeErrorSource,
        send_state: Option<UpstreamSendState>,
        upstream_response: Option<AccountProbeUpstreamResponse>,
    ) -> Self {
        Self {
            gateway,
            proxy_hint: None,
            retry: ProbeRetry::Unproven,
            provider_kind: None,
            connection_failed: false,
            quality_rejection: None,
            upstream_code: None,
            upstream_status: None,
            source,
            send_state,
            upstream_response: upstream_response.map(Box::new),
        }
    }

    pub(super) fn quality_rejected(reason: QualityModelRejection) -> Self {
        let mut error = Self::new(
            GatewayError::new(
                GatewayErrorKind::Unsupported,
                "Model unavailable on this account.",
            ),
            AccountProbeErrorSource::Gateway,
            Some(UpstreamSendState::NotSent),
            None,
        );
        error.quality_rejection = Some(reason);
        error.retry = ProbeRetry::Prohibited;
        error
    }

    #[must_use]
    pub const fn quality_rejection(&self) -> Option<QualityModelRejection> {
        self.quality_rejection
    }

    /// 仅匹配 Provider 从上游提取的结构化错误码，不依赖正文或改写后的客户端文案。
    #[must_use]
    pub fn has_upstream_code(&self, expected: &str) -> bool {
        self.upstream_code
            .as_ref()
            .is_some_and(|code| code.as_str() == expected)
    }

    /// 仅返回 Provider 实际观测的状态。响应体可能读取失败，客户端响应也可能是恢复投影。
    #[must_use]
    pub const fn upstream_status(&self) -> Option<u16> {
        self.upstream_status
    }

    #[must_use]
    pub const fn kind(&self) -> GatewayErrorKind {
        self.gateway.kind()
    }

    #[must_use]
    pub const fn source(&self) -> AccountProbeErrorSource {
        self.source
    }

    #[must_use]
    pub const fn send_state(&self) -> Option<UpstreamSendState> {
        self.send_state
    }

    #[must_use]
    pub const fn retry(&self) -> ProbeRetry {
        self.retry
    }

    /// 下游映射前的 Provider 分类，用于区分网络、凭据等被合并的本地失败。
    #[must_use]
    pub const fn provider_kind(&self) -> Option<ProviderErrorKind> {
        self.provider_kind
    }

    /// 请求发出前未能建立到上游的连接
    #[must_use]
    pub const fn connection_failed(&self) -> bool {
        self.connection_failed
    }

    #[must_use]
    pub fn retry_after(&self) -> Option<std::time::Duration> {
        self.gateway.retry_after()
    }

    #[must_use]
    pub const fn proxy_hint(&self) -> Option<ProxyConnectionHint> {
        self.proxy_hint
    }

    #[must_use]
    pub fn client_message(&self) -> &str {
        self.gateway.client_message()
    }

    #[must_use]
    pub fn client_error_type(&self) -> Option<&str> {
        self.gateway.client_error_type()
    }

    #[must_use]
    pub fn client_error_code(&self) -> Option<&str> {
        self.gateway.client_error_code()
    }

    #[must_use]
    pub fn upstream_response(&self) -> Option<&AccountProbeUpstreamResponse> {
        self.upstream_response.as_deref()
    }
}

impl From<GatewayError> for AccountProbeError {
    fn from(gateway: GatewayError) -> Self {
        Self::new(gateway, AccountProbeErrorSource::Gateway, None, None)
    }
}

impl From<&ProviderError> for AccountProbeError {
    fn from(error: &ProviderError) -> Self {
        let upstream_response = error
            .client_visible_upstream_response()
            .map(AccountProbeUpstreamResponse::from_client_response);
        let has_upstream_facts = error.send_state() != UpstreamSendState::NotSent
            || error.upstream_status().is_some()
            || error.upstream_code().is_some()
            || error.client_visible_upstream_error().is_some()
            || upstream_response.is_some();
        let source = if has_upstream_facts {
            AccountProbeErrorSource::Upstream
        } else {
            AccountProbeErrorSource::Provider
        };
        let mut failure = Self::new(
            GatewayError::from_provider(error),
            source,
            Some(error.send_state()),
            upstream_response,
        );
        failure.retry = ProbeRetry::from_provider(error);
        failure.provider_kind = Some(error.kind());
        failure.upstream_code = error.upstream_code().cloned();
        failure.upstream_status = error.upstream_status();
        failure.connection_failed = error.send_state() == UpstreamSendState::NotSent
            && (error.kind() == ProviderErrorKind::Transport
                || error
                    .diagnostic()
                    .is_some_and(|diagnostic| diagnostic.stage() == Some("connect")));
        if source == AccountProbeErrorSource::Provider {
            failure.proxy_hint = error
                .diagnostic()
                .and_then(|diagnostic| diagnostic.proxy_hint());
        }
        failure
    }
}

#[cfg(test)]
mod tests;

pub trait AccountProbe: Send + Sync {
    fn probe_stream(
        &self,
        request: AccountProbeRequest,
        snapshot: std::sync::Arc<crate::routing::RuntimeSnapshot>,
        _observer: ProbeObserver,
        _cancel: crate::lifecycle::CancellationToken,
    ) -> BoxFuture<'_, Result<AccountProbeResult, AccountProbeError>> {
        self.probe(request, Some(snapshot))
    }
    /// 管理端读取诊断阶段事实，不把诊断写成业务请求。
    fn probe_report(&self, request: AccountProbeRequest) -> BoxFuture<'_, AccountProbeReport> {
        Box::pin(async move {
            AccountProbeReport {
                result: self.probe(request, None).await,
                stages: Vec::new(),
            }
        })
    }

    /// 诊断可使用指定的冻结快照；省略时使用当前发布视图
    fn probe(
        &self,
        request: AccountProbeRequest,
        snapshot: Option<std::sync::Arc<crate::routing::RuntimeSnapshot>>,
    ) -> BoxFuture<'_, Result<AccountProbeResult, AccountProbeError>>;
}
