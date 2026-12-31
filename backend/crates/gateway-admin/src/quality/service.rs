use super::*;
use crate::ports::{
    provider::ProviderAdminRegistry,
    store::{AccountRuntimeStore, AccountStore},
};
use futures::{FutureExt, StreamExt, stream};
use gateway_core::{
    account::{AccountErrorReason, AccountStatus, AccountStatusProjection, ProviderAccountId},
    engine::probe::{
        AccountProbe, AccountProbeError, AccountProbeRequest, AccountProbeTarget, ProbeEvent,
        ProbeRetry, QUALITY_CHECK_MAX_PARALLEL,
    },
    error::{GatewayErrorKind, ProviderErrorKind},
    identity::ProviderKind,
    lifecycle::CancellationToken,
    routing::{PublicModelId, RuntimeSnapshot, UpstreamModelId, snapshot::QualityModelRejection},
    runtime::RuntimeSnapshotHandle,
    upstream::UpstreamSendState,
};
use serde_json::json;
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
    time::{Duration, Instant},
};
use tokio::sync::{Semaphore, broadcast};

#[cfg(test)]
mod tests;

const ACCOUNTS_AT_ONCE: usize = 3;
const RETRIES: u32 = 2;
/// 更久的冷却不占着检测名额等待，直接结束并告知恢复时间
const MAX_RETRY_WAIT: Duration = Duration::from_secs(60);

pub struct QualityChecks {
    pub bank: Arc<dyn BankManager>,
    pub store: Arc<dyn QualityStore>,
    providers: ProviderAdminRegistry,
    snapshots: RuntimeSnapshotHandle,
    accounts: Arc<dyn AccountStore>,
    runtime: Arc<dyn AccountRuntimeStore>,
    probe: Arc<dyn AccountProbe>,
    drafts: Mutex<HashMap<String, Preview>>,
    active: Mutex<HashMap<String, Arc<Live>>>,
    slots: Semaphore,
    /// 同一账号跨批次依次检测，先提交先执行
    turns: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}
struct Preview {
    draft: Draft,
    gate: Arc<tokio::sync::Mutex<()>>,
}
struct Live {
    cancel: CancellationToken,
    events: broadcast::Sender<Value>,
    /// 正在接收的回答，按检测与题号索引
    pending: Mutex<HashMap<(String, usize), Item>>,
}
fn provider(name: &str) -> Result<ProviderKind, AdminError> {
    if !matches!(name, "openai" | "anthropic") {
        return Err(AdminError::invalid("不支持的平台"));
    }
    ProviderKind::new(name).map_err(|_| AdminError::invalid("平台无效"))
}
fn unavailable() -> AdminError {
    AdminError::unavailable("账号状态或模型目录暂不可用")
}
struct Refusal {
    error: AdminError,
    code: &'static str,
    until: Option<DateTime<Utc>>,
}
impl From<AdminError> for Refusal {
    fn from(error: AdminError) -> Self {
        let code = if error.kind() == crate::model::AdminErrorKind::Unavailable {
            "service_unavailable"
        } else {
            "invalid_request"
        };
        Self {
            error,
            code,
            until: None,
        }
    }
}
impl Refusal {
    fn invalid(code: &'static str, message: &'static str) -> Self {
        Self {
            error: AdminError::invalid(message),
            code,
            until: None,
        }
    }

    fn missing_account() -> Self {
        Self::invalid("account_missing", "检测账号不存在")
    }

    fn invalid_model() -> Self {
        Self::invalid("model_unavailable", "检测模型不可用")
    }

    fn from_model(reason: QualityModelRejection) -> Self {
        match reason {
            QualityModelRejection::MissingAccountScope => {
                Self::invalid("scope_unavailable", "当前平台路由快照中缺少该账号")
            }
            QualityModelRejection::ModelRestricted => {
                Self::invalid("model_restricted", "账号模型访问策略不允许使用所选模型")
            }
            QualityModelRejection::ModelUnavailable => Self::invalid_model(),
        }
    }

