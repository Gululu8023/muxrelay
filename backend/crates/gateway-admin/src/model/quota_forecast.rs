//! 账号额度的只读容量估算，不参与金额结算或账号调度

use chrono::{DateTime, Duration, Utc};

use super::provider_credentials::{AccountUsagePeriod, ProviderQuota, ProviderQuotaWindow};
use super::quota_forecast_sampling::{QuotaForecastMethod, QuotaForecastSample};

const DAY_SECONDS: u64 = 86_400;
const MIN_USED_PERCENT: f64 = 5.0;
const LOW_SAMPLE_PERCENT: f64 = 10.0;

#[derive(Debug, Clone, PartialEq)]
pub struct AccountQuotaForecastReport {
    pub account_id: String,
    pub generated_at: DateTime<Utc>,
    pub forecasts: Vec<AccountQuotaForecast>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AccountQuotaForecast {
    pub period: AccountUsagePeriod,
    pub target_seconds: u64,
    pub extrapolated: bool,
    pub source: Option<QuotaForecastSource>,
    /// 稳定原因码，由管理端按当前语言呈现，不能作为估算值使用。
    pub unavailable_reason: Option<&'static str>,
    pub low_sample: bool,
    pub incomplete_cost: bool,
    pub incomplete_tokens: bool,
    pub estimated_tokens: Option<u64>,
    pub estimated_usd: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QuotaForecastSource {
    pub label: String,
    pub used_percent: Option<f64>,
    pub observed_at: Option<DateTime<Utc>>,
    pub reset_at: DateTime<Utc>,
    pub tokens: Option<u64>,
    pub usd: Option<f64>,
}

/// 历史查询和预测共用各周期的首个真实窗口，按周、月顺序返回，不跨周期折算。
pub(crate) fn quota_forecast_source_windows(
    quota: &ProviderQuota,
) -> impl Iterator<Item = (&ProviderQuotaWindow, AccountUsagePeriod)> {
    [AccountUsagePeriod::Weekly, AccountUsagePeriod::Monthly]
        .into_iter()
        .filter_map(move |period| {
            quota
                .usage_windows()
                .find(|(_, source_period)| *source_period == period)
        })
}

/// 本地日志不能证明站外消耗或完整留存，因此即使样本充足也不声称官方额度
#[must_use]
pub fn account_quota_forecasts(
    quota: &ProviderQuota,
    account_added_at: DateTime<Utc>,
    now: DateTime<Utc>,
    samples: &[QuotaForecastSample],
) -> Vec<AccountQuotaForecast> {
    let mut forecasts = Vec::new();
    for (window, period) in quota_forecast_source_windows(quota) {
        let mut forecast = AccountQuotaForecast::missing_window();
        forecast.project(
            window,
            period,
            quota.observed_at,
            account_added_at,
            now,
            samples.iter().find(|sample| sample.key == window.key),
        );
        forecasts.push(forecast);
    }
    // 完全没有可用窗口时仅保留一条周占位，供管理端展示缺窗或凭据原因。
    if forecasts.is_empty() {
        forecasts.push(AccountQuotaForecast::missing_window());
    }
    forecasts
}

impl AccountQuotaForecast {
    fn missing_window() -> Self {
        Self {
            period: AccountUsagePeriod::Weekly,
            target_seconds: 7 * DAY_SECONDS,
            extrapolated: false,
            source: None,
            unavailable_reason: Some("missing_window"),
            low_sample: false,
            incomplete_cost: false,
            incomplete_tokens: false,
            estimated_tokens: None,
            estimated_usd: None,
        }
    }

    fn project(
        &mut self,
        window: &ProviderQuotaWindow,
        period: AccountUsagePeriod,
        observed_at: Option<DateTime<Utc>>,
        account_added_at: DateTime<Utc>,
        now: DateTime<Utc>,
        sample: Option<&QuotaForecastSample>,
    ) {
        let (Some(seconds), Some(reset_at)) = (window.window_seconds, window.reset_at) else {
            return;
        };
        self.period = period;
        self.target_seconds = seconds;
        let percent = window
            .used_percent
            .filter(|p| p.is_finite() && (0.0..=100.0).contains(p));
        let usage = sample.map(|sample| &sample.cycle_usage);
        let usd = usage
            .filter(|usage| usage.known_cost_count > 0)
            .map(|usage| usage.usd)
            .filter(|value| value.is_finite() && *value >= 0.0);
        let start = i64::try_from(seconds)
            .ok()
            .and_then(Duration::try_seconds)
            .and_then(|duration| reset_at.checked_sub_signed(duration));
        self.source = Some(QuotaForecastSource {
            label: window.label.clone(),
            used_percent: percent,
            observed_at,
            reset_at,
            tokens: usage.map(|usage| usage.tokens),
            usd,
        });
        self.incomplete_cost = usage.is_none_or(|usage| {
            usage.unavailable_cost_count > 0
                || usage.known_cost_count == 0
                || usage.known_cost_count != usage.request_count
        });
        self.incomplete_tokens = usage.is_some_and(|usage| usage.missing_token_count > 0);
        let method = sample.map_or(QuotaForecastMethod::Cumulative, |sample| sample.method);
        let Some(start) = start.filter(|start| *start <= now && now < reset_at) else {
            self.unavailable_reason = Some("invalid_window");
            return;
        };
        if !observed_at.is_some_and(|observed| start <= observed && observed <= now) {
            self.unavailable_reason = Some("missing_snapshot");
            return;
        }
        if sample.is_some_and(|sample| sample.discontinuous) {
            self.unavailable_reason = Some("discontinuous_sample");
            return;
        }
        if account_added_at > start && method == QuotaForecastMethod::Cumulative {
            self.unavailable_reason = Some("incomplete_history");
            return;
        }
        let Some(percent) = percent else {
            self.unavailable_reason = Some("unknown_progress");
            return;
        };
        let Some(usage) = usage.filter(|usage| usage.request_count > 0) else {
            self.unavailable_reason = Some("missing_usage");
            return;
        };
        let Some(sample) = sample.filter(|sample| {
            sample.end_at == observed_at.unwrap_or(now)
                && start <= sample.start_at
                && sample.start_at <= sample.end_at
                && sample.sampled_percent.is_finite()
                && sample.sampled_percent >= MIN_USED_PERCENT
                && sample.sampled_percent <= percent
        }) else {
            self.unavailable_reason = Some("insufficient_progress");
            return;
        };
        self.low_sample = sample.sampled_percent < LOW_SAMPLE_PERCENT
            || (method == QuotaForecastMethod::Incremental && sample.block_count < 2);
        // 漏记和个别缺失只影响精度，仍按已记录数值估算，不按请求数补齐未知消耗
        // 已发生的用量保持本周期累计，只把近期消耗比例用于尚未使用的额度
        let remaining_factor = (100.0 - percent) / sample.sampled_percent;
        let remaining_tokens = Some(sample.usage.tokens)
            .filter(|tokens| *tokens > 0)
            .and_then(|value| estimate(value as f64 * remaining_factor));
        self.estimated_tokens =
            remaining_tokens.and_then(|remaining| estimate_tokens(usage.tokens as f64 + remaining));
        let remaining_usd = Some(&sample.usage)
            .filter(|usage| usage.known_cost_count > 0 && usage.usd.is_finite() && usage.usd >= 0.0)
            .and_then(|usage| estimate(usage.usd * remaining_factor));
        self.estimated_usd = usd
            .zip(remaining_usd)
            .and_then(|(used, remaining)| estimate(used + remaining));
        self.unavailable_reason = if self.estimated_tokens.is_none() && self.estimated_usd.is_none()
        {
            Some("missing_estimate_data")
        } else {
            None
        };
    }
}

fn estimate(value: f64) -> Option<f64> {
    (value.is_finite() && value >= 0.0).then_some(value)
}

fn estimate_tokens(value: f64) -> Option<u64> {
    estimate(value)
        .filter(|value| value.round() < u64::MAX as f64)
        .map(|value| value.round() as u64)
}
