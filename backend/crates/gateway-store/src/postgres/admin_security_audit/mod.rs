//! `admin_users` 与 `admin_audit_events` 的唯一 PostgreSQL owner

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use gateway_admin::model::MutationContext;
use sqlx::{PgPool, Postgres, Transaction};

use crate::{Revision, StoreError, StoreResult, postgres_unavailable, require_nonempty};

mod queries;
mod safe;
pub(crate) use safe::{append_safe_audits, safe_snapshot, safe_snapshots};

const ENTITY: &str = "admin audit event";

/// 写入审计事件；entity_label 在同一事务内取对象当时的展示名称作为快照（账号名称为空时用邮箱）。
/// 账号在删除前写入审计；已删除的其他对象取修改前安全快照里的名称，取不到时保持未知。
const INSERT_EVENT: &str = "insert into admin_audit_events (
   id, actor_kind, actor_admin_user_id, actor_ref, admin_request_id,
   action, entity_kind, entity_ref, config_revision, changed_fields, created_at, result, source_ip, before_values, after_values, client_ip, ip_source, attempted_username, entity_label
 ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13::inet, $14, $15, $16::inet, $17, $18,
   left(nullif(btrim(coalesce(
     case $7::text
       when 'provider_account' then (select coalesce(nullif(btrim(name), ''), email) from provider_accounts where id = $8::text)
       when 'client_api_key' then (select name from client_api_keys where id = $8::text)
       when 'account_group' then (select name from account_groups where id = $8::text)
       when 'outbound_proxy' then (select name from outbound_proxies where id = $8::text)
     end,
     $14::jsonb ->> 'name'
   )), ''), 256))";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminAuditActorKind {
    AdminSession,
    AdminApiKey,
    System,
    Anonymous,
}

impl AdminAuditActorKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AdminSession => "admin_session",
            Self::AdminApiKey => "admin_api_key",
            Self::System => "system",
            Self::Anonymous => "anonymous",
        }
    }
}

impl From<gateway_admin::model::auth::AuditActorKind> for AdminAuditActorKind {
    fn from(value: gateway_admin::model::auth::AuditActorKind) -> Self {
        use gateway_admin::model::auth::AuditActorKind;
        match value {
            AuditActorKind::AdminSession => Self::AdminSession,
            AuditActorKind::AdminApiKey => Self::AdminApiKey,
            AuditActorKind::System => Self::System,
            AuditActorKind::Anonymous => Self::Anonymous,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminAuditEvent {
    pub result: gateway_admin::model::audit::AuditResult,
    pub source_ip: Option<std::net::IpAddr>,
    pub client_ip: Option<std::net::IpAddr>,
    pub ip_source: Option<String>,
    pub attempted_username: Option<String>,
    pub before_values: serde_json::Map<String, serde_json::Value>,
    pub after_values: serde_json::Map<String, serde_json::Value>,
    pub id: String,
    pub actor_kind: AdminAuditActorKind,
    pub actor_admin_user_id: Option<String>,
    pub actor_ref: String,
    pub admin_request_id: Option<String>,
    pub action: String,
    pub entity_kind: String,
    pub entity_ref: String,
    pub config_revision: Option<i64>,
    pub changed_fields: Vec<String>,
    pub created_at: DateTime<Utc>,
}

impl AdminAuditEvent {
    pub fn validate(&self) -> StoreResult<()> {
        self.validate_safe_diff()?;
        require_nonempty(ENTITY, "id", &self.id)?;
        require_nonempty(ENTITY, "actor_ref", &self.actor_ref)?;
        require_nonempty(ENTITY, "action", &self.action)?;
        require_nonempty(ENTITY, "entity_kind", &self.entity_kind)?;
        require_nonempty(ENTITY, "entity_ref", &self.entity_ref)?;
        if self.config_revision.is_some_and(|revision| revision <= 0) {
            return Err(invalid("config_revision must be positive"));
        }
        if self.changed_fields.len() > 64
            || self
                .changed_fields
                .iter()
                .any(|field| field.trim().is_empty())
        {
            return Err(invalid(
                "changed_fields must contain at most 64 non-empty names",
            ));
        }
        Ok(())
    }
}

pub(crate) fn mutation_audit(
    context: &MutationContext,
    operation: gateway_admin::model::audit::MutationAuditOperation,
    entity_ref: &str,
    changed_fields: Vec<String>,
) -> AdminAuditEvent {
    let event = gateway_admin::model::audit::MutationAuditIntent {
        operation,
        entity_ref,
    }
    .event(context, changed_fields);
    AdminAuditEvent {
        result: event.result,
        source_ip: event.source_ip,
        client_ip: event.client_ip,
        ip_source: event.ip_source,
        attempted_username: event.attempted_username,
        before_values: Default::default(),
        after_values: Default::default(),
        id: event.id,
        actor_kind: event.actor_kind.into(),
        actor_admin_user_id: event.actor_admin_user_id,
        actor_ref: event.actor_ref,
        admin_request_id: event.request_id,
        action: event.action,
        entity_kind: event.entity_kind,
        entity_ref: event.entity_ref,
        config_revision: None,
        changed_fields: event.changed_fields,
        created_at: event.occurred_at,
    }
}

#[async_trait]
pub trait AdminSecurityAuditRepository: Send + Sync {
    async fn password_hash(&self, admin_user_id: &str) -> StoreResult<Option<String>>;

    async fn change_password(
        &self,
        admin_user_id: &str,
        expected_hash: &str,
        password_hash: &str,
        audit: AdminAuditEvent,
    ) -> StoreResult<bool>;

    async fn create_password_hash_if_absent(
        &self,
        admin_user_id: &str,
        password_hash: &str,
    ) -> StoreResult<bool>;

    async fn append_admin_audit_event(&self, event: AdminAuditEvent) -> StoreResult<()>;
}

type CachedEntityKinds = (std::time::Instant, Vec<String>);

#[derive(Clone)]
pub struct PgAdminSecurityAuditRepository {
    pool: PgPool,
    entity_kinds: std::sync::Arc<tokio::sync::Mutex<Option<CachedEntityKinds>>>,
}

impl PgAdminSecurityAuditRepository {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            entity_kinds: Default::default(),
        }
    }
}

#[async_trait]
impl AdminSecurityAuditRepository for PgAdminSecurityAuditRepository {
    async fn password_hash(&self, admin_user_id: &str) -> StoreResult<Option<String>> {
        require_nonempty("admin user", "id", admin_user_id)?;
        sqlx::query_scalar("select password_hash from admin_users where id = $1")
            .bind(admin_user_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|source| postgres_unavailable("read admin password hash", source))
    }

