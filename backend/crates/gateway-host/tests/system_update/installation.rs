//! 验证安装状态恢复、外部文件变化与回滚备份校验

use super::*;

#[tokio::test]
async fn manual_image_replacement_should_clear_pending_state_and_invalid_backup() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    fixture
        .mount_release(
            &server,
            TARGET_VERSION,
            ArchiveKind::Safe,
            ChecksumKind::Valid,
        )
        .await;
    let service = fixture.service(&server);
    assert!(complete_update(&service, TARGET_VERSION).await.need_restart);
    // 模拟重建镜像：数据卷保留，应用文件和容器内备份被重新替换
    fixture.write_executable("manually-installed-binary");
    fs::remove_file(fixture.backup()).expect("remove image backup");
    let mut config = fixture.config(&format!("{}/repos", server.uri()));
    config.version = "1.1.0".into();
    config.deployment_mode = "docker".into();
    let redeployed = ProcessSystemOperations::new(CancellationToken::new(), config);
    let status = redeployed.update_status().await.expect("reconciled");
    assert!(!status.need_restart);
    assert_eq!(status.current_version.as_deref(), Some("1.1.0"));
    assert!(status.previous_version.is_none());
    assert_eq!(
        status.operation.target_version.as_deref(),
        Some(TARGET_VERSION)
    );
    assert!(
        redeployed
            .update_detail(SystemUpdateCheck::Refresh, None)
            .await
            .expect("check")
            .has_update
    );
    assert_eq!(
        complete_update(&redeployed, TARGET_VERSION)
            .await
            .operation
            .status,
        SystemOperationStatus::Succeeded
    );
}

#[tokio::test]
async fn rollback_after_restart_should_require_restart_even_for_a_lower_version() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    fixture
        .mount_release(
            &server,
            TARGET_VERSION,
            ArchiveKind::Safe,
            ChecksumKind::Valid,
        )
        .await;
    let service = fixture.service(&server);
    assert!(complete_update(&service, TARGET_VERSION).await.need_restart);
    let mut config = fixture.config(&format!("{}/repos", server.uri()));
    config.version = TARGET_VERSION.into();
    let restarted = ProcessSystemOperations::new(CancellationToken::new(), config);
    let status = restarted.update_status().await.expect("new process");
    assert!(!status.need_restart);
    assert_eq!(status.previous_version.as_deref(), Some("1.0.0"));
    assert!(status.rollback_blocked_reason.is_none());
    restarted.rollback("1.0.0".into()).await.expect("rollback");
    let status = restarted.update_status().await.expect("pending rollback");
    assert!(status.need_restart);
    assert_eq!(status.current_version.as_deref(), Some("1.0.0"));
    let reverted = fixture.service(&server);
    let status = reverted.update_status().await.expect("rollback restarted");
    assert!(!status.need_restart);
    assert!(status.rollback_blocked_reason.is_none());
    reverted
        .rollback(TARGET_VERSION.into())
        .await
        .expect("swap back with matching migrations");
    let status = reverted.update_status().await.expect("swapped back");
    assert!(status.need_restart);
    assert_eq!(status.current_version.as_deref(), Some(TARGET_VERSION));
    assert_eq!(status.previous_version.as_deref(), Some("1.0.0"));
}

