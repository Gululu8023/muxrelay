//! Claude 账号预热按部署时区排程，通过独立持久游标去重。

use crate::{AccountsService, model::AdminError, ports::store::SettingsStore};
use chrono::Timelike as _;
use futures::future::BoxFuture;
use gateway_core::{
    provider_ports::ProviderWarmupPolicy,
    task::{
        ScheduledTask, WorkerContribution, WorkerCycleContext, WorkerId, WorkerKind,
        WorkerRegistration, WorkerRunnable, WorkerSchedule, WorkerTaskError,
    },
    time::DeploymentTimeZone,
};
use std::{sync::Arc, time::Duration};

pub(crate) struct ClaudeWarmupTask {
    pub(crate) accounts: Arc<dyn AccountsService>,
    pub(crate) settings: Arc<dyn SettingsStore>,
    pub(crate) timezone: DeploymentTimeZone,
}

impl ClaudeWarmupTask {
    pub(crate) fn into_worker(self) -> Result<WorkerContribution, AdminError> {
        let registration = (|| {
            let id = WorkerId::try_new(WorkerKind::QuotaCatalogHealth, "anthropic-account-warmup")?;
            let schedule = WorkerSchedule::try_new(
                Duration::from_secs(5),
                Duration::from_secs(5),
                Duration::from_secs(60),
                Duration::from_secs(3600),
                Duration::from_secs(30),
            )?;
            WorkerRegistration::try_new(
                id,
                WorkerRunnable::Scheduled {
                    schedule,
                    lease: None,
                    task: Box::new(self),
                },
            )
        })()
        .map_err(|_| AdminError::internal("Claude 预热任务配置无效"))?;
        Ok(WorkerContribution::Registration(registration))
    }
}

impl ScheduledTask for ClaudeWarmupTask {
    fn run_cycle(&self, context: WorkerCycleContext) -> BoxFuture<'_, Result<(), WorkerTaskError>> {
        Box::pin(async move {
            let settings = self
                .settings
                .load_runtime_settings()
                .await
                .map_err(|_| WorkerTaskError::safe("Claude warmup settings unavailable"))?;
            let policy = ProviderWarmupPolicy::try_new(
                settings.values.anthropic_account_warmup_enabled,
                &settings.values.anthropic_account_warmup_cron,
                settings.values.anthropic_account_warmup_model,
            )
            .map_err(|_| WorkerTaskError::safe("Claude warmup policy invalid"))?;
            if !policy.enabled() {
                return Ok(());
            }
            let now = chrono::Utc::now();
            let local = self.timezone.local(now);
            // 夏令时回拨的第二个相同本地时刻不重复执行。
            if self.timezone.resolve_local(local.naive_local()) != Some(now) {
                return Ok(());
            }
            let slot = local
                .naive_local()
                .with_second(0)
                .and_then(|value| value.with_nanosecond(0))
                .ok_or_else(|| WorkerTaskError::safe("invalid Claude warmup slot"))?;
            if !policy.matches_slot(slot) {
                return Ok(());
            }
            let model = policy
                .model()
                .ok_or_else(|| WorkerTaskError::safe("Claude warmup model missing"))?;
            if !self
                .settings
                .claim_claude_warmup_slot(self.timezone, slot)
                .await
                .map_err(|_| WorkerTaskError::safe("Claude warmup slot unavailable"))?
            {
                return Ok(());
            }
            tokio::select! {
                () = context.cancellation().cancelled() => Ok(()),
                result = self.accounts.warmup_claude_accounts(model) => result
                    .map_err(|_| WorkerTaskError::safe("Claude account warmup failed")),
            }
        })
    }
}
