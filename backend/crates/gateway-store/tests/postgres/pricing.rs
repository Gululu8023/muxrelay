//! 验证并发价格变更与同步保留其他模型、人工覆盖和冻结快照

use gateway_admin::model::{
    MutationActor, MutationContext,
    pricing::{PricingChange, UpdatePricing},
};
use gateway_core::metering::ModelPriceOverride;
use gateway_store::postgres::{PgRuntimeSnapshotRepository, RuntimeSnapshotRepository};
use serde_json::json;

use super::TestDatabase;

async fn pricing_store(name: &str) -> Option<(TestDatabase, gateway_store::StoreBundle)> {
    let redis_url = crate::support::test_env("MUXRELAY_TEST_REDIS_URL")?;
    let database = TestDatabase::create(name).await?;
    let mut database_url = url::Url::parse(
        &crate::support::test_env("MUXRELAY_TEST_DATABASE_URL").expect("test database URL"),
    )
    .unwrap();
    database_url
        .query_pairs_mut()
        .append_pair("options", &format!("-csearch_path={}", database.schema));
    let mut config: gateway_store::StoreConfig = serde_json::from_value(json!({
        "database":crate::support::config_connection(database_url),
        "redis":crate::support::config_connection(url::Url::parse(&redis_url).unwrap()),
    }))
    .unwrap();
    let runtime = tempfile::tempdir().unwrap();
    config.resolve_and_validate(runtime.path()).unwrap();
    let bundle = gateway_store::initialize(config).await.unwrap();
    Some((database, bundle))
}

#[tokio::test]
async fn concurrent_price_edits_preserve_other_models_and_sync_preserves_manual_prices() {
    let Some((database, bundle)) = pricing_store("pricing").await else {
        return;
    };
    let settings = bundle.admin_ports().settings();
    let context = MutationContext {
        source_ip: None,
        client_ip: None,
        ip_source: None,
        actor: MutationActor::System,
        request_id: "pricing-test".to_owned(),
    };
    let pricing: ModelPriceOverride = serde_json::from_value(json!({
        "multiplierBps":12500,
        "bands":{"standard":{"input":"2","output":"10","cacheRead":"0","cacheWrite":"1"}}
    }))
    .unwrap();
    let update = |model: &str, change, config_revision| UpdatePricing {
        config_revision,
        provider: "openai".to_owned(),
        models: vec![model.to_owned()],
        change,
    };
    let revision = settings.load_pricing().await.unwrap().config_revision;
    let (first, second) = tokio::join!(
        settings.update_pricing(
            update("model-a", PricingChange::Replace(pricing.clone()), revision),
            &context
        ),
        settings.update_pricing(
            update("model-b", PricingChange::Replace(pricing.clone()), revision),
            &context
        ),
    );
    assert_ne!(first.is_ok(), second.is_ok());
    let missing = if first.is_err() { "model-a" } else { "model-b" };
    settings
        .update_pricing(
            update(
                missing,
                PricingChange::Replace(pricing.clone()),
                settings.load_pricing().await.unwrap().config_revision,
            ),
            &context,
        )
        .await
        .unwrap();
    let stored = settings.load_pricing().await.unwrap();
    assert_eq!(stored.overrides["openai"].len(), 2);

    let mut source = stored.overrides.clone();
    source
        .get_mut("openai")
        .unwrap()
        .get_mut("model-a")
        .unwrap()
        .bands
        .get_mut("standard")
        .unwrap()
        .input = "9".to_owned().try_into().unwrap();
    settings
        .sync_pricing(
            source
                .iter()
                .map(|(provider, models)| {
                    (
                        provider.clone(),
                        models
                            .iter()
                            .map(|(model, price)| (model.clone(), Some(price.clone())))
                            .collect(),
                    )
                })
                .collect(),
            settings.load_pricing().await.unwrap().config_revision,
            &context,
        )
        .await
        .unwrap();
    let stored = settings.load_pricing().await.unwrap();
    assert_eq!(stored.overrides["openai"]["model-a"], pricing);
    assert!(stored.synced_at.is_some());
    for _ in 0..2 {
        settings
            .update_pricing(
                update(
                    "model-a",
                    PricingChange::Multiplier(20000),
                    settings.load_pricing().await.unwrap().config_revision,
                ),
                &context,
            )
            .await
            .unwrap();
    }
    let snapshot = PgRuntimeSnapshotRepository::new(database.pool.clone());
    let frozen = snapshot.load_runtime_snapshot().await.unwrap();
    let frozen_pricing: gateway_core::metering::PricingOverrides =
        serde_json::from_value(serde_json::to_value(&frozen.settings).unwrap()["pricing"].clone())
            .unwrap();
    assert_eq!(frozen_pricing["openai"]["model-a"].multiplier_bps, 20000);
    assert_eq!(frozen_pricing["openai"]["model-a"].bands, pricing.bands);

    settings
        .update_pricing(
            update(
                "model-a",
                PricingChange::Reset,
                settings.load_pricing().await.unwrap().config_revision,
            ),
            &context,
        )
        .await
        .unwrap();
    let restored = snapshot.load_runtime_snapshot().await.unwrap();
    let restored_pricing: gateway_core::metering::PricingOverrides = serde_json::from_value(
        serde_json::to_value(&restored.settings).unwrap()["pricing"].clone(),
    )
    .unwrap();
    assert_eq!(
        restored_pricing["openai"]["model-a"],
        source["openai"]["model-a"]
    );
    assert_eq!(restored_pricing["openai"]["model-b"], pricing);
    assert_eq!(frozen_pricing["openai"]["model-a"].multiplier_bps, 20000);
    let audits: i64 = sqlx::query_scalar("select count(*) from admin_audit_events where action in ('pricing.update', 'pricing.sync')")
        .fetch_one(&database.pool).await.unwrap();
    assert_eq!(audits, 7);
    drop(settings);
    drop(bundle);
    database.close().await;
}

