use super::*;

fn drawing_summary() -> Value {
    serde_json::json!({
        "id": "run", "taskId": "task", "accountId": "account", "provider": "openai",
        "model": "example", "upstreamModel": "example", "level": "quick", "parallel": 1,
        "version": "drawing/v2", "module": "drawing", "seed": 42, "repeat": false,
        "status": "completed", "verdict": "drawn", "createdAt": "2026-12-29T10:00:00Z",
        "completed": 1, "total": 1,
    })
}

#[test]
fn quality_history_reads_legacy_records_without_an_account_name() {
    let mut summary = drawing_summary();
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
    let submission = Submission {
        submission_id: String::new(),
        provider: "openai".into(),
        account_ids: vec!["a".into(), "b".into()],
        model: "model".into(),
        upstream_model: "target".into(),
        effort: None,
        parallel: 1,
    };
    let timeouts = QualityCheckTimeouts {
        first_response_seconds: 42,
        idle_seconds: 75,
    };
    let assigned = draft.assign(submission.clone(), timeouts);
    let mut saved = serde_json::to_value(&assigned).unwrap();
    assert_eq!(saved["timeouts"]["firstResponseSeconds"], 42);
    assert_eq!(saved["timeouts"]["idleSeconds"], 75);
    saved.as_object_mut().unwrap().remove("timeouts");
    let legacy: Plan = serde_json::from_value(saved).unwrap();
    assert!(legacy.timeouts.is_none());
    assert!(
        serde_json::to_value(legacy)
            .unwrap()
            .get("timeouts")
            .is_none()
    );
    let original = assigned.submission_id.clone();
    let again = Draft::repeat(assigned).unwrap();
    assert_ne!(again.submission_id, original);
    assert_eq!(again.questions[0].prompt, "绘制鹈鹕");
    assert_eq!(
        again.assign(submission, Default::default()).timeouts,
        Some(QualityCheckTimeouts::default())
    );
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
        drawing::finish(&mut item, "auto");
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
        "<svg aria-other='x'><circle r='5'/></svg>",
        "<svg aria-labelledby='https://example.org/a'><circle r='5'/></svg>",
        "<svg xmlns:z='urn:x' z:aria-describedby='d'><circle r='5'/></svg>",
        "<svg><circle r='5'><animate attributeName='aria-labelledby' to='x'/></circle></svg>",
    ] {
        assert_eq!(finish(bad, "completed").status, "invalid_svg", "{bad}");
    }
}

const LABELED_SVG: &str = r#"<svg aria-labelledby='scene-title scene-description' aria-describedby='scene-description'>
<title id='scene-title'>A wheel</title><desc id='scene-description'>Rotating</desc>
<defs><circle id='wheel' r='4'/></defs><use href='#wheel'><animateTransform attributeName='transform' type='rotate' dur='1s' from='0' to='360'/></use></svg>"#;

fn labeled_page() -> String {
    format!(
        "<html><head></head><body><figure aria-labelledby='caption' aria-describedby='hint'>{LABELED_SVG}<figcaption id='caption'>Wheel</figcaption><p id='hint'>Animated</p></figure></body></html>"
    )
}

fn responsive_page() -> String {
    format!(
        r#"<!doctype html><html lang="zh-CN"><head>
<meta charset="UTF-8"><meta name="description" content="A static illustration">
<style>
@media(max-aspect-ratio:5/4){{.metrics{{display:grid;grid-template-columns:repeat(2,1fr)}}}}
@MEDIA (width < 640px){{:where(dt,dd){{font-size:clamp(1em,2vw,2em)}}}}
@supports(display:grid){{@container(width > 30em){{.panel{{color:oklch(70% .1 90)}}}}}}
@KEYFRAMES tilt{{to{{transform:perspective(100px) rotateY(10deg)}}}}
.panel{{animation:tilt 2s ease infinite;filter:hue-rotate(20deg)}}
</style></head><body><main class="panel" data-scene="gate">
{LABELED_SVG}<footer aria-live="polite" aria-atomic="true"><dl class="metrics"><div><dt>Height</dt><dd>2 m</dd></div></dl>
<span role="progressbar" aria-valuemin="0" aria-valuenow="50" aria-valuemax="100">50%</span>
<span aria-current="step">Step two</span>
<table><colgroup><col span="2"></colgroup><tbody><tr><th scope="row">Time</th>
<td><time datetime="12:00">Noon</time></td></tr></tbody></table></footer></main></body></html>"#
    )
}

