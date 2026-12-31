//! 统一账号目录与原生 Provider 分派

mod reset_credit_automation;
mod reset_credit_redemptions;
mod warmup;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use async_trait::async_trait;
use chrono::{Duration, Utc};
use futures::StreamExt as _;
use gateway_core::{
    account::ProviderAccountId,
    engine::probe::{AccountProbe, AccountProbeRequest, AccountProbeTarget},
    routing::{ProviderKind, UpstreamModelId},
    runtime::SnapshotControl,
};

use crate::{
    model::{
        AdminError, MutationContext,
        accounts::{
            AccountActivityDay, AccountConnectionTestEvent, AccountConnectionTestEventStream,
            AccountListQuery, AccountLocalActivity, AccountPageItem, AccountUpdateResult,
            AccountUsage, AccountUsageWindowQuery, AccountsUpdateResult, BatchUpdateAccounts,
            UpdateAccount,
        },
        observability::TimeRange,
        provider_credentials::{
            AccountBasicProfile, AccountDirectoryItem, AccountDirectoryPage, AccountExportBundle,
            AccountPersonalInfo, AccountRefreshResult, AccountUsagePeriod,
            ConsumeProviderResetCredit, PrepareCredentialRefresh, ProviderModelCatalogDocument,
            ProviderModels, ProviderProfileAvatar, ProviderQuota, ProviderQuotaReadRequest,
            ProviderQuotaRequest, ProviderQuotaWindow, ProviderResetCreditResult,
            ProviderResetCredits, QuotaLocalUsageAttribution,
        },
        quota_forecast::{
            AccountQuotaForecastReport, account_quota_forecasts, quota_forecast_source_windows,
        },
        quota_forecast_sampling::{QuotaForecastPoint, select_forecast_sample},
    },
    ports::{
        provider::ProviderAdminRegistry,
        store::{AccountRuntimeStore, AccountStore},
    },
};

use super::{
    commit_credential_refresh, map_provider_error, map_store_error, publish_committed,
    validate_prepared_rotation,
};

const CONNECTION_TEST_INPUT: &str = "Reply with exactly OK.";

/// 统一账号页消费的服务
#[async_trait]
pub trait AccountsService: Send + Sync {
    /// 监督任务刷新支持订阅查询的账号，不刷新凭据或修改账号可用性。
    async fn refresh_subscription_observations(&self) -> Result<(), AdminError>;

    async fn pending_reset_credit_redemption(
        &self,
        _account_id: ProviderAccountId,
    ) -> Result<Option<crate::model::provider_credentials::ResetCreditRedemption>, AdminError> {
        Ok(None)
    }

    async fn resolve_reset_credit_redemption(
        &self,
        _context: &MutationContext,
        _command: ConsumeProviderResetCredit,
    ) -> Result<(), AdminError> {
        Err(AdminError::invalid("当前账号不支持手动核对重置结果"))
    }

    async fn warmup_claude_accounts(&self, _model: &str) -> Result<(), AdminError> {
        Err(AdminError::invalid("账号预热不可用"))
    }

    async fn concurrency(
        &self,
        account_id: ProviderAccountId,
        page: u32,
        page_size: u32,
    ) -> Result<crate::model::accounts::AccountConcurrencyPage, AdminError>;

    async fn list(&self, query: AccountListQuery) -> Result<AccountDirectoryPage, AdminError>;

    async fn export(
        &self,
        context: &MutationContext,
        account_ids: Vec<ProviderAccountId>,
    ) -> Result<AccountExportBundle, AdminError>;

    async fn refresh(
        &self,
        context: &MutationContext,
        account_id: ProviderAccountId,
    ) -> Result<AccountRefreshResult, AdminError>;

    async fn recover(
        &self,
        context: &MutationContext,
        account_id: ProviderAccountId,
    ) -> Result<AccountRefreshResult, AdminError>;

    async fn update(
        &self,
        context: &MutationContext,
        command: UpdateAccount,
    ) -> Result<AccountUpdateResult, AdminError>;

    async fn batch_update(
        &self,
        context: &MutationContext,
        command: BatchUpdateAccounts,
    ) -> Result<AccountsUpdateResult, AdminError>;

    async fn account_configuration(
        &self,
        _account_id: &ProviderAccountId,
    ) -> Result<Option<crate::model::provider_credentials::ProviderDocument>, AdminError> {
        Ok(None)
    }

    async fn quota(
        &self,
        account_id: &ProviderAccountId,
        refresh: bool,
    ) -> Result<AccountDirectoryItem, AdminError>;

    async fn quota_forecast(
        &self,
        account_id: &ProviderAccountId,
    ) -> Result<AccountQuotaForecastReport, AdminError>;

    async fn personal_info(
        &self,
        _account_id: &ProviderAccountId,
    ) -> Result<AccountPersonalInfo, AdminError> {
        Err(AdminError::invalid("该服务商不支持个人信息查询"))
    }

    async fn local_activity(
        &self,
        _account_id: &ProviderAccountId,
    ) -> Result<AccountLocalActivity, AdminError> {
        Err(AdminError::invalid("该账号不支持本地活动统计"))
    }

    async fn profile_avatar(
        &self,
        _account_id: &ProviderAccountId,
    ) -> Result<ProviderProfileAvatar, AdminError> {
        Err(AdminError::invalid("该服务商不支持账号头像"))
    }

    async fn reset_credit_automation_status(
        &self,
        _account_id: ProviderAccountId,
    ) -> Result<crate::model::reset_credit_automation::ResetCreditAutomationStatus, AdminError>
    {
        Err(AdminError::invalid("账号不支持自动重置卡"))
    }
    async fn set_reset_credit_automation(
        &self,
        _context: &MutationContext,
        _account_id: ProviderAccountId,
        _enabled: bool,
    ) -> Result<crate::model::reset_credit_automation::ResetCreditAutomationStatus, AdminError>
    {
        Err(AdminError::invalid("账号不支持自动重置卡"))
    }
    async fn reconcile_reset_credit_automation(
        &self,
        _account_id: ProviderAccountId,
    ) -> Result<(), AdminError> {
        Err(AdminError::invalid("账号不支持自动重置卡"))
    }

    async fn reset_credits(
        &self,
        _context: &MutationContext,
        _account_id: ProviderAccountId,
    ) -> Result<ProviderResetCredits, AdminError> {
        Err(AdminError::invalid("该服务商不支持额度重置"))
    }

