use super::{AdminError, Bank, Outcome, Plan, QualityStore, Run};

pub(super) fn threshold(module: &str) -> usize {
    if module == "iqbench" { 2 } else { 3 }
}
pub(super) fn delta_verdict(module: &str, baseline: usize, correct: usize) -> &'static str {
    if baseline.saturating_sub(correct) >= threshold(module) {
        "retest"
    } else {
        "stable"
    }
}

pub(super) async fn conclude(
    store: &dyn QualityStore,
    run: &mut Run,
    plan: &Plan,
    bank: &Bank,
) -> Result<(), AdminError> {
    if run.module == "drawing" {
        // 只判断能否安全展示，绝不把“生成作品”解释为质量稳定或纳入成绩历史。
        run.verdict = match run.items.first() {
            Some(i) if i.status == "completed" && i.artwork.is_some() => "drawn",
            Some(i) if i.status == "failed" => "failed",
            _ => "unknown",
        }
        .into();
        return Ok(());
    }
    let mut outcome = Outcome {
        total: plan.questions.len(),
        ..Default::default()
    };
    let verdict = if run.module == "dubias" {
        fingerprint(run, plan, bank, &mut outcome)
    } else {
        compare(store, run, &mut outcome).await?
    };
    run.verdict = if outcome.valid == 0 && run.items.iter().any(|i| i.status == "failed") {
        "failed"
    } else {
        verdict
    }
    .into();
    run.outcome = Some(outcome);
    Ok(())
}

async fn compare(
    store: &dyn QualityStore,
    run: &mut Run,
    outcome: &mut Outcome,
) -> Result<&'static str, AdminError> {
    let grades = run
        .items
        .iter()
        .filter_map(|i| i.grade.as_ref())
        .collect::<Vec<_>>();
    let correct = grades.iter().filter(|g| g.score == g.max).count();
    outcome.valid = grades.len();
    outcome.correct = (outcome.valid != 0).then_some(correct);
    let past = store.past(run).await?;
    // 糖果测试的题目大多固定不变，重复作答本就是常态，只有推理测试需要保证每份成绩来自不同的题目。
    run.repeat = run.module == "ccfingerprint" && past.repeated;
    outcome.history = past.scores;
    outcome.history.reverse();
    let mut counts = outcome
        .history
        .iter()
        .map(|s| s.correct)
        .collect::<Vec<_>>();
    counts.sort_unstable();
    outcome.baseline = (counts.len() == 5).then(|| counts[2]);
    Ok(if outcome.valid != outcome.total {
        "unknown"
    } else {
        outcome
            .baseline
            .map_or("baseline", |base| delta_verdict(&run.module, base, correct))
    })
}

fn fingerprint(run: &mut Run, plan: &Plan, bank: &Bank, result: &mut Outcome) -> &'static str {
    let indices = plan
        .questions
        .iter()
        .enumerate()
        .filter_map(|(i, q)| q.count.map(|n| (i, n)))
        .collect::<Vec<_>>();
    let outputs = indices
        .iter()
        .map(|&(index, expected_count)| lmfpd::Output {
            expected_count,
            text: run
                .items
                .iter()
                .find(|i| i.index == index && i.status == "completed")
                .map(|i| i.answer.clone())
                .unwrap_or_default(),
        })
        .collect::<Vec<_>>();
    let Ok(analysis) = bank.detector.analyze(&outputs, false) else {
        return "unknown";
    };
    for (&(index, _), diagnostic) in indices.iter().zip(&analysis.diagnostics) {
        if let Some(item) = run.items.iter_mut().find(|i| i.index == index) {
            // SDK 的宽松预处理会清空过短回答、裁掉超额数字。另存裁切前数量和实际参与排名的样本。
            let parsed = lmfpd::parse_numbers(&item.answer);
            let kept = if diagnostic.accepted {
                diagnostic.parsed_numbers.min(parsed.len())
            } else {
                0
            };
            item.diagnostic = Some(serde_json::json!({
                "parsed_numbers":parsed.len(),"accepted":diagnostic.accepted,
                "minimum_numbers":diagnostic.minimum_numbers,
                "used_numbers":&parsed[..kept],"sdk":diagnostic
            }));
            if !diagnostic.accepted && item.status == "completed" {
                item.status = "unscorable".into();
            }
        }
    }
    result.valid = analysis.used_outputs;
    run.fingerprint = serde_json::to_value(&analysis).ok();
    // 0.4.0 的 evidence.insufficient 是排名器固定标签；实际样本门限由 decision 与 used_outputs 给出。
    if analysis.decision != lmfpd::Decision::Scored
        || analysis.used_outputs != 3
        || analysis.probability.is_none()
    {
        return "unknown";
    }
    result.probability = analysis.probability;
    result.target = bank.resolve(&run.upstream_model).map(str::to_owned);
    let verdict = match &result.target {
        None => "unknown",
        Some(target) if *target == analysis.prediction => "stable",
        Some(_) => "retest",
    };
    result.prediction = Some(analysis.prediction);
    verdict
}
