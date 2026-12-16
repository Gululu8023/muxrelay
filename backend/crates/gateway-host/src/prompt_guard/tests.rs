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

fn candidate() -> GuardRule {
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
fn learning_requires_a_runtime_hit_within_one_block() {
    let rule = candidate();
    let config = PromptGuardConfig::default();
    assert!(!rules::matches_custom(&rule, &["alpha".into(), "omega".into()], &config).unwrap());
    assert!(rules::matches_custom(&rule, &["alpha\nomega".into()], &config).unwrap());
    assert!(rules::matches_custom(&rule, &["ａｌｐｈａ\u{200b} omega".into()], &config).unwrap());
}

#[test]
fn learning_requires_effective_candidate_score() {
    let mut rule = candidate();
    let mut config = PromptGuardConfig::default();
    let blocks = vec!["alpha omega".into()];
    config.disabled_rules.push(rule.id.clone());
    assert!(!rules::matches_custom(&rule, &blocks, &config).unwrap());
    config.disabled_rules.clear();
    rule.signal_only = true;
    assert!(!rules::matches_custom(&rule, &blocks, &config).unwrap());
    rule.signal_only = false;
    rule.exclude_patterns.push("omega".into());
    assert!(!rules::matches_custom(&rule, &blocks, &config).unwrap());
    assert!(!rules::matches_custom(&candidate(), &[], &config).unwrap());
}
