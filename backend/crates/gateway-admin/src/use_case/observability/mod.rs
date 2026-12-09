//! 观测查询、趋势、费用覆盖与健康阈值规则

use std::{
    collections::{BTreeMap, HashMap, btree_map::Entry},
    str::FromStr,
    sync::Arc,
};

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use gateway_core::{account::ProviderAccountId, routing::ProviderKind};

use crate::{
    model::{
        AdminError,
        observability::{
            CostCoverage, CurrencyCost, DashboardAccountUsage, DashboardCapacity,
            DashboardPeriodMetrics, DashboardQuery, DashboardResult, DecimalAmount,
            DiagnosticDimension, DiagnosticsItem, DiagnosticsResult, Granularity, HealthStatus,
            HealthTimeline, HealthTimelinePoint, OpsErrorPage, OpsErrorQuery, ProviderBillingInput,
            RequestHealth, RequestMetricPoint, RequestMetrics, TimeRange, Trend, TrendKind,
            TrendPoint, TrendSummary, UsageBilling, UsageBillingProjection, UsageCacheEfficiency,
            UsageCalculatedBillingFact, UsageConcurrencyPoint, UsageCostComparison,
            UsageCostSummary, UsageDetail, UsageFilter, UsageInsight, UsageInsightData,
            UsageInsightMetric, UsageInsights, UsageInsightsCost, UsageInsightsCostPoint,
            UsageInsightsHealth, UsageInsightsHealthPoint, UsageInsightsLoad,
            UsageInsightsObservation, UsageInsightsPerformance, UsageInsightsPerformancePoint,
            UsageMetricPoint, UsageMetricSeries, UsageOverview, UsagePage, UsageQuery,
            UsageSummary, UsageThroughputPercentiles,
        },
        provider_credentials::ProviderQuotaRequest,
    },
    ports::{
        provider::{ProviderAdminErrorKind, ProviderAdminRegistry},
        store::{AccountStore, ObservabilityStore, SettingsStore, UsageBillingProjector},
    },
};

use super::{map_provider_error, map_store_error};

const HEALTH_TIMELINE_SLOT_MINUTES: i64 = 15;
fn dashboard_capacity(
    default: u32,
    slots: Option<&crate::model::observability::DashboardRuntimeSlots>,
    normal: u64,
) -> DashboardCapacity {
    let (inherited, overridden) = slots.map_or((normal, 0), |slots| {
        (slots.inherited_accounts, slots.overridden_slots)
    });
    let total = (default > 0 || inherited == 0).then(|| {
        inherited
            .saturating_mul(u64::from(default))
            .saturating_add(overridden)
    });
    let used = slots.and_then(|slots| slots.used_slots);
    DashboardCapacity {
        max_concurrent_per_account: u64::from(default),
        total_slots: total,
        used_slots: used,
        available_slots: used
            .zip(total)
            .map(|(used, total)| total.saturating_sub(used)),
    }
}
const HEALTH_TIMELINE_MIN_SAMPLE_SIZE: u64 = 10;
const HEALTH_TIMELINE_UNAVAILABLE_FAILURE_THRESHOLD: u64 = 3;
const HEALTH_TIMELINE_STABLE_RELIABILITY: f64 = 95.0;
mod errors;
mod export;
mod store_cache;
pub(crate) use store_cache::CachedObservabilityStore;

/// API 消费的观测控制面服务
#[async_trait]
pub trait ObservabilityService: Send + Sync {
    async fn prompt_guard_record_page(
        &self,
        query: crate::model::prompt_guard_records::PromptGuardQuery,
    ) -> Result<crate::model::prompt_guard_records::PromptGuardRecordPage, AdminError>;
    async fn dashboard_runtime(
        &self,
        range: TimeRange,
        provider: Option<String>,
    ) -> Result<crate::model::observability::DashboardRuntimeResult, AdminError>;
    async fn dashboard_model_rankings(
        &self,
        range: TimeRange,
        provider: Option<String>,
    ) -> Result<crate::model::observability::DashboardModelRankings, AdminError>;
    async fn wire_profiles(
        &self,
    ) -> Result<Vec<crate::model::observability::DashboardWireProfile>, AdminError>;
    async fn clear_usage_records(
        &self,
        before: DateTime<Utc>,
        context: &crate::model::MutationContext,
    ) -> Result<u64, AdminError>;
    async fn prompt_guard_records(
        &self,
        _query: crate::model::prompt_guard_records::PromptGuardQuery,
    ) -> Result<crate::model::prompt_guard_records::PromptGuardPage, AdminError> {
        Err(AdminError::internal("审查记录服务未装配"))
    }
    async fn dashboard_summary(
        &self,
        range: TimeRange,
        kind: TrendKind,
    ) -> Result<DashboardResult, AdminError> {
        self.dashboard_summary_for_provider(range, kind, None).await
    }
    async fn dashboard_trend(
        &self,
        range: TimeRange,
        kind: TrendKind,
    ) -> Result<Trend, AdminError> {
        self.dashboard_trend_for_provider(range, kind, None).await
    }
    async fn dashboard_summary_for_provider(
        &self,
        range: TimeRange,
        kind: TrendKind,
        provider: Option<String>,
    ) -> Result<DashboardResult, AdminError>;
    async fn dashboard_trend_for_provider(
        &self,
        range: TimeRange,
        kind: TrendKind,
        provider: Option<String>,
    ) -> Result<Trend, AdminError>;
    async fn usage_records(&self, query: UsageQuery) -> Result<UsagePage, AdminError>;
    async fn client_key_statistics(
        &self,
        range: TimeRange,
        id: &gateway_core::policy::ClientApiKeyId,
        query: crate::model::observability::KeyUsageMetric,
    ) -> Result<crate::model::observability::KeyStatisticsOverview, AdminError>;

    async fn client_key_statistics_snapshot(
        &self,
        _range: TimeRange,
        _id: &gateway_core::policy::ClientApiKeyId,
        _query: crate::model::observability::KeyModelQuery,
    ) -> Result<crate::model::observability::KeyStatisticsSnapshot, AdminError> {
        Err(AdminError::unavailable("密钥统计快照暂不可用"))
    }

    async fn client_key_models(
        &self,
        range: TimeRange,
        id: &gateway_core::policy::ClientApiKeyId,
        query: crate::model::observability::KeyModelQuery,
    ) -> Result<crate::model::observability::KeyModelPage, AdminError>;
    async fn usage_record_detail(&self, request_id: &str) -> Result<UsageDetail, AdminError>;
    async fn usage_execution_context(
        &self,
        _request_id: &str,
    ) -> Result<Option<crate::model::request_context::RequestExecutionContext>, AdminError> {
        Ok(None)
    }
    async fn usage_summary(
        &self,
        range: TimeRange,
        filter: UsageFilter,
    ) -> Result<UsageSummary, AdminError>;
    async fn usage_insights(
        &self,
        range: TimeRange,
        filter: UsageFilter,
    ) -> Result<UsageInsights, AdminError> {
        self.usage_insights_options(range, filter, true).await
    }
    async fn usage_insights_options(
        &self,
        range: TimeRange,
        filter: UsageFilter,
        include_concurrency: bool,
    ) -> Result<UsageInsights, AdminError>;
    async fn usage_metric(
        &self,
        range: TimeRange,
        filter: UsageFilter,
        metric: UsageInsightMetric,
    ) -> Result<UsageInsight, AdminError>;
    async fn diagnostics(
        &self,
        range: TimeRange,
        filter: UsageFilter,
        dimension: DiagnosticDimension,
        sort: crate::model::observability::DiagnosticSortField,
        direction: crate::model::observability::UsageSortDirection,
    ) -> Result<DiagnosticsResult, AdminError>;
    async fn ops_errors(&self, query: OpsErrorQuery) -> Result<OpsErrorPage, AdminError>;
    async fn export_diagnostics(
        &self,
        target: crate::model::diagnostics::DiagnosticTarget,
    ) -> Result<crate::model::diagnostics::DiagnosticBundle, AdminError>;
}

pub(crate) struct DefaultObservabilityService {
    timezone: gateway_core::time::DeploymentTimeZone,
    store: Arc<dyn ObservabilityStore>,
    accounts: Arc<dyn AccountStore>,
    settings: Arc<dyn SettingsStore>,
    providers: ProviderAdminRegistry,
    system: Arc<dyn super::system::SystemService>,
}

impl DefaultObservabilityService {
    #[must_use]
    pub(crate) fn new(
        store: Arc<dyn ObservabilityStore>,
        accounts: Arc<dyn AccountStore>,
        settings: Arc<dyn SettingsStore>,
        providers: ProviderAdminRegistry,
        timezone: gateway_core::time::DeploymentTimeZone,
        system: Arc<dyn super::system::SystemService>,
    ) -> Self {
        Self {
            timezone,
            store,
            accounts,
            settings,
            providers,
            system,
        }
    }

