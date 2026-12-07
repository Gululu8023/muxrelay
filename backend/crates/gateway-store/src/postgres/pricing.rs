//! 价格覆盖与请求费用明细的持久化

use gateway_admin::model::pricing::{PricingChange, PricingSyncChanges, UpdatePricing};
use gateway_core::{
    metering::{ModelPriceOverride, PricingOverrides},
    routing::ProviderKind,
};
use sqlx::types::Json;

use super::{
    AdminAuditEvent, PgControlPlaneRepository, append_admin_audit_event_in_transaction,
    bump_config_revision_in_transaction,
};
use crate::{Revision, StoreError, StoreResult, postgres_unavailable};

pub(crate) fn encode_billing_snapshot(
    b: &gateway_core::metering::CalculatedCostBreakdown,
) -> serde_json::Value {
    serde_json::json!({
        "version": 1,
        "longContextBillingApplied": b.long_context_billing_applied(),
        "image": b.image().map(|image| serde_json::json!({
            "inputTokens": image.input_tokens, "cachedTokens": image.cached_input_tokens,
            "input": image.input_amount.amount().canonical(),
            "cacheRead": image.cache_read_amount.amount().canonical(),
            "inputPrice": image.input_price_per_million.amount().canonical(),
            "cacheReadPrice": image.cache_read_price_per_million.amount().canonical(),
        })),
        "input": b.input_amount().amount().canonical(),
        "output": b.output_amount().amount().canonical(),
        "cacheRead": b.cache_read_amount().amount().canonical(),
        "cacheWrite": b.cache_write_amount().amount().canonical(),
        "standard": b.standard_amount().amount().canonical(),
        "total": b.total_amount().amount().canonical(),
        "inputPrice": b.input_price_per_million().amount().canonical(),
        "outputPrice": b.output_price_per_million().amount().canonical(),
        "cacheReadPrice": b.cache_read_price_per_million().amount().canonical(),
        "cacheWritePrice": b.cache_write_price_per_million().amount().canonical(),
        "currency": b.total_amount().currency().as_str(),
        "serviceTier": b.service_tier(),
        "multiplierPercent": b.multiplier_percent(),
        "customMultiplierBps": b.custom_multiplier_bps(),
    })
}

pub(crate) fn decode_billing_snapshot(
    value: &serde_json::Value,
) -> Option<gateway_admin::model::observability::CalculatedBillingBreakdown> {
    use gateway_admin::model::observability::{CalculatedBillingBreakdown, CurrencyCost};
    if value.get("version")?.as_u64()? != 1 {
        return None;
    }
    let currency = value.get("currency")?.as_str()?;
    gateway_core::metering::CurrencyCode::new(currency).ok()?;
    let amount = |key| {
        Some(CurrencyCost {
            currency: currency.to_owned(),
            amount: value.get(key)?.as_str()?.parse().ok()?,
        })
    };
    Some(CalculatedBillingBreakdown {
        // 旧快照未记录长上下文计费事实，不根据当前价格倒推历史标识
        long_context_billing_applied: value
            .get("longContextBillingApplied")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        image: match value.get("image").filter(|v| !v.is_null()) {
            Some(image) => {
                let amount = |key| {
                    Some(CurrencyCost {
                        currency: currency.to_owned(),
                        amount: image.get(key)?.as_str()?.parse().ok()?,
                    })
                };
                Some(gateway_admin::model::observability::ImageBillingBreakdown {
                    input_tokens: image.get("inputTokens")?.as_u64()?,
                    cached_input_tokens: image.get("cachedTokens")?.as_u64()?,
                    input_amount: amount("input")?,
                    cache_read_amount: amount("cacheRead")?,
                    input_price_per_million: amount("inputPrice")?,
                    cache_read_price_per_million: amount("cacheReadPrice")?,
                })
            }
            None => None,
        },
        input_amount: amount("input")?,
        output_amount: amount("output")?,
        cache_read_amount: amount("cacheRead")?,
        cache_write_amount: amount("cacheWrite")?,
        standard_amount: amount("standard")?,
        total_amount: amount("total")?,
        input_price_per_million: amount("inputPrice")?,
        output_price_per_million: amount("outputPrice")?,
        cache_read_price_per_million: amount("cacheReadPrice")?,
        cache_write_price_per_million: amount("cacheWritePrice")?,
        service_tier: value.get("serviceTier")?.as_str().map(str::to_owned),
        multiplier_percent: value.get("multiplierPercent")?.as_u64()?.try_into().ok()?,
        custom_multiplier_bps: value
            .get("customMultiplierBps")?
            .as_u64()?
            .try_into()
            .ok()?,
    })
}

