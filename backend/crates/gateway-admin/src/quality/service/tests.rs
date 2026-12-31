use super::*;
use gateway_core::error::{ClientVisibleUpstreamResponse, OpaqueUpstreamValue, ProviderError};
use tokio::time::{Instant, sleep};

fn clock(first: u32, idle: u32) -> timeout::AttemptClock {
    timeout::AttemptClock::new(QualityCheckTimeouts {
        first_response_seconds: first,
        idle_seconds: idle,
    })
}

#[tokio::test(start_paused = true)]
async fn quality_timeout_excludes_queue_and_allows_continuous_generation_over_ten_minutes() {
    let clock = clock(30, 30);
    let cancel = CancellationToken::new();
    let probe = async {
        sleep(Duration::from_secs(800)).await;
        clock.observe(&ProbeEvent::Sending);
        for _ in 0..16 {
            sleep(Duration::from_secs(20)).await;
            clock.observe(&ProbeEvent::Progress);
            sleep(Duration::from_secs(20)).await;
            clock.observe(&ProbeEvent::Text("x".into()));
        }
        clock.observe(&ProbeEvent::Completed(None));
        Ok(gateway_core::engine::probe::AccountProbeResult { text: Vec::new() })
    };
    let outcome = clock.run(probe, &cancel).await;
    assert!(outcome.error.is_none());
    assert_eq!(outcome.state, "sent");
    assert!(!cancel.is_cancelled());
}

#[tokio::test(start_paused = true)]
async fn quality_timeout_ignores_headers_metadata_and_empty_text_and_bounds_cleanup() {
    for received in [true, false] {
        let clock = clock(30, 600);
        let cancel = CancellationToken::new();
        let start = Instant::now();
        let probe = async {
            clock.observe(&ProbeEvent::Sending);
            sleep(Duration::from_secs(20)).await;
            if received {
                clock.observe(&ProbeEvent::Response(Some(200)));
                clock.observe(&ProbeEvent::Usage(Some(1), Some(0)));
                clock.observe(&ProbeEvent::ResponseModel("model".into()));
                clock.observe(&ProbeEvent::Text(String::new()));
                cancel.cancelled().await;
                return Ok(gateway_core::engine::probe::AccountProbeResult { text: Vec::new() });
            }
            std::future::pending().await
        };
        let outcome = clock.run(probe, &cancel).await;
        let error = outcome.error.unwrap();
        assert!(cancel.is_cancelled());
        assert_eq!(error.code, "first_response_timeout");
        assert_eq!(error.status, received.then_some(200));
        assert_eq!(outcome.state, if received { "sent" } else { "ambiguous" });
        assert_eq!(outcome.retry, ProbeRetry::Prohibited);
        assert_eq!(start.elapsed().as_secs(), if received { 30 } else { 32 });
    }
}

#[tokio::test(start_paused = true)]
async fn quality_timeout_switches_to_shorter_idle_after_reasoning_and_renews_on_text() {
    let clock = clock(320, 30);
    let cancel = CancellationToken::new();
    let start = Instant::now();
    let probe = async {
        clock.observe(&ProbeEvent::Sending);
        sleep(Duration::from_secs(10)).await;
        clock.observe(&ProbeEvent::Progress);
        sleep(Duration::from_secs(15)).await;
        clock.observe(&ProbeEvent::Text("part".into()));
        cancel.cancelled().await;
        Ok(gateway_core::engine::probe::AccountProbeResult { text: Vec::new() })
    };
    let outcome = clock.run(probe, &cancel).await;
    assert_eq!(start.elapsed().as_secs(), 55);
    assert_eq!(outcome.error.unwrap().code, "generation_idle_timeout");
    assert_eq!(outcome.retry, ProbeRetry::Prohibited);
    assert_eq!(outcome.state, "sent");
}

#[tokio::test(start_paused = true)]
async fn quality_timeout_does_not_override_manual_stop_or_replay_partial_responses() {
    let cancel = CancellationToken::new();
    let stopped = clock(600, 600);
    let probe = async {
        stopped.observe(&ProbeEvent::Sending);
        sleep(Duration::from_secs(10)).await;
        cancel.cancel();
        std::future::pending().await
    };
    let outcome = stopped.run(probe, &cancel).await;
    assert!(outcome.error.is_none());
    assert_eq!(outcome.retry, ProbeRetry::Prohibited);
    assert_eq!(outcome.state, "ambiguous");

    let clock = clock(600, 600);
    let error = ProviderError::new(ProviderErrorKind::Transport, UpstreamSendState::Ambiguous);
    let probe = async {
        clock.observe(&ProbeEvent::Sending);
        clock.observe(&ProbeEvent::Text("partial".into()));
        Err(AccountProbeError::from(&error))
    };
    let outcome = clock.run(probe, &CancellationToken::new()).await;
    assert_eq!(outcome.state, "sent");
    assert_eq!(outcome.error.unwrap().code, "stream_interrupted");
    assert_eq!(outcome.retry, ProbeRetry::Prohibited);
}

#[tokio::test]
async fn quality_timeout_preserves_proven_retry_before_generation() {
    let not_sent = ProviderError::new(ProviderErrorKind::Transport, UpstreamSendState::NotSent);
    let limited = ProviderError::new(ProviderErrorKind::RateLimited, UpstreamSendState::Sent)
        .with_status(429)
        .with_client_visible_upstream_response(ClientVisibleUpstreamResponse::new(
            429,
            None,
            "limited".into(),
        ))
        .with_replay_safe();
    for (error, retry) in [
        (not_sent, ProbeRetry::NotSent),
        (limited, ProbeRetry::Rejected429),
    ] {
        let clock = clock(30, 30);
        let probe = async {
            clock.observe(&ProbeEvent::Sending);
            if retry == ProbeRetry::Rejected429 {
                clock.observe(&ProbeEvent::Response(Some(429)));
            }
            Err(AccountProbeError::from(&error))
        };
        let outcome = clock.run(probe, &CancellationToken::new()).await;
        assert_eq!(outcome.retry, retry);
    }
}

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