fn finished_artwork(answer: &str, rule: &str) -> Item {
    let mut item = Item {
        status: "completed".into(),
        answer: answer.into(),
        finish: Some("Stop".into()),
        ..Default::default()
    };
    drawing::finish(&mut item, rule);
    item
}

#[test]
fn drawing_rebuilds_responsive_layout_and_svg_effects_without_a_presentation_catalog() {
    let page = responsive_page();
    let result = finished_artwork(&page, "html");
    assert_eq!(result.answer, page);
    let html = result.artwork.unwrap();
    assert!(html.find("Content-Security-Policy").unwrap() < html.find("<style>").unwrap());
    for part in [
        "@media(max-aspect-ratio:5/4)",
        "@MEDIA (width < 640px)",
        "oklch(70% .1 90)",
        "animateTransform",
        "aria-live=\"polite\"",
        "aria-atomic=\"true\"",
        "aria-current=\"step\"",
        "aria-valuenow=\"50\"",
        "<dl class=\"metrics\">",
        "<dt>Height</dt><dd>2 m</dd>",
        "<col span=\"2\">",
        "<th scope=\"row\">",
        "data-scene=\"gate\"",
    ] {
        assert!(html.contains(part), "missing {part}");
    }
    let answer = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">
<defs><filter id="grain"><feTurbulence baseFrequency=".04" numOctaves="3" result="noise"/>
<feDisplacementMap in="SourceGraphic" in2="noise" scale="4"/>
<feComponentTransfer><feFuncR type="linear" slope="1.2"/></feComponentTransfer></filter>
<linearGradient id="light"><stop stop-color="red"/></linearGradient>
<linearGradient id="glow" xlink:href="#light" gradientTransform="rotate(10)"/></defs>
<g filter="url(#grain)" focusable="false" aria-busy="false"><circle r="5" fill="URL('#glow')">
<set attributeName="opacity" to=".9" dur="1s"/></circle>
<text xml:space="preserve" word-spacing="4">A B</text></g></svg>"##;
    let svg = finished_artwork(answer, "svg").artwork.unwrap();
    assert!(svg.contains("feTurbulence"));
    assert!(svg.contains("feFuncR"));
    assert!(svg.contains("href=\"#light\""));
    assert!(svg.contains("xml:space=\"preserve\""));
    assert!(svg.contains("focusable=\"false\""));
    assert!(svg.contains("aria-busy=\"false\""));
    assert!(svg.contains("attributeName=\"opacity\""));
}

#[test]
fn drawing_rejects_active_content_and_external_or_dynamic_resources_in_both_formats() {
    for css in [
        "@ImPoRt 'https://example.org/style';",
        "@font-face {font-family:test;src:local(test)}",
        ".a{background:-webkit-image-set('https://example.org/x' 1x)}",
        ".a{background:image('https://example.org/x')}",
        ".a{background:src(var(--target))}",
        ".a{fill:URL(var(--paint))}",
        ".a{filter:UrL(//example.org/x)}",
        r".a{background:u\72l(https://example.org/x)}",
        ".a{behavior:expression(example)}",
    ] {
        let html = format!("<html><head><style>{css}</style></head><body><p>x</p></body></html>");
        let svg = format!("<svg><style>{css}</style><circle r='1'/></svg>");
        assert_eq!(
            finished_artwork(&html, "html").status,
            "invalid_html",
            "{css}"
        );
        assert_eq!(finished_artwork(&svg, "svg").status, "invalid_svg", "{css}");
    }
    for tag in [
        "<script>bad()</script>",
        "<img src='https://example.org/x'>",
        "<object data='x'></object>",
        "<form><input></form>",
        "<iframe srcdoc='x'></iframe>",
        "<dl onanimationstart='bad()'></dl>",
        "<span aria-controls='https://example.org/widget'>Status</span>",
        "<table background='https://example.org/x'></table>",
        "<meta http-equiv='refresh' content='0;url=https://example.org'>",
    ] {
        let page = labeled_page().replace("</body>", &format!("{tag}</body>"));
        assert_eq!(
            finished_artwork(&page, "html").status,
            "invalid_html",
            "{tag}"
        );
    }
    for tag in [
        "<filter><feImage href='#anything'/></filter>",
        "<g xml:base='https://example.org/'/>",
        "<g xmlns='urn:other'/>",
        "<feTurbulence onload='bad()'/>",
        "<set attributeName='href' to='https://example.org/x'/>",
        "<animate attributeName='style' to='color:red'/>",
        "<animate attributeName='fill' values='red;url(//example.org/x)'/>",
    ] {
        let svg = format!("<svg><circle r='1'>{tag}</circle></svg>");
        assert_eq!(finished_artwork(&svg, "svg").status, "invalid_svg", "{tag}");
    }
}

