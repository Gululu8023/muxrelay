//! 系统管理接口的查询与请求 wire contract

//!
//! 这里不依赖更新服务或进程控制；应用层通过窄端口提供系统操作事实

use crate::auth::SessionState;

use std::convert::Infallible;

use axum::{
    Router,
    extract::State,
    http::StatusCode,
    response::{
        IntoResponse,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{get, post},
};
use futures::{Stream, StreamExt};
use gateway_admin::model::system::{
    SystemOperationAccepted, SystemOperationKind, SystemOperationState, SystemOperationStatus,
    SystemUpdateChannel, SystemUpdateCheck, SystemUpdateDetail, SystemUpdateEvent,
    SystemUpdateEventLevel, SystemUpdatePolicy, SystemUpdateStatus, SystemVersion,
};
use serde::{Deserialize, Serialize};

use super::{
    AdminAuth, AdminEnvelope, AdminError, AdminJson, AdminQuery, AdminResponse,
    wire::map_admin_service_error,
};

async fn config_status<S>(_auth: AdminAuth, State(state): State<S>) -> impl IntoResponse
where
    S: SessionState + Send + Sync,
{
    AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(serde_json::json!({
            "appliedRevision": state.admin_services().applied_config_revision(),
        })),
    )
}

/// 更新详情查询参数
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateDetailQuery {
    #[serde(default)]
    refresh: bool,
    #[serde(default)]
    summary_only: bool,
    channel: Option<SystemUpdateChannel>,
}

impl UpdateDetailQuery {
    #[must_use]
    pub const fn channel(&self) -> Option<SystemUpdateChannel> {
        self.channel
    }

    /// 摘要只读取发布索引；手动刷新有独立的最短间隔
    #[must_use]
    pub const fn check(&self) -> SystemUpdateCheck {
        if self.summary_only {
            SystemUpdateCheck::Summary
        } else if self.refresh {
            SystemUpdateCheck::Refresh
        } else {
            SystemUpdateCheck::Detail
        }
    }
}

/// 执行更新请求
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateRequest {
    target_version: String,
    channel: Option<SystemUpdateChannel>,
}

/// 回滚和重启只接受操作者已经确认的安装目标
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SystemTargetRequest {
    target_version: String,
}

