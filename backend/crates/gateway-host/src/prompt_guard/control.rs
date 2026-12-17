//! 管理端评估与候选审核复用运行评分器，规则由管理员手工发布。

use super::*;
use gateway_admin::{
    model::{AdminError, MutationContext},
    ports::prompt_guard::*,
};

#[cfg(test)]
mod tests;

fn invalid(code: &'static str) -> AdminError {
    AdminError::invalid(code)
}

fn normalize_metadata(name: &mut String, summary: &mut String) -> Result<(), AdminError> {
    // 必须先拒绝换行和控制字符，再 trim，不能把首尾非法字符静默清除。
    Rules::validate_metadata_characters(name, summary).map_err(invalid)?;
    *name = name.trim().to_owned();
    *summary = summary.trim().to_owned();
    Ok(())
}

impl HostPromptGuard {
    fn guard_store(&self) -> Result<&Arc<dyn PromptGuardStore>, AdminError> {
        self.store
            .as_ref()
            .ok_or_else(|| AdminError::unavailable("Prompt 审查存储未装配"))
    }
    fn validate_rule(&self, rule: &GuardRule) -> Result<(), AdminError> {
        Rules::validate_custom(rule).map_err(invalid)?;
        if self.rules.has_rule(&rule.id) {
            return Err(AdminError::invalid("自定义规则不能覆盖内置规则标识"));
        }
        Ok(())
    }
}

