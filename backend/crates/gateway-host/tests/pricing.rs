//! 验证外部价格源的 Provider 选择、免费价格与无效文档拒绝

use gateway_host::pricing::decode_catalog;
use serde_json::json;

#[test]
fn source_selects_supported_providers_and_preserves_free_prices() {
    let catalog = json!({
        "openai":{"models":{
            "free":{"modalities":{"output":["text"]},"cost":{"input":0,"output":0}},
            "normal":{"modalities":{"output":["text"]},"cost":{"input":2.5,"output":10,"cache_read":0.25}},
            "image":{"modalities":{"output":["image"]},"cost":{"input":1,"output":2}},
            "invalid":{"modalities":{"output":["text"]},"cost":{"input":-1,"output":2}},
            "wrong-tier":{"modalities":{"output":["text"]},"cost":{"input":1,"output":2,"tiers":[{"tier":{"size":200000},"input":2,"output":4}]}}
        }},
        "anthropic":{"models":{}},
        "unrelated":{"models":{"secret":{}}}
    });
    let result = decode_catalog(&serde_json::to_vec(&catalog).unwrap()).unwrap();
    let models = &result.prices["openai"];
    assert_eq!(models.len(), 2);
    assert_eq!(models["free"].bands["standard"].input.ticks_per_token(), 0);
    assert_eq!(
        models["normal"].bands["standard"]
            .cache_read
            .ticks_per_token(),
        2500
    );
    assert_eq!(result.skipped.len(), 3);
    assert!(!result.prices.contains_key("unrelated"));
}

#[test]
fn source_rejects_empty_partial_or_malformed_documents() {
    for document in [
        json!({}),
        json!({"openai":{"models":{}}}),
        json!({"openai":{"models":{}},"anthropic":{"models":{}}}),
    ] {
        assert!(decode_catalog(&serde_json::to_vec(&document).unwrap()).is_err());
    }
    assert!(decode_catalog(b"not json").is_err());
}

#[test]
fn astra_6_3_same_price_audio_and_reasoning_keep_standard_fast_and_long_bands() {
    let catalog = json!({
        "openai":{"models":{"gpt-6.3-astra":{
            "modalities":{"input":["text","audio","video"],"output":["text"]},
            "cost":{"input":8,"output":40,"cache_read":0.4,"cache_write":10,
                "input_audio":8,"reasoning":40,
                "tiers":[{"tier":{"size":272000},"input":16,"output":60,"cache_read":0.8,"cache_write":20}]},
            "experimental":{"modes":{"fast":{
                "provider":{"body":{"service_tier":"priority"}},
                "cost":{"input":16,"output":80,"cache_read":0.8,"cache_write":20,"input_audio":16}
            }}}
        }}},
        "anthropic":{"models":{}}
    });
    let result = decode_catalog(&serde_json::to_vec(&catalog).unwrap()).unwrap();
    let bands = &result.prices["openai"]["gpt-6.3-astra"].bands;
    for (band, expected) in [
        ("standard", [80_000, 400_000, 4_000, 100_000]),
        ("fast", [160_000, 800_000, 8_000, 200_000]),
        ("long_standard", [160_000, 600_000, 8_000, 200_000]),
    ] {
        let rates = &bands[band];
        assert_eq!(
            [
                rates.input.ticks_per_token(),
                rates.output.ticks_per_token(),
                rates.cache_read.ticks_per_token(),
                rates.cache_write.ticks_per_token(),
            ],
            expected
        );
    }
    assert!(!bands.contains_key("ultrafast"));
    assert!(
        result
            .skipped
            .iter()
            .any(|reason| reason.contains("long_fast") && reason.contains("does not supply"))
    );
    assert!(
        !result
            .skipped
            .iter()
            .any(|reason| reason.contains("cannot be represented"))
    );
}

