use super::{codex_model_presentation, compile_model_capabilities};
use crate::transport::parse_codex_model_catalog;
use serde_json::json;

#[test]
fn compiled_video_create_routes_with_a_real_nonempty_model_catalog() {
    use bytes::Bytes;
    use gateway_core::{
        account::ProviderAccountId,
        operation::{
            CapabilityRequirements, Operation, OperationKind, ProviderHttpMethod,
            ProviderHttpRequest, RawHttpPayload,
        },
        routing::{
            ClientRoutingScope, ConfigRevision, FrozenAccountScope, ProviderKind, ProviderModel,
            RoutingContext, RuntimeAccount, RuntimeAccountDirectory, RuntimeSnapshot,
        },
    };
    use std::{
        collections::{BTreeMap, BTreeSet},
        sync::Arc,
    };
    let catalog = parse_codex_model_catalog(&serde_json::to_vec(&json!({"models":[{"slug":"gpt-6.3-astra","display_name":"GPT-6.3 Astra","input_modalities":["text","image","audio"]}]})).unwrap(), None).unwrap();
    let compiled = compile_model_capabilities(&catalog.models()[0]);
    assert!(
        compiled
            .capabilities()
            .supports_provider_http_endpoint("media_video_create")
    );
    assert!(
        compiled
            .capabilities()
            .match_requirements(&CapabilityRequirements::new(OperationKind::ProviderHttp))
            .is_none()
    );
    let provider = ProviderKind::new("openai").unwrap();
    let scope = Arc::new(FrozenAccountScope::new(
        Arc::new(RuntimeAccountDirectory::new(BTreeMap::from([(
            ProviderAccountId::new("acct_video_catalog").unwrap(),
            RuntimeAccount::new(provider.clone(), BTreeSet::new()),
        )]))),
        ClientRoutingScope::all_accounts(),
    ));
    let snapshot = RuntimeSnapshot::new(
        ConfigRevision::new(1).unwrap(),
        gateway_core::settings::SettingsValues::new(2, "smart", BTreeMap::new(), None, None),
        vec![provider.clone()],
        vec![ProviderModel::new(
            provider.clone(),
            compiled.upstream_model().clone(),
            compiled.capabilities().clone(),
        )],
        Vec::new(),
    )
    .unwrap();
    for (endpoint, allowed) in [
        ("media_video_create", true),
        ("unknown_http_endpoint", false),
    ] {
        let operation = Operation::ProviderHttp(
            ProviderHttpRequest::new(
                endpoint,
                ProviderHttpMethod::Post,
                None,
                Vec::new(),
                RawHttpPayload::new("openai", Bytes::from_static(b"{}")).unwrap(),
            )
            .unwrap(),
        );
        assert_eq!(
            snapshot
                .plan_provider_endpoint(
                    &provider,
                    Some(compiled.upstream_model()),
                    &operation,
                    scope.clone(),
                    &RoutingContext::default()
                )
                .is_ok(),
            allowed
        );
    }
}

#[test]
fn adapted_presentation_preserves_declared_audio_and_unknown_evidence() {
    for (modalities, expected) in [
        (None, None),
        (Some(json!(["text", "image"])), Some(false)),
        (Some(json!(["text", "future_modality"])), None),
        (Some(json!(["text", "image", "audio"])), Some(true)),
    ] {
        let mut model = json!({"slug": "gpt-audio", "display_name": "Audio"});
        if let Some(modalities) = modalities {
            model["input_modalities"] = modalities;
        }
        let catalog = parse_codex_model_catalog(
            &serde_json::to_vec(&json!({"models": [model]})).unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(
            codex_model_presentation(&catalog.models()[0]).audio_input(),
            expected
        );
    }
}
