use super::*;
use futures::future::BoxFuture;
use gateway_core::provider_ports::{
    ProviderAccountAdmission, ProviderSessionAlias, ProviderSessionBinding, ProviderStoreError,
};
use std::{collections::BTreeMap, sync::Mutex};

#[derive(Default)]
struct MemoryResources {
    values: Mutex<BTreeMap<String, ProviderEphemeralResource>>,
    ttls: Mutex<Vec<Duration>>,
}
impl ProviderSessionAffinityPort for MemoryResources {
    fn load_resource<'a>(
        &'a self,
        _: &'a ProviderKind,
        key: &'a ProviderSessionAffinityKey,
    ) -> BoxFuture<'a, Result<Option<ProviderEphemeralResource>, ProviderStoreError>> {
        Box::pin(async move {
            Ok(self
                .values
                .lock()
                .unwrap()
                .get(key.expose_to_store())
                .cloned())
        })
    }
    fn create_resource<'a>(
        &'a self,
        _: &'a ProviderKind,
        key: &'a ProviderSessionAffinityKey,
        payload: &'a str,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<ProviderEphemeralResource>, ProviderStoreError>> {
        Box::pin(async move {
            self.ttls.lock().unwrap().push(ttl);
            let mut values = self.values.lock().unwrap();
            let resource = ProviderEphemeralResource::new(
                Uuid::new_v4().simple().to_string(),
                payload.to_owned(),
            )?;
            if let std::collections::btree_map::Entry::Vacant(entry) =
                values.entry(key.expose_to_store().to_owned())
            {
                entry.insert(resource.clone());
                Ok(Some(resource))
            } else {
                Ok(None)
            }
        })
    }
    fn compare_exchange_resource<'a>(
        &'a self,
        _: &'a ProviderKind,
        key: &'a ProviderSessionAffinityKey,
        expected: &'a ProviderEphemeralResource,
        payload: &'a str,
    ) -> BoxFuture<'a, Result<Option<ProviderEphemeralResource>, ProviderStoreError>> {
        Box::pin(async move {
            let mut values = self.values.lock().unwrap();
            if let Some(current) = values.get_mut(key.expose_to_store())
                && current == expected
            {
                let next = ProviderEphemeralResource::new(
                    Uuid::new_v4().simple().to_string(),
                    payload.to_owned(),
                )?;
                *current = next.clone();
                return Ok(Some(next));
            }
            Ok(None)
        })
    }
    fn load<'a>(
        &'a self,
        _: &'a ProviderKind,
        _: &'a ProviderSessionAffinityKey,
    ) -> BoxFuture<'a, Result<Option<ProviderSessionBinding>, ProviderStoreError>> {
        Box::pin(async { Ok(None) })
    }
    fn round_robin_cursor<'a>(
        &'a self,
        _: &'a ProviderKind,
        _: &'a gateway_core::policy::ClientApiKeyId,
    ) -> BoxFuture<'a, Result<u64, ProviderStoreError>> {
        Box::pin(async { Ok(0) })
    }
    fn admit_account<'a>(
        &'a self,
        _: &'a ProviderKind,
        _: ProviderAccountAdmission<'a>,
    ) -> BoxFuture<'a, Result<bool, ProviderStoreError>> {
        Box::pin(async { Ok(false) })
    }
    fn load_alias<'a>(
        &'a self,
        _: &'a ProviderKind,
        _: &'a ProviderSessionAffinityKey,
    ) -> BoxFuture<'a, Result<Option<ProviderSessionAlias>, ProviderStoreError>> {
        Box::pin(async { Ok(None) })
    }
    fn bind_alias<'a>(
        &'a self,
        _: &'a ProviderKind,
        _: &'a ProviderSessionAffinityKey,
        _: &'a ProviderSessionAlias,
        _: Duration,
    ) -> BoxFuture<'a, Result<bool, ProviderStoreError>> {
        Box::pin(async { Ok(false) })
    }
}