    async fn consume_reset_credit(
        &self,
        _context: &MutationContext,
        _command: ConsumeProviderResetCredit,
    ) -> Result<ProviderResetCreditResult, AdminError> {
        Err(AdminError::invalid("该服务商不支持额度重置"))
    }

    async fn models(
        &self,
        account_id: &ProviderAccountId,
        refresh: bool,
    ) -> Result<ProviderModels, AdminError>;

    async fn model_catalog_document(
        &self,
        account_id: &ProviderAccountId,
    ) -> Result<ProviderModelCatalogDocument, AdminError>;

    async fn test_connection(
        &self,
        target: AccountProbeTarget,
        upstream_model: UpstreamModelId,
    ) -> Result<AccountConnectionTestEventStream, AdminError>;
}

pub(crate) struct DefaultAccountsService {
    accounts: Arc<dyn AccountStore>,
    account_runtime: Arc<dyn AccountRuntimeStore>,
    settings: Arc<dyn crate::ports::store::SettingsStore>,
    timezone: gateway_core::time::DeploymentTimeZone,
    providers: ProviderAdminRegistry,
    snapshot: Arc<dyn SnapshotControl>,
    probe: Arc<dyn AccountProbe>,
    reset_credit_locks:
        Arc<futures::lock::Mutex<BTreeMap<ProviderAccountId, Arc<futures::lock::Mutex<()>>>>>,
}

impl DefaultAccountsService {
    #[must_use]
    pub(crate) fn new(
        accounts: Arc<dyn AccountStore>,
        account_runtime: Arc<dyn AccountRuntimeStore>,
        settings: Arc<dyn crate::ports::store::SettingsStore>,
        timezone: gateway_core::time::DeploymentTimeZone,
        providers: ProviderAdminRegistry,
        snapshot: Arc<dyn SnapshotControl>,
        probe: Arc<dyn AccountProbe>,
    ) -> Self {
        Self {
            accounts,
            account_runtime,
            settings,
            timezone,
            providers,
            snapshot,
            probe,
            reset_credit_locks: Arc::new(futures::lock::Mutex::new(BTreeMap::new())),
        }
    }

    async fn reset_credit_lock(
        &self,
        account_id: &ProviderAccountId,
    ) -> Arc<futures::lock::Mutex<()>> {
        let mut locks = self.reset_credit_locks.lock().await;
        Arc::clone(
            locks
                .entry(account_id.clone())
                .or_insert_with(|| Arc::new(futures::lock::Mutex::new(()))),
        )
    }

    async fn read_quotas(
        &self,
        items: &[&crate::model::accounts::AccountRecord],
        rolling_usage: &BTreeMap<String, AccountUsage>,
    ) -> Vec<ProviderQuota> {
        let providers = &self.providers;
        let mut groups = BTreeMap::<_, Vec<usize>>::new();
        for (index, item) in items.iter().enumerate() {
            groups.entry(&item.provider_kind).or_default().push(index);
        }
        let batches = groups.into_iter().map(|(kind, indices)| async move {
            let provider = match providers.require(kind) {
                Ok(provider) => provider,
                Err(error) => {
                    tracing::warn!(
                        provider = %kind,
                        error = %error,
                        "account directory provider is not registered; showing empty quota"
                    );
                    return Vec::new();
                }
            };
            let requests = indices
                .iter()
                .map(|&index| {
                    let account = items[index];
                    ProviderQuotaReadRequest {
                        account,
                        rolling_usage: rolling_usage.get(&account.id),
                    }
                })
                .collect::<Vec<_>>();
            let results = provider.read_quotas(&requests).await;
            if results.len() != indices.len() {
                tracing::warn!(
                    provider = %kind,
                    expected = indices.len(),
                    actual = results.len(),
                    "account directory quota batch has invalid length; showing empty quota"
                );
                return Vec::new();
            }
            indices
                .into_iter()
                .zip(results)
                .map(|(index, result)| {
                    let quota = result.unwrap_or_else(|error| {
                        tracing::warn!(
                            account_id = %items[index].id,
                            error = %error,
                            "account directory quota projection failed; showing empty quota"
                        );
                        empty_quota()
                    });
                    (index, quota)
                })
                .collect::<Vec<_>>()
        });
        // Provider 可独立完成，回填原页顺序并保留未注册或失败账号的位置
        let mut quotas = vec![empty_quota(); items.len()];
        for (index, quota) in futures::future::join_all(batches)
            .await
            .into_iter()
            .flatten()
        {
            quotas[index] = quota;
        }
        quotas
    }

    async fn load_account(
        &self,
        account_id: &ProviderAccountId,
    ) -> Result<AccountPageItem, AdminError> {
        let runtime = self
            .account_runtime
            .account_runtime(&[account_id.as_str().to_owned()])
            .await
            .map_err(|error| map_store_error(error, "account runtime"))?;
        self.accounts
            .load_account(account_id.as_str(), runtime)
            .await
            .map_err(|error| map_store_error(error, "provider account"))?
            .ok_or_else(|| AdminError::not_found("服务商账号不存在"))
    }

    async fn provider_for_account(
        &self,
        account_id: &ProviderAccountId,
    ) -> Result<
        (
            AccountPageItem,
            std::sync::Arc<dyn crate::ports::provider::ProviderAdmin>,
        ),
        AdminError,
    > {
        let item = self.load_account(account_id).await?;
        let provider = self
            .providers
            .require(&item.account.provider_kind)
            .map_err(|error| map_provider_error(error, "provider account"))?;
        Ok((item, provider))
    }

    async fn attach_quota_local_usage(
        &self,
        accounts: &[AccountPageItem],
        quotas: &mut [ProviderQuota],
    ) -> Result<(), AdminError> {
        let windows = accounts
            .iter()
            .zip(quotas.iter())
            .flat_map(|(item, quota)| {
                quota
                    .windows
                    .iter()
                    .filter(|window| window.local_usage.is_none())
                    .filter_map(|window| quota_usage_window(&item.account.id, window))
            })
            .collect::<Vec<_>>();
        if windows.is_empty() {
            return Ok(());
        }
        let usage_by_window = self
            .accounts
            .load_account_usage_by_windows(&windows)
            .await
            .map_err(|error| map_store_error(error, "quota window usage"))?
            .into_iter()
            .map(|result| ((result.account_id, result.key), result.usage))
            .collect::<BTreeMap<_, _>>();
        for (item, quota) in accounts.iter().zip(quotas) {
            for window in &mut quota.windows {
                if window.local_usage.is_none()
                    && window.local_usage_attribution == QuotaLocalUsageAttribution::AccountWide
                {
                    let key = (item.account.id.clone(), window.key.clone());
                    if let Some(usage) = usage_by_window.get(&key) {
                        window.local_usage = Some(usage.clone());
                    }
                }
            }
        }
        Ok(())
    }

