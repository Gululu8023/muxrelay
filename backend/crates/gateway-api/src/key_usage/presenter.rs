//! 用量响应不含凭据；配置响应仅在显式读取时返回当前 Key 的名称与明文

use chrono::{DateTime, Utc};
use gateway_admin::model::{
    key_usage::{KeyUsageConfig, KeyUsageOverview, KeyUsageRecords},
    observability::{
        CostCoverage, CurrencyCost, Granularity, RequestMetrics, RequestOutcome, UsageListRecord,
    },
    system::SystemVersion,
};
use serde::Serialize;

use crate::admin::observability::{
    BillingView, CacheWriteDetailView, HealthTimelineView, PageData, TokenDetailsView,
    TokenObservationView, billing_view, cache_write_details_view, health_timeline_view,
    token_observation_view, usage_list_token_details,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct VersionView {
    version: String,
    git_sha: String,
}

pub(super) fn version(version: SystemVersion) -> VersionView {
    // 密钥用户仅查看构建标识，不暴露部署环境、更新状态或内部诊断
    VersionView {
        version: version.version,
        git_sha: version.git_sha,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ConfigView {
    name: String,
    plaintext_key: String,
    provider_kinds: Vec<String>,
    claude_public_url: String,
}

pub(super) fn config(config: KeyUsageConfig) -> ConfigView {
    let secret = config.secret;
    let plaintext_key = secret.expose_for_response().to_owned();
    ConfigView {
        name: secret.record.name,
        plaintext_key,
        provider_kinds: secret
            .record
            .provider_kinds
            .iter()
            .map(|kind| kind.as_str().to_owned())
            .collect(),
        claude_public_url: config.claude_public_url,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct OverviewView {
    analytics: crate::admin::observability::AnalyticsView,
    as_of: DateTime<Utc>,
    as_of_display: String,
    start_time: DateTime<Utc>,
    end_time: DateTime<Utc>,
    key: KeyView,
    summary: MetricsView,
    trend: Vec<TrendPointView>,
    health_timeline: HealthTimelineView,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct KeyView {
    availability: gateway_admin::model::client_keys::ClientKeyAvailability,
    live_concurrency: Option<u64>,
    enabled: bool,
    name: String,
    prefix: String,
    provider_kinds: Vec<String>,
    max_concurrency: u64,
    requests_per_minute: u64,
    daily_limit_usd: String,
    daily_used_usd: String,
    // 显式窗口在结束时停止准入，不能把这个边界解释为自动续期。
    daily_window_explicit: bool,
    daily_resets_at: Option<DateTime<Utc>>,
    daily_resets_at_display: Option<String>,
    weekly_limit_usd: String,
    weekly_used_usd: String,
    // 显式窗口在结束时停止准入，不能把这个边界解释为自动续期。
    weekly_window_explicit: bool,
    weekly_resets_at: Option<DateTime<Utc>>,
    weekly_resets_at_display: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MetricsView {
    success_requests: u64,
    failed_requests: u64,
    incomplete_requests: u64,
    success_rate: Option<f64>,
    requests: u64,
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cached_input_tokens: Option<u64>,
    cache_write_input_tokens: Option<u64>,
    reasoning_output_tokens: Option<u64>,
    total_tokens: Option<u64>,
    token_observations: TokenObservationView,
    cached_token_rate: Option<f64>,
    first_text_p50_ms: Option<f64>,
    first_text_p95_ms: Option<f64>,
    first_text_p99_ms: Option<f64>,
    first_text_count: u64,
    tokens_incomplete: bool,
    cost_usd: Option<String>,
    cost_incomplete: bool,
}

fn metrics(value: &RequestMetrics, costs: &[CurrencyCost], coverage: &CostCoverage) -> MetricsView {
    // 空范围是零；有请求但没有该项观测时保持未知。部分观测只展示已取得的总和。
    let observed = |amount, samples| (value.request_count == 0 || samples > 0).then_some(amount);
    let samples = &value.token_observations;
    MetricsView {
        success_requests: value.success_count,
        failed_requests: value.failure_count,
        incomplete_requests: value.incomplete_count,
        // 与请求分析相同，客户端取消不进入成功率分母。
        success_rate: value
            .request_count
            .checked_sub(value.cancelled_count)
            .filter(|n| *n > 0)
            .map(|n| value.success_count as f64 / n as f64),
        requests: value.request_count,
        input_tokens: observed(value.input_tokens, samples.input),
        output_tokens: observed(value.output_tokens, samples.output),
        cached_input_tokens: observed(value.cached_input_tokens, samples.cached_input),
        cache_write_input_tokens: observed(
            value.cache_write_input_tokens,
            samples.cache_write_input,
        ),
        reasoning_output_tokens: observed(value.reasoning_output_tokens, samples.reasoning_output),
        total_tokens: observed(value.total_tokens, samples.total),
        token_observations: token_observation_view(samples),
        // 缓存比例只使用同时观测到输入与缓存读的样本，不能用独立合计相除。
        cached_token_rate: (value.cache_rate_input_tokens > 0).then(|| {
            value.cache_rate_cached_input_tokens as f64 / value.cache_rate_input_tokens as f64
        }),
        first_text_p50_ms: value
            .first_text_latency_percentiles
            .p50_ms
            .map(|value| value.as_f64()),
        first_text_p95_ms: value
            .first_text_latency_percentiles
            .p95_ms
            .map(|value| value.as_f64()),
        first_text_p99_ms: value
            .first_text_latency_percentiles
            .p99_ms
            .map(|value| value.as_f64()),
        first_text_count: value.first_text_latency_count,
        tokens_incomplete: samples.total < value.request_count,
        cost_usd: costs
            .iter()
            .find(|cost| cost.currency.eq_ignore_ascii_case("USD"))
            .map(|cost| cost.amount.as_str().to_owned())
            .or_else(|| (value.request_count == 0).then(|| "0".to_owned())),
        cost_incomplete: coverage.partial_count > 0
            || coverage.unavailable_count > 0
            || coverage
                .known_count()
                .saturating_add(coverage.not_billable_count)
                < value.request_count
            || costs
                .iter()
                .any(|cost| !cost.currency.eq_ignore_ascii_case("USD")),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TrendPointView {
    time: DateTime<Utc>,
    bucket_seconds: u32,
    label: String,
    #[serde(flatten)]
    metrics: MetricsView,
}

pub(super) fn overview(value: KeyUsageOverview, time: crate::time::TimePresenter) -> OverviewView {
    let key = value.key;
    OverviewView {
        analytics: crate::admin::observability::analytics_view(
            value.overview.analytics.clone(),
            time,
        ),
        as_of: value.overview.range.end,
        as_of_display: time.time(&value.overview.range.end),
        start_time: value.overview.range.start,
        end_time: value.overview.range.end,
        key: KeyView {
            availability: key.availability_at(time.now().into()),
            live_concurrency: key.live_concurrency,
            enabled: key.enabled,
            name: key.name,
            prefix: key.prefix,
            provider_kinds: key
                .provider_kinds
                .iter()
                .map(|kind| kind.as_str().to_owned())
                .collect(),
            max_concurrency: key.limits.max_concurrency,
            requests_per_minute: key.limits.requests_per_minute,
            daily_limit_usd: key.budget.limits.daily_usd.canonical(),
            daily_used_usd: key.budget.daily_used_usd.canonical(),
            daily_resets_at_display: key
                .budget
                .daily_resets_at()
                .map(|value| time.datetime(&value.into())),
            daily_window_explicit: key
                .budget
                .daily_window
                .is_some_and(|window| window.explicit),
            daily_resets_at: key.budget.daily_resets_at().map(DateTime::from),
            weekly_limit_usd: key.budget.limits.weekly_usd.canonical(),
            weekly_used_usd: key.budget.weekly_used_usd.canonical(),
            weekly_resets_at_display: key
                .budget
                .weekly_resets_at()
                .map(|value| time.datetime(&value.into())),
            weekly_window_explicit: key
                .budget
                .weekly_window
                .is_some_and(|window| window.explicit),
            weekly_resets_at: key.budget.weekly_resets_at().map(DateTime::from),
        },
        summary: metrics(
            &value.overview.requests,
            &value.overview.attempts.costs,
            &value.overview.attempts.cost_coverage,
        ),
        trend: value
            .trend
            .into_iter()
            .map(|point| TrendPointView {
                time: point.bucket_start,
                label: time.label(
                    point.bucket_start,
                    if point.granularity == Granularity::Day {
                        "%m-%d"
                    } else {
                        "%H:%M"
                    },
                ),
                bucket_seconds: match point.granularity {
                    Granularity::FifteenMinutes => 900,
                    Granularity::Hour => 3600,
                    Granularity::Day => 86400,
                },
                metrics: metrics(&point.metrics, &point.costs, &point.cost_coverage),
            })
            .collect(),
        health_timeline: health_timeline_view(value.health_timeline, time),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RecordView {
    failure_reason: Option<&'static str>,
    provider: Option<String>,
    id: String,
    created_at: DateTime<Utc>,
    completed_at: Option<DateTime<Utc>>,
    created_at_display: String,
    model: Option<String>,
    route: Option<String>,
    reasoning_effort: Option<String>,
    thinking_mode: Option<String>,
    thinking_budget_tokens: Option<u64>,
    reasoning_observed: Option<bool>,
    client_transport: Option<String>,
    upstream_transport: Option<String>,
    token_details: Option<TokenDetailsView>,
    ordinary_input_tokens: Option<u64>,
    cache_write_details: Vec<CacheWriteDetailView>,
    billing: Option<BillingView>,
    cost_amount: Option<String>,
    cost_currency: Option<String>,
    cost_source: String,
    latency_ms: Option<u64>,
    first_token_latency_ms: Option<u64>,
    latency_details: OutputTimingView,
    client_ip: Option<String>,
    user_agent: Option<String>,
    status: &'static str,
    status_code: Option<u16>,
}

// Key 只查看自身请求的输出时间，不包含账号容量、调度等待等管理侧观测
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct OutputTimingView {
    #[serde(skip_serializing_if = "Option::is_none")]
    upstream_response_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    upstream_api_overhead_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    upstream_engine_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    first_event_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    first_reasoning_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    first_text_ms: Option<u64>,
}

pub(super) fn usage_record(value: UsageListRecord, time: crate::time::TimePresenter) -> RecordView {
    let has_token_details = [
        value.input_tokens,
        value.ordinary_input_tokens,
        value.output_tokens,
        value.cached_input_tokens,
        value.cache_write_input_tokens,
        value.reasoning_output_tokens,
        value.image_input_tokens,
        value.image_output_tokens,
        value.total_tokens,
    ]
    .iter()
    .any(Option::is_some)
        || !value.cache_write_details.is_empty();
    // 普通输入或 TTL 可以独立已知，统一总量缺失时仍需保留明细入口。
    let token_details = has_token_details.then(|| usage_list_token_details(&value));
    let billing = billing_view(value.billing.as_ref());
    let cache_write_details = cache_write_details_view(&value.cache_write_details);
    RecordView {
        failure_reason: failure_reason(&value),
        provider: value.provider_kind,
        id: value.id,
        created_at: value.started_at,
        completed_at: value.completed_at,
        created_at_display: time.datetime(&value.started_at),
        model: value.requested_model_id,
        route: Some(value.endpoint),
        reasoning_effort: value.reasoning_effort,
        thinking_mode: value.thinking_mode,
        thinking_budget_tokens: value.thinking_budget_tokens,
        reasoning_observed: value.reasoning_observed,
        client_transport: Some(value.client_transport),
        upstream_transport: value.upstream_transport,
        token_details,
        ordinary_input_tokens: value.ordinary_input_tokens,
        cache_write_details,
        billing,
        // 不用 HTTP 状态或终态猜测费用：取消及流中断也可能已经产生真实用量。
        cost_amount: value.cost_amount.map(|amount| amount.to_string()),
        cost_currency: value.cost_currency,
        cost_source: value.cost_source,
        latency_ms: value.latency_ms,
        first_token_latency_ms: value.first_token_ms,
        latency_details: OutputTimingView {
            upstream_response_ms: value.upstream_response_ms,
            upstream_api_overhead_ms: value.upstream_api_overhead_ms,
            upstream_engine_ms: value.upstream_engine_ms,
            first_event_ms: value.first_event_ms,
            first_reasoning_ms: value.first_reasoning_ms,
            first_text_ms: value.first_text_ms,
        },
        client_ip: value.client_ip,
        user_agent: value.user_agent,
        status: match value.outcome {
            RequestOutcome::Succeeded => "success",
            RequestOutcome::Failed => "error",
            RequestOutcome::Incomplete => "incomplete",
            RequestOutcome::Cancelled => "cancelled",
            RequestOutcome::Running => "running",
            RequestOutcome::Other(_) => "unknown",
        },
        status_code: value.client_status_code,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RecordSummaryView {
    failure_reason: Option<&'static str>,
    provider: Option<String>,
    id: String,
    created_at: DateTime<Utc>,
    completed_at: Option<DateTime<Utc>>,
    model: Option<String>,
    status: &'static str,
    status_code: Option<u16>,
    total_tokens: Option<u64>,
    cost_amount: Option<String>,
    cost_currency: Option<String>,
    cost_source: String,
    first_token_latency_ms: Option<u64>,
    first_text_latency_ms: Option<u64>,
    latency_ms: Option<u64>,
}

pub(super) fn records(
    page: KeyUsageRecords,
    time: crate::time::TimePresenter,
) -> PageData<RecordSummaryView> {
    PageData {
        items: page
            .items
            .into_iter()
            .map(|value| {
                let total_tokens = value.total_tokens;
                let record = usage_record(value, time);
                RecordSummaryView {
                    failure_reason: record.failure_reason,
                    provider: record.provider,
                    id: record.id,
                    created_at: record.created_at,
                    completed_at: record.completed_at,
                    model: record.model,
                    status: record.status,
                    status_code: record.status_code,
                    total_tokens,
                    cost_amount: record.cost_amount,
                    cost_currency: record.cost_currency,
                    cost_source: record.cost_source,
                    first_token_latency_ms: record.first_token_latency_ms,
                    first_text_latency_ms: record.latency_details.first_text_ms,
                    latency_ms: record.latency_ms,
                }
            })
            .collect(),
        current_page: page.current_page,
        page_size: page.page_size,
        total: page.total,
    }
}

/// Key 自助端只接收封闭解释码；原始上游报文、账号与代理信息不进入这个响应。
fn failure_reason(value: &UsageListRecord) -> Option<&'static str> {
    match value.outcome {
        RequestOutcome::Incomplete => return Some("interrupted"),
        RequestOutcome::Failed => {}
        _ => return None,
    }
    Some(match value.error_kind.as_deref() {
        Some("budget_exhausted") => "budget",
        Some("policy_denied" | "request_policy_denied") => "policy",
        Some("rate_limited" | "concurrency_queue_full" | "concurrency_queue_timeout") => {
            "rate_limit"
        }
        Some("invalid_request" | "unsupported" | "message_too_big" | "model_not_found") => {
            "invalid_request"
        }
        Some("timeout") => "timeout",
        _ => "unavailable",
    })
}