    async fn load_dashboard_summary(
        &self,
        range: TimeRange,
        provider: Option<String>,
    ) -> Result<DashboardResult, AdminError> {
        let observed_at = Utc::now();
        let mut query = DashboardQuery::new(range, self.timezone)
            .map_err(|_| AdminError::internal("时间超出支持范围"))?;
        // 供应商进入缓存键，并贯穿汇总、最近请求、账号及容量的查询。
        query.provider_kind = provider.clone();
        query.recent_request_filter.provider_kind = provider.clone();
        let today_start = query.yesterday_range.end;
        // 健康时间线固定取最近 96 个十五分钟桶，不复用会随页头范围变粗的趋势数据。
        let (mut observation, settings, health_points) = futures::try_join!(
            self.store.dashboard_summary(query, observed_at),
            self.settings.load_runtime_settings(),
            self.store.usage_trend(
                health_timeline_range(range.end)?,
                UsageFilter {
                    provider_kind: provider.clone(),
                    ..UsageFilter::default()
                },
                Granularity::FifteenMinutes
            ),
        )
        .map_err(|error| map_store_error(error, "dashboard"))?;
        // RPM/TPM 使用同一范围结束锚点前一分钟的真实计量，不以当前小时平均量估算。
        let rates = self
            .store
            .usage_trend(
                TimeRange {
                    start: range.end - Duration::minutes(1),
                    end: range.end,
                },
                UsageFilter {
                    provider_kind: provider.clone(),
                    ..UsageFilter::default()
                },
                Granularity::FifteenMinutes,
            )
            .await
            .map_err(|error| map_store_error(error, "dashboard current rates"))?;
        let runtime_slots = observation.runtime_slots.as_ref();
        self.enrich_list_records(&mut observation.recent_requests)
            .await;
        self.enrich_dashboard_quotas(&mut observation.account_usage)
            .await;
        for account in &mut observation.account_usage {
            account.plan_type_display = self
                .providers
                .plan_type_display(&account.provider_kind, account.plan_type.as_deref());
        }
        let today = dashboard_period_metrics(
            observation
                .trend
                .iter()
                .filter(|point| {
                    point.bucket_start >= today_start && point.bucket_start < observation.range.end
                })
                .map(|point| &point.metrics),
        );
        let yesterday = dashboard_period_metrics(std::iter::once(&observation.yesterday));
        let total_billing_usd = observation.totals.billing_usd.clone();
        let total_cached_token_rate = ratio(
            observation.totals.cache_rate_cached_input_tokens,
            observation.totals.cache_rate_input_tokens,
        );
        let (first_token_latency_sum_ms, first_token_latency_count) = observation
            .trend
            .iter()
            .fold((0_u64, 0_u64), |(sum, count), point| {
                (
                    sum.saturating_add(point.metrics.first_token_latency_sum_ms),
                    count.saturating_add(point.metrics.first_token_latency_count),
                )
            });
        let average_first_token_latency_ms =
            average(first_token_latency_sum_ms, first_token_latency_count);
        let (first_text_latency_sum_ms, first_text_latency_count) =
            observation
                .trend
                .iter()
                .fold((0_u64, 0_u64), |(sum, count), point| {
                    (
                        sum.saturating_add(point.metrics.first_text_latency_sum_ms),
                        count.saturating_add(point.metrics.first_text_latency_count),
                    )
                });
        let average_first_text_latency_ms =
            average(first_text_latency_sum_ms, first_text_latency_count);
        let trend = trend(
            TrendKind::Usage,
            observation.trend.clone(),
            observation.analytics.clone(),
        )?;
        let health_timeline = health_timeline_at(&health_points, observation.range.end)?;
        let mut wire_profiles = self
            .providers
            .dashboard_wire_profiles(&settings.request_profiles);
        if let Some(provider) = &provider {
            wire_profiles.retain(|profile| &profile.provider == provider);
        }
        let capacity = dashboard_capacity(
            settings.values.max_concurrent_per_account,
            runtime_slots,
            observation.provider_accounts.normal,
        );
        Ok(DashboardResult {
            requests_per_minute: rates.iter().map(|point| point.metrics.request_count).sum(),
            tokens_per_minute: rates
                .iter()
                .all(|point| point.metrics.token_observations.total == point.metrics.request_count)
                .then(|| rates.iter().map(|point| point.metrics.total_tokens).sum()),
            capacity,
            rotation_strategy: settings.rotation_strategy,
            observation,
            today,
            yesterday,
            total_billing_usd,
            total_cached_token_rate,
            average_first_token_latency_ms,
            average_first_text_latency_ms,
            trend,
            health_timeline,
            wire_profiles,
        })
    }
}

#[async_trait]
impl ObservabilityService for DefaultObservabilityService {
    async fn prompt_guard_record_page(
        &self,
        query: crate::model::prompt_guard_records::PromptGuardQuery,
    ) -> Result<crate::model::prompt_guard_records::PromptGuardRecordPage, AdminError> {
        query.validate()?;
        self.store
            .prompt_guard_record_page(query)
            .await
            .map_err(|error| map_store_error(error, "guard records"))
    }
    async fn wire_profiles(
        &self,
    ) -> Result<Vec<crate::model::observability::DashboardWireProfile>, AdminError> {
        let settings = self
            .settings
            .load_runtime_settings()
            .await
            .map_err(|error| map_store_error(error, "wire profiles"))?;
        Ok(self
            .providers
            .dashboard_wire_profiles(&settings.request_profiles))
    }

    async fn dashboard_model_rankings(
        &self,
        range: TimeRange,
        provider: Option<String>,
    ) -> Result<crate::model::observability::DashboardModelRankings, AdminError> {
        let value = self
            .store
            .dashboard_model_rankings(
                range,
                UsageFilter {
                    provider_kind: provider,
                    ..Default::default()
                },
            )
            .await
            .map_err(|error| map_store_error(error, "dashboard model rankings"))?;
        Ok(crate::model::observability::DashboardModelRankings {
            analytics: value.analytics,
            total_request_count: value.total_request_count,
            items: value
                .items
                .into_iter()
                .map(|item| crate::model::observability::DashboardModelRank {
                    request_share: rate_or_zero(item.request_count, value.total_request_count),
                    estimated_cost: usd_cost(&item.costs),
                    model: item.model,
                    providers: item.providers,
                    request_count: item.request_count,
                    total_tokens: item.total_tokens,
                })
                .collect(),
        })
    }

    async fn dashboard_runtime(
        &self,
        range: TimeRange,
        provider: Option<String>,
    ) -> Result<crate::model::observability::DashboardRuntimeResult, AdminError> {
        let filter = UsageFilter {
            provider_kind: provider.clone(),
            ..Default::default()
        };
        let (pool, settings, health, rates) = futures::try_join!(
            self.store.dashboard_pool(provider.clone(), Utc::now()),
            self.settings.load_runtime_settings(),
            self.store.usage_trend(
                health_timeline_range(range.end)?,
                filter.clone(),
                Granularity::FifteenMinutes
            ),
            self.store.usage_trend(
                TimeRange {
                    start: range.end - Duration::minutes(1),
                    end: range.end
                },
                filter,
                Granularity::FifteenMinutes
            ),
        )
        .map_err(|error| map_store_error(error, "dashboard runtime"))?;
        let capacity = dashboard_capacity(
            settings.values.max_concurrent_per_account,
            pool.slots.as_ref(),
            pool.metrics.normal,
        );
        let mut wire_profiles = self
            .providers
            .dashboard_wire_profiles(&settings.request_profiles);
        if let Some(provider) = provider {
            wire_profiles.retain(|profile| profile.provider == provider);
        }
        Ok(crate::model::observability::DashboardRuntimeResult {
            as_of: range.end,
            capacity,
            pool,
            requests_per_minute: rates.iter().map(|point| point.metrics.request_count).sum(),
            tokens_per_minute: rates
                .iter()
                .all(|point| point.metrics.token_observations.total == point.metrics.request_count)
                .then(|| rates.iter().map(|point| point.metrics.total_tokens).sum()),
            health_timeline: health_timeline_at(&health, range.end)?,
            wire_profiles,
            rotation_strategy: settings.rotation_strategy,
        })
    }

    async fn clear_usage_records(
        &self,
        before: DateTime<Utc>,
        context: &crate::model::MutationContext,
    ) -> Result<u64, AdminError> {
        if before > Utc::now() {
            return Err(AdminError::invalid("usage.invalid_clear_boundary"));
        }
        let mut audit = crate::model::audit::MutationAuditIntent {
            operation: crate::model::audit::MutationAuditOperation::AdminHttpCommand,
            entity_ref: "request_history",
        }
        .event(context, Vec::new());
        audit.action = "clear".to_owned();
        audit.entity_kind = "request_history".to_owned();
        // 固定服务端确认边界使重复提交幂等；不删除仍在执行的请求，也不退款或重置预算。
        self.store
            .clear_usage_records(before, audit)
            .await
            .map_err(|error| map_store_error(error, "clear request history"))
    }

