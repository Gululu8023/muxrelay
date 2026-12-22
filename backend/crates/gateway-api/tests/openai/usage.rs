//! 验证当前 Key 预算查询的身份隔离与只读行为

use axum::{
    Router,
    http::{Method, StatusCode, header},
    response::Response,
};
use chrono::{Duration, Utc};
use gateway_core::{
    engine::budget::{ClientBudgetLimits, ClientBudgetStatus},
    policy::ClientApiKeyId,
};
use serde_json::json;
use tower::ServiceExt as _;

use crate::{
    admin::AdminTestFixture,
    support::{RAW_KEY, empty_request, key_fixture, response_json},
};

const KEY: &str = RAW_KEY;

async fn fixture() -> (AdminTestFixture, Router) {
    let fixture = key_fixture().await;
    let id = ClientApiKeyId::new("key-42").unwrap();
    let mut key = fixture
        .services
        .client_keys()
        .reveal(&id)
        .await
        .unwrap()
        .record;
    key.id = id;
    key.label = Some("private-usage-sentinel".to_owned());
    let now = Utc::now();
    key.budget = ClientBudgetStatus {
        limits: ClientBudgetLimits {
            daily_usd: "2".parse().unwrap(),
            weekly_usd: "5".parse().unwrap(),
            thirty_day_usd: "100".parse().unwrap(),
            lifetime_usd: "500".parse().unwrap(),
        },
        daily_used_usd: "1.25".parse().unwrap(),
        daily_window: Some(gateway_core::engine::budget::ClientBudgetWindow {
            start: now.into(),
            end: (now + Duration::days(1)).into(),
            explicit: false,
        }),
        weekly_used_usd: "2.3500000001".parse().unwrap(),
        weekly_window: Some(gateway_core::engine::budget::ClientBudgetWindow {
            start: now.into(),
            end: (now + Duration::days(7)).into(),
            explicit: false,
        }),
        thirty_day_used_usd: "20".parse().unwrap(),
        thirty_day_window: Some(gateway_core::engine::budget::ClientBudgetWindow {
            start: now.into(),
            end: (now + Duration::hours(720)).into(),
            explicit: false,
        }),
        lifetime_used_usd: "123.4".parse().unwrap(),
        lifetime_start: Some(now.into()),
    };
    *fixture.client_key.lock().unwrap() = Some(key);
    let app = super::api_router_with_admin_and_client(fixture.services.clone(), KEY, "key-42");
    (fixture, app)
}

async fn query(app: &Router, path: &str, authorization: Option<&str>) -> Response {
    let mut request = empty_request(Method::GET, path);
    if let Some(value) = authorization {
        request
            .headers_mut()
            .insert(header::AUTHORIZATION, value.parse().unwrap());
    }
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    response
}

#[tokio::test]
async fn usage_returns_current_key_budget_without_exposing_private_data_or_writing_usage() {
    let (fixture, app) = fixture().await;
    let before = fixture.client_key.lock().unwrap().clone().unwrap();
    let response = query(&app, "/v1/usage", Some(&format!("Bearer {KEY}"))).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = response_json(response).await;
    assert_eq!(
        body,
        json!({
            "unit": "USD",
            "daily": {
                "total": "2", "used": "1.25", "remaining": "0.75",
                "resetsAt": before.budget.daily_resets_at().map(chrono::DateTime::<Utc>::from),
            },
            "thirtyDay": {
                "total": "100", "used": "20", "remaining": "80",
                "resetsAt": before.budget.thirty_day_resets_at().map(chrono::DateTime::<Utc>::from),
            },
            "lifetime": {"total": "500", "used": "123.4", "remaining": "376.6", "resetsAt": null},
            "weekly": {
                "total": "5", "used": "2.3500000001", "remaining": "2.6499999999",
                "resetsAt": before.budget.weekly_resets_at().map(chrono::DateTime::<Utc>::from),
            },
        })
    );
    assert!(!body.to_string().contains("private-usage-sentinel"));
    assert_eq!(fixture.client_key.lock().unwrap().as_ref(), Some(&before));
    assert!(fixture.observations.lock().unwrap().summaries.is_empty());
}

#[tokio::test]
async fn usage_remains_readable_when_exhausted_and_never_returns_negative_remaining() {
    let (fixture, app) = fixture().await;
    {
        let mut key = fixture.client_key.lock().unwrap();
        let budget = &mut key.as_mut().unwrap().budget;
        budget.limits.daily_usd = Default::default();
        budget.weekly_used_usd = "5.75".parse().unwrap();
    }
    let response = query(&app, "/v1/usage", Some(&format!("Bearer {KEY}"))).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = response_json(response).await;
    assert!(body["daily"]["total"].is_null());
    assert!(body["daily"]["remaining"].is_null());
    assert_eq!(body["daily"]["used"], "1.25");
    assert_eq!(body["weekly"]["remaining"], "0");
    assert_eq!(body["weekly"]["used"], "5.75");
}

#[tokio::test]
async fn usage_distinguishes_unlimited_and_unused_windows_from_exhausted_budgets() {
    let (fixture, app) = fixture().await;
    for weekly in ["0", "5"] {
        fixture.client_key.lock().unwrap().as_mut().unwrap().budget = ClientBudgetStatus {
            limits: ClientBudgetLimits {
                weekly_usd: weekly.parse().unwrap(),
                ..Default::default()
            },
            ..Default::default()
        };
        let response = query(&app, "/v1/usage", Some(&format!("Bearer {KEY}"))).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = response_json(response).await;
        assert_eq!(
            body["weekly"],
            json!({
                "total": (weekly != "0").then_some(weekly),
                "used": "0",
                "remaining": (weekly != "0").then_some(weekly),
                "resetsAt": null,
            })
        );
    }
}

#[tokio::test]
async fn usage_rejects_missing_invalid_disabled_deleted_and_other_keys() {
    let (fixture, app) = fixture().await;
    for authorization in [None, Some("Basic invalid"), Some("Bearer unknown-key")] {
        let response = query(&app, "/v1/usage", authorization).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert!(response_json(response).await.get("error").is_some());
    }
    let original = fixture.client_key.lock().unwrap().clone().unwrap();
    for mode in ["disabled", "deleted", "other"] {
        {
            let mut key = fixture.client_key.lock().unwrap();
            *key = Some(original.clone());
            match mode {
                "disabled" => key.as_mut().unwrap().enabled = false,
                "deleted" => *key = None,
                _ => key.as_mut().unwrap().id = ClientApiKeyId::new("other-key").unwrap(),
            }
        }
        let response = query(&app, "/v1/usage", Some(&format!("Bearer {KEY}"))).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{mode}");
    }
}

#[tokio::test]
async fn usage_does_not_accept_sessions_admin_keys_or_caller_selected_scope() {
    let (fixture, app) = fixture().await;
    fixture.auth.insert_session("valid-admin");
    for (name, value) in [
        (header::COOKIE.as_str(), "muxrelay_session=valid-admin"),
        ("x-api-key", KEY),
    ] {
        let mut request = empty_request(Method::GET, "/v1/usage");
        request.headers_mut().insert(
            axum::http::HeaderName::from_bytes(name.as_bytes()).unwrap(),
            value.parse().unwrap(),
        );
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
    for suffix in [
        "?keyId=other",
        "?clientApiKeyRef=other",
        "?startTime=2026-01-01",
        "?api_key=test",
    ] {
        let response = query(
            &app,
            &format!("/v1/usage{suffix}"),
            Some(&format!("Bearer {KEY}")),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            response_json(response).await["error"]["code"],
            "invalid_usage_query"
        );
    }
}
