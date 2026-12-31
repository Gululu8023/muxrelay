//! 运行设置的纯值、校验与编译结果

pub(crate) mod compiled;
pub mod privacy;
pub mod request_profiles;
mod values;
pub use values::{
    SettingsValues, claude_code_min_version, client_min_versions, response_body_limit,
    validate_request_limits,
};

#[derive(Debug, thiserror::Error)]
#[error("request settings are invalid")]
pub struct InvalidSettings;

/// 仅用于手动质量检测的单次请求。两项分别计时，不构成总时长限制。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QualityCheckTimeouts {
    pub first_response_seconds: u32,
    pub idle_seconds: u32,
}

impl Default for QualityCheckTimeouts {
    fn default() -> Self {
        Self {
            first_response_seconds: 600,
            idle_seconds: 600,
        }
    }
}

impl QualityCheckTimeouts {
    pub fn validate(self) -> Result<(), &'static str> {
        if !(30..=3600).contains(&self.first_response_seconds) {
            return Err("quality_check_first_response_timeout_seconds");
        }
        if !(30..=3600).contains(&self.idle_seconds) {
            return Err("quality_check_idle_timeout_seconds");
        }
        Ok(())
    }
}
