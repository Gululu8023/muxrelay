//! 每个部署本地维护独立参考库。仅访问官方公开清单和分片，禁用重定向，不使用 SDK 的远程请求。
use chrono::{DateTime, Utc};
use gateway_admin::{
    model::AdminError,
    quality::{Bank, BankAction, BankManager},
};
use gateway_core::task::{
    ScheduledTask, WorkerContribution, WorkerCycleContext, WorkerDefinitionError, WorkerId,
    WorkerKind, WorkerRegistration, WorkerRunnable, WorkerSchedule, WorkerTaskError,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
    time::Duration,
};
const INITIAL: &[u8] = include_bytes!("bundle.json");
const DATA: &[u8] = include_bytes!("shared_detector.bin.zst");
const MAX_DOWNLOAD: usize = 32 * 1024 * 1024;
const MAX_DECODED: u64 = 128 * 1024 * 1024;
const FILE: &str = "shared_detector.bin";

#[derive(Clone, Serialize, Deserialize)]
struct Metadata {
    current: String,
    previous: Option<String>,
    #[serde(default)]
    previous_version: Option<String>,
    skipped: Option<Skipped>,
    auto: bool,
    checked: Option<DateTime<Utc>>,
    latest: Option<String>,
    result: String,
    /// 最近一次更新或回退是否失败
    #[serde(default)]
    failed: bool,
}
#[derive(Clone, Serialize, Deserialize)]
struct Skipped {
    built_at: DateTime<Utc>,
    sha256: String,
}
impl Skipped {
    fn blocks(&self, m: &Manifest) -> bool {
        self.sha256 == m.files[FILE].sha256
            || m.built_at
                .parse::<DateTime<Utc>>()
                .is_ok_and(|v| v <= self.built_at)
    }
}
#[derive(Deserialize)]
struct Model {
    id: String,
}
#[derive(Deserialize)]
struct File {
    bytes: usize,
    sha256: String,
    parts: Vec<String>,
}
#[derive(Deserialize)]
struct Manifest {
    schema: String,
    detector_schema: String,
    built_at: String,
    models: Vec<Model>,
    files: BTreeMap<String, File>,
}

fn incompatible() -> AdminError {
    AdminError::invalid("指纹库格式不兼容，请升级 MuxRelay")
}
fn corrupt() -> AdminError {
    AdminError::invalid("指纹库长度、摘要或数据校验失败")
}
fn disk(_: std::io::Error) -> AdminError {
    AdminError::unavailable("无法读写指纹库目录")
}
fn network(_: reqwest::Error) -> AdminError {
    AdminError::unavailable("无法访问 Dubias 官方数据源")
}
fn checksum(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}
fn is_hash(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
}
impl Manifest {
    fn parse(data: &[u8]) -> Result<Self, AdminError> {
        let m: Self = serde_json::from_slice(data).map_err(|_| incompatible())?;
        if m.schema != "lmfpd-data-v1"
            || m.detector_schema != "shared-detector-v2"
            || m.built_at.parse::<DateTime<Utc>>().is_err()
            || m.models.is_empty()
            || m.models.len() > 2048
            || m.models
                .iter()
                .any(|v| v.id.is_empty() || v.id.len() > 256 || v.id.chars().any(char::is_control))
            || m.models.iter().map(|v| &v.id).collect::<HashSet<_>>().len() != m.models.len()
        {
            return Err(incompatible());
        }
        let f = m.files.get(FILE).ok_or_else(incompatible)?;
        if !is_hash(&f.sha256)
            || !(1..=MAX_DOWNLOAD).contains(&f.bytes)
            || !(1..=32).contains(&f.parts.len())
            || f.parts.iter().enumerate().any(|(index, p)| {
                // 文件名前缀中的下划线属于官方协议；只接受十六进制摘要与顺序编号。
                let suffix = format!(".{index}.zst");
                p.strip_prefix("shared_detector.bin.")
                    .and_then(|s| s.strip_suffix(&suffix))
                    .is_none_or(|part| {
                        part.len() != 16 || !part.bytes().all(|b| b.is_ascii_hexdigit())
                    })
            })
        {
            return Err(incompatible());
        }
        Ok(m)
    }
}

