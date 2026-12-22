//! 读取 Key 预算快照，并按 Key 幂等累计已取得的 USD 费用

use gateway_admin::model::audit::MutationAuditOperation;
use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use futures::future::BoxFuture;
use gateway_admin::model::{
    MutationContext,
    client_keys::{ClientKeyBudgetPeriod, ResetClientKeyBudget},
};
use gateway_admin::ports::store::AdminStoreResult;
use gateway_core::{
    engine::budget::{
        ClientBudgetCharge, ClientBudgetError, ClientBudgetLimits, ClientBudgetPort,
        ClientBudgetStatus, ClientBudgetWindow,
    },
    error::{GatewayError, GatewayErrorKind},
    metering::Decimal,
    policy::ClientApiKeyId,
};
use sqlx::{PgPool, Postgres, Row, Transaction, postgres::PgRow};

use crate::{StoreError, StoreResult, mutation_audit, postgres_unavailable};

pub(super) async fn reset_client_key_budget(
    pool: &PgPool,
    command: ResetClientKeyBudget,
    context: &MutationContext,
) -> AdminStoreResult<()> {
    let mut tx = pool.begin().await.map_err(|source| {
        crate::admin_store_error(
            "client API key budget",
            postgres_unavailable("begin budget reset", source),
        )
    })?;
    reset_client_key_budget_in_transaction(&mut tx, &command, context)
        .await
        .map_err(|error| crate::admin_store_error("client API key budget", error))?;
    tx.commit().await.map_err(|source| {
        crate::admin_store_error(
            "client API key budget",
            postgres_unavailable("commit budget reset", source),
        )
    })
}

async fn reset_client_key_budget_in_transaction(
    tx: &mut Transaction<'_, Postgres>,
    command: &ResetClientKeyBudget,
    context: &MutationContext,
) -> StoreResult<()> {
    // 与准入、结算共用 Key 行锁，重置边界必须在取得锁之后确定
    let exists =
        sqlx::query_scalar::<_, String>("select id from client_api_keys where id = $1 for update")
            .bind(command.id.as_str())
            .fetch_optional(&mut **tx)
            .await
            .map_err(|source| postgres_unavailable("lock budget reset key", source))?;
    if exists.is_none() {
        return Err(StoreError::NotFound {
            source: None,
            entity: "client API key",
            id: command.id.as_str().to_owned(),
        });
    }
    let before =
        super::admin_security_audit::safe_snapshot(tx, "client_api_key", command.id.as_str())
            .await?;
    let reset_at = Utc::now();
    let daily = matches!(
        command.period,
        ClientKeyBudgetPeriod::Daily | ClientKeyBudgetPeriod::All
    );
    let weekly = matches!(
        command.period,
        ClientKeyBudgetPeriod::Weekly | ClientKeyBudgetPeriod::All
    );
    let thirty_day = matches!(
        command.period,
        ClientKeyBudgetPeriod::ThirtyDay | ClientKeyBudgetPeriod::All
    );
    let lifetime = matches!(
        command.period,
        ClientKeyBudgetPeriod::Lifetime | ClientKeyBudgetPeriod::All
    );
    // 手动重置日、7 日窗口后用相等边界标记重置时刻。单独重置其他周期时不能改变其计费起点。
    // 30 日周期另存重置边界，迟到的旧费用不能抢先开启新窗口。
    sqlx::query(
        "insert into client_api_key_budget_windows as w
        (client_api_key_id, weekly_start, weekly_end, thirty_day_reset_at, lifetime_start, daily_start, daily_end, revision)
        select id, case when $3 then $2 else created_at end, case when $3 then $2 else created_at end,
            case when $4 then $2 end, case when $5 then $2 else created_at end,
            case when $6 then $2 end, case when $6 then $2 end, 1
        from client_api_keys where id=$1
        on conflict (client_api_key_id) do update set
            daily_used_usd=case when $6 then 0 else w.daily_used_usd end,
            daily_start=case when $6 then $2 else w.daily_start end,
            daily_end=case when $6 then $2 else w.daily_end end,
            weekly_used_usd=case when $3 then 0 else w.weekly_used_usd end,
            weekly_start=case when $3 then $2 else w.weekly_start end,
            weekly_end=case when $3 then $2 else w.weekly_end end,
            weekly_explicit=case when $3 then false else w.weekly_explicit end,
            thirty_day_used_usd=case when $4 then 0 else w.thirty_day_used_usd end,
            thirty_day_start=case when not $4 then w.thirty_day_start end,
            thirty_day_end=case when not $4 then w.thirty_day_end end,
            thirty_day_reset_at=case when $4 then $2 else w.thirty_day_reset_at end,
            lifetime_used_usd=case when $5 then 0 else w.lifetime_used_usd end,
            lifetime_start=case when $5 then $2 else w.lifetime_start end,
            revision=w.revision+1, last_operation_request=null",
    )
    .bind(command.id.as_str())
    .bind(reset_at)
    .bind(weekly)
    .bind(thirty_day)
    .bind(lifetime)
    .bind(daily)
    .execute(&mut **tx)
    .await
    .map_err(|source| postgres_unavailable("reset client budget", source))?;
    let mut fields = Vec::new();
    for (reset, period) in [
        (daily, "daily"),
        (weekly, "weekly"),
        (thirty_day, "thirty_day"),
        (lifetime, "lifetime"),
    ] {
        if reset {
            fields.push(format!("{period}_used_usd"));
            fields.push(format!("{period}_start"));
            if period != "lifetime" {
                fields.push(format!("{period}_end"));
            }
        }
    }
    let mut event = mutation_audit(
        context,
        MutationAuditOperation::ClientApiKeyResetBudget,
        command.id.as_str(),
        fields,
    );
    let after =
        super::admin_security_audit::safe_snapshot(tx, "client_api_key", command.id.as_str())
            .await?;
    event.set_safe_diff(before, after);
    super::append_admin_audit_event_in_transaction(tx, event, None).await?;
    Ok(())
}

