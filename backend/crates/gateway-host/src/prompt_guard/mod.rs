//! 本地规则判定与会话锁检查，覆盖诊断不改变已取得的判定。

mod control;
mod envelope;
mod feedback;
mod normalize;
mod rules;

#[cfg(test)]
mod tests;

use async_trait::async_trait;
use envelope::Envelope;
use gateway_admin::ports::prompt_guard::PromptGuardStore;
use gateway_admin::{model::prompt_guard::PromptGuardConfig, ports::store::SettingsStore};
use gateway_core::{
    engine::prompt_guard::{GuardAction, PromptGuard, PromptGuardAssessment, PromptGuardContext},
    error::{ClientVisibleUpstreamResponse, ProviderDiagnostic, ProviderError, ProviderErrorKind},
    lifecycle::{CancellationToken, Deadline},
    operation::{Operation, OperationKind},
    upstream::UpstreamSendState,
};
use rules::{Classification, POLICY_VERSION, Rules, VERSION};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    sync::{Arc, RwLock},
    time::{Duration, Instant},
};

pub struct HostPromptGuard {
    settings: Arc<dyn SettingsStore>,
    rules: Arc<Rules>,
    slots: Arc<tokio::sync::Semaphore>,
    input_slots: Arc<tokio::sync::Semaphore>,
    veil: Arc<gateway_veil::Runtime>,
    store: Option<Arc<dyn PromptGuardStore>>,
    rule_cache: RwLock<(i64, Arc<Rules>)>,
}
impl std::fmt::Debug for HostPromptGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HostPromptGuard")
    }
}
impl HostPromptGuard {
    /// 页面读取正在执行的规则目录，不维护第二份权重或类别配置。
    pub fn policy_catalog(&self) -> Value {
        self.rules.catalog()
    }
    pub fn new(
        settings: Arc<dyn SettingsStore>,
        veil: Arc<gateway_veil::Runtime>,
    ) -> Result<Self, &'static str> {
        let rules = Arc::new(Rules::new()?);
        Ok(Self {
            settings,
            rules: rules.clone(),
            slots: Arc::new(tokio::sync::Semaphore::new(32)),
            input_slots: Arc::new(tokio::sync::Semaphore::new(32)),
            veil,
            store: None,
            rule_cache: RwLock::new((0, rules)),
        })
    }
    pub fn with_store(mut self, store: Arc<dyn PromptGuardStore>) -> Self {
        self.store = Some(store);
        self
    }

    async fn active_rules(&self) -> Result<(i64, Arc<Rules>), &'static str> {
        let store = self
            .store
            .as_ref()
            .ok_or("prompt_guard_rules_unavailable")?;
        let snapshot = store
            .rules()
            .await
            .map_err(|_| "prompt_guard_rules_unavailable")?;
        {
            let cached = self.rule_cache.read().expect("prompt rules cache");
            if cached.0 == snapshot.revision {
                return Ok((cached.0, cached.1.clone()));
            }
        }
        let revision = snapshot.revision;
        let slot = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| "prompt_guard_scan_busy")?;
        let rules = tokio::task::spawn_blocking(move || {
            let _slot = slot;
            Rules::with_custom(&snapshot.rules).map(Arc::new)
        })
        .await
        .map_err(|_| "prompt_guard_rules_unavailable")?
        .map_err(|_| "prompt_guard_rules_unavailable")?;
        let mut cached = self.rule_cache.write().expect("prompt rules cache");
        if cached.0 < revision {
            *cached = (revision, rules.clone());
        }
        Ok((revision, rules))
    }

    async fn inspect(
        &self,
        operation: &Operation,
        context: &PromptGuardContext<'_>,
    ) -> (PromptGuardAssessment, Option<[u8; 32]>, bool) {
        let started = Instant::now();
        let mut assessment = pending();
        let Ok(settings) = self.settings.load_runtime_settings().await else {
            tracing::warn!("prompt guard settings unavailable; allowing request");
            // 保留一次接收上游结论的机会，缺少配置时不采集证据或建立限制。
            context.state.set_feedback(Value::Null);
            assessment.mode = "unknown".into();
            assessment.action = GuardAction::Allow;
            assessment.reason_code = Some("prompt_guard_settings_unavailable".into());
            assessment.total_ms = elapsed(started);
            return (assessment, None, false);
        };
        let config = settings.values.prompt_guard;
        assessment.mode = config.mode.clone();
        if !config.enabled {
            context.state.take_feedback();
            assessment.action = GuardAction::Disabled;
            assessment.would_action = GuardAction::Disabled;
            return (assessment, None, false);
        }
        if context.state.snapshot().is_none() {
            context.state.progress(assessment.clone());
        }
        let rules = self.active_rules().await;
        // 锁可在同一逻辑请求的两次尝试之间生效，启用锁时必须重新查询。
        let mut fingerprint = None;
        if !config.conversation_lock_enabled
            && let Ok((revision, _)) = &rules
            && let Ok(body) = operation.wire_body()
        {
            let mut digest = Sha256::new();
            for fact in [
                context.request_id,
                context.client_key_id,
                operation.protocol(),
                POLICY_VERSION,
                VERSION,
                normalize::VERSION,
            ] {
                digest.update(fact.as_bytes());
                digest.update([0]);
            }
            digest.update(serde_json::to_vec(&config).expect("prompt guard config"));
            digest.update(revision.to_le_bytes());
            digest.update(body);
            let key = digest.finalize().into();
            if let Some(reused) = context.state.reuse(key) {
                return (reused, Some(key), true);
            }
            fingerprint = Some(key);
        }
        context.state.progress(assessment.clone());
        let mut feedback = None;
        let local = async {
            // 锁范围和上游反馈只依赖原始输入，规则不可用或扫描槽位已满时也需独立提取。
            let slots = self.input_slots.clone();
            // 启用限制时必须先取得查锁范围。在请求原有时限内等候提取，避免把本地繁忙误报成限制服务故障。
            let slot = if config.conversation_lock_enabled {
                slots
                    .acquire_owned()
                    .await
                    .map_err(|_| "prompt_guard_scan_unavailable")?
            } else {
                slots
                    .try_acquire_owned()
                    .map_err(|_| "prompt_guard_scan_busy")?
            };
            let input = operation.clone();
            let input_config = config.clone();
            let (mut envelope, prepared) = tokio::task::spawn_blocking(move || {
                let _slot = slot;
                let envelope =
                    Envelope::extract(&input).map_err(|_| "prompt_guard_unsupported_content")?;
                let prepared = Self::prepare_feedback(&input, &envelope, &input_config);
                Ok::<_, &'static str>((envelope, prepared))
            })
            .await
            .map_err(|_| "prompt_guard_scan_unavailable")??;
            match prepared {
                Ok(value) => feedback = Some(value),
                Err(code) => tracing::warn!(code, "prompt guard feedback unavailable"),
            }

            let (revision, rules) = rules?;
            let slot = self
                .slots
                .clone()
                .try_acquire_owned()
                .map_err(|_| "prompt_guard_scan_busy")?;
            let local_config = config.clone();
            // 覆盖不足只记录诊断，仍按可见原文和成功展开的视图判定。
            let mut result = tokio::task::spawn_blocking(move || {
                let _slot = slot;
                let classification = rules.classify(&mut envelope, &local_config);
                local_decision(&classification, &local_config)
            })
            .await
            .map_err(|_| "prompt_guard_scan_unavailable")?;
            result.rules_version = format!("{VERSION}:{revision}");
            Ok::<_, &'static str>(result)
        }
        .await;
        match local {
            Ok(result) => assessment = result,
            Err(code) => {
                tracing::warn!(code, "prompt guard local check unavailable");
                assessment.action = GuardAction::Allow;
                assessment.would_action = GuardAction::Unavailable;
                assessment.reason_code = Some(code.into());
                fingerprint = None;
            }
        }
        assessment.local_ms = elapsed(started);
        if config.mode == "observe" {
            assessment.action = GuardAction::Allow;
        }
        let mut lock_event = None;
        if config.conversation_lock_enabled {
            context.state.progress(assessment.clone());
            let result = match (&self.store, &feedback) {
                (Some(store), Some(feedback)) => store
                    .lock_event_id(
                        context.client_key_id,
                        operation.protocol(),
                        &feedback.lock_scopes,
                    )
                    .await
                    .ok(),
                _ => None,
            };
            match result {
                Some(Some(event_id)) => {
                    lock_event = Some(event_id);
                    assessment.terminal = true;
                    assessment.would_action = GuardAction::Block;
                    assessment.reason_code = Some("prompt_guard_conversation_locked".into());
                    if config.mode == "enforce" {
                        assessment.action = GuardAction::Block;
                    }
                }
                Some(None) => {}
                None => {
                    tracing::warn!("prompt guard conversation lock check unavailable");
                    if assessment.would_action != GuardAction::Block {
                        assessment.would_action = GuardAction::Unavailable;
                        assessment.reason_code = Some("prompt_guard_lock_unavailable".into());
                        if config.mode == "enforce" {
                            assessment.action = GuardAction::Unavailable;
                        }
                    }
                }
            }
        }
        if assessment.action == GuardAction::Block {
            // 事件写入只能补充处置记录，不能将已经确定的拦截改写为基础设施故障。
            context.state.progress(assessment.clone());
            if let Some(feedback) = feedback
                && let Err(code) = self
                    .record_local_incident(context, &feedback, lock_event.as_deref())
                    .await
            {
                tracing::warn!(code, "prompt guard incident write failed");
            }
        } else if assessment.action != GuardAction::Unavailable {
            // Option::None 序列化为 null，表示仅记录上游结果。停用或回调已消费时则没有反馈项。
            let value = serde_json::to_value(feedback).unwrap_or_else(|_| {
                tracing::warn!("prompt guard feedback serialization failed");
                Value::Null
            });
            context.state.set_feedback(value);
        }
        assessment.total_ms = elapsed(started);
        (assessment, fingerprint, false)
    }
}

