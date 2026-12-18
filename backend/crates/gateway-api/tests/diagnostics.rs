//! HTTP 入口拒绝可检索，诊断摘要不保存凭据和请求内容

mod tests;

use std::sync::Arc;

use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use tower::ServiceExt as _;

use crate::support::RecordingDiagnostics;

async fn fixture() -> (axum::Router, Arc<RecordingDiagnostics>) {
    let admin = crate::admin::AdminTestFixture::new().await;
    let diagnostics = Arc::new(RecordingDiagnostics::default());
    let router = crate::openai::api_bundle_with_diagnostics(
        admin.services,
        gateway_api::ApiConfig {
            trusted_proxies: Vec::new(),
            client_ip_header: "x-forwarded-for".to_owned(),
            asset_directory: env!("CARGO_MANIFEST_DIR").into(),
            cors_allowed_origins: Vec::new(),
            request_timeout_seconds: None,
            request_id_header: "x-correlation-id".into(),
        },
        diagnostics.clone(),
    )
    .router();
    (router, diagnostics)
}

#[tokio::test]
async fn decode_rejections_record_the_ingress_id_and_safe_parameter_without_model_facts() {
    for (path, body, field) in [
        (
            "/v1/chat/completions",
            json!({"model":"model-a", "messages":[{"role":"user", "content":[{"type":"SENSITIVE_CONTENT"}]}]}),
            "messages[0].content[0].type",
        ),
        (
            "/v1/responses",
            json!({"model":42, "input":"SENSITIVE_CONTENT"}),
            "model",
        ),
    ] {
        let (router, diagnostics) = fixture().await;
        let response = router
            .oneshot(
                Request::post(path)
                    .header("authorization", "Bearer unused-client-route-key")
                    .header("x-correlation-id", "ingress-test-608")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(response.headers()["x-correlation-id"], "ingress-test-608");
        let body: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(body["error"]["param"], field);
        let failures = diagnostics.0.lock().unwrap();
        assert_eq!(failures.len(), 1);
        let failure = &failures[0];
        assert_eq!(failure.component, "api");
        assert_eq!(failure.operation, "http_ingress");
        assert_eq!(failure.correlation_id.as_deref(), Some("ingress-test-608"));
        let summary: Value = serde_json::from_str(&failure.message).unwrap();
        assert_eq!(summary["param"], field);
        assert_eq!(summary["endpoint"], path);
        assert!(failure.upstream_status.is_none());
        assert!(failure.account_id.is_none());
        assert!(!failure.message.contains("SENSITIVE_CONTENT"));
        assert!(!failure.message.contains("unused-client-route-key"));
    }
}

#[tokio::test]
async fn authentication_unknown_routes_and_method_errors_are_observable() {
    for (method, path, status, code) in [
        (
            "POST",
            "/v1/chat/completions",
            StatusCode::UNAUTHORIZED,
            "missing_authorization",
        ),
        (
            "POST",
            "/v1/messages?secret=SENSITIVE_QUERY",
            StatusCode::NOT_FOUND,
            "unknown_endpoint",
        ),
        (
            "DELETE",
            "/v1/chat/completions",
            StatusCode::METHOD_NOT_ALLOWED,
            "method_not_allowed",
        ),
    ] {
        let (router, diagnostics) = fixture().await;
        let response = router
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .body(Body::from("SENSITIVE_CONTENT"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), status);
        let failures = diagnostics.0.lock().unwrap();
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].kind, code);
        assert!(!failures[0].message.contains("SENSITIVE"));
        assert!(failures[0].correlation_id.is_some());
    }
}

#[derive(Clone)]
struct Recorder {
    dump_enabled: bool,
    events: Arc<std::sync::Mutex<Vec<std::collections::BTreeMap<String, String>>>>,
}

impl tracing::Subscriber for Recorder {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        metadata.target() != "request_dump" || self.dump_enabled
    }
    fn register_callsite(
        &self,
        _: &'static tracing::Metadata<'static>,
    ) -> tracing::subscriber::Interest {
        tracing::subscriber::Interest::sometimes()
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        struct Fields(std::collections::BTreeMap<String, String>);
        impl tracing::field::Visit for Fields {
            fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
                self.0.insert(field.name().to_owned(), value.to_owned());
            }
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                self.0.insert(field.name().to_owned(), format!("{value:?}"));
            }
        }
        let mut fields = Fields(std::collections::BTreeMap::new());
        event.record(&mut fields);
        fields
            .0
            .insert("target".into(), event.metadata().target().into());
        self.events.lock().unwrap().push(fields.0);
    }
}