    async fn prompt_guard_records(
        &self,
        query: crate::model::prompt_guard_records::PromptGuardQuery,
    ) -> Result<crate::model::prompt_guard_records::PromptGuardPage, AdminError> {
        query.validate()?;
        self.store
            .prompt_guard_records(query)
            .await
            .map_err(|error| map_store_error(error, "prompt guard records"))
    }
    async fn export_diagnostics(
        &self,
        target: crate::model::diagnostics::DiagnosticTarget,
    ) -> Result<crate::model::diagnostics::DiagnosticBundle, AdminError> {
        self.collect_diagnostics(target).await
    }

    async fn dashboard_summary_for_provider(
        &self,
        range: TimeRange,
        kind: TrendKind,
        provider: Option<String>,
    ) -> Result<DashboardResult, AdminError> {
        let mut result = self.load_dashboard_summary(range, provider).await?;
        result.trend = trend(
            kind,
            result.observation.trend.clone(),
            result.observation.analytics.clone(),
        )?;
        Ok(result)
    }

    async fn dashboard_trend_for_provider(
        &self,
        range: TimeRange,
        kind: TrendKind,
        provider: Option<String>,
    ) -> Result<Trend, AdminError> {
        let observation = self
            .store
            .usage_insights_observation(
                range,
                UsageFilter {
                    provider_kind: provider,
                    ..UsageFilter::default()
                },
                Granularity::for_insights(range),
                false,
            )
            .await
            .map_err(|error| map_store_error(error, "dashboard trend"))?;
        trend(kind, observation.trend, observation.overview.analytics)
    }

    async fn usage_records(&self, query: UsageQuery) -> Result<UsagePage, AdminError> {
        let mut page = self
            .store
            .list_usage_records(query)
            .await
            .map_err(|error| map_store_error(error, "usage records"))?;
        self.enrich_list_records(&mut page.items).await;
        Ok(page)
    }

    async fn usage_record_detail(&self, request_id: &str) -> Result<UsageDetail, AdminError> {
        if request_id.trim().is_empty() {
            return Err(AdminError::invalid("用量记录 ID 不能为空"));
        }
        let mut detail = self
            .store
            .usage_record_detail(request_id)
            .await
            .map_err(|error| map_store_error(error, "usage record"))?;
        self.enrich_detail_billing(std::slice::from_mut(&mut detail.request));
        Ok(detail)
    }

    async fn usage_execution_context(
        &self,
        request_id: &str,
    ) -> Result<Option<crate::model::request_context::RequestExecutionContext>, AdminError> {
        self.store
            .usage_execution_context(request_id)
            .await
            .map_err(|error| map_store_error(error, "usage execution context"))
    }

    async fn client_key_statistics(
        &self,
        range: TimeRange,
        id: &gateway_core::policy::ClientApiKeyId,
        query: crate::model::observability::KeyUsageMetric,
    ) -> Result<crate::model::observability::KeyStatisticsOverview, AdminError> {
        self.store
            .client_key_statistics(range, id, query)
            .await
            .map_err(|error| map_store_error(error, "client key statistics"))
    }

    async fn client_key_statistics_snapshot(
        &self,
        range: TimeRange,
        id: &gateway_core::policy::ClientApiKeyId,
        query: crate::model::observability::KeyModelQuery,
    ) -> Result<crate::model::observability::KeyStatisticsSnapshot, AdminError> {
        self.store
            .client_key_statistics_snapshot(range, id, query)
            .await
            .map_err(|error| map_store_error(error, "client key statistics"))
    }

    async fn client_key_models(
        &self,
        range: TimeRange,
        id: &gateway_core::policy::ClientApiKeyId,
        query: crate::model::observability::KeyModelQuery,
    ) -> Result<crate::model::observability::KeyModelPage, AdminError> {
        self.store
            .client_key_models(range, id, query)
            .await
            .map_err(|error| map_store_error(error, "client key statistics"))
    }

    async fn usage_summary(
        &self,
        range: TimeRange,
        filter: UsageFilter,
    ) -> Result<UsageSummary, AdminError> {
        let observation = self
            .store
            .usage_summary(range, filter)
            .await
            .map_err(|error| map_store_error(error, "usage summary"))?;
        let average_latency_ms = average(
            observation.requests.latency_sum_ms,
            observation.requests.latency_count,
        );
        Ok(UsageSummary {
            observation,
            average_latency_ms,
        })
    }

    async fn usage_insights_options(
        &self,
        range: TimeRange,
        filter: UsageFilter,
        include_concurrency: bool,
    ) -> Result<UsageInsights, AdminError> {
        let granularity = Granularity::for_insights(range);
        let observation = self
            .store
            .usage_insights_observation(range, filter, granularity, include_concurrency)
            .await
            .map_err(|error| map_store_error(error, "usage insights"))?;
        insights_from_observation(observation)
    }

    async fn usage_metric(
        &self,
        range: TimeRange,
        filter: UsageFilter,
        metric: UsageInsightMetric,
    ) -> Result<UsageInsight, AdminError> {
        let observation = self
            .store
            .usage_metric_observation(range, filter, Granularity::for_insights(range), metric)
            .await
            .map_err(|error| map_store_error(error, "usage metric"))?;
        let insights = insights_from_observation(observation)?;
        Ok(select_usage_metric(insights, metric))
    }

    async fn diagnostics(
        &self,
        range: TimeRange,
        filter: UsageFilter,
        dimension: DiagnosticDimension,
        sort: crate::model::observability::DiagnosticSortField,
        direction: crate::model::observability::UsageSortDirection,
    ) -> Result<DiagnosticsResult, AdminError> {
        let observation = self
            .store
            .usage_diagnostics(range, filter, dimension, None)
            .await
            .map_err(|error| map_store_error(error, "usage diagnostics"))?;
        let total_request_count = observation.total_request_count;
        let mut total_estimated_cost: Option<DecimalAmount> = None;
        for item in &observation.items {
            if let Some(cost) = usd_cost(&item.costs) {
                total_estimated_cost = Some(match total_estimated_cost {
                    Some(total) => total
                        .checked_add(&cost)
                        .ok_or_else(|| AdminError::internal("diagnostic cost overflow"))?,
                    None => cost,
                });
            }
        }
        let mut items = observation
            .items
            .into_iter()
            .map(|item| {
                let health = RequestHealth::from_counts(
                    item.success_count,
                    item.failure_count,
                    item.cancelled_count,
                    item.incomplete_count,
                    item.caller_error_count,
                );
                let non_completion_count =
                    item.cancelled_count.saturating_add(item.incomplete_count);
                let non_completion_rate = rate_or_zero(non_completion_count, item.request_count);
                let retry_rate = rate_or_zero(item.retried_request_count, item.request_count);
                DiagnosticsItem {
                    key: item.key,
                    name: item.name,
                    providers: item.providers,
                    account_authentication_kind: item.account_authentication_kind,
                    account_plan_type_display: item.account_provider_kind.as_deref().and_then(
                        |provider| {
                            self.providers
                                .plan_type_display(provider, item.account_plan_type.as_deref())
                        },
                    ),
                    account_plan_type: item.account_plan_type,
                    request_count: item.request_count,
                    success_count: item.success_count,
                    error_count: health.non_success_requests(),
                    error_rate: health.error_ratio(),
                    request_share: rate_or_zero(
                        item.request_count,
                        observation.total_request_count,
                    ),
                    cost_share: usd_cost(&item.costs)
                        .and_then(|cost| decimal(&cost))
                        .zip(total_estimated_cost.as_ref().and_then(decimal))
                        .and_then(|(cost, total)| {
                            (total.scaled() > 0)
                                .then(|| cost.scaled() as f64 / total.scaled() as f64)
                        }),
                    average_first_token_ms: item.average_first_token_ms,
                    average_first_text_ms: item.average_first_text_ms,
                    first_text_count: item.first_text_count,
                    average_latency_ms: item.average_latency_ms,
                    latency_p95_ms: item.latency_p95_ms,
                    first_token_p95_ms: item.first_token_p95_ms,
                    first_text_p95_ms: item.first_text_p95_ms,
                    non_completion_count,
                    non_completion_rate,
                    retry_count: item.retry_count,
                    retry_rate,
                    estimated_cost: usd_cost(&item.costs),
                    attempt_count: item.attempt_count,
                    total_tokens: item.total_tokens,
                }
            })
            .collect::<Vec<_>>();
        use crate::model::observability::{DiagnosticSortField as Field, UsageSortDirection};
        // 精确金额先用定点整数比较；只有图表占比转为浮点，未知值不当作零。
        items.sort_by(|a, b| {
            let compare = |left: Option<u128>, right: Option<u128>| match (left, right) {
                (None, None) => std::cmp::Ordering::Equal,
                (None, _) => std::cmp::Ordering::Greater,
                (_, None) => std::cmp::Ordering::Less,
                (Some(left), Some(right)) => {
                    if direction == UsageSortDirection::Asc {
                        left.cmp(&right)
                    } else {
                        right.cmp(&left)
                    }
                }
            };
            let order = match sort {
                Field::Name => {
                    if direction == UsageSortDirection::Asc {
                        a.name.cmp(&b.name)
                    } else {
                        b.name.cmp(&a.name)
                    }
                }
                Field::RequestCount => {
                    compare(Some(a.request_count.into()), Some(b.request_count.into()))
                }
                Field::ErrorCount => {
                    compare(Some(a.error_count.into()), Some(b.error_count.into()))
                }
                Field::FirstToken => compare(
                    a.average_first_token_ms.map(u128::from),
                    b.average_first_token_ms.map(u128::from),
                ),
                Field::FirstText => compare(
                    a.first_text_p95_ms.map(u128::from),
                    b.first_text_p95_ms.map(u128::from),
                ),
                Field::LatencyP95 => compare(
                    a.latency_p95_ms.map(u128::from),
                    b.latency_p95_ms.map(u128::from),
                ),
                Field::RetryCount => {
                    compare(Some(a.retry_count.into()), Some(b.retry_count.into()))
                }
                Field::Cost => compare(
                    a.estimated_cost
                        .as_ref()
                        .and_then(decimal)
                        .map(|cost| cost.scaled()),
                    b.estimated_cost
                        .as_ref()
                        .and_then(decimal)
                        .map(|cost| cost.scaled()),
                ),
            };
            order.then_with(|| a.key.cmp(&b.key))
        });
        Ok(DiagnosticsResult {
            total_request_count,
            total_estimated_cost,
            analytics: observation.analytics,
            dimension,
            items,
        })
    }

