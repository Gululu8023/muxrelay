//! 从 Core 流式探测入口验证真实 OpenAI 选号、固定账号和 HTTP 请求。

use super::selection_retry::NoopExecutionStore;
use super::*;
use gateway_core::account::{AccountModelAccess, AccountModelAccessMode};
use gateway_core::engine::admission::{
    ClientAdmissionDecision, ClientAdmissionError, ClientAdmissionPort, ClientAdmissionRecovery,
    ClientAdmissionRequest, ClientAdmissionRestoreResult,
};
use gateway_core::engine::continuation::{NativeContinuationPort, NativeContinuationStoreError};
use gateway_core::engine::execution::{ClientApiKeyUsageSink, DefaultExecutionService};
use gateway_core::engine::probe::{
    AccountProbe, AccountProbeRequest, ProbeEvent, ProbeRetry, QUALITY_CHECK_MAX_PARALLEL,
};
use gateway_core::engine::prompt_guard::{PromptGuard, PromptGuardContext};
use gateway_core::engine::provider::{Provider, ProviderRegistry};
use gateway_core::error::ProviderError;
use gateway_core::lifecycle::Deadline;
use gateway_core::provider_ports::ProviderConcurrencyPool;
use gateway_core::routing::snapshot::QualityModelRejection;
use gateway_core::runtime::RuntimeSnapshotHandle;

// 质量检测不能借用客户端的准入、用量或续接状态。
struct UnusedClient;

impl ClientApiKeyUsageSink for UnusedClient {
    fn record_used(&self, _: &ClientApiKeyId) {
        unreachable!()
    }
}

impl ClientAdmissionPort for UnusedClient {
    fn abandon(&self, _: &ClientApiKeyId, _: &ModelRequestId) {
        unreachable!()
    }

    fn admit(
        &self,
        _: ClientAdmissionRequest,
    ) -> BoxFuture<'_, Result<ClientAdmissionDecision, ClientAdmissionError>> {
        unreachable!()
    }

    fn release<'a>(
        &'a self,
        _: &'a ClientApiKeyId,
        _: &'a ModelRequestId,
    ) -> BoxFuture<'a, Result<bool, ClientAdmissionError>> {
        unreachable!()
    }

    fn restore(
        &self,
        _: ClientAdmissionRecovery,
    ) -> BoxFuture<'_, Result<ClientAdmissionRestoreResult, ClientAdmissionError>> {
        unreachable!()
    }
}

impl NativeContinuationPort for UnusedClient {
    fn resolve<'a>(
        &'a self,
        _: &'a ClientApiKeyId,
        _: &'a PreviousResponseId,
    ) -> BoxFuture<'a, Result<Option<NativeContinuationPin>, NativeContinuationStoreError>> {
        unreachable!()
    }

    fn record<'a>(
        &'a self,
        _: NativeContinuationPin,
    ) -> BoxFuture<'a, Result<(), NativeContinuationStoreError>> {
        unreachable!()
    }
}

fn snapshot() -> RuntimeSnapshot {
    let provider = ProviderKind::new("openai").unwrap();
    let accounts = ["acct_subagent_a", "acct_subagent_b"]
        .into_iter()
        .map(|id| {
            (
                ProviderAccountId::new(id).unwrap(),
                RuntimeAccount::new(provider.clone(), BTreeSet::new()),
            )
        })
        .collect();
    RuntimeSnapshot::new(
        ConfigRevision::new(1).unwrap(),
        SettingsValues::new(2, "smart", Default::default(), None, None),
        vec![provider.clone()],
        vec![ProviderModel::new(
            provider,
            UpstreamModelId::new("gpt-5.4").unwrap(),
            ModelCapabilities::new(BTreeSet::from([OperationKind::Generate]), Some(32_000))
                .with_upstream_feature_validation(),
        )],
        Vec::new(),
    )
    .unwrap()
    .with_account_directory(Arc::new(RuntimeAccountDirectory::new(accounts)))
}

fn service(store: &Arc<MemoryAccountStore>, server: &MockServer) -> DefaultExecutionService {
    execution(provider_with_base_url(store, server.uri()))
}

fn execution(provider: Arc<dyn Provider>) -> DefaultExecutionService {
    DefaultExecutionService::new(
        RuntimeSnapshotHandle::new(snapshot()),
        Arc::new(NoopExecutionStore),
        ProviderRegistry::new([provider]).unwrap(),
        Arc::new(UnusedClient),
        Arc::new(UnusedClient),
        Arc::new(UnusedClient),
        Arc::new(crate::RecordingDiagnostics::default()),
    )
}

