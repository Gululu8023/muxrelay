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