    async fn ops_errors(&self, query: OpsErrorQuery) -> Result<OpsErrorPage, AdminError> {
        let mut page = self
            .store
            .list_ops_errors(query)
            .await
            .map_err(|error| map_store_error(error, "operations errors"))?;
        for error in &mut page.items {
            error.provider_account_plan_type_display =
                error.provider_kind.as_deref().and_then(|provider| {
                    self.providers
                        .plan_type_display(provider, error.provider_account_plan_type.as_deref())
                });
        }
        Ok(page)
    }
}

fn insights_from_observation(
    observation: UsageInsightsObservation,
) -> Result<UsageInsights, AdminError> {
    let comparison = observation
        .previous
        .as_ref()
        .map(|previous| period_comparison(&observation.overview, previous));
    let mut standard_costs = UsageCostScenarios::default();
    for point in observation.costs {
        if let Some(comparison) = point.standard_comparison {
            standard_costs
                .standard_comparison
                .add(point.bucket_start, comparison)?;
        }
        if let Some(comparison) = point.no_cache_comparison {
            standard_costs
                .no_cache_comparison
                .add(point.bucket_start, comparison)?;
        }
        if let Some(amount) = point.standard_amount {
            standard_costs.standard.add(point.bucket_start, amount)?;
        }
        if let Some(amount) = point.no_cache_amount {
            standard_costs.no_cache.add(point.bucket_start, amount)?;
        }
    }
    let overview = observation.overview;
    let trend = observation.trend;
    let mut insights =
        build_usage_insights(overview, trend, standard_costs, observation.concurrency)?;
    insights.comparison = comparison;
    insights.error_reasons = observation.error_reasons;
    Ok(insights)
}

fn period_comparison(
    current: &UsageOverview,
    previous: &UsageOverview,
) -> crate::model::observability::UsagePeriodComparison {
    fn percent(current: f64, previous: f64) -> Option<f64> {
        (previous > 0.0).then(|| (current / previous - 1.0) * 100.0)
    }
    let a = &current.requests;
    let b = &previous.requests;
    let tokens_known = a.token_observations.total == a.request_count
        && b.token_observations.total == b.request_count;
    let cache = |metrics: &crate::model::observability::RequestMetrics| {
        ratio(
            metrics.cache_rate_cached_input_tokens,
            metrics.cache_rate_input_tokens,
        )
    };
    let cost = |overview: &UsageOverview| {
        let coverage = &overview.attempts.cost_coverage;
        if coverage.partial_count > 0 || coverage.unavailable_count > 0 {
            return None;
        }
        // 只比较相同币种的已知金额；浮点只用于无量纲趋势，不替代账本十进制金额。
        overview
            .attempts
            .costs
            .iter()
            .find(|cost| cost.currency == "USD")
            .map(|cost| {
                cost.amount
                    .as_str()
                    .parse::<gateway_core::metering::Decimal>()
                    .expect("validated decimal amount")
                    .scaled() as f64
            })
    };
    crate::model::observability::UsagePeriodComparison {
        requests_percent: percent(a.request_count as f64, b.request_count as f64),
        tokens_percent: tokens_known
            .then(|| percent(a.total_tokens as f64, b.total_tokens as f64))
            .flatten(),
        cost_percent: cost(current)
            .zip(cost(previous))
            .and_then(|(a, b)| percent(a, b)),
        success_points: ratio(
            a.success_count,
            a.request_count.saturating_sub(a.cancelled_count),
        )
        .zip(ratio(
            b.success_count,
            b.request_count.saturating_sub(b.cancelled_count),
        ))
        .map(|(a, b)| (a - b) * 100.0),
        first_token_percent: a
            .first_token_latency_percentiles
            .p50_ms
            .zip(b.first_token_latency_percentiles.p50_ms)
            .and_then(|(a, b)| percent(a.as_f64(), b.as_f64())),
        first_text_percent: a
            .first_text_latency_percentiles
            .p50_ms
            .zip(b.first_text_latency_percentiles.p50_ms)
            .and_then(|(a, b)| percent(a.as_f64(), b.as_f64())),
        cache_points: cache(a).zip(cache(b)).map(|(a, b)| (a - b) * 100.0),
    }
}

fn select_usage_metric(insights: UsageInsights, metric: UsageInsightMetric) -> UsageInsight {
    let activity = insights
        .health
        .points
        .iter()
        .map(|point| (point.bucket_start, point.total_requests))
        .collect::<BTreeMap<_, _>>();
    let data = match metric {
        UsageInsightMetric::Health => UsageInsightData::Health(insights.health),
        UsageInsightMetric::Latency => UsageInsightData::Latency(metric_series(
            insights.performance.latency_percentiles,
            insights
                .performance
                .points
                .into_iter()
                .map(|point| (point.bucket_start, point.latency_percentiles)),
            &activity,
        )),
        UsageInsightMetric::FirstToken => UsageInsightData::FirstToken(metric_series(
            insights.performance.first_token_latency_percentiles,
            insights
                .performance
                .points
                .into_iter()
                .map(|point| (point.bucket_start, point.first_token_latency_percentiles)),
            &activity,
        )),
        UsageInsightMetric::FirstText => UsageInsightData::FirstText(metric_series(
            insights.performance.first_text_latency_percentiles,
            insights
                .performance
                .points
                .into_iter()
                .map(|point| (point.bucket_start, point.first_text_latency_percentiles)),
            &activity,
        )),
        UsageInsightMetric::Throughput => UsageInsightData::Throughput(metric_series(
            UsageThroughputPercentiles {
                p10: insights.performance.output_throughput_p10,
                p50: insights.performance.output_throughput_p50,
                p90: insights.performance.output_throughput_p90,
            },
            insights.performance.points.into_iter().map(|point| {
                (
                    point.bucket_start,
                    UsageThroughputPercentiles {
                        p10: point.output_throughput_p10,
                        p50: point.output_throughput_p50,
                        p90: point.output_throughput_p90,
                    },
                )
            }),
            &activity,
        )),
        UsageInsightMetric::Load => UsageInsightData::Load(metric_series(
            insights.performance.load,
            insights
                .performance
                .points
                .into_iter()
                .map(|point| (point.bucket_start, point.load)),
            &activity,
        )),
        UsageInsightMetric::Cost => UsageInsightData::Cost(metric_series(
            cost_summary(&insights.cost),
            insights.cost.points.into_iter().map(|point| {
                (
                    point.bucket_start,
                    UsageCostComparison {
                        estimated_cost: point.estimated_cost,
                        no_cache_cost: point.no_cache_cost,
                    },
                )
            }),
            &activity,
        )),
        UsageInsightMetric::Savings => UsageInsightData::Savings(metric_series(
            cost_summary(&insights.cost),
            insights
                .cost
                .points
                .into_iter()
                .map(|point| (point.bucket_start, point.cache_savings)),
            &activity,
        )),
        UsageInsightMetric::Cache => UsageInsightData::Cache(metric_series(
            cost_summary(&insights.cost),
            insights.cost.points.into_iter().map(|point| {
                (
                    point.bucket_start,
                    UsageCacheEfficiency {
                        input_tokens: point.input_tokens,
                        cached_token_rate: point.cached_token_rate,
                        cache_hit_request_rate: point.cache_hit_request_rate,
                    },
                )
            }),
            &activity,
        )),
    };
    UsageInsight {
        analytics: insights.analytics,
        granularity: insights.granularity,
        data,
    }
}