pub struct PgClientBudgetStore {
    timezone: gateway_core::time::DeploymentTimeZone,
    pool: PgPool,
}

impl PgClientBudgetStore {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self {
            timezone: Default::default(),
            pool,
        }
    }

    #[must_use]
    pub fn with_timezone(mut self, timezone: gateway_core::time::DeploymentTimeZone) -> Self {
        self.timezone = timezone;
        self
    }

    pub(super) async fn admit_with_pending(
        &self,
        key_id: ClientApiKeyId,
        pending: &[ClientBudgetCharge],
    ) -> Result<ClientBudgetStatus, GatewayError> {
        // 同一语句快照同时读取窗口和已落库请求，避免提交与队列移除之间重复计算费用
        // 普通准入只读，不等待后台结算持有的 Key 行锁
        let ids = pending
            .iter()
            .map(|charge| charge.request_id.as_str())
            .collect::<Vec<_>>();
        let row = admission_row(&self.pool, &key_id, &ids).await?;
        let now = Utc::now();
        let weekly = stored_window(&row, "weekly_start", "weekly_end", "weekly_explicit");
        let daily_end = row.get::<Option<DateTime<Utc>>, _>("daily_end");
        let thirty_end = row.get::<Option<DateTime<Utc>>, _>("thirty_day_end");
        if weekly.is_some_and(|w| w.explicit || DateTime::<Utc>::from(w.end) > now)
            && daily_end.is_some_and(|end| end > now)
            && thirty_end.is_some_and(|end| end > now)
        {
            return evaluate_admission(&row, pending, now, false);
        }

        // 只有首次开启或窗口到期才加锁。等待期间其他请求可能已经确定了 30 日起点，
        // 因此锁内推进后重读实际边界与去重集合。拒绝请求回滚，不能消耗首次开启机会。
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| unavailable().with_source(e))?;
        sqlx::query("select id from client_api_keys where id=$1 for update")
            .bind(key_id.as_str())
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| unavailable().with_source(e))?
            .ok_or_else(missing_key)?;
        let now = Utc::now();
        let opened_first_period =
            advance_windows(&mut tx, key_id.as_str(), now, None, self.timezone)
                .await
                .map_err(|e| unavailable().with_source(e))?;
        let row = admission_row(&mut *tx, &key_id, &ids).await?;
        let status = evaluate_admission(&row, pending, now, opened_first_period)?;
        tx.commit()
            .await
            .map_err(|e| unavailable().with_source(e))?;
        Ok(status)
    }

    pub(super) async fn settle_charges(
        &self,
        charges: &[ClientBudgetCharge],
    ) -> Result<(), ClientBudgetError> {
        let Some(first) = charges.first() else {
            return Ok(());
        };
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|source| ClientBudgetError(Some(source.into())))?;
        settle_in_transaction(&mut tx, first.key_id.as_str(), charges, self.timezone)
            .await
            .map_err(|source| ClientBudgetError(Some(source.into())))?;
        tx.commit()
            .await
            .map_err(|source| ClientBudgetError(Some(source.into())))
    }
}