pub(crate) fn validate_pricing(pricing: &PricingOverrides) -> StoreResult<()> {
    if pricing
        .values()
        .map(std::collections::BTreeMap::len)
        .sum::<usize>()
        > 10_000
    {
        return Err(invalid_pricing());
    }
    for (provider, models) in pricing {
        if ProviderKind::new(provider.clone()).is_err() {
            return Err(invalid_pricing());
        }
        for (model, pricing) in models {
            if model.is_empty()
                || model.len() > 128
                || model.chars().any(char::is_whitespace)
                || model.chars().any(char::is_control)
                || pricing.validate().is_err()
            {
                return Err(invalid_pricing());
            }
        }
    }
    Ok(())
}

fn invalid_pricing() -> StoreError {
    StoreError::InvalidData {
        source: None,
        entity: "model pricing",
        message: "invalid model pricing".to_owned(),
    }
}

impl PgControlPlaneRepository {
    pub(crate) async fn load_pricing(
        &self,
    ) -> StoreResult<gateway_admin::model::pricing::StoredPricing> {
        let (config_revision, Json(overrides), Json(synced), synced_at) = sqlx::query_as::<_, (i64, Json<PricingOverrides>, Json<PricingOverrides>, Option<chrono::DateTime<chrono::Utc>>)>(
            "select config_revision, pricing_overrides_json, pricing_synced_json, pricing_synced_at from runtime_settings where id = 1")
            .fetch_one(&self.pool).await.map_err(|source| postgres_unavailable("load model pricing", source))?;
        validate_pricing(&overrides)?;
        validate_pricing(&synced)?;
        Ok(gateway_admin::model::pricing::StoredPricing {
            config_revision: u64::try_from(config_revision).map_err(|_| invalid_pricing())?,
            overrides,
            synced,
            synced_at,
        })
    }