#[test]
fn drawing_static_labels_preserve_animation_and_page_policy() {
    let finish = |answer: String, rule| {
        let mut item = Item {
            answer,
            status: "completed".into(),
            finish: Some("Stop".into()),
            ..Default::default()
        };
        drawing::finish(&mut item, rule);
        item
    };
    let page = labeled_page();
    let art = finish(page.clone(), "html").artwork.unwrap();
    for text in [
        "Content-Security-Policy",
        "default-src 'none'",
        "aria-labelledby=\"caption\"",
        "aria-describedby=\"hint\"",
        "aria-labelledby=\"scene-title scene-description\"",
        "aria-describedby=\"scene-description\"",
        "animateTransform",
        "href=\"#wheel\"",
    ] {
        assert!(art.contains(text), "{text}");
    }
    assert_eq!(finish(page.clone(), "svg").status, "wrong_format");
    for bad in [
        "aria-other='x'",
        "aria-labelledby='//example.org'",
        "onclick='x()'",
    ] {
        let answer = page.replace("aria-labelledby='caption'", bad);
        assert_eq!(finish(answer, "html").status, "invalid_html");
    }
}

#[test]
fn drawing_revalidates_only_complete_invalid_documents_without_rewriting_evidence() {
    let mut run: Run = serde_json::from_value(drawing_summary()).unwrap();
    run.verdict = "unknown".into();
    let submission = Submission {
        submission_id: String::new(),
        provider: run.provider.clone(),
        account_ids: vec![run.account_id.clone()],
        model: run.model.clone(),
        upstream_model: run.upstream_model.clone(),
        effort: None,
        parallel: 1,
    };
    let plan = Draft::drawing("draw")
        .unwrap()
        .assign(submission, Default::default());
    run.task_id = plan.submission_id.clone();
    let mut original = Task {
        plan,
        status: "completed".into(),
        run_id: Some(run.id.clone()),
        runs: vec![run],
        items: vec![Item {
            status: "invalid_html".into(),
            answer: labeled_page(),
            finish: Some("Stop".into()),
            ..Default::default()
        }],
    };
    for (format, answer) in [
        ("html", labeled_page()),
        ("html", responsive_page()),
        ("svg", LABELED_SVG.into()),
    ] {
        let mut task = original.clone();
        task.items[0].status = format!("invalid_{format}");
        task.items[0].answer = answer;
        task.plan.questions[0].rule = format.into();
        let before = serde_json::to_value(&task).unwrap();
        drawing::revalidate(&mut task);
        let preview = task.items[0].revalidated_artwork.as_ref().unwrap();
        assert_eq!(preview.format, format);
        assert!(preview.content.contains("animateTransform"));
        // 重新读入时不信任缓存的预览，仍必须从证据重新校验。
        let response = serde_json::to_value(&task).unwrap();
        assert_eq!(response["items"][0]["revalidatedArtwork"]["format"], format);
        let restored: Task = serde_json::from_value(response).unwrap();
        assert_eq!(serde_json::to_value(restored).unwrap(), before);
    }
    let rejected = |mut task: Task| {
        drawing::revalidate(&mut task);
        assert!(task.items[0].revalidated_artwork.is_none());
    };
    for status in ["failed", "running", "interrupted", "cancelled"] {
        let mut task = original.clone();
        task.runs[0].status = status.into();
        rejected(task);
    }
    for status in [
        "invalid_svg",
        "wrong_format",
        "invalid_artwork",
        "truncated",
        "failed",
    ] {
        let mut task = original.clone();
        task.items[0].status = status.into();
        rejected(task);
    }
    for reason in [None, Some("Length".into())] {
        let mut task = original.clone();
        task.items[0].finish = reason;
        rejected(task);
    }
    for rule in ["svg", "unexpected"] {
        let mut task = original.clone();
        task.plan.questions[0].rule = rule.into();
        rejected(task);
    }
    original.items[0].answer = labeled_page().replace("<figure ", "<figure onload='x()' ");
    rejected(original);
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
