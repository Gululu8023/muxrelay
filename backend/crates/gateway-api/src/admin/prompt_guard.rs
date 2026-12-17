//! Prompt 审查专项设置的 HTTP 投影。

use gateway_admin::model::settings::RuntimeSettings;
use serde_json::{Value, json};

pub(super) fn settings_body(current: RuntimeSettings) -> Value {
    json!({
        "configRevision": current.config_revision.get(),
        "config": current.values.prompt_guard,
        "retentionDays": current.values.usage_retention_days,
    })
}
