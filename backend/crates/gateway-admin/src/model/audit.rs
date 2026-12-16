//! 管理写入的审计分类；适配器只能补充事务实际写入的字段与实体标识

use super::{
    MutationActor, MutationContext,
    auth::{AdminAuditEvent, AuditActorKind, admin_session_actor_ref},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutationAuditOperation {
    AdminHttpCommand,
    ModelPricingSync,
    ModelPricingUpdate,
    RuntimeSettingsReplace,
    CodexPrivacyUpdate,
    PromptGuardRuleSave,
    PromptGuardRuleTransition,
    PromptGuardLockRelease,
    PromptGuardDisposition,
    AdminApiKeyChanged { exists: bool },
    AccountGroupCreate,
    AccountGroupUpdate,
    AccountGroupEnabled { enabled: bool },
    AccountGroupDelete,
    ClientApiKeyResetBudget,
    ClientApiKeySetBudgetWindow,
    ProviderAccountUpdate,
    BackupStorageUpdate,
    BackupScheduleUpdate,
    BackupCreate,
    BackupDelete,
    BackupConnectionTest,
    BackupDownloadUrl,
    ProviderAccountRecover,
    ProviderAccountBatchUpdate,
    ProviderAccountDelete,
    ProviderAccountExportCredentials,
    ClientApiKeyUpdateBudgetLimits,
    ClientApiKeyBatchUpdate,
    ClientApiKeyCreate,
    ClientApiKeyUpdate,
    ClientApiKeyEnabled { enabled: bool },
    ClientApiKeyDelete,
    OutboundProxyCreate,
    OutboundProxyUpdate,
    OutboundProxyDelete,
    OutboundProxyTest,
    ProviderAccountImportDocument,
    ProviderAccountRotateCredential,
    ProviderAccountRefreshCredential,
    ProviderAccountAuthorize,
    ProviderAccountReauthorize,
}

impl MutationAuditOperation {
    #[must_use]
    pub const fn classification(self) -> (&'static str, &'static str) {
        match self {
            Self::AdminHttpCommand => ("http.command", "admin_command"),
            Self::ModelPricingSync => ("pricing.sync", "model_pricing"),
            Self::ModelPricingUpdate => ("pricing.update", "model_pricing"),
            Self::RuntimeSettingsReplace => ("settings.replace", "runtime_settings"),
            Self::CodexPrivacyUpdate => ("privacy.update", "codex_privacy"),
            Self::PromptGuardRuleSave => ("prompt_guard.rule_saved", "prompt_guard_candidate"),
            Self::PromptGuardRuleTransition => {
                ("prompt_guard.rule_transition", "prompt_guard_candidate")
            }
            Self::PromptGuardLockRelease => ("prompt_guard.lock_released", "prompt_guard_lock"),
            Self::PromptGuardDisposition => {
                ("prompt_guard.record_processed", "prompt_guard_record")
            }
            Self::AdminApiKeyChanged { exists } => (
                if exists {
                    "admin_api_key.replace"
                } else {
                    "admin_api_key.delete"
                },
                "runtime_settings",
            ),
            Self::AccountGroupCreate => ("create", "account_group"),
            Self::AccountGroupUpdate => ("update", "account_group"),
            Self::AccountGroupEnabled { enabled } => {
                (if enabled { "enable" } else { "disable" }, "account_group")
            }
            Self::AccountGroupDelete => ("delete", "account_group"),
            Self::ClientApiKeyResetBudget => ("reset_budget", "client_api_key"),
            Self::ClientApiKeySetBudgetWindow => ("set_budget_window", "client_api_key"),
            Self::ProviderAccountUpdate => ("update", "provider_account"),
            Self::BackupStorageUpdate => ("backup.s3_config_updated", "backup_settings"),
            Self::BackupScheduleUpdate => ("backup.schedule_updated", "backup_settings"),
            Self::BackupCreate => ("backup.created", "backup"),
            Self::BackupDelete => ("backup.delete_requested", "backup"),
            Self::BackupConnectionTest => ("backup.s3_connection_tested", "backup_settings"),
            Self::BackupDownloadUrl => ("backup.download_url_created", "backup"),
            Self::ProviderAccountRecover => ("recover", "provider_account"),
            Self::ProviderAccountBatchUpdate => ("batch_update", "provider_account"),
            Self::ProviderAccountDelete => ("delete", "provider_account"),
            Self::ProviderAccountExportCredentials => ("export_credentials", "provider_account"),
            Self::ClientApiKeyUpdateBudgetLimits => ("update_budget_limits", "client_api_key"),
            Self::ClientApiKeyBatchUpdate => ("batch_update", "client_api_key"),
            Self::ClientApiKeyCreate => ("create", "client_api_key"),
            Self::ClientApiKeyUpdate => ("update", "client_api_key"),
            Self::ClientApiKeyEnabled { enabled } => {
                (if enabled { "enable" } else { "disable" }, "client_api_key")
            }
            Self::ClientApiKeyDelete => ("delete", "client_api_key"),
            Self::OutboundProxyCreate => ("create", "outbound_proxy"),
            Self::OutboundProxyUpdate => ("update", "outbound_proxy"),
            Self::OutboundProxyDelete => ("delete", "outbound_proxy"),
            Self::OutboundProxyTest => ("test", "outbound_proxy"),
            Self::ProviderAccountImportDocument => ("import_document", "provider_account"),
            Self::ProviderAccountRotateCredential => ("rotate_credential", "provider_account"),
            Self::ProviderAccountRefreshCredential => ("refresh_credential", "provider_account"),
            Self::ProviderAccountAuthorize => ("authorize", "provider_account"),
            Self::ProviderAccountReauthorize => ("reauthorize", "provider_account"),
        }
    }
}

/// 分类与稳定实体标识共同组成审计意图，字段差异由同一提交事务补齐
#[derive(Debug, Clone, Copy)]
pub struct MutationAuditIntent<'a> {
    pub operation: MutationAuditOperation,
    pub entity_ref: &'a str,
}

