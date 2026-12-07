//! Key 自助查询从统一会话或只读 Key 校验取得范围，复用现有观测和额度账本

use std::sync::Arc;

use async_trait::async_trait;

use crate::{
    AuthService, SystemService,
    model::{
        AdminError, AdminErrorKind,
        auth::SessionSubject,
        key_usage::{
            KeyUsageConfig, KeyUsageOverview, KeyUsageQuery, KeyUsageRecordKind, KeyUsageRecords,
            KeyUsageRecordsQuery,
        },
        observability::{Granularity, TimeRange, UsageFilter, UsageQuery, UsageRecordStatus},
        system::SystemVersion,
    },
    ports::store::{ClientKeyStore, ObservabilityStore, SettingsStore},
};
use gateway_core::{
    engine::{
        budget::ClientBudgetStatus,
        execution::{ClientAuthenticationError, ClientKeyVerifier},
    },
    policy::ClientApiKeyId,
};

use super::{
    map_store_error,
    observability::{health_timeline_at, health_timeline_range},
};

#[async_trait]
pub trait KeyUsageService: Send + Sync {
    /// 验证 Key 并只读查询当前额度，不记录 Key 使用或执行推理准入
    async fn budget(&self, plaintext: &str) -> Result<Option<ClientBudgetStatus>, AdminError>;

    /// 使用 Core 已认证的宿主身份查询额度，不接收调用者自报的 Key ID
    async fn budget_for_client(
        &self,
        id: &ClientApiKeyId,
    ) -> Result<Option<ClientBudgetStatus>, AdminError>;

    async fn version(&self, session_id: Option<&str>) -> Result<Option<SystemVersion>, AdminError>;

    async fn config(&self, session_id: Option<&str>) -> Result<Option<KeyUsageConfig>, AdminError>;

    async fn overview(
        &self,
        session_id: Option<&str>,
        query: KeyUsageQuery,
    ) -> Result<Option<KeyUsageOverview>, AdminError>;

    async fn record(
        &self,
        session_id: Option<&str>,
        request_id: &str,
        range: TimeRange,
    ) -> Result<Option<crate::model::observability::UsageListRecord>, AdminError>;

    async fn records(
        &self,
        session_id: Option<&str>,
        query: KeyUsageRecordsQuery,
    ) -> Result<Option<KeyUsageRecords>, AdminError>;
}

pub(crate) struct DefaultKeyUsageService {
    auth: Arc<dyn AuthService>,
    verifier: Arc<dyn ClientKeyVerifier>,
    keys: Arc<dyn ClientKeyStore>,
    observations: Arc<dyn ObservabilityStore>,
    system: Arc<dyn SystemService>,
    settings: Arc<dyn SettingsStore>,
}

impl DefaultKeyUsageService {
    pub(crate) fn new(
        auth: Arc<dyn AuthService>,
        verifier: Arc<dyn ClientKeyVerifier>,
        keys: Arc<dyn ClientKeyStore>,
        observations: Arc<dyn ObservabilityStore>,
        system: Arc<dyn SystemService>,
        settings: Arc<dyn SettingsStore>,
    ) -> Self {
        Self {
            auth,
            verifier,
            keys,
            observations,
            system,
            settings,
        }
    }

    async fn key_id(&self, session_id: Option<&str>) -> Result<Option<ClientApiKeyId>, AdminError> {
        match self
            .auth
            .session(session_id)
            .await?
            .map(|session| session.subject)
        {
            Some(SessionSubject::Key { client_key_id }) => Ok(Some(client_key_id)),
            Some(SessionSubject::Admin { .. }) => Err(AdminError::new(
                AdminErrorKind::Forbidden,
                "当前身份无权访问密钥用量接口",
            )),
            None => Ok(None),
        }
    }
}

fn usage_filter(id: &ClientApiKeyId, model: Option<String>) -> UsageFilter {
    UsageFilter {
        client_api_key_ref: Some(id.as_str().to_owned()),
        model_contains: model,
        ..UsageFilter::default()
    }
}

#[async_trait]
impl KeyUsageService for DefaultKeyUsageService {
    async fn budget(&self, plaintext: &str) -> Result<Option<ClientBudgetStatus>, AdminError> {
        let id = match self.verifier.verify_client_key(plaintext) {
            Ok(id) => id,
            Err(ClientAuthenticationError::InvalidKey) => return Ok(None),
            Err(ClientAuthenticationError::SnapshotUnavailable) => {
                return Err(AdminError::new(
                    AdminErrorKind::Unavailable,
                    "密钥验证暂时不可用",
                ));
            }
        };
        self.budget_for_client(&id).await
    }

