//! 视频资源跨 Provider 实例恢复、单次上传确认、权限及 OAuth 身份绑定。

use super::*;
use gateway_core::error::ProviderError;
use gateway_core::operation::{ProviderHttpMethod, ProviderHttpRequest, RawHttpPayload};
use wiremock::matchers::{body_partial_json, method, path};

const MODEL: &str = "gpt-6.3-astra";
const ACCOUNT: &str = "acct_provider_contract";

fn isolated_context(client: &str, scope: Arc<FrozenAccountScope>) -> AttemptContext {
    AttemptContext::new(
        RequestAttemptContext::new(
            ModelRequestId::new("req_video_scope").unwrap(),
            ClientApiKeyId::new(client).unwrap(),
        ),
        NonZeroU32::new(1).unwrap(),
        SystemTime::now() + Duration::from_secs(30),
        account_policy(),
        AccountAttemptContext::new(BTreeSet::new(), None, None).with_account_scope(scope),
        None,
        CancellationToken::new(),
    )
}

fn video_request(endpoint: &str, body: Value) -> ProviderRequest {
    let provider = ProviderKind::new("openai").unwrap();
    let operation = Operation::ProviderHttp(
        ProviderHttpRequest::new(
            endpoint,
            ProviderHttpMethod::Post,
            None,
            Vec::new(),
            RawHttpPayload::new("openai", Bytes::from(body.to_string())).unwrap(),
        )
        .unwrap(),
    );
    let snapshot = RuntimeSnapshot::new(
        ConfigRevision::new(1).unwrap(),
        gateway_core::settings::SettingsValues::new(2, "smart", BTreeMap::new(), None, None),
        vec![provider.clone()],
        vec![ProviderModel::new(
            provider.clone(),
            UpstreamModelId::new(MODEL).unwrap(),
            ModelCapabilities::new(BTreeSet::from([OperationKind::Generate]), None)
                .with_provider_http_endpoint("media_video_create")
                .with_upstream_feature_validation(),
        )],
        Vec::new(),
    )
    .unwrap();
    let model = (endpoint == "media_video_create").then(|| UpstreamModelId::new(MODEL).unwrap());
    let plan = snapshot
        .plan_provider_endpoint(
            &provider,
            model.as_ref(),
            &operation,
            contract_account_scope(),
            &RoutingContext::default(),
        )
        .unwrap();
    ProviderRequest::new(operation, plan.candidates()[0].clone())
}

async fn response(
    provider: Arc<CodexProvider>,
    request: ProviderRequest,
) -> Result<Value, ProviderError> {
    let candidate = request.candidate().clone();
    let mut stream = provider
        .execute(
            request,
            context("req_video_fixture", CancellationToken::new()),
        )
        .await?;
    assert!(stream.metadata().confirms(&candidate));
    let mut values = Vec::new();
    while let Some(event) = stream.next().await {
        let event = event?;
        if let Some(wire) = event.wire_event() {
            assert_eq!(wire.protocol(), "openai");
            values.push(serde_json::from_slice::<Value>(wire.raw_json_body().unwrap()).unwrap());
        }
        assert!(!event.canonical_facts().iter().any(|fact| matches!(
            fact,
            GatewayEvent::Usage(_) | GatewayEvent::CalculatedCost(_)
        )));
    }
    assert_eq!(values.len(), 1);
    Ok(values.remove(0))
}

async fn upload(server: &MockServer) {
    Mock::given(method("POST")).and(path("/files"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "file_id":"file_private_video","upload_url":"https://storage.invalid/clip?sig=upload-secret",
            "upload_headers":{"x-ms-blob-type":"BlockBlob"}
        }))).expect(1).mount(server).await;
}

async fn create(provider: Arc<CodexProvider>) -> String {
    let created = response(
        provider,
        video_request(
            "media_video_create",
            json!({
                "filename":"clip.mp4","size_bytes":128,"mime_type":"video/mp4","model":MODEL
            }),
        ),
    )
    .await
    .unwrap();
    let id = created["video_id"].as_str().unwrap();
    assert!(id.starts_with("video_"));
    assert_eq!(id.len(), 38);
    assert!(!created.to_string().contains("file_private_video"));
    assert_eq!(created["upload_headers"]["x-ms-blob-type"], "BlockBlob");
    id.to_owned()
}