impl MutationAuditIntent<'_> {
    #[must_use]
    pub fn event(self, context: &MutationContext, changed_fields: Vec<String>) -> AdminAuditEvent {
        let (actor_kind, actor_admin_user_id, actor_ref) = match &context.actor {
            MutationActor::AdminSession { admin_user_id } => (
                AuditActorKind::AdminSession,
                Some(admin_user_id.clone()),
                admin_session_actor_ref(admin_user_id),
            ),
            MutationActor::AdminApiKey => (
                AuditActorKind::AdminApiKey,
                None,
                "admin_api_key".to_owned(),
            ),
            MutationActor::System => (AuditActorKind::System, None, "system".to_owned()),
        };
        let (action, entity_kind) = self.operation.classification();
        AdminAuditEvent {
            result: Default::default(),
            source_ip: context.source_ip,
            client_ip: context.client_ip,
            ip_source: context.ip_source.clone(),
            attempted_username: None,
            id: format!("audit_{}", uuid::Uuid::now_v7().simple()),
            actor_kind,
            actor_admin_user_id,
            actor_ref,
            request_id: Some(context.request_id.clone()),
            action: action.to_owned(),
            entity_kind: entity_kind.to_owned(),
            entity_ref: self.entity_ref.to_owned(),
            config_revision: None,
            changed_fields,
            occurred_at: chrono::Utc::now(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditResult {
    #[default]
    Succeeded,
    Failed,
    Conflict,
}
impl AuditResult {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Conflict => "conflict",
        }
    }
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AuditQuery {
    pub page: u32,
    pub page_size: u16,
    pub search: Option<String>,
    pub actor: Option<String>,
    pub action: Option<String>,
    pub entity_kind: Option<String>,
    pub entity_ref: Option<String>,
    pub request_id: Option<String>,
    pub result: Option<AuditResult>,
    pub start: Option<chrono::DateTime<chrono::Utc>>,
    pub end: Option<chrono::DateTime<chrono::Utc>>,
}
impl AuditQuery {
    pub fn validate(&self) -> Result<(), super::AdminError> {
        if self.page == 0
            || self.page_size == 0
            || self.page_size > 100
            || u64::from(self.page) * u64::from(self.page_size) > 1_000_000
            || [
                self.search.as_ref(),
                self.actor.as_ref(),
                self.action.as_ref(),
                self.entity_kind.as_ref(),
                self.entity_ref.as_ref(),
                self.request_id.as_ref(),
            ]
            .into_iter()
            .flatten()
            .any(|v| v.is_empty() || v.len() > 512 || v.chars().any(char::is_control))
            || self
                .start
                .zip(self.end)
                .is_some_and(|(start, end)| start >= end)
        {
            return Err(super::AdminError::invalid("audit.invalid_query"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditSummary {
    pub id: String,
    pub actor_kind: String,
    pub actor_ref: String,
    pub request_id: Option<String>,
    pub action: String,
    pub entity_kind: String,
    pub entity_ref: String,
    /// 写入时的对象展示名称快照；早于该字段的记录及无名称对象为 None，不按当前状态补写。
    pub entity_label: Option<String>,
    pub config_revision: Option<i64>,
    pub result: AuditResult,
    pub source_ip: Option<String>,
    pub client_ip: Option<String>,
    pub ip_source: Option<String>,
    pub attempted_username: Option<String>,
    pub changed_fields: Vec<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditDetail {
    #[serde(flatten)]
    pub record: AuditSummary,
    pub before_values: serde_json::Map<String, serde_json::Value>,
    pub after_values: serde_json::Map<String, serde_json::Value>,
}
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditPage {
    pub items: Vec<AuditSummary>,
    pub entity_kinds: Vec<String>,
    pub total: i64,
    pub page: u32,
    pub page_size: u16,
}
