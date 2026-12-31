use gateway_admin::quality::{BankAction, BankManager};
use gateway_host::DubiasLibrary;

#[tokio::test]
async fn initial_bank_works_offline_and_restores_corrupt_cache() {
    let root = tempfile::tempdir().unwrap();
    let library = DubiasLibrary::open(root.path()).unwrap();
    let active = library.current();
    assert!(!active.models.is_empty());
    assert!(library.status()["auto"].as_bool().unwrap());
    library.change(BankAction::Disable).await.unwrap();
    let path = root
        .path()
        .join("dubias")
        .join(library.status()["digest"].as_str().unwrap())
        .join("shared_detector.bin");
    std::fs::write(path, b"broken").unwrap();
    let recovered = DubiasLibrary::open(root.path()).unwrap();
    assert_eq!(active.version, recovered.current().version);
    assert!(!recovered.status()["auto"].as_bool().unwrap());
    std::fs::write(root.path().join("dubias/state.json"), b"broken").unwrap();
    let recovered = DubiasLibrary::open(root.path()).unwrap();
    assert_eq!(active.version, recovered.current().version);
    assert_eq!(recovered.status()["auto"], false);
    assert!(
        recovered.status()["result"]
            .as_str()
            .unwrap()
            .contains("损坏")
    );
}