fn request() -> AccountProbeRequest {
    AccountProbeRequest {
        target: AccountProbeTarget::QualityCheck(
            ProviderAccountId::new("acct_subagent_b").unwrap(),
        ),
        provider_kind: ProviderKind::new("openai").unwrap(),
        upstream_model: UpstreamModelId::new("gpt-5.4").unwrap(),
        operation: http_generate_operation(),
    }
}

#[tokio::test]
async fn quality_probe_stream_reaches_only_the_requested_account() {
    let store = Arc::new(MemoryAccountStore::default());
    create_account(&store, "acct_subagent_a").await;
    create_account(&store, "acct_subagent_b").await;
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/codex/responses"))
        .and(header("authorization", "Bearer at-acct_subagent_b"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(concat!(
                    "event: response.created\n",
                    "data: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_probe\",\"model\":\"gpt-5.4\",\"status\":\"in_progress\"}}\n\n",
                    "event: response.reasoning_summary_text.delta\n",
                    "data: {\"type\":\"response.reasoning_summary_text.delta\",\"output_index\":0,\"summary_index\":0,\"delta\":\"private\"}\n\n",
                    "event: response.output_text.delta\n",
                    "data: {\"type\":\"response.output_text.delta\",\"output_index\":1,\"content_index\":0,\"delta\":\"hello\"}\n\n",
                    "event: response.completed\n",
                    "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_probe\",\"model\":\"gpt-5.4\",\"status\":\"completed\",\"output\":[],\"usage\":{\"input_tokens\":1,\"output_tokens\":1,\"total_tokens\":2}}}\n\n"
                )),
        )
        .mount(&server)
        .await;
    let events = Arc::new(Mutex::new(Vec::new()));
    let captured = events.clone();
    let result = service(&store, &server)
        .probe_stream(
            request(),
            Arc::new(snapshot()),
            Arc::new(move |event| {
                let marker = match event {
                    ProbeEvent::Sending => "sending".into(),
                    ProbeEvent::Response(Some(200)) => "headers".into(),
                    ProbeEvent::Progress => "progress".into(),
                    ProbeEvent::Text(delta) => delta,
                    _ => return,
                };
                captured.lock().unwrap().push(marker);
            }),
            CancellationToken::new(),
        )
        .await;
    assert_eq!(
        server.received_requests().await.unwrap().len(),
        1,
        "{result:?}"
    );
    result.unwrap();
    assert_eq!(
        *events.lock().unwrap(),
        ["sending", "headers", "progress", "hello"]
    );
}

#[tokio::test]
async fn quality_distinguishes_terminal_first_frames_from_interrupted_streams() {
    use gateway_core::event::FinishReason;

    let completed = concat!(
        "event: response.completed\n",
        "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_final\",\"status\":\"completed\",\"output\":[{\"type\":\"message\",\"content\":[{\"type\":\"output_text\",\"text\":\"answer\"}]}]}}\n\n"
    );
    let truncated = concat!(
        "event: response.incomplete\n",
        "data: {\"type\":\"response.incomplete\",\"response\":{\"id\":\"resp_short\",\"status\":\"incomplete\",\"incomplete_details\":{\"reason\":\"max_output_tokens\"},\"output\":[{\"type\":\"output_text\",\"text\":\"part\"}]}}\n\n"
    );
    let partial = concat!(
        "event: response.created\n",
        "data: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_open\",\"status\":\"in_progress\"}}\n\n",
        "event: response.output_text.delta\n",
        "data: {\"type\":\"response.output_text.delta\",\"output_index\":0,\"content_index\":0,\"delta\":\"part\"}\n\n"
    );
    for (body, expected, reply) in [
        (CAPTURE_COMPLETED_SSE, Some(FinishReason::Stop), ""),
        (completed, Some(FinishReason::Stop), "answer"),
        (truncated, Some(FinishReason::Length), "part"),
        (partial, None, "part"),
        (": keep-alive\n\n", None, ""),
    ] {
        let store = Arc::new(MemoryAccountStore::default());
        create_account(&store, "acct_subagent_b").await;
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/codex/responses"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(body, "text/event-stream"))
            .mount(&server)
            .await;
        let events = Arc::new(Mutex::new((String::new(), Vec::new())));
        let observed = events.clone();
        let result = service(&store, &server)
            .probe_stream(
                request(),
                Arc::new(snapshot()),
                Arc::new(move |event| match event {
                    ProbeEvent::Text(delta) => observed.lock().unwrap().0.push_str(&delta),
                    ProbeEvent::Completed(reason) => observed.lock().unwrap().1.push(reason),
                    _ => {}
                }),
                CancellationToken::new(),
            )
            .await;
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
        let (text, finishes) = &*events.lock().unwrap();
        assert_eq!(text, reply);
        if let Some(reason) = expected {
            result.unwrap();
            assert_eq!(finishes.as_slice(), [Some(reason)]);
        } else {
            let error = result.unwrap_err();
            assert_eq!(error.provider_kind(), Some(ProviderErrorKind::Transport));
            assert_eq!(error.send_state(), Some(UpstreamSendState::Sent));
            assert!(!matches!(
                error.retry(),
                ProbeRetry::NotSent | ProbeRetry::Rejected429
            ));
            assert!(finishes.is_empty());
        }
    }
}

#[tokio::test]
async fn quality_drawing_xhigh_uses_each_accounts_own_credentials_and_endpoint() {
    use provider_openai::credential::ResponsesTransport;

    let store = Arc::new(MemoryAccountStore::default());
    let oauth = MockServer::start().await;
    let api = MockServer::start().await;
    create_account(&store, "acct_subagent_a").await;
    store.set_oauth_transport("acct_subagent_a", ResponsesTransport::Http);
    store
        .seed_api_key(
            "acct_subagent_b",
            format!("{}/v1", api.uri()),
            ResponsesTransport::Http,
        )
        .await;
    let bundle = crate::admin::initialized_test_bundle(store, oauth.uri()).await;
    let service = execution(bundle.core_provider());
    for (id, server, endpoint, auth) in [
        (
            "acct_subagent_a",
            &oauth,
            "/codex/responses",
            "Bearer at-acct_subagent_a",
        ),
        (
            "acct_subagent_b",
            &api,
            "/v1/responses",
            "Bearer sk-api-test-only",
        ),
    ] {
        Mock::given(method("POST"))
            .and(path(endpoint))
            .and(header("authorization", auth))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(CAPTURE_COMPLETED_SSE, "text/event-stream"),
            )
            .mount(server)
            .await;
        let mut req = request();
        req.target = AccountProbeTarget::QualityCheck(ProviderAccountId::new(id).unwrap());
        req.operation = bundle
            .admin_provider()
            .quality_operation(
                &req.upstream_model,
                "Return HTML only",
                "Draw a bird",
                Some("xhigh"),
                true,
            )
            .unwrap();
        let capture = Arc::new(Mutex::new(None));
        let observed = capture.clone();
        service
            .probe_stream(
                req,
                Arc::new(snapshot()),
                Arc::new(move |event| {
                    if let ProbeEvent::Request(body) = event {
                        *observed.lock().unwrap() = Some(body);
                    }
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), 1);
        let body = captured_request_body(&requests[0]);
        assert_eq!(body["reasoning"]["effort"], "xhigh");
        assert_eq!(body["input"][0]["content"][0]["text"], "Draw a bird");
        let captured = capture.lock().unwrap().take().expect("sanitized request");
        assert!(
            !captured
                .to_string()
                .contains(auth.trim_start_matches("Bearer "))
        );
        assert_eq!(captured["reasoning"]["effort"], "xhigh");
    }
    assert_eq!(oauth.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn quality_uses_the_frozen_mapping_and_diagnostic_capacity() {
    let store = Arc::new(MemoryAccountStore::default());
    create_account(&store, "acct_subagent_b").await;
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/codex/responses"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(CAPTURE_COMPLETED_SSE, "text/event-stream"),
        )
        .mount(&server)
        .await;
    let leases = Arc::new(TestLeaseCoordinator::default());
    let provider = provider_with_affinity_and_base_url_and_leases(
        &store,
        Arc::new(MemorySessionAffinity::default()),
        server.uri(),
        leases.clone(),
    );
    let frozen = mapped_snapshot();
    let mut req = request();
    req.upstream_model = UpstreamModelId::new("alias").unwrap();
    execution(provider)
        .probe_stream(
            req,
            Arc::new(frozen),
            Arc::new(|_| {}),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    let sent = server.received_requests().await.unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(captured_request_body(&sent[0])["model"], "gpt-5.4");
    let leases = leases.requests.lock().unwrap();
    assert_eq!(leases.len(), 1);
    assert_eq!(
        leases[0].concurrency_pool(),
        ProviderConcurrencyPool::Diagnostic
    );
    assert_eq!(leases[0].max_concurrent().get(), QUALITY_CHECK_MAX_PARALLEL);
}

fn mapped_snapshot() -> RuntimeSnapshot {
    let frozen = snapshot();
    let settings = frozen
        .settings()
        .clone()
        .with_model_mappings(BTreeMap::from([("alias".into(), "gpt-5.4".into())]));
    frozen.with_settings(&settings).unwrap()
}

#[tokio::test]
async fn quality_fails_closed_when_the_target_or_its_mapped_model_is_unavailable() {
    let store = Arc::new(MemoryAccountStore::default());
    create_account(&store, "acct_subagent_a").await;
    create_account(&store, "acct_subagent_b").await;
    let server = MockServer::start().await;
    let service = service(&store, &server);
    let denied = RuntimeAccount::new(ProviderKind::new("openai").unwrap(), BTreeSet::new())
        .with_model_access(
            AccountModelAccess::new(AccountModelAccessMode::Denylist, vec!["gpt-5.4".into()])
                .unwrap(),
        );
    let restricted =
        mapped_snapshot().with_account_directory(Arc::new(RuntimeAccountDirectory::new(
            BTreeMap::from([(ProviderAccountId::new("acct_subagent_b").unwrap(), denied)]),
        )));
    let absent = snapshot().with_account_directory(Arc::default());
    for (frozen, model, reason) in [
        (restricted, "alias", QualityModelRejection::ModelRestricted),
        (
            absent,
            "gpt-5.4",
            QualityModelRejection::MissingAccountScope,
        ),
        (
            snapshot(),
            "missing",
            QualityModelRejection::ModelUnavailable,
        ),
    ] {
        let mut req = request();
        req.upstream_model = UpstreamModelId::new(model).unwrap();
        let error = service
            .probe_stream(
                req,
                Arc::new(frozen),
                Arc::new(|_| {}),
                CancellationToken::new(),
            )
            .await
            .unwrap_err();
        assert_eq!(error.quality_rejection(), Some(reason));
        assert_eq!(error.retry(), ProbeRetry::Prohibited);
        assert_eq!(error.send_state(), Some(UpstreamSendState::NotSent));
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn disabled_target_cannot_switch_or_retry_but_connection_test_still_runs() {
    let store = Arc::new(MemoryAccountStore::default());
    create_account(&store, "acct_subagent_a").await;
    create_account_with_enabled(&store, "acct_subagent_b", false).await;
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(header("authorization", "Bearer at-acct_subagent_b"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(CAPTURE_COMPLETED_SSE, "text/event-stream"),
        )
        .mount(&server)
        .await;
    let service = service(&store, &server);
    let error = service
        .probe_stream(
            request(),
            Arc::new(snapshot()),
            Arc::new(|_| {}),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(error.send_state(), Some(UpstreamSendState::NotSent));
    assert_eq!(error.retry(), ProbeRetry::Prohibited);
    assert!(server.received_requests().await.unwrap().is_empty());
    let mut req = request();
    req.target = AccountProbeTarget::ConnectionTest(req.target.account_id().clone());
    service.probe(req, None).await.unwrap();
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[derive(Debug)]
struct Reject;

#[async_trait::async_trait]
impl PromptGuard for Reject {
    async fn check(
        &self,
        _: &Operation,
        _: PromptGuardContext<'_>,
        _: &CancellationToken,
        _: Deadline,
    ) -> Result<(), ProviderError> {
        Err(ProviderError::new(
            ProviderErrorKind::RequestPolicyDenied,
            UpstreamSendState::NotSent,
        )
        .with_retry_prohibited())
    }
}

#[tokio::test]
async fn quality_respects_cancellation_and_guard_before_sending() {
    let store = Arc::new(MemoryAccountStore::default());
    create_account(&store, "acct_subagent_b").await;
    let server = MockServer::start().await;
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    let error = service(&store, &server)
        .probe_stream(request(), Arc::new(snapshot()), Arc::new(|_| {}), cancelled)
        .await
        .unwrap_err();
    assert_eq!(
        error.kind(),
        gateway_core::error::GatewayErrorKind::Cancelled
    );
    let error = service(&store, &server)
        .with_prompt_guard(Some(Arc::new(Reject)))
        .probe_stream(
            request(),
            Arc::new(snapshot()),
            Arc::new(|_| {}),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(
        error.provider_kind(),
        Some(ProviderErrorKind::RequestPolicyDenied)
    );
    assert_eq!(error.retry(), ProbeRetry::Prohibited);
    assert!(server.received_requests().await.unwrap().is_empty());
}