    async fn change_password(
        &self,
        admin_user_id: &str,
        expected_hash: &str,
        password_hash: &str,
        audit: AdminAuditEvent,
    ) -> StoreResult<bool> {
        require_nonempty("admin user", "id", admin_user_id)?;
        require_nonempty("admin user", "password_hash", password_hash)?;
        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(|source| postgres_unavailable("begin password change", source))?;
        let changed = sqlx::query(
            "update admin_users set password_hash = $3, updated_at = now()
             where id = $1 and password_hash = $2",
        )
        .bind(admin_user_id)
        .bind(expected_hash)
        .bind(password_hash)
        .execute(&mut *transaction)
        .await
        .map_err(|source| postgres_unavailable("change admin password", source))?
        .rows_affected()
            == 1;
        if !changed {
            return Ok(false);
        }
        append_admin_audit_event_in_transaction(&mut transaction, audit, None).await?;
        transaction
            .commit()
            .await
            .map_err(|source| postgres_unavailable("commit password change", source))?;
        Ok(true)
    }

    async fn create_password_hash_if_absent(
        &self,
        admin_user_id: &str,
        password_hash: &str,
    ) -> StoreResult<bool> {
        require_nonempty("admin user", "id", admin_user_id)?;
        require_nonempty("admin user", "password_hash", password_hash)?;
        let result = sqlx::query(
            "insert into admin_users (id, password_hash, created_at, updated_at)
             values ($1, $2, now(), now())
             on conflict (id) do nothing",
        )
        .bind(admin_user_id)
        .bind(password_hash)
        .execute(&self.pool)
        .await
        .map_err(|source| postgres_unavailable("create admin password hash", source))?;
        Ok(result.rows_affected() == 1)
    }

    async fn append_admin_audit_event(&self, event: AdminAuditEvent) -> StoreResult<()> {
        event.validate()?;
        sqlx::query(INSERT_EVENT)
            .bind(event.id)
            .bind(event.actor_kind.as_str())
            .bind(event.actor_admin_user_id)
            .bind(event.actor_ref)
            .bind(event.admin_request_id)
            .bind(event.action)
            .bind(event.entity_kind)
            .bind(event.entity_ref)
            .bind(event.config_revision)
            .bind(event.changed_fields)
            .bind(event.created_at)
            .bind(event.result.as_str())
            .bind(event.source_ip.map(|ip| ip.to_string()))
            .bind(sqlx::types::Json(event.before_values))
            .bind(sqlx::types::Json(event.after_values))
            .bind(event.client_ip.map(|ip| ip.to_string()))
            .bind(event.ip_source)
            .bind(event.attempted_username)
            .execute(&self.pool)
            .await
            .map_err(|source| postgres_unavailable("append admin audit event", source))?;
        Ok(())
    }
}

pub(crate) async fn append_admin_audit_event_in_transaction(
    transaction: &mut Transaction<'_, Postgres>,
    mut event: AdminAuditEvent,
    revision: impl Into<Option<Revision>>,
) -> StoreResult<()> {
    event.config_revision = revision
        .into()
        .map(|revision| {
            i64::try_from(revision.get()).map_err(|source| {
                invalid("config revision exceeds PostgreSQL bigint").with_source(source)
            })
        })
        .transpose()?;
    event.validate()?;
    sqlx::query(INSERT_EVENT)
        .bind(event.id)
        .bind(event.actor_kind.as_str())
        .bind(event.actor_admin_user_id)
        .bind(event.actor_ref)
        .bind(event.admin_request_id)
        .bind(event.action)
        .bind(event.entity_kind)
        .bind(event.entity_ref)
        .bind(event.config_revision)
        .bind(event.changed_fields)
        .bind(event.created_at)
        .bind(event.result.as_str())
        .bind(event.source_ip.map(|ip| ip.to_string()))
        .bind(sqlx::types::Json(event.before_values))
        .bind(sqlx::types::Json(event.after_values))
        .bind(event.client_ip.map(|ip| ip.to_string()))
        .bind(event.ip_source)
        .bind(event.attempted_username)
        .execute(&mut **transaction)
        .await
        .map_err(|source| {
            postgres_unavailable("append admin audit event in transaction", source)
        })?;
    Ok(())
}

fn invalid(message: &str) -> StoreError {
    StoreError::InvalidData {
        source: None,
        entity: ENTITY,
        message: message.to_owned(),
    }
}