    async fn load_api_key_usage(
        &self,
        accounts: &[AccountPageItem],
    ) -> Result<BTreeMap<String, AccountUsage>, AdminError> {
        let now = Utc::now();
        let mut usage = BTreeMap::new();
        // API Key 没有原生额度周期，展示账号创建以来的真实累计用量。
        let windows = accounts
            .iter()
            .filter(|item| item.account.authentication_kind == "api_key")
            .map(|item| AccountUsageWindowQuery {
                account_id: item.account.id.clone(),
                key: "account-lifetime".to_owned(),
                range: TimeRange {
                    start: item.account.created_at,
                    end: now,
                },
            })
            .collect::<Vec<_>>();
        if windows.is_empty() {
            return Ok(usage);
        }
        usage.extend(
            self.accounts
                .load_account_usage_by_windows(&windows)
                .await
                .map_err(|error| map_store_error(error, "API Key account usage"))?
                .into_iter()
                .map(|result| (result.account_id, result.usage)),
        );
        Ok(usage)
    }

    async fn load_directory_item(
        &self,
        account_id: &ProviderAccountId,
        refresh_quota: bool,
    ) -> Result<AccountDirectoryItem, AdminError> {
        let (stored, provider) = self.provider_for_account(account_id).await?;
        let account = &stored.account;
        let now = Utc::now();
        let rolling_range = TimeRange {
            start: now - Duration::hours(24),
            end: now,
        };
        let ids = vec![account.id.clone()];
        let rolling_usage = self
            .accounts
            .load_account_usage(rolling_range, &ids)
            .await
            .map_err(|error| map_store_error(error, "rolling account usage"))?;
        let rolling_usage = rolling_usage.into_iter().next();
        let mut quota = match provider
            .quota(ProviderQuotaRequest {
                account_id: account_id.clone(),
                refresh: refresh_quota,
                rolling_usage: rolling_usage.clone(),
            })
            .await
        {
            Ok(quota) => quota,
            // 凭据更新后的账号投影不要求 Provider 提供额度；显式刷新仍须支持该操作
            Err(error)
                if !refresh_quota
                    && error.kind()
                        == crate::ports::provider::ProviderAdminErrorKind::Unsupported =>
            {
                empty_quota()
            }
            Err(error) => return Err(map_provider_error(error, "provider quota")),
        };
        let mut stored = if refresh_quota {
            self.load_account(account_id).await?
        } else {
            stored
        };
        self.attach_quota_local_usage(
            std::slice::from_ref(&stored),
            std::slice::from_mut(&mut quota),
        )
        .await?;
        let usage = self
            .load_api_key_usage(std::slice::from_ref(&stored))
            .await?
            .remove(&stored.account.id)
            .or_else(|| {
                quota
                    .usage_window()
                    .and_then(|(window, _)| window.local_usage.clone())
            });
        let subscription = self
            .accounts
            .load_subscription_observations(&[&stored.account])
            .await
            .map_err(|error| map_store_error(error, "account subscription"))?
            .remove(&stored.account.id);
        Ok(AccountDirectoryItem {
            credential_configuration: None,
            subscription,
            recent: stored.recent,
            capacity: stored.capacity,
            capabilities: provider
                .account_capabilities(account_id, &stored.account.authentication_kind),
            plan_type_display: self.providers.resolve_account_plan(
                stored.account.provider_kind.as_str(),
                &mut stored.account.plan_type,
                Some(&quota),
            ),
            projection: stored.projection,
            usage,
            account: stored.account,
            quota,
        })
    }
}

#[async_trait]
impl AccountsService for DefaultAccountsService {
    async fn refresh_subscription_observations(&self) -> Result<(), AdminError> {
        let accounts = self
            .accounts
            .load_quota_query_accounts(None)
            .await
            .map_err(|error| map_store_error(error, "subscription accounts"))?;
        let mut failed = 0_u64;
        for account in accounts.into_iter().filter(|account| account.enabled) {
            let id = ProviderAccountId::new(account.id.clone()).expect("stored account identity");
            let provider = self
                .providers
                .require(&account.provider_kind)
                .map_err(|error| map_provider_error(error, "subscription provider"))?;
            if !provider
                .account_capabilities(&id, &account.authentication_kind)
                .subscription
            {
                continue;
            }
            match provider.subscription(&id).await {
                Ok(Some(subscription)) => {
                    self.accounts
                        .save_subscription_observation(&account, &subscription)
                        .await
                        .map_err(|error| map_store_error(error, "account subscription"))?;
                }
                Ok(None) => {}
                Err(error) => {
                    // 单账号查询失败保留上次成功观测，不阻止其他账号续费后的观测更新。
                    tracing::warn!(account_id = %id, error_kind = ?error.kind(), "account subscription refresh failed");
                    failed += 1;
                }
            }
        }
        if failed > 0 {
            return Err(AdminError::bad_gateway(format!(
                "{failed} 个账号的订阅刷新失败，保留最近成功观测"
            )));
        }
        Ok(())
    }

    async fn pending_reset_credit_redemption(
        &self,
        account_id: ProviderAccountId,
    ) -> Result<Option<crate::model::provider_credentials::ResetCreditRedemption>, AdminError> {
        let (_, provider) = self.provider_for_account(&account_id).await?;
        if !provider.reset_credit_requires_tracking() {
            return Ok(None);
        }
        self.accounts
            .reset_credit_redemption(account_id.as_str(), None)
            .await
            .map_err(|error| map_store_error(error, "reset-credit redemption"))
    }

    async fn resolve_reset_credit_redemption(
        &self,
        _context: &MutationContext,
        command: ConsumeProviderResetCredit,
    ) -> Result<(), AdminError> {
        self.resolve_manual_redemption(command).await
    }
    async fn warmup_claude_accounts(&self, model: &str) -> Result<(), AdminError> {
        self.warmup_claude(model).await
    }

    async fn concurrency(
        &self,
        account_id: ProviderAccountId,
        page: u32,
        page_size: u32,
    ) -> Result<crate::model::accounts::AccountConcurrencyPage, AdminError> {
        let offset = page
            .checked_sub(1)
            .and_then(|page| page.checked_mul(page_size))
            .filter(|_| (1..=100).contains(&page_size))
            .ok_or_else(|| AdminError::invalid("并发明细分页参数无效"))?;
        if !self
            .accounts
            .account_exists(account_id.as_str())
            .await
            .map_err(|error| map_store_error(error, "account concurrency"))?
        {
            return Err(AdminError::not_found("账号不存在"));
        }
        self.account_runtime
            .account_concurrency(account_id.as_str(), u64::from(offset), page_size)
            .await
            .map_err(|error| map_store_error(error, "account concurrency"))
    }