    fn from_status(projection: &AccountStatusProjection) -> Option<Self> {
        use AccountErrorReason as Reason;
        let (code, message) = match projection.status {
            AccountStatus::Normal => return None,
            AccountStatus::Disabled => ("account_disabled", "账号已停用"),
            AccountStatus::Error => match projection.error_reason {
                Some(Reason::AccountBanned) => ("account_banned", "账号已被封禁"),
                Some(Reason::AccountUnverified) => ("account_unverified", "账号尚未验证"),
                Some(
                    Reason::AccessTokenExpired
                    | Reason::CredentialExpired
                    | Reason::CredentialInvalid,
                ) => ("credential_invalid", "账号凭据已过期或失效"),
                None => ("account_unavailable", "账号状态异常"),
            },
            AccountStatus::QuotaPaused => ("quota_paused", "账号已按额度策略暂停"),
            AccountStatus::QuotaExhausted => ("quota_exhausted", "账号额度已用尽"),
            AccountStatus::RateLimited => {
                let mut error = Self::invalid("cooldown", "账号正在冷却中");
                error.until = projection.cooldown.map(|cooldown| cooldown.until.into());
                return Some(error);
            }
        };
        Some(Self::invalid(code, message))
    }

    fn mapping_changed() -> Self {
        Self {
            error: AdminError::conflict("模型映射已变化，请重新选择检测对象"),
            code: "mapping_changed",
            until: None,
        }
    }

    fn into_failure(self) -> Failure {
        Failure {
            code: self.code.into(),
            status: None,
            until: self.until,
        }
    }
}
/// 只区分用户能据此处理的原因，不影响重试判断。
pub(super) fn classify(error: &AccountProbeError) -> Failure {
    use {GatewayErrorKind as Gateway, ProviderErrorKind as Provider};
    if let Some(reason) = error.quality_rejection() {
        return Refusal::from_model(reason).into_failure();
    }
    // 读到状态行不代表取得完整拒绝。客户端响应可能是恢复投影，不能覆盖上游观测，
    // 也不能把读取响应体失败的传输错误改判成限流或权限错误。
    let status = error.upstream_status();
    let response = error.upstream_response().map(|r| r.status());
    let confirmed = response.filter(|&value| Some(value) == status);
    let unsent = error.send_state() == Some(UpstreamSendState::NotSent);
    let code = match (error.provider_kind(), error.kind(), confirmed) {
        (Some(Provider::QuotaExhausted), ..) | (_, Gateway::AccountPoolQuotaExhausted, _) => {
            "quota_exhausted"
        }
        (_, Gateway::RateLimited, _) | (.., Some(429)) => "rate_limited",
        // 403、上游正文和错误消息都不能单独证明模型被拒绝。
        (Some(Provider::Unsupported), ..)
            if matches!(status, None | Some(400 | 403 | 404))
                && response == confirmed
                && error.send_state() == Some(UpstreamSendState::Sent)
                && error.has_upstream_code("model_not_found") =>
        {
            "upstream_model_rejected"
        }
        (Some(Provider::Unauthorized), ..) | (.., Some(401)) => "unauthorized",
        (Some(Provider::PermissionDenied), ..) | (.., Some(403)) => "forbidden",
        _ if error.proxy_hint().is_some() => "proxy",
        (
            _,
            Gateway::AccountCapacityUnavailable
            | Gateway::ConcurrencyQueueFull
            | Gateway::ConcurrencyQueueTimeout,
            _,
        ) => "account_busy",
        (Some(Provider::NoEligibleAccount | Provider::AccountPoolUnavailable), ..)
        | (_, Gateway::AccountPoolUnavailable, _) => "selection_failed",
        (_, Gateway::ProviderInfrastructureUnavailable | Gateway::NoAvailableProvider, _) => {
            "service_unavailable"
        }
        (_, Gateway::PolicyDenied, _) if unsent => "blocked",
        (_, Gateway::Timeout, _) if unsent => "connect_timeout",
        (_, Gateway::Timeout, _) => "timeout",
        _ if error.connection_failed() => "connect_failed",
        _ if unsent => "not_sent",
        _ => "upstream",
    };
    Failure {
        code: code.into(),
        status,
        until: error
            .retry_after()
            .and_then(|delay| chrono::Duration::from_std(delay).ok())
            .and_then(|delay| Utc::now().checked_add_signed(delay)),
    }
}
/// 本地已知的冷却不经过 Provider。其余情况必须有 Core 给出的重试证明，不能只看错误类别。
pub(super) fn retry_delay(
    item: &Item,
    proof: Option<ProbeRetry>,
    retries: u32,
) -> (&'static str, Option<Duration>) {
    let Some(failure) = &item.error else {
        return ("terminal", None);
    };
    if item.status != "failed"
        || !item.answer.is_empty()
        || item.input_tokens.is_some()
        || item.output_tokens.is_some()
        || item.finish.is_some()
        || item.response_model.is_some()
    {
        return ("terminal", None);
    }
    let reason = match proof {
        None if failure.code == "cooldown" && failure.until.is_some() => "cooldown",
        Some(ProbeRetry::NotSent) => "unsent",
        Some(ProbeRetry::Rejected429) => "rejected",
        Some(ProbeRetry::Unproven) => return ("unproven", None),
        _ => return ("prohibited", None),
    };
    if retries >= RETRIES {
        return ("limit", None);
    }
    let delay = match failure.until {
        Some(until) => (until - Utc::now()).to_std().unwrap_or_default() + Duration::from_secs(1),
        None => Duration::from_secs(5) * (retries + 1),
    };
    if delay > MAX_RETRY_WAIT {
        ("tooLong", None)
    } else {
        (reason, Some(delay))
    }
}

