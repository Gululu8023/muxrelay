use super::*;
#[test]
fn embedded_bank_loads_offline_and_rejects_corrupt_replacements() {
    let temp = tempfile::tempdir().unwrap();
    let library = Library::open(temp.path()).unwrap();
    let original = library.current();
    assert_eq!(original.version, Manifest::parse(INITIAL).unwrap().built_at);
    assert!(!original.models.is_empty());
    let mut damaged = DATA.to_vec();
    damaged[0] ^= 1;
    assert!(install(&library.root, INITIAL, &damaged).is_err());
    assert!(Arc::ptr_eq(&original, &library.current()));
    fs::write(library.root.join("state.json"), b"{").unwrap();
    let recovered = Library::open(temp.path()).unwrap();
    assert_eq!(recovered.current().version, original.version);
    assert_eq!(recovered.status()["auto"], false);
}

#[test]
fn initial_manifest_accepts_only_the_official_part_order() {
    let m = Manifest::parse(INITIAL).unwrap();
    assert_eq!(m.files[FILE].bytes, DATA.len());
    let mut value: Value = serde_json::from_slice(INITIAL).unwrap();
    for part in [
        "../other",
        "shared_detector.bin.abcdef0123456789.1.zst",
        "shared_detector.bin.abc/def.0.zst",
    ] {
        value["files"][FILE]["parts"][0] = json!(part);
        assert!(Manifest::parse(&serde_json::to_vec(&value).unwrap()).is_err());
    }
}
#[test]
fn skip_repackaged_and_older_banks_until_new_data() {
    let mut m = Manifest::parse(INITIAL).unwrap();
    let skipped = Skipped {
        built_at: m.built_at.parse().unwrap(),
        sha256: m.files[FILE].sha256.clone(),
    };
    assert!(skipped.blocks(&m));
    m.built_at = (skipped.built_at + chrono::Duration::days(1)).to_rfc3339();
    assert!(skipped.blocks(&m));
    m.files.get_mut(FILE).unwrap().sha256 = "0".repeat(64);
    assert!(!skipped.blocks(&m));
    m.built_at = (skipped.built_at - chrono::Duration::days(1)).to_rfc3339();
    assert!(skipped.blocks(&m));
}