fn missing_key() -> GatewayError {
    GatewayError::new(
        GatewayErrorKind::Unauthorized,
        "Client API key no longer exists.",
    )
}

async fn admission_row<'e>(
    executor: impl sqlx::Executor<'e, Database = Postgres>,
    key_id: &ClientApiKeyId,
    ids: &[&str],
) -> Result<PgRow, GatewayError> {
    sqlx::query(
        "select k.enabled, k.daily_limit_usd::text, k.weekly_limit_usd::text, k.thirty_day_limit_usd::text, k.lifetime_limit_usd::text,
            w.daily_start, w.daily_end, w.daily_used_usd::text,
            w.weekly_start, w.weekly_end, w.weekly_explicit, w.weekly_used_usd::text,
            w.thirty_day_start, w.thirty_day_end, w.thirty_day_reset_at, w.thirty_day_used_usd::text,
            coalesce(w.lifetime_start, k.created_at) as lifetime_start, w.lifetime_used_usd::text,
            case when k.daily_limit_usd=0 and k.weekly_limit_usd=0 and k.thirty_day_limit_usd=0 and k.lifetime_limit_usd=0
                then array[]::text[]
                else array(select request_id from client_api_key_charge_events where request_id = any($2))
            end as persisted
        from client_api_keys k left join client_api_key_budget_windows w on w.client_api_key_id=k.id
        where k.id=$1",
    )
    .bind(key_id.as_str())
    .bind(ids)
    .fetch_optional(executor)
    .await
    .map_err(|e| unavailable().with_source(e))?
    .ok_or_else(missing_key)
}

fn evaluate_admission(
    row: &PgRow,
    pending: &[ClientBudgetCharge],
    now: DateTime<Utc>,
    opened_first_period: bool,
) -> Result<ClientBudgetStatus, GatewayError> {
    if !row.get::<bool, _>("enabled") {
        return Err(GatewayError::new(
            GatewayErrorKind::PolicyDenied,
            "Client API key is disabled.",
        ));
    }
    let mut status = budget_status(row, now).map_err(|e| unavailable().with_source(e))?;
    let weekly = status.weekly_window.ok_or_else(unavailable)?;
    if weekly.inactive_at(now.into()) {
        return Err(GatewayError::new(
            GatewayErrorKind::BudgetExhausted,
            "No active spending window.",
        )
        .with_client_code("key_budget_window_inactive"));
    }
    let daily = status.daily_window.ok_or_else(unavailable)?;
    let thirty = status.thirty_day_window.ok_or_else(unavailable)?;
    if status.limits.is_limited() {
        let persisted = row
            .get::<Vec<String>, _>("persisted")
            .into_iter()
            .collect::<BTreeSet<_>>();
        let since = row
            .get::<Option<DateTime<Utc>>, _>("thirty_day_reset_at")
            .map(std::time::SystemTime::from)
            .unwrap_or(thirty.start);
        for charge in pending {
            if persisted.contains(charge.request_id.as_str()) {
                continue;
            }
            let completed = charge.completed_at;
            let add = |used: Decimal| used.checked_add(charge.amount_usd).ok_or_else(unavailable);
            if completed >= daily.start && completed < daily.end {
                status.daily_used_usd = add(status.daily_used_usd)?;
            }
            if completed >= weekly.start && completed < weekly.end {
                status.weekly_used_usd = add(status.weekly_used_usd)?;
            }
            if completed >= since && completed < thirty.end {
                status.thirty_day_used_usd = add(status.thirty_day_used_usd)?;
            }
            if status
                .lifetime_start
                .is_some_and(|start| completed >= start)
            {
                status.lifetime_used_usd = add(status.lifetime_used_usd)?;
            }
        }
    }
    let access = status.access_at(now.into());
    if access.allowed() {
        return Ok(status);
    }
    let (code, message) = if access.lifetime_limit_reached {
        (
            "key_lifetime_budget_exceeded",
            "Lifetime spending limit reached.",
        )
    } else if access.thirty_day_limit_reached {
        (
            "key_thirty_day_budget_exceeded",
            "30-day spending limit reached.",
        )
    } else if access.weekly_limit_reached {
        (
            "key_weekly_budget_exceeded",
            "Weekly spending limit reached.",
        )
    } else {
        ("key_daily_budget_exceeded", "Daily spending limit reached.")
    };
    let mut error =
        GatewayError::new(GatewayErrorKind::BudgetExhausted, message).with_client_code(code);
    // 拒绝会回滚首次开窗。若仅结转费用就已耗尽 30 日限额，不能用临时终点承诺自动恢复。
    if opened_first_period {
        status.thirty_day_window = None;
    }
    if let Some(at) = status.resumes_at(now.into())
        && let Ok(delay) = at.duration_since(now.into())
    {
        error = error.with_retry_after(delay);
    }
    Err(error)
}