    async fn list(&self, mut query: AccountListQuery) -> Result<AccountDirectoryPage, AdminError> {
        let providers = &self.providers;
        let quota_accounts = self
            .accounts
            .load_quota_query_accounts(query.provider_kind.as_ref())
            .await
            .map_err(|error| map_store_error(error, "account quota query"))?;
        let quota_refs = quota_accounts.iter().collect::<Vec<_>>();
        let quota_observations = self.read_quotas(&quota_refs, &BTreeMap::new()).await;
        let observed_at = Utc::now();
        // 与额度单元格共用 Provider 的有效窗口投影；未知和已重置窗口不记作 0%。
        // 在数据库筛选、排序和分页之前传入完整平台范围，避免只统计当前页。
        query.quota_used_bps = quota_accounts
            .iter()
            .zip(quota_observations.iter())
            .filter_map(|(account, quota)| {
                let id =
                    ProviderAccountId::new(account.id.clone()).expect("stored account identity");
                let supports_quota = providers
                    .require(&account.provider_kind)
                    .map(|provider| {
                        provider
                            .account_capabilities(&id, &account.authentication_kind)
                            .quota
                    })
                    .unwrap_or(false);
                if !supports_quota {
                    return None;
                }
                let used = quota
                    .windows
                    .iter()
                    .filter(|window| window.reset_at.is_none_or(|reset| reset > observed_at))
                    .filter_map(|window| window.used_percent)
                    .filter(|percent| percent.is_finite())
                    .max_by(f64::total_cmp)
                    .map(|percent| (percent * 100.0).floor() as u32);
                Some((account.id.clone(), used))
            })
            .collect();
        let mut quota_by_account = quota_accounts
            .into_iter()
            .zip(quota_observations)
            .map(|(account, quota)| (account.id, (account.updated_at, quota)))
            .collect::<BTreeMap<_, _>>();
        let runtime = self
            .account_runtime
            .active_rate_limits()
            .await
            .map_err(|error| map_store_error(error, "account runtime"))?;
        let (page, mut configurations) = self
            .accounts
            .list_accounts_with_configurations(query, runtime)
            .await
            .map_err(|error| map_store_error(error, "account directory"))?;
        let now = Utc::now();
        let rolling_range = TimeRange {
            start: now - Duration::hours(24),
            end: now,
        };
        let ids = page
            .items
            .iter()
            .map(|item| item.account.id.clone())
            .collect::<Vec<_>>();
        // 只读取当前页的租约占用；观测失败不能把账号误报为空闲或拖垮目录
        let in_flight = if ids.is_empty() {
            None
        } else {
            match self.account_runtime.account_runtime(&ids).await {
                Ok(runtime) => runtime.in_flight,
                Err(error) => {
                    tracing::warn!(error = %error, "account capacity projection is unavailable");
                    None
                }
            }
        };
        let quota_refs = page
            .items
            .iter()
            .map(|item| &item.account)
            .filter(|account| {
                quota_by_account
                    .get(&account.id)
                    .is_none_or(|(version, _)| *version != account.updated_at)
            })
            .collect::<Vec<_>>();
        let quota_ids = quota_refs
            .iter()
            .map(|account| account.id.clone())
            .collect::<Vec<_>>();
        let rolling_usage = if quota_ids.is_empty() {
            Vec::new()
        } else {
            self.accounts
                .load_account_usage(rolling_range, &quota_ids)
                .await
                .map_err(|error| map_store_error(error, "rolling account usage"))?
        };
        let rolling_usage = rolling_usage
            .into_iter()
            .map(|usage| (usage.account_id.clone(), usage))
            .collect::<BTreeMap<_, _>>();
        let mut fresh_quotas = self
            .read_quotas(&quota_refs, &rolling_usage)
            .await
            .into_iter();
        // 筛选和单元格复用同次额度投影；本地用量随后按真实窗口补充，账号版本变化才重读。
        let mut quotas = page
            .items
            .iter()
            .map(|item| match quota_by_account.remove(&item.account.id) {
                Some((version, quota)) if version == item.account.updated_at => quota,
                _ => fresh_quotas
                    .next()
                    .expect("quota reads match changed accounts"),
            })
            .collect::<Vec<_>>();
        self.attach_quota_local_usage(&page.items, &mut quotas)
            .await?;
        let mut api_key_usage = self.load_api_key_usage(&page.items).await?;
        let mut subscriptions = self
            .accounts
            .load_subscription_observations(
                &page
                    .items
                    .iter()
                    .map(|item| &item.account)
                    .collect::<Vec<_>>(),
            )
            .await
            .map_err(|error| map_store_error(error, "account subscriptions"))?;
        let items = page
            .items
            .into_iter()
            .zip(quotas)
            .map(|(mut item, quota)| {
                let id = ProviderAccountId::new(item.account.id.clone())
                    .map_err(|_| AdminError::invalid("服务商账号 ID 不合法"))?;
                let (capabilities, credential_configuration) = providers
                    .require(&item.account.provider_kind)
                    .map(|provider| {
                        let kind = &item.account.authentication_kind;
                        let configuration = configurations
                            .remove(&item.account.id)
                            .and_then(|fields| provider.listed_account_configuration(kind, fields));
                        (provider.account_capabilities(&id, kind), configuration)
                    })
                    .unwrap_or_default();
                let usage = api_key_usage.remove(&item.account.id).or_else(|| {
                    quota
                        .usage_window()
                        .and_then(|(window, _)| window.local_usage.clone())
                });
                Ok(AccountDirectoryItem {
                    credential_configuration,
                    subscription: subscriptions.remove(&item.account.id),
                    recent: item.recent,
                    capacity: crate::model::accounts::AccountCapacity {
                        used_slots: in_flight
                            .as_ref()
                            .map(|counts| counts.get(&item.account.id).copied().unwrap_or(0)),
                        ..item.capacity
                    },
                    capabilities,
                    plan_type_display: providers.resolve_account_plan(
                        item.account.provider_kind.as_str(),
                        &mut item.account.plan_type,
                        Some(&quota),
                    ),
                    usage,
                    account: item.account,
                    projection: item.projection,
                    quota,
                })
            })
            .collect::<Result<Vec<_>, AdminError>>()?;
        Ok(AccountDirectoryPage {
            exhausting_unknown: page.exhausting_unknown,
            exhausting: page.exhausting,
            config_revision: page.config_revision,
            items,
            total: page.total,
            summary: page.summary,
        })
    }