#[tokio::test]
async fn deleting_pricing_removes_both_layers_and_preserves_other_models_and_frozen_snapshots() {
    let Some((database, bundle)) = pricing_store("pricing_delete").await else {
        return;
    };
    let settings = bundle.admin_ports().settings();
    let context = MutationContext {
        source_ip: None,
        client_ip: None,
        ip_source: None,
        actor: MutationActor::System,
        request_id: "pricing-delete-test".to_owned(),
    };
    let value = json!({
        "multiplierBps":10000,
        "bands":{"standard":{"input":"2","output":"10","cacheRead":"0","cacheWrite":"1"}}
    });
    settings
        .sync_pricing(
            serde_json::from_value(json!({
                "openai":{"shared":value,"synced-only":value,"untouched":value},
                "xai":{"shared":value}
            }))
            .unwrap(),
            settings.load_pricing().await.unwrap().config_revision,
            &context,
        )
        .await
        .unwrap();
    settings
        .update_pricing(
            UpdatePricing {
                config_revision: settings.load_pricing().await.unwrap().config_revision,
                provider: "openai".to_owned(),
                models: vec![
                    "shared".to_owned(),
                    "custom-only".to_owned(),
                    "untouched".to_owned(),
                ],
                change: PricingChange::Replace(serde_json::from_value(value.clone()).unwrap()),
            },
            &context,
        )
        .await
        .unwrap();
    let repository = PgRuntimeSnapshotRepository::new(database.pool.clone());
    let frozen = repository.load_runtime_snapshot().await.unwrap();
    let frozen_pricing: gateway_core::metering::PricingOverrides =
        serde_json::from_value(serde_json::to_value(&frozen.settings).unwrap()["pricing"].clone())
            .unwrap();
    let synced_at = settings.load_pricing().await.unwrap().synced_at;
    settings
        .update_pricing(
            UpdatePricing {
                config_revision: settings.load_pricing().await.unwrap().config_revision,
                provider: "openai".to_owned(),
                models: vec![
                    "shared".to_owned(),
                    "synced-only".to_owned(),
                    "custom-only".to_owned(),
                ],
                change: PricingChange::Delete,
            },
            &context,
        )
        .await
        .unwrap();
    let stored = settings.load_pricing().await.unwrap();
    assert_eq!(
        serde_json::to_value(&stored.overrides).unwrap(),
        json!({"openai":{"untouched":value}})
    );
    assert_eq!(
        serde_json::to_value(&stored.synced).unwrap(),
        json!({"openai":{"untouched":value},"xai":{"shared":value}})
    );
    assert_eq!(stored.synced_at, synced_at);
    let current = repository.load_runtime_snapshot().await.unwrap();
    let current_pricing: gateway_core::metering::PricingOverrides =
        serde_json::from_value(serde_json::to_value(&current.settings).unwrap()["pricing"].clone())
            .unwrap();
    assert_eq!(current_pricing["openai"].len(), 1);
    assert!(current_pricing["xai"].contains_key("shared"));
    assert_eq!(frozen_pricing["openai"].len(), 4);
    let audits: i64 = sqlx::query_scalar(
        "select count(*) from admin_audit_events where action = 'pricing.update'",
    )
    .fetch_one(&database.pool)
    .await
    .unwrap();
    assert_eq!(audits, 6);
    drop(settings);
    drop(bundle);
    database.close().await;
}