async fn settle_in_transaction(
    tx: &mut Transaction<'_, Postgres>,
    key: &str,
    charges: &[ClientBudgetCharge],
    timezone: gateway_core::time::DeploymentTimeZone,
) -> Result<(), sqlx::Error> {
    // 凭据存在时与准入和重置共用 Key 行锁；删除后由准入已开启的窗口串行化迟到结算
    let active = sqlx::query("select 1 from client_api_keys where id = $1 for update")
        .bind(key)
        .fetch_optional(&mut **tx)
        .await?;
    if active.is_none()
        && sqlx::query(
            "select 1 from client_api_key_budget_windows where client_api_key_id = $1 for update",
        )
        .bind(key)
        .fetch_optional(&mut **tx)
        .await?
        .is_none()
    {
        return Ok(());
    }
    let ids = charges
        .iter()
        .map(|charge| charge.request_id.as_str())
        .collect::<Vec<_>>();
    let amounts = charges
        .iter()
        .map(|charge| charge.amount_usd.canonical())
        .collect::<Vec<_>>();
    let times = charges
        .iter()
        .map(|charge| DateTime::<Utc>::from(charge.completed_at))
        .collect::<Vec<_>>();
    // 同一 Key 的小批次共用事务，只累计本次真正插入的事件
    let inserted = sqlx::query(
        "insert into client_api_key_charge_events (request_id, client_api_key_id, amount_usd, completed_at)
            select request_id, $1, amount::numeric, completed_at
            from unnest($2::text[], $3::text[], $4::timestamptz[]) as charges(request_id, amount, completed_at)
            on conflict (request_id) do nothing returning amount_usd::text as amount, completed_at",
    ).bind(key).bind(ids).bind(amounts).bind(times).fetch_all(&mut **tx).await?;
    let amounts = inserted
        .iter()
        .map(|row| row.get::<String, _>("amount"))
        .collect::<Vec<_>>();
    let times = inserted
        .iter()
        .map(|row| row.get::<DateTime<Utc>, _>("completed_at"))
        .collect::<Vec<_>>();
    if times.is_empty() {
        return Ok(());
    }
    advance_windows(tx, key, Utc::now(), Some(&times), timezone).await?;
    sqlx::query(
        "update client_api_key_budget_windows w set
        daily_used_usd = daily_used_usd + coalesce((select sum(amount::numeric)
            from unnest($2::text[], $3::timestamptz[]) as charges(amount, completed_at)
            where completed_at >= w.daily_start and completed_at < w.daily_end), 0),
        weekly_used_usd = weekly_used_usd + coalesce((select sum(amount::numeric)
            from unnest($2::text[], $3::timestamptz[]) as charges(amount, completed_at)
            where completed_at >= w.weekly_start and completed_at < w.weekly_end), 0),
        thirty_day_used_usd = thirty_day_used_usd + coalesce((select sum(amount::numeric)
            from unnest($2::text[], $3::timestamptz[]) as charges(amount, completed_at)
            where completed_at >= coalesce(w.thirty_day_reset_at, w.thirty_day_start)
              and completed_at < w.thirty_day_end), 0),
        lifetime_used_usd = lifetime_used_usd + coalesce((select sum(amount::numeric)
            from unnest($2::text[], $3::timestamptz[]) as charges(amount, completed_at)
            where w.lifetime_start is null or completed_at >= w.lifetime_start), 0)
        where client_api_key_id = $1",
    )
    .bind(key)
    .bind(amounts)
    .bind(times)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

impl ClientBudgetPort for PgClientBudgetStore {
    fn admit(&self, key_id: ClientApiKeyId) -> BoxFuture<'_, Result<(), GatewayError>> {
        Box::pin(async move { self.admit_with_pending(key_id, &[]).await.map(|_| ()) })
    }

    fn admit_observed(
        &self,
        key_id: ClientApiKeyId,
    ) -> BoxFuture<'_, Result<Option<ClientBudgetStatus>, GatewayError>> {
        Box::pin(async move { self.admit_with_pending(key_id, &[]).await.map(Some) })
    }

    fn settle(&self, charge: ClientBudgetCharge) -> BoxFuture<'_, Result<(), ClientBudgetError>> {
        Box::pin(async move { self.settle_charges(std::slice::from_ref(&charge)).await })
    }
}

