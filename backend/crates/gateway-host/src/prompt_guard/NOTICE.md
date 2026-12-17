# Prompt 审查来源

内置规则（130 条）、四组上下文规则、来源分类及候选判定改编自 [codex2api](https://github.com/james-6-23/codex2api/tree/811ad451e29d752cc01a13acaacc25074b515034) 的 `security/promptfilter`（MIT），来源与许可文本见 [licenses/codex2api](../../../../../licenses/codex2api/codex2api-NOTICE)。不包含 sub2api 的 Prompt 策略。

MuxRelay 使用同一个 Rust 评分器执行本地告警／阻断、严格终止和人工发布规则，不调用外部模型复审。上游明确的内容策略拒绝进入事件处置，并按配置收集脱敏样本、施加会话限制，规则由管理员手工起草并审核发布。来源提取、编码预算、终止阈值及协议错误投影按 MuxRelay 架构实现，不承诺与原 Go 判定器逐行或逐请求等价。

规则版本为 `codex2api-811ad45-muxrelay-3`，审查策略版本为 `muxrelay-guard-v3`。默认本地阈值 50、严格终止阈值 90。具体采用范围和差异见[接口文档](../../../../../docs/api.md#prompt-审查)与[系统架构](../../../../../docs/architecture.md#prompt-审查)。
