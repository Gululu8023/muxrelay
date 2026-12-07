//! Client API Key 的 Command、Result 与安全秘密类型

use std::{collections::BTreeMap, fmt, num::NonZeroU16};

use chrono::{DateTime, Utc};

use gateway_core::{
    engine::budget::{ClientBudgetLimits, ClientBudgetStatus},
    policy::{ClientApiKeyId, PlaintextClientApiKey, RateLimits},
    routing::{AccountGroupId, ProviderKind},
};

use super::{AdminModelError, Revision, account_groups::AccountGroupRef};

pub type ProviderRequestProfileOverrides =
    BTreeMap<ProviderKind, gateway_core::account::OpaqueProviderData>;
pub type ProviderRequestProfileOverrideUpdates =
    BTreeMap<ProviderKind, Option<gateway_core::account::OpaqueProviderData>>;

/// Client Key 关联分组的数量与唯一性约束
pub fn validate_group_ids(group_ids: &[AccountGroupId]) -> Result<(), AdminModelError> {
    if group_ids.len() > 1000
        || group_ids
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != group_ids.len()
    {
        return Err(AdminModelError::InvalidClientKeyGroups);
    }
    Ok(())
}

/// 管理列表限制单页大小，避免同时展开过多预算与实时租约。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClientKeyPageSize(NonZeroU16);

impl ClientKeyPageSize {
    /// 创建 1 至 200 的 Client Key 页大小
    ///
    /// # Errors
    ///
    /// `value` 为零或超过 200 时返回 [`AdminModelError::InvalidClientKeyPageSize`]
    pub fn new(value: u16) -> Result<Self, AdminModelError> {
        if value > 200 {
            return Err(AdminModelError::InvalidClientKeyPageSize);
        }
        NonZeroU16::new(value)
            .map(Self)
            .ok_or(AdminModelError::InvalidClientKeyPageSize)
    }

    #[must_use]
    pub const fn get(self) -> u16 {
        self.0.get()
    }
}

/// Client Key 列表排序字段
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientKeySortField {
    Name,
    Enabled,
    CreatedAt,
    LastUsedAt,
}

/// Client Key 列表排序方向
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDirection {
    Asc,
    Desc,
}

/// Client Key 列表排序规则
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientKeySort {
    pub field: ClientKeySortField,
    pub direction: SortDirection,
}

/// Client Key 列表查询
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientKeyListQuery {
    pub availability: Option<ClientKeyAvailabilityKind>,
    pub page: u32,
    pub group_id: Option<gateway_core::routing::AccountGroupId>,
    pub enabled: Option<bool>,
    pub near_limit: bool,
    pub page_size: ClientKeyPageSize,
    pub search: Option<String>,
    pub sort: ClientKeySort,
}

/// 不含完整明文 Key 的管理投影
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientKeyRecord {
    pub request_profile_overrides: ProviderRequestProfileOverrides,
    pub id: ClientApiKeyId,
    pub name: String,
    pub label: Option<String>,
    pub groups: Vec<AccountGroupRef>,
    pub provider_kinds: Vec<ProviderKind>,
    pub prefix: String,
    pub enabled: bool,
    pub limits: RateLimits,
    pub budget: ClientBudgetStatus,
    pub today: Option<ClientKeyToday>,
    pub live_concurrency: Option<u64>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 自然日请求观测；已知费用小计与缺失计价分别返回，不用预算账本代替。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientKeyToday {
    pub requests: u64,
    pub cost_usd: Option<super::observability::DecimalAmount>,
    pub unknown_cost_count: u64,
    pub pending_count: u64,
    pub contribution_count: u64,
    pub has_missing_contribution_cost: bool,
}

/// Client Key 列表页
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientKeyPage {
    pub config_revision: Revision,
    pub items: Vec<ClientKeyRecord>,
    pub total: u64,
    pub page: u32,
    pub page_size: u16,
    pub as_of: DateTime<Utc>,
}

/// 仅在创建或显式读取密钥配置时返回的明文 Key；Debug 隐去明文
#[derive(Clone, PartialEq, Eq)]
pub struct ClientKeySecret {
    pub record: ClientKeyRecord,
    plaintext: String,
}

impl ClientKeySecret {
    #[must_use]
    pub fn new(record: ClientKeyRecord, plaintext: impl Into<String>) -> Self {
        Self {
            record,
            plaintext: plaintext.into(),
        }
    }

    #[must_use]
    pub fn expose_for_response(&self) -> &str {
        &self.plaintext
    }
}

impl fmt::Debug for ClientKeySecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ClientKeySecret")
            .field("record", &self.record)
            .field("plaintext", &"[REDACTED]")
            .finish()
    }
}