// 同一算法用于只读投影和锁内推进。按经过的整段 720 小时跳转，空闲期不改变相位。
fn thirty_day_bounds(start: DateTime<Utc>, now: DateTime<Utc>) -> (DateTime<Utc>, DateTime<Utc>) {
    let periods = (now - start).num_hours().max(0) / 720;
    let current = start + chrono::Duration::hours(periods * 720);
    (current, current + chrono::Duration::hours(720))
}

/// 返回本次事务是否刚开启 30 日首期，供准入失败时判断实际恢复时间。
async fn advance_windows(
    tx: &mut Transaction<'_, Postgres>,
    key: &str,
    now: DateTime<Utc>,
    completions: Option<&[DateTime<Utc>]>,
    timezone: gateway_core::time::DeploymentTimeZone,
) -> Result<bool, sqlx::Error> {
    // 调用方已锁定 Key，删除后的结算则持有账本行锁。只有窗口变化时才产生写入。
    let row = sqlx::query(
        "select daily_end, weekly_start, weekly_end, weekly_explicit, thirty_day_start, thirty_day_end,
                thirty_day_reset_at from client_api_key_budget_windows where client_api_key_id=$1",
    )
    .bind(key)
    .fetch_optional(&mut **tx)
    .await?;
    // 延迟写入沿用完成时刻。重置或跨日后，只让新边界内的结算重新开启窗口。
    let daily_end = row
        .as_ref()
        .and_then(|r| r.get::<Option<DateTime<Utc>>, _>("daily_end"));
    let open_daily = daily_end.is_none_or(|end| {
        end <= now && completions.is_none_or(|times| times.iter().any(|at| *at >= end))
    });
    let weekly = row
        .as_ref()
        .and_then(|r| stored_window(r, "weekly_start", "weekly_end", "weekly_explicit"));
    let open_weekly = weekly.is_none_or(|w| {
        !w.explicit
            && DateTime::<Utc>::from(w.end) <= now
            && completions
                .is_none_or(|times| times.iter().any(|at| *at >= DateTime::<Utc>::from(w.end)))
    });
    let previous = row
        .as_ref()
        .and_then(|r| r.get::<Option<DateTime<Utc>>, _>("thirty_day_start"));
    let reset = row
        .as_ref()
        .and_then(|r| r.get::<Option<DateTime<Utc>>, _>("thirty_day_reset_at"));
    // 新 Key 和升级后的首期只能由成功准入开启。手动重置后，已准入的在途请求
    // 可能先于下次准入完成，此时从完成时间重新计时，重置前完成的迟到费用不参与。
    let anchor = previous.or_else(|| match completions {
        None => Some(now),
        Some(times) => reset.and_then(|cut| times.iter().copied().filter(|at| *at >= cut).min()),
    });
    let thirty = anchor.map(|start| thirty_day_bounds(start, now));
    let open_thirty = thirty.is_some_and(|(start, _)| previous != Some(start));
    if !open_daily && !open_weekly && !open_thirty {
        return Ok(false);
    }
    let day = timezone
        .day_start(now)
        .ok_or_else(|| sqlx::Error::Protocol("invalid budget day".to_owned()))?;
    let next_day = timezone
        .days_after(now, 1)
        .ok_or_else(|| sqlx::Error::Protocol("invalid budget day end".to_owned()))?;
    let weekly_end = timezone
        .days_after(now, 7)
        .ok_or_else(|| sqlx::Error::Protocol("invalid budget week end".to_owned()))?;
    // 旧窗口和人工重置都是下界。首次开启 30 日窗口要保留升级结转的用量，
    // 只有从已开启的周期换到下一期时才清零。手动重置在自己的事务内清零。
    sqlx::query(
        "insert into client_api_key_budget_windows as w
            (client_api_key_id,weekly_start,weekly_end,thirty_day_start,thirty_day_end,lifetime_start,daily_start,daily_end)
        values ($1,$2,$3,$4,$5,(select created_at from client_api_keys where id=$1),$2,$8)
        on conflict (client_api_key_id) do update set
            daily_start=case when $9 then greatest($2,w.daily_end) else w.daily_start end,
            daily_end=case when $9 then $8 else w.daily_end end,
            daily_used_usd=case when $9 then 0 else w.daily_used_usd end,
            weekly_start=case when $6 then greatest($2,w.weekly_end,w.weekly_start) else w.weekly_start end,
            weekly_end=case when $6 then $3 else w.weekly_end end,
            weekly_used_usd=case when $6 then 0 else w.weekly_used_usd end,
            thirty_day_start=case when $7 then $4 else w.thirty_day_start end,
            thirty_day_end=case when $7 then $5 else w.thirty_day_end end,
            thirty_day_used_usd=case when $7 and w.thirty_day_start is not null then 0 else w.thirty_day_used_usd end,
            thirty_day_reset_at=case when $7 and w.thirty_day_start is not null then null else w.thirty_day_reset_at end",
    )
    .bind(key)
    .bind(day)
    .bind(weekly_end)
    .bind(thirty.map(|(start, _)| start))
    .bind(thirty.map(|(_, end)| end))
    .bind(open_weekly)
    .bind(open_thirty)
    .bind(next_day)
    .bind(open_daily)
    .execute(&mut **tx)
    .await?;
    Ok(open_thirty && previous.is_none())
}

