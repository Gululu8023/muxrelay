//! 成功 HTTP 请求和真实 WebSocket 握手也不能重新记录被入口过滤的敏感头。

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::SystemTime,
};

use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use futures::future::BoxFuture;
use gateway_core::{
    diagnostics::TraceContext,
    engine::{
        CoordinatedEvent, EngineError, ModelRequestId,
        execution::{
            AuthenticatedClient, ClientAuthenticationError, ExecutionService, ExecutionSession,
            StartExecution, StartProviderExecution, StartedExecution,
        },
    },
    error::GatewayError,
    event::{GatewayEvent, ProtocolWireEvent, ProviderEvent, ProviderResponseHeader, ResponseMeta},
    routing::PublicModelId,
};
use serde_json::{Value, json};
use tower::ServiceExt as _;

use super::{Recorder, dumped_bytes, fixture};

const HEADERS: [(&str, &str); 10] = [
    ("cookie", "PRIVATE_COOKIE"),
    ("x-api-key", "PRIVATE_API_KEY"),
    ("x-oai-is", "PRIVATE_ATTESTATION"),
    ("x-oai-is-update", "PRIVATE_ATTESTATION_UPDATE"),
    ("x-attestation", "PRIVATE_ATTESTATION"),
    ("x-password", "PRIVATE_PASSWORD"),
    (
        "x-custom-link",
        "https://storage.example/o?sig=PRIVATE_SIGNATURE",
    ),
    ("x-future-business", "ordinary-header"),
    ("x-ratelimit-remaining-tokens", "42"),
    (
        "x-custom-markdown",
        "[video](https://storage.example/o?sig=PRIVATE_SIGNATURE)",
    ),
];

fn assert_filtered(events: &[std::collections::BTreeMap<String, String>], stage: &str) {
    let bytes = dumped_bytes(events, stage);
    assert!(!bytes.is_empty(), "missing real header dump: {stage}");
    let headers: Value = serde_json::from_slice(&bytes).unwrap();
    let names: Vec<_> = headers["headers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|header| header["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"x-future-business"), "{stage}");
    assert!(names.contains(&"x-ratelimit-remaining-tokens"), "{stage}");
    assert!(
        !names.iter().any(|name| matches!(
            *name,
            "authorization"
                | "cookie"
                | "x-api-key"
                | "x-custom-link"
                | "x-custom-markdown"
                | "x-oai-is"
                | "x-oai-is-update"
                | "x-attestation"
                | "x-password"
        )),
        "{stage}: {names:?}"
    );
}

struct SuccessfulExecution {
    client: AuthenticatedClient,
}

impl ExecutionService for SuccessfulExecution {
    fn authenticate(
        &self,
        plaintext: &str,
    ) -> Result<AuthenticatedClient, ClientAuthenticationError> {
        (plaintext == "sk_trace_synthetic")
            .then(|| self.client.clone())
            .ok_or(ClientAuthenticationError::InvalidKey)
    }

    fn public_models(&self, _: &AuthenticatedClient) -> Vec<PublicModelId> {
        Vec::new()
    }

    fn contains_public_model(&self, _: &AuthenticatedClient, _: &PublicModelId) -> bool {
        true
    }

    fn start(
        &self,
        request: StartExecution,
    ) -> BoxFuture<'_, Result<StartedExecution, GatewayError>> {
        Box::pin(async move {
            Ok(StartedExecution {
                request_id: ModelRequestId::new("req_trace_synthetic").unwrap(),
                created_at: SystemTime::now(),
                stream: request.metadata.stream,
                session: Box::new(SuccessfulSession {
                    trace: TraceContext::new("req_trace_synthetic"),
                    finalized: AtomicBool::new(false),
                }),
            })
        })
    }

    fn start_provider_endpoint(
        &self,
        _: StartProviderExecution,
    ) -> BoxFuture<'_, Result<StartedExecution, GatewayError>> {
        Box::pin(async { panic!("model request must use normal execution") })
    }
}

struct SuccessfulSession {
    trace: TraceContext,
    finalized: AtomicBool,
}

impl ExecutionSession for SuccessfulSession {
    fn trace(&self) -> TraceContext {
        self.trace.clone()
    }