/// API 提交的 Client Key 创建命令
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateClientKey {
    pub request_profile_overrides: ProviderRequestProfileOverrides,
    pub custom_key: Option<PlaintextClientApiKey>,
    pub name: String,
    pub label: Option<String>,
    pub group_ids: Vec<AccountGroupId>,
    pub limits: RateLimits,
    pub budget: ClientBudgetLimits,
}

/// 管理用例生成 ID 与明文后的持久化命令
#[derive(Clone, PartialEq, Eq)]
pub struct NewClientKey {
    pub request_profile_overrides: ProviderRequestProfileOverrides,
    pub id: ClientApiKeyId,
    pub name: String,
    pub label: Option<String>,
    pub group_ids: Vec<AccountGroupId>,
    pub limits: RateLimits,
    pub budget: ClientBudgetLimits,
    pub plaintext: String,
}

impl fmt::Debug for NewClientKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("NewClientKey")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("group_ids", &self.group_ids)
            .field("plaintext", &"[REDACTED]")
            .finish_non_exhaustive()
    }
}

/// 修改 Client Key 的公开策略字段
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateClientKey {
    pub expected_updated_at: DateTime<Utc>,
    pub request_profile_override_updates: ProviderRequestProfileOverrideUpdates,
    pub id: ClientApiKeyId,
    pub name: String,
    pub label: Option<String>,
    pub group_ids: Vec<AccountGroupId>,
    pub limits: RateLimits,
    pub daily_limit_usd: Option<gateway_core::metering::Decimal>,
    pub weekly_limit_usd: Option<gateway_core::metering::Decimal>,
}

/// 对各个密钥独立应用同一份局部设置
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BatchUpdateClientKeys {
    pub ids: Vec<ClientApiKeyId>,
    pub expected_updated_at: BTreeMap<ClientApiKeyId, DateTime<Utc>>,
    pub group_ids: Option<Vec<AccountGroupId>>,
    pub enabled: Option<bool>,
    pub max_concurrency: Option<u64>,
    pub requests_per_minute: Option<u64>,
    pub daily_limit_usd: Option<gateway_core::metering::Decimal>,
    pub weekly_limit_usd: Option<gateway_core::metering::Decimal>,
    pub request_profile_override_updates: ProviderRequestProfileOverrideUpdates,
    pub installation_seed: Option<uuid::Uuid>,
}

impl BatchUpdateClientKeys {
    #[must_use]
    pub fn has_changes(&self) -> bool {
        self.group_ids.is_some()
            || self.enabled.is_some()
            || self.max_concurrency.is_some()
            || self.requests_per_minute.is_some()
            || self.daily_limit_usd.is_some()
            || self.weekly_limit_usd.is_some()
            || !self.request_profile_override_updates.is_empty()
            || self.installation_seed.is_some()
    }
}

/// 修改 Client Key 启用状态
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetClientKeyEnabled {
    pub id: ClientApiKeyId,
    pub enabled: bool,
}

/// 管理员选择的金额重置范围
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientKeyBudgetPeriod {
    Daily,
    Weekly,
    All,
}

/// 清零所选窗口并恢复日历规则，保留限额与历史费用
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResetClientKeyBudget {
    pub id: ClientApiKeyId,
    pub period: ClientKeyBudgetPeriod,
}

/// 显式窗口复用已有日／周金额上限，外部周期的选择归调用方
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientKeyBudgetWindowPeriod {
    Daily,
    Weekly,
}

