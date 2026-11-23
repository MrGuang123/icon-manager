use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::icon::decode_icon_bytes;
use crate::model::{
    ConfigError, DockDisplayMode, IconConfig, IconEntry, empty_config, new_id, parse_config,
    validate_config,
};
use crate::selection::inspect_icon_path;

const CONFIG_FILE_NAME: &str = "config.json";
const ICONS_DIR_NAME: &str = "icons";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreError {
    pub code: String,
    pub message: String,
}

impl StoreError {
    pub(crate) fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

impl From<ConfigError> for StoreError {
    fn from(error: ConfigError) -> Self {
        let code = match error {
            ConfigError::UnsupportedVersion { .. } => "CONFIG_UNSUPPORTED",
            ConfigError::Invalid(_) => "CONFIG_INVALID",
        };
        Self::new(code, error.message())
    }
}

impl From<std::io::Error> for StoreError {
    fn from(error: std::io::Error) -> Self {
        Self::new("UNKNOWN_ERROR", format!("无法访问本地配置：{error}"))
    }
}

impl From<crate::selection::SelectionFailure> for StoreError {
    fn from(error: crate::selection::SelectionFailure) -> Self {
        Self::new(error.code.as_str(), error.message)
    }
}

pub struct IconStore {
    root: PathBuf,
}

impl IconStore {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let root = root.into();
        fs::create_dir_all(root.join(ICONS_DIR_NAME))?;
        let root = root.canonicalize()?;
        Ok(Self { root })
    }

    pub fn open_for_app<R: Runtime>(app: &AppHandle<R>) -> Result<Self, StoreError> {
        let directory = app.path().app_data_dir().map_err(|error| {
            StoreError::new("UNKNOWN_ERROR", format!("无法获取应用数据目录：{error}"))
        })?;
        Self::open(directory)
    }

    pub fn load(&self) -> Result<IconConfig, StoreError> {
        let path = self.config_path();
        if !path.exists() {
            return Ok(empty_config());
        }
        let text = fs::read_to_string(&path)?;
        parse_config(&text).map_err(StoreError::from)
    }

    pub fn set_dock_display_mode(&self, mode: DockDisplayMode) -> Result<(), StoreError> {
        let mut config = self.load()?;
        if config.dock_display_mode != mode {
            config.dock_display_mode = mode;
            self.save(&config)?;
        }
        Ok(())
    }

    pub fn save(&self, config: &IconConfig) -> Result<(), StoreError> {
        validate_config(config).map_err(StoreError::from)?;
        if self.config_path().is_file() {
            let existing = fs::read(&self.config_path())?;
            if std::str::from_utf8(&existing)
                .ok()
                .and_then(|text| parse_config(text).ok())
                .is_none()
            {
                return Err(StoreError::new(
                    "CONFIG_INVALID",
                    "现有配置已损坏，已保留原文件，没有覆盖。",
                ));
            }
        }

        let mut bytes = serde_json::to_vec_pretty(config)
            .map_err(|_| StoreError::new("UNKNOWN_ERROR", "无法生成配置内容。"))?;
        bytes.push(b'\n');
        self.write_atomic(&bytes)
    }

    pub fn import_png(
        &self,
        source: &Path,
        display_name: Option<&str>,
    ) -> Result<IconEntry, StoreError> {
        self.import_icon(source, display_name)
    }

    pub fn import_icon(
        &self,
        source: &Path,
        display_name: Option<&str>,
    ) -> Result<IconEntry, StoreError> {
        let inspected = inspect_icon_path(source)?;
        let bytes = fs::read(&inspected.path)?;
        if bytes.len() as u64 != inspected.size_bytes {
            return Err(StoreError::new(
                "INVALID_IMAGE",
                "图标文件在读取时发生了变化，请重新选择。",
            ));
        }
        decode_icon_bytes(&bytes)?;

        let id = new_id();
        let stored_file_name = format!("{id}.{}", inspected.format);
        let destination = self.managed_icon_path(&stored_file_name)?;
        {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&destination)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
        }