#[async_trait]
impl PromptGuardControl for HostPromptGuard {
    async fn dispose(
        &self,
        context: &MutationContext,
        mut input: GuardDisposition,
    ) -> Result<(), AdminError> {
        input.reason = input.reason.trim().to_owned();
        if input.targets.is_empty()
            || input.targets.len() > 100
            || !matches!(
                input.action.as_str(),
                "keep" | "release" | "resolve" | "reopen"
            )
            || input.reason.chars().count() > 1000
            || matches!(input.action.as_str(), "keep" | "release" | "reopen")
                && input.reason.is_empty()
            || input.targets.iter().any(|target| {
                target.request_id.is_empty() || target.request_id.len() > 256 || target.revision < 0
            })
            || input.action == "release" && input.targets.len() != 1
        {
            return Err(AdminError::invalid(
                "处置参数无效，请填写原因并核对处理范围",
            ));
        }
        self.guard_store()?.dispose(context, input).await
    }
    async fn disposition_history(&self, request_id: &str) -> Result<Value, AdminError> {
        self.guard_store()?.disposition_history(request_id).await
    }
    async fn policy(&self) -> Result<Value, AdminError> {
        let settings = self
            .settings
            .load_runtime_settings()
            .await
            .map_err(|_| AdminError::unavailable("设置不可用"))?;
        let config = settings.values.prompt_guard;
        let (revision, rules) = self
            .active_rules()
            .await
            .map_err(|_| AdminError::unavailable("规则目录不可用"))?;
        let mut catalog = rules.catalog();
        catalog["configRevision"] = json!(settings.config_revision.get());
        catalog["candidateThreshold"] = json!(config.threshold);
        catalog["localTerminationEnabled"] = json!(config.strict_terminal_enabled);
        catalog["rulesRevision"] = json!(revision);
        if let Some(items) = catalog["rules"].as_array_mut() {
            for rule in items {
                let id = rule["id"].as_str().expect("rule id");
                rule["enabled"] =
                    json!(!config.disabled_rules.iter().any(|disabled| disabled == id));
            }
        }
        Ok(catalog)
    }
    async fn validate_config(&self, config: &PromptGuardConfig) -> Result<(), AdminError> {
        config.validate().map_err(invalid)?;
        // 已停用或撤销发布的自定义规则仍可留在停用列表，不能阻止后续保存设置。
        Ok(())
    }
    async fn evaluate(
        &self,
        text: String,
        origin: String,
    ) -> Result<PromptGuardAssessment, AdminError> {
        if text.is_empty() || text.len() > 262144 {
            return Err(AdminError::invalid("评估文本须为 1–262144 字节"));
        }
        let origin = match origin.as_str() {
            "current_user" => envelope::Origin::CurrentUser,
            "history" => envelope::Origin::History,
            "system" => envelope::Origin::System,
            "tool_output" => envelope::Origin::ToolOutput,
            _ => return Err(AdminError::invalid("文本来源无效")),
        };
        let config = self
            .settings
            .load_runtime_settings()
            .await
            .map_err(|_| AdminError::unavailable("设置不可用"))?
            .values
            .prompt_guard;
        let (revision, rules) = self
            .active_rules()
            .await
            .map_err(|_| AdminError::unavailable("规则目录不可用"))?;
        let slot = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| AdminError::unavailable("评估繁忙"))?;
        tokio::task::spawn_blocking(move || {
            let _slot = slot;
            let started = Instant::now();
            let mut envelope = Envelope::from_text(text, origin);
            let classification = rules.classify(&mut envelope, &config);
            let mut result = local_decision(&classification, &config);
            result.rules_version = format!("{VERSION}:{revision}");
            if !config.enabled {
                result.action = GuardAction::Disabled;
            } else if config.mode == "observe" {
                result.action = GuardAction::Allow;
            }
            result.local_ms = elapsed(started);
            result.total_ms = result.local_ms;
            result
        })
        .await
        .map_err(|_| AdminError::internal("本地评估失败"))
    }
    async fn candidates(&self, query: GuardListQuery) -> Result<CandidatePage, AdminError> {
        self.guard_store()?.candidates(query).await
    }
    async fn candidate(&self, id: i64) -> Result<RuleCandidate, AdminError> {
        if id <= 0 {
            return Err(AdminError::invalid("候选 ID 无效"));
        }
        self.guard_store()?.candidate(id).await
    }
    async fn save_candidate(
        &self,
        context: &MutationContext,
        mut update: CandidateUpdate,
    ) -> Result<RuleCandidate, AdminError> {
        normalize_metadata(&mut update.rule.name, &mut update.rule.summary)?;
        self.validate_rule(&update.rule)?;
        if update.id < 0 || update.revision < 0 || update.rationale.len() > 8192 {
            return Err(AdminError::invalid("候选参数无效"));
        }
        self.guard_store()?.save_candidate(context, update).await
    }
    async fn update_published_metadata(
        &self,
        context: &MutationContext,
        mut update: CandidateMetadataUpdate,
    ) -> Result<RuleCandidate, AdminError> {
        if update.id <= 0 || update.revision <= 0 {
            return Err(AdminError::invalid("候选版本无效"));
        }
        normalize_metadata(&mut update.name, &mut update.summary)?;
        Rules::validate_metadata(&update.name, &update.summary).map_err(invalid)?;
        self.guard_store()?
            .update_published_metadata(context, update)
            .await
    }
    async fn candidate_action(
        &self,
        context: &MutationContext,
        action: CandidateAction,
    ) -> Result<RuleCandidate, AdminError> {
        if action.id <= 0 || action.revision <= 0 {
            return Err(AdminError::invalid("候选版本无效"));
        }
        if action.action == "publish" {
            let candidate = self.guard_store()?.candidate(action.id).await?;
            self.validate_rule(
                candidate
                    .rule
                    .as_ref()
                    .ok_or_else(|| AdminError::invalid("证据记录须先形成规则草稿"))?,
            )?;
        }
        self.guard_store()?.transition(context, action).await
    }
    async fn profiles(&self, query: GuardListQuery) -> Result<Value, AdminError> {
        self.guard_store()?.profiles(query).await
    }
    async fn rule_stats(&self, query: GuardRuleStatsQuery) -> Result<Value, AdminError> {
        self.guard_store()?.rule_stats(query).await
    }
    async fn locks(&self, query: GuardListQuery) -> Result<Value, AdminError> {
        self.guard_store()?.locks(query).await
    }
    async fn release_lock(
        &self,
        context: &MutationContext,
        id: i64,
        revision: i64,
    ) -> Result<(), AdminError> {
        if id <= 0 || revision <= 0 {
            return Err(AdminError::invalid("会话锁版本无效"));
        }
        self.guard_store()?
            .release_lock(context, id, revision)
            .await
    }
}