impl ClientKeyBudgetWindowPeriod {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Weekly => "weekly",
        }
    }
}

/// 按请求完成时间归属的左闭右开预算窗口
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExplicitClientKeyBudgetWindow {
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
}

/// 窗口配置版本独立于费用累计与全局配置版本
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientKeyBudgetWindow {
    pub revision: u64,
    pub explicit: bool,
    pub starts_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
    pub used_usd: gateway_core::metering::Decimal,
}

/// 当前窗口版本标识一次操作，同版本同参数可重试；None 释放显式控制
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetClientKeyBudgetWindow {
    pub id: ClientApiKeyId,
    pub period: ClientKeyBudgetWindowPeriod,
    pub expected_revision: u64,
    pub window: Option<ExplicitClientKeyBudgetWindow>,
}

/// 仅更新指定金额上限；省略的周期保持不变，不修改已用金额或窗口
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateClientKeyBudgetLimits {
    pub id: ClientApiKeyId,
    pub daily_limit_usd: Option<gateway_core::metering::Decimal>,
    pub weekly_limit_usd: Option<gateway_core::metering::Decimal>,
}

/// 删除 Client Key
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteClientKey {
    pub id: ClientApiKeyId,
}

/// Client Key 创建结果；完整明文仅存在于该一次性结果中
pub struct CreatedClientKey {
    pub config_revision: Revision,
    pub secret: ClientKeySecret,
}

impl fmt::Debug for CreatedClientKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CreatedClientKey")
            .field("config_revision", &self.config_revision)
            .field("secret", &self.secret)
            .finish()
    }
}

/// Client Key 普通写操作结果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientKeyMutation {
    pub config_revision: Revision,
    pub record: Option<ClientKeyRecord>,
    pub id: ClientApiKeyId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClientKeyAvailabilityKind {
    Ok,
    Limited,
    Disabled,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientKeyAvailability {
    pub kind: ClientKeyAvailabilityKind,
    pub reasons: Vec<String>,
    pub resumes_at: Option<DateTime<Utc>>,
}

impl ClientKeyRecord {
    /// 与 Core 准入共用预算判定；恢复时间必须同时满足日、周窗口，显式到期不承诺自动恢复。
    pub fn availability_at(&self, now: std::time::SystemTime) -> ClientKeyAvailability {
        let access = self.budget.access_at(now);
        let kind = if !self.enabled {
            ClientKeyAvailabilityKind::Disabled
        } else if access.allowed() {
            ClientKeyAvailabilityKind::Ok
        } else {
            ClientKeyAvailabilityKind::Limited
        };
        let mut reasons = Vec::new();
        let mut resume = None;
        let mut automatic = self.enabled;
        for (name, window, reached) in [
            (
                "daily",
                self.budget.daily_window,
                access.daily_limit_reached,
            ),
            (
                "weekly",
                self.budget.weekly_window,
                access.weekly_limit_reached,
            ),
        ] {
            if reached {
                reasons.push(format!("{name}_limit"));
                if let Some(w) = window.filter(|w| !w.explicit && w.end > now) {
                    resume = Some(resume.map_or(w.end, |v: std::time::SystemTime| v.max(w.end)));
                } else {
                    automatic = false;
                }
            }
            if let Some(w) = window {
                if now < w.start {
                    reasons.push(format!("{name}_not_started"));
                    resume = Some(resume.map_or(w.start, |v| v.max(w.start)));
                } else if w.explicit && now >= w.end {
                    reasons.push(format!("{name}_expired"));
                    automatic = false;
                }
            }
        }
        // 另一显式窗口若会在候选恢复时刻前结束，整个 Key 仍然不可调用。
        if let Some(at) = resume {
            automatic &= [self.budget.daily_window, self.budget.weekly_window]
                .into_iter()
                .flatten()
                .all(|w| !w.explicit || at < w.end);
        }
        ClientKeyAvailability {
            kind,
            reasons,
            resumes_at: resume.filter(|_| automatic).map(DateTime::from),
        }
    }
}
