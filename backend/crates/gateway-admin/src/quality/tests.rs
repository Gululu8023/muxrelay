use super::*;

#[test]
fn quality_history_reads_legacy_records_without_an_account_name() {
    let mut summary = serde_json::json!({
        "id": "run", "taskId": "task", "accountId": "account", "provider": "openai",
        "model": "example", "upstreamModel": "example", "level": "quick", "parallel": 1,
        "version": "drawing/v2", "module": "drawing", "seed": 42, "repeat": false,
        "status": "completed", "verdict": "drawn", "createdAt": "2026-12-29T10:00:00Z",
        "completed": 1, "total": 1,
    });
    for name in [
        None,
        Some(Value::Null),
        Some(Value::String("original".into())),
    ] {
        if let Some(value) = &name {
            summary["accountName"] = value.clone();
        }
        let run = serde_json::from_value::<Run>(summary.clone()).unwrap();
        assert_eq!(run.account_id, "account");
        assert_eq!(
            run.account_name,
            name.as_ref().and_then(Value::as_str).unwrap_or_default()
        );
    }
}

#[test]
fn drawing_preview_and_repeat_are_one_ungraded_question() {
    let draft = Draft::drawing("  绘制鹈鹕 \n ").unwrap();
    assert_eq!(draft.questions.len(), 1);
    assert_eq!(draft.questions[0].prompt, "绘制鹈鹕");
    let assigned = draft.assign(Submission {
        submission_id: String::new(),
        provider: "openai".into(),
        account_ids: vec!["a".into(), "b".into()],
        model: "model".into(),
        upstream_model: "target".into(),
        effort: None,
        parallel: 1,
    });
    let original = assigned.submission_id.clone();
    let again = Draft::repeat(assigned).unwrap();
    assert_ne!(again.submission_id, original);
    assert_eq!(again.questions[0].prompt, "绘制鹈鹕");
    assert!(Draft::drawing("   ").is_err());
    assert!(Draft::drawing("x\0y").is_err());
    assert!(Draft::drawing(&"画".repeat(2000)).is_ok());
    assert!(Draft::drawing(&"画".repeat(2001)).is_err());
    for bad in [
        r#"{"module":"iqbench","level":"quick","prompt":"inject"}"#,
        r#"{"module":"iqbench","prompt":"inject"}"#,
        r#"{"module":"drawing","prompt":"x","system":"inject"}"#,
        r#"{"module":"drawing","prompt":"x","expected":"inject"}"#,
        r#"{"from":"task","prompt":"inject"}"#,
    ] {
        assert!(serde_json::from_str::<DraftRequest>(bad).is_err());
    }
    assert!(
        serde_json::from_str::<DraftRequest>(r#"{"module":"drawing","prompt":"draw"}"#).is_ok()
    );
}

#[test]
fn drawing_accepts_only_finished_standalone_svg() {
    let finish = |answer: &str, status: &str| {
        let mut item = Item {
            answer: answer.into(),
            status: status.into(),
            finish: Some("Stop".into()),
            ..Default::default()
        };
        drawing::finish(&mut item);
        assert_eq!(item.answer, answer);
        assert!(item.grade.is_none());
        item
    };
    let animated = r##"Here is the work:
<svg viewBox="0 0 100 100"><style>@keyframes turn {to {transform:rotate(360deg)}} .wheel{animation:turn 1s linear infinite}</style>
<defs><circle id="wheel" r="30"/><linearGradient id="paint"><stop stop-color="red"/></linearGradient></defs><use class="wheel" href="#wheel"/>
<path d="M1 1 L2 2" fill="url(#paint)"><animateTransform attributeName="transform" type="rotate" dur="1s" from="0" to="360"/></path></svg>"##;
    let good = finish(animated, "completed").artwork.unwrap();
    assert!(
        good.starts_with("<svg xmlns=")
            && good.contains("animateTransform")
            && good.contains("@keyframes")
    );
    for status in ["truncated", "running", "cancelled", "failed", "unscorable"] {
        assert!(finish(animated, status).artwork.is_none());
    }
    for bad in [
        "<svg><circle r='5'/></svg><svg><circle r='5'/></svg>",
        "<svg><path></svg>",
        "<svg><circle/>",
        "<svg/>",
        "<svg><path/><rect/><circle/></svg>",
        "<svg><defs><circle r='5'/></defs></svg>",
        "<svg xmlns='urn:other'><circle r='5'/></svg>",
        "<svg><foreignObject><p>text</p></foreignObject></svg>",
        "<svg onload='run()'><circle r='5'/></svg>",
        "<svg><script>run()</script><circle r='5'/></svg>",
        "<svg><use href='https://example.org/x.svg#p'/></svg>",
        "<svg><circle r='5' fill='url(https://example.org/x)'/></svg>",
        "<svg><circle r='5' fill='url(&#160;#foo)'/></svg>",
        "<svg><style>@import 'bad';</style><circle r='5'/></svg>",
        "<svg><style>.x{fill:u<!-- -->rl(data:x)}</style><circle r='5'/></svg>",
        "<svg><circle r='5' style='fill:u&#114;l(https://example.org)'/></svg>",
        "<svg><circle r='5'><animate attributeName='href' to='#x'/></circle></svg>",
        "<svg><circle r='5'><set attributeName='onload' to='run()'/></circle></svg>",
    ] {
        assert_eq!(finish(bad, "completed").status, "invalid_svg", "{bad}");
    }
}

#[test]
fn quality_retry_uses_core_proof_and_stops_on_visible_execution() {
    use gateway_core::engine::probe::ProbeRetry;
    let mut item = Item {
        status: "failed".into(),
        error: Some(Failure {
            code: "rate_limited".into(),
            status: Some(429),
            until: None,
        }),
        ..Default::default()
    };
    for proof in [ProbeRetry::Prohibited, ProbeRetry::Unproven] {
        assert!(service::retry_delay(&item, Some(proof), 0).1.is_none());
    }
    assert!(service::retry_delay(&item, None, 0).1.is_none());
    let safe = Some(ProbeRetry::Rejected429);
    assert!(service::retry_delay(&item, safe, 0).1.is_some());
    assert!(service::retry_delay(&item, safe, 2).1.is_none());
    item.input_tokens = Some(1);
    assert!(service::retry_delay(&item, safe, 0).1.is_none());
    item.input_tokens = None;
    item.error.as_mut().unwrap().until = Some(Utc::now() + chrono::Duration::minutes(2));
    assert!(service::retry_delay(&item, None, 0).1.is_none());
    item.error.as_mut().unwrap().until = Some(Utc::now() + chrono::Duration::seconds(5));
    assert!(service::retry_delay(&item, None, 0).1.is_none());
    item.error.as_mut().unwrap().code = "cooldown".into();
    assert_eq!(service::retry_delay(&item, None, 0).0, "cooldown");
    item.answer = "partial".into();
    assert!(service::retry_delay(&item, safe, 0).1.is_none());
}

#[test]
fn retest_threshold_is_inclusive_and_module_specific() {
    for (module, high, low) in [("ccfingerprint", 12, 9), ("iqbench", 4, 2)] {
        assert_eq!(verdict::delta_verdict(module, high, low), "retest");
        assert_eq!(verdict::delta_verdict(module, high, low + 1), "stable");
        assert_eq!(verdict::delta_verdict(module, low, high), "stable");
    }
}

#[test]
fn candy_ignores_unmarked_answers_before_tail() {
    let questions = judge::iq_questions(42);
    let body = format!("21 和 17{}", "无结论".repeat(800));
    for question in &questions[..2] {
        assert!(judge::grade(question, &body).is_none());
    }
}

#[test]
fn built_in_levels_and_grading() {
    assert_eq!(
        Draft::new("dubias".into(), Level::Quick)
            .unwrap()
            .questions
            .len(),
        3
    );
    assert_eq!(
        Draft::new("iqbench".into(), Level::Quick)
            .unwrap()
            .questions
            .len(),
        4
    );
    for (level, count) in [(Level::Quick, 12), (Level::Standard, 23), (Level::Full, 46)] {
        let plan = Draft::new("ccfingerprint".into(), level).unwrap();
        assert_eq!(plan.questions.len(), count);
        let cc = cc::questions(plan.seed, level).unwrap();
        assert_eq!(cc.len(), count);
        for (q, copy) in plan.questions.iter().zip(cc) {
            assert_eq!(q.prompt, copy.prompt);
            let grade = judge::grade(q, &format!("ANSWER: {}", q.expected)).unwrap();
            assert_eq!(grade.score, grade.max);
            assert!(judge::grade(q, "").is_none());
        }
    }
}

#[test]
fn classic_partial_and_memorized_answers_are_separate() {
    let iq = judge::iq_questions(42);
    for q in &iq {
        let grade = judge::grade(q, &format!("最终答案: {}", q.expected)).unwrap();
        assert_eq!(grade.score, grade.max);
    }
    assert_eq!(judge::grade(&iq[0], "最终答案: 29").unwrap().score, 8.);
    assert_eq!(judge::grade(&iq[1], "最终答案: 25").unwrap().score, 8.);
    assert_eq!(
        judge::grade(&iq[1], "最终答案: 21").unwrap().reason,
        "memorized"
    );
    assert_eq!(
        judge::grade(&iq[3], "最终答案: 0.05").unwrap().reason,
        "memorized"
    );
}
