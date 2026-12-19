//! 视频控制入口的身份、模型绑定、参数边界及原始 JSON 交付测试。

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::SystemTime,
};

use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use bytes::Bytes;
use futures::future::BoxFuture;
use gateway_core::{
    engine::{
        ModelRequestId,
        execution::{
            AuthenticatedClient, ClientAuthenticationError, DefaultExecutionService,
            ExecutionService, StartExecution, StartProviderExecution, StartedExecution,
        },
        provider::ProviderRegistry,
    },
    error::{GatewayError, GatewayErrorKind},
    operation::{Operation, ProviderHttpMethod},
    routing::PublicModelId,
    runtime::RuntimeSnapshotHandle,
};
use serde_json::{Value, json};
use tower::ServiceExt as _;

use super::{api_router, endpoint::BufferedJsonSession};

const KEY: &str = "sk_media_synthetic";
const VIDEO_ID: &str = "video_0123456789abcdef0123456789abcdef";

#[derive(Clone, Debug)]
struct Captured {
    model: Option<String>,
    route: String,
    endpoint: String,
    body: Value,
}

struct MediaExecution {
    client: AuthenticatedClient,
    captured: Mutex<Vec<Captured>>,
    committed: Arc<Mutex<Vec<u16>>>,
}

impl MediaExecution {
    fn new() -> Arc<Self> {
        let snapshot = super::snapshot(KEY, "openai");
        let settings = snapshot
            .settings()
            .clone()
            .with_model_mappings(BTreeMap::from([(
                "video-alias".to_owned(),
                "gpt-6.3-astra".to_owned(),
            )]));
        let source = DefaultExecutionService::new(
            RuntimeSnapshotHandle::new(snapshot.with_settings(&settings).unwrap()),
            Arc::new(super::UnusedExecutionStore),
            ProviderRegistry::default(),
            Arc::new(super::UnusedAdmissions),
            Arc::new(super::UnusedContinuation),
            Arc::new(super::IgnoredClientApiKeyUsage),
            Arc::new(crate::support::RecordingDiagnostics::default()),
        );
        Arc::new(Self {
            client: source.authenticate(KEY).unwrap(),
            captured: Mutex::default(),
            committed: Arc::default(),
        })
    }
}

impl ExecutionService for MediaExecution {
    fn authenticate(
        &self,
        plaintext: &str,
    ) -> Result<AuthenticatedClient, ClientAuthenticationError> {
        (plaintext == KEY)
            .then(|| self.client.clone())
            .ok_or(ClientAuthenticationError::InvalidKey)
    }

    fn public_models(&self, _: &AuthenticatedClient) -> Vec<PublicModelId> {
        Vec::new()
    }

    fn contains_public_model(&self, _: &AuthenticatedClient, _: &PublicModelId) -> bool {
        false
    }

    fn start(&self, _: StartExecution) -> BoxFuture<'_, Result<StartedExecution, GatewayError>> {
        Box::pin(async {
            Err(GatewayError::new(
                GatewayErrorKind::Internal,
                "Unexpected generate operation.",
            ))
        })
    }

    fn start_provider_endpoint(
        &self,
        request: StartProviderExecution,
    ) -> BoxFuture<'_, Result<StartedExecution, GatewayError>> {
        Box::pin(async move {
            assert_eq!(request.provider.as_str(), "openai");
            assert_eq!(request.metadata.protocol, "openai");
            assert!(!request.metadata.stream);
            let Operation::ProviderHttp(http) = request.operation else {
                panic!("media ProviderHttp operation");
            };
            assert_eq!(http.method(), ProviderHttpMethod::Post);
            assert_eq!(http.query(), None);
            assert!(http.headers().is_empty());
            assert_eq!(http.payload().protocol(), "openai");
            self.captured.lock().unwrap().push(Captured {
                model: request
                    .upstream_model
                    .map(|model| model.as_str().to_owned()),
                route: request.metadata.endpoint,
                endpoint: http.endpoint().to_owned(),
                body: serde_json::from_slice(http.payload().body()).unwrap(),
            });
            let response = match http.endpoint() {
                "media_video_create" => {
                    json!({"video_id":VIDEO_ID,"upload_url":"https://uploads.example.test/synthetic?sig=synthetic","upload_headers":{"x-upload":"synthetic"}})
                }
                "media_video_complete" => json!({"video_id":VIDEO_ID,"status":"processing"}),
                "media_video_read" => {
                    json!({"video_id":VIDEO_ID,"has_more":true,"next_cursor":"vc_11111111111111111111111111111111","content":[{"type":"text","text":"synthetic"},{"type":"image","mimeType":"image/jpeg","data":"AAEC"},{"type":"audio","mimeType":"audio/wav","data":"AwQF"}]})
                }
                _ => panic!("dedicated media endpoint"),
            };
            Ok(StartedExecution {
                request_id: ModelRequestId::new("req_media_synthetic").unwrap(),
                created_at: SystemTime::now(),
                stream: false,
                session: Box::new(BufferedJsonSession::success(
                    Bytes::from(response.to_string()),
                    200,
                    Vec::new(),
                    self.committed.clone(),
                )),
            })
        })
    }
}

