use super::*;

fn request() -> CodexVideoViewRequest {
    CodexVideoViewRequest {
        start_seconds: 0.0,
        end_seconds: 7.792,
        fps: Some(2.0),
        resolution: Some(json!(480)),
        modalities: vec!["frames".to_owned(), "audio".to_owned()],
        cursor: None,
    }
}

#[test]
fn page_removes_only_control_cursor_and_preserves_media_and_time_labels() {
    let page = decode_page(json!({"content":[
        {"type":"text","text":"{\"next_cursor\":\"opaque-private-cursor\",\"has_more\":true,\"audio_included\":true}"},
        {"type":"text","text":"Frame at 1.5s"},
        {"type":"image","mimeType":"image/jpeg","data":"aW1hZ2U="},
        {"type":"audio","mimeType":"audio/wav","data":"YXVkaW8="}
    ]}),&request()).unwrap();
    assert!(page.has_more);
    assert_eq!(
        page.upstream_cursor.as_deref(),
        Some("opaque-private-cursor")
    );
    let exposed = serde_json::to_string(&page.content).unwrap();
    assert!(!exposed.contains("opaque-private-cursor"));
    assert!(!exposed.contains("next_cursor"));
    assert!(exposed.contains("Frame at 1.5s"));
    assert!(exposed.contains("YXVkaW8="));
    assert!(!format!("{page:?}").contains("opaque-private-cursor"));
}

#[test]
fn page_rejects_residual_cursors_and_explicitly_classifies_media_overflow() {
    for content in [
        json!([{"type":"text","text":"{\"next_cursor\":\"first\",\"nested\":{\"cursor\":\"hidden\"}}"}]),
        json!([{"type":"text","text":"{\"next_cursor\":\"first\"}"},{"type":"text","text":"{\"next_cursor\":\"hidden\"}"}]),
        json!([{"type":"text","text":"{\"next_cursor\":\"first\"}"},{"type":"text","text":"nextCursor=hidden"}]),
        json!([{"type":"text","text":"{\"has_more\":false,\"next_cursor\":\"conflicting\"}"}]),
        json!([{"type":"text","text":"{\"next_cursor\":7}"}]),
    ] {
        assert_eq!(
            decode_page(json!({"content":content}), &request()).unwrap_err(),
            CodexVideoError::Protocol
        );
    }
    let too_many = vec![json!({"type":"image","mimeType":"image/jpeg","data":"aW1hZ2U="}); 61];
    assert_eq!(
        decode_page(json!({"content":too_many}), &request()).unwrap_err(),
        CodexVideoError::MediaTooLarge
    );
}

#[test]
fn page_rejects_known_input_and_output_cursors_in_every_decoded_text_layer() {
    let mut request = request();
    request.cursor = Some("input-private-cursor".to_owned());
    for cursor in ["input-private-cursor", "output-private-cursor"] {
        for echo in [
            json!({"note":cursor}).to_string(),
            json!({"current_cursor":cursor}).to_string(),
            json!({"nested":{"value":cursor}}).to_string(),
            format!("Continue with {cursor} after this page."),
            serde_json::to_string(&json!({"note":cursor}).to_string()).unwrap(),
            format!(
                "Details: {{\"note\":\"{}\"}}",
                cursor.replace("private", "pr\\u0069vate")
            ),
        ] {
            let content = json!([
                {"type":"text","text":json!({"next_cursor":"output-private-cursor","has_more":true}).to_string()},
                {"type":"text","text":echo}
            ]);
            assert_eq!(
                decode_page(json!({"content":content}), &request).unwrap_err(),
                CodexVideoError::Protocol
            );
        }
    }
    assert_eq!(
        decode_page(
            json!({"content":[{"type":"text","text":json!({
        "next_cursor":"output-private-cursor","note":"output-private-cursor"
    }).to_string()}]}),
            &request
        )
        .unwrap_err(),
        CodexVideoError::Protocol
    );
}

#[test]
fn short_cursors_do_not_match_substrings_of_time_labels() {
    for cursor in ["1", "s"] {
        let mut request = request();
        request.cursor = Some(cursor.to_owned());
        let result = json!({"content":[
            {"type":"text","text":"{\"next_cursor\":null,\"has_more\":false}"},
            {"type":"text","text":"Frame at 1 seconds."},
            {"type":"image","mimeType":"image/jpeg","data":"aW1hZ2U="}
        ]});
        // Alphabetic whole tokens remain sensitive; substrings and numeric
        // sample labels must not be rejected just because the cursor is tiny.
        assert!(decode_page(result, &request).is_ok());
    }
    let mut request = request();
    request.cursor = Some("1".to_owned());
    assert_eq!(
        decode_page(
            json!({"content":[{"type":"text","text":"{\"note\":\"1\"}"}]}),
            &request
        )
        .unwrap_err(),
        CodexVideoError::Protocol
    );
}