        Ok(IconEntry {
            id,
            name: display_name_from(display_name.unwrap_or(&inspected.file_name)),
            stored_file_name,
            created_at: now_rfc3339()?,
        })
    }

    pub fn delete_icon(&self, stored_file_name: &str) -> Result<(), StoreError> {
        let path = self.managed_icon_path(stored_file_name)?;
        if !path.exists() {
            return Err(StoreError::new(
                "TARGET_NOT_FOUND",
                "找不到要删除的图标文件。",
            ));
        }
        let metadata = fs::symlink_metadata(&path)?;
        if !metadata.file_type().is_file() {
            return Err(StoreError::new(
                "INVALID_IMAGE",
                "只能删除本工具托管的图标文件。",
            ));
        }
        fs::remove_file(&path)?;
        Ok(())
    }

    pub fn icon_file(&self, stored_file_name: &str) -> Result<PathBuf, StoreError> {
        let path = self.managed_icon_path(stored_file_name)?;
        if !path.is_file() {
            return Err(StoreError::new(
                "TARGET_NOT_FOUND",
                "找不到托管的图标文件。",
            ));
        }
        Ok(path)
    }

    fn config_path(&self) -> PathBuf {
        self.root.join(CONFIG_FILE_NAME)
    }

    pub(crate) fn icons_dir(&self) -> PathBuf {
        self.root.join(ICONS_DIR_NAME)
    }

    fn managed_icon_path(&self, stored_file_name: &str) -> Result<PathBuf, StoreError> {
        if !is_managed_icon_name(stored_file_name) {
            return Err(StoreError::new(
                "INVALID_IMAGE",
                "只能处理本工具生成的图标文件名。",
            ));
        }
        let icons_dir = self.icons_dir();
        let path = icons_dir.join(stored_file_name);
        if path.parent() != Some(icons_dir.as_path()) {
            return Err(StoreError::new(
                "INVALID_IMAGE",
                "图标路径超出了本工具的数据目录。",
            ));
        }
        Ok(path)
    }

    fn write_atomic(&self, bytes: &[u8]) -> Result<(), StoreError> {
        let temporary = self.root.join(format!(".{}.tmp", new_id()));
        let write_result = (|| -> Result<(), StoreError> {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            Ok(())
        })();
        if let Err(error) = write_result {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }
        if let Err(error) = fs::rename(&temporary, self.config_path()) {
            let _ = fs::remove_file(&temporary);
            return Err(error.into());
        }
        if let Ok(directory) = File::open(&self.root) {
            let _ = directory.sync_all();
        }
        Ok(())
    }
}

fn is_managed_icon_name(name: &str) -> bool {
    let Some((stem, extension)) = name.rsplit_once('.') else {
        return false;
    };
    (extension.eq_ignore_ascii_case("png") || extension.eq_ignore_ascii_case("icns"))
        && uuid::Uuid::parse_str(stem).is_ok()
}

fn display_name_from(file_name: &str) -> String {
    let stem = file_name
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(file_name);
    let cleaned: String = stem
        .chars()
        .filter(|character| !character.is_control())
        .take(40)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "图标".to_string()
    } else {
        trimmed.to_string()
    }
}