impl UpdateRequest {
    /// 取出确认的目标版本原值，由更新领域负责版本规范化和校验
    #[must_use]
    pub fn into_target_version(self) -> String {
        self.target_version
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SystemVersionView {
    version: String,
    git_sha: String,
    build_time: String,
    deployment_mode: String,
    deployment_mode_label: String,
    update_channel: String,
    latest_version: String,
    has_update: bool,
    update_cached: bool,
    update_warning: Option<String>,
    timezone: &'static str,
}

impl SystemVersionView {
    fn new(version: SystemVersion, timezone: gateway_core::time::DeploymentTimeZone) -> Self {
        Self {
            deployment_mode_label: deployment_mode_label(&version.deployment_mode).to_owned(),
            version: version.version,
            git_sha: version.git_sha,
            build_time: version.build_time,
            deployment_mode: version.deployment_mode,
            update_channel: version.update_channel,
            latest_version: version.latest_version,
            has_update: version.has_update,
            update_cached: version.update_cached,
            update_warning: version.update_warning,
            timezone: timezone.name(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SystemUpdateDetailView {
    policy: SystemUpdatePolicy,
    current_version: String,
    latest_version: String,
    has_update: bool,
    deployment_mode: String,
    deployment_mode_label: String,
    build_type: String,
    build_type_label: String,
    release_url: Option<String>,
    notes: Option<String>,
    cached: bool,
    update_supported: bool,
    unsupported_reason: Option<String>,
    unsupported_reason_code: Option<&'static str>,
    warning: Option<String>,
    warning_code: Option<&'static str>,
    retry_at: Option<String>,
    retry_at_display: Option<String>,
}

impl From<(SystemUpdateDetail, crate::time::TimePresenter)> for SystemUpdateDetailView {
    fn from((detail, time): (SystemUpdateDetail, crate::time::TimePresenter)) -> Self {
        Self {
            deployment_mode_label: deployment_mode_label(&detail.deployment_mode).to_owned(),
            build_type_label: build_type_label(&detail.build_type),
            policy: detail.policy,
            current_version: detail.current_version,
            latest_version: detail.latest_version,
            has_update: detail.has_update,
            deployment_mode: detail.deployment_mode,
            build_type: detail.build_type,
            release_url: detail.release_url,
            notes: detail.notes,
            cached: detail.cached,
            update_supported: detail.update_supported,
            unsupported_reason_code: detail
                .unsupported_reason
                .as_deref()
                .and_then(update_message_code),
            unsupported_reason: detail.unsupported_reason,
            warning_code: detail.warning.as_deref().and_then(update_message_code),
            warning: detail.warning,
            retry_at: detail.retry_at.map(|at| at.to_rfc3339()),
            retry_at_display: detail.retry_at.map(|at| time.label(at, "%m-%d %H:%M:%S")),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SystemOperationStateView {
    operation_id: Option<String>,
    kind: Option<&'static str>,
    status: &'static str,
    target_version: Option<String>,
    message: Option<String>,
    message_code: Option<&'static str>,
    error: Option<String>,
    error_code: Option<&'static str>,
    started_at: Option<String>,
    started_at_display: Option<String>,
    finished_at: Option<String>,
    finished_at_display: Option<String>,
}

impl From<(SystemOperationState, crate::time::TimePresenter)> for SystemOperationStateView {
    fn from((operation, time): (SystemOperationState, crate::time::TimePresenter)) -> Self {
        Self {
            operation_id: operation.operation_id,
            kind: operation.kind.map(operation_kind_name),
            status: operation_status_name(operation.status),
            target_version: operation.target_version,
            message_code: operation.message.as_deref().and_then(update_message_code),
            message: operation.message,
            error_code: operation.error.as_deref().and_then(update_message_code),
            error: operation.error,
            started_at_display: operation
                .started_at
                .as_ref()
                .map(|value| time.datetime(value)),
            started_at: operation.started_at.map(|value| value.to_rfc3339()),
            finished_at_display: operation
                .finished_at
                .as_ref()
                .map(|value| time.datetime(value)),
            finished_at: operation.finished_at.map(|value| value.to_rfc3339()),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SystemUpdateStatusView {
    previous_version: Option<String>,
    current_version: Option<String>,
    rollback_blocked_reason: Option<String>,
    need_restart: bool,
    operation: SystemOperationStateView,
}

impl From<(SystemUpdateStatus, crate::time::TimePresenter)> for SystemUpdateStatusView {
    fn from((status, time): (SystemUpdateStatus, crate::time::TimePresenter)) -> Self {
        Self {
            previous_version: status.previous_version,
            current_version: status.current_version,
            rollback_blocked_reason: status.rollback_blocked_reason,
            need_restart: status.need_restart,
            operation: SystemOperationStateView::from((status.operation, time)),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateAcceptedView {
    operation_id: String,
    deployment_mode: String,
    message: String,
    target_version: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RollbackAcceptedView {
    message: String,
    need_restart: bool,
    operation_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RestartAcceptedView {
    message: String,
    operation_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SystemUpdateEventView {
    id: String,
    operation_id: Option<String>,
    level: &'static str,
    step: Option<String>,
    message: String,
    terminal: bool,
    progress_percent: Option<u8>,
    at: String,
    at_display: String,
}

/// 构造固定 GET/POST 系统管理路由
pub fn router<S>() -> Router<S>
where
    S: SessionState + Clone + Send + Sync + 'static,
{
    Router::new()
        .route("/api/admin/system/config-status", get(config_status::<S>))
        .route("/api/admin/system/version", get(version::<S>))
        .route("/api/admin/system/time-range", get(time_range::<S>))
        .route("/api/admin/system/update/detail", get(update_detail::<S>))
        .route(
            "/api/admin/system/update/events",
            get(update_event_stream::<S>),
        )
        .route("/api/admin/system/update", post(perform_update::<S>))
        .route("/api/admin/system/update/status", get(update_status::<S>))
        .route("/api/admin/system/rollback", post(rollback::<S>))
        .route("/api/admin/system/restart", post(restart::<S>))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TimeRangeQuery {
    start_time: Option<String>,
    end_time: Option<String>,
    period: Option<String>,
    as_of: Option<i64>,
}

async fn time_range<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<TimeRangeQuery>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let timezone = state.admin_services().timezone();
    let range = crate::time::query_range(
        query.start_time.as_deref(),
        query.end_time.as_deref(),
        query.period.as_deref(),
        query.as_of,
        timezone,
        "today",
    )
    .map_err(|_| AdminError::invalid_time_range())?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(serde_json::json!({
            "start": range.start, "end": range.end, "timezone": timezone.name(),
        })),
    ))
}

async fn version<S>(
    _auth: AdminAuth,
    State(state): State<S>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let version = state
        .admin_services()
        .system()
        .version()
        .await
        .map_err(map_system_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(SystemVersionView::new(
            version,
            state.admin_services().timezone(),
        )),
    ))
}

async fn update_detail<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<UpdateDetailQuery>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let detail = state
        .admin_services()
        .system()
        .update_detail(query.check(), query.channel())
        .await
        .map_err(map_system_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(SystemUpdateDetailView::from((
            detail,
            crate::time::TimePresenter::new(state.admin_services().timezone()),
        ))),
    ))
}

async fn update_event_stream<S>(
    _auth: AdminAuth,
    State(state): State<S>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, AdminError>
where
    S: SessionState + Send + Sync,
{
    let time = crate::time::TimePresenter::new(state.admin_services().timezone());
    let stream = state
        .admin_services()
        .system()
        .update_events()
        .map(move |message| {
            let id = message.id.clone();
            let data = SystemUpdateEventView::from((message, time))
                .into_json()
                .to_string();
            Ok(Event::default().event("update").id(id).data(data))
        });
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

async fn perform_update<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    payload: Option<AdminJson<UpdateRequest>>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let (target, channel) = payload.map_or((None, None), |AdminJson(value)| {
        (Some(value.target_version), value.channel)
    });
    let result = state
        .admin_services()
        .system()
        .perform_update(target, channel)
        .await
        .map_err(map_system_error)?;
    let SystemOperationAccepted::Update {
        operation_id,
        deployment_mode,
        message,
        target_version,
    } = result
    else {
        return Err(AdminError::internal());
    };
    Ok(AdminResponse::new(
        StatusCode::ACCEPTED,
        AdminEnvelope::ok(UpdateAcceptedView {
            operation_id,
            deployment_mode,
            message,
            target_version,
        }),
    ))
}

async fn update_status<S>(
    _auth: AdminAuth,
    State(state): State<S>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let time = crate::time::TimePresenter::new(state.admin_services().timezone());
    let status = state
        .admin_services()
        .system()
        .update_status()
        .await
        .map_err(map_system_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(SystemUpdateStatusView::from((status, time))),
    ))
}

async fn rollback<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminJson(payload): AdminJson<SystemTargetRequest>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let result = state
        .admin_services()
        .system()
        .rollback(payload.target_version)
        .await
        .map_err(map_system_error)?;
    let SystemOperationAccepted::Rollback {
        operation_id,
        message,
        need_restart,
    } = result
    else {
        return Err(AdminError::internal());
    };
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(RollbackAcceptedView {
            message,
            need_restart,
            operation_id,
        }),
    ))
}

async fn restart<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminJson(payload): AdminJson<SystemTargetRequest>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let result = state
        .admin_services()
        .system()
        .restart(payload.target_version)
        .await
        .map_err(map_system_error)?;
    let SystemOperationAccepted::Restart {
        operation_id,
        message,
    } = result
    else {
        return Err(AdminError::internal());
    };
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(RestartAcceptedView {
            message,
            operation_id,
        }),
    ))
}

impl From<(SystemUpdateEvent, crate::time::TimePresenter)> for SystemUpdateEventView {
    fn from((event, time): (SystemUpdateEvent, crate::time::TimePresenter)) -> Self {
        Self {
            id: event.id,
            operation_id: event.operation_id,
            level: update_event_level_name(event.level),
            step: event.step,
            message: event.message,
            terminal: event.terminal,
            progress_percent: event.progress_percent,
            at_display: time.time(&event.occurred_at),
            at: event.occurred_at.to_rfc3339(),
        }
    }
}

impl SystemUpdateEventView {
    fn into_json(self) -> serde_json::Value {
        serde_json::json!({
            "id": self.id,
            "operationId": self.operation_id,
            "level": self.level,
            "step": self.step,
            "message": self.message,
            "terminal": self.terminal,
            "progressPercent": self.progress_percent,
            "at": self.at, "atDisplay": self.at_display,
        })
    }
}

// 历史状态文件只保存展示原文；仅精确识别已知静态消息，动态及未知诊断保持原文。
// 稳定码供客户端按当前语言展示，不改变 Host 的状态、错误分类或持久化格式。
fn update_message_code(message: &str) -> Option<&'static str> {
    Some(match message {
        "在线更新需要官方发布构建" => "official_build_required",
        "当前版本不符合发行命名规范，无法确定更新通道" => {
            "invalid_release_version"
        }
        "实验构建必须使用 exp.N 版本，无法在线更新" => {
            "experimental_version_required"
        }
        "检查更新需要配置 MUXRELAY_UPDATE_REPOSITORY" => "repository_required",
        "更新仓库格式应为 owner/repository" => "invalid_repository",
        "发行查询地址格式无效" => "invalid_api_url",
        "发行查询地址不能包含认证信息、查询参数或片段" => {
            "api_url_credentials"
        }
        "发行查询地址的路径必须为 /repos" => "api_url_path",
        "本地发行查询地址必须使用 HTTP 或 HTTPS" => "local_api_scheme",
        "发行查询地址必须为 https://api.github.com/repos" => "trusted_api_url",
        "尚未配置管理页面文件目录，无法在线更新" => "web_directory_required",
        "操作正在执行" => "operation_running",
        "操作已完成" => "operation_completed",
        "服务重启已确认" => "restart_confirmed",
        "已安排服务重启" => "restart_scheduled",
        "等待服务重启并确认运行文件" => "restart_waiting",
        "正在获取发行信息" => "release_loading",
        "正在下载更新包" => "archive_downloading",
        "正在安装更新文件" => "files_installing",
        "更新任务已中断，请重新发起更新" => "update_interrupted",
        "服务已启动，但运行版本或文件与重启目标不一致" => "restart_mismatch",
        "检查更新超时" => "check_timeout",
        "远端最新版本已变化，请重新检查并确认" => "target_changed",
        "发布索引指向的 Release 不存在" => "release_missing",
        "安装前版本复核超时" => "preflight_timeout",
        "GitHub 暂时限制了更新检查" => "rate_limited",
        "更新仓库缺少发布索引" => "index_missing",
        "发布索引格式无效" => "index_invalid",
        "发布索引缺少有效的 published 通道表" => "published_channels_missing",
        "GitHub 发行信息格式无效" => "release_invalid",
        "GitHub 发行身份与发布索引不符" => "release_identity_mismatch",
        "部署代理配置不合法" => "proxy_invalid",
        "无法初始化发行查询连接" => "query_client_failed",
        "无法查询 GitHub 发行版本" => "query_failed",
        "GitHub 发行元数据超出大小限制" => "metadata_too_large",
        "读取 GitHub 发行元数据失败" => "metadata_read_failed",
        "所选更新通道尚未发布" => "channel_unpublished",
        "发布索引中的版本号无效" => "index_version_invalid",
        "发布索引中的版本不属于所选通道" => "index_channel_mismatch",
        "安装文件不完整，请核对部署后重试" => "installation_incomplete",
        "无法核对安装文件" => "installation_check_failed",
        "没有可用于回滚的程序备份" => "backup_missing",
        "程序文件回滚失败" => "binary_rollback_failed",
        "无法创建更新临时目录" => "temp_directory_failed",
        "无法分配更新临时目录" => "temp_allocation_failed",
        "发行版本缺少 checksums.txt 校验文件，无法安全更新" => "checksum_missing",
        "更新文件下载地址格式无效" => "download_url_invalid",
        "更新文件必须通过 HTTPS 下载" => "download_https_required",
        "更新文件下载地址缺少主机名" => "download_host_missing",
        "更新文件下载地址不在受信任的发行站点范围内" => {
            "download_host_untrusted"
        }
        "无法初始化下载连接" => "download_client_failed",
        "无法确定当前程序位置" => "executable_path_failed",
        "更新包大小无效或超出限制" => "archive_size_invalid",
        "更新包下载失败" => "archive_download_failed",
        "下载文件大小与发行信息不一致" => "archive_size_mismatch",
        "无法创建下载文件" => "download_file_create_failed",
        "更新包下载中断" => "archive_download_interrupted",
        "下载文件超过发行信息声明的大小，已停止更新" => {
            "archive_size_exceeded"
        }
        "无法保存下载内容" => "download_write_failed",
        "无法完成下载文件写入" => "download_sync_failed",
        "校验文件大小无效或超出限制" => "checksum_size_invalid",
        "校验文件下载失败" => "checksum_download_failed",
        "校验文件读取失败" => "checksum_read_failed",
        "校验文件大小与发行信息不一致" => "checksum_size_mismatch",
        "校验文件编码无效，无法校验更新包" => "checksum_encoding_invalid",
        "校验文件中缺少当前更新包的校验值" => "checksum_entry_missing",
        "更新包校验失败，请重新下载" => "checksum_mismatch",
        "无法打开待校验文件" => "checksum_file_open_failed",
        "无法读取待校验文件" => "checksum_file_read_failed",
        "无法启动替换进程" => "replacement_start_failed",
        "当前程序不是普通文件，无法在线重启" => "executable_not_file",
        "当前程序没有执行权限，无法在线重启" => "executable_not_executable",
        "无法打开更新包" => "archive_open_failed",
        "无法读取更新包" => "archive_read_failed",
        "更新包内容损坏，请重新下载" => "archive_corrupt",
        "更新包中的文件路径无效" => "archive_path_invalid",
        "更新包包含不安全的文件路径，已停止更新" => "archive_path_unsafe",
        "更新包解压后的大小或文件数量超出限制" => "archive_limits_exceeded",
        "更新包包含重复的程序文件" => "archive_binary_duplicate",
        "无法解压程序文件" => "binary_extract_failed",
        "无法创建管理页面目录" => "web_directory_failed",
        "无法解压管理页面文件" => "web_extract_failed",
        "更新包缺少网关程序文件" => "archive_binary_missing",
        "无法设置程序执行权限" => "executable_permission_failed",
        "服务关闭，更新已中断" => "shutdown_interrupted",
        "无法确定更新临时目录位置" => "temp_path_failed",
        "回滚后的安装文件与备份不一致" => "rollback_mismatch",
        "更新校验失败，且无法恢复原文件" => "verification_recovery_failed",
        "无法移除旧的程序备份" => "binary_backup_remove_failed",
        "无法备份程序文件" => "binary_backup_failed",
        "无法替换程序文件" => "binary_replace_failed",
        "无法移除旧的管理页面文件备份" => "web_backup_remove_failed",
        "无法备份管理页面文件" => "web_backup_failed",
        "管理页面文件回滚失败" => "web_rollback_failed",
        "无法替换安装目录内容" => "directory_replace_failed",
        _ => return None,
    })
}

fn deployment_mode_label(mode: &str) -> &'static str {
    match mode {
        "docker" => "Docker",
        "binary" => "二进制",
        _ => "源码运行",
    }
}

fn build_type_label(build_type: &str) -> String {
    match build_type {
        "release" => "正式构建",
        "source" => "源码构建",
        "dev" => "开发构建",
        value => value,
    }
    .to_owned()
}

const fn operation_kind_name(kind: SystemOperationKind) -> &'static str {
    match kind {
        SystemOperationKind::Update => "update",
        SystemOperationKind::Rollback => "rollback",
        SystemOperationKind::Restart => "restart",
    }
}

const fn operation_status_name(status: SystemOperationStatus) -> &'static str {
    match status {
        SystemOperationStatus::Idle => "idle",
        SystemOperationStatus::Running => "running",
        SystemOperationStatus::Succeeded => "succeeded",
        SystemOperationStatus::Failed => "failed",
    }
}

const fn update_event_level_name(level: SystemUpdateEventLevel) -> &'static str {
    match level {
        SystemUpdateEventLevel::Info => "info",
        SystemUpdateEventLevel::Warning => "warning",
        SystemUpdateEventLevel::Success => "success",
        SystemUpdateEventLevel::Error => "error",
    }
}

fn map_system_error(error: gateway_admin::model::AdminError) -> AdminError {
    map_admin_service_error(error)
}
