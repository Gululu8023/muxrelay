//! 固定官方视频上传与内部 MCP 流程的本地 HTTP fixture；不使用真实账号或存储。

use provider_openai::transport::{
    CodexBackendClient, CodexRequestContext, build_reqwest_client,
    video::{
        CodexVideoContent, CodexVideoCreateRequest, CodexVideoError, CodexVideoReference,
        CodexVideoViewRequest,
    },
};
use serde_json::{Value, json};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_partial_json, header, method, path},
};

fn client(server: &MockServer) -> CodexBackendClient {
    CodexBackendClient::new(
        build_reqwest_client().unwrap(),
        server.uri(),
        super::test_wire_profile(),
    )
}
fn context() -> CodexRequestContext<'static> {
    CodexRequestContext::auxiliary(
        "Bearer oauth-fixture-secret",
        Some("acct-fixture"),
        "req-video",
        None,
    )
}
fn create_request() -> CodexVideoCreateRequest {
    CodexVideoCreateRequest {
        filename: "clip.mp4".into(),
        size_bytes: 100,
        mime_type: "video/mp4".into(),
        model: "gpt-video".into(),
    }
}
fn reference() -> CodexVideoReference {
    CodexVideoReference {
        file_id: "file_video".into(),
        download_url: "https://storage.invalid/clip?sig=download-secret".into(),
    }
}
fn view_request() -> CodexVideoViewRequest {
    CodexVideoViewRequest {
        start_seconds: 1.25,
        end_seconds: 3.5,
        fps: Some(2.0),
        resolution: Some(json!(720)),
        modalities: vec!["frames".into(), "audio".into()],
        cursor: None,
    }
}