fn post(path: &str, body: Value) -> Request<Body> {
    Request::post(path)
        .header("authorization", format!("Bearer {KEY}"))
        .header("content-type", "application/json")
        .header("cookie", "synthetic-client-cookie")
        .header("x-openai-actor-authorization", "synthetic-client-actor")
        .header("x-future-business", "synthetic-client-header")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn create_body() -> Value {
    json!({"filename":"clip.mp4","size_bytes":123,"mime_type":"video/mp4"})
}

#[tokio::test]
async fn media_routes_bind_models_and_path_ids_without_forwarding_client_headers() {
    let execution = MediaExecution::new();
    let router = api_router(execution.clone()).await;
    for (path, body) in [
        ("/v1/media/videos".to_owned(), create_body()),
        ("/v1/media/videos".to_owned(), {
            let mut value = create_body();
            value["model"] = "video-alias".into();
            value
        }),
        (format!("/v1/media/videos/{VIDEO_ID}/complete"), json!({})),
        (
            format!("/v1/media/videos/{VIDEO_ID}/read"),
            json!({"start_seconds":0,"end_seconds":60}),
        ),
        (
            format!("/v1/media/videos/{VIDEO_ID}/read"),
            json!({"start_seconds":10,"end_seconds":12,"fps":30,"resolution":4096,"modalities":["frames"]}),
        ),
        (
            format!("/v1/media/videos/{VIDEO_ID}/read"),
            json!({"start_seconds":0,"end_seconds":1,"resolution":"source_720p","modalities":["audio"],"cursor":"vc_11111111111111111111111111111111"}),
        ),
    ] {
        let response = router.clone().oneshot(post(&path, body)).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(response.headers()["cache-control"], "no-store");
        assert_eq!(
            response.headers()["x-gateway-request-id"],
            "req_media_synthetic"
        );
        let body: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(body["video_id"], VIDEO_ID);
        if path.ends_with("/read") {
            assert_eq!(body["content"][1]["data"], "AAEC");
            assert_eq!(body["content"][2]["mimeType"], "audio/wav");
            assert_eq!(body["has_more"], true);
            assert_eq!(body["next_cursor"], "vc_11111111111111111111111111111111");
        }
    }
    let captured = execution.captured.lock().unwrap();
    assert_eq!(captured.len(), 6);
    for request in &captured[..2] {
        assert_eq!(request.route, "/v1/media/videos");
        assert_eq!(request.endpoint, "media_video_create");
        assert_eq!(request.model.as_deref(), Some("gpt-6.3-astra"));
        assert_eq!(request.body["model"], "gpt-6.3-astra");
    }
    for request in &captured[2..] {
        assert!(request.model.is_none());
        assert_eq!(request.body["video_id"], VIDEO_ID);
    }
    assert_eq!(captured[2].endpoint, "media_video_complete");
    assert_eq!(captured[2].body, json!({"video_id":VIDEO_ID}));
    assert_eq!(captured[3].endpoint, "media_video_read");
    assert_eq!(captured[3].body["fps"], 1.0);
    assert_eq!(captured[3].body["modalities"], json!(["frames", "audio"]));
    assert_eq!(
        captured[5].body["cursor"],
        "vc_11111111111111111111111111111111"
    );
    assert_eq!(*execution.committed.lock().unwrap(), vec![200; 6]);
}

#[tokio::test]
async fn media_rejects_invalid_control_values_before_execution() {
    let execution = MediaExecution::new();
    let router = api_router(execution.clone()).await;
    let mut cases = Vec::new();
    for (key, invalid) in [
        ("filename", json!("../clip.mp4")),
        ("filename", json!("..")),
        ("filename", json!("\nclip.mp4")),
        ("filename", json!(" ")),
        ("size_bytes", json!(0)),
        ("size_bytes", json!(-1)),
        ("size_bytes", json!(1.5)),
        ("mime_type", json!("application/octet-stream")),
        ("mime_type", json!("video/")),
        ("mime_type", json!("video/mp4\r\nx-private: secret")),
        ("model", json!("")),
        ("video_id", json!(VIDEO_ID)),
    ] {
        let mut body = create_body();
        body[key] = invalid;
        cases.push(("/v1/media/videos".to_owned(), body));
    }
    for body in [
        json!({}),
        json!({"start_seconds":-1,"end_seconds":1}),
        json!({"start_seconds":1,"end_seconds":1}),
        json!({"start_seconds":0,"end_seconds":61}),
        json!({"start_seconds":0,"end_seconds":1,"fps":0}),
        json!({"start_seconds":0,"end_seconds":1,"fps":31}),
        json!({"start_seconds":0,"end_seconds":3,"fps":30}),
        json!({"start_seconds":0,"end_seconds":1,"resolution":0}),
        json!({"start_seconds":0,"end_seconds":1,"resolution":4097}),
        json!({"start_seconds":0,"end_seconds":1,"resolution":"../../720p"}),
        json!({"start_seconds":0,"end_seconds":1,"resolution":1.5}),
        json!({"start_seconds":0,"end_seconds":1,"modalities":[]}),
        json!({"start_seconds":0,"end_seconds":1,"modalities":["frames","frames"]}),
        json!({"start_seconds":0,"end_seconds":1,"modalities":["unknown"]}),
        json!({"start_seconds":0,"end_seconds":1,"video_id":VIDEO_ID}),
        json!({"start_seconds":0,"end_seconds":1,"cursor":"unsupported"}),
        json!({"start_seconds":0,"end_seconds":1,"cursor":1}),
        json!({"start_seconds":0,"end_seconds":1,"has_more":true}),
        json!({"start_seconds":0,"end_seconds":1,"next_cursor":"unsupported"}),
    ] {
        cases.push((format!("/v1/media/videos/{VIDEO_ID}/read"), body));
    }
    cases.extend([
        (
            "/v1/media/videos".into(),
            json!(["clip.mp4", 123, "video/mp4", "gpt-6.3-astra"]),
        ),
        (format!("/v1/media/videos/{VIDEO_ID}/complete"), json!([])),
        (
            format!("/v1/media/videos/{VIDEO_ID}/complete"),
            json!({"video_id":VIDEO_ID}),
        ),
        ("/v1/media/videos/invalid/complete".into(), json!({})),
        (
            format!("/v1/media/videos/{VIDEO_ID}/read?fps=2"),
            json!({"start_seconds":0,"end_seconds":1}),
        ),
    ]);
    for (path, body) in cases {
        let response = router.clone().oneshot(post(&path, body)).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{path}");
        let body: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(body["error"]["code"], "invalid_request");
    }
    assert!(execution.captured.lock().unwrap().is_empty());
}

#[tokio::test]
async fn media_requires_client_auth_limits_json_and_blocks_generic_http_bypass() {
    let execution = MediaExecution::new();
    let router = api_router(execution.clone()).await;
    for path in [
        "/v1/media/videos".to_owned(),
        format!("/v1/media/videos/{VIDEO_ID}/complete"),
        format!("/v1/media/videos/{VIDEO_ID}/read"),
    ] {
        let response = router
            .clone()
            .oneshot(Request::post(&path).body(Body::from("{}")).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        let response = router
            .clone()
            .oneshot(Request::get(&path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        let response = router
            .clone()
            .oneshot(
                Request::post(&path)
                    .header("authorization", format!("Bearer {KEY}"))
                    .body(Body::from(vec![b' '; 16 * 1024 + 1]))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
        let body: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(body["error"]["code"], "invalid_media_request");
    }
    for endpoint in [
        "media_video_create",
        "media_video_complete",
        "media_video_read",
    ] {
        let response = router
            .clone()
            .oneshot(post(
                &format!("/v1/providers/openai/http/{endpoint}"),
                create_body(),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
    let response = router
        .oneshot(post(
            "/v1/providers/openai/http/media%5Fvideo%5Fcreate",
            create_body(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(execution.captured.lock().unwrap().is_empty());
}