    fn next_event(&mut self) -> BoxFuture<'_, Result<Option<CoordinatedEvent>, EngineError>> {
        Box::pin(async { unreachable!("buffered synthetic response") })
    }

    fn collect_uncommitted(&mut self) -> BoxFuture<'_, Result<Vec<ProviderEvent>, EngineError>> {
        Box::pin(async {
            Ok([false, true].into_iter().map(|completed| {
                let meta = ResponseMeta::new("resp_trace_synthetic", "model-a");
                let (kind, status, canonical) = if completed {
                    ("response.completed", "completed", GatewayEvent::Completed(meta))
                } else {
                    ("response.created", "in_progress", GatewayEvent::Started(meta))
                };
                ProviderEvent::canonical_with_wire(vec![canonical], ProtocolWireEvent::json(
                    "openai", Some(kind.to_owned()),
                    json!({"type":kind,"response":{"id":"resp_trace_synthetic","model":"model-a","status":status,"output":[]}}),
                ).unwrap())
            }).collect())
        })
    }

    fn response_headers(&self) -> &[ProviderResponseHeader] {
        &[]
    }

    fn commit_downstream(&mut self, _: Option<u16>) -> BoxFuture<'_, Result<(), EngineError>> {
        Box::pin(async move {
            self.finalized.store(true, Ordering::Release);
            Ok(())
        })
    }

    fn record_client_status(&mut self, _: u16) -> BoxFuture<'_, Result<(), EngineError>> {
        Box::pin(async { Ok(()) })
    }

    fn is_finalized(&self) -> bool {
        self.finalized.load(Ordering::Acquire)
    }

    fn cancel(&self) {
        self.finalized.store(true, Ordering::Release);
    }

    fn detach_finalize(self: Box<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            self.cancel();
        })
    }
}

#[tokio::test]
async fn successful_model_requests_filter_signed_values_and_credentials_from_client_headers() {
    use tracing::instrument::WithSubscriber as _;
    let recorder = Recorder {
        dump_enabled: true,
        events: Arc::default(),
    };
    let events = recorder.events.clone();
    async {
        let execution = Arc::new(SuccessfulExecution {
            client: crate::openai::authenticated_client("sk_trace_synthetic"),
        });
        let router = crate::openai::api_router(execution).await;
        let mut request =
            Request::post("/v1/responses").header("authorization", "Bearer sk_trace_synthetic");
        for (name, value) in HEADERS {
            request = request.header(name, value);
        }
        let response = router
            .oneshot(
                request
                    .body(Body::from(
                        json!({"model":"model-a","input":"ordinary","stream":false}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(body["id"], "resp_trace_synthetic");
    }
    .with_subscriber(recorder)
    .await;
    let events = events.lock().unwrap();
    assert_filtered(&events, "ingress.request.headers");
    assert_filtered(&events, "client.request");
    assert!(!dumped_bytes(&events, "client.request.body").is_empty());
}

#[tokio::test]
async fn websocket_handshake_filters_signed_values_and_attestation_credentials() {
    // Hyper 在独立任务中处理握手；隔离进程后用全局 recorder 覆盖真实连接任务。
    const CHILD: &str = "GATEWAY_API_WS_HEADER_DUMP_TEST";
    if std::env::var_os(CHILD).is_none() {
        let thread = std::thread::current();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", thread.name().unwrap()])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "isolated WS header regression failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
    let recorder = Recorder {
        dump_enabled: true,
        events: Arc::default(),
    };
    let events = recorder.events.clone();
    tracing::subscriber::set_global_default(recorder).unwrap();
    let (router, _) = fixture().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    let mut request = format!("ws://{address}/v1/responses")
        .into_client_request()
        .unwrap();
    request.headers_mut().insert(
        "authorization",
        "Bearer unused-client-route-key".parse().unwrap(),
    );
    for (name, value) in HEADERS {
        request.headers_mut().insert(
            axum::http::HeaderName::from_static(name),
            value.parse().unwrap(),
        );
    }
    let (mut socket, response) = tokio_tungstenite::connect_async(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::SWITCHING_PROTOCOLS);
    socket.close(None).await.unwrap();
    server.abort();
    let _ = server.await;
    let events = events.lock().unwrap();
    assert_filtered(&events, "ingress.request.headers");
    assert_filtered(&events, "client.connection.headers");
}
