//! 全局模型定价的管理合同

use gateway_core::metering::{ModelPriceOverride, PricingOverrides};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PricingCatalog {
    pub config_revision: u64,
    pub defaults: PricingOverrides,
    pub overrides: PricingOverrides,
    pub synced: PricingOverrides,
    pub synced_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// 只读合并目录；内置价在进程内固定，持久化价格由全局配置版本标识。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PricingDirectory {
    pub catalog: PricingCatalog,
    pub source_prices: PricingOverrides,
    pub prices: PricingOverrides,
    pub cache_write_prices: BTreeMap<String, BTreeMap<String, CacheWritePrices>>,
}

impl From<PricingCatalog> for PricingDirectory {
    fn from(catalog: PricingCatalog) -> Self {
        let source_prices =
            gateway_core::metering::merge_pricing(catalog.defaults.clone(), &catalog.synced);
        let prices =
            gateway_core::metering::merge_pricing(source_prices.clone(), &catalog.overrides);
        Self {
            catalog,
            source_prices,
            prices,
            cache_write_prices: BTreeMap::new(),
        }
    }
}

/// 当前标准档实际使用的写入单价，未乘业务倍率；TTL 与统一价互斥。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheWritePrices {
    pub unified: Option<String>,
    pub five_minutes: Option<String>,
    pub one_hour: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoredPricing {
    pub config_revision: u64,
    pub overrides: PricingOverrides,
    pub synced: PricingOverrides,
    pub synced_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PricingSyncPreview {
    pub prices: PricingOverrides,
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[derive(serde::Serialize)]
pub struct SyncPricing {
    pub config_revision: u64,
    pub preview: PricingSyncPreview,
    pub models: BTreeMap<String, BTreeSet<String>>,
}

pub type PricingSyncChanges = BTreeMap<String, BTreeMap<String, Option<ModelPriceOverride>>>;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PricingChange {
    Replace(ModelPriceOverride),
    Multiplier(u32),
    Reset,
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct UpdatePricing {
    pub config_revision: u64,
    pub provider: String,
    pub models: Vec<String>,
    pub change: PricingChange,
}

pub type ProviderPricingCatalog = BTreeMap<String, ModelPriceOverride>;
