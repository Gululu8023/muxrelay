//! 单次发送的生成超时。每次允许的重试都会新建计时器，队列、准入和本地等待不计时。
use super::{Failure, QualityCheckTimeouts, service::classify};
use gateway_core::{
    engine::probe::{AccountProbeError, AccountProbeResult, ProbeEvent, ProbeRetry},
    error::ProviderErrorKind,
    lifecycle::CancellationToken,
    upstream::UpstreamSendState,
};
use std::{sync::Mutex, time::Duration};
use tokio::{sync::Notify, time::Instant};

pub(super) struct Outcome {
    pub(super) state: &'static str,
    pub(super) retry: ProbeRetry,
    pub(super) error: Option<Failure>,
}

#[derive(Default, Clone, Copy)]
struct State {
    started: bool,
    received: bool,
    status: Option<u16>,
    generated: bool,
    deadline: Option<Instant>,
}

pub(super) struct AttemptClock {
    timeouts: QualityCheckTimeouts,
    state: Mutex<State>,
    changed: Notify,
}

impl AttemptClock {
    pub(super) fn new(timeouts: QualityCheckTimeouts) -> Self {
        Self {
            timeouts,
            state: Mutex::default(),
            changed: Notify::new(),
        }
    }

    /// 仅向记录层交付有效载荷。到期后的清理仍可能产生事件，不得写回迟到的文本或终态。
    pub(super) fn observe(&self, event: &ProbeEvent) -> bool {
        let mut state = self.state.lock().expect("quality clock");
        let now = Instant::now();
        if state.deadline.is_some_and(|deadline| deadline <= now) {
            return false;
        }
        match event {
            ProbeEvent::Sending if !state.started => {
                state.started = true;
                state.deadline =
                    Some(now + Duration::from_secs(self.timeouts.first_response_seconds.into()));
            }
            ProbeEvent::Response(status) => {
                state.received = true;
                state.status = status.or(state.status);
                return false;
            }
            ProbeEvent::Text(text) if text.is_empty() => return false,
            ProbeEvent::Progress | ProbeEvent::Text(_) => {
                state.received = true;
                state.generated = true;
                if state.deadline.is_some() {
                    state.deadline =
                        Some(now + Duration::from_secs(self.timeouts.idle_seconds.into()));
                }
            }
            ProbeEvent::Completed(_) => {
                state.received = true;
                state.deadline = None;
            }
            _ => return true,
        }
        self.changed.notify_one();
        matches!(event, ProbeEvent::Text(_) | ProbeEvent::Completed(_))
    }

    fn snapshot(&self) -> State {
        *self.state.lock().expect("quality clock")
    }

    async fn expired(&self) -> State {
        loop {
            let state = self.snapshot();
            if let Some(deadline) = state.deadline {
                if Instant::now() >= deadline {
                    return state;
                }
                // 首次进展可能换成更短的空闲时限。到点再读一次，避免旧定时器覆盖续期。
                tokio::select! {
                    () = self.changed.notified() => {}
                    () = tokio::time::sleep_until(deadline) => {}
                }
            } else {
                self.changed.notified().await;
            }
        }
    }

    pub(super) async fn run(
        &self,
        probe: impl Future<Output = Result<AccountProbeResult, AccountProbeError>>,
        cancel: &CancellationToken,
    ) -> Outcome {
        tokio::pin!(probe);
        let expired = tokio::select! {
            biased;
            () = cancel.cancelled() => None,
            state = self.expired() => Some(state),
            result = &mut probe => {
                let state = self.snapshot();
                // 一次 poll 内也可能跨过时限并直接返回结果，此时不能把迟到的完成当作成功。
                if state.deadline.is_some_and(|deadline| deadline <= Instant::now()) {
                    cancel.cancel();
                    return Self::interrupted(state, true);
                }
                return Self::result(state, result);
            },
        };
        // 让 Core 在下一次 poll 收敛取消并释放租约。异常清理也不能永久占住检测名额。
        cancel.cancel();
        let _ = tokio::time::timeout(Duration::from_secs(2), probe).await;
        Self::interrupted(
            expired.unwrap_or_else(|| self.snapshot()),
            expired.is_some(),
        )
    }

    fn interrupted(state: State, timeout: bool) -> Outcome {
        Outcome {
            state: if state.received {
                "sent"
            } else if state.started {
                "ambiguous"
            } else {
                "unknown"
            },
            retry: ProbeRetry::Prohibited,
            error: timeout.then(|| Failure {
                code: if state.generated {
                    "generation_idle_timeout"
                } else {
                    "first_response_timeout"
                }
                .into(),
                status: state.status,
                until: None,
            }),
        }
    }

    fn result(state: State, result: Result<AccountProbeResult, AccountProbeError>) -> Outcome {
        let Err(error) = result else {
            return Outcome {
                state: "sent",
                retry: ProbeRetry::Prohibited,
                error: None,
            };
        };
        let mut failure = classify(&error);
        failure.status = failure.status.or(state.status);
        if state.received
            && error.provider_kind() == Some(ProviderErrorKind::Transport)
            && failure.code == "upstream"
        {
            failure.code = "stream_interrupted".into();
        } else if error.provider_kind() == Some(ProviderErrorKind::Timeout)
            && error.upstream_response().is_none()
            && failure.code == "timeout"
        {
            failure.code = "transport_timeout".into();
        }
        // 上游响应能证明已发送，但响应头不能单独证明可重放的 429。
        let received = state.received || error.upstream_status().is_some();
        let retry = if state.generated || (received && error.retry() == ProbeRetry::NotSent) {
            ProbeRetry::Prohibited
        } else {
            error.retry()
        };
        Outcome {
            state: if received {
                "sent"
            } else {
                error
                    .send_state()
                    .map_or("unknown", UpstreamSendState::as_str)
            },
            retry,
            error: Some(failure),
        }
    }
}
