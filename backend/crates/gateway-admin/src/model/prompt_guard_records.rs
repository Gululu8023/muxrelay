//! 审查摘要与请求记录共用生命周期；未记录不等于允许或关闭审查。

use super::{AdminError, observability::TimeRange};
use chrono::{DateTime, Utc};
use gateway_core::engine::prompt_guard::PromptGuardAssessment;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PromptGuardQuery {
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    pub page: u32,
    pub page_size: u16,
    pub request_id: Option<String>,
    pub client_key_id: Option<String>,
    pub protocol: Option<String>,
    pub model: Option<String>,
    pub action: Option<String>,
    pub processing_status: Option<String>,
    /// 处置事件覆盖保留期；普通审查日志仍使用请求时间范围。
    #[serde(default)]
    pub events_only: bool,
    pub mode: Option<String>,
    pub category: Option<String>,
    pub policy_version: Option<String>,
    pub review_result: Option<String>,
    pub upstream_policy: Option<String>,
    pub origin: Option<String>,
    pub rule_id: Option<String>,
    pub min_score: Option<u32>,
    pub max_score: Option<u32>,
    #[serde(default)]
    pub include_charts: bool,
    /// `restricted_first` 让仍在生效的限制排在最前，供处置队列优先处理正在被拦截的调用方。
    pub sort: Option<String>,
    /// `active` 只返回限制仍在生效的原始事件。
    pub restriction: Option<String>,
}

impl PromptGuardQuery {
    pub fn validate(&self) -> Result<(), AdminError> {
        if self
            .processing_status
            .as_deref()
            .is_some_and(|value| !matches!(value, "pending" | "processed"))
        {
            return Err(AdminError::invalid("处置状态无效"));
        }
        if self
            .sort
            .as_deref()
            .is_some_and(|value| value != "restricted_first")
        {
            return Err(AdminError::invalid("排序方式无效"));
        }
        if self
            .restriction
            .as_deref()
            .is_some_and(|value| value != "active")
        {
            return Err(AdminError::invalid("限制状态筛选条件无效"));
        }
        TimeRange::new(self.start, self.end).map_err(|_| AdminError::invalid("时间范围无效"))?;
        if self.page == 0
            || self.page_size == 0
            || self.page_size > 100
            || u64::from(self.page - 1) * u64::from(self.page_size) > 100_000
        {
            return Err(AdminError::invalid("分页范围无效"));
        }
        if self.upstream_policy.as_deref().is_some_and(|code| {
            !matches!(
                code,
                "any" | "cyber_policy" | "content_policy_violation" | "refusal"
            )
        }) {
            return Err(AdminError::invalid("上游拒绝筛选条件无效"));
        }
        if self
            .min_score
            .zip(self.max_score)
            .is_some_and(|(min, max)| min > max)
        {
            return Err(AdminError::invalid("评分范围无效"));
        }
        for value in [
            &self.request_id,
            &self.client_key_id,
            &self.protocol,
            &self.model,
            &self.action,
            &self.mode,
            &self.category,
            &self.policy_version,
            &self.review_result,
            &self.origin,
            &self.rule_id,
        ]
        .into_iter()
        .flatten()
        {
            if value.is_empty() || value.len() > 256 {
                return Err(AdminError::invalid("筛选条件无效"));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptGuardRecord {
    pub request_id: String,
    pub started_at: DateTime<Utc>,
    pub client_key_id: String,
    pub client_key_name: Option<String>,
    pub protocol: Option<String>,
    /// 请求可能在模型确定前失败；保持未知，不以当前配置补造历史。
    pub model: Option<String>,
    pub outcome: String,
    pub assessment: Option<PromptGuardAssessment>,
    pub workflow: serde_json::Value,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptGuardSummary {
    pub total: u64,
    pub recorded: u64,
    pub missing: u64,
    pub pending: u64,
    pub active_restrictions: u64,
    pub allowed: u64,
    pub blocked: u64,
    pub warned: u64,
    pub content_rejected: u64,
    pub refusals: u64,
    pub average_local_ms: Option<f64>,
    pub unavailable: u64,
    pub coverage_error: u64,
    /// 本地检查未完成但继续转发的请求，同时计入实际放行数。
    pub scan_failures: u64,
    /// 已记录的复审失败（含准备失败与故障放行），不改变请求实际动作计数。
    pub review_failures: u64,
    pub observed: u64,
    pub observed_hits: u64,
    pub average_review_ms: Option<f64>,
    pub cancelled: u64,
    pub disabled: u64,
    pub upstream_rejected: u64,
    pub cyber_policy: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptGuardPage {
    pub items: Vec<PromptGuardRecord>,
    pub summary: PromptGuardSummary,
    pub hourly: Vec<PromptGuardHour>,
    pub categories: Vec<PromptGuardCategory>,
    pub page: u32,
    pub page_size: u16,
}

/// 普通翻页只返回当前页与总数；汇总、图表由概览独立读取。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptGuardRecordPage {
    pub items: Vec<PromptGuardRecord>,
    pub total: u64,
    pub page: u32,
    pub page_size: u16,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptGuardHour {
    pub start: DateTime<Utc>,
    pub allowed: u64,
    pub warned: u64,
    pub blocked: u64,
    pub other: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PromptGuardCategory {
    pub category: String,
    pub count: u64,
}
