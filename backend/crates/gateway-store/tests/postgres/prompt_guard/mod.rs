use super::TestDatabase;
use gateway_admin::ports::retention::RetentionStore as _;
use gateway_admin::{
    model::{AdminConflictReason, AdminErrorKind, MutationActor, MutationContext},
    ports::prompt_guard::{
        CandidateAction, CandidateMetadataUpdate, CandidateUpdate, GuardIncident, GuardListQuery,
        PromptGuardStore,
    },
};
use gateway_store::postgres::prompt_guard::PgPromptGuardStore;
use serde_json::{Value, json};

#[tokio::test]
async fn published_metadata_update_is_atomic_and_preserves_matching_rules() {
    let Some(db) = TestDatabase::create("guard_metadata_transaction").await else {
        return;
    };
    let store = PgPromptGuardStore::new(db.pool.clone());
    let context = MutationContext {
        source_ip: None,
        client_ip: None,
        ip_source: None,
        actor: MutationActor::System,
        request_id: "guard-metadata".into(),
    };
    let draft = store
        .save_candidate(
            &context,
            CandidateUpdate {
                id: 0,
                revision: 0,
                rule: serde_json::from_value(json!({
                    "id":"custom_metadata", "pattern":"alpha", "category":"malicious", "weight":50,
                    "name":"原名称", "summary":"原说明", "allPatterns":["omega"]
                }))
                .unwrap(),
                rationale: "original rationale".into(),
            },
        )
        .await
        .unwrap();
    let wrong_state = store
        .update_published_metadata(
            &context,
            CandidateMetadataUpdate {
                id: draft.id,
                revision: draft.revision,
                name: "wrong state".into(),
                summary: String::new(),
            },
        )
        .await
        .unwrap_err();
    assert_eq!(wrong_state.kind(), AdminErrorKind::Conflict);
    assert_eq!(wrong_state.conflict_reason(), None);
    let published = store
        .transition(
            &context,
            CandidateAction {
                id: draft.id,
                revision: draft.revision,
                action: "publish".into(),
            },
        )
        .await
        .unwrap();
    let before_revision = store.rules().await.unwrap().revision;
    let before_audit: i64 = sqlx::query_scalar("select count(*) from admin_audit_events")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let stale = store
        .update_published_metadata(
            &context,
            CandidateMetadataUpdate {
                id: published.id,
                revision: draft.revision,
                name: "stale".into(),
                summary: String::new(),
            },
        )
        .await
        .unwrap_err();
    assert_eq!(stale.kind(), AdminErrorKind::Conflict);
    assert_eq!(
        stale.conflict_reason(),
        Some(AdminConflictReason::StaleRevision)
    );
    // 在重新发布的最后一次审计处注入失败，验证停用、保存、规则代次和先前审计全部回滚。
    sqlx::raw_sql("create function reject_guard_republish_audit() returns trigger language plpgsql as $$
        begin
            if new.admin_request_id='guard-rollback' and new.changed_fields @> array['status:published']::text[] then
                raise exception 'injected republish audit failure';
            end if;
            return new;
        end $$;
        create trigger reject_guard_republish_audit before insert on admin_audit_events
        for each row execute function reject_guard_republish_audit();")
        .execute(&db.pool).await.unwrap();
    let failure_context = MutationContext {
        source_ip: None,
        client_ip: None,
        ip_source: None,
        actor: MutationActor::System,
        request_id: "guard-rollback".into(),
    };
    assert!(
        store
            .update_published_metadata(
                &failure_context,
                CandidateMetadataUpdate {
                    id: published.id,
                    revision: published.revision,
                    name: "must roll back".into(),
                    summary: "must roll back".into(),
                }
            )
            .await
            .is_err()
    );
    let unchanged = store.candidate(published.id).await.unwrap();
    assert_eq!(
        serde_json::to_value(&unchanged).unwrap(),
        serde_json::to_value(&published).unwrap()
    );
    assert_eq!(store.rules().await.unwrap().revision, before_revision);
    let audit_count: i64 = sqlx::query_scalar("select count(*) from admin_audit_events")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(audit_count, before_audit);
    let success_context = MutationContext {
        source_ip: None,
        client_ip: None,
        ip_source: None,
        actor: MutationActor::System,
        request_id: "guard-metadata-success".into(),
    };
    let renamed = store
        .update_published_metadata(
            &success_context,
            CandidateMetadataUpdate {
                id: published.id,
                revision: published.revision,
                name: "新名称".into(),
                summary: "新说明".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(renamed.status, "published");
    assert_eq!(renamed.revision, published.revision + 3);
    assert_eq!(renamed.rationale, published.rationale);
    let mut expected = published.rule.unwrap();
    expected.name = "新名称".into();
    expected.summary = "新说明".into();
    assert_eq!(renamed.rule.as_ref(), Some(&expected));
    let snapshot = store.rules().await.unwrap();
    assert_eq!(snapshot.revision, before_revision + 2);
    assert_eq!(snapshot.rules, vec![expected]);
    let fields: Vec<Vec<String>> = sqlx::query_scalar("select changed_fields from admin_audit_events where admin_request_id='guard-metadata-success'")
        .fetch_all(&db.pool).await.unwrap();
    assert_eq!(fields.len(), 3);
    for expected in [
        vec!["status:disabled".to_owned()],
        vec!["rule".to_owned(), "rationale".to_owned()],
        vec!["status:published".to_owned()],
    ] {
        assert!(fields.contains(&expected));
    }
    db.close().await;
}

#[tokio::test]
async fn prompt_guard_block_evidence_deduplicates_and_isolates_locks() {
    let Some(db) = TestDatabase::create("prompt_guard_evidence").await else {
        return;
    };
    let store = PgPromptGuardStore::new(db.pool.clone());
    let incident = GuardIncident {
        request_id: "req_guard_incident".into(),
        client_key_id: "key_guard".into(),
        protocol: "openai".into(),
        model: "model".into(),
        fingerprint: "test_blocks".into(),
        lock_scopes: vec!["session:one".into()],
        evidence: Some(vec!["redacted alpha".into(), "redacted omega".into()]),
        evidence_quality: "complete".into(),
        code: "cyber_policy".into(),
        learning_enabled: true,
    };
    store
        .record_incident(incident.clone(), Some(1))
        .await
        .unwrap();
    store
        .record_incident(incident.clone(), Some(1))
        .await
        .unwrap();
    let page = store
        .candidates(GuardListQuery {
            page: 1,
            page_size: 25,
            protocol: None,
            status: None,
            rule_id: None,
        })
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    let candidate = store.candidate(page.items[0].id).await.unwrap();
    assert_eq!(candidate.evidence_count, 1);
    assert_eq!(candidate.evidence_blocks, incident.evidence);
    assert_eq!(
        candidate.evidence.as_deref(),
        Some("redacted alpha\nredacted omega")
    );
    assert!(
        serde_json::to_value(&candidate)
            .unwrap()
            .get("evidenceBlocks")
            .is_none()
    );
    assert!(
        store
            .is_locked("key_guard", "openai", &["session:one".into()])
            .await
            .unwrap()
    );
    for (key, protocol, scope) in [
        ("other_key", "openai", "session:one"),
        ("key_guard", "anthropic", "session:one"),
        ("key_guard", "openai", "session:two"),
    ] {
        assert!(
            !store
                .is_locked(key, protocol, &[scope.into()])
                .await
                .unwrap()
        );
    }
    for blocks in [json!("flattened"), json!([1]), json!(["x".repeat(8193)])] {
        let valid: bool = sqlx::query_scalar("select prompt_guard_evidence_valid($1)")
            .bind(blocks)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert!(!valid);
    }
    let flat: Option<String> =
        sqlx::query_scalar("select evidence from prompt_guard_candidates where id=$1")
            .bind(candidate.id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert!(flat.is_none());
    let stored: Value =
        sqlx::query_scalar("select evidence_blocks from prompt_guard_candidates where id=$1")
            .bind(candidate.id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(stored, json!(incident.evidence));
    sqlx::query("update prompt_guard_candidates set last_seen_at = now() - interval '40 days'")
        .execute(&db.pool)
        .await
        .unwrap();
    gateway_store::postgres::PgRetentionRepository::new(db.pool.clone())
        .purge_batch(
            gateway_admin::model::retention::RetentionTarget::ModelRequests,
            chrono::Utc::now(),
            gateway_admin::model::retention::RetentionPolicy::try_new(30, 30, 90).unwrap(),
            std::num::NonZeroU32::new(100).unwrap(),
        )
        .await
        .unwrap();
    let expired = store.candidate(candidate.id).await.unwrap();
    assert!(expired.evidence.is_none());
    assert!(expired.evidence_blocks.is_none());
    assert_eq!(expired.evidence_quality, "expired");
    db.close().await;
}

#[tokio::test]
async fn prompt_guard_baseline_accepts_requests_without_assessments() {
    let Some(db) = TestDatabase::create("prompt_guard_baseline").await else {
        return;
    };
    let store = gateway_store::postgres::PgExecutionStore::new(db.pool.clone());
    let request = super::execution::accepted_request("req_without_guard_assessment");
    gateway_core::engine::ExecutionStore::create_model_request(&store, request)
        .await
        .unwrap();
    let observation: Value =
        sqlx::query_scalar("select request_observation_json from model_requests")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let valid: bool = sqlx::query_scalar("select model_request_observation_valid($1)")
        .bind(observation)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert!(valid);
    db.close().await;
}
