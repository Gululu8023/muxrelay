use super::*;

#[test]
fn quality_retries_require_positive_send_or_rejection_proof() {
    let classify = ProbeRetry::from_provider;
    let refused = || {
        ProviderError::new(ProviderErrorKind::RateLimited, UpstreamSendState::Sent)
            .with_status(429)
            .with_client_visible_upstream_response(ClientVisibleUpstreamResponse::new(
                429,
                None,
                Bytes::new(),
            ))
    };
    let stream = ProviderError::new(ProviderErrorKind::RateLimited, UpstreamSendState::Sent)
        .with_status(200)
        .with_retry_prohibited();
    assert_eq!(classify(&stream), ProbeRetry::Prohibited);
    assert_eq!(classify(&refused()), ProbeRetry::Unproven);
    let headers_only = ProviderError::new(ProviderErrorKind::RateLimited, UpstreamSendState::Sent)
        .with_status(429)
        .with_replay_safe();
    assert_eq!(classify(&headers_only), ProbeRetry::Unproven);
    assert_eq!(
        classify(&refused().with_replay_safe()),
        ProbeRetry::Rejected429
    );
    assert_eq!(
        classify(
            &refused()
                .with_replay_safe()
                .with_same_account_retry_blocked()
        ),
        ProbeRetry::Prohibited
    );
    assert_eq!(
        classify(
            &refused()
                .with_replay_safe()
                .with_observed_send_state(UpstreamSendState::Ambiguous)
        ),
        ProbeRetry::Unproven
    );
    let unsent = ProviderError::new(ProviderErrorKind::Transport, UpstreamSendState::NotSent);
    assert_eq!(classify(&unsent), ProbeRetry::NotSent);
    assert_eq!(
        classify(&unsent.with_retry_prohibited()),
        ProbeRetry::Prohibited
    );
}

#[test]
fn quality_does_not_retry_an_empty_selection_or_static_local_refusal() {
    for kind in [
        ProviderErrorKind::NoEligibleAccount,
        ProviderErrorKind::AccountPoolUnavailable,
        ProviderErrorKind::Unauthorized,
        ProviderErrorKind::QuotaExhausted,
        ProviderErrorKind::Unsupported,
        ProviderErrorKind::RequestPolicyDenied,
        ProviderErrorKind::ProviderInfrastructureUnavailable,
    ] {
        let error = ProviderError::new(kind, UpstreamSendState::NotSent);
        assert_ne!(ProbeRetry::from_provider(&error), ProbeRetry::NotSent);
    }
    for kind in [
        ProviderErrorKind::AccountCapacityUnavailable,
        ProviderErrorKind::ConcurrencyQueueTimeout,
        ProviderErrorKind::Transport,
        ProviderErrorKind::Timeout,
    ] {
        let error = ProviderError::new(kind, UpstreamSendState::NotSent);
        assert_eq!(ProbeRetry::from_provider(&error), ProbeRetry::NotSent);
        assert_eq!(
            ProbeRetry::from_provider(&error.with_status(503)),
            ProbeRetry::Unproven
        );
    }
}
