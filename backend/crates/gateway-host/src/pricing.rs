//! models.dev 的只读价目适配；固定地址、禁止跳转，不进入推理请求链路

use async_trait::async_trait;
use gateway_admin::{
    model::{AdminError, pricing::PricingSyncPreview},
    ports::pricing::PricingSource,
};
use gateway_core::metering::{ModelPriceOverride, TokenPrice, TokenPriceOverride};
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};

const SOURCE_URL: &str = "https://models.dev/api.json";
const MAX_BYTES: usize = 32 * 1024 * 1024;

pub struct ModelsDevPricing;

#[async_trait]
impl PricingSource for ModelsDevPricing {
    async fn fetch(&self) -> Result<PricingSyncPreview, AdminError> {
        let client = gateway_egress::http_client(None)
            .map_err(|_| source_error())?
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|_| source_error())?;
        let mut response = client
            .get(SOURCE_URL)
            .send()
            .await
            .map_err(|_| source_error())?
            .error_for_status()
            .map_err(|_| source_error())?;
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| source_error())? {
            if chunk.len() > MAX_BYTES.saturating_sub(body.len()) {
                return Err(source_error());
            }
            body.extend_from_slice(&chunk);
        }
        decode_catalog(&body)
    }
}

fn source_error() -> AdminError {
    AdminError::bad_gateway("无法读取 models.dev 价目，现有价格不变")
}

/// 保留可表示的 Token 档位；不能拆分的模态或缺失档位逐项说明，不补造价格。
pub fn decode_catalog(body: &[u8]) -> Result<PricingSyncPreview, AdminError> {
    let catalog: Value = serde_json::from_slice(body).map_err(|_| source_error())?;
    let mut result = PricingSyncPreview {
        prices: BTreeMap::new(),
        skipped: Vec::new(),
    };
    for provider in ["openai", "anthropic"] {
        let models = catalog
            .get(provider)
            .and_then(|p| p.get("models"))
            .and_then(Value::as_object)
            .ok_or_else(source_error)?;
        let mut prices = BTreeMap::new();
        for (model, value) in models {
            if model.is_empty()
                || model.len() > 128
                || model.chars().any(|c| c.is_whitespace() || c.is_control())
            {
                continue;
            }
            let mut reasons = Vec::new();
            if let Some(price) = model_price(provider, model, value, &mut reasons) {
                prices.insert(model.clone(), price);
            }
            result.skipped.extend(
                reasons
                    .into_iter()
                    .map(|reason| format!("{provider}/{model}: {reason}")),
            );
        }
        if !prices.is_empty() {
            result.prices.insert(provider.to_owned(), prices);
        }
    }
    if result.prices.is_empty() {
        return Err(source_error());
    }
    Ok(result)
}

fn model_price(
    provider: &str,
    model_id: &str,
    model: &Value,
    reasons: &mut Vec<String>,
) -> Option<ModelPriceOverride> {
    let Some(cost) = model.get("cost") else {
        reasons.push("missing cost; no Token prices supplied".to_owned());
        return None;
    };
    let Some(output) = model
        .pointer("/modalities/output")
        .and_then(Value::as_array)
    else {
        reasons.push("missing output modalities".to_owned());
        return None;
    };
    if !output.iter().any(|value| value.as_str() == Some("text")) {
        reasons.push("missing separate modality rates: aggregate input/output cannot identify text input, image/audio input and image/audio output prices".to_owned());
        return None;
    }
    // 无法表达阈值时连基础档也不能导入，否则超阈值请求会错误沿用短上下文价。
    if !supported_context(provider, cost) {
        reasons.push("unsupported context thresholds; base rate cannot safely apply to the full request range".to_owned());
        return None;
    }
    let mut bands = BTreeMap::new();
    add_price_bands("standard", cost, &mut bands, reasons);
    if let Some(modes) = model
        .pointer("/experimental/modes")
        .and_then(Value::as_object)
    {
        for (mode, value) in modes {
            let Some(cost) = value.get("cost") else {
                reasons.push(format!("{mode}: missing cost"));
                continue;
            };
            let tier = value
                .pointer("/provider/body/service_tier")
                .and_then(Value::as_str);
            let band = match (mode.as_str(), tier) {
                ("fast", None | Some("priority" | "fast")) if provider == "openai" => "fast",
                ("ultrafast", None | Some("ultrafast")) if provider == "openai" => "ultrafast",
                ("flex", None | Some("flex")) if provider == "openai" => "flex",
                _ => {
                    reasons.push(format!("{mode}: unsupported service tier"));
                    continue;
                }
            };
            if !supported_context(provider, cost) {
                reasons.push(format!("{band}: unsupported context thresholds"));
                continue;
            }
            add_price_bands(band, cost, &mut bands, reasons);
            if bands.contains_key("long_standard") && !bands.contains_key(&format!("long_{band}")) {
                reasons.push(format!(
                    "long_{band}: source does not supply a long-context rate"
                ));
            }
        }
    }
    if output.iter().any(|value| value.as_str() != Some("text")) {
        reasons.push("additional output modalities are not separate price bands; existing image/manual pricing remains in effect".to_owned());
    }
    if provider == "openai"
        && matches!(
            model_id,
            "gpt-6.2-astra" | "gpt-6.2-sol" | "gpt-6-astra" | "gpt-6.1-sol"
        )
        && !bands.contains_key("ultrafast")
    {
        reasons.push("ultrafast: source does not supply a representable rate; built-in/manual rate remains in effect".to_owned());
    }
    (!bands.is_empty()).then_some(ModelPriceOverride {
        multiplier_bps: 10_000,
        bands,
    })
}