#[tokio::test]
async fn rollback_after_restart_should_require_matching_migration_evidence() {
    for (proof, reason) in [
        (
            serde_json::Value::Null,
            "无法确认备份版本的数据库迁移兼容性，已禁止在线回滚",
        ),
        (
            serde_json::json!("different-migration-set"),
            "备份版本与当前数据库迁移不兼容，已禁止在线回滚",
        ),
    ] {
        let server = MockServer::start().await;
        let fixture = Fixture::new();
        fixture
            .mount_release(
                &server,
                TARGET_VERSION,
                ArchiveKind::Safe,
                ChecksumKind::Valid,
            )
            .await;
        complete_update(&fixture.service(&server), TARGET_VERSION).await;
        let mut state: serde_json::Value =
            serde_json::from_slice(&fs::read(fixture.state()).unwrap()).unwrap();
        state["previousMigrationSet"] = proof;
        fs::write(fixture.state(), serde_json::to_vec(&state).unwrap()).unwrap();
        let mut config = fixture.config(&format!("{}/repos", server.uri()));
        config.version = TARGET_VERSION.into();
        let restarted = ProcessSystemOperations::new(CancellationToken::new(), config);

        let status = restarted
            .update_status()
            .await
            .expect("backup remains visible");
        assert_eq!(status.previous_version.as_deref(), Some("1.0.0"));
        assert_eq!(status.rollback_blocked_reason.as_deref(), Some(reason));
        let error = restarted
            .rollback("1.0.0".into())
            .await
            .expect_err("unsafe rollback");
        assert_eq!(error.kind(), SystemOperationErrorKind::Conflict);
        assert_eq!(error.message(), reason);
        assert_eq!(fs::read(fixture.executable()).unwrap(), b"new-binary");
    }
}

#[tokio::test]
async fn pending_update_can_be_undone_without_migration_evidence_but_unknown_candidate_cannot_be_restored()
 {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    fixture
        .mount_release(
            &server,
            TARGET_VERSION,
            ArchiveKind::Safe,
            ChecksumKind::Valid,
        )
        .await;
    let service = fixture.service(&server);
    complete_update(&service, TARGET_VERSION).await;
    let mut state: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture.state()).unwrap()).unwrap();
    state
        .as_object_mut()
        .unwrap()
        .remove("previousMigrationSet");
    fs::write(fixture.state(), serde_json::to_vec(&state).unwrap()).unwrap();

    service
        .rollback("1.0.0".into())
        .await
        .expect("restore currently running files");
    let status = service.update_status().await.expect("undone update");
    assert!(!status.need_restart);
    assert_eq!(status.current_version.as_deref(), Some("1.0.0"));
    assert_eq!(status.previous_version.as_deref(), Some(TARGET_VERSION));
    assert_eq!(status.operation.target_version.as_deref(), Some("1.0.0"));
    assert_eq!(
        status.rollback_blocked_reason.as_deref(),
        Some("无法确认备份版本的数据库迁移兼容性，已禁止在线回滚")
    );
    assert!(service.rollback(TARGET_VERSION.into()).await.is_err());
    assert_eq!(fs::read(fixture.executable()).unwrap(), b"old-binary");
}

#[tokio::test]
async fn external_change_during_runtime_should_not_be_reported_as_a_successful_installation() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let service = fixture.service(&server);
    service.update_status().await.expect("baseline");
    fs::write(fixture.web().join("index.html"), "unexpected-web").expect("external replacement");
    assert_eq!(
        service
            .update_status()
            .await
            .expect_err("mixed deployment")
            .kind(),
        SystemOperationErrorKind::Conflict
    );
    assert!(
        service
            .perform_test_update(Some(TARGET_VERSION.into()))
            .await
            .is_err()
    );
    assert_eq!(
        fs::read(fixture.executable()).expect("binary"),
        b"old-binary"
    );
}

#[tokio::test]
async fn pending_update_should_revoke_rollback_when_backup_content_changes() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    fixture
        .mount_release(
            &server,
            TARGET_VERSION,
            ArchiveKind::Safe,
            ChecksumKind::Valid,
        )
        .await;
    let service = fixture.service(&server);
    assert!(complete_update(&service, TARGET_VERSION).await.need_restart);
    fs::write(fixture.backup(), "unrelated-backup").expect("changed backup");
    let status = service
        .update_status()
        .await
        .expect("pending with invalid backup");
    assert!(status.need_restart);
    assert!(status.previous_version.is_none());
    assert_eq!(
        status.rollback_blocked_reason.as_deref(),
        Some("无法核实回滚备份的完整性，已禁止在线回滚")
    );
    assert!(service.rollback("1.0.0".into()).await.is_err());
    assert_eq!(
        fs::read(fixture.executable()).expect("binary"),
        b"new-binary"
    );
}
