//! 手动重置的持久防重放记录，唯一索引同时保护重启和并发请求。

use super::*;
use gateway_admin::model::provider_credentials::ResetCreditRedemption;

impl PgAdminAccountStore {
    pub(super) async fn read_reset_credit_redemption(
        &self,
        account_id: &str,
        request_id: Option<&str>,
    ) -> AdminStoreResult<Option<ResetCreditRedemption>> {
        let row = sqlx::query("select request_id::text, credit_id, outcome from account_reset_credit_redemptions where account_id = $1 and (($2::text is null and outcome is null) or request_id = $2::text::uuid)")
            .bind(account_id).bind(request_id).fetch_optional(&self.pool).await
            .map_err(|source| admin_store_error("reset-credit redemption", postgres_unavailable("read redemption", source)))?;
        row.map(|row| {
            Ok(ResetCreditRedemption {
                request_id: row.try_get("request_id").map_err(redemption_error)?,
                credit_id: row.try_get("credit_id").map_err(redemption_error)?,
                outcome: row.try_get("outcome").map_err(redemption_error)?,
            })
        })
        .transpose()
    }

    pub(super) async fn insert_reset_credit_redemption(
        &self,
        account_id: &str,
        request_id: &str,
        credit_id: &str,
    ) -> AdminStoreResult<bool> {
        Ok(sqlx::query("insert into account_reset_credit_redemptions (account_id, request_id, credit_id) values ($1, $2::text::uuid, $3) on conflict do nothing")
            .bind(account_id).bind(request_id).bind(credit_id).execute(&self.pool).await
            .map_err(redemption_error)?.rows_affected() == 1)
    }

    pub(super) async fn complete_reset_credit_redemption(
        &self,
        account_id: &str,
        request_id: &str,
        outcome: &str,
    ) -> AdminStoreResult<()> {
        let saved = sqlx::query("update account_reset_credit_redemptions set outcome = $3 where account_id = $1 and request_id = $2::text::uuid and outcome is null")
            .bind(account_id).bind(request_id).bind(outcome).execute(&self.pool).await.map_err(redemption_error)?;
        if saved.rows_affected() != 1 {
            return Err(AdminStoreError::new(
                AdminStoreErrorKind::Conflict,
                "reset-credit redemption",
                "redemption changed",
            ));
        }
        Ok(())
    }
}

fn redemption_error(source: sqlx::Error) -> AdminStoreError {
    admin_store_error(
        "reset-credit redemption",
        postgres_unavailable("persist redemption", source),
    )
}
