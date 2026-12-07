//! OAuth 重置权益库存与实验性手动消费，未确认幂等合同前由管理端持久防重放。

use chrono::{DateTime, Utc};
use gateway_admin::{
    model::provider_credentials::{
        ConsumeProviderResetCredit, ProviderResetCredit, ProviderResetCreditResult,
        ProviderResetCredits,
    },
    ports::provider::{ProviderAdminError, ProviderAdminErrorKind},
};
use gateway_core::account::{CredentialState, ProviderAccountId};
use serde_json::Value;
use std::time::{Duration, SystemTime};

use crate::{API, OAUTH_BETA, credential::Credentials};

fn unavailable() -> ProviderAdminError {
    ProviderAdminError::new(ProviderAdminErrorKind::Unavailable)
}

pub(crate) async fn read(
    credentials: &Credentials,
    account_id: &ProviderAccountId,
) -> Result<ProviderResetCredits, ProviderAdminError> {
    credentials
        .veil
        .control(gateway_veil::ControlPurpose::Quota)
        .map_err(|_| unavailable())?;
    let (loaded, tokens) = credentials
        .load(account_id)
        .await
        .map_err(super::admin::admin_error)?;
    if loaded.account.credential_state() != CredentialState::Ready {
        return Err(ProviderAdminError::new(ProviderAdminErrorKind::Invalid)
            .with_public_message("账号凭据不可用，请重新授权或更新凭据后重试"));
    }
    if tokens
        .expiry()
        .is_some_and(|expiry| expiry <= SystemTime::now())
    {
        return Err(ProviderAdminError::new(
            ProviderAdminErrorKind::CredentialRefreshRequired,
        ));
    }
    // ?cedar_ember=1 保留普通 usage 的 spend 数据；不添加会清空 extra_usage 的 skip_spend。
    // 使用现有控制面客户端身份，不通过替换 UA 或更换凭据来伪造权益资格。
    let request = credentials
        .transport
        .client(loaded.account.outbound_proxy())
        .map_err(super::admin::admin_error)?
        .get(format!("{API}/api/oauth/usage?cedar_ember=1"))
        .headers(credentials.control_headers())
        .bearer_auth(&tokens.access_token)
        .header("anthropic-beta", OAUTH_BETA)
        .timeout(Duration::from_secs(5));
    let response = credentials
        .transport
        .send(
            request,
            crate::transport::Purpose::Control(gateway_veil::ControlPurpose::Quota),
        )
        .await
        .map_err(|_| unavailable())?;
    if response.status().as_u16() == 401 {
        return Err(ProviderAdminError::new(
            ProviderAdminErrorKind::CredentialRefreshRequired,
        ));
    }
    let raw = crate::credential::read_json(response)
        .await
        .map_err(super::admin::admin_error)?;
    let credits = parse_inventory(&raw, Utc::now())?;
    // 查询期间的重新授权或换绑不能把旧身份的库存返回给新凭据。
    let (current, _) = credentials
        .load(account_id)
        .await
        .map_err(super::admin::admin_error)?;
    if current.account.revision() != loaded.account.revision() {
        return Err(ProviderAdminError::new(ProviderAdminErrorKind::Conflict));
    }
    Ok(credits)
}

fn date(value: &Value) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value.as_str()?)
        .ok()
        .map(|date| date.with_timezone(&Utc))
}

fn ambiguous() -> ProviderAdminError {
    ProviderAdminError::new(ProviderAdminErrorKind::Ambiguous)
        .with_public_message("重置结果未知，请在 Claude 官方用量页核对后解除本地锁定")
}