pub(super) async fn load_client_key_budgets<'e>(
    executor: impl sqlx::Executor<'e, Database = Postgres>,
    records: &mut [super::ClientApiKeyRecord],
    now: std::time::SystemTime,
) -> StoreResult<()> {
    if records.is_empty() {
        return Ok(());
    }
    let ids = records
        .iter()
        .map(|record| record.id.as_str())
        .collect::<Vec<_>>();
    let mut budgets = read_client_key_budgets(executor, &ids, now).await?;
    for record in records {
        record.budget =
            budgets
                .remove(&record.id)
                .ok_or_else(|| crate::StoreError::Unavailable {
                    backend: crate::StoreBackend::PostgreSql,
                    message: "load client budget policy".to_owned(),
                    source: None,
                })?;
    }
    Ok(())
}

pub(super) async fn read_client_key_budgets<'e>(
    executor: impl sqlx::Executor<'e, Database = Postgres>,
    ids: &[&str],
    now: std::time::SystemTime,
) -> StoreResult<BTreeMap<String, ClientBudgetStatus>> {
    // 起止相等是重置后的未开启窗口，不能因应用时钟领先数据库而投影为活跃预算
    let rows = sqlx::query(
        "select k.id, k.daily_limit_usd::text, k.weekly_limit_usd::text, k.thirty_day_limit_usd::text, k.lifetime_limit_usd::text,
        w.daily_start, w.daily_end, w.daily_used_usd::text,
        w.weekly_start, w.weekly_end, w.weekly_explicit, w.weekly_used_usd::text,
        w.thirty_day_start, w.thirty_day_end, coalesce(w.thirty_day_used_usd, 0)::text as thirty_day_used_usd,
        coalesce(w.lifetime_start,k.created_at) as lifetime_start, w.lifetime_used_usd::text
        from client_api_keys k left join client_api_key_budget_windows w on w.client_api_key_id = k.id
        where k.id = any($1)",
    )
    .bind(ids)
    .fetch_all(executor)
    .await
    .map_err(|source| postgres_unavailable("load client budgets", source))?;
    let mut budgets = BTreeMap::new();
    for row in rows {
        let status = budget_status(&row, now.into())
            .map_err(|source| postgres_unavailable("decode client budget", source))?;
        budgets.insert(row.get::<String, _>("id"), status);
    }
    Ok(budgets)
}