fn cost_summary(cost: &UsageInsightsCost) -> UsageCostSummary {
    UsageCostSummary {
        estimated_cost: cost.estimated_cost.clone(),
        cache_savings: cost.cache_savings.clone(),
        cache_savings_request_count: cost.cache_savings_request_count,
        tier_premium: cost.tier_premium.clone(),
        cost_per_successful_request: cost.cost_per_successful_request.clone(),
        coverage: cost.coverage.clone(),
    }
}

fn metric_series<S, P>(
    summary: S,
    points: impl Iterator<Item = (DateTime<Utc>, P)>,
    activity: &BTreeMap<DateTime<Utc>, u64>,
) -> UsageMetricSeries<S, P> {
    UsageMetricSeries {
        summary,
        points: points
            .map(|(bucket_start, value)| UsageMetricPoint {
                bucket_start,
                request_count: activity.get(&bucket_start).copied().unwrap_or_default(),
                value,
            })
            .collect(),
    }
}

fn build_usage_insights(
    overview: UsageOverview,
    trend: Vec<RequestMetricPoint>,
    standard_costs: UsageCostScenarios,
    concurrency: Vec<UsageConcurrencyPoint>,
) -> Result<UsageInsights, AdminError> {
    let granularity = trend.first().map_or(
        crate::model::observability::Granularity::FifteenMinutes,
        |point| point.granularity,
    );
    if trend.iter().any(|point| point.granularity != granularity) {
        return Err(AdminError::internal("用量洞察趋势包含不一致的时间粒度"));
    }

    let requests = &overview.requests;
    // 请求结果口径与服务可靠性独立；取消不进入分母，运行中的请求尚不算成功。
    let failed_requests = requests.failure_count;
    let health = UsageInsightsHealth {
        feature_counts: requests.feature_counts.clone(),
        total_requests: requests.request_count,
        success_requests: requests.success_count,
        failed_requests,
        cancelled_requests: requests.cancelled_count,
        incomplete_requests: requests.incomplete_count,
        caller_error_requests: requests.caller_error_count,
        success_rate: ratio(
            requests.success_count,
            requests
                .request_count
                .saturating_sub(requests.cancelled_count),
        ),
        completion_rate: rate_or_zero(
            requests
                .success_count
                .saturating_add(requests.failure_count),
            requests.request_count,
        ),
        points: trend
            .iter()
            .map(|point| {
                let health_window = RequestHealth::from_metrics(&point.metrics);
                UsageInsightsHealthPoint {
                    feature_counts: point.metrics.feature_counts.clone(),
                    total_requests: point.metrics.request_count,
                    bucket_start: point.bucket_start,
                    success_requests: point.metrics.success_count,
                    failed_requests: point.metrics.failure_count,
                    cancelled_requests: point.metrics.cancelled_count,
                    incomplete_requests: point.metrics.incomplete_count,
                    caller_error_requests: point.metrics.caller_error_count,
                    error_rate: health_window.error_ratio(),
                }
            })
            .collect(),
    };
    let concurrency_by_bucket = concurrency
        .iter()
        .map(|point| (point.bucket_start, point))
        .collect::<BTreeMap<_, _>>();
    let mut weighted_concurrency_micros = 0.0;
    let mut effective_micros = 0_i64;
    for (index, point) in concurrency.iter().enumerate() {
        let start = point.bucket_start.max(overview.range.start);
        let end = concurrency
            .get(index + 1)
            .map_or(overview.range.end, |next| next.bucket_start)
            .min(overview.range.end);
        let micros = (end - start).num_microseconds().unwrap_or(0).max(0);
        effective_micros = effective_micros.saturating_add(micros);
        weighted_concurrency_micros += point.average_concurrency * micros as f64;
    }
    let average_concurrency = if effective_micros > 0 {
        weighted_concurrency_micros / effective_micros as f64
    } else {
        0.0
    };
    let peak_concurrency = concurrency
        .iter()
        .map(|point| point.peak_concurrency)
        .max()
        .unwrap_or(0);
    let performance = UsageInsightsPerformance {
        latency_percentiles: requests.latency_percentiles,
        first_token_latency_percentiles: requests.first_token_latency_percentiles,
        first_text_latency_percentiles: requests.first_text_latency_percentiles,
        first_text_count: requests.first_text_latency_count,
        output_throughput_p10: requests.output_throughput_p10,
        output_throughput_p50: requests.output_throughput_p50,
        output_throughput_p90: requests.output_throughput_p90,
        load: UsageInsightsLoad {
            average_concurrency,
            peak_concurrency,
            admission_decision_p95_ms: requests.admission_decision_percentiles.p95_ms,
            account_selection_wait_p95_ms: requests.account_selection_wait_percentiles.p95_ms,
        },
        points: trend
            .iter()
            .map(|point| {
                let concurrency = concurrency_by_bucket.get(&point.bucket_start);
                UsageInsightsPerformancePoint {
                    bucket_start: point.bucket_start,
                    latency_percentiles: point.metrics.latency_percentiles,
                    first_token_latency_percentiles: point.metrics.first_token_latency_percentiles,
                    first_text_latency_percentiles: point.metrics.first_text_latency_percentiles,
                    first_text_count: point.metrics.first_text_latency_count,
                    output_throughput_p10: point.metrics.output_throughput_p10,
                    output_throughput_p50: point.metrics.output_throughput_p50,
                    output_throughput_p90: point.metrics.output_throughput_p90,
                    load: UsageInsightsLoad {
                        average_concurrency: concurrency
                            .map_or(0.0, |point| point.average_concurrency),
                        peak_concurrency: concurrency.map_or(0, |point| point.peak_concurrency),
                        admission_decision_p95_ms: point
                            .metrics
                            .admission_decision_percentiles
                            .p95_ms,
                        account_selection_wait_p95_ms: point
                            .metrics
                            .account_selection_wait_percentiles
                            .p95_ms,
                    },
                }
            })
            .collect(),
    };
    let estimated_cost = usd_cost(&overview.attempts.costs);
    let UsageCostScenarios {
        standard:
            ScenarioCosts {
                total: standard_cost,
                by_bucket: standard_costs_by_bucket,
            },
        no_cache:
            ScenarioCosts {
                total: no_cache_cost,
                by_bucket: no_cache_costs_by_bucket,
            },
        standard_comparison,
        no_cache_comparison,
    } = standard_costs;
    let cache_savings = amount_difference(
        no_cache_comparison.baseline.total.as_ref(),
        no_cache_comparison.actual.total.as_ref(),
    );
    let tier_premium = amount_difference(
        standard_comparison.actual.total.as_ref(),
        standard_comparison.baseline.total.as_ref(),
    );
    let cost_per_request = estimated_cost
        .as_ref()
        .and_then(|cost| cost.checked_div_u64(requests.request_count));
    let cost_per_successful_request = estimated_cost
        .as_ref()
        .and_then(|cost| cost.checked_div_u64(requests.success_count));
    let cost = UsageInsightsCost {
        token_observations: requests.token_observations.clone(),
        cost_per_request,
        estimated_cost,
        standard_cost,
        no_cache_cost,
        cache_savings,
        cache_savings_request_count: no_cache_comparison.request_count,
        tier_premium,
        tokens_per_request: rate_or_zero(requests.total_tokens, requests.request_count),
        cost_per_successful_request,
        // 比率的分子与分母必须来自相同的已知输入/缓存观测样本。
        cached_token_rate: ratio(
            requests.cache_rate_cached_input_tokens,
            requests.cache_rate_input_tokens,
        ),
        cache_hit_request_rate: ratio(
            requests.cache_hit_request_count,
            requests.cache_eligible_request_count,
        ),
        input_tokens: requests.input_tokens,
        output_tokens: requests.output_tokens,
        cached_input_tokens: requests.cached_input_tokens,
        cache_write_input_tokens: requests.cache_write_input_tokens,
        reasoning_output_tokens: requests.reasoning_output_tokens,
        total_tokens: requests.total_tokens,
        points: trend
            .iter()
            .map(|point| UsageInsightsCostPoint {
                token_observations: point.metrics.token_observations.clone(),
                bucket_start: point.bucket_start,
                input_tokens: point.metrics.input_tokens,
                output_tokens: point.metrics.output_tokens,
                cached_input_tokens: point.metrics.cached_input_tokens,
                cache_write_input_tokens: point.metrics.cache_write_input_tokens,
                reasoning_output_tokens: point.metrics.reasoning_output_tokens,
                total_tokens: point.metrics.total_tokens,
                estimated_cost: usd_cost(&point.costs),
                standard_cost: standard_costs_by_bucket.get(&point.bucket_start).cloned(),
                no_cache_cost: no_cache_costs_by_bucket.get(&point.bucket_start).cloned(),
                cache_savings: amount_difference(
                    no_cache_comparison
                        .baseline
                        .by_bucket
                        .get(&point.bucket_start),
                    no_cache_comparison
                        .actual
                        .by_bucket
                        .get(&point.bucket_start),
                ),
                cached_token_rate: ratio(
                    point.metrics.cache_rate_cached_input_tokens,
                    point.metrics.cache_rate_input_tokens,
                ),
                cache_hit_request_rate: ratio(
                    point.metrics.cache_hit_request_count,
                    point.metrics.cache_eligible_request_count,
                ),
            })
            .collect(),
        costs: overview.attempts.costs.clone(),
        coverage: overview.attempts.cost_coverage.clone(),
    };
    Ok(UsageInsights {
        error_reasons: Vec::new(),
        comparison: None,
        analytics: overview.analytics,
        granularity,
        health,
        performance,
        cost,
        attempts: overview.attempts,
        providers: overview.providers,
    })
}