fn now_rfc3339() -> Result<String, StoreError> {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .map_err(|_| StoreError::new("UNKNOWN_ERROR", "无法生成图标保存时间。"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AppEntry, IconConfig};
    use std::os::unix::fs::symlink;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    const TINY_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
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
                "icon-manager-store-{}-{}-{}",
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

    fn config_with(icon: IconEntry) -> IconConfig {
        IconConfig {
            schema_version: crate::model::CURRENT_SCHEMA_VERSION,
            dock_position: None,
            dock_display_mode: crate::model::DockDisplayMode::default(),
            apps: vec![AppEntry {
                id: new_id(),
                name: "kitty".to_string(),
                bundle_id: Some("net.kovidgoyal.kitty".to_string()),
                app_path: "/Applications/kitty.app".to_string(),
                icons: vec![icon.clone()],
                selected_icon_id: Some(icon.id.clone()),
                last_applied_icon_id: None,
                last_applied_at: None,
            }],
        }
    }

    #[test]
    fn imported_icon_survives_source_deletion_and_restart() {
        let root = TempDir::new();
        let source_dir = TempDir::new();
        let source = source_dir.0.join("kitty icon.png");
        fs::write(&source, TINY_PNG).unwrap();

        let store = IconStore::open(&root.0).unwrap();
        let imported = store.import_png(&source, None).unwrap();
        assert_ne!(imported.stored_file_name, "kitty icon.png");
        assert!(is_managed_icon_name(&imported.stored_file_name));

        fs::remove_file(&source).unwrap();
        let stored = fs::read(store.icon_file(&imported.stored_file_name).unwrap()).unwrap();
        assert_eq!(stored, TINY_PNG);

        let mut config = config_with(imported);
        config.dock_position = Some(crate::model::DockPosition {
            center_x: -180,
            bottom_y: 45,
        });
        store.save(&config).unwrap();
        let reopened = IconStore::open(&root.0).unwrap();
        assert_eq!(reopened.load().unwrap(), config);
        assert!(!root.0.join(format!(".{}.tmp", "leftover")).exists());
    }

    #[test]
    fn corrupt_config_is_preserved() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let config_path = root.0.join("config.json");
        fs::write(&config_path, b"{").unwrap();

        let error = store.load().unwrap_err();
        assert_eq!(error.code, "CONFIG_INVALID");
        assert_eq!(fs::read(&config_path).unwrap(), b"{");

        let imported = store
            .import_png(&write_png(&root.0.join("outside-source.png")), None)
            .unwrap();
        let save_error = store.save(&config_with(imported)).unwrap_err();
        assert_eq!(save_error.code, "CONFIG_INVALID");
        assert_eq!(fs::read(&config_path).unwrap(), b"{");
    }

    #[test]
    fn unsupported_config_is_preserved_even_on_save() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let config_path = root.0.join("config.json");
        let future = br#"{"schemaVersion": 9, "apps": []}"#;
        fs::write(&config_path, future).unwrap();
        assert_eq!(store.load().unwrap_err().code, "CONFIG_UNSUPPORTED");
        assert!(store.save(&empty_config()).is_err());
        assert!(store.set_dock_display_mode(DockDisplayMode::Ball).is_err());
        assert_eq!(fs::read(config_path).unwrap(), future);
    }

    #[test]
    fn display_mode_migration_and_both_modes_persist_with_catalog_and_position() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let source = write_png(&root.0.join("mode-test.png"));
        let mut config = config_with(store.import_png(&source, None).unwrap());
        config.dock_position = Some(crate::model::DockPosition {
            center_x: -140,
            bottom_y: 90,
        });
        let mut legacy = serde_json::to_value(&config).unwrap();
        legacy["schemaVersion"] = 2.into();
        legacy.as_object_mut().unwrap().remove("dockDisplayMode");
        fs::write(store.config_path(), serde_json::to_vec(&legacy).unwrap()).unwrap();
        assert_eq!(store.load().unwrap(), config);
        for mode in [DockDisplayMode::Ball, DockDisplayMode::Dock] {
            store.set_dock_display_mode(mode).unwrap();
            config.dock_display_mode = mode;
            assert_eq!(IconStore::open(&root.0).unwrap().load().unwrap(), config);
        }
    }

    #[test]
    fn delete_rejects_paths_outside_the_store() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let outside = root.0.join("secret.png");
        fs::write(&outside, TINY_PNG).unwrap();

        assert!(store.delete_icon("../secret.png").is_err());
        assert!(store.delete_icon("/tmp/secret.png").is_err());
        assert!(store.delete_icon("icons/secret.png").is_err());
        assert_eq!(fs::read(&outside).unwrap(), TINY_PNG);

        let link_name = format!("{}.png", new_id());
        symlink(&outside, store.icons_dir().join(&link_name)).unwrap();
        let error = store.delete_icon(&link_name).unwrap_err();
        assert_eq!(error.code, "INVALID_IMAGE");
        assert!(outside.exists());
        assert!(store.icons_dir().join(&link_name).exists());
    }

    #[test]
    fn rejects_non_png_import() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let fake = root.0.join("notes.png");
        fs::write(&fake, b"hello").unwrap();
        let error = store.import_png(&fake, None).unwrap_err();
        assert_eq!(error.code, "INVALID_IMAGE");
        assert!(fs::read_dir(store.icons_dir()).unwrap().next().is_none());
    }

    fn write_png(path: &Path) -> PathBuf {
        fs::write(path, TINY_PNG).unwrap();
        path.to_path_buf()
    }
}
