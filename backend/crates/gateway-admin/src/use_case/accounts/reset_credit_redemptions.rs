//! 未确认幂等合同的手动消费先落盘，结果未知时禁止自动重发或改用另一张卡。

use super::*;

impl DefaultAccountsService {
    pub(super) async fn consume_tracked_reset_credit(
        &self,
        context: &MutationContext,
        command: ConsumeProviderResetCredit,
    ) -> Result<ProviderResetCreditResult, AdminError> {
        let id = command.account_id.as_str();
        let request_id = command.redeem_request_id.to_string();
        let credit_id = command
            .credit_id
            .as_deref()
            .ok_or_else(|| AdminError::invalid("请选择具体重置权益"))?;
        if let Some(previous) = self
            .accounts
            .reset_credit_redemption(id, Some(&request_id))
            .await
            .map_err(|error| map_store_error(error, "reset-credit redemption"))?
        {
            if previous.credit_id != credit_id {
                return Err(AdminError::invalid("兑换标识已用于其他重置权益"));
            }
            return match previous.outcome.as_deref() {
                Some("reset") => Ok(ProviderResetCreditResult {
                    code: "reset".to_owned(),
                    credit: None,
                }),
                None => Err(AdminError::new(
                    crate::model::AdminErrorKind::UpstreamResultUnknown,
                    "重置结果待核对，请先在官方用量页确认",
                )),
                _ => Err(AdminError::new(
                    crate::model::AdminErrorKind::Conflict,
                    "该兑换操作已结束，请刷新权益后重新选择",
                )),
            };
        }
        if !self
            .accounts
            .claim_reset_credit_redemption(id, &request_id, credit_id)
            .await
            .map_err(|error| map_store_error(error, "claim reset-credit redemption"))?
        {
            return Err(AdminError::new(
                crate::model::AdminErrorKind::Conflict,
                "已有重置操作待核对，请刷新权益后确认结果",
            ));
        }
        // 领取先于所有可能发送的代码，取消或进程退出也保留同一笔未决操作。
        let result = self
            .consume_reset_credit_upstream(context, command.clone())
            .await;
        let outcome = match &result {
            Ok(result) => Some(result.code.as_str()),
            Err(error) if error.kind() == crate::model::AdminErrorKind::UpstreamResultUnknown => {
                None
            }
            Err(_) => Some("rejected"),
        };
        if let Some(outcome) = outcome {
            self.accounts
                .finish_reset_credit_redemption(id, &request_id, outcome)
                .await
                .map_err(|error| map_store_error(error, "finish reset-credit redemption"))?;
        }
        if result.as_ref().is_ok_and(|result| result.code == "reset") {
            // 消费结果已保存，额度刷新失败不会把已完成的操作变回可重放请求。
            if let Err(error) = self.quota(&command.account_id, true).await {
                tracing::warn!(
                    account_id = id,
                    error_kind = error.kind().as_str(),
                    "reset-credit quota refresh failed"
                );
            }
        }
        result
    }

    pub(super) async fn resolve_manual_redemption(
        &self,
        command: ConsumeProviderResetCredit,
    ) -> Result<(), AdminError> {
        let lock = self.reset_credit_lock(&command.account_id).await;
        let _guard = lock.lock().await;
        let (_, provider) = self.provider_for_account(&command.account_id).await?;
        if !provider.reset_credit_requires_tracking() {
            return Err(AdminError::invalid("当前账号不需要手动核对"));
        }
        let request_id = command.redeem_request_id.to_string();
        let record = self
            .accounts
            .reset_credit_redemption(command.account_id.as_str(), Some(&request_id))
            .await
            .map_err(|error| map_store_error(error, "reset-credit redemption"))?
            .ok_or_else(|| AdminError::invalid("兑换操作不存在"))?;
        if record.outcome.as_deref() == Some("acknowledged") {
            return Ok(());
        }
        if record.outcome.is_some() {
            return Err(AdminError::invalid("兑换操作已有明确结果"));
        }
        // 人工核对仅解除本地锁定，既不发送消费请求，也不把未知结果补写为成功。
        self.accounts
            .finish_reset_credit_redemption(
                command.account_id.as_str(),
                &request_id,
                "acknowledged",
            )
            .await
            .map_err(|error| map_store_error(error, "resolve reset-credit redemption"))
    }
}
