//! 请求时的准入与出站观测，不以查询时的账号或限额状态补造历史。

use std::{
    num::NonZeroU32,
    time::{Instant, SystemTime},
};

use super::budget::ClientBudgetStatus;

#[derive(Debug, Clone)]
pub struct AdmissionObservation {
    pub started_at: Instant,
    pub observed_at: SystemTime,
    pub key_queue_wait_ms: u64,
    /// 准入开始至首次交给 Provider，包含密钥排队，不包含 Provider 内部选号与上游执行。
    pub gateway_preparation_ms: Option<u64>,
    pub budget: Option<ClientBudgetStatus>,
}

/// None 表示未采集，Direct 才能证明本次尝试没有使用账号代理。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutboundRouteObservation {
    Direct,
    Proxy { endpoint: String },
}

#[derive(Debug, Clone)]
pub enum RequestExecutionObservation {
    // 四个预算窗口只在准入时记录，避免每次上游尝试都携带这份快照的空间。
    Admission(Box<AdmissionObservation>),
    Attempt {
        index: NonZeroU32,
        outbound: Option<OutboundRouteObservation>,
        account_selection_ms: Option<u64>,
        account_queue_wait_ms: Option<u64>,
    },
}
