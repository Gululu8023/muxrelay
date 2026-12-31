//! CCFingerprint IQ v1 (b2c33ff), MIT. See licenses/ccfingerprint.
//! 种子按题目 ID 拆分。随机调用的次序也是题库版本的一部分，跨批定位时不能重新洗牌。
use super::{Level, Question};
use crate::model::AdminError;
use chrono::{Datelike, Days, NaiveDate};
use std::fmt::Write;

pub(super) struct Random(pub u32);
impl Random {
    fn for_task(seed: u32, id: &str) -> Self {
        Self(format!("{seed}|{id}").bytes().fold(2166136261u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(16777619)
        }))
    }
    pub(super) fn number(&mut self, lo: usize, hi: usize) -> usize {
        self.0 = self.0.wrapping_add(0x6d2b79f5);
        let mut t = (self.0 ^ (self.0 >> 15)).wrapping_mul(1 | self.0);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t));
        lo + ((u64::from(t ^ (t >> 14)) * (hi - lo + 1) as u64) >> 32) as usize
    }
    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.number(0, items.len() - 1)]
    }
    fn digits(&mut self, n: usize) -> u64 {
        (1..n).fold(self.number(1, 9) as u64, |v, _| {
            v * 10 + self.number(0, 9) as u64
        })
    }
}

const QUICK: &[(&str, usize)] = &[
    ("mul", 2),
    ("mul", 3),
    ("letters", 3),
    ("listops", 3),
    ("modpow", 2),
    ("crt", 3),
    ("code", 3),
    ("knights", 3),
    ("inclusion", 2),
    ("sorting", 3),
    ("base", 3),
    ("dates", 2),
];
const STANDARD: &[(&str, usize)] = &[
    ("mul", 1),
    ("mul", 2),
    ("mul", 3),
    ("letters", 1),
    ("letters", 2),
    ("letters", 3),
    ("listops", 1),
    ("listops", 2),
    ("listops", 3),
    ("modpow", 2),
    ("crt", 3),
    ("code", 1),
    ("code", 2),
    ("code", 3),
    ("knights", 2),
    ("knights", 3),
    ("dates", 1),
    ("dates", 2),
    ("inclusion", 2),
    ("sorting", 2),
    ("sorting", 3),
    ("base", 2),
    ("base", 3),
];
pub(super) const NAMES: [&str; 6] = ["Ann", "Ben", "Cyd", "Dee", "Eli", "Fay"];
pub(super) const WEEK: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const ZH: [&str; 7] = [
    "星期日",
    "星期一",
    "星期二",
    "星期三",
    "星期四",
    "星期五",
    "星期六",
];
pub(super) fn questions(seed: u32, level: Level) -> Result<Vec<Question>, AdminError> {
    let specs = if level == Level::Quick {
        QUICK
    } else {
        STANDARD
    };
    let copies = if level == Level::Full { 2 } else { 1 };
    let mut out = Vec::new();
    for copy in 1..=copies {
        for &(kind, difficulty) in specs {
            let mut id = format!("{kind}-L{difficulty}");
            if copies > 1 {
                let _ = write!(id, "-{copy}");
            }
            let (prompt, expected, rule) =
                generate(kind, difficulty, &mut Random::for_task(seed, &id))?;
            out.push(Question{module:"ccfingerprint".into(), id,difficulty:Some(difficulty),
                system:"这是一次模型能力检测。不要使用任何工具、代码执行或搜索，只靠你自己的推理。可以写出推理过程，但最后必须单独一行写 \"ANSWER: <答案>\"。".into(),
                prompt:format!("{prompt}\n\n最后单独一行写 ANSWER: <答案>"),expected,rule:rule.into(),count:None});
        }
    }
    Ok(out)
}

