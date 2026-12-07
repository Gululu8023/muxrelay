//! 原生凭据导入提交后触发 Provider 额度读取

use super::super::{
    AdminHarness,
    accounts::{FakeAccountStore, FakeProviderAdmin, context, document, events},
};
use gateway_admin::model::provider_credentials::ImportCredentials;
use gateway_core::routing::ProviderKind;

#[tokio::test]
async fn native_import_should_use_provider_quota() {
    let events = events();
    let provider = FakeProviderAdmin::new("openai", events.clone());
    provider.set_import_account_ids(&["acct_test"]);
    let store = FakeAccountStore::new("openai", events);
    let services = AdminHarness::new()
        .provider(provider.clone())
        .accounts(store)
        .build()
        .await;

    services
        .credentials()
        .for_provider(&ProviderKind::new("openai").unwrap())
        .unwrap()
        .import_document(ImportCredentials {
            outbound_proxy_id: None,
            settings: None,
            context: context("import-native"),
            document: document(),
        })
        .await
        .expect("native import");
    provider.wait_for_quota_requests(1).await;
    assert_eq!(
        provider.quota_requests()[0].account_id.as_str(),
        "acct_test"
    );
}
