use super::*;
use gateway_admin::ports::prompt_guard::GuardRule;

#[test]
fn codex_history_preserves_plaintext_sources_and_marks_encrypted_reasoning() {
    use gateway_core::operation::{GenerateRequest, ProtocolPayload};

    let mut body = json!({
        "input": [
            {"type":"agent_message","content":"agent reply"},
            {"type":"reasoning","content":null,"encrypted_content":"opaque",
             "summary":[{"type":"summary_text","text":"visible summary"}]},
            {"role":"user","content":[{"type":"input_text","text":"next question"}]}
        ],
        "stream_options":{"mode":"stream"},
        "prompt_cache_options":{"scope":"session"},
        "access_programs":["program"],
        "request_country":"JP"
    });
    let extract = |body: &Value| {
        let payload =
            ProtocolPayload::json_object("openai", body.as_object().unwrap().clone()).unwrap();
        Envelope::extract(&Operation::Generate(
            GenerateRequest::from_protocol_payload(payload),
        ))
        .unwrap()
    };
    let envelope = extract(&body);
    assert!(envelope.text_only);
    assert!(!envelope.unclassified);
    assert_eq!(
        envelope
            .segments
            .iter()
            .map(|segment| (segment.origin.label(), segment.text.as_str()))
            .collect::<Vec<_>>(),
        [
            ("history", "agent reply"),
            ("history", "visible summary"),
            ("current_user", "next question"),
        ]
    );
    body["input"][1]["encrypted_content"] = json!("");
    assert!(!extract(&body).text_only);
    body["input"][1]["encrypted_content"] = json!("opaque");
    body["input"][1]["content"] = json!([{"type":"unknown","text":"future block"}]);
    assert!(extract(&body).unclassified);
}

fn custom_rule() -> GuardRule {
    GuardRule {
        id: "custom_block_boundary".into(),
        name: String::new(),
        summary: String::new(),
        pattern: "alpha".into(),
        category: "malicious".into(),
        weight: 50,
        strict: false,
        signal_only: false,
        all_patterns: vec!["omega".into()],
        any_patterns: Vec::new(),
        exclude_patterns: Vec::new(),
    }
}

#[test]
fn custom_rule_requires_all_patterns_in_one_runtime_block() {
    use gateway_core::operation::{GenerateRequest, ProtocolPayload};

    let rule = custom_rule();
    let rules = Rules::with_custom(std::slice::from_ref(&rule)).unwrap();
    let config = PromptGuardConfig::default();
    for (content, expected_score) in [
        (
            json!([
                {"type":"input_text","text":"alpha"},
                {"type":"input_text","text":"omega"}
            ]),
            0,
        ),
        (json!([{"type":"input_text","text":"alpha\nomega"}]), 50),
        (
            json!([{"type":"input_text","text":"ａｌｐｈａ\u{200b} omega"}]),
            50,
        ),
    ] {
        let body = json!({"input":[{"role":"user","content":content}]});
        let payload =
            ProtocolPayload::json_object("openai", body.as_object().unwrap().clone()).unwrap();
        let mut envelope = Envelope::extract(&Operation::Generate(
            GenerateRequest::from_protocol_payload(payload),
        ))
        .unwrap();
        let assessment = rules.classify(&mut envelope, &config).assessment;
        assert_eq!(assessment.decision_score, expected_score);
    }
}

#[test]
fn custom_rule_scoring_respects_disabled_signal_and_exclusion_settings() {
    for (disabled, signal_only, excluded, text, expected_signal) in [
        (true, false, false, "alpha omega", 0),
        (false, true, false, "alpha omega", 50),
        (false, false, true, "alpha omega", 0),
        (false, false, false, "", 0),
    ] {
        let mut rule = custom_rule();
        let mut config = PromptGuardConfig::default();
        if disabled {
            config.disabled_rules.push(rule.id.clone());
        }
        rule.signal_only = signal_only;
        if excluded {
            rule.exclude_patterns.push("omega".into());
        }
        let rules = Rules::with_custom(std::slice::from_ref(&rule)).unwrap();
        let mut envelope = Envelope::from_text(text.into(), envelope::Origin::CurrentUser);
        let assessment = rules.classify(&mut envelope, &config).assessment;
        assert_eq!(assessment.decision_score, 0);
        assert_eq!(assessment.signal_score, expected_signal);
    }
}
