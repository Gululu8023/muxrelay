//! 真实模型传输不得把 inline 媒体或其认证头送入显式原文 dump。

use super::super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use gateway_core::diagnostics::TraceContext;

#[derive(Clone, Default)]
struct CapturedLogs(Arc<Mutex<Vec<u8>>>);
impl std::io::Write for CapturedLogs {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn dumps(logs: &CapturedLogs, stage: &str) -> Vec<Vec<u8>> {
    String::from_utf8(logs.0.lock().unwrap().clone())
        .unwrap()
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|value| value["target"] == "request_dump" && value["fields"]["stage"] == stage)
        .map(|value| {
            STANDARD
                .decode(value["fields"]["body_base64"].as_str().unwrap())
                .unwrap()
        })
        .collect()
}

fn media_inputs() -> Vec<Value> {
    vec![
        json!({"type":"input_image","image_url":"data:image/png;base64,aW1hZ2Utc2VjcmV0"}),
        json!({"type":"input_audio","input_audio":{"data":"YXVkaW8tc2VjcmV0","format":"wav"}}),
    ]
}

fn media_context<'a>(trace: &'a TraceContext) -> CodexRequestContext<'a> {
    let mut context = CodexRequestContext::auxiliary(
        "Bearer oauth-media-secret",
        Some("account-media-secret"),
        "req_media_dump",
        None,
    )
    .with_trace(trace);
    context.cookie_header = Some("session=cookie-media-secret");
    context
}

#[tokio::test(flavor = "current_thread")]
async fn compressed_http_media_requests_keep_wire_bytes_but_suppress_raw_dumps() {
    let logs = CapturedLogs::default();
    let subscriber = tracing_subscriber::fmt()
        .json()
        .with_ansi(false)
        .with_writer({
            let logs = logs.clone();
            move || logs.clone()
        })
        .finish();
    let _subscriber = tracing::subscriber::set_default(subscriber);
    let upstream = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/codex/responses"))
        .respond_with(wiremock::ResponseTemplate::new(429).set_body_json(
            json!({"error":{"code":"rate_limit_exceeded","message":"echoed-media-secret"}}),
        ))
        .mount(&upstream)
        .await;
    let client = CodexBackendClient::new(
        reqwest::Client::builder().no_proxy().build().unwrap(),
        upstream.uri(),
        test_wire_profile(),
    );
    let mut cases = media_inputs();
    cases.push(json!({"type":"input_text","text":"ordinary text"}));
    for (index, input) in cases.iter().enumerate() {
        logs.0.lock().unwrap().clear();
        let mut request = codex_request(
            "gpt-test",
            "be brief",
            vec![json!({"role":"user","content":[input]})],
        );
        request.force_http_sse = true;
        let trace = TraceContext::new("req_http_media_dump");
        assert!(
            client
                .create_response_stream_with_pool_account(&request, media_context(&trace), None)
                .await
                .is_err()
        );
        let bodies = dumps(&logs, "upstream.request.body");
        let header_dumps = dumps(&logs, "upstream.request.headers");
        if index < 2 {
            assert!(
                bodies.is_empty(),
                "compressed media body must never reach dump"
            );
            assert!(header_dumps.is_empty());
            assert!(
                dumps(&logs, "upstream.error.body").is_empty(),
                "upstream error echoes must not restore raw media dumps"
            );
        } else {
            assert_eq!(header_dumps.len(), 1);
            let headers: Value = serde_json::from_slice(&header_dumps[0]).unwrap();
            assert_eq!(
                bodies.len(),
                1,
                "ordinary explicit dumps retain their existing behavior"
            );
            assert!(
                headers["headers"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|header| header["name"] == "authorization")
            );
        }
        let requests = upstream.received_requests().await.unwrap();
        let sent = &requests[index];
        assert_eq!(sent.headers["authorization"], "Bearer oauth-media-secret");
        let decoded = zstd::stream::decode_all(std::io::Cursor::new(&sent.body)).unwrap();
        let body: Value = serde_json::from_slice(&decoded).unwrap();
        assert_eq!(
            &body["input"][0]["content"][0], input,
            "logging policy must not alter media sent upstream"
        );
    }
}

#[tokio::test(flavor = "current_thread")]
async fn websocket_media_requests_suppress_opening_credentials_and_payload_dumps() {
    let logs = CapturedLogs::default();
    let subscriber = tracing_subscriber::fmt()
        .json()
        .with_ansi(false)
        .with_writer({
            let logs = logs.clone();
            move || logs.clone()
        })
        .finish();
    let _subscriber = tracing::subscriber::set_default(subscriber);
    for input in media_inputs() {
        logs.0.lock().unwrap().clear();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut websocket = accept_codex_test_websocket(stream).await;
            let payload = websocket.next().await.unwrap().unwrap();
            let Message::Text(payload) = payload else {
                panic!("text request");
            };
            websocket
                .send(Message::Text(
                    completed_websocket_response("resp_media_dump", 1, 1).into(),
                ))
                .await
                .unwrap();
            serde_json::from_str::<Value>(&payload).unwrap()
        });
        let mut request = codex_request(
            "gpt-test",
            "be brief",
            vec![json!({"role":"user","content":[input]})],
        );
        request.set_previous_response_id(Some("resp_previous".into()));
        request.previous_response_scope = Some(PreviousResponseScope::Persisted);
        let client = CodexBackendClient::new(
            reqwest::Client::builder().no_proxy().build().unwrap(),
            format!("http://{addr}"),
            test_wire_profile(),
        );
        let trace = TraceContext::new("req_ws_media_dump");
        client
            .create_response(&request, media_context(&trace))
            .await
            .unwrap();
        let sent = server.await.unwrap();
        assert_eq!(sent["input"][0]["content"][0], input);
        assert!(dumps(&logs, "upstream.request.body").is_empty());
        assert!(dumps(&logs, "upstream.event").is_empty());
        for bytes in dumps(&logs, "upstream.request.headers") {
            let headers: Value = serde_json::from_slice(&bytes).unwrap();
            for header in headers["headers"].as_array().unwrap() {
                assert!(
                    !["authorization", "cookie", "chatgpt-account-id"]
                        .contains(&header["name"].as_str().unwrap())
                );
            }
        }
    }
}
