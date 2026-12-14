//! 订阅成功观测的低频刷新，复用 Provider 查询并由 Host 监督取消及 lease。

use crate::{AccountsService, model::AdminError};
use futures::future::BoxFuture;
use gateway_core::task::{
    ScheduledTask, WorkerContribution, WorkerCycleContext, WorkerId, WorkerKind,
    WorkerLeaseRequest, WorkerRegistration, WorkerRunnable, WorkerSchedule, WorkerTaskError,
};
use std::{sync::Arc, time::Duration};

pub(crate) struct AccountSubscriptionTask {
    pub(crate) accounts: Arc<dyn AccountsService>,
}

impl AccountSubscriptionTask {
    pub(crate) fn into_worker(self) -> Result<WorkerContribution, AdminError> {
        let registration = (|| {
            let id = WorkerId::try_new(WorkerKind::QuotaCatalogHealth, "account-subscriptions")?;
            let ttl = Duration::from_secs(15 * 60);
            let lease = WorkerLeaseRequest::try_new(id.clone(), ttl)?;
            let schedule = WorkerSchedule::try_new(
                Duration::from_secs(6 * 60 * 60),
                Duration::from_secs(60),
                Duration::from_secs(15 * 60),
                ttl,
                Duration::from_secs(5 * 60),
            )?;
            WorkerRegistration::try_new(
                id,
                WorkerRunnable::Scheduled {
                    schedule,
                    lease: Some(lease),
                    task: Box::new(self),
                },
            )
        })()
        .map_err(|_| AdminError::internal("订阅观测任务配置无效"))?;
        Ok(WorkerContribution::Registration(registration))
    }
}

impl ScheduledTask for AccountSubscriptionTask {
    fn run_cycle(&self, context: WorkerCycleContext) -> BoxFuture<'_, Result<(), WorkerTaskError>> {
        Box::pin(async move {
            tokio::select! {
                () = context.cancellation().cancelled() => Ok(()),
                result = self.accounts.refresh_subscription_observations() => result
                    .map_err(|error| WorkerTaskError::safe("account subscription refresh failed").with_source(error)),
            }
        })
    }
}