#[derive(Debug, Default)]
struct ScenarioCosts {
    total: Option<DecimalAmount>,
    by_bucket: BTreeMap<DateTime<Utc>, DecimalAmount>,
}

impl ScenarioCosts {
    fn add(
        &mut self,
        bucket_start: DateTime<Utc>,
        amount: DecimalAmount,
    ) -> Result<(), AdminError> {
        self.total = Some(match self.total.take() {
            Some(current) => current
                .checked_add(&amount)
                .ok_or_else(|| AdminError::internal("用量标准成本超出数值范围"))?,
            None => amount.clone(),
        });
        match self.by_bucket.entry(bucket_start) {
            Entry::Occupied(mut entry) => {
                let sum = entry
                    .get()
                    .checked_add(&amount)
                    .ok_or_else(|| AdminError::internal("用量标准成本超出数值范围"))?;
                entry.insert(sum);
            }
            Entry::Vacant(entry) => {
                entry.insert(amount);
            }
        }
        Ok(())
    }
}

#[derive(Debug, Default)]
struct UsageCostScenarios {
    standard: ScenarioCosts,
    no_cache: ScenarioCosts,
    standard_comparison: ComparisonCosts,
    no_cache_comparison: ComparisonCosts,
}

#[derive(Debug, Default)]
struct ComparisonCosts {
    baseline: ScenarioCosts,
    actual: ScenarioCosts,
    request_count: u64,
}

impl ComparisonCosts {
    fn add(
        &mut self,
        bucket_start: DateTime<Utc>,
        comparison: crate::model::analytics::UsageCostComparisonAmounts,
    ) -> Result<(), AdminError> {
        self.baseline
            .add(bucket_start, comparison.baseline_amount)?;
        self.actual.add(bucket_start, comparison.actual_amount)?;
        self.request_count = self
            .request_count
            .checked_add(comparison.request_count)
            .ok_or_else(|| AdminError::internal("费用比较请求数超出数值范围"))?;
        Ok(())
    }
}

/// 在后台投影时恢复费用场景，查询不再逐请求读取计费快照
pub struct ProviderUsageBillingProjector {
    providers: ProviderAdminRegistry,
}

impl ProviderUsageBillingProjector {
    #[must_use]
    pub fn new(providers: ProviderAdminRegistry) -> Self {
        Self { providers }
    }
}

impl UsageBillingProjector for ProviderUsageBillingProjector {
    fn project(
        &self,
        fact: &UsageCalculatedBillingFact,
    ) -> Result<UsageBillingProjection, AdminError> {
        let Ok(provider_kind) = ProviderKind::new(fact.provider_kind.clone()) else {
            return Ok(UsageBillingProjection::default());
        };
        let input = ProviderBillingInput {
            upstream_model_id: fact.upstream_model_id.clone(),
            service_tier: fact.service_tier.clone(),
            input_tokens: fact.input_tokens,
            output_tokens: fact.output_tokens,
            cached_input_tokens: fact.cached_input_tokens,
            cache_write_input_tokens: fact.cache_write_input_tokens,
            total: fact.total.clone(),
        };
        if let Some(recorded) = &fact.recorded_billing {
            match self
                .providers
                .recorded_billing_projection(&provider_kind, &input, recorded)
            {
                Ok(Some(projection)) => return Ok(projection),
                Ok(None) => {}
                Err(error) if error.kind() == ProviderAdminErrorKind::Unsupported => {
                    return Ok(UsageBillingProjection::default());
                }
                Err(error) => return Err(map_provider_error(error, "recorded usage billing")),
            }
        }
        let breakdown = match fact
            .breakdown
            .as_ref()
            .filter(|breakdown| breakdown.total_amount == input.total)
            .cloned()
            .map_or_else(
                || self.providers.calculated_billing(&provider_kind, &input),
                |breakdown| Ok(Some(breakdown)),
            ) {
            Ok(breakdown) => breakdown,
            Err(error) if error.kind() == ProviderAdminErrorKind::Unsupported => {
                return Ok(UsageBillingProjection::default());
            }
            Err(error) => return Err(map_provider_error(error, "usage billing")),
        };
        let Some(breakdown) = breakdown else {
            return Ok(UsageBillingProjection::default());
        };
        if !breakdown
            .standard_amount
            .currency
            .eq_ignore_ascii_case("USD")
        {
            return Ok(UsageBillingProjection::default());
        }
        Ok(UsageBillingProjection {
            standard_amount: Some(breakdown.standard_amount.amount.clone()),
            no_cache_amount: no_cache_cost(fact, &breakdown),
        })
    }
}

fn no_cache_cost(
    fact: &UsageCalculatedBillingFact,
    breakdown: &crate::model::observability::CalculatedBillingBreakdown,
) -> Option<DecimalAmount> {
    let image = breakdown.image.as_ref();
    let input_tokens = fact
        .input_tokens?
        .checked_sub(image.map_or(0, |i| i.input_tokens))?;
    let cached_input_tokens = fact
        .cached_input_tokens
        .unwrap_or_default()
        .checked_sub(image.map_or(0, |i| i.cached_input_tokens))?
        .min(input_tokens);
    let cache_write_input_tokens = fact
        .cache_write_input_tokens
        .unwrap_or_default()
        .min(input_tokens.saturating_sub(cached_input_tokens));
    let input_rate = decimal(&breakdown.input_price_per_million.amount)?;
    let replaced_input_amount = input_rate
        .scaled()
        .checked_mul(u128::from(
            cached_input_tokens.saturating_add(cache_write_input_tokens),
        ))?
        .checked_div(1_000_000)?;
    let mut total = decimal(&breakdown.total_amount.amount)?
        .scaled()
        .checked_sub(decimal(&breakdown.cache_read_amount.amount)?.scaled())?
        .checked_sub(decimal(&breakdown.cache_write_amount.amount)?.scaled())?
        .checked_add(replaced_input_amount)?;
    if let Some(image) = image {
        let image_no_cache = decimal(&image.input_price_per_million.amount)?
            .scaled()
            .checked_mul(u128::from(image.cached_input_tokens))?
            .checked_div(1_000_000)?;
        total = total
            .checked_sub(decimal(&image.cache_read_amount.amount)?.scaled())?
            .checked_add(image_no_cache)?;
    }
    DecimalAmount::from_str(
        &gateway_core::metering::Decimal::from_scaled(total)
            .ok()?
            .canonical(),
    )
    .ok()
}

fn amount_difference(
    larger: Option<&DecimalAmount>,
    smaller: Option<&DecimalAmount>,
) -> Option<crate::model::observability::AmountDifference> {
    let left = decimal(larger?)?.scaled();
    let right = decimal(smaller?)?.scaled();
    let magnitude = gateway_core::metering::Decimal::from_scaled(left.abs_diff(right))
        .ok()?
        .canonical();
    if left < right {
        format!("-{magnitude}").parse().ok()
    } else {
        magnitude.parse().ok()
    }
}

fn decimal(value: &DecimalAmount) -> Option<gateway_core::metering::Decimal> {
    value.as_str().parse().ok()
}

fn usd_cost(costs: &[CurrencyCost]) -> Option<DecimalAmount> {
    costs
        .iter()
        .find(|cost| cost.currency.eq_ignore_ascii_case("USD"))
        .map(|cost| cost.amount.clone())
}

