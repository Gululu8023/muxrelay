//! 隐私配置的编译、独立保存与运行快照发布。

use std::sync::Arc;

use async_trait::async_trait;
use gateway_core::{
    runtime::SnapshotControl,
    settings::privacy::{CodexPrivacyPolicy, PrivacyPreviewRequest, PrivacyPreviewResult},
};

use crate::{
    model::{AdminError, MutationContext, Revision, privacy::PrivacySettings},
    ports::{provider::ProviderAdminRegistry, store::SettingsStore},
};

#[async_trait]
pub trait PrivacyService: Send + Sync {
    async fn load(&self) -> Result<PrivacySettings, AdminError>;
    async fn save(
        &self,
        context: &MutationContext,
        expected: Revision,
        policy: CodexPrivacyPolicy,
    ) -> Result<PrivacySettings, AdminError>;
    async fn preview(
        &self,
        request: PrivacyPreviewRequest,
    ) -> Result<PrivacyPreviewResult, AdminError>;
}

pub(crate) struct DefaultPrivacyService {
    pub store: Arc<dyn SettingsStore>,
    pub providers: ProviderAdminRegistry,
    pub snapshot: Arc<dyn SnapshotControl>,
}

impl DefaultPrivacyService {
    fn provider(&self) -> Result<Arc<dyn crate::ports::provider::ProviderAdmin>, AdminError> {
        self.providers
            .require(&gateway_core::routing::ProviderKind::new("openai").expect("openai provider"))
            .map_err(|error| super::map_provider_error(error, "privacy"))
    }
}

#[async_trait]
impl PrivacyService for DefaultPrivacyService {
    async fn load(&self) -> Result<PrivacySettings, AdminError> {
        self.store
            .load_codex_privacy()
            .await
            .map_err(|error| super::map_store_error(error, "privacy"))
    }

    async fn save(
        &self,
        context: &MutationContext,
        expected: Revision,
        policy: CodexPrivacyPolicy,
    ) -> Result<PrivacySettings, AdminError> {
        self.provider()?
            .compile_privacy_policy(&policy)
            .map_err(|error| {
                AdminError::invalid(format!(
                    "第 {} 条规则：{}",
                    error.rule_index + 1,
                    error.reason
                ))
            })?;
        let saved = self
            .store
            .replace_codex_privacy(expected, policy, context)
            .await
            .map_err(|error| super::map_store_error(error, "privacy"))?;
        super::publish_committed(self.snapshot.as_ref(), saved.config_revision).await?;
        Ok(saved)
    }

    async fn preview(
        &self,
        request: PrivacyPreviewRequest,
    ) -> Result<PrivacyPreviewResult, AdminError> {
        self.provider()?
            .preview_privacy_policy(request)
            .map_err(|error| {
                AdminError::invalid(format!(
                    "第 {} 条规则：{}",
                    error.rule_index + 1,
                    error.reason
                ))
            })
    }
}
