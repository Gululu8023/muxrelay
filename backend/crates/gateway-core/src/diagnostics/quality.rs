/// 只交付可见文本与终态事实，原生 SSE、推理或会话状态不进入持久层。
pub enum ProbeEvent {
    Request(serde_json::Value),
    /// Provider 即将递交模型请求，不代表上游已收到。
    Sending,
    /// 已收到模型上游的响应。WebSocket 握手不属于本次模型响应。
    Response(Option<u16>),
    /// 只传递模型确有生成进展这一事实，不传递隐藏推理或未经隐私恢复的文本。
    Progress,
    Text(String),
    Usage(Option<u64>, Option<u64>),
    ResponseModel(String),
    Completed(Option<crate::event::FinishReason>),
}
pub type ProbeObserver = std::sync::Arc<dyn Fn(ProbeEvent) + Send + Sync>;

pub(crate) struct QualityCapture {
    pub expected: serde_json::Map<String, serde_json::Value>,
    pub observer: ProbeObserver,
}
impl QualityCapture {
    pub(crate) fn observe(&self, body: &serde_json::Map<String, serde_json::Value>) {
        use serde_json::Value;
        let mut sanitized = serde_json::Map::new();
        // 只保存与受信内置题目相同的文本。Provider 注入的信息、隐私占位符和身份字段均不落库。
        for key in [
            "model",
            "instructions",
            "system",
            "messages",
            "input",
            "stream",
            "store",
            "max_tokens",
            "max_output_tokens",
            "reasoning",
            "output_config",
            "thinking",
        ] {
            if let Some(value) = body.get(key) {
                let allowed = self.expected.get(key) == Some(value)
                    || (matches!(key, "stream" | "store") && value.is_boolean())
                    || (matches!(key, "max_tokens" | "max_output_tokens") && value.is_u64());
                sanitized.insert(
                    key.into(),
                    if allowed {
                        value.clone()
                    } else {
                        Value::String("[redacted]".into())
                    },
                );
            }
        }
        (self.observer)(ProbeEvent::Request(Value::Object(sanitized)));
    }
}