async fn rpc(server: &MockServer) {
    Mock::given(method("POST"))
        .and(path("/ps/mcp"))
        .and(body_partial_json(json!({"method":"initialize"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({"jsonrpc":"2.0","id":0,"result":{"protocolVersion":"2025-06-18"}}),
        ))
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path("/ps/mcp"))
        .and(body_partial_json(
            json!({"method":"notifications/initialized"}),
        ))
        .respond_with(ResponseTemplate::new(202))
        .mount(server)
        .await;
}

#[tokio::test]
async fn video_binding_survives_provider_recreation_and_caches_metadata_without_urls() {
    let server = MockServer::start().await;
    let store = Arc::new(MemoryAccountStore::default());
    create_account(&store, ACCOUNT).await;
    let resources = Arc::new(MemorySessionAffinity::default());
    let provider = provider_with_affinity_and_base_url(&store, resources.clone(), server.uri());
    upload(&server).await;
    let id = create(provider.clone()).await;
    assert!(
        resources
            .resource_payloads()
            .iter()
            .all(|payload| !payload.contains("upload-secret")
                && !payload.contains("storage.invalid")
                && !payload.contains("at-acct"))
    );
    drop(provider);
    // 新实例仅共享 store，证明资源生命周期没有依赖进程内注册表。
    let provider = provider_with_affinity_and_base_url(&store, resources.clone(), server.uri());
    Mock::given(method("POST")).and(path("/files/file_private_video/uploaded"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"status":"success","download_url":"https://storage.invalid/clip?sig=download-secret"})))
        .expect(1).mount(&server).await;
    rpc(&server).await;
    Mock::given(method("POST")).and(path("/ps/mcp")).and(body_partial_json(json!({"method":"tools/call","params":{"name":"video_understanding.get_metadata"}})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"jsonrpc":"2.0","id":1,"result":{"structuredContent":{
            "duration_seconds":4.5,"width":1920,"download_url":"https://private.invalid?secret=value","file_id":"file_private_video"
        }}}))).expect(1).mount(&server).await;
    for _ in 0..2 {
        let completed = response(
            provider.clone(),
            video_request("media_video_complete", json!({"video_id":id})),
        )
        .await
        .unwrap();
        assert_eq!(
            completed,
            json!({"video_id":id,"status":"ready","metadata":{"duration_seconds":4.5,"width":1920}})
        );
    }
    assert!(resources.resource_payloads().iter().all(
        |payload| !payload.contains("download-secret")
            && !payload.contains("storage.invalid")
            && !payload.contains("private.invalid")
    ));
    Mock::given(method("POST")).and(path("/ps/mcp")).and(body_partial_json(json!({"method":"tools/call","params":{"name":"video_understanding.video_view","arguments":{"source_ref":"sediment://file_private_video"}}})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"jsonrpc":"2.0","id":1,"result":{"content":[
            {"type":"text","text":"{\"next_cursor\":\"native-private-cursor\",\"has_more\":true,\"note\":\"frame at 1.25s\"}"},{"type":"image","mimeType":"image/jpeg","data":"aW1hZ2U="},{"type":"audio","mimeType":"audio/wav","data":"YXVkaW8="}
        ]}}))).expect(1).mount(&server).await;
    let read = response(provider.clone(), video_request("media_video_read", json!({"video_id":id,"start_seconds":1.0,"end_seconds":2.0,"modalities":["frames","audio"]}))).await.unwrap();
    assert_eq!(read["content"][1]["data"], "aW1hZ2U=");
    assert_eq!(read["content"][2]["data"], "YXVkaW8=");
    assert_eq!(read["has_more"], true);
    let cursor = read["next_cursor"].as_str().unwrap();
    assert!(cursor.starts_with("vc_"));
    assert!(!read.to_string().contains("native-private-cursor"));
    let mismatch = response(provider.clone(), video_request("media_video_read", json!({
        "video_id":id,"start_seconds":1.0,"end_seconds":2.0,"modalities":["frames"],"cursor":cursor
    }))).await.unwrap_err();
    assert_eq!(
        mismatch.client_visible_upstream_error().unwrap().code(),
        Some("video_cursor_parameters_mismatch")
    );
    Mock::given(method("POST")).and(path("/ps/mcp")).and(body_partial_json(json!({"method":"tools/call","params":{"name":"video_understanding.video_view","arguments":{
        "source_ref":"sediment://file_private_video","start":1.0,"end":2.0,"fps":1.0,"modalities":["frames","audio"],"cursor":"native-private-cursor"
    }}})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"jsonrpc":"2.0","id":1,"result":{"content":[
            {"type":"text","text":"{\"next_cursor\":null,\"has_more\":false}"},
            {"type":"image","mimeType":"image/jpeg","data":"bmV4dA=="}
        ]}}))).with_priority(1).expect(1).mount(&server).await;
    let next = response(provider.clone(), video_request("media_video_read", json!({
        "video_id":id,"start_seconds":1.0,"end_seconds":2.0,"modalities":["frames","audio"],"cursor":cursor
    }))).await.unwrap();
    assert_eq!(next["has_more"], false);
    assert!(next["next_cursor"].is_null());
    assert!(!next.to_string().contains("native-private-cursor"));
    let replay = response(provider.clone(), video_request("media_video_read", json!({
        "video_id":id,"start_seconds":1.0,"end_seconds":2.0,"modalities":["frames","audio"],"cursor":cursor
    }))).await.unwrap_err();
    assert_eq!(
        replay.client_visible_upstream_error().unwrap().code(),
        Some("video_cursor_invalid")
    );
    let error = response(
        provider,
        video_request(
            "media_video_read",
            json!({"video_id":id,"start_seconds":1,"end_seconds":2,"cursor":"unsupported"}),
        ),
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), ProviderErrorKind::InvalidRequest);
    server.verify().await;
}

