//! 身份跟随与预设独立：跟随必须完整校验，预设不能被入站 UA 覆盖。

use super::*;
use reqwest::header::{HeaderMap, HeaderValue};

fn preset() -> Effective {
    Effective {
        selection: Selection::default(),
        selection_fingerprint: "fixture".into(),
        user_agent: "claude-cli/2.1.321 (external, cli)".into(),
        version: "2.1.321".into(),
        entry: "cli".into(),
        os: "MacOS".into(),
        arch: "arm64".into(),
        sdk_version: SDK_VERSION.into(),
        runtime_version: RUNTIME_VERSION.into(),
        template: TEMPLATE.into(),
        version_source: "fixture".into(),
        verified_at: None,
    }
}

fn identity(entry: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    for (name, value) in [
        ("x-app", "cli"),
        ("x-stainless-lang", "js"),
        ("x-stainless-runtime", "node"),
        ("x-stainless-package-version", "0.128.0"),
        ("x-stainless-runtime-version", "v26.12.1"),
        ("x-stainless-os", "Linux"),
        ("x-stainless-arch", "x64"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    headers.insert(
        "user-agent",
        format!("claude-cli/2.1.322 (external, {entry})")
            .parse()
            .unwrap(),
    );
    headers
}

#[test]
fn follow_requires_a_complete_identity_and_preserves_official_entries() {
    for entry in ["cli", "cli-bg", "vscode", "native"] {
        let mut profile = preset();
        profile.selection.mode = "follow".into();
        let headers = identity(entry);
        profile.follow(&headers).unwrap();
        let outbound = profile.headers(HeaderMap::new(), None, false, 0);
        assert_eq!(outbound["user-agent"], headers["user-agent"]);
        assert_eq!(outbound["x-stainless-os"], "Linux");
        assert_eq!(profile.entry, entry);
        let mut incomplete = headers;
        incomplete.remove("x-stainless-runtime-version");
        assert!(profile.follow(&incomplete).is_err());
    }
    for agent in [
        "claude-cli/2.1 (external, cli)",
        "claude-cli/2.1.322 (external, unknown)",
        "untrusted browser",
    ] {
        let mut profile = preset();
        profile.selection.mode = "follow".into();
        let mut headers = identity("cli");
        headers.insert("user-agent", agent.parse().unwrap());
        assert!(profile.follow(&headers).is_err());
    }
}

#[test]
fn preset_replaces_inbound_identity_without_requiring_follow_headers() {
    let mut profile = preset();
    profile.follow(&HeaderMap::new()).unwrap();
    let incoming = identity("vscode");
    profile.follow(&incoming).unwrap();
    let outgoing = profile.headers(incoming, None, false, 0);
    assert_eq!(outgoing["user-agent"], "claude-cli/2.1.321 (external, cli)");
    assert_eq!(outgoing["x-stainless-os"], "MacOS");
    assert_eq!(outgoing["x-stainless-arch"], "arm64");
}

#[test]
fn stale_observations_cannot_roll_back_a_release_or_clear_a_failed_check() {
    let verified = SystemTime::UNIX_EPOCH + Duration::from_secs(10);
    let checked = verified + Duration::from_secs(1);
    let newer = checked + Duration::from_secs(1);
    let mut release = Release {
        version: "2.1.323".into(),
        verified_at: Some(verified),
        checked_at: Some(checked),
        check_error: Some("check failed"),
        cache_error: Some("read failed"),
    };
    for (version, observed_at) in [
        ("2.1.322", newer),
        ("2.1.323", SystemTime::UNIX_EPOCH),
        ("2.1.323", verified),
    ] {
        release.observe(version.into(), observed_at);
        assert_eq!(release.version, "2.1.323");
        assert_eq!(release.verified_at, Some(verified));
        assert_eq!(release.checked_at, Some(checked));
        assert_eq!(release.error(), Some("check failed"));
    }

    // 同一版本的更新核验可以恢复官方检查，读缓存失败由回读结果独立清除。
    release.observe("2.1.323".into(), newer);
    assert_eq!(release.verified_at, Some(newer));
    assert_eq!(release.checked_at, Some(newer));
    assert_eq!(release.error(), Some("read failed"));
}

#[test]
fn only_automatic_presets_inherit_release_verification() {
    let release = Release {
        version: "2.1.323".into(),
        verified_at: Some(SystemTime::UNIX_EPOCH),
        checked_at: Some(SystemTime::UNIX_EPOCH),
        check_error: None,
        cache_error: None,
    };
    for (configuration, tracked) in [
        (json!({"versionMode":"latest"}), true),
        (json!({"versionMode":"stable"}), true),
        (json!({"versionMode":"fixed","version":"2.1.310"}), false),
        (json!({"mode":"follow"}), false),
        (
            json!({"mode":"custom","version":"2.1.311","userAgent":"claude-cli/2.1.311 (external, cli)"}),
            false,
        ),
    ] {
        let selection = Selection::parse(&object(&configuration)).unwrap();
        let effective = Profiles::resolve_from(&release, selection);
        assert_eq!(effective.verified_at.is_some(), tracked, "{configuration}");
    }
}
