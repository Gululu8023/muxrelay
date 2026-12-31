//! 管理员手动质量检测。只有绘图允许自定用户提示词，系统指令与评分规则由服务端确定。
mod cc;
mod drawing;
mod judge;
mod service;
mod timeout;
mod verdict;
use crate::model::AdminError;
use chrono::{DateTime, Utc};
use gateway_core::settings::QualityCheckTimeouts;
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub use service::QualityChecks;
use std::{path::Path, sync::Arc};

pub const VERSION: &str = "lmfpd-0.4.0/cc-b2c33ff/iq-dec7c5b/v1";

// 独立更新判分或绘图协议，避免让无关项目的历史基线和冻结题目失效。
fn version(module: &str) -> &'static str {
    match module {
        "iqbench" => "iq-dec7c5b/v3",
        "drawing" => "drawing/v2",
        _ => VERSION,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    #[default]
    Quick,
    Standard,
    Full,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Selection {
    pub provider: String,
    pub account_ids: Vec<String>,
    pub model: String,
    pub effort: Option<String>,
    pub module: String,
    /// 只对推理测试有意义，其他项目题量固定
    pub level: Level,
    /// 同一账号同时进行的题目数，只影响速度，不参与基线比较
    pub parallel: u32,
}
/// 绘图、内置题和复用题严格分开，避免将自定义提示词带进自动判分。
#[derive(Clone, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum DraftRequest {
    New {
        module: String,
        level: Level,
    },
    Drawing {
        module: Drawing,
        prompt: String,
        format: Option<DrawingFormat>,
    },
    Repeat {
        from: String,
    },
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Drawing {
    Drawing,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DrawingFormat {
    Auto,
    Html,
    Svg,
}
/// 提交已预览的题目，由此时才确定账号、模型与并发。
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Submission {
    pub submission_id: String,
    pub provider: String,
    pub account_ids: Vec<String>,
    pub model: String,
    pub upstream_model: String,
    pub effort: Option<String>,
    pub parallel: u32,
}
impl Submission {
    // 题目由预览 ID 唯一确定；剩余参数在首次提交后不得再绑定到另一批账号或模型。
    fn matches(&self, plan: &Plan) -> bool {
        let selection = &plan.selection;
        self.provider == selection.provider
            && self.account_ids == selection.account_ids
            && self.model == selection.model
            && self.upstream_model == plan.upstream_model
            && self.effort == selection.effort
            && self.parallel == selection.parallel
    }
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub submission_id: String,
    pub module: String,
    pub level: Level,
    pub version: String,
    pub seed: u32,
    pub questions: Vec<Question>,
    pub created_at: DateTime<Utc>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Question {
    pub module: String,
    pub id: String,
    pub system: String,
    pub prompt: String,
    pub expected: String,
    pub rule: String,
    pub count: Option<u64>,
    pub difficulty: Option<usize>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub submission_id: String,
    /// 在首次提交时固定。旧任务没有这项事实，历史读取时不回填当前配置。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeouts: Option<QualityCheckTimeouts>,
    pub selection: Selection,
    pub upstream_model: String,
    pub version: String,
    pub seed: u32,
    pub questions: Vec<Question>,
    pub created_at: DateTime<Utc>,
}
impl Draft {
    fn drawing(prompt: &str) -> Result<Self, AdminError> {
        Self::drawing_as(prompt, DrawingFormat::Auto)
    }
    fn drawing_as(prompt: &str, format: DrawingFormat) -> Result<Self, AdminError> {
        let prompt = prompt.trim();
        if !(1..=2000).contains(&prompt.chars().count())
            || prompt
                .chars()
                .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
        {
            return Err(AdminError::invalid(
                "绘图提示词须为 1 至 2000 个字符，不能含非法控制符",
            ));
        }
        let (rule, system) = drawing::instructions(format);
        Ok(Self {
            submission_id: uuid::Uuid::now_v7().to_string(),
            module: "drawing".into(),
            level: Level::Quick,
            version: version("drawing").into(),
            seed: 0,
            questions: vec![Question {
                module: "drawing".into(),
                id: "drawing".into(),
                system,
                prompt: prompt.to_owned(),
                expected: String::new(),
                rule: rule.into(),
                count: None,
                difficulty: None,
            }],
            created_at: Utc::now(),
        })
    }
    fn new(module: String, level: Level) -> Result<Self, AdminError> {
        let seed = uuid::Uuid::new_v4().as_u128() as u32;
        let questions = match module.as_str() {
            "dubias" => lmfpd::generate_challenges(3)
                .map_err(|_| AdminError::internal("无法生成指纹挑战"))?
                .into_iter()
                .map(|c| Question {
                    module: module.clone(),
                    id: c.id,
                    system: String::new(),
                    prompt: c.prompt,
                    expected: format!("{} 个整数", c.expected_count),
                    count: Some(c.expected_count),
                    difficulty: None,
                    rule: "lmfpd".into(),
                })
                .collect(),
            "ccfingerprint" => cc::questions(seed, level)?,
            "iqbench" => judge::iq_questions(seed),
            _ => return Err(AdminError::invalid("未知检测项目")),
        };
        Ok(Self {
            submission_id: uuid::Uuid::now_v7().to_string(),
            version: version(&module).into(),
            module,
            level,
            seed,
            questions,
            created_at: Utc::now(),
        })
    }
    /// 种子随题目保留，用来识别同一账号重复作答。判分规则随版本变化，旧版本的题目不能沿用。
    fn repeat(plan: Plan) -> Result<Self, AdminError> {
        if plan.version != version(&plan.selection.module) {
            return Err(AdminError::conflict("题目版本已更新，请更换题目"));
        }
        Ok(Self {
            submission_id: uuid::Uuid::now_v7().to_string(),
            module: plan.selection.module,
            level: plan.selection.level,
            version: plan.version,
            seed: plan.seed,
            questions: plan.questions,
            created_at: Utc::now(),
        })
    }
    fn assign(self, to: Submission, timeouts: QualityCheckTimeouts) -> Plan {
        Plan {
            submission_id: self.submission_id,
            timeouts: Some(timeouts),
            selection: Selection {
                provider: to.provider,
                account_ids: to.account_ids,
                model: to.model,
                effort: to.effort,
                module: self.module,
                level: self.level,
                parallel: to.parallel,
            },
            upstream_model: to.upstream_model,
            version: self.version,
            seed: self.seed,
            questions: self.questions,
            created_at: self.created_at,
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Grade {
    pub extracted: String,
    pub score: f64,
    pub max: f64,
    /// `correct`、`wrong`、`half`（盲取答案，得半分）或 `memorized`（套用经典原题答案）
    pub reason: String,
}
/// 稳定的失败分类。界面据此翻译，不直接展示上游原文。
#[derive(Clone, Serialize, Deserialize)]
pub struct Failure {
    pub code: String,
    pub status: Option<u16>,
    /// 限流预计恢复时间
    pub until: Option<DateTime<Utc>>,
}
/// 每次准入或发送的安全事实。等待期间与下一轮共用题号，重写当前题目时保留之前的依据。
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub send_state: String,
    pub elapsed_ms: u64,
    pub error: Option<Failure>,
    pub request: Option<Value>,
    pub decision: String,
    pub retry_in_ms: Option<u64>,
    pub waited_ms: Option<u64>,
}

#[derive(Clone, Serialize)]
pub struct Artwork {
    pub format: &'static str,
    pub content: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub index: usize,
    pub status: String,
    #[serde(default)]
    pub attempts: Vec<Attempt>,
    pub request: Option<Value>,
    pub answer: String,
    /// 只有正常终止并通过安全校验的绘图回答才有作品，与可见原文分开。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artwork: Option<String>,
    /// 仅对通过校验的作品标注实际文档类型，不能根据原始回答推测类型。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artwork_format: Option<String>,
    /// 只在读取详情时从原文重新校验生成。不能从历史证据反序列化为可信预览。
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub revalidated_artwork: Option<Artwork>,
    pub grade: Option<Grade>,
    pub error: Option<Failure>,
    pub elapsed_ms: u64,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub finish: Option<String>,
    pub response_model: Option<String>,
    pub diagnostic: Option<Value>,
}
/// 检测完成时的历史成绩快照，不随后续检测或清理变化
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PastScore {
    pub run_id: String,
    pub correct: usize,
    pub at: DateTime<Utc>,
}
/// 同条件的既有有效成绩，从新到旧
#[derive(Default, Deserialize)]
pub struct Past {
    /// 该账号已对同一套题取得过有效成绩
    pub repeated: bool,
    pub scores: Vec<PastScore>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub total: usize,
    pub valid: usize,
    pub correct: Option<usize>,
    pub baseline: Option<usize>,
    /// 最近至多 5 次可比成绩，从旧到新
    pub history: Vec<PastScore>,
    /// 指纹排名首位；样本不足时为空
    pub prediction: Option<String>,
    pub probability: Option<f64>,
    /// 目标型号在参考库中的名称；未收录或映射不唯一时为空
    pub target: Option<String>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    pub task_id: String,
    pub account_id: String,
    // 旧记录未必能匹配到原账号。缺失或 null 都留空，由页面回退到检测时的账号 ID。
    #[serde(default, deserialize_with = "stored_account_name")]
    pub account_name: String,
    pub provider: String,
    pub model: String,
    pub upstream_model: String,
    pub effort: Option<String>,
    pub level: Level,
    pub parallel: u32,
    pub version: String,
    pub module: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    pub seed: u32,
    /// 推理测试的同一套题只计一次成绩，重复作答照常得出结论，但不进入以后的参考成绩
    pub repeat: bool,
    pub bank_version: Option<String>,
    pub status: String,
    pub verdict: String,
    pub outcome: Option<Outcome>,
    pub fingerprint: Option<Value>,
    pub error: Option<Failure>,
    pub created_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub completed: usize,
    pub total: usize,
    // 工作缓冲仅供单账号判分。传输与持久化摘要时一律不序列化，按需另取一份证据。
    #[serde(skip)]
    pub items: Vec<Item>,
}

fn stored_account_name<'de, D: serde::Deserializer<'de>>(value: D) -> Result<String, D::Error> {
    Option::<String>::deserialize(value).map(Option::unwrap_or_default)
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub plan: Plan,
    pub status: String,
    pub runs: Vec<Run>,
    pub run_id: Option<String>,
    pub items: Vec<Item>,
}
#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct History {
    pub account_id: Option<String>,
    pub provider: Option<String>,
    pub module: Option<String>,
    /// 每个账号、模型和项目只取最近一次
    pub latest: Option<bool>,
    pub active: Option<bool>,
    pub offset: Option<u32>,
    pub limit: Option<u32>,
    pub search: Option<String>,
    /// 逗号分隔的结论，任一匹配
    pub verdict: Option<String>,
}
#[derive(Serialize, Deserialize)]
pub struct HistoryPage {
    pub items: Vec<Run>,
    pub total: i64,
    pub summary: std::collections::BTreeMap<String, i64>,
}

#[async_trait::async_trait]
pub trait QualityStore: Send + Sync {
    async fn interrupt(&self) -> Result<(), AdminError>;
    async fn create(&self, task: &Task) -> Result<bool, AdminError>;
    async fn task(&self, id: &str, run_id: Option<&str>) -> Result<Option<Task>, AdminError>;
    async fn history(&self, query: History) -> Result<HistoryPage, AdminError>;
    async fn past(&self, run: &Run) -> Result<Past, AdminError>;
    async fn save_run(&self, run: &Run) -> Result<(), AdminError>;
    async fn save_item(&self, run_id: &str, item: &Item) -> Result<(), AdminError>;
    async fn finish(&self, id: &str, status: &str) -> Result<String, AdminError>;
}

/// SDK 只读本地校验后的文件。Arc 保持运行中任务所见的排名器、模型表与版本一致。
pub struct Bank {
    pub version: String,
    pub models: Vec<String>,
    detector: lmfpd::Detector,
}
impl Bank {
    pub fn open(dir: &Path, version: String, models: Vec<String>) -> Result<Self, AdminError> {
        let detector = lmfpd::Detector::load(&lmfpd::LoadOptions {
            sources: vec![dir.to_string_lossy().into_owned()],
            ..Default::default()
        })
        .map_err(|_| AdminError::invalid("指纹库无法加载，请升级 MuxRelay"))?;
        if detector.built_at() != version {
            return Err(AdminError::invalid("指纹库版本不一致"));
        }
        Ok(Self {
            version,
            models,
            detector,
        })
    }
    /// 只接受唯一的版本标点差异，不按家族、前缀或相似度猜测别名。
    fn resolve(&self, model: &str) -> Option<&str> {
        let norm = |s: &str| s.to_ascii_lowercase().replace('.', "-");
        let mut matches = self.models.iter().filter(|m| norm(m) == norm(model));
        let target = matches.next()?;
        matches.next().is_none().then_some(target.as_str())
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BankAction {
    Check,
    Update,
    Rollback,
    Enable,
    Disable,
}
#[async_trait::async_trait]
pub trait BankManager: Send + Sync {
    fn current(&self) -> Arc<Bank>;
    fn status(&self) -> Value;
    async fn change(&self, action: BankAction) -> Result<Value, AdminError>;
}
pub type QualityPorts = (Arc<dyn QualityStore>, Arc<dyn BankManager>);

#[cfg(test)]
mod tests;
