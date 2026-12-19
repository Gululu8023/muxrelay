use super::*;

fn remove_video_cursor(content: &mut Vec<CodexVideoContent>) -> Result<bool> {
    let request = CodexVideoViewRequest {
        start_seconds: 0.0,
        end_seconds: 60.0,
        fps: Some(1.0),
        resolution: None,
        modalities: vec!["frames".into(), "audio".into()],
        cursor: None,
    };
    let response = page::decode_page(json!({"content":content}), &request)?;
    *content = response.content;
    Ok(response.has_more)
}

#[test]
fn read_header_removes_native_cursor_and_preserves_other_content() {
    let mut content = vec![
        CodexVideoContent::Text {
            text: json!({"next_cursor":"private-native-value","audio_status":"pending","count":5})
                .to_string(),
        },
        CodexVideoContent::Text {
            text: "Frame at 0.5 seconds.".to_owned(),
        },
        CodexVideoContent::Image {
            mime_type: "image/jpeg".to_owned(),
            data: "aW1hZ2U=".to_owned(),
        },
        CodexVideoContent::Audio {
            mime_type: "audio/wav".to_owned(),
            data: "YXVkaW8=".to_owned(),
        },
    ];
    assert!(remove_video_cursor(&mut content).unwrap());
    let encoded = serde_json::to_string(&content).unwrap();
    assert!(!encoded.contains("private-native-value"));
    assert!(!encoded.contains("next_cursor"));
    assert!(encoded.contains("pending"));
    assert!(encoded.contains("Frame at 0.5 seconds."));
    assert!(encoded.contains("aW1hZ2U="));
    assert!(encoded.contains("YXVkaW8="));
}

#[test]
fn read_header_reports_no_more_and_preserves_unrelated_text_bytes() {
    for original in ["Frame at 1 seconds.", "{ \"count\" : 3 }"] {
        let mut content = vec![CodexVideoContent::Text {
            text: original.to_owned(),
        }];
        assert!(!remove_video_cursor(&mut content).unwrap());
        assert!(matches!(&content[0],CodexVideoContent::Text {text} if text == original));
    }
    let mut content = vec![CodexVideoContent::Text {
        text: "{\"next_cursor\":null,\"count\":3}".to_owned(),
    }];
    assert!(!remove_video_cursor(&mut content).unwrap());
    assert!(matches!(&content[0],CodexVideoContent::Text {text} if text == "{\"count\":3}"));
    let mut content = vec![CodexVideoContent::Text {
        text: "{\"next_cursor\":7}".to_owned(),
    }];
    assert_eq!(
        remove_video_cursor(&mut content).unwrap_err(),
        CodexVideoError::Protocol
    );
    for summary in [
        json!({"has_more":true}),
        json!({"has_more":true,"next_cursor":null}),
    ] {
        let mut content = vec![CodexVideoContent::Text {
            text: summary.to_string(),
        }];
        assert!(remove_video_cursor(&mut content).unwrap());
    }
    for summary in [
        json!({"has_more":"true"}),
        json!({"has_more":false,"next_cursor":"private"}),
    ] {
        let mut content = vec![CodexVideoContent::Text {
            text: summary.to_string(),
        }];
        assert_eq!(
            remove_video_cursor(&mut content).unwrap_err(),
            CodexVideoError::Protocol
        );
    }
}

#[test]
fn residual_native_cursor_cannot_escape_in_nested_or_secondary_text() {
    for text in [
        "{\"nested\":{\"next_cursor\":\"private\"}}",
        "{\"cursor\":\"private\"}",
        "nextCursor=private",
        "next-cursor=private",
        "Metadata: {\"next\\u005fcursor\":\"private\"}",
    ] {
        assert!(!safe_video_text(text, [None, None]));
    }
}