#[tokio::test]
async fn video_concurrent_complete_confirms_upload_once_and_official_retry_is_retriable() {
    let server = MockServer::start().await;
    let store = Arc::new(MemoryAccountStore::default());
    create_account(&store, ACCOUNT).await;
    let provider = provider_with_affinity_and_base_url(&store, Arc::default(), server.uri());
    upload(&server).await;
    let id = create(provider.clone()).await;
    Mock::given(method("POST"))
        .and(path("/files/file_private_video/uploaded"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_millis(150))
                .set_body_json(json!({"status":"retry"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    let (first, second) = tokio::join!(
        response(
            provider.clone(),
            video_request("media_video_complete", json!({"video_id":id}))
        ),
        response(
            provider.clone(),
            video_request("media_video_complete", json!({"video_id":id}))
        ),
    );
    assert_eq!(first.unwrap()["status"], "processing");
    assert_eq!(second.unwrap()["status"], "processing");
    server.verify().await;
    server.reset().await;
    Mock::given(method("POST"))
        .and(path("/files/file_private_video/uploaded"))
        .respond_with(ResponseTemplate::new(500).set_body_string("private-url-and-secret"))
        .expect(1)
        .mount(&server)
        .await;
    let error = response(
        provider.clone(),
        video_request("media_video_complete", json!({"video_id":id})),
    )
    .await
    .unwrap_err();
    assert!(!format!("{error:?}").contains("private-url-and-secret"));
    assert_eq!(
        response(
            provider,
            video_request("media_video_complete", json!({"video_id":id}))
        )
        .await
        .unwrap()["status"],
        "failed"
    );
    server.verify().await;
}

#[tokio::test]
async fn video_followups_reject_changed_oauth_identity_and_disabled_owner_without_failover() {
    let server = MockServer::start().await;
    let store = Arc::new(MemoryAccountStore::default());
    create_account(&store, ACCOUNT).await;
    let provider = provider_with_affinity_and_base_url(&store, Arc::default(), server.uri());
    upload(&server).await;
    let id = create(provider.clone()).await;
    create_account(&store, "acct_scope_new").await;
    for attempt in [
        isolated_context("other-client", contract_account_scope()),
        isolated_context(
            "key_openai_contract",
            Arc::new(FrozenAccountScope::new(
                Arc::new(RuntimeAccountDirectory::new(BTreeMap::new())),
                ClientRoutingScope::all_accounts(),
            )),
        ),
    ] {
        assert!(
            provider
                .clone()
                .execute(
                    video_request("media_video_complete", json!({"video_id":id})),
                    attempt
                )
                .await
                .is_err()
        );
    }
    store
        .set_enabled(&ProviderAccountId::new(ACCOUNT).unwrap(), false)
        .await
        .unwrap();
    assert!(
        response(
            provider.clone(),
            video_request("media_video_complete", json!({"video_id":id}))
        )
        .await
        .is_err()
    );
    store
        .set_enabled(&ProviderAccountId::new(ACCOUNT).unwrap(), true)
        .await
        .unwrap();
    store.change_oauth_principal(ACCOUNT, "different-oauth-identity");
    assert!(
        response(
            provider,
            video_request("media_video_complete", json!({"video_id":id}))
        )
        .await
        .is_err()
    );
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn video_provider_rejects_generic_http_protocol_and_invalid_windows_before_send() {
    let store = Arc::new(MemoryAccountStore::default());
    create_account(&store, ACCOUNT).await;
    let provider = provider(&store);
    for body in [
        json!({"video_id":"video_11111111111111111111111111111111","start_seconds":0,"end_seconds":61}),
        json!({"video_id":"video_11111111111111111111111111111111","start_seconds":0,"end_seconds":3,"fps":30}),
        json!({"video_id":"video_11111111111111111111111111111111","start_seconds":0,"end_seconds":1,"resolution":"https://private.invalid"}),
    ] {
        assert!(
            response(provider.clone(), video_request("media_video_read", body))
                .await
                .is_err()
        );
    }
    let mut request = video_request(
        "media_video_create",
        json!({"filename":"x.mp4","size_bytes":1,"mime_type":"video/mp4","model":MODEL}),
    );
    let operation = Operation::ProviderHttp(
        ProviderHttpRequest::new(
            "media_video_create",
            ProviderHttpMethod::Post,
            None,
            Vec::new(),
            RawHttpPayload::new("provider_http", Bytes::from_static(b"{}")).unwrap(),
        )
        .unwrap(),
    );
    request = ProviderRequest::new(operation, request.candidate().clone());
    assert!(
        provider
            .execute(
                request,
                context("req_video_invalid", CancellationToken::new())
            )
            .await
            .is_err()
    );
}

#[tokio::test]
async fn video_rejects_api_key_and_known_free_accounts_before_upstream_send() {
    for api_key in [true, false] {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryAccountStore::default());
        if api_key {
            store
                .seed_api_key(
                    ACCOUNT,
                    server.uri(),
                    provider_openai::credential::ResponsesTransport::Http,
                )
                .await;
        } else {
            let mut free = profile("video-free-account");
            free.plan_type = Some("free".to_owned());
            store
                .seed_oauth_credential(ImportCodexOAuthCredential {
                    account_id: ACCOUNT.to_owned(),
                    name: ACCOUNT.to_owned(),
                    secret: secret("free-token"),
                    verified_account: free,
                    next_refresh_at: Some(Utc::now() + chrono::Duration::minutes(30)),
                    enabled: true,
                })
                .await;
        }
        let provider = provider_with_base_url(&store, server.uri());
        assert!(
            response(
                provider,
                video_request(
                    "media_video_create",
                    json!({"filename":"x.mp4","size_bytes":1,"mime_type":"video/mp4","model":MODEL})
                )
            )
            .await
            .is_err()
        );
        assert!(server.received_requests().await.unwrap().is_empty());
    }
}

#[tokio::test]
async fn video_metadata_unknown_objects_keep_the_reference_for_a_later_poll() {
    let server = MockServer::start().await;
    let store = Arc::new(MemoryAccountStore::default());
    create_account(&store, ACCOUNT).await;
    let resources = Arc::new(MemorySessionAffinity::default());
    let provider = provider_with_affinity_and_base_url(&store, resources.clone(), server.uri());
    upload(&server).await;
    let id = create(provider.clone()).await;
    Mock::given(method("POST")).and(path("/files/file_private_video/uploaded"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"status":"success","download_url":"https://storage.invalid/clip?sig=download-secret"})))
        .expect(1).mount(&server).await;
    rpc(&server).await;
    let invalid = vec![
        json!({}),
        json!({"status":"future_status","duration_seconds":4.5}),
        json!({"status":7,"duration_seconds":4.5}),
        json!({"status":null}),
        json!({"status":true}),
        json!({"error":{"message":"private-upstream-error"}}),
        json!({"unexpected":"value"}),
        json!({"width":"unknown"}),
        json!({"status":"ready","error":"private-upstream-error"}),
    ];
    let mut replies = vec![json!({"status":"processing"})];
    replies.extend(invalid.iter().cloned());
    replies.push(json!({"status":"ready"}));
    let expected = replies.len() as u64;
    let replies = Arc::new(Mutex::new(replies.into_iter()));
    Mock::given(method("POST")).and(path("/ps/mcp")).and(body_partial_json(json!({"method":"tools/call","params":{"name":"video_understanding.get_metadata"}})))
        .respond_with(move |_: &wiremock::Request| ResponseTemplate::new(200).set_body_json(json!({"jsonrpc":"2.0","id":1,"result":{"structuredContent":replies.lock().unwrap().next().unwrap()}})))
        .expect(expected).mount(&server).await;
    assert_eq!(
        response(
            provider.clone(),
            video_request("media_video_complete", json!({"video_id":id}))
        )
        .await
        .unwrap()["status"],
        "processing"
    );
    for _ in invalid {
        let error = response(
            provider.clone(),
            video_request("media_video_complete", json!({"video_id":id})),
        )
        .await
        .unwrap_err();
        assert_eq!(error.kind(), ProviderErrorKind::Protocol);
        assert!(!format!("{error:?}").contains("private-upstream-error"));
        assert!(
            resources
                .resource_payloads()
                .iter()
                .all(|payload| payload.contains("metadata_pending")
                    && payload.contains("download-secret"))
        );
    }
    assert_eq!(
        response(
            provider,
            video_request("media_video_complete", json!({"video_id":id}))
        )
        .await
        .unwrap()["status"],
        "ready"
    );
    assert!(
        resources
            .resource_payloads()
            .iter()
            .all(|payload| !payload.contains("download-secret"))
    );
    server.verify().await;
}

#[tokio::test]
async fn video_binding_that_expires_after_selection_is_not_sent_upstream() {
    let server = MockServer::start().await;
    let store = Arc::new(MemoryAccountStore::default());
    create_account(&store, ACCOUNT).await;
    let resources = Arc::new(MemorySessionAffinity::default());
    let provider = provider_with_affinity_and_base_url(&store, resources.clone(), server.uri());
    upload(&server).await;
    let id = create(provider.clone()).await;
    let expires_at = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 2;
    resources.set_video_resource_expiration(expires_at);
    let mut stream = provider
        .execute(
            video_request("media_video_complete", json!({"video_id":id})),
            context("req_video_expiration", CancellationToken::new()),
        )
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_secs(2)).await;
    let error = stream.next().await.unwrap().unwrap_err();
    assert_eq!(error.kind(), ProviderErrorKind::InvalidRequest);
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn video_cursor_issuance_expiry_after_successful_read_is_sent_and_not_retried() {
    let server = MockServer::start().await;
    let store = Arc::new(MemoryAccountStore::default());
    create_account(&store, ACCOUNT).await;
    let resources = Arc::new(MemorySessionAffinity::default());
    let provider = provider_with_affinity_and_base_url(&store, resources.clone(), server.uri());
    upload(&server).await;
    let id = create(provider.clone()).await;
    Mock::given(method("POST"))
        .and(path("/files/file_private_video/uploaded"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({"status":"success","download_url":"https://storage.invalid/clip"}),
        ))
        .expect(1)
        .mount(&server)
        .await;
    rpc(&server).await;
    Mock::given(method("POST"))
        .and(path("/ps/mcp"))
        .and(body_partial_json(
            json!({"method":"tools/call","params":{"name":"video_understanding.get_metadata"}}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({"jsonrpc":"2.0","id":1,"result":{"structuredContent":{"duration_seconds":4}}}),
        ))
        .expect(1)
        .mount(&server)
        .await;
    response(
        provider.clone(),
        video_request("media_video_complete", json!({"video_id":id})),
    )
    .await
    .unwrap();
    let expires_at = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 2;
    resources.set_video_resource_expiration(expires_at);
    Mock::given(method("POST")).and(path("/ps/mcp")).and(body_partial_json(json!({"method":"tools/call","params":{"name":"video_understanding.video_view"}})))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(3)).set_body_json(json!({"jsonrpc":"2.0","id":1,"result":{"content":[
            {"type":"text","text":"{\"next_cursor\":\"private-next-cursor\",\"has_more\":true}"}
        ]}}))).expect(1).mount(&server).await;
    let error = response(
        provider,
        video_request(
            "media_video_read",
            json!({"video_id":id,"start_seconds":0,"end_seconds":2}),
        ),
    )
    .await
    .unwrap_err();
    assert_eq!(error.send_state(), UpstreamSendState::Sent);
    assert!(error.retry_is_prohibited());
    assert_eq!(
        error.client_visible_upstream_error().unwrap().code(),
        Some("video_expired")
    );
    server.verify().await;
}