fn budget_status(
    row: &PgRow,
    now: DateTime<Utc>,
) -> Result<ClientBudgetStatus, gateway_core::validation::MeteringError> {
    let daily_window = row
        .get::<Option<DateTime<Utc>>, _>("daily_start")
        .map(|start| ClientBudgetWindow {
            start: start.into(),
            end: row.get::<DateTime<Utc>, _>("daily_end").into(),
            explicit: false,
        })
        .filter(|w| w.visible_at(now.into()));
    let weekly_window = stored_window(row, "weekly_start", "weekly_end", "weekly_explicit")
        .filter(|w| w.explicit || now < DateTime::<Utc>::from(w.end));
    let thirty_day_window = row
        .get::<Option<DateTime<Utc>>, _>("thirty_day_start")
        .map(|start| {
            let (start, end) = thirty_day_bounds(start, now);
            ClientBudgetWindow {
                start: start.into(),
                end: end.into(),
                explicit: false,
            }
        });
    let parse = |field: &str| row.get::<String, _>(field).parse::<Decimal>();
    Ok(ClientBudgetStatus {
        limits: ClientBudgetLimits {
            daily_usd: parse("daily_limit_usd")?,
            weekly_usd: parse("weekly_limit_usd")?,
            thirty_day_usd: parse("thirty_day_limit_usd")?,
            lifetime_usd: parse("lifetime_limit_usd")?,
        },
        daily_used_usd: if daily_window.is_some() {
            parse("daily_used_usd")?
        } else {
            Decimal::ZERO
        },
        daily_window,
        weekly_used_usd: if weekly_window.is_some_and(|w| w.visible_at(now.into())) {
            parse("weekly_used_usd")?
        } else {
            Decimal::ZERO
        },
        weekly_window,
        // 未开启的首期也可能有升级结转金额。只读查询不据此创建窗口。
        thirty_day_used_usd: if row
            .get::<Option<DateTime<Utc>>, _>("thirty_day_end")
            .is_none_or(|end| end > now)
        {
            parse("thirty_day_used_usd")?
        } else {
            Decimal::ZERO
        },
        thirty_day_window,
        lifetime_start: Some(row.get::<DateTime<Utc>, _>("lifetime_start").into()),
        lifetime_used_usd: row
            .get::<Option<String>, _>("lifetime_used_usd")
            .map(|amount| amount.parse())
            .transpose()?
            .unwrap_or_default(),
    })
}

pub(super) fn stored_window(
    row: &PgRow,
    start: &str,
    end: &str,
    explicit: &str,
) -> Option<ClientBudgetWindow> {
    Some(ClientBudgetWindow {
        start: row.get::<Option<DateTime<Utc>>, _>(start)?.into(),
        end: row.get::<DateTime<Utc>, _>(end).into(),
        explicit: row.get(explicit),
    })
}

pub(super) fn unavailable() -> GatewayError {
    GatewayError::new(
        GatewayErrorKind::ProviderInfrastructureUnavailable,
        "Client budget service is temporarily unavailable.",
    )
    .with_client_code("key_budget_unavailable")
}