/// 先在临时目录解压、验证并试载，再将唯一摘要对应目录写入状态。运行中的旧 Arc 无文件依赖。
fn install(root: &Path, manifest: &[u8], compressed: &[u8]) -> Result<Arc<Bank>, AdminError> {
    let m = Manifest::parse(manifest)?;
    let file = &m.files[FILE];
    if compressed.len() != file.bytes {
        return Err(corrupt());
    }
    let mut decoder = zstd::stream::Decoder::new(compressed).map_err(|_| corrupt())?;
    decoder.window_log_max(27).map_err(|_| corrupt())?;
    let mut data = Vec::new();
    decoder
        .take(MAX_DECODED + 1)
        .read_to_end(&mut data)
        .map_err(|_| corrupt())?;
    if data.len() as u64 > MAX_DECODED || checksum(&data) != file.sha256 {
        return Err(corrupt());
    }
    let hash = checksum(manifest);
    // 所有写入共用一把锁及固定暂存目录。即使 SDK 加载失败，也不会按版本累积临时文件。
    let stage = root.join("install.partial");
    fs::create_dir_all(&stage).map_err(disk)?;
    fs::write(stage.join("unified_bank.json"), manifest).map_err(disk)?;
    fs::write(stage.join(FILE), data).map_err(disk)?;
    let bank = Bank::open(
        &stage,
        m.built_at,
        m.models.into_iter().map(|v| v.id).collect(),
    )?;
    let target = root.join(&hash);
    if target.exists() {
        if let Ok(existing) = restore(root, &hash) {
            return Ok(existing);
        }
        // 仅替换同一摘要的损坏缓存；状态与上一次可用库保持不变。
        fs::remove_dir_all(&target).map_err(disk)?;
    }
    fs::rename(stage, target).map_err(disk)?;
    Ok(Arc::new(bank))
}
fn restore(root: &Path, hash: &str) -> Result<Arc<Bank>, AdminError> {
    if !is_hash(hash) {
        return Err(corrupt());
    }
    let dir = root.join(hash);
    let raw = fs::read(dir.join("unified_bank.json")).map_err(disk)?;
    if checksum(&raw) != hash {
        return Err(corrupt());
    }
    let m = Manifest::parse(&raw)?;
    let data = fs::read(dir.join(FILE)).map_err(disk)?;
    if data.len() as u64 > MAX_DECODED || checksum(&data) != m.files[FILE].sha256 {
        return Err(corrupt());
    }
    drop(data);
    Bank::open(
        &dir,
        m.built_at,
        m.models.into_iter().map(|v| v.id).collect(),
    )
    .map(Arc::new)
}

