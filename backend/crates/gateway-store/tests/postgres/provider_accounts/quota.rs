//! 原生额度存储的凭据版本隔离、版本读取与大快照生命周期

use super::*;

#[tokio::test]
async fn credential_changes_and_deletion_reject_in_flight_quota_writes() {
    for change in ["credential", "deleted"] {
        let Some(database) = TestDatabase::create("quota_connection").await else {
            return;
        };
        let repository = PgProviderAccountRepository::new(database.pool.clone());
        repository
            .insert_provider_account(account("acct_peer", "fixture"))
            .await
            .unwrap();
        let id = ProviderAccountId::new("acct_peer").unwrap();
        let current = repository.get_account(&id).await.unwrap().unwrap();
        let observation = QuotaObservation {
            quota_pause: None,
            account_id: id.clone(),
            expected_revision: current.revision(),
            quota: OpaqueProviderData::new(json!({"value":"late"}).as_object().unwrap().clone()),
            observed_at: SystemTime::now(),
            plan_type: None,
            state: QuotaState::unknown(),
        };
        let sql = match change {
            "credential" => {
                "update provider_accounts set credential_revision = credential_revision + 1 where id = 'acct_peer'"
            }
            _ => "delete from provider_accounts where id = 'acct_peer'",
        };
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&database.pool)
            .await
            .unwrap();
        assert_eq!(
            repository
                .compare_and_swap_quota(observation)
                .await
                .unwrap(),
            QuotaWriteOutcome::Conflict,
            "{change}"
        );
        assert!(repository.get_quotas(&[id]).await.unwrap().is_empty());
        database.close().await;
    }
}

#[tokio::test]
async fn large_quota_uses_shared_snapshot_and_cannot_reappear_after_revocation() {
    let Some(database) = TestDatabase::create("large_quota").await else {
        return;
    };
    let repository = PgProviderAccountRepository::new(database.pool.clone());
    repository
        .insert_provider_account(account("acct_peer", "fixture"))
        .await
        .unwrap();
    let id = ProviderAccountId::new("acct_peer").unwrap();
    let current = repository.get_account(&id).await.unwrap().unwrap();
    let now = SystemTime::now();
    let observation = QuotaObservation {
        quota_pause: None,
        account_id: id.clone(),
        expected_revision: current.revision(),
        quota: OpaqueProviderData::new(
            json!({"payload":"x".repeat(2 * 1024 * 1024)})
                .as_object()
                .unwrap()
                .clone(),
        ),
        observed_at: now,
        plan_type: None,
        state: QuotaState::unknown(),
    };
    assert_eq!(
        repository
            .compare_and_swap_quota(observation.clone())
            .await
            .unwrap(),
        QuotaWriteOutcome::Updated
    );
    assert!(repository.load_current_credential(&id).await.is_ok());
    let versions = repository
        .get_quota_versions(std::slice::from_ref(&id))
        .await
        .unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].credential_revision, current.revision());
    assert_eq!(
        repository
            .get_quotas(std::slice::from_ref(&id))
            .await
            .unwrap()[0]
            .quota,
        observation.quota
    );
    let mut cleared = observation.clone();
    cleared.quota = OpaqueProviderData::new(Default::default());
    cleared.observed_at = now + Duration::from_secs(1);
    repository.compare_and_swap_quota(cleared).await.unwrap();
    assert_eq!(
        repository
            .compare_and_swap_quota(observation)
            .await
            .unwrap(),
        QuotaWriteOutcome::Conflict
    );
    assert!(
        repository
            .get_quotas(std::slice::from_ref(&id))
            .await
            .unwrap()[0]
            .quota
            .expose_to_provider()
            .is_empty()
    );
    repository.set_enabled(&id, false).await.unwrap();
    repository.delete_account(&id).await.unwrap();
    assert!(
        repository
            .get_quota_versions(&[id])
            .await
            .unwrap()
            .is_empty()
    );
    database.close().await;
}

#[tokio::test]
async fn snapshot_commit_preserves_newer_quota_failure() {
    let Some(database) = TestDatabase::create("quota_connection_evidence").await else {
        return;
    };
    let repository = PgProviderAccountRepository::new(database.pool.clone());
    repository
        .insert_provider_account(account("acct_peer", "fixture"))
        .await
        .unwrap();
    let id = ProviderAccountId::new("acct_peer").unwrap();
    let current = repository.get_account(&id).await.unwrap().unwrap();
    let now = SystemTime::now();
    repository
        .apply_quota_access(QuotaAccessChange {
            account_id: id.clone(),
            expected_revision: current.revision(),
            state: QuotaState::exhausted(
                QuotaEvidence::UsageLimitReached,
                now + Duration::from_secs(1),
                None,
            ),
        })
        .await
        .unwrap();
    let observation = QuotaObservation {
        quota_pause: None,
        account_id: id.clone(),
        expected_revision: current.revision(),
        quota: OpaqueProviderData::new(json!({"observed":"valid"}).as_object().unwrap().clone()),
        observed_at: now,
        plan_type: None,
        state: QuotaState::allowed(now),
    };
    assert_eq!(
        repository
            .compare_and_swap_quota(observation)
            .await
            .unwrap(),
        QuotaWriteOutcome::Updated
    );
    assert!(
        repository
            .get_account(&id)
            .await
            .unwrap()
            .unwrap()
            .quota()
            .is_exhausted()
    );
    database.close().await;
}