#[tokio::test]
async fn original_rejected_request_is_dumped_only_when_explicitly_enabled() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use tracing::instrument::WithSubscriber as _;
    for enabled in [false, true] {
        let recorder = Recorder {
            dump_enabled: enabled,
            events: Arc::default(),
        };
        let events = recorder.events.clone();
        async {
            let (router, _) = fixture().await;
            let response = router
                .clone()
                .oneshot(
                    Request::post("/v1/chat/completions")
                        .header("authorization", "Bearer unused-client-route-key")
                        .body(Body::from("{\"secret\":\"SENSITIVE_CONTENT\","))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::BAD_REQUEST);
            to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let response = router
                .oneshot(
                    Request::post("/v1/unmatched")
                        .body(Body::from("UNCONSUMED_CONTENT"))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::NOT_FOUND);
            to_bytes(response.into_body(), usize::MAX).await.unwrap();
        }
        .with_subscriber(recorder)
        .await;
        let events = events.lock().unwrap();
        let dumps = events
            .iter()
            .filter(|event| {
                event
                    .get("target")
                    .is_some_and(|target| target == "request_dump")
            })
            .collect::<Vec<_>>();
        assert_eq!(!dumps.is_empty(), enabled);
        if enabled {
            let original = dumps
                .iter()
                .filter(|event| {
                    event
                        .get("stage")
                        .is_some_and(|stage| stage == "ingress.request.body")
                })
                .flat_map(|event| STANDARD.decode(event.get("body_base64").unwrap()).unwrap())
                .collect::<Vec<_>>();
            assert_eq!(original, b"{\"secret\":\"SENSITIVE_CONTENT\",");
            let completion = dumps
                .iter()
                .filter(|event| {
                    event
                        .get("stage")
                        .is_some_and(|stage| stage == "ingress.body.finished")
                })
                .map(|event| {
                    serde_json::from_slice::<Value>(
                        &STANDARD.decode(event.get("body_base64").unwrap()).unwrap(),
                    )
                    .unwrap()
                })
                .collect::<Vec<_>>();
            assert!(completion.iter().any(
                |event| event["stage"] == "ingress.request.body" && event["complete"] == false
            ));
            assert!(
                completion
                    .iter()
                    .any(|event| event["stage"] == "ingress.request.body"
                        && event["complete"] == true)
            );
        }
        for event in events.iter().filter(|event| {
            event
                .get("target")
                .is_none_or(|target| target != "request_dump")
        }) {
            assert!(
                !event
                    .values()
                    .any(|value| value.contains("SENSITIVE_CONTENT")
                        || value.contains("unused-client-route-key"))
            );
        }
    }
}

#[tokio::test]
async fn media_paths_never_dump_ingress_or_egress_even_when_dumps_are_enabled() {
    use tracing::instrument::WithSubscriber as _;

    let recorder = Recorder {
        dump_enabled: true,
        events: Arc::default(),
    };
    let events = recorder.events.clone();
    async {
        let (router, _) = fixture().await;
        for path in [
            "/v1/media/videos",
            "/v1/media/videos/video_0123456789abcdef0123456789abcdef/complete",
            "/v1/media/videos/video_0123456789abcdef0123456789abcdef/read",
            "/v1/providers/openai/http/media_video_create",
            "/v1/providers/openai/http/media%5Fvideo%5Fcomplete",
            "/v1/providers/openai/http/%6Dedia_video_read",
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::post(path)
                        .header("authorization", "Bearer SENSITIVE_OAUTH")
                        .header(
                            "x-upload-url",
                            "https://uploads.example.test/?sig=SENSITIVE_SIGNED_URL",
                        )
                        .body(Body::from("SENSITIVE_RAW_MEDIA"))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
            to_bytes(response.into_body(), 4096).await.unwrap();
        }
    }
    .with_subscriber(recorder)
    .await;
    let events = events.lock().unwrap();
    assert!(!events.is_empty());
    assert!(events.iter().all(|event| {
        event
            .get("target")
            .is_none_or(|target| target != "request_dump")
    }));
    assert!(
        events
            .iter()
            .all(|event| event.values().all(|value| !value.contains("SENSITIVE_")))
    );
}

fn dumped_bytes(events: &[std::collections::BTreeMap<String, String>], stage: &str) -> Vec<u8> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    events
        .iter()
        .filter(|event| {
            event
                .get("target")
                .is_some_and(|target| target == "request_dump")
                && event.get("stage").is_some_and(|value| value == stage)
        })
        .flat_map(|event| STANDARD.decode(event.get("body_base64").unwrap()).unwrap())
        .collect()
}