    async fn export(
        &self,
        context: &MutationContext,
        account_ids: Vec<ProviderAccountId>,
    ) -> Result<AccountExportBundle, AdminError> {
        let providers = &self.providers;
        if account_ids.is_empty() || account_ids.len() > 200 {
            return Err(AdminError::invalid("账号导出数量必须在 1 到 200 之间"));
        }
        let exported_ids = account_ids.clone();
        let mut grouped = BTreeMap::<ProviderKind, Vec<ProviderAccountId>>::new();
        for account_id in account_ids {
            let account = self.load_account(&account_id).await?;
            grouped
                .entry(account.account.provider_kind)
                .or_default()
                .push(account_id);
        }
        if grouped.values().any(|ids| {
            let unique = ids.iter().collect::<std::collections::BTreeSet<_>>();
            unique.len() != ids.len()
        }) {
            return Err(AdminError::invalid("账号导出列表包含重复 ID"));
        }
        // 混选时先确认全部 Provider 已注册，拒绝路径不读取任何一组明文凭据
        let export_groups = grouped
            .into_iter()
            .map(|(provider_kind, ids)| {
                let provider = providers
                    .require(&provider_kind)
                    .map_err(|error| map_provider_error(error, "provider account export"))?;
                Ok((provider_kind, provider, ids))
            })
            .collect::<Result<Vec<_>, AdminError>>()?;
        let mut documents = Vec::with_capacity(export_groups.len());
        for (provider_kind, provider, ids) in export_groups {
            let credentials = self
                .accounts
                .load_credentials_for_export(&provider_kind, &ids)
                .await
                .map_err(|error| map_store_error(error, "provider account export"))?;
            documents.push(
                provider
                    .export_credentials(credentials)
                    .await
                    .map_err(|error| map_provider_error(error, "provider account export"))?,
            );
        }
        self.accounts
            .record_credential_export(&exported_ids, context)
            .await
            .map_err(|error| map_store_error(error, "provider account export audit"))?;
        Ok(AccountExportBundle {
            exported_at: Utc::now(),
            documents,
        })
    }

    async fn refresh(
        &self,
        context: &MutationContext,
        account_id: ProviderAccountId,
    ) -> Result<AccountRefreshResult, AdminError> {
        let (stored, provider) = self.provider_for_account(&account_id).await?;
        let account = stored.account;
        let prepared = provider
            .prepare_refresh(PrepareCredentialRefresh {
                account: account.clone(),
            })
            .await
            .map_err(|error| map_provider_error(error, "provider credential refresh"))?;
        validate_prepared_rotation(&account, &prepared, "provider credential refresh")?;
        let result = commit_credential_refresh(
            self.accounts.as_ref(),
            prepared,
            context,
            "provider credential refresh",
        )
        .await?;
        super::notify_account_facts_changed(
            provider.as_ref(),
            std::slice::from_ref(&result.account_id),
        )
        .await;
        publish_committed(self.snapshot.as_ref(), result.config_revision).await?;
        let account = self.load_directory_item(&result.account_id, false).await?;
        Ok(AccountRefreshResult {
            config_revision: result.config_revision,
            account,
        })
    }

    async fn recover(
        &self,
        context: &MutationContext,
        account_id: ProviderAccountId,
    ) -> Result<AccountRefreshResult, AdminError> {
        let (stored, provider) = self.provider_for_account(&account_id).await?;
        let config_revision = if stored.account.enabled {
            self.accounts
                .recover_account(&account_id, context)
                .await
                .map_err(|error| map_store_error(error, "provider account recovery"))?
                .config_revision
        } else {
            // 停用只表示不参与调度，重新启用不能抹除已观测的额度、凭据或冷却事实
            self.accounts
                .batch_update_accounts(
                    BatchUpdateAccounts {
                        expected_updated_at: [(account_id.to_string(), stored.account.updated_at)]
                            .into(),
                        quota_limits: None,
                        auto_use_quota_credits: None,
                        account_ids: vec![account_id.to_string()],
                        enabled: Some(true),
                        concurrency_limit: None,
                        weight: None,
                        model_access: None,
                        group_ids: None,
                        outbound_proxy: None,
                    },
                    Default::default(),
                    context,
                )
                .await
                .map_err(|error| map_store_error(error, "enable provider account"))?
                .config_revision
        };
        super::notify_account_facts_changed(provider.as_ref(), std::slice::from_ref(&account_id))
            .await;
        publish_committed(self.snapshot.as_ref(), config_revision).await?;
        let account = self.load_directory_item(&account_id, false).await?;
        Ok(AccountRefreshResult {
            config_revision,
            account,
        })
    }

    async fn update(
        &self,
        context: &MutationContext,
        command: UpdateAccount,
    ) -> Result<AccountUpdateResult, AdminError> {
        let account_id = ProviderAccountId::new(command.account_id.clone())
            .map_err(|_| AdminError::invalid("服务商账号 ID 不合法"))?;
        let (_, provider) = self.provider_for_account(&account_id).await?;
        let enabled = command.enabled;
        let result = self
            .accounts
            .update_account(command, context)
            .await
            .map_err(|error| map_store_error(error, "provider account"))?;
        if !enabled {
            super::notify_account_unavailable(provider.as_ref(), &account_id).await;
        }
        super::notify_account_facts_changed(provider.as_ref(), std::slice::from_ref(&account_id))
            .await;
        publish_committed(self.snapshot.as_ref(), result.config_revision).await?;
        Ok(result)
    }