fn local_decision(
    classification: &Classification,
    config: &PromptGuardConfig,
) -> PromptGuardAssessment {
    let mut assessment = classification.assessment.clone();
    assessment.mode = config.mode.clone();
    assessment.terminal = classification.terminal;
    assessment.action = if classification.terminal
        || (assessment.decision_score >= config.threshold && config.local_action == "block")
    {
        GuardAction::Block
    } else if assessment.decision_score >= config.threshold {
        GuardAction::Warn
    } else {
        GuardAction::Allow
    };
    assessment.would_action = assessment.action;
    if assessment.action == GuardAction::Block {
        assessment.reason_code = Some("prompt_guard_blocked".into());
    }
    assessment
}

#[async_trait]
impl PromptGuard for HostPromptGuard {
    async fn observe_failure(&self, context: PromptGuardContext<'_>, error: &ProviderError) {
        self.capture_failure(context, error).await;
    }
    async fn observe_refusal(&self, context: PromptGuardContext<'_>) {
        self.capture_refusal(context).await;
    }
    async fn check(
        &self,
        operation: &Operation,
        context: PromptGuardContext<'_>,
        cancellation: &CancellationToken,
        deadline: Deadline,
    ) -> Result<(), ProviderError> {
        if !matches!(
            operation.kind(),
            OperationKind::Generate | OperationKind::CountTokens
        ) {
            return Ok(());
        }
        let result = tokio::select! {
            biased;
            _ = cancellation.cancelled() => Err(ProviderErrorKind::Cancelled),
            _ = deadline.wait() => Err(ProviderErrorKind::Timeout),
            result = self.inspect(operation, &context) => Ok(result),
        };
        let (assessment, fingerprint, reused) = match result {
            Ok(result) => result,
            Err(kind) => {
                let Some(mut assessment) = context.state.snapshot() else {
                    // 尚未进入已启用的审查阶段，取消只属于普通请求记录。
                    return Err(ProviderError::new(kind, UpstreamSendState::NotSent)
                        .with_retry_prohibited());
                };
                if assessment.action != GuardAction::Block {
                    assessment.action = GuardAction::Cancelled;
                    assessment.would_action = GuardAction::Cancelled;
                    assessment.reason_code = Some(
                        if kind == ProviderErrorKind::Timeout {
                            "prompt_guard_deadline"
                        } else {
                            "prompt_guard_cancelled"
                        }
                        .into(),
                    );
                    context.state.record(assessment, None);
                    return Err(ProviderError::new(kind, UpstreamSendState::NotSent)
                        .with_retry_prohibited());
                }
                // 等待锁或事件存储时超时，不撤销已经确认的强制拦截。
                (assessment, None, false)
            }
        };
        if !reused && assessment.action != GuardAction::Disabled {
            context.state.record(assessment.clone(), fingerprint);
        }
        match assessment.action {
            GuardAction::Disabled | GuardAction::Allow | GuardAction::Warn => Ok(()),
            action => {
                let code = assessment
                    .reason_code
                    .as_deref()
                    .unwrap_or("prompt_guard_unavailable");
                Err(reject(
                    operation,
                    code,
                    if action == GuardAction::Block {
                        400
                    } else {
                        503
                    },
                ))
            }
        }
    }
}

