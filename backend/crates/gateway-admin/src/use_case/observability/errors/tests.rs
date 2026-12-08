use super::*;

#[test]
fn account_pool_errors_are_local_without_changing_real_upstream_origin() {
    for kind in ["account_pool_unavailable", "account_pool_quota_exhausted"] {
        assert_eq!(
            error_origin(false, None, None, None, Some(kind), None, None),
            UsageErrorOrigin::Proxy,
        );
    }
    assert_eq!(
        error_origin(
            false,
            None,
            None,
            Some(429),
            Some("rate_limited"),
            None,
            None
        ),
        UsageErrorOrigin::Upstream,
    );
    assert_eq!(
        error_origin(false, None, None, None, Some("rate_limited"), None, None),
        UsageErrorOrigin::Unknown,
    );
}
