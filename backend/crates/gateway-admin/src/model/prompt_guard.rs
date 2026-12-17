//! Prompt 审查的本地策略、会话限制与上游证据采集设置。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct PromptGuardConfig {
    pub enabled: bool,
    pub mode: String,
    pub local_action: String,
    pub threshold: u32,
    pub strict_threshold: u32,
    pub strict_terminal_enabled: bool,
    pub disabled_rules: Vec<String>,
    pub conversation_lock_enabled: bool,
    pub conversation_lock_ttl_hours: u32,
    /// 采集上游策略拒绝的脱敏证据，候选规则须由管理员编辑和发布。
    pub learning_enabled: bool,
}
impl Default for PromptGuardConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: "enforce".into(),
            local_action: "block".into(),
            threshold: 50,
            strict_threshold: 90,
            strict_terminal_enabled: true,
            disabled_rules: Vec::new(),
            conversation_lock_enabled: false,
            conversation_lock_ttl_hours: 24,
            learning_enabled: true,
        }
    }
}
impl PromptGuardConfig {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !matches!(self.mode.as_str(), "observe" | "enforce")
            || !matches!(self.local_action.as_str(), "warn" | "block")
            || !(1..=1000).contains(&self.threshold)
            || !(self.threshold..=1000).contains(&self.strict_threshold)
            || !(1..=720).contains(&self.conversation_lock_ttl_hours)
            || self.disabled_rules.len() > 1024
            || self
                .disabled_rules
                .iter()
                .any(|id| id.is_empty() || id.len() > 128)
        {
            return Err("promptGuard");
        }
        Ok(())
    }
}
