//! 验证 Key 预算重置、在途结算、时间窗口与审计事务

use std::time::SystemTime;

use chrono::{DateTime, Utc};
use gateway_admin::{
    model::{
        MutationActor, MutationContext,
        client_keys::{
            ClientKeyBudgetPeriod, DeleteClientKey, NewClientKey, ResetClientKeyBudget,
            UpdateClientKey,
        },
    },
    ports::store::ClientKeyStore as _,
};
use gateway_core::{
    engine::{
        ModelRequestId,
        budget::{ClientBudgetCharge, ClientBudgetPort, ClientBudgetStatus},
    },
    error::GatewayErrorKind,
    policy::{ClientApiKeyId, RateLimits},
};
use gateway_store::postgres::{
    ClientApiKeyRepository as _, PgAdminClientKeyStore, PgClientApiKeyRepository,
    PgClientBudgetStore,
};

use super::TestDatabase;

pub(super) fn key_id(key: &str) -> ClientApiKeyId {
    ClientApiKeyId::new(key).unwrap()
}

pub(super) fn charge(key: &str, request: &str, amount: &str) -> ClientBudgetCharge {
    ClientBudgetCharge {
        key_id: key_id(key),
        request_id: ModelRequestId::new(format!("req_{request}")).unwrap(),
        amount_usd: amount.parse().unwrap(),
        completed_at: SystemTime::now(),
    }
}

pub(super) async fn seed(database: &TestDatabase, key: &str, weekly: &str) {
    sqlx::query(
        "insert into client_api_keys (id, name, key, weekly_limit_usd, created_at, updated_at)
        values ($1, $1, $2, $3::text::numeric, now(), now())",
    )
    .bind(key)
    .bind(format!("sk_{key:a<43}"))
    .bind(weekly)
    .execute(&database.pool)
    .await
    .unwrap();
}

pub(super) async fn status(database: &TestDatabase, key: &str) -> ClientBudgetStatus {
    PgClientApiKeyRepository::new(database.pool.clone())
        .get_client_api_key(key)
        .await
        .unwrap()
        .unwrap()
        .budget
}

pub(super) fn context() -> MutationContext {
    MutationContext {
        source_ip: None,
        client_ip: None,
        ip_source: None,
        actor: MutationActor::System,
        request_id: "budget-test".to_owned(),
    }
}