#[tokio::test]
async fn concurrent_pricing_syncs_merge_selected_changes_and_remove_only_selected_models() {
    let Some((database, bundle)) = pricing_store("pricing_selection").await else {
        return;
    };
    let settings = bundle.admin_ports().settings();
    let context = MutationContext {
        source_ip: None,
        client_ip: None,
        ip_source: None,
        actor: MutationActor::System,
        request_id: "pricing-selection-test".to_owned(),
    };
    let price = json!({
        "multiplierBps":10000,
        "bands":{"standard":{"input":"2","output":"10","cacheRead":"0","cacheWrite":"1"}}
    });
    let patch = |value| {
        serde_json::from_value::<gateway_admin::model::pricing::PricingSyncChanges>(value).unwrap()
    };
    let revision = settings.load_pricing().await.unwrap().config_revision;
    let (first, second) = tokio::join!(
        settings.sync_pricing(
            patch(json!({"openai": {"model-a": price}})),
            revision,
            &context
        ),
        settings.sync_pricing(
            patch(json!({
                "openai": {"model-b": price},
                "xai": {"model-a": price},
            })),
            revision,
            &context
        ),
    );
    assert_ne!(first.is_ok(), second.is_ok());
    let missing = if first.is_err() {
        json!({"openai":{"model-a":price}})
    } else {
        json!({"openai":{"model-b":price},"xai":{"model-a":price}})
    };
    settings
        .sync_pricing(
            patch(missing),
            settings.load_pricing().await.unwrap().config_revision,
            &context,
        )
        .await
        .unwrap();
    let stored = settings.load_pricing().await.unwrap();
    assert_eq!(
        serde_json::to_value(&stored.synced).unwrap(),
        json!({
            "openai": {"model-a": price, "model-b": price},
            "xai": {"model-a": price}
        })
    );
    let snapshot = PgRuntimeSnapshotRepository::new(database.pool.clone())
        .load_runtime_snapshot()
        .await
        .unwrap();
    let snapshot_pricing: gateway_core::metering::PricingOverrides = serde_json::from_value(
        serde_json::to_value(&snapshot.settings).unwrap()["pricing"].clone(),
    )
    .unwrap();
    assert!(snapshot_pricing["xai"].contains_key("model-a"));
    settings
        .sync_pricing(
            patch(json!({"openai": {"model-a": null}})),
            settings.load_pricing().await.unwrap().config_revision,
            &context,
        )
        .await
        .unwrap();
    let stored = settings.load_pricing().await.unwrap();
    assert_eq!(
        serde_json::to_value(&stored.synced).unwrap(),
        json!({
            "openai": {"model-b": price},
            "xai": {"model-a": price}
        })
    );
    let before = stored;
    assert!(
        settings
            .sync_pricing(
                patch(json!({
                    "openai": {"model-b": null}, "__invalid": {"model-c": price}
                })),
                settings.load_pricing().await.unwrap().config_revision,
                &context
            )
            .await
            .is_err()
    );
    assert_eq!(settings.load_pricing().await.unwrap(), before);
    let audits: i64 =
        sqlx::query_scalar("select count(*) from admin_audit_events where action = 'pricing.sync'")
            .fetch_one(&database.pool)
            .await
            .unwrap();
    assert_eq!(audits, 4);
    drop(settings);
    drop(bundle);
    database.close().await;
}
