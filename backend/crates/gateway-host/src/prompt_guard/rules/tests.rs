use super::*;

/// 保留已有典型表达的匹配约束，内置规则变更不能破坏这些已校验用例。
/// 样例随后端保存，迁出工程后编译不依赖前端或原型目录。
#[test]
fn rule_examples_match_their_builtin_rules() {
    let examples: BTreeMap<String, Vec<String>> =
        serde_json::from_str(include_str!("examples.json")).expect("rule examples");
    let rules = Rules::new().expect("builtin rules");
    for (id, texts) in &examples {
        let rule = rules
            .rules
            .iter()
            .find(|rule| rule.data.name == *id)
            .unwrap_or_else(|| panic!("unknown rule {id}"));
        for example in texts {
            let text = normalize(example);
            assert!(
                rule.pattern.is_match(&text)
                    && rule.all.iter().all(|r| r.is_match(&text))
                    && (rule.alternatives.is_empty() || any(&rule.alternatives, &text))
                    && !any(&rule.exclude, &text),
                "{id} does not match example {example:?}"
            );
        }
    }
}
