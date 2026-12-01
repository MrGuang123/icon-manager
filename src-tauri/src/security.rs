use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::catalog::apply_selected_icon;
use crate::error::ErrorCode;
use crate::model::parse_config;
use crate::storage::IconStore;

const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "icon-manager-security-{}-{}-{}",
            std::process::id(),
            nanos,
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn malicious_icon_names_cannot_delete_outside_files() {
    let root = TempDir::new();
    let store = IconStore::open(&root.0).unwrap();
    let outside = root.0.join("secret.png");
    fs::write(&outside, TINY_PNG).unwrap();

    for name in [
        "../secret.png",
        "..\\secret.png",
        "/tmp/secret.png",
        "icons/secret.png",
        "not-a-uuid.png",
    ] {
        assert!(store.delete_icon(name).is_err(), "{name}");
    }
    assert_eq!(fs::read(&outside).unwrap(), TINY_PNG);

    let link_name = format!("{}.png", uuid::Uuid::new_v4());
    symlink(&outside, store.icons_dir().join(&link_name)).unwrap();
    assert!(store.delete_icon(&link_name).is_err());
    assert_eq!(fs::read(&outside).unwrap(), TINY_PNG);
}

#[test]
fn corrupt_config_is_not_replaced_by_an_empty_one() {
    let error = parse_config("{").unwrap_err();
    assert!(error.message().contains("不会被覆盖"));

    let root = TempDir::new();
    let store = IconStore::open(&root.0).unwrap();
    let config_path = root.0.join("config.json");
    fs::write(&config_path, b"{not json").unwrap();
    assert!(store.load().is_err());
    assert_eq!(fs::read(&config_path).unwrap(), b"{not json");
}

#[test]
fn applying_an_unknown_saved_id_does_not_record_success() {
    let root = TempDir::new();
    let store = IconStore::open(&root.0).unwrap();
    let error = apply_selected_icon(&store, "99999999-9999-4999-8999-999999999999").unwrap_err();
    assert_eq!(error.code, ErrorCode::TargetNotFound);
    assert!(store.load().unwrap().apps.is_empty());
}