impl DefaultObservabilityService {
    async fn enrich_dashboard_quotas(&self, accounts: &mut [DashboardAccountUsage]) {
        if accounts.is_empty() {
            return;
        }
        let now = Utc::now();
        let ids = accounts
            .iter()
            .map(|account| account.account_id.clone())
            .collect::<Vec<_>>();
        let mut rolling_usage = self
            .accounts
            .load_account_usage(
                TimeRange {
                    start: now - Duration::hours(24),
                    end: now,
                },
                &ids,
            )
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|usage| (usage.account_id.clone(), usage))
            .collect::<HashMap<_, _>>();
        let providers = self.providers.clone();
        let quota_reads = accounts.iter().map(|account| {
            let rolling_usage = rolling_usage.remove(&account.account_id);
            let account_id = ProviderAccountId::new(account.account_id.clone()).ok();
            let provider = ProviderKind::new(account.provider_kind.clone())
                .ok()
                .and_then(|kind| providers.require(&kind).ok());
            async move {
                let (Some(account_id), Some(provider)) = (account_id, provider) else {
                    return None;
                };
                provider
                    .quota(ProviderQuotaRequest {
                        account_id,
                        refresh: false,
                        rolling_usage,
                    })
                    .await
                    .ok()
            }
        });
        let quotas = futures::future::join_all(quota_reads).await;
        for (account, quota) in accounts.iter_mut().zip(quotas) {
            if let Some(mut quota) = quota {
                quota.fill_missing_plan_type(&mut account.plan_type);
                quota.apply_limit_reached_display();
                account.quota_used_percent = quota.representative_used_percent();
                account.quota_window = quota.representative_window().cloned();
            }
        }
    }

    /// 补充当前套餐展示名称，逐条尽力把可校验的总额升级为完整分解；单条脏数据（非法 Provider kind、
    /// 不支持的来源或费用规则失败）只保留该条已存的总额，不影响整页返回
    async fn enrich_list_records(
        &self,
        records: &mut [crate::model::observability::UsageListRecord],
    ) {
        for record in records {
            record.provider_account_plan_type_display =
                record.provider_kind.as_deref().and_then(|provider| {
                    self.providers
                        .plan_type_display(provider, record.provider_account_plan_type.as_deref())
                });
            self.enrich_billing(
                &mut record.billing,
                record.provider_kind.as_deref(),
                |total| {
                    Some(ProviderBillingInput {
                        upstream_model_id: record.upstream_model_id.clone()?,
                        service_tier: record.service_tier.clone(),
                        input_tokens: record.input_tokens,
                        output_tokens: record.output_tokens,
                        cached_input_tokens: record.cached_input_tokens,
                        cache_write_input_tokens: record.cache_write_input_tokens,
                        total,
                    })
                },
            );
        }
    }

    /// 尽力补全单条记录的费用明细：可校验的总额升级为完整分解；已与账本核对的 Provider 原生记录
    /// 补上展示明细（不按当前价目重算）。非法 Provider kind、缺模型或规则失败时保留原值，只展示总额。
    fn enrich_billing(
        &self,
        billing: &mut Option<UsageBilling>,
        provider_kind: Option<&str>,
        input: impl FnOnce(CurrencyCost) -> Option<ProviderBillingInput>,
    ) {
        let Some(provider_kind) =
            provider_kind.and_then(|provider| ProviderKind::new(provider.to_owned()).ok())
        else {
            return;
        };
        match billing.as_mut() {
            Some(UsageBilling::Total { source, total })
                if matches!(source.as_str(), "calculated" | "provider_reported") =>
            {
                let Some(input) = input(total.clone()) else {
                    return;
                };
                if let Ok(Some(breakdown)) =
                    self.providers.calculated_billing(&provider_kind, &input)
                {
                    *billing = Some(UsageBilling::Calculated(Box::new(breakdown)));
                }
            }
            Some(UsageBilling::Recorded {
                total,
                metadata,
                detail,
                ..
            }) => {
                let Some(input) = input(total.clone()) else {
                    return;
                };
                if let Ok(found) =
                    self.providers
                        .recorded_billing_detail(&provider_kind, &input, metadata)
                {
                    *detail = found.map(Box::new);
                }
            }
            _ => {}
        }
    }

    fn enrich_detail_billing(&self, records: &mut [crate::model::observability::UsageRecord]) {
        for record in records {
            self.enrich_billing(
                &mut record.billing,
                record.provider_kind.as_deref(),
                |total| {
                    Some(ProviderBillingInput {
                        upstream_model_id: record.upstream_model_id.clone()?,
                        service_tier: record.service_tier.clone(),
                        input_tokens: record.input_tokens,
                        output_tokens: record.output_tokens,
                        cached_input_tokens: record.cached_input_tokens,
                        cache_write_input_tokens: record.cache_write_input_tokens,
                        total,
                    })
                },
            );
        }
    }
}

/// 与原型一致：包含当前未结束桶的最近 96 个十五分钟窗口，跨日不重置。
pub(super) fn health_timeline_range(now: DateTime<Utc>) -> Result<TimeRange, AdminError> {
    let slot_seconds = HEALTH_TIMELINE_SLOT_MINUTES * 60;
    let current =
        DateTime::from_timestamp(now.timestamp().div_euclid(slot_seconds) * slot_seconds, 0)
            .ok_or_else(|| AdminError::internal("时间超出支持范围"))?;
    Ok(TimeRange {
        start: current - Duration::minutes(95 * HEALTH_TIMELINE_SLOT_MINUTES),
        end: now,
    })
}

pub(super) fn health_timeline_at(
    records: &[RequestMetricPoint],
    now: DateTime<Utc>,
) -> Result<HealthTimeline, AdminError> {
    let start = health_timeline_range(now)?.start;
    let mut buckets = (0..96)
        .map(|index| {
            (
                start + Duration::minutes(HEALTH_TIMELINE_SLOT_MINUTES * index),
                RequestHealth::default(),
            )
        })
        .collect::<Vec<_>>();
    for record in records {
        if record.bucket_start < start || record.bucket_start >= now {
            continue;
        }
        let record_slot = start
            + Duration::minutes(
                (record.bucket_start - start)
                    .num_minutes()
                    .div_euclid(HEALTH_TIMELINE_SLOT_MINUTES)
                    * HEALTH_TIMELINE_SLOT_MINUTES,
            );
        if let Some((_, bucket)) = buckets
            .iter_mut()
            .find(|(bucket_start, _)| *bucket_start == record_slot)
        {
            bucket.add_metrics(&record.metrics);
        }
    }

    let totals = buckets
        .iter()
        .fold(RequestHealth::default(), |mut totals, (_, bucket)| {
            totals.add_window(*bucket);
            totals
        });
    Ok(HealthTimeline {
        reliability_percent: health_reliability(totals),
        status: health_status(totals, false),
        success_requests: totals.success_requests,
        failed_requests: totals.failed_requests,
        cancelled_requests: totals.cancelled_requests,
        incomplete_requests: totals.incomplete_requests,
        caller_error_requests: totals.caller_error_requests,
        points: buckets
            .into_iter()
            .map(|(bucket_start, bucket)| HealthTimelinePoint {
                bucket_start,
                status: health_status(bucket, false),
                reliability_percent: health_reliability(bucket),
                success_requests: bucket.success_requests,
                failed_requests: bucket.failed_requests,
                cancelled_requests: bucket.cancelled_requests,
                incomplete_requests: bucket.incomplete_requests,
                caller_error_requests: bucket.caller_error_requests,
            })
            .collect(),
    })
}

