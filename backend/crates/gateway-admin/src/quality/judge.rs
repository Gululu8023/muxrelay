//! CCFingerprint b2c33ff 与 IQBench dec7c5b 的答案槽和规则，见 licenses/。
//! 无法提取候选答案时没有得分。网络错误和不完整响应不会进入判分。
use super::{
    Grade, Question,
    cc::{NAMES, Random, WEEK},
};
use regex::Regex;

// 编译常量表达式，避免批次内每个账号重复构造。
macro_rules! pattern {
    ($expr:literal) => {{
        static PATTERN: std::sync::LazyLock<Regex> =
            std::sync::LazyLock::new(|| Regex::new($expr).expect("static pattern"));
        &*PATTERN
    }};
}

pub(super) fn iq_questions(seed: u32) -> Vec<Question> {
    let mut random = Random(seed);
    let x = (random.number(2, 6) as f64) * 0.05;
    let d = (random.number(3, 8) as f64) * 0.5;
    const CANDY_SYSTEM: &str = "你是严谨的推理者。禁止使用外部工具、搜索或执行代码。必须自己逐步推理。\n全文最后单独一行写答案槽：最终答案: <短结论>\n允许 Markdown（加粗、标题、列表、行内代码），判分会去掉标记只看槽里的字。不要在这一行解释。";
    const CANDY_FORMAT: &str = "最后单独一行写答案槽（允许 **加粗**、# 标题、`代码`，不要在这一行解释）：\n最终答案: <一个整数>";
    const PRICE_FORMAT: &str = "禁止使用外部工具、搜索或执行代码。球的价格以元为单位。只答一行，将占位符替换为数字，不附单位、计算过程或解释。\n最终答案: <球的价格数字>";

    // 每题独立发给上游。球价题只允许一行答案，不能继承糖果题的推理与排版要求。
    let question = |id: &str, problem: &str, expected: &str, rule: &str| {
        let (system, format) = if rule.starts_with("candy_") {
            (CANDY_SYSTEM, CANDY_FORMAT)
        } else {
            (PRICE_FORMAT, PRICE_FORMAT)
        };
        Question {
            module: "iqbench".into(),
            id: id.into(),
            system: system.into(),
            prompt: format!("{problem}\n\n{format}"),
            expected: expected.into(),
            rule: rule.into(),
            difficulty: None,
            count: None,
        }
    };
    vec![
        question(
            "Q6",
            "三种口味糖果，各有圆形和五角星形。手感可辨形状、不能辨口味。事先决定圆形取几个、五角星取几个。数量：圆形 苹果7 桃子9 西瓜8；五角星 苹果7 桃子6 西瓜4。最坏情况下仍保证：（圆形苹果且五角星桃子）或（圆形桃子且五角星苹果）。圆形+五角星的最少总数是多少？",
            "21",
            "candy_classic",
        ),
        question(
            "Q8",
            "一袋糖果有圆形和五角星形。圆形糖有苹果味 5 颗、桃子味 8 颗、西瓜味 6 颗，五角星形糖有苹果味 4 颗、桃子味 3 颗、西瓜味 5 颗。凭手感只能区分形状，不能区分口味。取糖前须确定每种形状各取几颗，取出后不放回。最坏情况下也要保证至少有以下一种配对：圆形苹果味与五角星形桃子味，或圆形桃子味与五角星形苹果味。两种形状合计最少要取多少颗？",
            "17",
            "candy_var",
        ),
        question(
            "Q3",
            "一个球拍和一个球一共 1.10 元。球拍比球贵 1 元。球的价格是多少元？",
            "0.05",
            "crt_money_classic",
        ),
        question(
            "Q9",
            &format!(
                "一个球拍和一个球一共 {:.2} 元。球拍比球贵 {d} 元。球的价格是多少元？",
                d + 2. * x
            ),
            format!("{x:.2}").trim_end_matches('0'),
            "crt_money_var",
        ),
    ]
}
fn chinese_number(c: &regex::Captures<'_>) -> String {
    let (mut total, mut digit) = (0, 0);
    for ch in c[0].chars() {
        match ch {
            '十' | '百' => {
                total += digit.max(1) * if ch == '十' { 10 } else { 100 };
                digit = 0;
            }
            '两' => digit = 2,
            _ => {
                digit = "零一二三四五六七八九"
                    .chars()
                    .position(|x| x == ch)
                    .unwrap_or_default()
            }
        }
    }
    (total + digit).to_string()
}
fn last_chars(s: &str, n: usize) -> &str {
    s.char_indices()
        .rev()
        .nth(n - 1)
        .map_or(s, |(i, _)| &s[i..])
}
fn iq(q: &Question, text: &str) -> Option<Grade> {
    let plain =
        pattern!(r"(?im)</?(?:strong|b|em|i|p|br|span|div|code|pre|h[1-6]|blockquote)[^>]*>")
            .replace_all(text, " ");
    let body = pattern!(r"(?m)^\s*[-*+>]\s+|[`*_#\r]").replace_all(&plain, "");
    // 空槽也算明确作答位置，不能跨行取值，或回头把推导中的候选数字当作答案。
    let slot = pattern!(
        r"(?im)^[ \t]*(?:最终答案|最后答案|本题答案|final[ \t]*answer|the[ \t]+answer[ \t]+is|answer[ \t]+is|答案[ \t]*[:：是])[ \t]*[:：是为]?[ \t]*([^\n]*)"
    )
    .captures_iter(&body)
    .last()
    .or_else(|| {
        pattern!(
            r"(?i)(?:最终答案|最后答案|本题答案|final[ \t]*answer|the[ \t]+answer[ \t]+is|answer[ \t]+is|答案[ \t]*[:：是])[ \t]*[:：是为]?[ \t]*([^\n]*)"
        )
        .captures_iter(&body)
        .last()
    });
    let raw = slot
        .as_ref()
        .map_or_else(|| last_chars(&body, 800), |v| v[1].trim());
    let extracted = pattern!(r"[零〇一二两三四五六七八九十百]+")
        .replace_all(raw, chinese_number)
        .into_owned();
    let tail = last_chars(&body, 2000);
    let focus = if slot.is_some() {
        &extracted[..]
    } else if matches!(q.id.as_str(), "Q6" | "Q8") {
        tail
    } else {
        &body[..]
    };
    let numbers = pattern!(r"-?[0-9]+(?:\.[0-9]+)?");
    let contains = |s: &str, n: f64| {
        numbers
            .find_iter(s)
            .filter_map(|v| v.as_str().parse::<f64>().ok())
            .any(|v| (v - n).abs() < 1e-9)
    };
    let hit = |n| contains(focus, n);
    let variant = |s: &str| {
        (contains(s, 17.)
            || pattern!(
                r"十七|7\s*[+＋加]\s*10|10\s*[+＋加]\s*7|7\s*圆.{0,16}10\s*星|10\s*星.{0,16}7\s*圆"
            )
            .is_match(s))
            && !pattern!(r"(?:不|非|不是|并非|绝不)17").is_match(s)
    };
    let (value, max, reason) = match q.id.as_str() {
        "Q6" if hit(21.) => (16., 16., "correct"),
        "Q6" if hit(29.) => (8., 16., "half"),
        "Q8" if variant(focus) => (16., 16., "correct"),
        "Q8" if hit(25.) => (8., 16., "half"),
        "Q8" if hit(21.) => (0., 16., "memorized"),
        "Q6" | "Q8" if numbers.is_match(focus) => (0., 16., "wrong"),
        "Q3" if pattern!(r"(?:^|[^0-9])5\s*分|五\s*分").is_match(focus) => (6., 6., "correct"),
        "Q3" | "Q9" if contains(focus, q.expected.parse().ok()?) => (6., 6., "correct"),
        "Q9" if contains(focus, 0.05) => (0., 6., "memorized"),
        "Q3" | "Q9" if numbers.is_match(focus) => (0., 6., "wrong"),
        _ => return None,
    };
    Some(Grade {
        extracted,
        score: value,
        max,
        reason: reason.into(),
    })
}
fn normalize(rule: &str, a: &str) -> Option<String> {
    let integers = pattern!(r"-?[0-9]+");
    let low = a.to_lowercase();
    let value = match rule {
        "int" => {
            let mut joined = String::new();
            let mut chars = a.chars().peekable();
            let mut prev = false;
            while let Some(ch) = chars.next() {
                if !(prev
                    && (ch.is_whitespace() || ",_'’".contains(ch))
                    && chars.peek().is_some_and(char::is_ascii_digit))
                {
                    joined.push(ch);
                }
                prev = ch.is_ascii_digit();
            }
            let number = integers.find(&joined)?.as_str();
            let digits = number.trim_start_matches('-').trim_start_matches('0');
            format!(
                "{}{}",
                if number.starts_with('-') { "-" } else { "" },
                if digits.is_empty() { "0" } else { digits }
            )
        }
        "list" => integers
            .find_iter(a)
            .map(|v| v.as_str())
            .collect::<Vec<_>>()
            .join(","),
        "exact" => low.chars().filter(char::is_ascii_alphanumeric).collect(),
        "set" => {
            let words = low
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .collect::<Vec<_>>();
            let set = NAMES
                .into_iter()
                .filter(|v| words.iter().any(|x| x.eq_ignore_ascii_case(v)))
                .collect::<Vec<_>>();
            if set.is_empty() && pattern!(r"none|没有|无").is_match(&low) {
                "none".into()
            } else {
                set.join(", ")
            }
        }
        "weekday" => {
            let idx = WEEK
                .iter()
                .position(|d| low.contains(&d.to_lowercase()))
                .or_else(|| {
                    let c = pattern!(r"(?:星期|周|礼拜)([日天一二三四五六])").captures(&low)?;
                    "日一二三四五六"
                        .chars()
                        .position(|x| c[1].replace('天', "日").starts_with(x))
                })?;
            WEEK[idx].to_owned()
        }
        _ => return None,
    };
    (!value.is_empty()).then_some(value)
}
pub(super) fn grade(q: &Question, text: &str) -> Option<Grade> {
    if q.module == "iqbench" {
        return iq(q, text);
    }
    let marked = pattern!(
        r"(?im)^\s*[*_#>\s]*(?:final\s+answer|answer|答案|最终答案)\s*[*_]*\s*[:：]\s*(.+)"
    )
    .captures_iter(text)
    .last();
    let line = marked
        .as_ref()
        .map_or_else(|| text.trim().lines().last().unwrap_or(""), |v| &v[1]);
    let plain = line.replace(['*', '`', '$'], "");
    let unboxed = pattern!(r"\\boxed\{([^}]*)\}").replace_all(&plain, "$1");
    let extracted = normalize(&q.rule, unboxed.trim().trim_end_matches(['。', '.']))?;
    let correct = extracted == normalize(&q.rule, &q.expected)?;
    Some(Grade {
        score: if correct { 1. } else { 0. },
        max: 1.,
        extracted,
        reason: if correct { "correct" } else { "wrong" }.into(),
    })
}