fn add_price_bands(
    band: &str,
    cost: &Value,
    bands: &mut BTreeMap<String, TokenPriceOverride>,
    reasons: &mut Vec<String>,
) {
    match rates(cost) {
        Ok(rates) => {
            bands.insert(band.to_owned(), rates);
        }
        Err(reason) => reasons.push(format!("{band}: {reason}")),
    }
    // 调用方已核验阈值；只保留价格能覆盖整个计费范围的档位。
    let long = if let Some(tiers) = cost.get("tiers") {
        tiers.as_array().expect("validated context tiers").first()
    } else {
        cost.get("context_over_200k")
    };
    if let Some(long) = long {
        match rates(long) {
            Ok(rates) => {
                bands.insert(format!("long_{band}"), rates);
            }
            Err(reason) => {
                bands.remove(band);
                reasons.push(format!(
                    "{band}/long_{band}: {reason}; base rate also skipped to avoid underbilling"
                ));
            }
        }
    }
}

fn supported_context(provider: &str, cost: &Value) -> bool {
    if let Some(tiers) = cost.get("tiers") {
        let expected = if provider == "anthropic" {
            200_000
        } else {
            272_000
        };
        return tiers.as_array().is_some_and(|tiers| {
            tiers.is_empty()
                || (tiers.len() == 1
                    && tiers[0].pointer("/tier/size").and_then(Value::as_u64) == Some(expected))
        });
    }
    cost.get("context_over_200k").is_none() || provider == "anthropic"
}

fn rates(cost: &Value) -> Result<TokenPriceOverride, String> {
    let price = |key: &str| -> Option<TokenPrice> {
        cost.get(key)?.as_number()?.to_string().try_into().ok()
    };
    let input = price("input").ok_or("missing or invalid input rate")?;
    let output = price("output").ok_or("missing or invalid output rate")?;
    // 上游已把音频折算进 input_tokens，reasoning 也包含在 output_tokens；同价可直接复用，
    // 不再按时长或 reasoning token 重复收费。异价需要独立用量与价格维度，不能冒充已同步。
    for (key, base) in [
        ("input_audio", input),
        ("output_audio", output),
        ("reasoning", output),
    ] {
        if cost.get(key).is_some() && price(key) != Some(base) {
            return Err(format!(
                "{key} differs from aggregate Token rate and cannot be represented"
            ));
        }
    }
    Ok(TokenPriceOverride {
        input,
        output,
        // 没有缓存折扣的模型按普通输入价；不能把缺项解释成免费
        cache_read: if cost.get("cache_read").is_some() {
            price("cache_read").ok_or("invalid cache_read rate")?
        } else {
            input
        },
        cache_write: if cost.get("cache_write").is_some() {
            price("cache_write").ok_or("invalid cache_write rate")?
        } else {
            input
        },
    })
}