fn test_binding() -> VideoBinding {
    VideoBinding {
        client_key_id: "key_A".to_owned(),
        account_id: "acct_A".to_owned(),
        oauth_identity: "a".repeat(64),
        model: "gpt-6.3-astra".to_owned(),
        file_id: "file_synthetic".to_owned(),
        expires_at: unix_seconds() + 600,
        state: VideoState::Ready {
            metadata: json!({"duration_seconds":8}),
        },
    }
}
fn input() -> ReadInput {
    ReadInput {
        video_id: "video_11111111111111111111111111111111".to_owned(),
        start_seconds: 0.0,
        end_seconds: 7.792,
        fps: 2.0,
        resolution: Some(json!(480)),
        modalities: vec!["frames".to_owned(), "audio".to_owned()],
        cursor: None,
    }
}

#[tokio::test]
async fn gateway_cursor_binds_identity_parameters_and_fixed_video_expiry() {
    let store = MemoryResources::default();
    let provider = ProviderKind::new("openai").unwrap();
    let binding = test_binding();
    let request = input();
    let scope = VideoCursorScope::new("key_A", &binding, &request);
    let token = scope
        .issue(&store, &provider, "private-upstream-cursor")
        .await
        .unwrap();
    assert!(valid_gateway_cursor(&token));
    assert!(!token.contains("private-upstream"));
    assert!(store.ttls.lock().unwrap()[0] <= Duration::from_secs(600));
    assert!(
        VideoCursorScope::new("key_B", &binding, &request)
            .consume(&store, &provider, &token)
            .await
            .is_err()
    );
    let mut wrong = input();
    wrong.end_seconds = 6.0;
    let error = VideoCursorScope::new("key_A", &binding, &wrong)
        .consume(&store, &provider, &token)
        .await
        .unwrap_err();
    assert_eq!(
        error.client_visible_upstream_error().unwrap().code(),
        Some("video_cursor_parameters_mismatch")
    );
    let mut other = test_binding();
    other.oauth_identity = "b".repeat(64);
    assert!(
        VideoCursorScope::new("key_A", &other, &request)
            .consume(&store, &provider, &token)
            .await
            .is_err()
    );
    let mut normalized = input();
    normalized.modalities.reverse();
    assert!(
        VideoCursorScope::new("key_A", &binding, &normalized)
            .consume(&store, &provider, &token)
            .await
            .is_err()
    );
    assert_eq!(
        scope.consume(&store, &provider, &token).await.unwrap(),
        "private-upstream-cursor"
    );
    assert!(scope.consume(&store, &provider, &token).await.is_err());
    assert!(
        store
            .values
            .lock()
            .unwrap()
            .values()
            .all(|snapshot| !snapshot.payload().contains("private-upstream-cursor"))
    );
}

#[tokio::test]
async fn gateway_cursor_is_consumed_once_and_expired_snapshots_are_rejected() {
    let store = MemoryResources::default();
    let provider = ProviderKind::new("openai").unwrap();
    let binding = test_binding();
    let request = input();
    let scope = VideoCursorScope::new("key_A", &binding, &request);
    let token = scope
        .issue(&store, &provider, "private-once")
        .await
        .unwrap();
    let (first, second) = futures::join!(
        scope.consume(&store, &provider, &token),
        scope.consume(&store, &provider, &token)
    );
    assert_eq!([first, second].into_iter().filter(Result::is_ok).count(), 1);
    let token = scope
        .issue(&store, &provider, "private-expired")
        .await
        .unwrap();
    for snapshot in store.values.lock().unwrap().values_mut() {
        let mut record: Value = serde_json::from_str(snapshot.payload()).unwrap();
        record["expires_at"] = json!(0);
        *snapshot =
            ProviderEphemeralResource::new(Uuid::new_v4().simple().to_string(), record.to_string())
                .unwrap();
    }
    assert!(scope.consume(&store, &provider, &token).await.is_err());
}
