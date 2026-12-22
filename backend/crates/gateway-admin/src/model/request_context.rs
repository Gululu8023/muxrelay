//! 请求历史上下文只读取已保存观测，独立于当前账号、代理和限额状态。

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestExecutionContext {
    /// 全局冻结配置（含价格覆盖），不等于计费快照格式或独立价目版本。
    pub config_revision: Option<u64>,
    pub admission: Option<AdmissionContext>,
    #[serde(default)]
    pub attempts: BTreeMap<u32, AttemptContext>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdmissionContext {
    pub observed_at: DateTime<Utc>,
    pub key_queue_wait_ms: u64,
    pub gateway_preparation_ms: Option<u64>,
    pub budget: Option<BudgetContext>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetContext {
    /// 未启用日窗口的版本没有此观测，保留历史缺失状态。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily: Option<BudgetWindowContext>,
    pub weekly: BudgetWindowContext,
    // 升级前的历史没有这些窗口，不能用当前账本补写。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thirty_day: Option<BudgetWindowContext>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lifetime: Option<BudgetWindowContext>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetWindowContext {
    pub limit_usd: String,
    /// 不限额准入未合并待结算费用时保持未知，不能将部分用量显示为完整观测。
    pub used_usd: Option<String>,
    pub window_start: Option<DateTime<Utc>>,
    pub window_end: Option<DateTime<Utc>>,
    pub explicit: Option<bool>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptContext {
    pub outbound: Option<OutboundContext>,
    pub account_selection_ms: Option<u64>,
    pub account_queue_wait_ms: Option<u64>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OutboundContext {
    Direct,
    Proxy { endpoint: String },
}