async fn rpc_session(server: &MockServer) {
    Mock::given(method("POST")).and(path("/ps/mcp")).and(body_partial_json(json!({"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"codex-mcp-client","title":"Codex"}}}))).and(header("authorization","Bearer oauth-fixture-secret")).and(header("x-openai-product-sku","codex"))
        .respond_with(ResponseTemplate::new(200).insert_header("mcp-session-id","session-secret").set_body_json(json!({"jsonrpc":"2.0","id":0,"result":{"protocolVersion":"2025-06-18"}}))).expect(1).mount(server).await;
    Mock::given(method("POST"))
        .and(path("/ps/mcp"))
        .and(body_partial_json(
            json!({"method":"notifications/initialized"}),
        ))
        .and(header("mcp-session-id", "session-secret"))
        .and(header("mcp-protocol-version", "2025-06-18"))
        .respond_with(ResponseTemplate::new(202))
        .expect(1)
        .mount(server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/ps/mcp"))
        .and(header("mcp-session-id", "session-secret"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(server)
        .await;
}

#[tokio::test]
async fn video_create_maps_official_body_and_only_returns_presigned_storage_target() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/files")).and(header("authorization","Bearer oauth-fixture-secret")).and(header("chatgpt-account-id","acct-fixture")).and(body_partial_json(json!({"use_case":"codex","file_name":"clip.mp4","file_size":100,"mime_type":"video/mp4","codex_model":"gpt-video","codex_connector_id":"connector_openai_video_tool","codex_action_name":"get_metadata"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"file_id":"file_video","upload_url":"https://storage.invalid/clip?sig=upload-secret","upload_headers":{"x-ms-blob-type":"BlockBlob","Content-Type":"video/mp4"}}))).expect(1).mount(&server).await;
    let upload = client(&server)
        .create_video_upload(&create_request(), context())
        .await
        .unwrap();
    assert_eq!(upload.file_id, "file_video");
    assert_eq!(upload.upload_headers["x-ms-blob-type"], "BlockBlob");
    assert!(!format!("{upload:?}").contains("upload-secret"));
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert!(!requests[0].headers.contains_key("x-api-key"));
    assert!(!requests[0].headers.contains_key("mcp-session-id"));
}

#[tokio::test]
async fn video_create_rejects_credential_bearing_storage_headers_and_insecure_urls() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/files")).respond_with(ResponseTemplate::new(200).set_body_json(json!({"file_id":"file_video","upload_url":"https://storage.invalid/clip","upload_headers":{"Authorization":"Bearer echoed-secret"}}))).mount(&server).await;
    let error = client(&server)
        .create_video_upload(&create_request(), context())
        .await
        .unwrap_err();
    assert_eq!(error, CodexVideoError::Protocol);
    assert!(!format!("{error:?} {error}").contains("echoed-secret"));
    server.reset().await;
    Mock::given(method("POST"))
        .and(path("/files"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({"file_id":"file_video","upload_url":"http://storage.invalid/clip"}),
        ))
        .mount(&server)
        .await;
    assert_eq!(
        client(&server)
            .create_video_upload(&create_request(), context())
            .await
            .unwrap_err(),
        CodexVideoError::Protocol
    );
}

#[tokio::test]
async fn video_oauth_never_follows_redirect_to_storage() {
    let upstream = MockServer::start().await;
    let storage = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/files"))
        .respond_with(
            ResponseTemplate::new(307)
                .insert_header("Location", format!("{}/storage?sig=private", storage.uri())),
        )
        .expect(1)
        .mount(&upstream)
        .await;
    assert_eq!(
        client(&upstream)
            .create_video_upload(&create_request(), context())
            .await
            .unwrap_err(),
        CodexVideoError::HttpStatus(307)
    );
    assert!(storage.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn video_uploaded_retry_and_success_stay_separate_from_metadata() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/files/file_video/uploaded"))
        .and(body_partial_json(json!({})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"status":"retry"})))
        .expect(1)
        .mount(&server)
        .await;
    assert!(
        client(&server)
            .complete_video_upload("file_video", context())
            .await
            .unwrap()
            .is_none()
    );
    server.reset().await;
    Mock::given(method("POST")).and(path("/files/file_video/uploaded")).respond_with(ResponseTemplate::new(200).set_body_json(json!({"status":"success","download_url":"https://storage.invalid/clip?sig=download-secret"}))).expect(1).mount(&server).await;
    let completed = client(&server)
        .complete_video_upload("file_video", context())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(completed.file_id, "file_video");
    assert!(!format!("{completed:?}").contains("download-secret"));
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn video_metadata_uses_private_reference_and_json_rpc_session() {
    let server = MockServer::start().await;
    rpc_session(&server).await;
    Mock::given(method("POST")).and(path("/ps/mcp")).and(header("mcp-session-id","session-secret")).and(body_partial_json(json!({"id":1,"method":"tools/call","params":{"name":"video_understanding.get_metadata","arguments":{"path":{"file_id":"file_video","download_url":"https://storage.invalid/clip?sig=download-secret"}},"_meta":{"_codex_apps":{"resource_uri":"/connector_openai_video_tool/implicit_link::connector_openai_video_tool/get_metadata","contains_mcp_source":true}}}})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"jsonrpc":"2.0","id":1,"result":{"content":[{"type":"text","text":"{\"duration_seconds\":4.5,\"width\":1920}"}]}}))).expect(1).mount(&server).await;
    let metadata = client(&server)
        .video_metadata(&reference(), context())
        .await
        .unwrap();
    assert_eq!(metadata, json!({"duration_seconds":4.5,"width":1920}));
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 4);
    assert!(!requests[0].headers.contains_key("mcp-protocol-version"));
    assert!(
        requests
            .iter()
            .all(|r| !r.headers.contains_key("x-api-key"))
    );
}

#[tokio::test]
async fn video_view_decodes_sse_progress_elicitation_and_raw_base64_media() {
    let server = MockServer::start().await;
    rpc_session(&server).await;
    let sse = concat!(
        "data: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\",\"params\":{}}\r\n\r\n",
        "data: {\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"elicitation/create\",\"params\":{\"mode\":\"url\",\"url\":\"https://private.invalid\"}}\r\n\r\n",
        "data: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"Metadata: frame at 00:01\"},{\"type\":\"image\",\"mimeType\":\"image/jpeg\",\"data\":\"aW1hZ2U=\"},{\"type\":\"audio\",\"mimeType\":\"audio/wav\",\"data\":\"YXVkaW8=\"}]}}\r\n\r\n"
    );
    Mock::given(method("POST")).and(path("/ps/mcp")).and(body_partial_json(json!({"method":"tools/call","params":{"name":"video_understanding.video_view","arguments":{"source_ref":"sediment://file_video","start":1.25,"end":3.5,"fps":2.0,"resolution":720,"modalities":["frames","audio"]}}})))
        .respond_with(ResponseTemplate::new(200).set_body_raw(sse,"text/event-stream; charset=utf-8")).expect(1).mount(&server).await;
    Mock::given(method("POST"))
        .and(path("/ps/mcp"))
        .and(body_partial_json(
            json!({"jsonrpc":"2.0","id":1,"result":{"action":"cancel"}}),
        ))
        .respond_with(ResponseTemplate::new(202))
        .expect(1)
        .mount(&server)
        .await;
    let content = client(&server)
        .video_view("file_video", &view_request(), context())
        .await
        .unwrap()
        .content;
    assert_eq!(content.len(), 3);
    assert!(
        matches!(&content[0], CodexVideoContent::Text { text } if text == "Metadata: frame at 00:01")
    );
    assert!(matches!(&content[1],CodexVideoContent::Image {data,..} if data=="aW1hZ2U="));
    assert!(matches!(&content[2],CodexVideoContent::Audio {data,..} if data=="YXVkaW8="));
    let requests = server.received_requests().await.unwrap();
    let call: Value = requests
        .iter()
        .find_map(|r| {
            let v: Value = serde_json::from_slice(&r.body).ok()?;
            (v["method"] == "tools/call").then_some(v)
        })
        .unwrap();
    assert!(call["params"]["arguments"].get("start_seconds").is_none());
    assert!(call["params"]["arguments"].get("download_url").is_none());
}

#[tokio::test]
async fn video_tool_errors_and_invalid_media_are_sanitized_and_sessions_are_closed() {
    let server = MockServer::start().await;
    rpc_session(&server).await;
    Mock::given(method("POST")).and(path("/ps/mcp")).and(body_partial_json(json!({"method":"tools/call"}))).respond_with(ResponseTemplate::new(200).set_body_json(json!({"jsonrpc":"2.0","id":1,"result":{"isError":true,"content":[{"type":"text","text":"https://storage.invalid?sig=secret-error"}]}}))).expect(1).mount(&server).await;
    let error = client(&server)
        .video_view("file_video", &view_request(), context())
        .await
        .unwrap_err();
    assert_eq!(error, CodexVideoError::Tool);
    assert!(!format!("{error} {error:?}").contains("secret-error"));
    server.verify().await;
    server.reset().await;
    rpc_session(&server).await;
    Mock::given(method("POST")).and(path("/ps/mcp")).and(body_partial_json(json!({"method":"tools/call"}))).respond_with(ResponseTemplate::new(200).set_body_json(json!({"jsonrpc":"2.0","id":1,"result":{"content":[{"type":"image","mimeType":"image/png","data":"https://storage.invalid?sig=private"}]}}))).mount(&server).await;
    assert_eq!(
        client(&server)
            .video_view("file_video", &view_request(), context())
            .await
            .unwrap_err(),
        CodexVideoError::Protocol
    );
}

#[tokio::test]
async fn video_rejects_invalid_ranges_resolution_and_path_segments_before_sending() {
    let server = MockServer::start().await;
    let client = client(&server);
    for resolution in [
        json!(0),
        json!(4097),
        json!(1.5),
        json!("https://wrong"),
        json!({"value":720}),
    ] {
        let mut request = view_request();
        request.resolution = Some(resolution);
        assert_eq!(
            client
                .video_view("file_video", &request, context())
                .await
                .unwrap_err(),
            CodexVideoError::InvalidRequest
        );
    }
    let mut request = view_request();
    request.end_seconds = request.start_seconds;
    assert_eq!(
        client
            .video_view("file_video", &request, context())
            .await
            .unwrap_err(),
        CodexVideoError::InvalidRequest
    );
    assert_eq!(
        client
            .complete_video_upload("../private", context())
            .await
            .unwrap_err(),
        CodexVideoError::InvalidRequest
    );
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn video_control_response_reads_are_bounded() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/files"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![b' '; 1024 * 1024 + 1]))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        client(&server)
            .create_video_upload(&create_request(), context())
            .await
            .unwrap_err(),
        CodexVideoError::BodyTooLarge
    );
}

#[tokio::test]
async fn video_storage_headers_match_mcp_allowlist_and_supply_azure_blob_type() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/files")).respond_with(ResponseTemplate::new(200).set_body_json(json!({"file_id":"file_video","upload_url":"https://fixture.blob.core.windows.net/clip?sig=private","upload_headers":{"X-MS-Version":"2024-01-01"}}))).mount(&server).await;
    let upload = client(&server)
        .create_video_upload(&create_request(), context())
        .await
        .unwrap();
    assert_eq!(upload.upload_headers["x-ms-blob-type"], "BlockBlob");
    assert_eq!(upload.upload_headers["x-ms-version"], "2024-01-01");
    for headers in [
        json!({"x-forwarded-for":"127.0.0.1"}),
        json!({"x-custom":"unsafe"}),
        json!({"content-type":"text/plain"}),
        json!({"x-ms-version":"non-ascii-值"}),
        json!({"Content-Type":"video/mp4","content-type":"video/mp4"}),
    ] {
        server.reset().await;
        Mock::given(method("POST")).and(path("/files")).respond_with(ResponseTemplate::new(200).set_body_json(json!({"file_id":"file_video","upload_url":"https://storage.invalid/clip","upload_headers":headers}))).mount(&server).await;
        assert_eq!(
            client(&server)
                .create_video_upload(&create_request(), context())
                .await
                .unwrap_err(),
            CodexVideoError::Protocol
        );
    }
}

