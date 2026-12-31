//! PostgreSQL 保留期投影与单批删除适配器

use crate::{admin_store_error, postgres_unavailable};
use async_trait::async_trait;
use chrono::{DateTime, TimeDelta, Utc};
use gateway_admin::{
    model::retention::{RetentionPolicy, RetentionTarget},
    ports::{
        retention::RetentionStore,
        store::{AdminStoreError, AdminStoreErrorKind, AdminStoreResult},
    },
};
use sqlx::PgPool;
use std::num::NonZeroU32;

#[derive(Clone)]
pub struct PgRetentionRepository {
    pool: PgPool,
}

impl PgRetentionRepository {
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl RetentionStore for PgRetentionRepository {
    async fn load_policy(&self) -> AdminStoreResult<RetentionPolicy> {
        let row = sqlx::query_as::<_, (i64, i64, i64)>(
            "select usage_retention_days, ops_event_retention_days, audit_retention_days
             from runtime_settings where id = 1",
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|source| unavailable("load retention settings", source))?
        .ok_or_else(|| {
            AdminStoreError::new(
                AdminStoreErrorKind::NotFound,
                "retention settings",
                "runtime settings not found",
            )
        })?;
        let to_days = |value| u32::try_from(value).map_err(|_| invalid_policy());
        RetentionPolicy::try_new(to_days(row.0)?, to_days(row.1)?, to_days(row.2)?)
            .map_err(|_| invalid_policy())
    }

    async fn purge_batch(
        &self,
        target: RetentionTarget,
        now: DateTime<Utc>,
        policy: RetentionPolicy,
        limit: NonZeroU32,
    ) -> AdminStoreResult<u64> {
        // 0 表示无限期保留，不能计算为“现在”并删除全部历史；派生审查证据同样保留。
        if policy.days(target) == 0 {
            return Ok(0);
        }
        let oldest_sql = match target {
            RetentionTarget::QualityChecks => {
                "select created_at from quality_check_tasks where status <> 'running' order by created_at limit 1"
            }
            RetentionTarget::ModelRequests => {
                "select completed_at from model_requests where outcome <> 'running' order by completed_at limit 1"
            }
            RetentionTarget::OpsEvents => {
                "select created_at from ops_events where model_request_id is null order by created_at limit 1"
            }
            RetentionTarget::AdminAuditEvents => {
                "select created_at from admin_audit_events order by created_at limit 1"
            }
        };
        let sql = match target {
            RetentionTarget::QualityChecks=>"delete from quality_check_tasks where id in
                (select id from quality_check_tasks where status <> 'running' and created_at < $1 order by created_at limit $2 for update skip locked)",
            RetentionTarget::ModelRequests => {
                "delete from model_requests
                 where ctid in (
                   select ctid from model_requests
                    where outcome <> 'running'
                      and completed_at < $1
                    order by completed_at
                    limit $2
                    for update skip locked
                 )"
            }
            RetentionTarget::OpsEvents => {
                "delete from ops_events
                 where ctid in (
                   select ctid from ops_events
                    where model_request_id is null
                      and created_at < $1
                    order by created_at
                    limit $2
                    for update skip locked
                 )"
            }
            RetentionTarget::AdminAuditEvents => {
                "delete from admin_audit_events
                 where ctid in (
                   select ctid from admin_audit_events
                    where created_at < $1
                    order by created_at
                    limit $2
                    for update skip locked
                 )"
            }
        };
        // 跳过正在写入的父行；级联与投影触发器仍可能等锁，单批需有服务端截止时间
        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(|source| unavailable("begin retention batch", source))?;
        sqlx::query("set local statement_timeout = '5s'")
            .execute(&mut *transaction)
            .await
            .map_err(|source| unavailable("set retention statement timeout", source))?;
        sqlx::query("set local lock_timeout = '500ms'")
            .execute(&mut *transaction)
            .await
            .map_err(|source| unavailable("set retention lock timeout", source))?;
        let oldest: Option<DateTime<Utc>> = sqlx::query_scalar(oldest_sql)
            .fetch_optional(&mut *transaction)
            .await
            .map_err(|source| unavailable("read oldest retained record", source))?;
        // 超长窗口覆盖全部现存记录时无需删除，也不向数据库传递越界日期
        let retention_cutoff =
            now.checked_sub_signed(TimeDelta::days(i64::from(policy.days(target))));
        let cutoff =
            retention_cutoff.filter(|cutoff| oldest.is_some_and(|oldest| oldest < *cutoff));
        let deleted = if let Some(cutoff) = cutoff {
            sqlx::query(sql)
                .bind(cutoff)
                .bind(i64::from(limit.get()))
                .execute(&mut *transaction)
                .await
                .map(|result| result.rows_affected())
                .map_err(|source| unavailable("delete expired records", source))?
        } else {
            0
        };
        if matches!(target, RetentionTarget::ModelRequests)
            && let Some(cutoff) = retention_cutoff
        {
            // 派生证据沿用请求保留期；超出日期范围时保留数据，清理不撤销已审核规则。
            for statement in [
                // 请求按批清理。仍可查看的请求必须保留原事件关联，避免后续请求在下一批之前变成独立事件。
                "delete from prompt_guard_incidents where request_id in (select i.request_id from prompt_guard_incidents i where observed_at < $1 and not exists(select 1 from model_requests m where m.id=i.request_id) and not exists(select 1 from prompt_guard_locks l where l.request_id=i.request_id and l.expires_at>now()) order by observed_at limit $2 for update skip locked)",
                "delete from prompt_guard_dispositions where request_id in (select d.request_id from prompt_guard_dispositions d where handled_at < $1 and not exists(select 1 from model_requests m where m.id=d.request_id) and not exists(select 1 from prompt_guard_locks l where l.request_id=d.request_id and l.expires_at>now()) order by handled_at limit $2 for update skip locked)",
                "update prompt_guard_candidates set evidence=null, evidence_blocks=null, evidence_quality='expired', revision=revision+1 where id in (select id from prompt_guard_candidates where (evidence is not null or evidence_blocks is not null) and last_seen_at < $1 order by last_seen_at limit $2 for update skip locked)",
                "delete from prompt_guard_locks where id in (select id from prompt_guard_locks where expires_at < $1 order by expires_at limit $2 for update skip locked)",
            ] {
                sqlx::query(statement)
                    .bind(cutoff)
                    .bind(i64::from(limit.get()))
                    .execute(&mut *transaction)
                    .await
                    .map_err(|source| unavailable("purge prompt guard evidence", source))?;
            }
        }
        transaction
            .commit()
            .await
            .map_err(|source| unavailable("commit retention batch", source))?;
        Ok(deleted)
    }
}

fn unavailable(
    operation: &'static str,
    source: impl std::error::Error + Send + Sync + 'static,
) -> AdminStoreError {
    admin_store_error("retention", postgres_unavailable(operation, source))
}

fn invalid_policy() -> AdminStoreError {
    AdminStoreError::new(
        AdminStoreErrorKind::Invalid,
        "retention settings",
        "invalid retention policy",
    )
}
