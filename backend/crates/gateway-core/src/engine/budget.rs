//! 按 Key 持久化 USD 限额与已取得费用，不依赖尽力写入的请求观测

use std::time::SystemTime;

use futures::future::BoxFuture;

use crate::{error::GatewayError, metering::Decimal, policy::ClientApiKeyId};

use super::ModelRequestId;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClientBudgetLimits {
    pub daily_usd: Decimal,
    pub weekly_usd: Decimal,
    pub thirty_day_usd: Decimal,
    pub lifetime_usd: Decimal,
}

impl ClientBudgetLimits {
    #[must_use]
    pub fn is_limited(self) -> bool {
        self.daily_usd != Decimal::ZERO
            || self.weekly_usd != Decimal::ZERO
            || self.thirty_day_usd != Decimal::ZERO
            || self.lifetime_usd != Decimal::ZERO
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientBudgetAccess {
    pub window_inactive: bool,
    pub daily_limit_reached: bool,
    pub weekly_limit_reached: bool,
    pub thirty_day_limit_reached: bool,
    pub lifetime_limit_reached: bool,
}

impl ClientBudgetAccess {
    #[must_use]
    pub const fn allowed(self) -> bool {
        !self.window_inactive
            && !self.daily_limit_reached
            && !self.weekly_limit_reached
            && !self.thirty_day_limit_reached
            && !self.lifetime_limit_reached
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientBudgetStatus {
    pub limits: ClientBudgetLimits,
    pub daily_used_usd: Decimal,
    pub weekly_used_usd: Decimal,
    pub daily_window: Option<ClientBudgetWindow>,
    pub weekly_window: Option<ClientBudgetWindow>,
    pub thirty_day_used_usd: Decimal,
    pub thirty_day_window: Option<ClientBudgetWindow>,
    pub lifetime_used_usd: Decimal,
    pub lifetime_start: Option<SystemTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientBudgetWindow {
    pub start: SystemTime,
    pub end: SystemTime,
    pub explicit: bool,
}

impl ClientBudgetWindow {
    /// 起点在释放控制后仍然有效，只有显式窗口在到期后停止准入
    #[must_use]
    pub fn inactive_at(self, now: SystemTime) -> bool {
        now < self.start || (self.explicit && now >= self.end)
    }

    #[must_use]
    pub fn visible_at(self, now: SystemTime) -> bool {
        self.explicit || (self.start < self.end && now < self.end)
    }
}

impl ClientBudgetStatus {
    #[must_use]
    pub fn access_at(&self, now: SystemTime) -> ClientBudgetAccess {
        ClientBudgetAccess {
            window_inactive: self.weekly_window.is_some_and(|w| w.inactive_at(now)),
            daily_limit_reached: self.limits.daily_usd != Decimal::ZERO
                && self.daily_used_usd >= self.limits.daily_usd,
            weekly_limit_reached: self.limits.weekly_usd != Decimal::ZERO
                && self.weekly_used_usd >= self.limits.weekly_usd,
            thirty_day_limit_reached: self.limits.thirty_day_usd != Decimal::ZERO
                && self.thirty_day_used_usd >= self.limits.thirty_day_usd,
            lifetime_limit_reached: self.limits.lifetime_usd != Decimal::ZERO
                && self.lifetime_used_usd >= self.limits.lifetime_usd,
        }
    }

    #[must_use]
    pub fn thirty_day_resets_at(&self) -> Option<SystemTime> {
        self.thirty_day_window.map(|w| w.end)
    }

    /// 准入错误和管理端共用恢复时间。必须等所有限制解除，显式窗口到期或累计耗尽不能自动恢复。
    #[must_use]
    pub fn resumes_at(&self, now: SystemTime) -> Option<SystemTime> {
        let access = self.access_at(now);
        if access.lifetime_limit_reached {
            return None;
        }
        let mut resume = None;
        if access.daily_limit_reached {
            resume = Some(self.daily_resets_at()?);
        }
        if access.weekly_limit_reached {
            let window = self.weekly_window?;
            if window.explicit {
                return None;
            }
            resume = resume.max(Some(window.end));
        }
        if access.thirty_day_limit_reached {
            resume = resume.max(Some(self.thirty_day_resets_at()?));
        }
        if let Some(w) = self.weekly_window {
            if now < w.start {
                resume = resume.max(Some(w.start));
            }
            if w.explicit && (now >= w.end || resume.is_some_and(|at| at >= w.end)) {
                return None;
            }
        }
        resume.filter(|at| *at > now)
    }

    #[must_use]
    pub fn daily_resets_at(&self) -> Option<SystemTime> {
        self.daily_window.map(|window| window.end)
    }

    #[must_use]
    pub fn weekly_resets_at(&self) -> Option<SystemTime> {
        self.weekly_window
            .filter(|w| w.start < w.end)
            .map(|w| w.end)
    }
}

#[derive(Debug, Clone)]
pub struct ClientBudgetCharge {
    pub key_id: ClientApiKeyId,
    pub request_id: ModelRequestId,
    /// 已取得的 USD 费用，包含重试；缺少费用的尝试按零累计
    pub amount_usd: Decimal,
    pub completed_at: SystemTime,
}

#[derive(Debug, Clone, thiserror::Error)]
#[error("client budget store is unavailable")]
pub struct ClientBudgetError(#[source] pub Option<crate::error::ErrorSource>);

pub trait ClientBudgetPort: Send + Sync {
    /// 检查当前限额、已用金额与已接管的费用，不预占未来费用
    fn admit(&self, key_id: ClientApiKeyId) -> BoxFuture<'_, Result<(), GatewayError>>;

    /// 返回本次准入实际使用的限额观测，不额外查询当前状态，也不预占费用。
    /// 无历史观测能力的临时实现仍执行准入，观测保持未知。
    fn admit_observed(
        &self,
        key_id: ClientApiKeyId,
    ) -> BoxFuture<'_, Result<Option<ClientBudgetStatus>, GatewayError>> {
        Box::pin(async move {
            self.admit(key_id).await?;
            Ok(None)
        })
    }

    /// 按网关请求 ID 幂等接管已取得费用；运行时入队后返回，由 Store 后台落库和重试
    fn settle(&self, charge: ClientBudgetCharge) -> BoxFuture<'_, Result<(), ClientBudgetError>>;
}
