//! Codex 隐私配置拥有独立编辑版本；全局版本只用于运行快照发布。

use gateway_core::settings::privacy::CodexPrivacyPolicy;

use super::Revision;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivacySettings {
    pub revision: Revision,
    pub config_revision: Revision,
    pub policy: CodexPrivacyPolicy,
}
