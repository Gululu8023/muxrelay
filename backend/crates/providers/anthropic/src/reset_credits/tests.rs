use super::*;
use serde_json::json;

fn inventory() -> Value {
    // 公开脱敏响应原样字段：https://github.com/steipete/CodexBar/issues/3895#issuecomment-5808949886
    // 此样本只证明库存解析，不证明 MuxRelay 已取得真实账号权限或消费成功。
    json!({"cedar_ember":{
        "eligible":true,"grants":[{
            "id":"<redacted>","label":"<redacted>","resets_total":1,"resets_left":1,
            "starts_at":"2026-09-22T16:00:00+00:00","ends_at":"2026-10-22T16:00:00+00:00",
            "clears":["five_hour","seven_day","seven_day_overage_included"],
            "paused":false,"usable_now":true
        }]
    }})
}

#[test]
fn published_redacted_inventory_preserves_scope_and_expiry() {
    let sample = inventory();
    let now = date(&sample["cedar_ember"]["grants"][0]["starts_at"]).unwrap();
    let result = parse_inventory(&sample, now).unwrap();
    assert_eq!(result.available_count, 1);
    assert_eq!(result.credits[0].status.as_deref(), Some("available"));
    assert!(result.credits[0].can_consume_at(now));
    assert_eq!(
        result.credits[0].reset_type.as_deref(),
        Some("five_hour, seven_day, seven_day_overage_included")
    );
    assert_eq!(
        result.credits[0].expires_at,
        date(&sample["cedar_ember"]["grants"][0]["ends_at"])
    );
    assert!(!result.credits[0].can_consume_at(result.credits[0].expires_at.unwrap()));
}

#[test]
fn active_grants_preserve_stock_and_native_usability_without_confirmed_eligibility() {
    for (mut sample, status) in [
        (json!({"cedar_ember":{"eligible":false}}), "ineligible"),
        (json!({"cedar_ember":{}}), "eligibility_unknown"),
    ] {
        sample["cedar_ember"]["grants"] = inventory()["cedar_ember"]["grants"].take();
        let grant = &mut sample["cedar_ember"]["grants"][0];
        let now = date(&grant["starts_at"]).unwrap();
        grant["resets_left"] = json!(2);
        grant["resets_total"] = json!(2);
        let result = parse_inventory(&sample, now).unwrap();
        assert_eq!(result.available_count, 2);
        let credit = &result.credits[0];
        assert_eq!(credit.status.as_deref(), Some(status));
        assert_eq!(credit.remaining, Some(2));
        assert_eq!(credit.usable_now, Some(true));
        assert!(!credit.can_consume_at(now));
    }
}

#[test]
fn eligible_stock_requires_explicit_usability_and_scope_to_consume() {
    let mut sample = inventory();
    let now = date(&sample["cedar_ember"]["grants"][0]["starts_at"]).unwrap();
    for (usable, clears) in [
        (None, json!(["five_hour"])),
        (Some(false), json!(["five_hour"])),
        (Some(true), json!([])),
    ] {
        let grant = &mut sample["cedar_ember"]["grants"][0];
        grant["usable_now"] = json!(usable);
        grant["clears"] = clears;
        let result = parse_inventory(&sample, now).unwrap();
        assert_eq!(result.available_count, 1);
        let credit = &result.credits[0];
        assert_eq!(credit.status.as_deref(), Some("available"));
        assert_eq!(credit.usable_now, usable);
        assert!(!credit.can_consume_at(now));
    }
}

#[test]
fn absent_unconfirmed_empty_or_malformed_inventory_is_unknown_not_zero() {
    for sample in [
        json!({}),
        json!({"cedar_ember":null}),
        json!({"cedar_ember":{"eligible":false,"ineligible_reason":"surface"}}),
        json!({"cedar_ember":{"eligible":false,"grants":[]}}),
        json!({"cedar_ember":{"grants":[]}}),
        json!({"cedar_ember":{"eligible":true}}),
    ] {
        assert!(parse_inventory(&sample, Utc::now()).is_err());
    }
    let mut malformed = inventory();
    malformed["cedar_ember"]["grants"][0]["resets_left"] = Value::Null;
    assert!(parse_inventory(&malformed, Utc::now()).is_err());
}

#[test]
fn expiry_boundary_excludes_saved_grant_and_only_explicit_empty_inventory_is_zero() {
    let sample = inventory();
    let expires_at = date(&sample["cedar_ember"]["grants"][0]["ends_at"]).unwrap();
    let result = parse_inventory(&sample, expires_at).unwrap();
    assert_eq!(result.available_count, 0);
    assert_eq!(result.credits[0].status.as_deref(), Some("expired"));
    assert_eq!(
        parse_inventory(
            &json!({"cedar_ember":{"eligible":true,"grants":[]}}),
            expires_at
        )
        .unwrap()
        .available_count,
        0
    );
}
