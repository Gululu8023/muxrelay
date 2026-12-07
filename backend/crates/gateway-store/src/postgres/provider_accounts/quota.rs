//! 额度快照的轻量版本读取与连接校验，不解释额度正文

use super::*;
use gateway_core::account::QuotaObservationVersion;

pub(super) async fn versions(
    repository: &PgProviderAccountRepository,
    accounts: &[CoreProviderAccountId],
) -> Result<Vec<QuotaObservationVersion>, CoreStoreError> {
    let ids = accounts
        .iter()
        .map(CoreProviderAccountId::as_str)
        .collect::<Vec<_>>();
    let rows = sqlx::query("select id, credential_revision, quota_observed_at from provider_accounts where id = any($1) and quota_observed_at is not null")
        .bind(ids).fetch_all(&repository.pool).await.map_err(database_error)?;
    rows.iter()
        .filter_map(|row| super::quota_version_from_row(row).transpose())
        .collect::<crate::StoreResult<Vec<_>>>()
        .map_err(crate::core_store_error)
}

pub(super) async fn write(
    repository: &PgProviderAccountRepository,
    observation: QuotaObservation,
) -> Result<QuotaWriteOutcome, CoreStoreError> {
    let quota = JsonObject::try_from_value(
        "provider_quota_json",
        serde_json::Value::Object(observation.quota.clone().into_inner()),
        QUOTA_MAX_BYTES,
    )
    .map_err(crate::core_store_error)?;
    let revision =
        Revision::new(observation.expected_revision.get()).map_err(crate::core_store_error)?;
    // 原生额度仅按凭据版本和阈值版本落库，迟到观测不能覆盖新凭据。
    let updated = super::repository::write_quota(
        &repository.pool,
        observation.account_id.as_str(),
        revision,
        &observation,
        quota,
    )
    .await
    .map_err(crate::core_store_error)?;
    Ok(if updated {
        QuotaWriteOutcome::Updated
    } else {
        QuotaWriteOutcome::Conflict
    })
}

fn database_error(error: sqlx::Error) -> CoreStoreError {
    CoreStoreError::caused_by(CoreStoreErrorKind::Unavailable, error)
}