#[test]
fn mode_prices_use_only_verified_openai_tier_contracts() {
    let standard = json!({"input":2,"output":10});
    let fast =
        json!({"cost":{"input":4,"output":20},"provider":{"body":{"service_tier":"priority"}}});
    let catalog = json!({
        "openai":{"models":{"supported":{"modalities":{"output":["text"]},"cost":standard,
            "experimental":{"modes":{
                "fast":fast,
                "ultrafast":{"cost":{"input":6,"output":30},"provider":{"body":{"service_tier":"ultrafast"}}},
                "flex":{"cost":{"input":1,"output":5},"provider":{"body":{"service_tier":"flex"}}}
            }}}}},
        "anthropic":{"models":{"priority-capacity":{"modalities":{"output":["text"]},"cost":standard,
            "experimental":{"modes":{"fast":fast}}}}}
    });
    let result = decode_catalog(&serde_json::to_vec(&catalog).unwrap()).unwrap();
    let bands = &result.prices["openai"]["supported"].bands;
    assert_eq!(bands["fast"].input.ticks_per_token(), 40_000);
    assert_eq!(bands["ultrafast"].input.ticks_per_token(), 60_000);
    assert_eq!(bands["flex"].input.ticks_per_token(), 10_000);
    assert_eq!(
        result.prices["anthropic"]["priority-capacity"].bands.len(),
        1
    );
    assert!(result.skipped.iter().any(|reason| {
        reason.contains("anthropic/priority-capacity: fast: unsupported service tier")
    }));
}

#[test]
fn unrepresentable_modes_context_and_missing_image_prices_remain_explicit() {
    let catalog = json!({
        "openai":{"models":{
            "different-audio":{"modalities":{"output":["text"]},"cost":{"input":8,"output":40,"input_audio":16},
                "experimental":{"modes":{"fast":{"cost":{"input":16,"output":80,"input_audio":16}}}}},
            "different-reasoning":{"modalities":{"output":["text"]},"cost":{"input":8,"output":40,"reasoning":60}},
            "wrong-tier":{"modalities":{"output":["text"]},"cost":{"input":1,"output":2,"tiers":[{"tier":{"size":200000},"input":2,"output":4}]}},
            "many-tiers":{"modalities":{"output":["text"]},"cost":{"input":1,"output":2,"tiers":[{"tier":{"size":272000},"input":2,"output":4},{"tier":{"size":500000},"input":4,"output":8}]}},
            "bad-long-rate":{"modalities":{"output":["text"]},"cost":{"input":1,"output":2,"tiers":[{"tier":{"size":272000},"input":2}]}},
            "wrong-mode-tier":{"modalities":{"output":["text"]},"cost":{"input":1,"output":2},"experimental":{"modes":{"fast":{"cost":{"input":2,"output":4},"provider":{"body":{"service_tier":"ultrafast"}}}}}},
            "gpt-image-2":{"modalities":{"output":["image"]}},
            "text-and-image":{"modalities":{"output":["text","image"]},"cost":{"input":1,"output":2}}
        }},"anthropic":{"models":{}}
    });
    let result = decode_catalog(&serde_json::to_vec(&catalog).unwrap()).unwrap();
    let models = &result.prices["openai"];
    assert!(!models["different-audio"].bands.contains_key("standard"));
    assert!(models["different-audio"].bands.contains_key("fast"));
    for model in [
        "different-reasoning",
        "wrong-tier",
        "many-tiers",
        "bad-long-rate",
        "gpt-image-2",
    ] {
        assert!(!models.contains_key(model), "{model}");
        assert!(
            result
                .skipped
                .iter()
                .any(|reason| reason.starts_with(&format!("openai/{model}:"))),
            "{model}"
        );
    }
    assert!(!models["wrong-mode-tier"].bands.contains_key("fast"));
    assert!(models["text-and-image"].bands.contains_key("standard"));
    assert!(
        result
            .skipped
            .iter()
            .any(|reason| reason.contains("gpt-image-2: missing cost"))
    );
    assert!(
        result
            .skipped
            .iter()
            .any(|reason| reason.contains("text-and-image: additional output modalities"))
    );
}