    async fn batch_update(
        &self,
        context: &MutationContext,
        command: BatchUpdateAccounts,
    ) -> Result<AccountsUpdateResult, AdminError> {
        let account_ids = command
            .account_ids
            .iter()
            .map(|id| {
                ProviderAccountId::new(id.clone())
                    .map_err(|_| AdminError::invalid("服务商账号 ID 不合法"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut providers = BTreeMap::<
            ProviderKind,
            (
                std::sync::Arc<dyn crate::ports::provider::ProviderAdmin>,
                Vec<ProviderAccountId>,
                Vec<ProviderAccountId>,
            ),
        >::new();
        let mut pauses = BTreeMap::new();
        for account_id in &account_ids {
            let (mut item, provider) = self.provider_for_account(account_id).await?;
            if let Some(limits) = &command.quota_limits {
                if !provider
                    .account_capabilities(account_id, &item.account.authentication_kind)
                    .quota_limits_supported
                {
                    return Err(AdminError::invalid("该账号不支持通用额度窗口上限"));
                }
                let new_keys = limits
                    .keys()
                    .filter(|key| !item.account.quota_limits.contains(key))
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                if !limits.is_empty() {
                    item.account.quota_limits = limits.clone();
                    let quota = provider
                        .read_quotas(&[ProviderQuotaReadRequest {
                            account: &item.account,
                            rolling_usage: None,
                        }])
                        .await
                        .into_iter()
                        .next()
                        .ok_or_else(|| AdminError::invalid("缺少账号额度观测结果"))?
                        .map_err(|error| map_provider_error(error, "provider quota"))?;
                    if new_keys.iter().any(|key| {
                        !quota.windows.iter().any(|window| {
                            window.key == *key
                                && window.local_usage_attribution
                                    == QuotaLocalUsageAttribution::AccountWide
                        })
                    }) {
                        return Err(AdminError::invalid("只能设置已观测的通用额度窗口"));
                    }
                    pauses.insert(
                        item.account.id.clone(),
                        crate::model::accounts::PreparedQuotaPause {
                            revision: item.account.credential_revision,
                            observed_at: quota.observed_at,
                            paused: !quota.paused_windows.is_empty(),
                        },
                    );
                }
            }
            if command.auto_use_quota_credits.is_some()
                && !provider
                    .account_capabilities(account_id, &item.account.authentication_kind)
                    .quota_credits
            {
                return Err(AdminError::invalid("该账号不支持使用额度点数"));
            }
            let (_, selected, exhausted) = providers
                .entry(item.account.provider_kind)
                .or_insert_with(|| (provider, Vec::new(), Vec::new()));
            selected.push(account_id.clone());
            if command.auto_use_quota_credits == Some(true)
                && !item.account.auto_use_quota_credits
                && item.account.quota.is_exhausted()
            {
                exhausted.push(account_id.clone());
            }
        }
        let enabled = command.enabled;
        let result = self
            .accounts
            .batch_update_accounts(command, pauses, context)
            .await
            .map_err(|error| map_store_error(error, "provider accounts"))?;
        for (provider, provider_ids, _) in providers.values() {
            if enabled == Some(false) {
                for account_id in provider_ids {
                    super::notify_account_unavailable(provider.as_ref(), account_id).await;
                }
            }
            super::notify_account_facts_changed(provider.as_ref(), provider_ids).await;
        }
        publish_committed(self.snapshot.as_ref(), result.config_revision).await?;
        for (provider, _, exhausted) in providers.into_values() {
            if exhausted.is_empty() {
                continue;
            }
            super::credential_mutation::observe_account_quotas(
                &provider,
                &exhausted,
                context.request_id.as_str(),
            );
        }
        Ok(result)
    }

    async fn account_configuration(
        &self,
        account_id: &ProviderAccountId,
    ) -> Result<Option<crate::model::provider_credentials::ProviderDocument>, AdminError> {
        let (_, provider) = self.provider_for_account(account_id).await?;
        provider
            .account_configuration(account_id)
            .await
            .map_err(|error| map_provider_error(error, "provider account configuration"))
    }

    async fn quota(
        &self,
        account_id: &ProviderAccountId,
        refresh: bool,
    ) -> Result<AccountDirectoryItem, AdminError> {
        self.load_directory_item(account_id, refresh).await
    }

    async fn quota_forecast(
        &self,
        account_id: &ProviderAccountId,
    ) -> Result<AccountQuotaForecastReport, AdminError> {
        let (stored, provider) = self.provider_for_account(account_id).await?;
        let quota = provider
            .quota(ProviderQuotaRequest {
                account_id: account_id.clone(),
                refresh: false,
                rolling_usage: None,
            })
            .await
            .map_err(|error| map_provider_error(error, "forecast quota snapshot"))?;
        let now = Utc::now();
        let mut samples = Vec::new();
        let mut selected_keys = BTreeSet::new();
        for (window, _) in quota_forecast_source_windows(&quota) {
            if !selected_keys.insert(window.key.as_str()) {
                continue;
            }
            let (Some(mut query), Some(observed), Some(percent)) = (
                quota_usage_window(account_id.as_str(), window),
                quota.observed_at,
                window.used_percent,
            ) else {
                continue;
            };
            let reset_at = query.range.end;
            let window_duration = reset_at - query.range.start;
            query.range.start = query.range.start.max(stored.account.created_at);
            if query.range.start >= observed
                || observed > now
                || now >= query.range.end
                || !percent.is_finite()
                || !(0.0..=100.0).contains(&percent)
            {
                continue;
            }
            query.range.end = observed;
            let time_path = provider.quota_forecast_time_path(window);
            let history = self
                .accounts
                .load_quota_forecast_history(&query, time_path.as_deref())
                .await
                .map_err(|error| map_store_error(error, "forecast paired usage"))?;
            let mut points = Vec::new();
            let mut plan_changed = false;
            for point in history.points {
                let Some(fact) =
                    provider.quota_forecast_observation(&point.provider_observation, window)
                else {
                    continue;
                };
                let (Some(current_plan), Some(previous_plan)) =
                    (quota.plan_type.as_deref(), fact.plan_type.as_deref())
                else {
                    continue;
                };
                let Some(start) = fact.reset_at.checked_sub_signed(window_duration) else {
                    continue;
                };
                // MuxRelay 的额度观测可能早于请求完成，仍按同一观测截止时间配对用量。
                if point.observed_at >= observed
                    || point.started_at < query.range.start
                    || point.observed_at < start
                    || point.observed_at >= fact.reset_at
                {
                    continue;
                }
                if !current_plan.eq_ignore_ascii_case(previous_plan) {
                    points.clear();
                    plan_changed = true;
                    continue;
                }
                points.push(QuotaForecastPoint {
                    started_at: point.started_at,
                    observed_at: point.observed_at,
                    reset_at: fact.reset_at,
                    used_percent: fact.used_percent,
                    usage: point.usage,
                });
            }
            let sample = select_forecast_sample(
                window.key.clone(),
                query.range.start,
                QuotaForecastPoint {
                    started_at: observed,
                    observed_at: observed,
                    reset_at,
                    used_percent: percent,
                    usage: history.usage,
                },
                points,
                history.pending_request_count,
                plan_changed,
            );
            samples.push(sample);
        }
        let mut forecasts =
            account_quota_forecasts(&quota, stored.account.created_at, now, &samples);
        if matches!(
            stored.account.credential_state,
            crate::model::accounts::CredentialState::Expired
                | crate::model::accounts::CredentialState::Invalid
                | crate::model::accounts::CredentialState::Banned
        ) {
            // 已有观测仍可用于预测；缺少窗口时先提示修复凭据，不能让用户反复刷新无效账号。
            for forecast in &mut forecasts {
                if forecast.unavailable_reason == Some("missing_window") {
                    forecast.unavailable_reason = Some("credential_unavailable");
                }
            }
        }
        Ok(AccountQuotaForecastReport {
            account_id: account_id.to_string(),
            generated_at: now,
            forecasts,
        })
    }

    async fn local_activity(
        &self,
        account_id: &ProviderAccountId,
    ) -> Result<AccountLocalActivity, AdminError> {
        use chrono::Datelike as _;

        let account = self
            .accounts
            .load_account_record(account_id)
            .await
            .map_err(|error| map_store_error(error, "provider account"))?
            .ok_or_else(|| AdminError::not_found("服务商账号不存在"))?;
        if account.provider_kind.as_str() != "anthropic" || account.authentication_kind != "oauth" {
            return Err(AdminError::invalid("该账号不支持本地活动统计"));
        }

        // 与活动日历一样从周日开始，包含当周在内共 52 周；按部署日历找日界，不能减固定小时数。
        let end = Utc::now();
        let end_date = self.timezone.local(end).date_naive();
        let offset = 51 * 7 + i64::from(end_date.weekday().num_days_from_sunday());
        let start_date = end_date - Duration::days(offset);
        let start = self
            .timezone
            .date_start(start_date)
            .ok_or_else(|| AdminError::internal("无法计算本地活动统计起点"))?;
        let mut recorded = self
            .accounts
            .load_account_activity(&account, TimeRange { start, end }, self.timezone)
            .await
            .map_err(|error| map_store_error(error, "account activity"))?
            .into_iter()
            .map(|day| (day.date, day))
            .collect::<BTreeMap<_, _>>();
        let days = start_date
            .iter_days()
            .take_while(|date| *date <= end_date)
            .map(|date| {
                recorded.remove(&date).unwrap_or(AccountActivityDay {
                    date,
                    request_count: 0,
                    observed_tokens: None,
                    incomplete_token_requests: 0,
                })
            })
            .collect();
        Ok(AccountLocalActivity {
            start_date,
            end_date,
            time_zone: self.timezone.name(),
            days,
        })
    }

    async fn personal_info(
        &self,
        account_id: &ProviderAccountId,
    ) -> Result<AccountPersonalInfo, AdminError> {
        let (initial, provider) = self.provider_for_account(account_id).await?;
        let capabilities =
            provider.account_capabilities(account_id, &initial.account.authentication_kind);
        // 仅查询支持的能力；两项相互独立，不因其中一项失败而取消另一项，也不触发凭据或额度刷新。
        let (profile, subscription) = futures::join!(
            async {
                if capabilities.profile {
                    Some(
                        provider
                            .profile_statistics(account_id)
                            .await
                            .map_err(|error| {
                                map_provider_error(error, "provider profile statistics")
                            }),
                    )
                } else {
                    None
                }
            },
            async {
                if capabilities.subscription {
                    provider
                        .subscription(account_id)
                        .await
                        .map_err(|error| map_provider_error(error, "provider subscription"))
                } else {
                    Ok(None)
                }
            },
        );
        let (mut subscription, subscription_error) = match subscription {
            Ok(subscription) => (subscription, None),
            Err(error) => (None, Some(error)),
        };

        // 汇聚等待期间发生重新授权、换绑或删除时，不返回混合身份的数据
        let current = self.load_account(account_id).await?;
        if current.account.provider_kind != initial.account.provider_kind
            || current.account.credential_revision != initial.account.credential_revision
            || current.account.upstream_user_id != initial.account.upstream_user_id
            || current.account.upstream_account_id != initial.account.upstream_account_id
        {
            return Err(AdminError::conflict("账号身份已变化，请刷新信息后重试"));
        }
        if let Some(observation) = &subscription {
            self.accounts
                .save_subscription_observation(&initial.account, observation)
                .await
                .map_err(|error| map_store_error(error, "account subscription"))?;
        }
        // 查询失败或上游未给出新观测时保留最近成功数据，绝不从额度、凭据有效期推导账期。
        subscription = self
            .accounts
            .load_subscription_observations(&[&current.account])
            .await
            .map_err(|error| map_store_error(error, "account subscription"))?
            .remove(account_id.as_str());
        Ok(AccountPersonalInfo {
            basic_profile: capabilities.basic_profile.then_some(AccountBasicProfile {
                name: current.account.name,
                email: current.account.email,
                upstream_user_id: current.account.upstream_user_id,
                upstream_account_id: current.account.upstream_account_id,
                plan_type: current.account.plan_type,
            }),
            profile,
            subscription,
            subscription_error,
        })
    }

    async fn profile_avatar(
        &self,
        account_id: &ProviderAccountId,
    ) -> Result<ProviderProfileAvatar, AdminError> {
        let (_, provider) = self.provider_for_account(account_id).await?;
        provider
            .profile_avatar(account_id)
            .await
            .map_err(|error| map_provider_error(error, "provider profile avatar"))
    }

    async fn reset_credit_automation_status(
        &self,
        account_id: ProviderAccountId,
    ) -> Result<crate::model::reset_credit_automation::ResetCreditAutomationStatus, AdminError>
    {
        self.automation_status(&account_id).await
    }
    async fn set_reset_credit_automation(
        &self,
        context: &MutationContext,
        account_id: ProviderAccountId,
        enabled: bool,
    ) -> Result<crate::model::reset_credit_automation::ResetCreditAutomationStatus, AdminError>
    {
        self.configure_automation(context, &account_id, enabled)
            .await
    }
    async fn reconcile_reset_credit_automation(
        &self,
        account_id: ProviderAccountId,
    ) -> Result<(), AdminError> {
        self.reconcile_automation(&account_id).await
    }

    async fn reset_credits(
        &self,
        context: &MutationContext,
        account_id: ProviderAccountId,
    ) -> Result<ProviderResetCredits, AdminError> {
        let lock = self.reset_credit_lock(&account_id).await;
        let _guard = lock.lock().await;
        let credits = self
            .reset_credits_upstream(context, account_id.clone())
            .await?;
        if let Err(error) = self.remember_reset_credits(&account_id, &credits).await {
            tracing::warn!(
                account_id = account_id.as_str(),
                error_kind = error.kind().as_str(),
                "保存重置卡计划失败"
            );
        }
        Ok(credits)
    }

    async fn consume_reset_credit(
        &self,
        context: &MutationContext,
        command: ConsumeProviderResetCredit,
    ) -> Result<ProviderResetCreditResult, AdminError> {
        let lock = self.reset_credit_lock(&command.account_id).await;
        let _guard = lock.lock().await;
        let (stored, provider) = self.provider_for_account(&command.account_id).await?;
        if provider.reset_credit_requires_tracking() {
            if !provider
                .account_capabilities(&command.account_id, &stored.account.authentication_kind)
                .consume_reset_credit
            {
                return Err(AdminError::invalid("当前账号不支持使用重置卡"));
            }
            return self.consume_tracked_reset_credit(context, command).await;
        }
        let automation_supported = provider
            .account_capabilities(&command.account_id, &stored.account.authentication_kind)
            .reset_credit_automation;
        if automation_supported
            && self
                .accounts
                .reset_credit_automation(command.account_id.as_str())
                .await
                .map_err(|e| map_store_error(e, "reset-credit automation"))?
                .is_some_and(|record| {
                    record
                        .state
                        .pending
                        .is_some_and(|pending| pending.credit.expires_at > Utc::now())
                })
        {
            return Err(AdminError::new(
                crate::model::AdminErrorKind::Conflict,
                "自动重置结果待确认，请稍后刷新",
            ));
        }
        let account_id = command.account_id.clone();
        let result = self.consume_reset_credit_upstream(context, command).await?;
        if matches!(result.code.as_str(), "reset" | "already_redeemed") {
            self.refresh_quota_after_reset(&account_id).await;
        }
        Ok(result)
    }

    async fn models(
        &self,
        account_id: &ProviderAccountId,
        refresh: bool,
    ) -> Result<ProviderModels, AdminError> {
        let (_, provider) = self.provider_for_account(account_id).await?;
        provider
            .models(account_id, refresh)
            .await
            .map_err(|error| map_provider_error(error, "provider model catalog"))
    }

    async fn model_catalog_document(
        &self,
        account_id: &ProviderAccountId,
    ) -> Result<ProviderModelCatalogDocument, AdminError> {
        let (_, provider) = self.provider_for_account(account_id).await?;
        provider
            .model_catalog_document(account_id)
            .await
            .map_err(|error| map_provider_error(error, "provider model catalog document"))
    }

    async fn test_connection(
        &self,
        target: AccountProbeTarget,
        upstream_model: UpstreamModelId,
    ) -> Result<AccountConnectionTestEventStream, AdminError> {
        let (stored, provider) = self.provider_for_account(target.account_id()).await?;
        let account = stored.account;
        let model = upstream_model.as_str().to_owned();
        let operation = provider
            .connection_test_operation(&upstream_model, CONNECTION_TEST_INPUT)
            .await
            .map_err(|error| map_provider_error(error, "provider connection test"))?;
        let initial = vec![
            AccountConnectionTestEvent::Started {
                model: model.clone(),
            },
            AccountConnectionTestEvent::Request {
                model,
                input_text: CONNECTION_TEST_INPUT.to_owned(),
                stream: true,
                store: false,
            },
        ];
        let probe = Arc::clone(&self.probe);
        let terminal = futures::stream::once(async move {
            let report = probe
                .probe_report(AccountProbeRequest {
                    target,
                    provider_kind: account.provider_kind,
                    upstream_model,
                    operation,
                })
                .await;
            let mut events = vec![AccountConnectionTestEvent::Stages {
                stages: report.stages,
            }];
            events.extend(match report.result {
                Ok(result) => result
                    .text
                    .into_iter()
                    .map(|text| AccountConnectionTestEvent::Content { text })
                    .chain(std::iter::once(AccountConnectionTestEvent::Completed))
                    .collect::<Vec<_>>(),
                Err(error) => {
                    let upstream_status = error
                        .upstream_response()
                        .map(gateway_core::engine::probe::AccountProbeUpstreamResponse::status);
                    let upstream_content_type = error
                        .upstream_response()
                        .and_then(|response| response.content_type())
                        .and_then(|value| std::str::from_utf8(value).ok())
                        .map(ToOwned::to_owned);
                    let upstream_body = error
                        .upstream_response()
                        .map(|response| String::from_utf8_lossy(response.body()).into_owned());
                    let message = error.client_message().to_owned();
                    vec![AccountConnectionTestEvent::Failed {
                        source: error.source(),
                        gateway_error_code: error.kind(),
                        proxy_hint: error.proxy_hint(),
                        send_state: error.send_state(),
                        message,
                        provider_error_code: error.client_error_code().map(ToOwned::to_owned),
                        provider_error_type: error.client_error_type().map(ToOwned::to_owned),
                        upstream_status,
                        upstream_content_type,
                        upstream_body,
                    }]
                }
            });
            events
        })
        .flat_map(futures::stream::iter);
        Ok(Box::pin(futures::stream::iter(initial).chain(terminal)))
    }
}

fn map_reset_credits_error_after_refresh(
    error: crate::ports::provider::ProviderAdminError,
) -> AdminError {
    if error.kind() == crate::ports::provider::ProviderAdminErrorKind::CredentialRefreshRequired {
        return AdminError::bad_gateway("上游服务拒绝了刷新后的凭据");
    }
    map_provider_error(error, "provider reset credits")
}

/// 账号目录中单个账号 quota 读取失败时使用的空额度投影
fn empty_quota() -> ProviderQuota {
    ProviderQuota::default()
}

fn quota_usage_window(
    account_id: &str,
    window: &ProviderQuotaWindow,
) -> Option<AccountUsageWindowQuery> {
    if window.local_usage_attribution != QuotaLocalUsageAttribution::AccountWide {
        return None;
    }
    let reset_at = window.reset_at?;
    let seconds = i64::try_from(window.window_seconds?).ok()?;
    let start = reset_at.checked_sub_signed(Duration::try_seconds(seconds)?)?;
    let range = TimeRange::new(start, reset_at).ok()?;
    // 上游百分比以该 reset 边界定义；以当前时间回推会让本地 Token 属于另一窗口
    Some(AccountUsageWindowQuery {
        account_id: account_id.to_owned(),
        key: window.key.clone(),
        range,
    })
}