impl QualityChecks {
    pub(crate) async fn new(
        (store, bank): QualityPorts,
        providers: ProviderAdminRegistry,
        snapshots: RuntimeSnapshotHandle,
        accounts: Arc<dyn AccountStore>,
        runtime: Arc<dyn AccountRuntimeStore>,
        probe: Arc<dyn AccountProbe>,
    ) -> Result<Arc<Self>, AdminError> {
        store.interrupt().await?;
        Ok(Arc::new(Self {
            bank,
            store,
            providers,
            snapshots,
            accounts,
            runtime,
            probe,
            drafts: Mutex::default(),
            active: Mutex::default(),
            slots: Semaphore::new(ACCOUNTS_AT_ONCE),
            turns: Mutex::default(),
        }))
    }
    pub fn options(&self, name: &str) -> Result<Value, AdminError> {
        let kind = provider(name)?;
        self.providers.require(&kind).map_err(|_| unavailable())?;
        let snapshot = self.snapshots.acquire().map_err(|_| unavailable())?;
        let profiles = snapshot.public_model_profiles_for_provider(&kind);
        let scope = snapshot.all_account_scope();
        let bank = self.bank.current();
        let models = snapshot
            .public_models_for_provider(&kind)
            .into_iter()
            .filter(|model| snapshot.can_generate_quality(model, &kind))
            .map(|model| {
                let efforts = profiles
                    .iter()
                    .find(|p| p.model() == &model)
                    .map(|p| p.presentation().supported_reasoning_efforts())
                    .unwrap_or_default();
                let upstream = snapshot.mapped_model(&kind, model.as_str());
                let unsupported = scope
                    .directory()
                    .accounts_for_provider(&kind)
                    .filter(|id| !snapshot.allows_quality_model(&model, &kind, id))
                    .map(ProviderAccountId::as_str)
                    .collect::<Vec<_>>();
                json!({
                    "model": model.as_str(),
                    "listed": bank.resolve(&upstream).is_some(),
                    "upstreamModel": upstream,
                    "efforts": efforts,
                    "unsupported": unsupported
                })
            })
            .collect::<Vec<_>>();
        Ok(json!({"models":models}))
    }
    /// 返回随记录保存的账号名称和校验所用的快照。名称依次取账号名称和邮箱前缀，
    /// 两者都没有时留空，由界面显示账号 ID。
    async fn validate(
        &self,
        plan: &Plan,
        id: &str,
    ) -> Result<(String, Arc<RuntimeSnapshot>), Refusal> {
        let s = &plan.selection;
        let kind = provider(&s.provider)?;
        self.providers.require(&kind).map_err(|_| unavailable())?;
        let account = ProviderAccountId::new(id).map_err(|_| Refusal::missing_account())?;
        let public = PublicModelId::new(&s.model).map_err(|_| Refusal::invalid_model())?;
        let facts = self
            .runtime
            .account_runtime(&[id.to_owned()])
            .await
            .map_err(|_| unavailable())?;
        let row = self
            .accounts
            .load_account(id, facts)
            .await
            .map_err(|_| unavailable())?
            .ok_or_else(Refusal::missing_account)?;
        let snapshot = self.snapshots.acquire().map_err(|_| unavailable())?;
        if snapshot.mapped_model(&kind, &s.model) != plan.upstream_model {
            return Err(Refusal::mapping_changed());
        }
        if let Some(refusal) = Refusal::from_status(&row.projection) {
            return Err(refusal);
        }
        let capabilities = self
            .providers
            .require(&kind)
            .map_err(|_| unavailable())?
            .account_capabilities(&account, &row.account.authentication_kind);
        if !capabilities.quality_check || row.account.provider_kind != kind {
            return Err(Refusal::invalid(
                "unsupported_account",
                "所选平台或账号类型不支持检测",
            ));
        }
        snapshot
            .check_quality_model(&public, &kind, &account)
            .map_err(Refusal::from_model)?;
        if let Some(effort) = &s.effort
            && !snapshot
                .public_model_profiles_for_provider(&kind)
                .iter()
                .any(|p| {
                    p.model() == &public
                        && p.presentation()
                            .supported_reasoning_efforts()
                            .contains(effort)
                })
        {
            return Err(Refusal::invalid(
                "effort_unavailable",
                "该模型不支持所选推理强度",
            ));
        }
        let name = match row.account.name.trim() {
            "" => row
                .account
                .email
                .as_deref()
                .and_then(|email| email.split('@').next())
                .map(str::trim)
                .unwrap_or_default(),
            name => name,
        };
        Ok((name.to_owned(), snapshot))
    }
    pub async fn preview(&self, request: DraftRequest) -> Result<Draft, AdminError> {
        let draft = match request {
            DraftRequest::New { module, level } => Draft::new(module, level)?,
            DraftRequest::Drawing {
                prompt,
                format: Some(format),
                ..
            } => Draft::drawing_as(&prompt, format)?,
            DraftRequest::Drawing { prompt, .. } => Draft::drawing(&prompt)?,
            DraftRequest::Repeat { from } => {
                let task = self.store.task(&from, None).await?;
                Draft::repeat(
                    task.ok_or_else(|| AdminError::not_found("原检测记录不存在，请更换题目"))?
                        .plan,
                )?
            }
        };
        let mut drafts = self.drafts.lock().expect("drafts");
        let cutoff = Utc::now() - chrono::Duration::minutes(15);
        drafts.retain(|_, p| p.draft.created_at > cutoff || Arc::strong_count(&p.gate) > 1);
        if drafts.len() >= 256 {
            return Err(AdminError::unavailable("预览过多，请稍后重试"));
        }
        drafts.insert(
            draft.submission_id.clone(),
            Preview {
                draft: draft.clone(),
                gate: Arc::default(),
            },
        );
        Ok(draft)
    }
    // 提交可能仍在做准入或落库。确认与提交按预览号串行，不能把一次详情 404 当作未发出。
    async fn submission_guard(&self, id: &str) -> Option<tokio::sync::OwnedMutexGuard<()>> {
        let gate = self.drafts.lock().expect("drafts").get(id)?.gate.clone();
        Some(gate.lock_owned().await)
    }
    pub async fn resolve(&self, id: &str) -> Result<Option<Task>, AdminError> {
        let _guard = self.submission_guard(id).await;
        let existing = self.store.task(id, None).await?;
        // 若查询先于迟到的提交取得锁，撤销未消费的预览，使“未创建”成为确定结果。
        self.drafts.lock().expect("drafts").remove(id);
        Ok(existing)
    }
    pub async fn submit(self: &Arc<Self>, to: Submission) -> Result<Task, AdminError> {
        let id = &to.submission_id.clone();
        let guard = self.submission_guard(id).await;
        if let Some(existing) = self.store.task(id, None).await? {
            if !to.matches(&existing.plan) {
                return Err(AdminError::conflict("提交参数已变化，请重新生成题目"));
            }
            return Ok(existing);
        }
        if to.account_ids.is_empty()
            || to.account_ids.len() > 100
            || to.account_ids.iter().collect::<HashSet<_>>().len() != to.account_ids.len()
        {
            return Err(AdminError::invalid(
                "请选择不重复的账号，每批最多 100 个账号",
            ));
        }
        if !(1..=QUALITY_CHECK_MAX_PARALLEL).contains(&to.parallel) {
            return Err(AdminError::invalid("单账号并发须为 1 至 10"));
        }
        let draft = self
            .drafts
            .lock()
            .expect("drafts")
            .get(id)
            .map(|p| &p.draft)
            .filter(|d| d.created_at > Utc::now() - chrono::Duration::minutes(15))
            .cloned()
            .ok_or_else(|| AdminError::conflict("题目已过期，请重新生成"))?;
        if draft.module == "drawing" && to.parallel != 1 {
            return Err(AdminError::invalid(
                "鹈鹕测试每个账号仅发送一道题，并发须为 1",
            ));
        }
        // 幂等命中在上方直接返回持久计划。复测只复用题目，沿用新提交时的设置。
        let timeouts = self
            .snapshots
            .acquire()
            .map_err(|_| unavailable())?
            .settings()
            .quality_check_timeouts();
        let plan = draft.assign(to, timeouts);
        let bank = self.bank.current();
        let mut task = Task {
            run_id: None,
            items: Vec::new(),
            plan: plan.clone(),
            status: "running".into(),
            runs: vec![],
        };
        let s = &plan.selection;
        for account_id in &s.account_ids {
            let (account_name, _) = self
                .validate(&plan, account_id)
                .await
                .map_err(|refusal| refusal.error)?;
            task.runs.push(Run {
                id: uuid::Uuid::now_v7().to_string(),
                task_id: id.into(),
                account_id: account_id.clone(),
                account_name,
                provider: s.provider.clone(),
                model: s.model.clone(),
                upstream_model: plan.upstream_model.clone(),
                effort: s.effort.clone(),
                level: s.level,
                parallel: s.parallel,
                version: plan.version.clone(),
                module: s.module.clone(),
                prompt: (s.module == "drawing").then(|| plan.questions[0].prompt.clone()),
                seed: plan.seed,
                repeat: false,
                bank_version: (s.module == "dubias").then(|| bank.version.clone()),
                status: "queued".into(),
                verdict: "unknown".into(),
                outcome: None,
                fingerprint: None,
                error: None,
                created_at: Utc::now(),
                finished_at: None,
                completed: 0,
                total: plan.questions.len(),
                items: vec![],
            });
        }
        // 持久化提交和派发必须一起完成。客户端恰在数据库提交期间断开也不能留下无人执行的任务。
        let service = self.clone();
        tokio::spawn(async move {
            // HTTP 连接关闭后，确认仍须等待后台创建事务和任务注册完成。
            let _guard = guard;
            let id = task.plan.submission_id.clone();
            if !service.store.create(&task).await? {
                let existing = service.detail(&id, None).await?;
                if existing.plan.selection != task.plan.selection
                    || existing.plan.upstream_model != task.plan.upstream_model
                {
                    return Err(AdminError::conflict("提交参数已变化，请重新生成题目"));
                }
                return Ok(existing);
            }
            let live = Arc::new(Live {
                events: broadcast::channel(4096).0,
                cancel: CancellationToken::new(),
                pending: Mutex::default(),
            });
            service
                .active
                .lock()
                .expect("active")
                .insert(id.clone(), live.clone());
            service.drafts.lock().expect("drafts").remove(&id);
            let runs = task.runs.clone();
            tokio::spawn(async move {
                let work = stream::iter(runs)
                    .map(|run| service.execute(&plan, run, &bank, &live))
                    // 名额由账号顺序与全局槽位决定；这里全部挂起，排队账号才不会挡住同批其他账号。
                    .buffer_unordered(plan.selection.account_ids.len())
                    .collect::<Vec<_>>();
                let ok = std::panic::AssertUnwindSafe(work)
                    .catch_unwind()
                    .await
                    .is_ok_and(|rows| rows.into_iter().all(|r| r.is_ok()));
                let status = if live.cancel.is_cancelled() {
                    "cancelled"
                } else if ok {
                    "completed"
                } else {
                    "failed"
                };
                // 仅重试终态事务，绝不重新进入 execute。提交成功但应答断开时读回同一终态。
                let mut delay = 1;
                let status = loop {
                    match service.store.finish(&id, status).await {
                        Ok(status) => break status,
                        Err(_) => {
                            tracing::error!(
                                "quality task finalization failed, retrying transaction"
                            );
                            tokio::time::sleep(std::time::Duration::from_secs(delay)).await;
                            delay = (delay * 2).min(60);
                        }
                    }
                };
                service.active.lock().expect("active").remove(&id);
                let _ = live.events.send(json!({"type":"finished","status":status}));
            });
            Ok(task)
        })
        .await
        .map_err(|_| AdminError::internal("创建任务失败"))?
    }
    pub async fn detail(&self, id: &str, run_id: Option<&str>) -> Result<Task, AdminError> {
        let mut task = self
            .store
            .task(id, run_id)
            .await?
            .ok_or_else(|| AdminError::not_found("任务不存在"))?;
        if let Some(live) = self.active.lock().expect("active").get(id) {
            let pending = live.pending.lock().expect("pending");
            for ((run, index), item) in pending.iter() {
                if task.run_id.as_ref() != Some(run) {
                    continue;
                }
                match task.items.binary_search_by_key(index, |i| i.index) {
                    Ok(at) if matches!(task.items[at].status.as_str(), "running" | "waiting") => {
                        task.items[at] = item.clone();
                    }
                    Ok(_) => {}
                    Err(at) => task.items.insert(at, item.clone()),
                }
            }
        }
        drawing::revalidate(&mut task);
        Ok(task)
    }
    pub fn events(&self, id: &str) -> Option<broadcast::Receiver<Value>> {
        self.active
            .lock()
            .expect("active")
            .get(id)
            .map(|v| v.events.subscribe())
    }
    pub fn stop(&self, id: &str) -> Result<(), AdminError> {
        self.active
            .lock()
            .expect("active")
            .get(id)
            .ok_or_else(|| AdminError::not_found("任务未运行"))?
            .cancel
            .cancel();
        Ok(())
    }
    async fn execute(
        &self,
        plan: &Plan,
        mut run: Run,
        bank: &Bank,
        live: &Arc<Live>,
    ) -> Result<(), AdminError> {
        // 先等本账号轮到自己，再占用全局名额。
        let turn = {
            let mut turns = self.turns.lock().expect("turns");
            turns.retain(|_, turn| Arc::strong_count(turn) > 1);
            turns.entry(run.account_id.clone()).or_default().clone()
        };
        let _turn = tokio::select! {
            ()=live.cancel.cancelled()=>return Ok(()),
            guard=turn.lock()=>guard,
        };
        let _permit = tokio::select! {
            ()=live.cancel.cancelled()=>return Ok(()),
            slot=self.slots.acquire()=>slot.map_err(|_|unavailable())?,
        };
        run.status = "running".into();
        self.store.save_run(&run).await?;
        let _ = live.events.send(json!({"type":"run","run":run}));
        // 任一题最终失败后不再开始新题，已发出的请求等到结束。
        let halt = live.cancel.child_token();
        let job = run.clone();
        let mut answers = stream::iter(0..plan.questions.len())
            .map(|index| self.ask(plan, &job, live, index, &halt))
            .buffer_unordered(run.parallel as usize);
        while let Some(item) = answers.next().await {
            let Some(item) = item? else { continue };
            run.completed += usize::from(item.status != "cancelled");
            if item.status == "failed" {
                halt.cancel();
                run.error = run.error.or_else(|| item.error.clone());
            }
            self.store.save_item(&run.id, &item).await?;
            self.store.save_run(&run).await?;
            let _ = live
                .events
                .send(json!({"type":"item","runId":run.id,"item":item}));
            run.items.push(item);
        }
        drop(answers);
        run.items.sort_by_key(|i| i.index);
        verdict::conclude(&*self.store, &mut run, plan, bank).await?;
        run.status = if live.cancel.is_cancelled() {
            "cancelled"
        } else if run.items.iter().any(|i| i.status == "failed") {
            "failed"
        } else {
            "completed"
        }
        .into();
        run.finished_at = Some(Utc::now());
        for item in run.items.iter().filter(|i| i.diagnostic.is_some()) {
            self.store.save_item(&run.id, item).await?;
        }
        self.store.save_run(&run).await?;
        let _ = live.events.send(json!({"type":"run","run":run}));
        Ok(())
    }
    /// 返回一题的最终结果；检测已停止而尚未开始的题返回空。
    async fn ask(
        &self,
        plan: &Plan,
        run: &Run,
        live: &Arc<Live>,
        index: usize,
        halt: &CancellationToken,
    ) -> Result<Option<Item>, AdminError> {
        if halt.is_cancelled() {
            return Ok(None);
        }
        let question = &plan.questions[index];
        let timeouts = plan
            .timeouts
            .ok_or_else(|| AdminError::internal("检测计划缺少超时设置"))?;
        let mut retries = 0;
        let mut attempts = Vec::new();
        let mut item = loop {
            let validating = Instant::now();
            let mut item = Item {
                index,
                attempts,
                status: "running".into(),
                ..Default::default()
            };
            let (state, proof) = match self.request(plan, run, question).await {
                Ok((request, snapshot)) => {
                    // 先落库再发送，重启后才能把可能已扣费的题标为中断。
                    self.store.save_item(&run.id, &item).await?;
                    if halt.is_cancelled() {
                        item.status = "cancelled".into();
                        ("local", None)
                    } else {
                        let (response, state, proof) = self
                            .deliver(live, run, request, snapshot, item, timeouts)
                            .await;
                        item = response;
                        (state, Some(proof))
                    }
                }
                Err(refusal) => {
                    item.status = "failed".into();
                    item.elapsed_ms = validating.elapsed().as_millis() as u64;
                    item.error = Some(refusal.into_failure());
                    ("local", None)
                }
            };
            let (decision, wait) = retry_delay(&item, proof, retries);
            item.attempts.push(Attempt {
                send_state: state.into(),
                elapsed_ms: item.elapsed_ms,
                error: item.error.clone(),
                request: wait.and_then(|_| item.request.clone()),
                decision: decision.into(),
                retry_in_ms: wait.map(|d| d.as_millis() as u64),
                waited_ms: None,
            });
            let Some(delay) = wait else {
                break item;
            };
            item.status = "waiting".into();
            self.store.save_item(&run.id, &item).await?;
            let _ = live
                .events
                .send(json!({"type":"item","runId":run.id,"item":item}));
            let waiting = Instant::now();
            tokio::select! {
                ()=halt.cancelled()=>{},
                ()=tokio::time::sleep(delay)=>{},
            }
            item.attempts.last_mut().expect("waiting attempt").waited_ms =
                Some(waiting.elapsed().as_millis() as u64);
            if halt.is_cancelled() {
                item.status = "cancelled".into();
                break item;
            }
            attempts = item.attempts;
            retries += 1;
        };
        if question.module == "drawing" {
            drawing::finish(&mut item, &question.rule);
        } else if item.status == "completed" && question.count.is_none() {
            item.grade = judge::grade(question, &item.answer);
            if item.grade.is_none() {
                item.status = "unscorable".into();
            }
        }
        Ok(Some(item))
    }
    async fn request(
        &self,
        plan: &Plan,
        run: &Run,
        q: &Question,
    ) -> Result<(AccountProbeRequest, Arc<RuntimeSnapshot>), Refusal> {
        let (_, snapshot) = self.validate(plan, &run.account_id).await?;
        let kind = provider(&run.provider)?;
        let provider = self.providers.require(&kind).map_err(|_| unavailable())?;
        let model = UpstreamModelId::new(run.upstream_model.clone())
            .map_err(|_| Refusal::invalid_model())?;
        let operation = provider
            .quality_operation(
                &model,
                &q.system,
                &q.prompt,
                run.effort.as_deref(),
                q.module == "drawing",
            )
            .map_err(|_| Refusal::invalid("invalid_request", "无法构造检测请求"))?;
        Ok((
            AccountProbeRequest {
                target: AccountProbeTarget::QualityCheck(
                    ProviderAccountId::new(&run.account_id)
                        .map_err(|_| Refusal::missing_account())?,
                ),
                provider_kind: kind,
                upstream_model: UpstreamModelId::new(&run.model)
                    .map_err(|_| Refusal::invalid_model())?,
                operation,
            },
            snapshot,
        ))
    }
    async fn deliver(
        &self,
        live: &Arc<Live>,
        run: &Run,
        req: AccountProbeRequest,
        snapshot: Arc<RuntimeSnapshot>,
        item: Item,
        timeouts: QualityCheckTimeouts,
    ) -> (Item, &'static str, ProbeRetry) {
        let index = item.index;
        let id = run.id.clone();
        let source = live.clone();
        let started = Instant::now();
        let _ = live
            .events
            .send(json!({"type":"item","runId":id,"item":item}));
        source
            .pending
            .lock()
            .expect("pending")
            .insert((id.clone(), index), item);
        let cancel = live.cancel.child_token();
        let child = cancel.clone();
        let clock = Arc::new(timeout::AttemptClock::new(timeouts));
        let observed = clock.clone();
        let observer = Arc::new(move |event| {
            if !observed.observe(&event) {
                return;
            }
            let mut pending = source.pending.lock().expect("pending");
            let Some(item) = pending.get_mut(&(id.clone(), index)) else {
                return;
            };
            match event {
                ProbeEvent::Sending | ProbeEvent::Response(_) | ProbeEvent::Progress => {}
                ProbeEvent::Request(body) => {
                    item.request = Some(body);
                    let _ = source
                        .events
                        .send(json!({"type":"item","runId":id,"item":item}));
                }
                ProbeEvent::Text(delta) => {
                    if item.answer.len().saturating_add(delta.len()) > 512 * 1024 {
                        item.status = "truncated".into();
                        child.cancel();
                        return;
                    }
                    item.answer.push_str(&delta);
                    let _=source.events.send(json!({"type":"delta","runId":id,"index":index,"text":delta,"length":item.answer.len()}));
                }
                ProbeEvent::Usage(input, output) => {
                    item.input_tokens = input.or(item.input_tokens);
                    item.output_tokens = output.or(item.output_tokens);
                }
                ProbeEvent::ResponseModel(model) => item.response_model = Some(model),
                ProbeEvent::Completed(reason) => {
                    item.finish = reason.map(|v| format!("{v:?}"));
                }
            }
        });
        let probe = self
            .probe
            .probe_stream(req, snapshot, observer, cancel.clone());
        let outcome = clock.run(probe, &cancel).await;
        let mut item = live
            .pending
            .lock()
            .expect("pending")
            .remove(&(run.id.clone(), index))
            .expect("in-flight item");
        item.elapsed_ms = started.elapsed().as_millis() as u64;
        if live.cancel.is_cancelled() {
            item.status = "cancelled".into();
        } else if item.status == "truncated" || item.finish.as_deref() == Some("Length") {
            item.status = "truncated".into();
        } else if let Some(error) = outcome.error {
            item.status = "failed".into();
            item.error = Some(error);
        } else if item.answer.trim().is_empty() || item.finish.as_deref() != Some("Stop") {
            item.status = "unscorable".into();
        } else {
            item.status = "completed".into();
        }
        (item, outcome.state, outcome.retry)
    }
}
