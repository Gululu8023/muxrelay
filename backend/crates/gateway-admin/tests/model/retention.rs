//! 验证历史保留窗口的有效范围与各类数据的独立配置

use gateway_admin::model::retention::{RetentionPolicy, RetentionTarget};

#[test]
fn retention_policy_rejects_invalid_windows_and_preserves_independent_windows() {
    for (usage, ops, audit) in [(31, 1, 1), (1, 31, 1), (1, 1, 366)] {
        assert!(RetentionPolicy::try_new(usage, ops, audit).is_err());
    }
    let policy = RetentionPolicy::try_new(30, 7, 90).unwrap();
    assert_eq!(policy.days(RetentionTarget::ModelRequests), 30);
    assert_eq!(policy.days(RetentionTarget::OpsEvents), 7);
    assert_eq!(policy.days(RetentionTarget::AdminAuditEvents), 90);
}

#[test]
fn request_retention_accepts_short_windows_without_changing_other_targets() {
    for days in [0, 1, 3, 7, 15, 30] {
        let policy = RetentionPolicy::try_new(days, 30, 90).unwrap();
        assert_eq!(policy.days(RetentionTarget::ModelRequests), days);
        assert_eq!(policy.days(RetentionTarget::OpsEvents), 30);
        assert_eq!(policy.days(RetentionTarget::AdminAuditEvents), 90);
    }
}