pub struct Library {
    root: PathBuf,
    state: RwLock<(Metadata, Arc<Bank>)>,
    update: Arc<tokio::sync::Mutex<()>>,
}
impl Library {
    pub fn open(runtime: &Path) -> Result<Arc<Self>, AdminError> {
        let root = runtime.join("dubias");
        fs::create_dir_all(&root).map_err(disk)?;
        let initial = checksum(INITIAL);
        let mut meta = match fs::read(root.join("state.json")) {
            Ok(data) => serde_json::from_slice::<Metadata>(&data)
                .ok()
                .filter(|m| {
                    is_hash(&m.current)
                        && m.previous.as_ref().is_none_or(|v| is_hash(v))
                        && m.skipped.as_ref().is_none_or(|s| is_hash(&s.sha256))
                })
                .unwrap_or_else(|| Metadata {
                    current: initial.clone(),
                    previous: None,
                    previous_version: None,
                    skipped: None,
                    // 原策略未知时不能推测用户允许联网。
                    auto: false,
                    checked: None,
                    latest: None,
                    result: "更新状态损坏，已恢复内置库并暂停自动更新".into(),
                    failed: true,
                }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Metadata {
                current: initial.clone(),
                previous: None,
                previous_version: None,
                skipped: None,
                auto: true,
                checked: None,
                latest: None,
                result: "内置初始库".into(),
                failed: false,
            },
            Err(e) => return Err(disk(e)),
        };
        let bank = match restore(&root, &meta.current) {
            Ok(bank) => bank,
            Err(_) => {
                let previous = meta
                    .previous
                    .take()
                    .and_then(|p| restore(&root, &p).ok().map(|b| (p, b)));
                meta.previous_version = None;
                if meta.current != initial {
                    meta.result = "缓存损坏，已恢复可用库".into();
                    meta.failed = true;
                }
                if let Some((p, b)) = previous {
                    meta.current = p;
                    b
                } else {
                    meta.current = initial;
                    install(&root, INITIAL, DATA)?
                }
            }
        };
        persist(&root, &meta)?;
        Ok(Arc::new(Self {
            root,
            state: RwLock::new((meta, bank)),
            update: Arc::default(),
        }))
    }
    fn snapshot(&self) -> (Metadata, Arc<Bank>) {
        self.state.read().expect("bank").clone()
    }
    pub fn worker(self: Arc<Self>) -> Result<WorkerContribution, WorkerDefinitionError> {
        // 本地库不与其它实例共享磁盘；不使用集群 leader 租约。
        let id = WorkerId::try_new(WorkerKind::DubiasUpdate, "host")?;
        let schedule = WorkerSchedule::try_new(
            Duration::from_secs(60),
            Duration::from_secs(10),
            Duration::from_secs(60),
            Duration::from_secs(300),
            Duration::from_secs(60),
        )?;
        Ok(WorkerContribution::Registration(
            WorkerRegistration::try_new(
                id,
                WorkerRunnable::Scheduled {
                    schedule,
                    lease: None,
                    task: Box::new(Updater(self)),
                },
            )?,
        ))
    }
    async fn refresh(
        &self,
        meta: &mut Metadata,
        current: &Arc<Bank>,
        action: BankAction,
        automatic: bool,
        lock: Arc<tokio::sync::OwnedMutexGuard<()>>,
    ) -> Result<Arc<Bank>, AdminError> {
        match action {
            BankAction::Enable | BankAction::Disable => {
                meta.auto = action == BankAction::Enable;
                return Ok(current.clone());
            }
            BankAction::Rollback => {
                let old = meta
                    .previous
                    .clone()
                    .ok_or_else(|| AdminError::conflict("没有可回退版本"))?;
                let bank = restore(&self.root, &old)?;
                let raw = fs::read(self.root.join(&meta.current).join("unified_bank.json"))
                    .map_err(disk)?;
                let manifest = Manifest::parse(&raw)?;
                meta.skipped = Some(Skipped {
                    built_at: current.version.parse().map_err(|_| corrupt())?,
                    sha256: manifest.files[FILE].sha256.clone(),
                });
                meta.previous = Some(std::mem::replace(&mut meta.current, old));
                meta.previous_version = Some(current.version.clone());
                meta.result = "已回退，自动检查将跳过该版本".into();
                return Ok(bank);
            }
            _ => {}
        }
        meta.checked = Some(Utc::now());
        let client = gateway_egress::http_client(None)
            .map_err(|_| AdminError::unavailable("代理不可用"))?
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(60))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .map_err(network)?;
        let mut raw = Vec::new();
        download(&client, "bundle.json", &mut raw, 1024 * 1024).await?;
        let m = Manifest::parse(&raw)?;
        meta.latest = Some(m.built_at.clone());
        let hash = checksum(&raw);
        if hash == meta.current
            || m.files[FILE].sha256
                == Manifest::parse(
                    &fs::read(self.root.join(&meta.current).join("unified_bank.json"))
                        .map_err(disk)?,
                )?
                .files[FILE]
                    .sha256
        {
            // 清单可能只更新了时间而数据相同，不能提示有新版本。
            meta.latest = Some(current.version.clone());
            meta.result = "已是最新版本".into();
            return Ok(current.clone());
        }
        if automatic && meta.skipped.as_ref().is_some_and(|s| s.blocks(&m)) {
            meta.result = "已跳过手动回退版本".into();
            return Ok(current.clone());
        }
        if m.built_at.parse::<DateTime<Utc>>().map_err(|_| corrupt())?
            <= current
                .version
                .parse::<DateTime<Utc>>()
                .map_err(|_| corrupt())?
        {
            return Err(AdminError::conflict("官方库时间未递增，保留当前版本"));
        }
        if action == BankAction::Check {
            meta.result = "发现新版本，等待更新".into();
            return Ok(current.clone());
        }
        let bank = if let Ok(cached) = restore(&self.root, &hash) {
            cached
        } else {
            let mut compressed = Vec::new();
            for part in &m.files[FILE].parts {
                download(
                    &client,
                    &format!("chunks/{part}"),
                    &mut compressed,
                    m.files[FILE].bytes,
                )
                .await?;
            }
            let root = self.root.clone();
            // HTTP 请求被取消不会取消已运行的阻塞任务，安装线程也要持有写锁。
            tokio::task::spawn_blocking(move || {
                let _lock = lock;
                install(&root, &raw, &compressed)
            })
            .await
            .map_err(|_| incompatible())??
        };
        meta.previous = Some(std::mem::replace(&mut meta.current, hash));
        meta.previous_version = Some(current.version.clone());
        meta.skipped = None;
        meta.result = "已校验并启用新版本".into();
        Ok(bank)
    }
    async fn apply(&self, action: BankAction, automatic: bool) -> Result<Value, AdminError> {
        let lock = Arc::new(self.update.clone().lock_owned().await);
        let (mut meta, current) = self.snapshot();
        if automatic
            && (!meta.auto
                || meta
                    .checked
                    .is_some_and(|t| t + chrono::Duration::hours(24) > Utc::now()))
        {
            return Ok(Value::Null);
        }
        let before = meta.previous.clone();
        let result = self
            .refresh(&mut meta, &current, action, automatic, lock.clone())
            .await;
        if !matches!(action, BankAction::Enable | BankAction::Disable) {
            meta.failed = result.is_err();
        }
        if let Err(e) = &result {
            meta.result = e.message().to_owned();
        }
        persist(&self.root, &meta)?;
        *self.state.write().expect("bank") =
            (meta.clone(), result.as_ref().cloned().unwrap_or(current));
        if let Some(old) = before
            && is_hash(&old)
            && old != meta.current
            && Some(&old) != meta.previous.as_ref()
            && old != checksum(INITIAL)
            && fs::remove_dir_all(self.root.join(old)).is_err()
        {
            tracing::warn!("failed to prune obsolete Dubias data");
        }
        result.map(|_| self.status())
    }
}
fn persist(root: &Path, meta: &Metadata) -> Result<(), AdminError> {
    let tmp = root.join("state.tmp");
    fs::write(&tmp, serde_json::to_vec(meta).map_err(|_| corrupt())?).map_err(disk)?;
    fs::rename(tmp, root.join("state.json")).map_err(disk)
}
async fn download(
    client: &reqwest::Client,
    name: &str,
    body: &mut Vec<u8>,
    limit: usize,
) -> Result<(), AdminError> {
    let mut response = client
        .get(format!("https://lm.ikale.io/data/{name}"))
        .send()
        .await
        .map_err(network)?;
    if !response.status().is_success() {
        return Err(AdminError::unavailable(format!(
            "Dubias HTTP {}",
            response.status().as_u16()
        )));
    }
    while let Some(chunk) = response.chunk().await.map_err(network)? {
        if chunk.len() > limit.saturating_sub(body.len()) {
            return Err(corrupt());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(())
}
#[async_trait::async_trait]
impl BankManager for Library {
    fn current(&self) -> Arc<Bank> {
        self.snapshot().1
    }
    fn status(&self) -> Value {
        let (meta, bank) = self.snapshot();
        json!({"current":bank.version,"digest":meta.current,"models":bank.models,"previous":meta.previous,
            "previousVersion":meta.previous_version,"failed":meta.failed,
            "latest":meta.latest,"auto":meta.auto,"checked":meta.checked,"result":meta.result,"skipped":meta.skipped})
    }
    async fn change(&self, action: BankAction) -> Result<Value, AdminError> {
        self.apply(action, false).await
    }
}
struct Updater(Arc<Library>);

#[cfg(test)]
mod tests;
impl ScheduledTask for Updater {
    fn run_cycle(
        &self,
        context: WorkerCycleContext,
    ) -> futures::future::BoxFuture<'_, Result<(), WorkerTaskError>> {
        Box::pin(async move {
            tokio::select! {
                ()=context.cancellation().cancelled()=>Ok(()),
                res=self.0.apply(BankAction::Update,true)=>res.map(|_|()).map_err(|_|WorkerTaskError::safe("Dubias update failed; retaining verified reference data")),
            }
        })
    }
}
