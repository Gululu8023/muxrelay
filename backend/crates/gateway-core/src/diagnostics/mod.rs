//! 请求诊断与操作故障的观测合同，不参与路由、重试或客户端协议决策

mod capture;
mod failure;
mod quality;
mod selection;
mod stream;
mod trace;

pub use capture::{body_fingerprint, diagnostic_headers, diagnostic_json, json_fingerprint};
pub use failure::{ObservationBufferHealth, OperationalDiagnostics, OperationalFailure};
pub(crate) use quality::QualityCapture;
pub use quality::{ProbeEvent, ProbeObserver};
pub use stream::{StreamCapture, StreamFormat};
pub use trace::{
    MAX_REQUEST_DUMP_INSPECTION_BYTES, MAX_TRACE_SNAPSHOT_BYTES, TraceContext,
    request_dump_body_is_safe, request_dump_header_is_safe, request_dump_header_value_is_safe,
    request_dump_value_is_safe,
};