fn trend(
    kind: TrendKind,
    points: Vec<RequestMetricPoint>,
    analytics: crate::model::analytics::AnalyticsMetadata,
) -> Result<Trend, AdminError> {
    let mut metrics = RequestMetrics::default();
    let mut coverage = CostCoverage::default();
    let mut costs = BTreeMap::<String, DecimalAmount>::new();
    for point in &points {
        add_request_metrics(&mut metrics, &point.metrics);
        coverage.provider_reported_count = coverage
            .provider_reported_count
            .saturating_add(point.cost_coverage.provider_reported_count);
        coverage.calculated_count = coverage
            .calculated_count
            .saturating_add(point.cost_coverage.calculated_count);
        coverage.partial_count = coverage
            .partial_count
            .saturating_add(point.cost_coverage.partial_count);
        coverage.unavailable_count = coverage
            .unavailable_count
            .saturating_add(point.cost_coverage.unavailable_count);
        coverage.not_billable_count = coverage
            .not_billable_count
            .saturating_add(point.cost_coverage.not_billable_count);
        for cost in &point.costs {
            if let Some(amount) = costs.get_mut(&cost.currency) {
                *amount = amount
                    .checked_add(&cost.amount)
                    .ok_or_else(|| AdminError::internal("成本聚合结果超出数值范围"))?;
            } else {
                costs.insert(cost.currency.clone(), cost.amount.clone());
            }
        }
    }
    let average_latency_ms = average(metrics.latency_sum_ms, metrics.latency_count);
    let health = RequestHealth::from_metrics(&metrics);
    let error_count = health.non_success_requests();
    let success_rate = health.success_ratio();
    let cache_hit_request_rate = ratio(
        metrics.cache_hit_request_count,
        metrics.cache_eligible_request_count,
    );
    let peak_first_token_p95_ms = points
        .iter()
        .filter_map(|point| point.metrics.first_token_latency_percentiles.p95_ms)
        .map(|value| value.as_f64())
        .reduce(f64::max);
    let peak_first_text_p95_ms = points
        .iter()
        .filter_map(|point| point.metrics.first_text_latency_percentiles.p95_ms)
        .map(|value| value.as_f64())
        .reduce(f64::max);
    let peak_latency_p95_ms = points
        .iter()
        .filter_map(|point| point.metrics.latency_percentiles.p95_ms)
        .map(|value| value.as_f64())
        .reduce(f64::max);
    let minimum_output_throughput_p50 = points
        .iter()
        .filter_map(|point| point.metrics.output_throughput_p50)
        .min();
    Ok(Trend {
        analytics,
        kind,
        points: points.into_iter().map(trend_point).collect(),
        summary: TrendSummary {
            request_count: metrics.request_count,
            input_tokens: metrics.input_tokens,
            output_tokens: metrics.output_tokens,
            cached_input_tokens: metrics.cached_input_tokens,
            total_tokens: metrics.total_tokens,
            error_count,
            average_latency_ms,
            max_latency_ms: metrics.max_latency_ms,
            min_latency_ms: metrics.min_latency_ms,
            peak_first_token_p95_ms,
            peak_first_text_p95_ms,
            peak_latency_p95_ms,
            minimum_output_throughput_p50,
            success_rate,
            cache_hit_request_rate,
            costs: costs
                .into_iter()
                .map(|(currency, amount)| CurrencyCost { currency, amount })
                .collect(),
            cost_coverage: coverage,
        },
    })
}

fn trend_point(point: RequestMetricPoint) -> TrendPoint {
    let health = RequestHealth::from_metrics(&point.metrics);
    TrendPoint {
        bucket_start: point.bucket_start,
        granularity: point.granularity,
        error_count: health.non_success_requests(),
        average_latency_ms: average(point.metrics.latency_sum_ms, point.metrics.latency_count),
        average_first_token_latency_ms: average(
            point.metrics.first_token_latency_sum_ms,
            point.metrics.first_token_latency_count,
        ),
        average_first_text_latency_ms: average(
            point.metrics.first_text_latency_sum_ms,
            point.metrics.first_text_latency_count,
        ),
        cached_token_rate: ratio(
            point.metrics.cache_rate_cached_input_tokens,
            point.metrics.cache_rate_input_tokens,
        ),
        cache_hit_request_rate: ratio(
            point.metrics.cache_hit_request_count,
            point.metrics.cache_eligible_request_count,
        ),
        success_rate: health.success_ratio(),
        metrics: point.metrics,
        cost_coverage: point.cost_coverage,
        costs: point.costs,
    }
}

fn dashboard_period_metrics<'a>(
    metrics: impl IntoIterator<Item = &'a RequestMetrics>,
) -> DashboardPeriodMetrics {
    let mut result = DashboardPeriodMetrics::default();
    let mut cache_rate_input_tokens = 0_u64;
    let mut cache_rate_cached_input_tokens = 0_u64;
    for metrics in metrics {
        result.request_count = result.request_count.saturating_add(metrics.request_count);
        result.input_tokens = result.input_tokens.saturating_add(metrics.input_tokens);
        result.output_tokens = result.output_tokens.saturating_add(metrics.output_tokens);
        result.cached_input_tokens = result
            .cached_input_tokens
            .saturating_add(metrics.cached_input_tokens);
        result.total_tokens = result.total_tokens.saturating_add(metrics.total_tokens);
        cache_rate_input_tokens =
            cache_rate_input_tokens.saturating_add(metrics.cache_rate_input_tokens);
        cache_rate_cached_input_tokens =
            cache_rate_cached_input_tokens.saturating_add(metrics.cache_rate_cached_input_tokens);
    }
    result.cached_token_rate = ratio(cache_rate_cached_input_tokens, cache_rate_input_tokens);
    result.observed_cached_token_rate = result.cached_token_rate;
    result
}

fn add_request_metrics(total: &mut RequestMetrics, value: &RequestMetrics) {
    total.request_count = total.request_count.saturating_add(value.request_count);
    total.success_count = total.success_count.saturating_add(value.success_count);
    total.failure_count = total.failure_count.saturating_add(value.failure_count);
    total.cancelled_count = total.cancelled_count.saturating_add(value.cancelled_count);
    total.incomplete_count = total
        .incomplete_count
        .saturating_add(value.incomplete_count);
    total.caller_error_count = total
        .caller_error_count
        .saturating_add(value.caller_error_count);
    total.input_tokens = total.input_tokens.saturating_add(value.input_tokens);
    total.output_tokens = total.output_tokens.saturating_add(value.output_tokens);
    total.cached_input_tokens = total
        .cached_input_tokens
        .saturating_add(value.cached_input_tokens);
    total.cache_write_input_tokens = total
        .cache_write_input_tokens
        .saturating_add(value.cache_write_input_tokens);
    total.reasoning_output_tokens = total
        .reasoning_output_tokens
        .saturating_add(value.reasoning_output_tokens);
    total.total_tokens = total.total_tokens.saturating_add(value.total_tokens);
    total.first_token_latency_sum_ms = total
        .first_token_latency_sum_ms
        .saturating_add(value.first_token_latency_sum_ms);
    total.first_token_latency_count = total
        .first_token_latency_count
        .saturating_add(value.first_token_latency_count);
    total.first_text_latency_sum_ms = total
        .first_text_latency_sum_ms
        .saturating_add(value.first_text_latency_sum_ms);
    total.first_text_latency_count = total
        .first_text_latency_count
        .saturating_add(value.first_text_latency_count);
    total.cache_rate_input_tokens = total
        .cache_rate_input_tokens
        .saturating_add(value.cache_rate_input_tokens);
    total.cache_rate_cached_input_tokens = total
        .cache_rate_cached_input_tokens
        .saturating_add(value.cache_rate_cached_input_tokens);
    total.cache_rate_sample_count = total
        .cache_rate_sample_count
        .saturating_add(value.cache_rate_sample_count);
    total.latency_sum_ms = total.latency_sum_ms.saturating_add(value.latency_sum_ms);
    total.latency_count = total.latency_count.saturating_add(value.latency_count);
    total.min_latency_ms = match (total.min_latency_ms, value.min_latency_ms) {
        (Some(left), Some(right)) => Some(left.min(right)),
        (left, right) => left.or(right),
    };
    total.max_latency_ms = match (total.max_latency_ms, value.max_latency_ms) {
        (Some(left), Some(right)) => Some(left.max(right)),
        (left, right) => left.or(right),
    };
    total.cache_eligible_request_count = total
        .cache_eligible_request_count
        .saturating_add(value.cache_eligible_request_count);
    total.cache_hit_request_count = total
        .cache_hit_request_count
        .saturating_add(value.cache_hit_request_count);
}

fn average(sum: u64, count: u64) -> Option<u64> {
    (count > 0).then(|| sum / count)
}

fn ratio(numerator: u64, denominator: u64) -> Option<f64> {
    (denominator > 0).then(|| numerator as f64 / denominator as f64)
}

fn rate_or_zero(numerator: u64, denominator: u64) -> f64 {
    ratio(numerator, denominator).unwrap_or(0.0)
}

fn health_status(bucket: RequestHealth, is_future: bool) -> HealthStatus {
    let eligible_requests = bucket.eligible_requests();
    if is_future {
        HealthStatus::Future
    } else if eligible_requests == 0 {
        HealthStatus::NoData
    } else if bucket.success_requests == 0
        && bucket.non_success_requests() >= HEALTH_TIMELINE_UNAVAILABLE_FAILURE_THRESHOLD
    {
        HealthStatus::Unavailable
    } else if eligible_requests < HEALTH_TIMELINE_MIN_SAMPLE_SIZE {
        HealthStatus::LowSample
    } else if health_reliability(bucket)
        .is_some_and(|reliability| reliability < HEALTH_TIMELINE_STABLE_RELIABILITY)
    {
        HealthStatus::Unstable
    } else {
        HealthStatus::Stable
    }
}

fn health_reliability(bucket: RequestHealth) -> Option<f64> {
    bucket.success_rate()
}
