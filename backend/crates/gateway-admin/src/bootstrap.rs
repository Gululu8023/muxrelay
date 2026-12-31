//! 管理服务与后台任务的启动组装，窄端口供服务器和 CLI 复用

use std::{path::Path, sync::Arc};

use gateway_core::{engine::probe::AccountProbe, runtime::SnapshotControl};

use crate::{
    AccountsService, AdminBundle, AdminConfig, AdminRuntimePorts, AdminServices, ClientConfig,
    CredentialsService, SettingsService, UsageDataService, backup,
    model::AdminError,
    ports::{self, provider::ProviderAdminRegistry, store::AdminStorePorts},
    reset_credit_worker, use_case,
    use_case::{
        account_groups::DefaultAccountGroupService,
        accounts::DefaultAccountsService,
        auth::{AuthService, DefaultAuthService},
        backup::DefaultBackupService,
        client_keys::DefaultClientKeyService,
        observability::DefaultObservabilityService,
        settings::DefaultSettingsService,
        system::DefaultSystemService,
    },
};

/// 校验配置、接入已组装的 Provider 注册表并完成默认管理员幂等初始化
///
/// # Errors
///
/// 配置非法或默认管理员初始化失败时返回错误
pub async fn initialize(
    mut config: AdminConfig,
    mut client_config: ClientConfig,
    store: AdminStorePorts,
    runtime: AdminRuntimePorts,
) -> Result<AdminBundle, AdminError> {
    let AdminRuntimePorts {
        quality,
        published_snapshot,
        timezone,
        pricing_source,
        providers,
        snapshot,
        account_probe: probe,
        proxy_probe,
        system,
        client_key_verifier,
    } = runtime;
    config
        .resolve_and_validate(Path::new("."))
        .map_err(|error| AdminError::invalid(error.to_string()))?;
    client_config
        .resolve_and_validate(Path::new("."))
        .map_err(|error| AdminError::invalid(error.to_string()))?;

    let auth = Arc::new(DefaultAuthService::new(
        &config,
        client_config.session_ttl_minutes,
        store.auth(),
        client_key_verifier.clone(),
    ));
    auth.ensure_default_admin(config.default_password.expose())
        .await?;

    let accounts = initialize_accounts(
        store.accounts(),
        store.account_runtime(),
        store.settings(),
        timezone,
        providers.clone(),
        snapshot.clone(),
        probe.clone(),
    );
    let backup_ports = store.backup();
    let backups = Arc::new(DefaultBackupService::new(
        backup_ports.repository(),
        backup_ports.object_store(),
        store.auth(),
        snapshot.clone(),
        timezone,
    ));
    let backup_task = backup::task::BackupTask::new(
        backup_ports.repository(),
        backup_ports.dump(),
        backup_ports.object_store(),
    )
    .with_privacy_store(backup_ports.privacy_store())
    .with_timezone(timezone);
    let system = Arc::new(DefaultSystemService::new(system));
    let observations: Arc<dyn ports::store::ObservabilityStore> = Arc::new(
        use_case::observability::CachedObservabilityStore::new(store.observability()),
    );
    let key_usage = Arc::new(use_case::key_usage::DefaultKeyUsageService::new(
        auth.clone(),
        client_key_verifier,
        store.client_keys(),
        observations.clone(),
        system.clone(),
        store.settings(),
    ));
    let credentials = Arc::new(CredentialsService::new(
        providers.clone(),
        store.accounts(),
        store.proxies(),
        snapshot.clone(),
    ));
    let import_tasks =
        use_case::import_tasks::DefaultImportTasksService::new(credentials.clone(), auth.clone());
    let import_task = use_case::import_tasks::ImportTaskWorker(import_tasks.clone());
    let settings = initialize_settings(
        store.settings(),
        snapshot.clone(),
        providers.clone(),
        pricing_source,
    );
    let usage_data = initialize_usage_data(store.usage_data(), store.settings(), providers.clone());
    let services = AdminServices {
        quality: match quality {
            Some(ports) => Some(
                crate::quality::QualityChecks::new(
                    ports,
                    providers.clone(),
                    published_snapshot.clone(),
                    store.accounts(),
                    store.account_runtime(),
                    probe,
                )
                .await?,
            ),
            None => None,
        },
        published_snapshot: published_snapshot.clone(),
        timezone,
        key_usage,
        proxies: Arc::new(use_case::proxies::DefaultProxiesService::new(
            store.proxies(),
            proxy_probe,
            snapshot.clone(),
            providers.clone(),
        )),
        auth,
        accounts: accounts.clone(),
        account_groups: Arc::new(DefaultAccountGroupService::new(
            store.account_groups(),
            store.account_runtime(),
            snapshot.clone(),
            published_snapshot,
        )),
        client_keys: Arc::new(DefaultClientKeyService::new(
            store.client_keys(),
            snapshot.clone(),
            providers.clone(),
        )),
        observability: Arc::new(DefaultObservabilityService::new(
            observations.clone(),
            store.accounts(),
            store.settings(),
            providers.clone(),
            timezone,
            system.clone(),
        )),
        settings,
        privacy: Arc::new(use_case::privacy::DefaultPrivacyService {
            store: store.settings(),
            providers: providers.clone(),
            snapshot: snapshot.clone(),
        }),
        usage_data,
        system,
        credentials,
        import_tasks,
        backups,
    };
    let worker_contributions = vec![
        backup_task.into_worker()?,
        import_task.into_worker()?,
        reset_credit_worker::ResetCreditAutomationTask {
            accounts: accounts.clone(),
            store: store.accounts(),
            settings: store.settings(),
        }
        .into_worker()?,
        crate::warmup_worker::ClaudeWarmupTask {
            accounts: accounts.clone(),
            settings: store.settings(),
            timezone,
        }
        .into_worker()?,
        crate::subscription_worker::AccountSubscriptionTask { accounts }.into_worker()?,
    ];
    Ok(AdminBundle {
        services,
        worker_contributions,
    })
}

