use super::*;
use gateway_core::error::{ClientVisibleUpstreamResponse, OpaqueUpstreamValue, ProviderError};

#[test]
fn quality_local_refusals_keep_specific_reasons_without_account_details() {
    use AccountErrorReason as Reason;
    use AccountStatus as Status;
    let mut projection = AccountStatusProjection {
        status: Status::Normal,
        error_reason: None,
        error_message: Some("PRIVATE_ACCOUNT_MESSAGE".into()),
        cooldown: None,
    };
    assert!(Refusal::from_status(&projection).is_none());
    for (state, reason, expected) in [
        (Status::Disabled, None, "account_disabled"),
        (
            Status::Error,
            Some(Reason::CredentialExpired),
            "credential_invalid",
        ),
        (
            Status::Error,
            Some(Reason::CredentialInvalid),
            "credential_invalid",
        ),
        (
            Status::Error,
            Some(Reason::AccountUnverified),
            "account_unverified",
        ),
        (Status::Error, Some(Reason::AccountBanned), "account_banned"),
        (Status::Error, None, "account_unavailable"),
        (Status::QuotaPaused, None, "quota_paused"),
        (Status::QuotaExhausted, None, "quota_exhausted"),
        (Status::RateLimited, None, "cooldown"),
    ] {
        projection.status = state;
        projection.error_reason = reason;
        let failure = Refusal::from_status(&projection).unwrap().into_failure();
        assert_eq!(failure.code, expected);
        assert!(failure.status.is_none());
        assert!(!json!(failure).to_string().contains("PRIVATE_"));
    }
    for (reason, code) in [
        (
            QualityModelRejection::MissingAccountScope,
            "scope_unavailable",
        ),
        (QualityModelRejection::ModelRestricted, "model_restricted"),
        (QualityModelRejection::ModelUnavailable, "model_unavailable"),
    ] {
        assert_eq!(Refusal::from_model(reason).into_failure().code, code);
    }
    let mapping = Refusal::mapping_changed();
    assert_eq!(mapping.error.kind(), crate::model::AdminErrorKind::Conflict);
    assert_eq!(mapping.into_failure().code, "mapping_changed");
}

#[test]
fn quality_provider_refusals_need_explicit_model_evidence_and_never_copy_the_body() {
    use ProviderErrorKind as Kind;
    for (kind, status, code, expected) in [
        (
            Kind::Unsupported,
            403,
            "model_not_found",
            "upstream_model_rejected",
        ),
        (Kind::PermissionDenied, 403, "unknown", "forbidden"),
        (Kind::Unsupported, 403, "unknown", "forbidden"),
        (Kind::InvalidRequest, 400, "unsupported_value", "upstream"),
        (Kind::Unauthorized, 401, "invalid_api_key", "unauthorized"),
        (Kind::RateLimited, 429, "rate_limit", "rate_limited"),
        (Kind::QuotaExhausted, 429, "quota", "quota_exhausted"),
        (Kind::Unavailable, 503, "model_not_found", "upstream"),
    ] {
        let err = ProviderError::new(kind, UpstreamSendState::Sent)
            .with_status(status)
            .with_upstream_code(OpaqueUpstreamValue::new(code))
            .with_client_visible_upstream_response(ClientVisibleUpstreamResponse::new(
                status,
                None,
                "model_not_found PRIVATE_ERROR_BODY".into(),
            ));
        let probe = AccountProbeError::from(&err);
        let failure = classify(&probe);
        assert_eq!(failure.code, expected);
        assert_eq!(failure.status, Some(status));
        assert!(!json!(failure).to_string().contains("PRIVATE_"));
        assert_ne!(probe.retry(), ProbeRetry::NotSent);
    }
    for kind in [Kind::NoEligibleAccount, Kind::AccountPoolUnavailable] {
        let err = ProviderError::new(kind, UpstreamSendState::NotSent);
        let probe = AccountProbeError::from(&err);
        let item = Item {
            status: "failed".into(),
            error: Some(classify(&probe)),
            ..Default::default()
        };
        assert_eq!(item.error.as_ref().unwrap().code, "selection_failed");
        assert_eq!(
            retry_delay(&item, Some(probe.retry()), 0),
            ("prohibited", None)
        );
    }
}

#[test]
fn quality_incomplete_response_preserves_status_without_rejection_or_replay() {
    for (kind, expected) in [
        (ProviderErrorKind::Transport, "upstream"),
        (ProviderErrorKind::Timeout, "timeout"),
    ] {
        for state in [UpstreamSendState::Sent, UpstreamSendState::Ambiguous] {
            for status in [401, 403, 429, 503] {
                let error = ProviderError::new(kind, state)
                    .with_status(status)
                    .with_replay_safe();
                let probe = AccountProbeError::from(&error);
                assert_eq!(probe.upstream_status(), Some(status));
                assert!(probe.upstream_response().is_none());
                let failure = classify(&probe);
                assert_eq!(failure.status, Some(status));
                assert_eq!(failure.code, expected);
                let item = Item {
                    status: "failed".into(),
                    error: Some(failure),
                    ..Default::default()
                };
                assert!(retry_delay(&item, Some(probe.retry()), 0).1.is_none());
            }
        }
    }
}

#[test]
fn quality_observed_status_is_independent_of_the_client_response() {
    let projected = || ClientVisibleUpstreamResponse::new(403, None, "PRIVATE_PROJECTION".into());
    let error = ProviderError::new(ProviderErrorKind::Transport, UpstreamSendState::Sent)
        .with_client_visible_upstream_response(projected());
    let failure = classify(&AccountProbeError::from(&error));
    assert_eq!(failure.status, None);
    assert_eq!(failure.code, "upstream");

    let error = ProviderError::new(ProviderErrorKind::Unsupported, UpstreamSendState::Sent)
        .with_status(503)
        .with_upstream_code(OpaqueUpstreamValue::new("model_not_found"));
    let failure = classify(&AccountProbeError::from(&error));
    assert_eq!(failure.status, Some(503));
    assert_eq!(failure.code, "upstream");
    let error = error.with_client_visible_upstream_response(projected());
    let failure = classify(&AccountProbeError::from(&error));
    assert_eq!(failure.status, Some(503));
    assert_eq!(failure.code, "upstream");
    assert!(!json!(failure).to_string().contains("PRIVATE_"));
}
