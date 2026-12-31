//! 检查 API 层依赖与管理路由约定，模块布局和测试镜像由 workspace 架构检查覆盖

use std::{collections::BTreeSet, fs, path::Path};

#[test]
fn manifest_should_depend_only_on_core_protocol_and_http_adapter_layers() {
    let manifest = include_str!("../Cargo.toml");
    let forbidden = [
        "muxrelay",
        "gateway-store",
        "provider-",
        "redis",
        "reqwest",
        "sqlx",
    ];

    assert!(
        forbidden
            .iter()
            .all(|dependency| !manifest.contains(dependency)),
        "gateway-api manifest contains an infrastructure/provider dependency"
    );
}

#[test]
fn admin_routes_should_use_get_post_and_declared_path_parameters() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/admin");
    let mut combined = String::new();
    for path in all_files(&root) {
        if path.extension().and_then(|value| value.to_str()) == Some("rs") {
            combined.push_str(&fs::read_to_string(path).expect("read admin source"));
        }
    }

    assert!(
        !combined.contains("routing::put")
            && !combined.contains("routing::patch")
            && !combined.contains("routing::delete")
    );
    // 详情、Provider 设置与管理端 404 使用已声明的路径参数，其他路由不得自行增加。
    let parameterized_paths = combined
        .split('"')
        .filter(|value| {
            value.starts_with("/api/admin/") && (value.contains('{') || value.contains("/:"))
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(
        parameterized_paths,
        BTreeSet::from([
            "/api/admin/audit/{id}",
            "/api/admin/prompt-guard/candidates/{id}",
            "/api/admin/prompt-guard/records/{request_id}",
            "/api/admin/prompt-guard/records/{request_id}/history",
            "/api/admin/quality-checks/tasks/{id}",
            "/api/admin/quality-checks/tasks/{id}/events",
            "/api/admin/quality-checks/tasks/{id}/stop",
            "/api/admin/settings/client-profiles/{provider}",
            "/api/admin/settings/client-profiles/{provider}/preview",
            "/api/admin/{*path}",
        ])
    );
}

fn all_files(root: &Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(path) = pending.pop() {
        for entry in fs::read_dir(path).expect("read architecture directory") {
            let path = entry.expect("read architecture entry").path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files
}