    async fn budget_for_client(
        &self,
        id: &ClientApiKeyId,
    ) -> Result<Option<ClientBudgetStatus>, AdminError> {
        self.keys
            .get_client_key(id)
            .await
            .map(|key| key.filter(|key| key.enabled).map(|key| key.budget))
            .map_err(|error| map_store_error(error, "key usage budget"))
    }

    async fn version(&self, session_id: Option<&str>) -> Result<Option<SystemVersion>, AdminError> {
        if self.key_id(session_id).await?.is_none() {
            return Ok(None);
        }
        self.system.version().await.map(Some)
    }

    async fn config(&self, session_id: Option<&str>) -> Result<Option<KeyUsageConfig>, AdminError> {
        let Some(id) = self.key_id(session_id).await? else {
            return Ok(None);
        };
        // 明文只按服务端会话绑定的 Key 读取，禁用或删除后不再提供配置
        let secret = self
            .keys
            .reveal_client_key(&id)
            .await
            .map_err(|error| map_store_error(error, "key usage config"))?
            .filter(|secret| secret.record.enabled);
        let Some(secret) = secret else {
            return Ok(None);
        };
        let settings = self
            .settings
            .load_runtime_settings()
            .await
            .map_err(|error| map_store_error(error, "key usage public entry"))?;
        Ok(Some(KeyUsageConfig {
            secret,
            claude_public_url: settings.values.claude_public_url,
        }))
    }

    async fn overview(
        &self,
        session_id: Option<&str>,
        query: KeyUsageQuery,
    ) -> Result<Option<KeyUsageOverview>, AdminError> {
        let Some(id) = self.key_id(session_id).await? else {
            return Ok(None);
        };
        let Some(key) = self
            .keys
            .get_client_key(&id)
            .await
            .map_err(|error| map_store_error(error, "key usage profile"))?
            .filter(|key| key.enabled)
        else {
            return Ok(None);
        };
        let filter = usage_filter(&id, query.model);
        let now = query.range.end;
        // 请求趋势按页头范围聚合；健康条独立保持 15 分钟粒度和最近 24 小时窗口。
        let health_range = health_timeline_range(now)?;
        let (observation, health_points) = futures::try_join!(
            self.observations.key_usage_observation(
                query.range,
                filter,
                Granularity::for_insights(query.range),
            ),
            self.observations.usage_metric_observation(
                health_range,
                usage_filter(&id, None),
                Granularity::FifteenMinutes,
                crate::model::observability::UsageInsightMetric::Health,
            ),
        )
        .map_err(|error| map_store_error(error, "key usage overview"))?;
        Ok(Some(KeyUsageOverview {
            key,
            overview: observation.overview,
            trend: observation.trend,
            health_timeline: health_timeline_at(&health_points.trend, now)?,
        }))
    }

    async fn record(
        &self,
        session_id: Option<&str>,
        request_id: &str,
        range: TimeRange,
    ) -> Result<Option<crate::model::observability::UsageListRecord>, AdminError> {
        let Some(id) = self.key_id(session_id).await? else {
            return Ok(None);
        };
        if request_id.is_empty()
            || request_id.len() > 256
            || request_id.chars().any(char::is_control)
        {
            return Err(AdminError::invalid("key_usage.invalid_request_id"));
        }
        let mut filter = usage_filter(&id, None);
        filter.request_id = Some(request_id.to_owned());
        // 在 SQL 查询里同时限定会话 Key 与请求 ID，不先读取管理员详情再在前端隐藏字段。
        let page = self
            .observations
            .list_usage_records(UsageQuery {
                sort: Default::default(),
                status: UsageRecordStatus::All,
                range,
                filter,
                current_page: 1,
                page_size: crate::model::observability::ObservabilityPageSize::new(1)
                    .expect("one record"),
            })
            .await
            .map_err(|error| map_store_error(error, "key usage record"))?;
        page.items
            .into_iter()
            .next()
            .map(Some)
            .ok_or_else(|| AdminError::not_found("key_usage.record_not_found"))
    }

    async fn records(
        &self,
        session_id: Option<&str>,
        query: KeyUsageRecordsQuery,
    ) -> Result<Option<KeyUsageRecords>, AdminError> {
        let Some(id) = self.key_id(session_id).await? else {
            return Ok(None);
        };
        let result = self
            .observations
            .list_usage_records(UsageQuery {
                sort: Default::default(),
                status: match query.kind {
                    KeyUsageRecordKind::Success => UsageRecordStatus::Success,
                    KeyUsageRecordKind::Error => UsageRecordStatus::Error(None),
                    KeyUsageRecordKind::All => UsageRecordStatus::All,
                },
                range: query.usage.range,
                filter: usage_filter(&id, query.usage.model),
                current_page: query.current_page,
                page_size: query.page_size,
            })
            .await
            .map_err(|error| map_store_error(error, "key usage records"))?;
        Ok(Some(result))
    }
}