#[tokio::test]
async fn upgrade_carries_only_pre_upgrade_weekly_spending_without_starting_a_period() {
    use super::TEST_MIGRATOR;

    let Some(db) = TestDatabase::empty("budget_upgrade").await else {
        return;
    };
    TEST_MIGRATOR.run_to(6, &db.pool).await.unwrap();
    sqlx::raw_sql(
        "insert into client_api_keys (id, name, key, created_at, updated_at)
         select id, id, 'sk_' || id, now() - interval '10 days', now()
         from unnest(array['active','idle','reset','expired','restored','rolled','limited']) as keys(id);
         insert into client_api_key_budget_windows
             (client_api_key_id, daily_start, daily_end, weekly_start, weekly_end, weekly_used_usd)
         select id, now(), now(), now() - interval '2 days', now() + interval '5 days', 2.71
         from client_api_keys;
         insert into client_api_key_charge_events (request_id, client_api_key_id, amount_usd, completed_at)
         select 'old_' || id, id, 2.71, now() - interval '1 day' from client_api_keys;
         update client_api_key_budget_windows set weekly_end = now() - interval '1 hour'
         where client_api_key_id = 'expired';",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    TEST_MIGRATOR.run_to(7, &db.pool).await.unwrap();
    // 模拟已部署 0007 后继续使用。升级时刻完成的 0.35 同时存在于两个窗口。
    sqlx::raw_sql(
        "update client_api_keys set thirty_day_limit_usd=2 where id='limited';
         update client_api_key_budget_windows w set
             weekly_used_usd=3.06, thirty_day_used_usd=0.35, lifetime_used_usd=3.06,
             thirty_day_start=m.installed_on, thirty_day_end=m.installed_on + interval '720 hours'
         from _sqlx_migrations m where m.version=7 and w.client_api_key_id in ('active','restored','rolled','limited');
         insert into client_api_key_charge_events (request_id, client_api_key_id, amount_usd, completed_at)
         select 'new_' || client_api_key_id, client_api_key_id, 0.35, thirty_day_start
         from client_api_key_budget_windows where thirty_day_start is not null;
         update client_api_key_budget_windows set thirty_day_reset_at=now()
         where client_api_key_id='reset';
         update client_api_key_budget_windows set charge_history_since=now()
         where client_api_key_id='restored';
         delete from client_api_key_charge_events where client_api_key_id='restored';
         insert into model_requests (id, client_api_key_ref, operation, client_transport,
             started_at, recovery_lease_expires_at, outcome, completed_at,
             request_observation_json, execution_context_json)
         select 'old_rolled', 'rolled', 'responses', 'http_sse', now() - interval '1 day',
             now(), 'failed', now() - interval '1 day',
             jsonb_build_object('request', jsonb_build_object('configRevision',1,'protocol','openai',
                 'endpoint','/v1/responses','compact',false),
                 'routing',jsonb_build_object('scope','all','groupRefs','[]'::jsonb,'groupNamesSnapshot','[]'::jsonb)),
             jsonb_build_object('admission',jsonb_build_object('budget',jsonb_build_object(
                 'weekly',jsonb_build_object('windowStart',weekly_start,'windowEnd',weekly_end))))
         from client_api_key_budget_windows where client_api_key_id='rolled';
         update client_api_key_budget_windows set weekly_start=now(), weekly_end=now()+interval '7 days',
             weekly_used_usd=0 where client_api_key_id='rolled';",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    let original_end: DateTime<Utc> = sqlx::query_scalar(
        "select thirty_day_end from client_api_key_budget_windows where client_api_key_id='active'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    // 第二次启动不能再次叠加。
    TEST_MIGRATOR.run(&db.pool).await.unwrap();
    TEST_MIGRATOR.run(&db.pool).await.unwrap();
    for id in ["active", "restored", "rolled"] {
        let saved = status(&db, id).await;
        assert_eq!(saved.thirty_day_used_usd.canonical(), "3.06", "{id}");
        assert_eq!(saved.thirty_day_resets_at(), Some(original_end.into()));
        assert_eq!(saved.limits.thirty_day_usd.canonical(), "0");
        assert_eq!(saved.lifetime_used_usd.canonical(), "3.06");
    }
    for id in ["expired", "reset"] {
        let saved = status(&db, id).await;
        assert_eq!(saved.thirty_day_used_usd.canonical(), "0");
        assert!(saved.thirty_day_window.is_none());
    }
    let limited = status(&db, "limited").await;
    assert_eq!(limited.limits.thirty_day_usd.canonical(), "2");
    assert_eq!(limited.thirty_day_used_usd.canonical(), "3.06");
    assert!(
        limited
            .access_at(SystemTime::now())
            .thirty_day_limit_reached
    );
    let idle = status(&db, "idle").await;
    assert_eq!(idle.thirty_day_used_usd.canonical(), "2.71");
    assert_eq!(idle.limits.thirty_day_usd.canonical(), "0");
    assert!(idle.thirty_day_window.is_none());
    let store = PgClientBudgetStore::new(db.pool.clone());
    store.admit(key_id("idle")).await.unwrap();
    store.settle(charge("idle", "first", "0.35")).await.unwrap();
    let started = status(&db, "idle").await;
    assert_eq!(started.thirty_day_used_usd.canonical(), "3.06");
    assert!(started.thirty_day_resets_at().is_some());
    // 首期之后按原相位换期，补入的旧费用也随之清零。
    sqlx::query(
        "update client_api_key_budget_windows set
         thirty_day_start=thirty_day_start-interval '721 hours',
         thirty_day_end=thirty_day_end-interval '721 hours' where client_api_key_id='idle'",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    store.admit(key_id("idle")).await.unwrap();
    assert_eq!(
        status(&db, "idle").await.thirty_day_used_usd.canonical(),
        "0"
    );
    db.close().await;
}

#[tokio::test]
async fn open_budget_windows_only_write_for_new_charges() {
    let Some(database) = TestDatabase::create("budget_window_writes").await else {
        return;
    };
    sqlx::raw_sql(
        "create table budget_window_writes (operation text not null);
        create function record_budget_window_write() returns trigger language plpgsql as $$
        begin
            insert into budget_window_writes (operation) values (tg_op);
            return new;
        end $$;
        create trigger record_budget_window_write after insert or update
            on client_api_key_budget_windows for each row
            execute function record_budget_window_write();",
    )
    .execute(&database.pool)
    .await
    .unwrap();
    let first = PgClientBudgetStore::new(database.pool.clone());
    let second = PgClientBudgetStore::new(database.pool.clone());
    for (key, limit) in [("unlimited", "0"), ("limited", "10")] {
        seed(&database, key, limit).await;
        first.admit(key_id(key)).await.unwrap();
        for _ in 0..4 {
            let (a, b) = tokio::join!(first.admit(key_id(key)), second.admit(key_id(key)));
            a.unwrap();
            b.unwrap();
        }
        let billed = charge(key, key, "0.25");
        let (a, b) = tokio::join!(first.settle(billed.clone()), second.settle(billed));
        a.unwrap();
        b.unwrap();
        let budget = status(&database, key).await;
        assert_eq!(budget.daily_used_usd.canonical(), "0.25");
        assert_eq!(budget.weekly_used_usd.canonical(), "0.25");
        assert_eq!(budget.thirty_day_used_usd.canonical(), "0.25");
        assert_eq!(budget.lifetime_used_usd.canonical(), "0.25");
    }
    let writes: (i64, i64) = sqlx::query_as(
        "select count(*) filter (where operation = 'INSERT'),
            count(*) filter (where operation = 'UPDATE') from budget_window_writes",
    )
    .fetch_one(&database.pool)
    .await
    .unwrap();
    assert_eq!(
        writes,
        (2, 2),
        "only creation and amount accumulation write rows"
    );
    database.close().await;
}

#[tokio::test]
async fn deleting_a_key_preserves_its_ledger_and_settles_inflight_requests_once() {
    let Some(database) = TestDatabase::create("deleted_key_ledger").await else {
        return;
    };
    let budgets = PgClientBudgetStore::new(database.pool.clone());
    let keys =
        PgAdminClientKeyStore::new(database.pool.clone(), super::observability_query_budget());
    seed(&database, "original", "0").await;
    budgets.admit(key_id("original")).await.unwrap();
    budgets
        .settle(charge("original", "before", "1.25"))
        .await
        .unwrap();
    budgets.admit(key_id("original")).await.unwrap();
    keys.delete_client_key(
        DeleteClientKey {
            id: key_id("original"),
        },
        &context(),
    )
    .await
    .unwrap();
    assert!(
        keys.reveal_client_key(&key_id("original"))
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        budgets.admit(key_id("original")).await.unwrap_err().kind(),
        GatewayErrorKind::Unauthorized
    );

    keys.create_client_key(
        NewClientKey {
            id: key_id("replacement"),
            name: "original".into(),
            label: None,
            group_ids: Vec::new(),
            request_profile_overrides: Default::default(),
            limits: RateLimits::unlimited(),
            budget: Default::default(),
            plaintext: "synthetic-replacement-key".into(),
        },
        &context(),
    )
    .await
    .unwrap();
    let late = charge("original", "late", "2.50");
    let (first, retry) = tokio::join!(budgets.settle(late.clone()), budgets.settle(late));
    first.unwrap();
    retry.unwrap();
    let events: Vec<(String, String)> = sqlx::query_as(
        "select request_id, trim_scale(amount_usd)::text from client_api_key_charge_events
         where client_api_key_id='original' order by request_id",
    )
    .fetch_all(&database.pool)
    .await
    .unwrap();
    assert_eq!(
        events,
        [
            ("req_before".into(), "1.25".into()),
            ("req_late".into(), "2.5".into())
        ]
    );
    let total: String = sqlx::query_scalar(
        "select trim_scale(weekly_used_usd)::text
         from client_api_key_budget_windows where client_api_key_id='original'",
    )
    .fetch_one(&database.pool)
    .await
    .unwrap();
    assert_eq!(total, "3.75");
    let replacement = status(&database, "replacement").await;
    assert_eq!(replacement.weekly_used_usd.canonical(), "0");
    database.close().await;
}

#[tokio::test]
async fn unopened_future_budget_windows_do_not_report_usage_or_reset_times() {
    let Some(database) = TestDatabase::create("budget_unopened_future").await else {
        return;
    };
    seed(&database, "key", "20").await;
    PgClientBudgetStore::new(database.pool.clone())
        .settle(charge("key", "before", "3"))
        .await
        .unwrap();
    // 起止相等表示窗口未开启；未来边界确定性覆盖应用时钟领先数据库的场景
    sqlx::query(
        "update client_api_key_budget_windows set
        weekly_start = now() + interval '1 hour', weekly_end = now() + interval '1 hour'
        where client_api_key_id = $1",
    )
    .bind("key")
    .execute(&database.pool)
    .await
    .unwrap();

    let budget = status(&database, "key").await;
    assert_eq!(budget.weekly_used_usd.canonical(), "0");
    assert!(budget.weekly_resets_at().is_none());
    assert!(!budget.access_at(SystemTime::now()).allowed());
    assert_eq!(
        PgClientBudgetStore::new(database.pool.clone())
            .admit(key_id("key"))
            .await
            .unwrap_err()
            .client_error_code(),
        Some("key_budget_window_inactive")
    );
    database.close().await;
}

#[tokio::test]
async fn daily_budget_uses_completion_midnight_and_keeps_the_manual_reset_boundary() {
    let Some(database) = TestDatabase::create("budget_daily_boundary").await else {
        return;
    };
    seed(&database, "key", "0").await;
    sqlx::query("update client_api_keys set created_at=now()-interval '2 days' where id='key'")
        .execute(&database.pool)
        .await
        .unwrap();
    let timezone = gateway_core::time::DeploymentTimeZone::default();
    let now = Utc::now();
    let midnight = timezone.day_start(now).unwrap();
    let tomorrow = timezone.days_after(now, 1).unwrap();
    let store = PgClientBudgetStore::new(database.pool.clone()).with_timezone(timezone);
    store.admit(key_id("key")).await.unwrap();
    // 午夜后尚无新请求准入，读操作应投影为零，跨日结算自行推进日窗口。
    sqlx::query(
        "update client_api_key_budget_windows set daily_start=$1, daily_end=$2, daily_used_usd=8
         where client_api_key_id='key'",
    )
    .bind(timezone.days_before(now, 1).unwrap())
    .bind(midnight)
    .execute(&database.pool)
    .await
    .unwrap();
    assert_eq!(
        status(&database, "key").await.daily_used_usd.canonical(),
        "0"
    );
    // 模拟跨午夜的请求先结算，前一天完成的请求延迟写入。
    let mut today = charge("key", "midnight", "1.5");
    today.completed_at = midnight.into();
    store.settle(today).await.unwrap();
    let mut yesterday = charge("key", "late", "2");
    yesterday.completed_at = (midnight - chrono::Duration::seconds(1)).into();
    store.settle(yesterday).await.unwrap();
    let used = status(&database, "key").await;
    assert_eq!(used.limits.daily_usd.canonical(), "0");
    assert_eq!(used.daily_used_usd.canonical(), "1.5");
    assert_eq!(used.daily_resets_at(), Some(tomorrow.into()));
    assert_eq!(used.lifetime_used_usd.canonical(), "3.5");

    sqlx::query("update client_api_keys set daily_limit_usd=1.5 where id='key'")
        .execute(&database.pool)
        .await
        .unwrap();
    let before = SystemTime::now();
    let error = store.admit(key_id("key")).await.unwrap_err();
    assert_eq!(error.client_error_code(), Some("key_daily_budget_exceeded"));
    let wait = error.retry_after().unwrap();
    let end = SystemTime::from(tomorrow);
    assert!(before + wait <= end && SystemTime::now() + wait >= end);

    let admin =
        PgAdminClientKeyStore::new(database.pool.clone(), super::observability_query_budget());
    let record = admin.get_client_key(&key_id("key")).await.unwrap().unwrap();
    let availability = record.availability_at(SystemTime::now());
    assert_eq!(availability.reasons, ["daily_limit"]);
    assert_eq!(availability.resumes_at, Some(tomorrow));

    let delayed = charge("key", "before-reset", "0.3");
    admin
        .reset_client_key_budget(
            ResetClientKeyBudget {
                id: key_id("key"),
                period: ClientKeyBudgetPeriod::Daily,
            },
            &context(),
        )
        .await
        .unwrap();
    let reset = status(&database, "key").await;
    assert_eq!(reset.daily_used_usd.canonical(), "0");
    assert_eq!(reset.weekly_used_usd, used.weekly_used_usd);
    assert_eq!(reset.thirty_day_window, used.thirty_day_window);
    assert_eq!(reset.lifetime_used_usd, used.lifetime_used_usd);
    // 在途请求可以先于下一次准入完成，重置前的费用随后落库也不能重新扣入日额度。
    store
        .settle(charge("key", "after-reset", "0.2"))
        .await
        .unwrap();
    store.settle(delayed).await.unwrap();
    let after = store.admit_observed(key_id("key")).await.unwrap().unwrap();
    assert_eq!(after.daily_used_usd.canonical(), "0.2");
    assert_eq!(after.daily_resets_at(), Some(tomorrow.into()));
    assert_eq!(after.lifetime_used_usd.canonical(), "4");
    database.close().await;
}

#[tokio::test]
async fn manual_reset_clears_selected_windows_and_preserves_policy_and_history() {
    let Some(database) = TestDatabase::create("budget_manual_reset").await else {
        return;
    };
    let store = PgClientBudgetStore::new(database.pool.clone());
    let admin =
        PgAdminClientKeyStore::new(database.pool.clone(), super::observability_query_budget());
    let revision: i64 =
        sqlx::query_scalar("select config_revision from runtime_settings where id = 1")
            .fetch_one(&database.pool)
            .await
            .unwrap();
    for (key, period) in [
        ("weekly", ClientKeyBudgetPeriod::Weekly),
        ("all", ClientKeyBudgetPeriod::All),
    ] {
        seed(&database, key, "2").await;
        store.admit(key_id(key)).await.unwrap();
        let billed = charge(key, key, "2.5");
        store.settle(billed.clone()).await.unwrap();
        assert!(store.admit(key_id(key)).await.is_err());
        let before = status(&database, key).await;
        admin
            .reset_client_key_budget(
                ResetClientKeyBudget {
                    id: key_id(key),
                    period,
                },
                &context(),
            )
            .await
            .unwrap();
        let after = status(&database, key).await;
        assert_eq!(after.weekly_used_usd.canonical(), "0");
        assert_eq!(after.limits, before.limits);
        assert!(after.weekly_resets_at().is_none());
        // 同一费用重试既不重复扣额，也不能重新开启已重置的窗口
        store.settle(billed).await.unwrap();
        assert_eq!(status(&database, key).await, after);
        store.admit(key_id(key)).await.unwrap();
    }
    let counts: (i64, i64, i64) = sqlx::query_as(
        "select (select count(*) from client_api_key_charge_events),
        (select count(*) from admin_audit_events where action = 'reset_budget' and config_revision is null and actor_kind = 'system'),
        (select config_revision from runtime_settings where id = 1)"
    ).fetch_one(&database.pool).await.unwrap();
    assert_eq!(counts, (2, 2, revision));
    database.close().await;
}

#[tokio::test]
async fn manual_reset_restarts_selected_windows_only_after_new_usage() {
    let Some(database) = TestDatabase::create("budget_reset_restart").await else {
        return;
    };
    let store = PgClientBudgetStore::new(database.pool.clone());
    let admin =
        PgAdminClientKeyStore::new(database.pool.clone(), super::observability_query_budget());
    for (key, period) in [
        ("weekly", ClientKeyBudgetPeriod::Weekly),
        ("all", ClientKeyBudgetPeriod::All),
    ] {
        seed(&database, key, "20").await;
        store.admit(key_id(key)).await.unwrap();
        store.settle(charge(key, key, "1")).await.unwrap();
        sqlx::query("update client_api_key_budget_windows set weekly_start = weekly_start - interval '3 days', weekly_end = weekly_end - interval '3 days' where client_api_key_id = $1")
            .bind(key).execute(&database.pool).await.unwrap();
        let before = status(&database, key).await;
        let delayed = charge(key, &format!("{key}-delayed"), "0.5");
        let old = charge(key, &format!("{key}-old"), "0.7");
        admin
            .reset_client_key_budget(
                ResetClientKeyBudget {
                    id: key_id(key),
                    period,
                },
                &context(),
            )
            .await
            .unwrap();
        let reset = status(&database, key).await;
        // 重置前完成的迟到费用保留历史，但不能开启窗口或重新扣入所选周期
        store.settle(delayed).await.unwrap();
        let delayed = status(&database, key).await;
        assert_eq!(delayed.weekly_window, reset.weekly_window);
        let expected = if period == ClientKeyBudgetPeriod::All {
            "0"
        } else {
            "1.5"
        };
        assert_eq!(delayed.daily_used_usd.canonical(), expected);
        assert_eq!(delayed.thirty_day_used_usd.canonical(), expected);
        assert_eq!(delayed.lifetime_used_usd.canonical(), expected);
        assert_eq!(delayed.weekly_used_usd.canonical(), "0");
        assert!(delayed.weekly_resets_at().is_none());

        store.admit(key_id(key)).await.unwrap();
        let restarted = status(&database, key).await;
        assert!(restarted.weekly_resets_at().is_some());
        assert_ne!(restarted.weekly_resets_at(), before.weekly_resets_at());
        // 开启窗口后仍保留重置边界，另一笔重置前的迟到费用也不能重新扣额
        store.settle(old).await.unwrap();
        let after_old = status(&database, key).await;
        assert_eq!(after_old.weekly_window, restarted.weekly_window);
        let expected = if period == ClientKeyBudgetPeriod::All {
            "0"
        } else {
            "2.2"
        };
        assert_eq!(after_old.daily_used_usd.canonical(), expected);
        assert_eq!(after_old.thirty_day_used_usd.canonical(), expected);
        assert_eq!(after_old.lifetime_used_usd.canonical(), expected);
        assert_eq!(after_old.weekly_used_usd.canonical(), "0");
        store
            .settle(charge(key, &format!("{key}-new"), "0.25"))
            .await
            .unwrap();
        let used = status(&database, key).await;
        assert_eq!(used.weekly_used_usd.canonical(), "0.25");
    }
    database.close().await;
}

#[tokio::test]
async fn manual_reset_excludes_old_completions_but_counts_inflight_requests_after_reset() {
    let Some(database) = TestDatabase::create("budget_reset_late").await else {
        return;
    };
    seed(&database, "key", "5").await;
    let store = PgClientBudgetStore::new(database.pool.clone());
    let admin =
        PgAdminClientKeyStore::new(database.pool.clone(), super::observability_query_budget());
    store.admit(key_id("key")).await.unwrap();
    store
        .settle(charge("key", "before-reset", "1.2"))
        .await
        .unwrap();
    let delayed = charge("key", "delayed", "0.3");
    let reset_context = context();
    // 无论迟到结算还是重置先取得锁，重置前完成的费用都不应重新进入 7 日限额
    let (reset, settled) = tokio::join!(
        admin.reset_client_key_budget(
            ResetClientKeyBudget {
                id: key_id("key"),
                period: ClientKeyBudgetPeriod::Weekly
            },
            &reset_context
        ),
        store.settle(delayed),
    );
    reset.unwrap();
    settled.unwrap();
    let after = status(&database, "key").await;
    assert_eq!(after.weekly_used_usd.canonical(), "0");
    store
        .settle(charge("key", "completed-after-reset", "0.4"))
        .await
        .unwrap();
    let after = status(&database, "key").await;
    assert_eq!(after.weekly_used_usd.canonical(), "0.4");
    admin
        .reset_client_key_budget(
            ResetClientKeyBudget {
                id: key_id("key"),
                period: ClientKeyBudgetPeriod::ThirtyDay,
            },
            &context(),
        )
        .await
        .unwrap();
    store
        .settle(charge("key", "inflight-after-reset", "0.6"))
        .await
        .unwrap();
    let after = status(&database, "key").await;
    assert_eq!(after.thirty_day_used_usd.canonical(), "0.6");
    assert!(after.thirty_day_resets_at().is_some());
    assert_eq!(after.weekly_used_usd.canonical(), "1");
    assert_eq!(after.lifetime_used_usd.canonical(), "2.5");
    database.close().await;
}

#[tokio::test]
async fn manual_reset_leaves_unused_and_expired_windows_inactive_and_reports_missing_keys() {
    let Some(database) = TestDatabase::create("budget_reset_inactive").await else {
        return;
    };
    let store = PgClientBudgetStore::new(database.pool.clone());
    let admin =
        PgAdminClientKeyStore::new(database.pool.clone(), super::observability_query_budget());
    for key in ["unused", "expired"] {
        seed(&database, key, "5").await;
    }
    store.admit(key_id("expired")).await.unwrap();
    store.settle(charge("expired", "old", "2")).await.unwrap();
    sqlx::query(
        "update client_api_key_budget_windows set weekly_end = now() - interval '1 second'",
    )
    .execute(&database.pool)
    .await
    .unwrap();
    for key in ["unused", "expired"] {
        admin
            .reset_client_key_budget(
                ResetClientKeyBudget {
                    id: key_id(key),
                    period: ClientKeyBudgetPeriod::All,
                },
                &context(),
            )
            .await
            .unwrap();
        let after = status(&database, key).await;
        assert!(after.weekly_resets_at().is_none());
        assert_eq!(after.weekly_used_usd.canonical(), "0");
    }
    // 未使用的 Key 也记录控制版本，重置前读到的窗口版本不能继续提交
    for key in ["unused", "expired"] {
        let window = admin
            .client_key_budget_window(
                &key_id(key),
                gateway_admin::model::client_keys::ClientKeyBudgetWindowPeriod::Weekly,
            )
            .await
            .unwrap();
        assert_eq!(window.revision, 1);
        assert!(!window.explicit);
    }
    let error = admin
        .reset_client_key_budget(
            ResetClientKeyBudget {
                id: key_id("missing"),
                period: ClientKeyBudgetPeriod::All,
            },
            &context(),
        )
        .await
        .unwrap_err();
    assert_eq!(
        error.kind(),
        gateway_admin::ports::store::AdminStoreErrorKind::NotFound
    );
    database.close().await;
}

#[tokio::test]
async fn manual_reset_rolls_back_when_audit_cannot_be_written() {
    let Some(database) = TestDatabase::create("budget_reset_atomic").await else {
        return;
    };
    seed(&database, "key", "5").await;
    let store = PgClientBudgetStore::new(database.pool.clone());
    let admin =
        PgAdminClientKeyStore::new(database.pool.clone(), super::observability_query_budget());
    store.settle(charge("key", "bill", "1.2")).await.unwrap();
    let before = status(&database, "key").await;
    sqlx::raw_sql(
        "create function reject_reset_audit() returns trigger language plpgsql as $$
        begin raise exception 'test audit unavailable'; end $$;
        create trigger reject_reset_audit before insert on admin_audit_events
        for each row execute function reject_reset_audit();",
    )
    .execute(&database.pool)
    .await
    .unwrap();
    assert!(
        admin
            .reset_client_key_budget(
                ResetClientKeyBudget {
                    id: key_id("key"),
                    period: ClientKeyBudgetPeriod::All
                },
                &context()
            )
            .await
            .is_err()
    );
    assert_eq!(status(&database, "key").await, before);
    database.close().await;
}

#[tokio::test]
async fn key_usage_profile_reuses_current_budget_without_revealing_or_advancing_it() {
    let Some(database) = TestDatabase::create("key_usage_profile").await else {
        return;
    };
    let keys =
        PgAdminClientKeyStore::new(database.pool.clone(), super::observability_query_budget());
    let id = key_id("profile");
    assert!(keys.get_client_key(&id).await.unwrap().is_none());
    seed(&database, "profile", "5").await;
    let initial = keys.get_client_key(&id).await.unwrap().unwrap();
    assert_eq!(initial.budget.limits.weekly_usd.canonical(), "5");
    assert!(initial.budget.weekly_resets_at().is_none());
    let budgets = PgClientBudgetStore::new(database.pool.clone());
    budgets
        .settle(charge("profile", "profile-charge", "0.640001"))
        .await
        .unwrap();
    let current = keys.get_client_key(&id).await.unwrap().unwrap();
    assert_eq!(current.budget, status(&database, "profile").await);
    assert_eq!(current.budget.weekly_used_usd.canonical(), "0.640001");
    assert!(!format!("{current:?}").contains(&format!("sk_{:a<43}", "profile")));
    sqlx::query("update client_api_key_budget_windows set weekly_end = now() - interval '1 second' where client_api_key_id = 'profile'")
        .execute(&database.pool).await.unwrap();
    let after_reset = keys.get_client_key(&id).await.unwrap().unwrap();
    assert_eq!(after_reset.budget.weekly_used_usd.canonical(), "0");
    let persisted: String = sqlx::query_scalar("select weekly_used_usd::text from client_api_key_budget_windows where client_api_key_id = 'profile'")
        .fetch_one(&database.pool).await.unwrap();
    assert_eq!(
        persisted
            .parse::<gateway_core::metering::Decimal>()
            .unwrap()
            .canonical(),
        "0.640001"
    );
    database.close().await;
}

#[tokio::test]
async fn budgets_settle_exactly_once_and_enforce_each_threshold_across_store_instances() {
    let Some(database) = TestDatabase::create("budgets_exact").await else {
        return;
    };
    seed(&database, "exact", "0.3").await;
    seed(&database, "week", "0.2").await;
    let first = PgClientBudgetStore::new(database.pool.clone());
    let second = PgClientBudgetStore::new(database.pool.clone());
    for (key, prefix, amount) in [("exact", "e", "0.1"), ("week", "w", "0.1")] {
        for _ in 0..3 {
            // 已准入请求可完成并超过限额，不预占估算费用
            first.admit(key_id(key)).await.unwrap();
        }
        for index in 0..3 {
            let id = format!("{prefix}-{index}");
            let (a, b) = tokio::join!(
                first.settle(charge(key, &id, amount)),
                second.settle(charge(key, &id, amount))
            );
            a.unwrap();
            b.unwrap();
        }
    }
    let exact = status(&database, "exact").await;
    assert_eq!(exact.weekly_used_usd.canonical(), "0.3");
    let exact_error = second.admit(key_id("exact")).await.unwrap_err();
    assert_eq!(exact_error.kind(), GatewayErrorKind::BudgetExhausted);
    assert_eq!(
        exact_error.client_error_code(),
        Some("key_weekly_budget_exceeded")
    );
    assert!(exact_error.retry_after().is_some());
    let week_error = first.admit(key_id("week")).await.unwrap_err();
    assert_eq!(
        week_error.client_error_code(),
        Some("key_weekly_budget_exceeded")
    );
    let event_count: i64 = sqlx::query_scalar("select count(*) from client_api_key_charge_events")
        .fetch_one(&database.pool)
        .await
        .unwrap();
    assert_eq!(event_count, 6, "rejected admission must not create charges");
    database.close().await;
}

#[tokio::test]
async fn window_rollover_is_shanghai_midnight_and_seven_days_with_late_settlement() {
    let Some(database) = TestDatabase::create("budgets_windows").await else {
        return;
    };
    seed(&database, "key", "2").await;
    // 迟到费用早于本周日界，但仍在该 Key 的累计周期内。
    sqlx::query("update client_api_keys set created_at=now()-interval '90 days' where id='key'")
        .execute(&database.pool)
        .await
        .unwrap();
    let store = PgClientBudgetStore::new(database.pool.clone());
    store.admit(key_id("key")).await.unwrap();
    let (week_start, week_end): (DateTime<Utc>, DateTime<Utc>) =
        sqlx::query_as("select weekly_start, weekly_end from client_api_key_budget_windows where client_api_key_id = 'key'")
            .fetch_one(&database.pool).await.unwrap();
    assert_eq!(week_start.timestamp().rem_euclid(86400), 16 * 3600);
    assert_eq!((week_end - week_start).num_hours(), 168);
    store.settle(charge("key", "first", "1")).await.unwrap();
    store.admit(key_id("key")).await.unwrap();
    assert_eq!(
        status(&database, "key").await.weekly_used_usd.canonical(),
        "1"
    );
    store.settle(charge("key", "second", "1")).await.unwrap();
    sqlx::query(
        "update client_api_key_budget_windows set weekly_end = now() - interval '1 second'",
    )
    .execute(&database.pool)
    .await
    .unwrap();
    let virtual_reset = status(&database, "key").await;
    assert_eq!(virtual_reset.weekly_used_usd.canonical(), "0");
    store.admit(key_id("key")).await.unwrap();
    let old = ClientBudgetCharge {
        completed_at: (week_start - chrono::Duration::seconds(1)).into(),
        ..charge("key", "after-reset", "0.9")
    };
    store.settle(old).await.unwrap();
    let reset = status(&database, "key").await;
    assert_eq!(reset.weekly_used_usd.canonical(), "0");
    assert!(reset.weekly_resets_at().is_some());
    assert_eq!(reset.thirty_day_used_usd.canonical(), "2");
    assert_eq!(reset.lifetime_used_usd.canonical(), "2.9");

    // 模拟中间跨过两个完整周期，读投影和实际准入都必须沿用旧锚点。
    let original = reset.thirty_day_window.unwrap();
    let hour = std::time::Duration::from_secs(3600);
    assert_eq!(
        original.end.duration_since(original.start).unwrap(),
        hour * 720
    );
    sqlx::query(
        "update client_api_key_budget_windows set
         thirty_day_start=thirty_day_start-interval '1500 hours',
         thirty_day_end=thirty_day_end-interval '1500 hours' where client_api_key_id='key'",
    )
    .execute(&database.pool)
    .await
    .unwrap();
    let projected = status(&database, "key").await;
    assert_eq!(
        projected.thirty_day_resets_at(),
        Some(original.end - hour * 60)
    );
    assert_eq!(projected.thirty_day_used_usd.canonical(), "0");
    assert_eq!(projected.lifetime_used_usd.canonical(), "2.9");
    let actual = store.admit_observed(key_id("key")).await.unwrap().unwrap();
    assert_eq!(actual, projected);
    database.close().await;
}

#[tokio::test]
async fn zero_cost_and_interrupted_requests_never_block_limited_keys() {
    let Some(database) = TestDatabase::create("budgets_zero").await else {
        return;
    };
    seed(&database, "key", "5").await;
    let store = PgClientBudgetStore::new(database.pool.clone());
    store.admit(key_id("key")).await.unwrap();
    store.settle(charge("key", "no-cost", "0")).await.unwrap();
    // 模拟准入后进程退出，没有费用可结算；重启后仍应允许同一 Key 使用
    store.admit(key_id("key")).await.unwrap();
    let restarted = PgClientBudgetStore::new(database.pool.clone());
    restarted.admit(key_id("key")).await.unwrap();
    let events: i64 = sqlx::query_scalar("select count(*) from client_api_key_charge_events")
        .fetch_one(&database.pool)
        .await
        .unwrap();
    assert_eq!(events, 1, "admission must not leave pending charges");
    assert_eq!(
        status(&database, "key").await.weekly_used_usd.canonical(),
        "0"
    );
    restarted
        .settle(charge("key", "known", "0.4"))
        .await
        .unwrap();
    assert_eq!(
        status(&database, "key").await.weekly_used_usd.canonical(),
        "0.4"
    );
    database.close().await;
}

#[tokio::test]
async fn settlement_failure_rolls_back_and_explicit_retry_is_idempotent() {
    let Some(database) = TestDatabase::create("budgets_retry").await else {
        return;
    };
    seed(&database, "key", "1").await;
    let store = PgClientBudgetStore::new(database.pool.clone());
    store.admit(key_id("key")).await.unwrap();
    // 在费用事件插入后让窗口写入失败，验证整个事务回滚
    sqlx::raw_sql(
        "create function reject_budget_update() returns trigger language plpgsql as $$
        begin
            if new.weekly_used_usd > 0 then raise exception 'temporary test failure'; end if;
            return new;
        end $$;
        create trigger reject_budget_update before update on client_api_key_budget_windows
        for each row execute function reject_budget_update();",
    )
    .execute(&database.pool)
    .await
    .unwrap();
    assert!(store.settle(charge("key", "retry", "1.25")).await.is_err());
    let events: i64 = sqlx::query_scalar("select count(*) from client_api_key_charge_events")
        .fetch_one(&database.pool)
        .await
        .unwrap();
    assert_eq!(events, 0);
    assert_eq!(
        status(&database, "key").await.weekly_used_usd.canonical(),
        "0"
    );
    sqlx::query("drop trigger reject_budget_update on client_api_key_budget_windows")
        .execute(&database.pool)
        .await
        .unwrap();
    store.settle(charge("key", "retry", "1.25")).await.unwrap();
    let error = store.admit(key_id("key")).await.unwrap_err();
    assert_eq!(
        error.client_error_code(),
        Some("key_weekly_budget_exceeded")
    );
    store.settle(charge("key", "retry", "1.25")).await.unwrap();
    assert_eq!(
        status(&database, "key").await.weekly_used_usd.canonical(),
        "1.25"
    );
    database.close().await;
}

#[tokio::test]
async fn budget_updates_preserve_omitted_limits_and_do_not_clear_usage() {
    let Some(database) = TestDatabase::create("budgets_policy").await else {
        return;
    };
    seed(&database, "key", "0").await;
    let store = PgClientBudgetStore::new(database.pool.clone());
    let admin =
        PgAdminClientKeyStore::new(database.pool.clone(), super::observability_query_budget());
    store.admit(key_id("key")).await.unwrap();
    store
        .settle(charge("key", "unlimited", "2.75"))
        .await
        .unwrap();
    let update = UpdateClientKey {
        expected_updated_at: admin
            .get_client_key(&key_id("key"))
            .await
            .unwrap()
            .unwrap()
            .updated_at,
        request_profile_override_updates: Default::default(),
        id: ClientApiKeyId::new("key").unwrap(),
        name: "key".to_owned(),
        label: None,
        group_ids: vec![],
        limits: RateLimits {
            max_concurrency: 3,
            requests_per_minute: 0,
        },
        daily_limit_usd: Some("4".parse().unwrap()),
        weekly_limit_usd: Some("2".parse().unwrap()),
        thirty_day_limit_usd: Some("5".parse().unwrap()),
        lifetime_limit_usd: Some("10".parse().unwrap()),
    };
    admin
        .update_client_key(update.clone(), &context())
        .await
        .unwrap();
    admin
        .update_client_key(
            UpdateClientKey {
                expected_updated_at: admin
                    .get_client_key(&key_id("key"))
                    .await
                    .unwrap()
                    .unwrap()
                    .updated_at,
                request_profile_override_updates: Default::default(),
                daily_limit_usd: None,
                weekly_limit_usd: None,
                thirty_day_limit_usd: None,
                lifetime_limit_usd: None,
                ..update.clone()
            },
            &context(),
        )
        .await
        .unwrap();
    let current = status(&database, "key").await;
    assert_eq!(current.limits.daily_usd.canonical(), "4");
    assert_eq!(current.limits.weekly_usd.canonical(), "2");
    assert_eq!(current.limits.thirty_day_usd.canonical(), "5");
    assert_eq!(current.limits.lifetime_usd.canonical(), "10");
    assert_eq!(current.weekly_used_usd.canonical(), "2.75");
    assert_eq!(
        store
            .admit(key_id("key"))
            .await
            .unwrap_err()
            .client_error_code(),
        Some("key_weekly_budget_exceeded")
    );
    admin
        .update_client_key(
            UpdateClientKey {
                expected_updated_at: admin
                    .get_client_key(&key_id("key"))
                    .await
                    .unwrap()
                    .unwrap()
                    .updated_at,
                request_profile_override_updates: Default::default(),
                weekly_limit_usd: Some("0".parse().unwrap()),
                thirty_day_limit_usd: None,
                lifetime_limit_usd: None,
                ..update
            },
            &context(),
        )
        .await
        .unwrap();
    store.admit(key_id("key")).await.unwrap();
    sqlx::query("update client_api_keys set enabled = false where id = 'key'")
        .execute(&database.pool)
        .await
        .unwrap();
    assert_eq!(
        store.admit(key_id("key")).await.unwrap_err().kind(),
        GatewayErrorKind::PolicyDenied
    );
    sqlx::query("delete from client_api_keys where id = 'key'")
        .execute(&database.pool)
        .await
        .unwrap();
    assert_eq!(
        store.admit(key_id("key")).await.unwrap_err().kind(),
        GatewayErrorKind::Unauthorized
    );
    store.settle(charge("key", "allowed", "1")).await.unwrap();
    database.close().await;
}

#[tokio::test]
async fn budget_database_outage_fails_closed() {
    let Some(database) = TestDatabase::create("budgets_outage").await else {
        return;
    };
    let store = PgClientBudgetStore::new(database.pool.clone());
    database.pool.close().await;
    assert_eq!(
        store
            .admit(key_id("key"))
            .await
            .unwrap_err()
            .client_error_code(),
        Some("key_budget_unavailable")
    );
    assert!(store.settle(charge("key", "offline", "1")).await.is_err());
    database.close().await;
}

#[tokio::test]
async fn timezone_cutover_preserves_open_windows_and_resumes_without_overlap() {
    use gateway_core::time::DeploymentTimeZone;
    let Some(database) = TestDatabase::create("budget_timezone_cutover").await else {
        return;
    };
    seed(&database, "key", "20").await;
    let original = PgClientBudgetStore::new(database.pool.clone());
    original.admit(key_id("key")).await.unwrap();
    original
        .settle(charge("key", "before-cutover", "1"))
        .await
        .unwrap();
    let before: (DateTime<Utc>, DateTime<Utc>) = sqlx::query_as(
        "select weekly_start, weekly_end from client_api_key_budget_windows where client_api_key_id = 'key'"
    ).fetch_one(&database.pool).await.unwrap();
    let timezone: DeploymentTimeZone = "UTC".parse().unwrap();
    let changed = PgClientBudgetStore::new(database.pool.clone()).with_timezone(timezone);
    changed.admit(key_id("key")).await.unwrap();
    let after: (DateTime<Utc>, DateTime<Utc>) = sqlx::query_as(
        "select weekly_start, weekly_end from client_api_key_budget_windows where client_api_key_id = 'key'"
    ).fetch_one(&database.pool).await.unwrap();
    assert_eq!(before, after);
    assert_eq!(
        status(&database, "key").await.weekly_used_usd.canonical(),
        "1"
    );
    let now = Utc::now();
    let old_end = chrono::DateTime::from_timestamp_micros(now.timestamp_micros()).unwrap()
        - chrono::Duration::seconds(1);
    sqlx::query("update client_api_key_budget_windows set weekly_start = $1, weekly_end = $2")
        .bind(old_end - chrono::Duration::hours(1))
        .bind(old_end)
        .execute(&database.pool)
        .await
        .unwrap();
    changed.admit(key_id("key")).await.unwrap();
    let resumed: (DateTime<Utc>, DateTime<Utc>) = sqlx::query_as(
        "select weekly_start, weekly_end from client_api_key_budget_windows where client_api_key_id = 'key'"
    ).fetch_one(&database.pool).await.unwrap();
    assert_eq!(resumed.0, old_end);
    assert_eq!(resumed.1, timezone.days_after(now, 7).unwrap());
    changed
        .settle(ClientBudgetCharge {
            completed_at: (old_end - chrono::Duration::seconds(1)).into(),
            ..charge("key", "late-cutover", "2")
        })
        .await
        .unwrap();
    assert_eq!(
        status(&database, "key").await.weekly_used_usd.canonical(),
        "0"
    );
    changed
        .settle(charge("key", "after-cutover", "3"))
        .await
        .unwrap();
    assert_eq!(
        status(&database, "key").await.weekly_used_usd.canonical(),
        "3"
    );
    database.close().await;
}

#[tokio::test]
async fn failed_settlement_retains_native_database_code_through_the_next_admission() {
    let Some(database) = TestDatabase::create("budget_native_failure").await else {
        return;
    };
    sqlx::query("alter table client_api_keys rename to hidden_test_keys")
        .execute(&database.pool)
        .await
        .unwrap();
    let budgets = PgClientBudgetStore::new(database.pool.clone());
    let error = budgets
        .settle(charge("missing-key", "native-error", "1"))
        .await
        .unwrap_err();
    fn assert_native_code(error: &(dyn std::error::Error + 'static)) {
        let mut source = Some(error);
        while let Some(error) = source {
            if let Some(sqlx::Error::Database(error)) = error.downcast_ref::<sqlx::Error>() {
                assert_eq!(error.code().as_deref(), Some("42P01"));
                return;
            }
            source = error.source();
        }
        panic!("native database failure was lost");
    }
    assert_native_code(&error);
    let retried = budgets.admit(key_id("missing-key")).await.unwrap_err();
    assert_eq!(
        retried.kind(),
        GatewayErrorKind::ProviderInfrastructureUnavailable
    );
    assert_native_code(&retried);
    assert!(
        retried
            .error_details()
            .unwrap()
            .as_str()
            .contains("client_api_keys")
    );
    database.close().await;
}