    pub(crate) async fn sync_pricing(
        &self,
        changes: PricingSyncChanges,
        expected_revision: u64,
        audit: AdminAuditEvent,
    ) -> StoreResult<Revision> {
        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(|source| postgres_unavailable("begin pricing sync", source))?;
        let (current_revision, Json(mut prices)) = sqlx::query_as::<_, (i64, Json<PricingOverrides>)>(
            "select config_revision, pricing_synced_json from runtime_settings where id = 1 for update",
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(|source| postgres_unavailable("lock synced model pricing", source))?;
        ensure_pricing_revision(current_revision, expected_revision)?;
        let mut events = Vec::new();
        for (provider, models) in changes {
            let stored = prices.entry(provider.clone()).or_default();
            for (model, price) in models {
                let mut event = audit.clone();
                event.id = format!("audit_{}", uuid::Uuid::now_v7().simple());
                event.entity_ref = format!("{provider}/{model}");
                event.changed_fields = vec!["source_bands".to_owned()];
                let before = pricing_audit_values(None, stored.get(&model));
                let after = pricing_audit_values(None, price.as_ref());
                event.set_safe_diff(before, after);
                events.push(event);
                if let Some(price) = price {
                    stored.insert(model, price);
                } else {
                    stored.remove(&model);
                }
            }
        }
        prices.retain(|_, models| !models.is_empty());
        validate_pricing(&prices)?;
        sqlx::query("update runtime_settings set pricing_synced_json = $1, pricing_synced_at = now() where id = 1")
            .bind(Json(prices)).execute(&mut *transaction).await.map_err(|source| postgres_unavailable("sync model pricing", source))?;
        let revision = bump_config_revision_in_transaction(&mut transaction).await?;
        for event in events {
            append_admin_audit_event_in_transaction(&mut transaction, event, revision).await?;
        }
        transaction
            .commit()
            .await
            .map_err(|source| postgres_unavailable("commit pricing sync", source))?;
        Ok(revision)
    }

    pub(crate) async fn update_pricing(
        &self,
        command: UpdatePricing,
        audit: AdminAuditEvent,
    ) -> StoreResult<Revision> {
        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(|source| postgres_unavailable("begin model pricing update", source))?;
        // 锁定当前配置再更新选中项，避免批量操作覆盖其他管理员已提交的模型
        let (current_revision, Json(mut pricing), Json(mut synced)) = sqlx::query_as::<_, (i64, Json<PricingOverrides>, Json<PricingOverrides>)>(
            "select config_revision, pricing_overrides_json, pricing_synced_json from runtime_settings where id = 1 for update",
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(|source| postgres_unavailable("lock model pricing", source))?;
        // 同一行锁下校验用户看到的版本，防止晚提交覆盖同一模型的新价格。
        ensure_pricing_revision(current_revision, command.config_revision)?;
        let models = pricing.entry(command.provider.clone()).or_default();
        let source = synced.entry(command.provider.clone()).or_default();
        let mut events = Vec::new();
        for model in command.models {
            let before = pricing_audit_values(models.get(&model), source.get(&model));
            match &command.change {
                PricingChange::Reset => {
                    models.remove(&model);
                }
                PricingChange::Delete => {
                    models.remove(&model);
                    source.remove(&model);
                }
                PricingChange::Replace(value) => {
                    models.insert(model.clone(), value.clone());
                }
                PricingChange::Multiplier(bps) => {
                    models
                        .entry(model.clone())
                        .or_insert_with(|| ModelPriceOverride {
                            multiplier_bps: 10_000,
                            bands: Default::default(),
                        })
                        .multiplier_bps = *bps;
                }
            }
            let mut event = audit.clone();
            event.id = format!("audit_{}", uuid::Uuid::now_v7().simple());
            event.entity_ref = format!("{}/{model}", command.provider);
            event.changed_fields = vec![
                "bands".to_owned(),
                "multiplier_bps".to_owned(),
                "source_bands".to_owned(),
            ];
            event.set_safe_diff(
                before,
                pricing_audit_values(models.get(&model), source.get(&model)),
            );
            events.push(event);
        }
        pricing.retain(|_, models| !models.is_empty());
        synced.retain(|_, models| !models.is_empty());
        validate_pricing(&pricing)?;
        sqlx::query("update runtime_settings set pricing_overrides_json = $1, pricing_synced_json = $2 where id = 1")
            .bind(Json(pricing))
            .bind(Json(synced))
            .execute(&mut *transaction)
            .await
            .map_err(|source| postgres_unavailable("update model pricing", source))?;
        let revision = bump_config_revision_in_transaction(&mut transaction).await?;
        for event in events {
            append_admin_audit_event_in_transaction(&mut transaction, event, revision).await?;
        }
        transaction
            .commit()
            .await
            .map_err(|source| postgres_unavailable("commit model pricing", source))?;
        Ok(revision)
    }
}

fn ensure_pricing_revision(current: i64, expected: u64) -> StoreResult<()> {
    if u64::try_from(current).ok() != Some(expected) {
        return Err(StoreError::Conflict {
            entity: "model pricing",
            id: "1".to_owned(),
            kind: crate::ConflictKind::StaleRevision,
            source: None,
        });
    }
    Ok(())
}

// 每个模型独立审计，避免把全目录或任意配置字段塞进差异，也让对象筛选可精确定位。
fn pricing_audit_values(
    manual: Option<&ModelPriceOverride>,
    source: Option<&ModelPriceOverride>,
) -> serde_json::Map<String, serde_json::Value> {
    serde_json::Map::from_iter([
        (
            "multiplier_bps".to_owned(),
            serde_json::json!(manual.map(|price| price.multiplier_bps)),
        ),
        (
            "bands".to_owned(),
            serde_json::json!(manual.map(|price| &price.bands)),
        ),
        (
            "source_bands".to_owned(),
            serde_json::json!(source.map(|price| &price.bands)),
        ),
    ])
}
