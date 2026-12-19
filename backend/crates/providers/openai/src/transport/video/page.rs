//! 拆出工具分页控制字段，再对将返回客户端的内容执行既有安全边界。

use super::*;

pub(super) fn valid_upstream_cursor(cursor: &str) -> bool {
    !cursor.is_empty() && cursor.len() <= 8192 && !cursor.chars().any(char::is_control)
}

pub(super) fn view_arguments(file_id: &str, request: &CodexVideoViewRequest) -> Value {
    let mut arguments = json!({"source_ref":format!("sediment://{file_id}"),"start":request.start_seconds,"end":request.end_seconds,"modalities":request.modalities});
    if let Some(fps) = request.fps {
        arguments["fps"] = json!(fps);
    }
    if let Some(resolution) = &request.resolution {
        arguments["resolution"] = resolution.clone();
    }
    if let Some(cursor) = &request.cursor {
        arguments["cursor"] = json!(cursor);
    }
    arguments
}

pub(super) fn decode_page(
    result: Value,
    request: &CodexVideoViewRequest,
) -> Result<CodexVideoViewResponse> {
    let mut content: Vec<CodexVideoContent> =
        serde_json::from_value(result["content"].clone()).map_err(|_| CodexVideoError::Protocol)?;
    if content.len() > 128 {
        return Err(CodexVideoError::MediaTooLarge);
    }
    let mut upstream_cursor = None;
    let mut reported_more = None;
    if let Some(CodexVideoContent::Text { text }) = content.first_mut()
        && let Ok(Value::Object(mut summary)) = serde_json::from_str::<Value>(text)
    {
        let had_cursor = summary.contains_key("next_cursor");
        upstream_cursor = match summary.remove("next_cursor") {
            None | Some(Value::Null) => None,
            Some(Value::String(cursor)) if valid_upstream_cursor(&cursor) => Some(cursor),
            _ => return Err(CodexVideoError::Protocol),
        };
        reported_more = match summary.get("has_more") {
            None => None,
            Some(Value::Bool(value)) => Some(*value),
            _ => return Err(CodexVideoError::Protocol),
        };
        // 上游原始游标仅用于内部续读，不能混在普通文本内容中返回或被诊断记录。
        if had_cursor {
            *text = serde_json::to_string(&summary).map_err(|_| CodexVideoError::Protocol)?;
        }
    }
    if reported_more == Some(false) && upstream_cursor.is_some() {
        return Err(CodexVideoError::Protocol);
    }
    let has_more = reported_more.unwrap_or(upstream_cursor.is_some());
    if request
        .cursor
        .as_ref()
        .zip(upstream_cursor.as_ref())
        .is_some_and(|(previous, next)| previous == next)
    {
        return Err(CodexVideoError::Protocol);
    }
    let mut frames = 0usize;
    for item in &content {
        match item {
            CodexVideoContent::Image { mime_type, data }
                if matches!(
                    mime_type.as_str(),
                    "image/jpeg" | "image/png" | "image/webp" | "image/gif"
                ) && request.modalities.iter().any(|value| value == "frames") =>
            {
                frames += 1;
                if frames > 60 {
                    return Err(CodexVideoError::MediaTooLarge);
                }
                validate_base64(data)?
            }
            CodexVideoContent::Audio { mime_type, data }
                if matches!(
                    mime_type.as_str(),
                    "audio/wav"
                        | "audio/mpeg"
                        | "audio/flac"
                        | "audio/ogg"
                        | "audio/aac"
                        | "audio/mp4"
                        | "audio/webm"
                ) && request.modalities.iter().any(|value| value == "audio") =>
            {
                validate_base64(data)?
            }
            CodexVideoContent::Text { text }
                if safe_video_text(
                    text,
                    [request.cursor.as_deref(), upstream_cursor.as_deref()],
                ) => {}
            _ => return Err(CodexVideoError::Protocol),
        };
    }
    Ok(CodexVideoViewResponse {
        content,
        has_more,
        upstream_cursor,
    })
}

#[cfg(test)]
mod tests;
