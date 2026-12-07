//! 控制面设置与 Key 修改的 revision 锁、条件写入和同事务审计

use async_trait::async_trait;
use gateway_admin::{
    model::client_keys::BatchUpdateClientKeys, ports::store::BatchClientKeyProfileMerger,
};
use sqlx::PgPool;

use crate::{Revision, StoreError, StoreResult, postgres_unavailable};

use super::{
    AdminAuditEvent, NewClientApiKey, RuntimeSettings, RuntimeSettingsUpdate,
    UpdateClientApiKeyDetails, append_admin_audit_event_in_transaction,
    bump_config_revision_in_transaction, delete_client_api_key_in_transaction,
    insert_client_api_key_in_transaction, load_runtime_settings_from_pool,
    load_runtime_settings_in_transaction, set_client_api_key_enabled_in_transaction,
    update_admin_api_key_in_transaction, update_client_api_key_in_transaction,
    update_runtime_settings_in_transaction,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlPlaneSnapshot {
    pub settings: RuntimeSettings,
}

#[derive(Debug, Clone)]
pub struct ControlPlaneReplacement {
    pub expected_revision: Revision,
    pub settings: RuntimeSettingsUpdate,
    pub audit: AdminAuditEvent,
}

#[async_trait]
pub trait ControlPlaneRepository: Send + Sync {
    async fn load_control_plane(&self) -> StoreResult<ControlPlaneSnapshot>;

    async fn replace_control_plane(
        &self,
        replacement: ControlPlaneReplacement,
    ) -> StoreResult<ControlPlaneSnapshot>;

    /// 更新 admin_api_key 字段并推进 config revision
    async fn replace_admin_api_key(
        &self,
        admin_api_key: Option<String>,
        audit: AdminAuditEvent,
    ) -> StoreResult<Revision>;

    async fn create_client_api_key(
        &self,
        key: NewClientApiKey,
        audit: AdminAuditEvent,
    ) -> StoreResult<Revision>;

    async fn update_client_api_key(
        &self,
        key: UpdateClientApiKeyDetails,
        audit: AdminAuditEvent,
    ) -> StoreResult<Revision>;

    async fn set_client_api_key_enabled(
        &self,
        id: &str,
        enabled: bool,
        audit: AdminAuditEvent,
    ) -> StoreResult<Revision>;

    async fn delete_client_api_key(
        &self,
        id: &str,
        audit: AdminAuditEvent,
    ) -> StoreResult<Revision>;
}

#[derive(Clone)]
pub struct PgControlPlaneRepository {
    pub(super) pool: PgPool,
}

impl PgControlPlaneRepository {
    pub(crate) async fn claim_claude_warmup_slot(
        &self,
        timezone: gateway_core::time::DeploymentTimeZone,
        slot: chrono::NaiveDateTime,
    ) -> StoreResult<bool> {
        let slot = timezone
            .resolve_local(slot)
            .ok_or_else(|| StoreError::InvalidData {
                source: None,
                entity: "Claude warmup",
                message: "invalid local time".to_owned(),
            })?;
        // 与 Codex 游标分离，领取不推进配置版本，也不因配置保存或时钟回拨而重放。
        Ok(sqlx::query("update runtime_settings set anthropic_account_warmup_cursor = $1 where id = 1 and (anthropic_account_warmup_cursor is null or anthropic_account_warmup_cursor < $1)")
            .bind(slot).execute(&self.pool).await
            .map_err(|source| postgres_unavailable("claim Claude warmup slot", source))?
            .rows_affected() == 1)
    }

    pub(crate) async fn load_codex_privacy(
        &self,
    ) -> StoreResult<gateway_admin::model::privacy::PrivacySettings> {
        let (revision, config_revision, sqlx::types::Json(policy)) = sqlx::query_as::<_, (i64, i64, sqlx::types::Json<gateway_core::settings::privacy::CodexPrivacyPolicy>)>(
            "select codex_privacy_revision, config_revision, codex_privacy_policy_json from runtime_settings where id = 1",
        ).fetch_one(&self.pool).await.map_err(|source| postgres_unavailable("load privacy", source))?;
        privacy_settings(revision, config_revision, policy)
    }

    pub(crate) async fn replace_codex_privacy(
        &self,
        expected: Revision,
        policy: gateway_core::settings::privacy::CodexPrivacyPolicy,
        mut audit: AdminAuditEvent,
    ) -> StoreResult<gateway_admin::model::privacy::PrivacySettings> {
        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(|source| postgres_unavailable("begin privacy update", source))?;
        // 与所有配置写入使用同一把行锁，但只比较隐私版本；其他页面保存不使隐私草稿过期。
        let current: i64 = sqlx::query_scalar(
            "select codex_privacy_revision from runtime_settings where id = 1 for update",
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(|source| postgres_unavailable("lock privacy revision", source))?;
        if u64::try_from(current).ok() != Some(expected.get()) {
            return Err(StoreError::Conflict {
                source: None,
                entity: "privacy",
                id: "1".to_owned(),
                kind: crate::ConflictKind::StaleRevision,
            });
        }
        let before =
            super::admin_security_audit::safe_snapshot(&mut transaction, "codex_privacy", "1")
                .await?;
        let (revision, config_revision) = sqlx::query_as::<_, (i64, i64)>(
            "update runtime_settings set codex_privacy_policy_json = $1, codex_privacy_revision = codex_privacy_revision + 1,
                config_revision = config_revision + 1, updated_at = now() where id = 1 returning codex_privacy_revision, config_revision",
        ).bind(sqlx::types::Json(&policy)).fetch_one(&mut *transaction).await
            .map_err(|source| postgres_unavailable("save privacy", source))?;
        let saved = privacy_settings(revision, config_revision, policy)?;
        let after =
            super::admin_security_audit::safe_snapshot(&mut transaction, "codex_privacy", "1")
                .await?;
        audit.set_safe_diff(before, after);
        append_admin_audit_event_in_transaction(
            &mut transaction,
            audit,
            Revision::new(saved.config_revision.get())?,
        )
        .await?;
        transaction
            .commit()
            .await
            .map_err(|source| postgres_unavailable("commit privacy", source))?;
        Ok(saved)
    }

    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn privacy_settings(
    revision: i64,
    config_revision: i64,
    policy: gateway_core::settings::privacy::CodexPrivacyPolicy,
) -> StoreResult<gateway_admin::model::privacy::PrivacySettings> {
    let revision =
        Revision::new(
            u64::try_from(revision).map_err(|_| StoreError::InvalidData {
                source: None,
                entity: "privacy",
                message: "invalid revision".to_owned(),
            })?,
        )?;
    let config_revision =
        Revision::new(
            u64::try_from(config_revision).map_err(|_| StoreError::InvalidData {
                source: None,
                entity: "privacy",
                message: "invalid configuration revision".to_owned(),
            })?,
        )?;
    Ok(gateway_admin::model::privacy::PrivacySettings {
        revision: gateway_admin::model::Revision::new(revision.get()).expect("validated revision"),
        config_revision: gateway_admin::model::Revision::new(config_revision.get())
            .expect("validated revision"),
        policy,
    })
}

#[async_trait]
impl ControlPlaneRepository for PgControlPlaneRepository {
    async fn load_control_plane(&self) -> StoreResult<ControlPlaneSnapshot> {
        let settings = load_runtime_settings_from_pool(&self.pool).await?;
        Ok(ControlPlaneSnapshot { settings })
    }

    async fn replace_control_plane(
        &self,
        mut replacement: ControlPlaneReplacement,
    ) -> StoreResult<ControlPlaneSnapshot> {
        replacement.settings.validate()?;
        let mut transaction =
            self.pool.begin().await.map_err(|source| {
                postgres_unavailable("begin control plane replacement", source)
            })?;
        let result: StoreResult<_> = async {
            // 锁住所有配置写入共同使用的行，版本检查与修改不能被其他事务穿插
            let current = sqlx::query_scalar::<_, i64>(
                "select config_revision from runtime_settings where id = 1 for update",
            )
            .fetch_one(&mut *transaction)
            .await
            .map_err(|source| postgres_unavailable("lock control plane revision", source))?;
            if u64::try_from(current).ok() != Some(replacement.expected_revision.get()) {
                return Err(StoreError::Conflict {
                    source: None,
                    entity: "runtime settings",
                    id: "1".to_owned(),
                    kind: crate::ConflictKind::StaleRevision,
                });
            }
            let before = super::admin_security_audit::safe_snapshot(
                &mut transaction,
                "runtime_settings",
                "1",
            )
            .await?;
            let revision =
                update_runtime_settings_in_transaction(&mut transaction, &replacement.settings)
                    .await?;
            let after = super::admin_security_audit::safe_snapshot(
                &mut transaction,
                "runtime_settings",
                "1",
            )
            .await?;
            replacement.audit.set_safe_diff(before, after);
            append_admin_audit_event_in_transaction(&mut transaction, replacement.audit, revision)
                .await?;
            load_control_plane_in_transaction(&mut transaction).await
        }
        .await;
        match result {
            Ok(snapshot) => {
                transaction.commit().await.map_err(|source| {
                    postgres_unavailable("commit control plane replacement", source)
                })?;
                Ok(snapshot)
            }
            Err(error) => {
                let error = match transaction.rollback().await {
                    Ok(()) => error,
                    Err(cleanup) => error.with_cleanup(cleanup),
                };
                Err(error)
            }
        }
    }

    async fn replace_admin_api_key(
        &self,
        admin_api_key: Option<String>,
        audit: AdminAuditEvent,
    ) -> StoreResult<Revision> {
        self.apply_targeted_mutation(ControlPlaneMutation::SetAdminApiKey(admin_api_key), audit)
            .await
    }

    async fn create_client_api_key(
        &self,
        key: NewClientApiKey,
        audit: AdminAuditEvent,
    ) -> StoreResult<Revision> {
        self.apply_targeted_mutation(ControlPlaneMutation::CreateClientApiKey(key), audit)
            .await
    }

    async fn update_client_api_key(
        &self,
        key: UpdateClientApiKeyDetails,
        audit: AdminAuditEvent,
    ) -> StoreResult<Revision> {
        self.apply_targeted_mutation(ControlPlaneMutation::UpdateClientApiKey(key), audit)
            .await
    }

    async fn set_client_api_key_enabled(
        &self,
        id: &str,
        enabled: bool,
        audit: AdminAuditEvent,
    ) -> StoreResult<Revision> {
        self.apply_targeted_mutation(
            ControlPlaneMutation::SetClientApiKeyEnabled {
                id: id.to_owned(),
                enabled,
            },
            audit,
        )
        .await
    }

    async fn delete_client_api_key(
        &self,
        id: &str,
        audit: AdminAuditEvent,
    ) -> StoreResult<Revision> {
        self.apply_targeted_mutation(
            ControlPlaneMutation::DeleteClientApiKey(id.to_owned()),
            audit,
        )
        .await
    }
}

enum ControlPlaneMutation {
    BatchUpdateClientKeys(BatchUpdateClientKeys, BatchClientKeyProfileMerger),
    CreateClientApiKey(NewClientApiKey),
    UpdateClientApiKey(UpdateClientApiKeyDetails),
    SetClientApiKeyEnabled { id: String, enabled: bool },
    DeleteClientApiKey(String),
    SetAdminApiKey(Option<String>),
}

impl PgControlPlaneRepository {
    pub(super) async fn batch_update_client_keys(
        &self,
        command: BatchUpdateClientKeys,
        merge_profiles: BatchClientKeyProfileMerger,
        audit: AdminAuditEvent,
    ) -> StoreResult<Revision> {
        self.apply_targeted_mutation(
            ControlPlaneMutation::BatchUpdateClientKeys(command, merge_profiles),
            audit,
        )
        .await
    }

    async fn apply_targeted_mutation(
        &self,
        mutation: ControlPlaneMutation,
        mut audit: AdminAuditEvent,
    ) -> StoreResult<Revision> {
        let mut transaction = self.pool.begin().await.map_err(|source| {
            postgres_unavailable("begin targeted control plane mutation", source)
        })?;
        let result: StoreResult<_> = async {
            let revision = bump_config_revision_in_transaction(&mut transaction).await?;
            let ids = match &mutation {
                ControlPlaneMutation::BatchUpdateClientKeys(command, _) => command
                    .ids
                    .iter()
                    .map(|id| id.as_str().to_owned())
                    .collect(),
                _ => vec![audit.entity_ref.clone()],
            };
            let before = super::admin_security_audit::safe_snapshots(
                &mut transaction,
                &audit.entity_kind,
                &ids,
            )
            .await?;
            match mutation {
                ControlPlaneMutation::BatchUpdateClientKeys(command, merge_profiles) => {
                    super::client_keys::batch_update_client_keys_in_transaction(
                        &mut transaction,
                        &command,
                        &merge_profiles,
                    )
                    .await?;
                }
                ControlPlaneMutation::CreateClientApiKey(key) => {
                    audit.changed_fields.push(if key.group_ids.is_empty() {
                        "routing_scope:all".to_owned()
                    } else {
                        "routing_scope:groups".to_owned()
                    });
                    insert_client_api_key_in_transaction(&mut transaction, &key).await?;
                }
                ControlPlaneMutation::UpdateClientApiKey(key) => {
                    let previously_restricted = sqlx::query_scalar::<_, bool>(
                        "select exists(
                           select 1 from client_api_key_groups where client_api_key_id = $1
                         )",
                    )
                    .bind(&key.id)
                    .fetch_one(&mut *transaction)
                    .await
                    .map_err(|source| {
                        postgres_unavailable("load client API key routing scope for audit", source)
                    })?;
                    if previously_restricted && key.group_ids.is_empty() {
                        audit
                            .changed_fields
                            .push("routing_scope:groups->all".to_owned());
                    } else if !previously_restricted && !key.group_ids.is_empty() {
                        audit
                            .changed_fields
                            .push("routing_scope:all->groups".to_owned());
                    }
                    update_client_api_key_in_transaction(&mut transaction, &key).await?;
                }
                ControlPlaneMutation::SetClientApiKeyEnabled { id, enabled } => {
                    set_client_api_key_enabled_in_transaction(&mut transaction, &id, enabled)
                        .await?;
                }
                ControlPlaneMutation::DeleteClientApiKey(id) => {
                    delete_client_api_key_in_transaction(&mut transaction, &id).await?;
                }
                ControlPlaneMutation::SetAdminApiKey(key) => {
                    update_admin_api_key_in_transaction(&mut transaction, key).await?;
                }
            }
            super::admin_security_audit::append_safe_audits(
                &mut transaction,
                audit,
                before,
                revision,
            )
            .await?;
            Ok(revision)
        }
        .await;
        match result {
            Ok(revision) => {
                transaction.commit().await.map_err(|source| {
                    postgres_unavailable("commit targeted control plane mutation", source)
                })?;
                Ok(revision)
            }
            Err(error) => {
                let error = match transaction.rollback().await {
                    Ok(()) => error,
                    Err(cleanup) => error.with_cleanup(cleanup),
                };
                Err(error)
            }
        }
    }
}

async fn load_control_plane_in_transaction(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
) -> StoreResult<ControlPlaneSnapshot> {
    let settings = load_runtime_settings_in_transaction(transaction).await?;
    Ok(ControlPlaneSnapshot { settings })
}
