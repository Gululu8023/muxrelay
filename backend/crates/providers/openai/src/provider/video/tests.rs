use super::*;

#[test]
fn video_response_limits_have_an_explicit_safe_error_code() {
    for limit in [
        CodexVideoError::BodyTooLarge,
        CodexVideoError::MediaTooLarge,
    ] {
        let error = video_upstream_error(limit);
        assert_eq!(error.kind(), ProviderErrorKind::MessageTooBig);
        assert_eq!(
            error.client_visible_upstream_error().unwrap().code(),
            Some("video_media_limit_exceeded")
        );
    }
}