#[tokio::test]
async fn video_view_rejects_urls_signature_fields_unsupported_mime_and_unrequested_modalities() {
    let server = MockServer::start().await;
    let blocked = vec![
        json!({"type":"text","text":"frame at 00:01 https://storage.invalid/clip?sig=private"}),
        json!({"type":"text","text":"{\"download_url\":\"https://storage.invalid/clip\"}"}),
        json!({"type":"text","text":"{\"signature\":\"private\"}"}),
        json!({"type":"image","mimeType":"image/svg+xml","data":"aW1hZ2U="}),
        json!({"type":"audio","mimeType":"audio/x-unknown","data":"YXVkaW8="}),
        json!({"type":"audio","mimeType":"audio/wav","data":"YXVkaW8="}),
        json!({"type":"text","text":"Audio data:audio/wav;base64,YXVkaW8="}),
        json!({"type":"text","text":"Frame (data:image/png;base64,aW1hZ2U=)"}),
        json!({"type":"text","text":r#"{"signed_url":"https:\/\/storage.example\/clip?token=PRIVATE"}"#}),
        json!({"type":"text","text":r#"{"access_token":"PRIVATE"}"#}),
        json!({"type":"text","text":r#"Metadata: {"\u0061ccess\u005ftoken":"PRIVATE"}"#}),
        json!({"type":"text","text":r#"Metadata: {"note":"\u0068ttps:\/\/storage.example\/clip?token=PRIVATE"}"#}),
        json!({"type":"text","text":serde_json::to_string(r#"{"note":"https:\/\/storage.example\/clip?token=PRIVATE"}"#).unwrap()}),
        json!({"type":"text","text":"Authorization: Bearer PRIVATE"}),
        json!({"type":"text","text":"aUtHoRiZaTiOn \t : \tPRIVATE"}),
        json!({"type":"text","text":"Metadata: BeArEr\tPRIVATE"}),
        json!({"type":"text","text":"Cookie \t= session=PRIVATE"}),
        json!({"type":"text","text":"signature \n = PRIVATE"}),
        json!({"type":"text","text":"token \t : PRIVATE"}),
        json!({"type":"text","text":"访问凭据Authorization: PRIVATE"}),
        json!({"type":"text","text":"Frame [download](PRIVATE)"}),
        json!({"type":"text","text":"Frame src=PRIVATE"}),
        json!({"type":"text","text":"{\"nested\":{\"next_cursor\":\"PRIVATE\"}}"}),
        json!({"type":"text","text":"nextCursor=PRIVATE"}),
        json!({"type":"text","text":"next-cursor=PRIVATE"}),
    ];
    for (index, content) in blocked.into_iter().enumerate() {
        server.reset().await;
        rpc_session(&server).await;
        Mock::given(method("POST"))
            .and(path("/ps/mcp"))
            .and(body_partial_json(json!({"method":"tools/call"})))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({"jsonrpc":"2.0","id":1,"result":{"content":[content]}})),
            )
            .mount(&server)
            .await;
        let mut request = view_request();
        if index == 5 {
            request.modalities = vec!["frames".into()];
        }
        assert_eq!(
            client(&server)
                .video_view("file_video", &request, context())
                .await
                .unwrap_err(),
            CodexVideoError::Protocol
        );
        server.verify().await;
    }
}

#[tokio::test]
async fn video_media_overflow_is_explicit_and_never_truncated() {
    let server = MockServer::start().await;
    for content in [
        vec![json!({"type":"image","mimeType":"image/jpeg","data":"aW1hZ2U="}); 61],
        vec![json!({"type":"text","text":"Frame at 0.5 seconds."}); 129],
    ] {
        server.reset().await;
        rpc_session(&server).await;
        Mock::given(method("POST"))
            .and(path("/ps/mcp"))
            .and(body_partial_json(json!({"method":"tools/call"})))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({"jsonrpc":"2.0","id":1,"result":{"content":content}})),
            )
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            client(&server)
                .video_view("file_video", &view_request(), context())
                .await
                .unwrap_err(),
            CodexVideoError::MediaTooLarge
        );
        server.verify().await;
    }
}