/// 服务端与 CLI 复用账号用例，不随命令启动后台调度
#[must_use]
pub fn initialize_accounts(
    accounts: Arc<dyn ports::store::AccountStore>,
    account_runtime: Arc<dyn ports::store::AccountRuntimeStore>,
    settings: Arc<dyn ports::store::SettingsStore>,
    timezone: gateway_core::time::DeploymentTimeZone,
    providers: ProviderAdminRegistry,
    snapshot: Arc<dyn SnapshotControl>,
    probe: Arc<dyn AccountProbe>,
) -> Arc<dyn AccountsService> {
    Arc::new(DefaultAccountsService::new(
        accounts,
        account_runtime,
        settings,
        timezone,
        providers,
        snapshot,
        probe,
    ))
}

/// 设置服务不依赖 Web 管理会话，CLI 与服务器通过同一用例执行事务和发布
pub fn initialize_settings(
    store: Arc<dyn ports::store::SettingsStore>,
    snapshot: Arc<dyn SnapshotControl>,
    providers: ProviderAdminRegistry,
    pricing_source: Arc<dyn ports::pricing::PricingSource>,
) -> Arc<dyn SettingsService> {
    Arc::new(DefaultSettingsService::new(
        store,
        snapshot,
        providers,
        pricing_source,
    ))
}

/// 用量领域用例，宿主提供已验证的调用主体
#[must_use]
pub fn initialize_usage_data(
    store: Arc<dyn ports::usage_data::UsageDataStore>,
    settings: Arc<dyn ports::store::SettingsStore>,
    providers: ProviderAdminRegistry,
) -> Arc<dyn UsageDataService> {
    Arc::new(use_case::usage_data::DefaultUsageDataService::new(
        store, settings, providers,
    ))
}
