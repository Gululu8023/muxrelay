//! Claude 后台预热使用真实执行链，固定目标账号并保留正常准入与 Veil 边界。

use super::*;

impl DefaultAccountsService {
    pub(super) async fn warmup_claude(&self, model: &str) -> Result<(), AdminError> {
        let kind = ProviderKind::new("anthropic").expect("valid provider");
        let provider = self
            .providers
            .require(&kind)
            .map_err(|error| map_provider_error(error, "Claude warmup provider"))?;
        let model = UpstreamModelId::new(model).map_err(|_| AdminError::invalid("预热模型无效"))?;
        let accounts = self
            .accounts
            .load_quota_query_accounts(Some(&kind))
            .await
            .map_err(|error| map_store_error(error, "Claude warmup accounts"))?;
        let mut warmed_up = 0_u32;
        let mut skipped = 0_u32;
        let mut failed = 0_u32;
        for account in accounts {
            if !account.enabled
                || account.credential_state != crate::model::accounts::CredentialState::Ready
                || account.quota.is_exhausted()
                || !account.model_access.allows(model.as_str())
            {
                skipped += 1;
                continue;
            }
            let id = ProviderAccountId::new(account.id.clone())
                .map_err(|_| AdminError::internal("账号 ID 无效"))?;
            let quota = match provider
                .quota(ProviderQuotaRequest {
                    account_id: id.clone(),
                    refresh: true,
                    rolling_usage: None,
                })
                .await
            {
                Ok(quota) => quota,
                Err(_) => {
                    failed += 1;
                    continue;
                }
            };
            let now = Utc::now();
            // 查询失败不能用过期观测驱动会产生用量的后台请求，缺少周窗口时保持未知。
            if quota
                .observed_at
                .is_none_or(|observed| observed < now - Duration::seconds(30))
            {
                failed += 1;
                continue;
            }
            if !quota.paused_windows.is_empty()
                || quota.windows.iter().any(|window| {
                    window.limit_id.as_deref() == Some("account")
                        && ((window.limit_reached
                            && window.reset_at.is_none_or(|reset| reset > now))
                            || (window.key == "five_hour"
                                && window.used_percent.is_some_and(|used| used > 0.0)
                                && window
                                    .reset_at
                                    .is_some_and(|reset| reset > now + Duration::minutes(30))))
                })
            {
                skipped += 1;
                continue;
            }
            // 只发一次有输出上限的正常生成，不借用连接诊断绕过额度、冷却或模型资格。
            let operation = provider
                .connection_test_operation(&model, CONNECTION_TEST_INPUT)
                .await
                .map_err(|error| map_provider_error(error, "Claude warmup operation"))?;
            match self
                .probe
                .probe(
                    AccountProbeRequest {
                        target: AccountProbeTarget::Warmup(id),
                        provider_kind: kind.clone(),
                        upstream_model: model.clone(),
                        operation,
                    },
                    None,
                )
                .await
            {
                Ok(_) => warmed_up += 1,
                Err(_) => failed += 1,
            }
        }
        tracing::info!(warmed_up, skipped, failed, model = %model, "Claude account warmup cycle completed");
        Ok(())
    }
}