fn generate(
    kind: &str,
    l: usize,
    r: &mut Random,
) -> Result<(String, String, &'static str), AdminError> {
    Ok(match kind {
        "mul" => {
            let (n, m) = [(3, 3), (5, 4), (9, 8)][l - 1];
            let (a, b) = (r.digits(n), r.digits(m));
            (
                format!("计算 {a} × {b} 的精确值。"),
                (a * b).to_string(),
                "int",
            )
        }
        "letters" => {
            let s: String = (0..[30, 70, 150][l - 1])
                .map(|_| char::from(r.pick(b"aeorstln")))
                .collect();
            let c = char::from(r.pick(b"eorst"));
            let shown = if l == 1 {
                (0..30)
                    .step_by(5)
                    .map(|p| &s[p..p + 5])
                    .collect::<Vec<_>>()
                    .join(" ")
            } else {
                s.clone()
            };
            (
                format!("下面这串字符里，字母 \"{c}\" 一共出现了多少次？\n{shown}"),
                s.matches(c).count().to_string(),
                "int",
            )
        }
        "listops" => list_ops(l, r),
        "modpow" => {
            let (a, b, m) = (
                r.number(3, 47),
                r.number(25, 90),
                r.pick(&[
                    97, 101, 103, 107, 109, 113, 127, 131, 137, 139, 149, 151, 157,
                ]),
            );
            let answer = (0..b).fold(1, |x, _| x * a % m);
            (
                format!("计算 {a}^{b} mod {m}（即 {a} 的 {b} 次方除以 {m} 的余数）。"),
                answer.to_string(),
                "int",
            )
        }
        "crt" => {
            let [a, b, c] = loop {
                let [a, b, c] = [r.number(7, 23), r.number(7, 23), r.number(7, 23)];
                if (2..=23).all(|n| [a, b, c].iter().filter(|&&x| x % n == 0).count() <= 1) {
                    break [a, b, c];
                }
            };
            let (x, y, z) = (r.number(1, a - 1), r.number(1, b - 1), r.number(1, c - 1));
            let answer = (1..=a * b * c)
                .find(|n| n % a == x && n % b == y && n % c == z)
                .expect("coprime moduli");
            (
                format!(
                    "求最小的正整数 n，使 n 除以 {a} 余 {x}、除以 {b} 余 {y}、除以 {c} 余 {z}。"
                ),
                answer.to_string(),
                "int",
            )
        }
        "code" => {
            let n = [4, 9, 20][l - 1];
            let (mut x, mut y, m, c) = (
                r.number(2, 60),
                r.number(1, 30),
                r.number(500, 1999),
                r.number(11, 97),
            );
            let prompt = format!(
                "不运行代码，推算下面这段 Python 输出的数字。\n\x60\x60\x60python\nx, y = {x}, {y}\nfor i in range({n}):\n    if x % 3 == 0:\n        x = x // 3 + y\n    else:\n        x = (x * 2 + i) % {m}\n    y = (y + x) % {c}\nprint(x * 1000 + y)\n\x60\x60\x60"
            );
            for i in 0..n {
                x = if x.is_multiple_of(3) {
                    x / 3 + y
                } else {
                    (x * 2 + i) % m
                };
                y = (y + x) % c;
            }
            (prompt, (x * 1000 + y).to_string(), "int")
        }
        "knights" => knights(l, r)?,
        "dates" => {
            let base =
                NaiveDate::from_ymd_opt(2024, 1, 1).unwrap() + Days::new(r.number(0, 1500) as u64);
            if l == 1 {
                let d = Days::new(r.number(20, 220) as u64);
                let target = if r.number(0, 1) == 0 {
                    base - d
                } else {
                    base + d
                };
                (
                    format!(
                        "已知 {base} 是{}，那么 {target} 是星期几？",
                        ZH[base.weekday().num_days_from_sunday() as usize]
                    ),
                    WEEK[target.weekday().num_days_from_sunday() as usize].into(),
                    "weekday",
                )
            } else {
                let d = r.number(700, 2600);
                (
                    format!(
                        "{} 比 {base} 晚多少天？（即两个日期相减的天数，按公历，含闰年）",
                        base + Days::new(d as u64)
                    ),
                    d.to_string(),
                    "int",
                )
            }
        }
        "inclusion" => {
            let n = r.number(2000, 9999);
            let mut items = [3, 4, 5, 6, 7, 9, 11, 13];
            for i in (1..items.len()).rev() {
                items.swap(i, r.number(0, i));
            }
            let [a, b, c, ..] = items;
            let answer = (1..=n)
                .filter(|i| (i % a == 0 || i % b == 0) && i % c != 0)
                .count();
            (
                format!(
                    "在 1 到 {n}（含）之间，能被 {a} 或 {b} 整除、但不能被 {c} 整除的整数有多少个？"
                ),
                answer.to_string(),
                "int",
            )
        }
        "sorting" => {
            let mut words = Vec::new();
            while words.len() < if l == 2 { 12 } else { 20 } {
                let word: String = (0..r.number(1, l + 2))
                    .map(|_| {
                        r.pick(&[
                            "ka", "lo", "mi", "ne", "ru", "so", "ta", "vi", "ze", "po", "qu", "da",
                            "fe", "gi", "ho", "bu", "xe", "wo", "ly", "ce",
                        ])
                    })
                    .collect();
                if !words.contains(&word) {
                    words.push(word);
                }
            }
            let shown = words.join(" ");
            let (k, prompt) = if l == 2 {
                let k = r.number(3, 10);
                words.sort();
                (
                    k,
                    format!(
                        "把下面这些词按字母顺序（a→z）排序，排在第 {k} 位的是哪个词？\n{shown}"
                    ),
                )
            } else {
                let k = r.number(4, 17);
                words.sort_by(|a, b| a.len().cmp(&b.len()).then_with(|| b.cmp(a)));
                (
                    k,
                    format!(
                        "把下面这些词先按长度从短到长排序，长度相同的按字母倒序（z→a）排。排在第 {k} 位的是哪个词？\n{shown}"
                    ),
                )
            };
            (prompt, words[k - 1].clone(), "exact")
        }
        "base" if l == 2 => {
            let n = r.number(20000, 999999);
            (
                format!("把十进制数 {n} 转换成七进制。"),
                radix(n, 7),
                "exact",
            )
        }
        "base" => {
            let n = r.number(300000, 2900000);
            (
                format!("把十二进制数 {}（A=10，B=11）转换成五进制。", radix(n, 12)),
                radix(n, 5),
                "exact",
            )
        }
        _ => unreachable!("static task kind"),
    })
}
fn radix(mut n: usize, b: usize) -> String {
    let mut digits = Vec::new();
    while n > 0 {
        digits.push(char::from(b"0123456789AB"[n % b]));
        n /= b;
    }
    digits.into_iter().rev().collect()
}
fn list_ops(l: usize, r: &mut Random) -> (String, String, &'static str) {
    let mut a: Vec<_> = (0..6).map(|_| r.number(1, 99)).collect();
    let mut prompt = format!(
        "列表初始为 {a:?}，位置从 1 开始计数。依次执行下列操作后，列表是什么？答案按 [a, b, c] 的格式写。"
    );
    for i in 1..=[5, 12, 25][l - 1] {
        let n = a.len();
        let op = match if n > 3 {
            r.number(0, 6)
        } else {
            r.pick(&[0, 5, 4, 3])
        } {
            0 => {
                let x = r.number(1, 99);
                a.push(x);
                format!("在末尾追加 {x}")
            }
            1 => {
                a.remove(0);
                "删除第一个元素".into()
            }
            2 => {
                a.pop();
                "删除最后一个元素".into()
            }
            3 => {
                let (x, mut y) = (r.number(1, n), r.number(1, n));
                if x == y {
                    y = y % n + 1;
                }
                a.swap(x - 1, y - 1);
                format!("交换第 {x} 个和第 {y} 个元素")
            }
            4 => {
                a.reverse();
                "把整个列表反转".into()
            }
            5 => {
                let x = r.number(1, 99);
                let p = r.number(1, n + 1);
                a.insert(p - 1, x);
                format!("在第 {p} 个位置插入 {x}（原来该位置及之后的元素后移）")
            }
            _ => {
                let k = r.number(1, n - 1);
                a.rotate_left(k);
                format!("整体向左循环移动 {k} 位（前 {k} 个元素移到末尾）")
            }
        };
        let _ = write!(prompt, "\n{i}. {op}");
    }
    (prompt, format!("{a:?}"), "list")
}
fn knights(l: usize, r: &mut Random) -> Result<(String, String, &'static str), AdminError> {
    let n = if l == 2 { 3 } else { 5 };
    let names = &NAMES[..n];
    for _ in 0..2000 {
        let mut prompt = format!(
            "岛上每个人要么是骑士（只说真话），要么是无赖（只说假话）。有 {n} 个人：{}。",
            names.join("、")
        );
        let mut solutions: Vec<u32> = (0..1 << n).collect();
        for (i, speaker) in names.iter().enumerate() {
            let others: Vec<_> = (0..n).filter(|&v| v != i).collect();
            let (a, mut b) = (r.pick(&others), r.pick(&others));
            if a == b {
                b = if others[0] == a { others[1] } else { others[0] };
            }
            let kind = r.number(0, 4);
            let count = if kind == 4 { r.number(1, n - 1) } else { 0 };
            let (x, y) = (names[a], names[b]);
            let statement = match kind {
                0 => format!("{x} 是骑士。"),
                1 => format!("{x} 是无赖。"),
                2 => format!("{x} 和 {y} 是同一类人。"),
                3 => format!("{x} 和 {y} 之中至少有一个是无赖。"),
                _ => format!("我们 {n} 人中恰好有 {count} 个骑士。"),
            };
            let _ = write!(prompt, "\n{speaker} 说：\"{statement}\"");
            solutions.retain(|mask| {
                let is = |k: usize| mask & (1u32 << k) != 0;
                is(i)
                    == match kind {
                        0 => is(a),
                        1 => !is(a),
                        2 => is(a) == is(b),
                        3 => !is(a) || !is(b),
                        _ => mask.count_ones() as usize == count,
                    }
            });
        }
        if let [m] = solutions.as_slice() {
            let answer = names
                .iter()
                .enumerate()
                .filter_map(|(i, &name)| (m & (1 << i) != 0).then_some(name))
                .collect::<Vec<_>>()
                .join(", ");
            prompt.push_str("\n谁是骑士？列出所有骑士的名字，用逗号分隔；如果没有骑士，写 none。");
            return Ok((
                prompt,
                if answer.is_empty() {
                    "none".into()
                } else {
                    answer
                },
                "set",
            ));
        }
    }
    Err(AdminError::internal("无法生成唯一解"))
}