fn pending() -> PromptGuardAssessment {
    let mut assessment = PromptGuardAssessment::pending();
    assessment.policy_version = POLICY_VERSION.into();
    assessment.rules_version = VERSION.into();
    assessment.normalization_version = normalize::VERSION.into();
    assessment
}
fn elapsed(started: Instant) -> u64 {
    started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
}
fn reject(operation: &Operation, code: &str, status: u16) -> ProviderError {
    let error_type = if status == 400 {
        "invalid_request_error"
    } else {
        "api_error"
    };
    let mut body = json!({"error":{"type":error_type,"code":code,"message":code}});
    if operation.protocol() == "anthropic" {
        body["type"] = json!("error");
    }
    ProviderError::new(
        if status == 503 {
            ProviderErrorKind::ProviderInfrastructureUnavailable
        } else if code == "prompt_guard_blocked" {
            ProviderErrorKind::RequestPolicyDenied
        } else {
            ProviderErrorKind::InvalidRequest
        },
        UpstreamSendState::NotSent,
    )
    .with_retry_prohibited()
    .with_diagnostic(
        ProviderDiagnostic::new(code.to_owned()).with_classification(
            "prompt_guard",
            if status == 503 {
                "lock_unavailable"
            } else {
                "rejected"
            },
        ),
    )
    .with_client_visible_upstream_response(ClientVisibleUpstreamResponse::new(
        status,
        Some(b"application/json".to_vec()),
        serde_json::to_vec(&body).expect("error JSON").into(),
    ))
}