pub(crate) async fn consume(
    credentials: &Credentials,
    command: ConsumeProviderResetCredit,
) -> Result<ProviderResetCreditResult, ProviderAdminError> {
    let credit_id = command
        .credit_id
        .as_deref()
        .ok_or_else(|| ProviderAdminError::new(ProviderAdminErrorKind::Invalid))?;
    // 必须重新读取原生权益，库存数量不能代替 usable_now、有效期与暂停状态。
    let inventory = read(credentials, &command.account_id).await?;
    let credit = inventory
        .credits
        .iter()
        .find(|credit| credit.id == credit_id)
        .filter(|credit| {
            credit.status.as_deref() == Some("available")
                && credit.usable_now == Some(true)
                && !credit.clears.is_empty()
                && credit.expires_at.is_some_and(|end| end > Utc::now())
        })
        .ok_or_else(|| {
            ProviderAdminError::new(ProviderAdminErrorKind::Invalid)
                .with_public_message("所选重置权益当前不可使用，请刷新库存")
        })?;
    let (loaded, tokens) = credentials
        .load(&command.account_id)
        .await
        .map_err(super::admin::admin_error)?;
    let profile = credentials
        .profile(&tokens, loaded.account.outbound_proxy())
        .await
        .map_err(|error| match error {
            crate::credential::CredentialError::AccessUnauthorized => {
                ProviderAdminError::new(ProviderAdminErrorKind::CredentialRefreshRequired)
            }
            error => super::admin::admin_error(error),
        })?;
    if profile.id() != command.account_id
        || loaded.account.upstream_user_id() != Some(profile.user.as_str())
        || loaded.account.upstream_account_id() != Some(profile.organization.as_str())
    {
        return Err(ProviderAdminError::new(ProviderAdminErrorKind::Invalid));
    }
    let (current, _) = credentials
        .load(&command.account_id)
        .await
        .map_err(super::admin::admin_error)?;
    if current.account.revision() != loaded.account.revision() {
        return Err(ProviderAdminError::new(ProviderAdminErrorKind::Conflict));
    }
    // 参数来自社区消费流程，部署后仍须真实验证；request_id 只作关联，不能据此自动重发。
    let request = credentials.transport.client(loaded.account.outbound_proxy()).map_err(super::admin::admin_error)?
        .post(format!("{API}/api/organizations/{}/reset_rate_limits", profile.organization))
        .headers(credentials.control_headers()).bearer_auth(&tokens.access_token)
        .header("anthropic-beta", OAUTH_BETA)
        .json(&serde_json::json!({"program":"cedar_ember","grant_id":credit.id,"request_id":command.redeem_request_id.to_string()}))
        .timeout(Duration::from_secs(10));
    let response = credentials
        .transport
        .send(
            request,
            crate::transport::Purpose::Control(gateway_veil::ControlPurpose::Quota),
        )
        .await
        .map_err(|error| {
            if error.ambiguous() {
                ambiguous()
            } else {
                unavailable()
            }
        })?;
    let status = response.status();
    if status.as_u16() == 401 {
        return Err(ProviderAdminError::new(
            ProviderAdminErrorKind::CredentialRefreshRequired,
        ));
    }
    if status.is_client_error() && status.as_u16() != 408 {
        return Err(ProviderAdminError::new(ProviderAdminErrorKind::Invalid)
            .with_public_message("Claude 拒绝重置请求，请核对权益资格、OAuth 权限与客户端限制"));
    }
    if !status.is_success() {
        return Err(ambiguous());
    }
    let raw = crate::credential::read_json(response)
        .await
        .map_err(|_| ambiguous())?;
    // HTTP 2xx 不代表消费成功，未知结果保留未决状态，不按库存变化补造成功。
    if raw["result"].as_str() != Some("reset") {
        return Err(ambiguous());
    }
    let (current, _) = credentials
        .load(&command.account_id)
        .await
        .map_err(|_| ambiguous())?;
    if current.account.revision() != loaded.account.revision() {
        return Err(ambiguous());
    }
    Ok(ProviderResetCreditResult {
        code: "reset".to_owned(),
        credit: None,
    })
}

fn parse_inventory(
    raw: &Value,
    now: DateTime<Utc>,
) -> Result<ProviderResetCredits, ProviderAdminError> {
    let inventory = &raw["cedar_ember"];
    match inventory["eligible"].as_bool() {
        Some(true) => {}
        Some(false) => {
            return Err(unavailable().with_public_message("上游未开放该账号或客户端的重置权益查询"));
        }
        None => {
            return Err(
                unavailable().with_public_message("上游未返回重置权益库存，无法确认可用数量")
            );
        }
    }
    let grants = inventory["grants"].as_array().ok_or_else(unavailable)?;
    let mut available_count = 0_u64;
    let mut credits = Vec::with_capacity(grants.len());
    for grant in grants {
        let id = grant["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or_else(unavailable)?;
        let remaining = grant["resets_left"].as_u64().ok_or_else(unavailable)?;
        let paused = grant["paused"].as_bool().ok_or_else(unavailable)?;
        let starts_at = date(&grant["starts_at"]).ok_or_else(unavailable)?;
        let expires_at = date(&grant["ends_at"]).ok_or_else(unavailable)?;
        let scopes = grant["clears"]
            .as_array()
            .ok_or_else(unavailable)?
            .iter()
            .map(|scope| scope.as_str().ok_or_else(unavailable))
            .collect::<Result<Vec<_>, _>>()?;
        let status = if expires_at <= now {
            "expired"
        } else if remaining == 0 {
            "depleted"
        } else if starts_at > now {
            "scheduled"
        } else if paused {
            "paused"
        } else {
            // 库存数量和此刻是否允许消费是不同概念；usable_now 不能抹掉仍持有的权益。
            available_count = available_count
                .checked_add(remaining)
                .ok_or_else(unavailable)?;
            "available"
        };
        credits.push(ProviderResetCredit {
            id: id.to_owned(),
            status: Some(status.to_owned()),
            title: grant["label"].as_str().map(str::to_owned),
            expires_at: Some(expires_at),
            reset_type: Some(scopes.join(", ")),
            remaining: Some(remaining),
            usable_now: grant["usable_now"].as_bool(),
            clears: scopes.into_iter().map(str::to_owned).collect(),
        });
    }
    Ok(ProviderResetCredits {
        available_count,
        credits,
    })
}

#[cfg(test)]
mod tests;