#[tokio::test]
async fn model_ingress_classifies_complete_bodies_across_chunks_and_filters_credentials() {
    use axum::body::Bytes;
    use tracing::instrument::WithSubscriber as _;

    for (path, chunks, safe) in [
        (
            "/v1/responses",
            vec![r#"{"model":42,"input":"ordinary "#, r#"text"}"#],
            true,
        ),
        (
            "/v1/chat/completions",
            vec![r#"{"secret":"ordinary malformed "#, r#"JSON","#],
            true,
        ),
        (
            "/v1/responses",
            vec![
                r#"{"model":42,"input":[{"type":"input_"#,
                r#"image","image_url":"https://example.test/PRIVATE_IMAGE"}]}"#,
            ],
            false,
        ),
        (
            "/v1/chat/completions",
            vec![
                r#"{"model":42,"messages":[{"content":[{"type":"input_"#,
                r#"audio","input_audio":{"data":"PRIVATE_AUDIO","format":"wav"}}]}]}"#,
            ],
            false,
        ),
        (
            "/v1/responses",
            vec![
                r#"{"model":42,"input":"https://uploads.example.test/?si"#,
                r#"g=PRIVATE_SIGNATURE"}"#,
            ],
            false,
        ),
        (
            "/v1/responses",
            vec![
                r#"{"model":42,"input":[{"type":"input_\u0069"#,
                r#"mage","image_url":"PRIVATE_IMAGE"}],"#,
            ],
            false,
        ),
    ] {
        let recorder = Recorder {
            dump_enabled: true,
            events: Arc::default(),
        };
        let events = recorder.events.clone();
        let original = chunks.concat().into_bytes();
        async {
            let (router, _) = fixture().await;
            let stream = futures::stream::iter(chunks.into_iter().map(|chunk| {
                Ok::<_, std::convert::Infallible>(Bytes::from_static(chunk.as_bytes()))
            }));
            let response = router
                .oneshot(
                    Request::post(path)
                        .header("authorization", "Bearer unused-client-route-key")
                        .header("cookie", "PRIVATE_COOKIE")
                        .header("x-api-key", "PRIVATE_API_KEY")
                        .header("x-future-business", "ordinary-header")
                        .header(
                            "x-custom-link",
                            "https://uploads.example.test/?sig=PRIVATE_SIGNATURE",
                        )
                        .body(Body::from_stream(stream))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::BAD_REQUEST);
            to_bytes(response.into_body(), 4096).await.unwrap();
        }
        .with_subscriber(recorder)
        .await;
        let events = events.lock().unwrap();
        assert!(!events.is_empty());
        assert_eq!(
            dumped_bytes(&events, "ingress.request.body"),
            if safe { original } else { Vec::new() }
        );
        assert_eq!(
            dumped_bytes(&events, "ingress.response.body").is_empty(),
            !safe
        );
        let headers = String::from_utf8(dumped_bytes(&events, "ingress.request.headers")).unwrap();
        // 原文 headers 是二次 base64 包装，因此同时校验保留的名称和值。
        let headers: Value = serde_json::from_str(&headers).unwrap();
        let names: Vec<_> = headers["headers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|header| header["name"].as_str().unwrap())
            .collect();
        assert!(names.contains(&"x-future-business"));
        assert!(!names.iter().any(|name| matches!(
            *name,
            "authorization" | "cookie" | "x-api-key" | "x-custom-link"
        )));
        assert!(!events.iter().any(|event| {
            event.values().any(|value| {
                value.contains("PRIVATE_") || value.contains("unused-client-route-key")
            })
        }));
    }
}

#[tokio::test]
async fn compressed_oversized_and_incomplete_model_bodies_never_dump_their_original_bytes() {
    use axum::body::Bytes;
    use std::io::Write as _;
    use tracing::instrument::WithSubscriber as _;

    let original = br#"{"model":42,"input":"PRIVATE_COMPRESSED_TEXT"}"#;
    let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gzip.write_all(original).unwrap();
    let gzip = gzip.finish().unwrap();
    let zstd = zstd::stream::encode_all(original.as_slice(), 1).unwrap();
    let oversized = json!({"model":42,"input":"X".repeat(gateway_core::diagnostics::MAX_REQUEST_DUMP_INSPECTION_BYTES)}).to_string().into_bytes();
    let recorder = Recorder {
        dump_enabled: true,
        events: Arc::default(),
    };
    let events = recorder.events.clone();
    async {
        let (router, _) = fixture().await;
        for (encoding, body) in [("gzip", gzip), ("zstd", zstd), ("identity", oversized)] {
            let response = router
                .clone()
                .oneshot(
                    Request::post("/v1/responses")
                        .header("authorization", "Bearer unused-client-route-key")
                        .header("content-encoding", encoding)
                        .body(Body::from(body))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::BAD_REQUEST);
            to_bytes(response.into_body(), 4096).await.unwrap();
        }
        let stream = futures::stream::iter([
            Ok(Bytes::from_static(br#"{"input":"PRIVATE_UNFINISHED"#)),
            Err(std::io::Error::other("synthetic body failure")),
        ]);
        let response = router
            .oneshot(
                Request::post("/v1/responses")
                    .header("authorization", "Bearer unused-client-route-key")
                    .body(Body::from_stream(stream))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(response.status().is_client_error());
        to_bytes(response.into_body(), 4096).await.unwrap();
    }
    .with_subscriber(recorder)
    .await;
    let events = events.lock().unwrap();
    assert!(!events.is_empty());
    assert!(dumped_bytes(&events, "ingress.request.body").is_empty());
}
