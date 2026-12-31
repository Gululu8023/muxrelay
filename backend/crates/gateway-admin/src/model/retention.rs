//! 历史数据保留规则；存储实现只接受已校验的窗口

use super::AdminError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetentionTarget {
    ModelRequests,
    OpsEvents,
    AdminAuditEvents,
    QualityChecks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionPolicy {
    usage_days: u32,
    ops_days: u32,
    audit_days: u32,
}

impl RetentionPolicy {
    /// 保留期管理与全量设置保存共用的字段约束
    pub fn validate_values(
        usage_days: u32,
        ops_days: u32,
        audit_days: u32,
    ) -> Result<(), &'static str> {
        for (valid, field) in [
            (usage_days <= 30, "usage_retention_days"),
            (ops_days <= 30, "ops_event_retention_days"),
            (audit_days <= 365, "audit_retention_days"),
        ] {
            if !valid {
                return Err(field);
            }
        }
        Ok(())
    }

    pub fn try_new(usage_days: u32, ops_days: u32, audit_days: u32) -> Result<Self, AdminError> {
        if Self::validate_values(usage_days, ops_days, audit_days).is_err() {
            return Err(AdminError::invalid(
                "请求和事件保留期为 0–30 天，审计为 0–365 天；0 表示不清理",
            ));
        }
        Ok(Self {
            usage_days,
            ops_days,
            audit_days,
        })
    }

    #[must_use]
    pub const fn days(self, target: RetentionTarget) -> u32 {
        match target {
            RetentionTarget::ModelRequests => self.usage_days,
            RetentionTarget::OpsEvents => self.ops_days,
            RetentionTarget::AdminAuditEvents => self.audit_days,
            RetentionTarget::QualityChecks => 30,
        }
    }
}
