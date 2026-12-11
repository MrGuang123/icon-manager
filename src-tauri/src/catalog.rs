use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, TryLockError};

use objc2::rc::autoreleasepool;
use objc2_foundation::{NSDictionary, NSObject, NSString};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime};

use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::builtin::matching_icons;
use crate::error::{AppError, ErrorCode};
use crate::icon::{
    apply_self_icon, apply_validated_icon, clear_custom_icon, clear_self_icon, decode_icon_bytes,
    faithful_self_system_icon_png, faithful_system_icon_png, self_system_icon_png,
    sync_runtime_app_icon, system_icon_png,
};
use crate::model::{AppEntry, IconConfig, IconEntry, new_id};
use crate::selection::{base64_encode, current_app_bundle_path, inspect_app_path};
use crate::storage::IconStore;
use crate::thumbnail::{
    LARGE_PREVIEW_SIZE, THUMBNAIL_SIZE, faithful_preview_from_bytes, generate_normalized_icon_png,
};

pub(crate) const SELF_APP_NAME: &str = "Icon Manager";
pub(crate) const SELF_BUNDLE_ID: &str = "com.iconmanager.desktop";
pub(crate) const LEGACY_SELF_BUNDLE_ID: &str = "com.iconmanager.app";
pub(crate) const FINDER_APP_PATH: &str = "/System/Library/CoreServices/Finder.app";
pub(crate) const FINDER_BUNDLE_ID: &str = "com.apple.finder";
const DEFAULT_SELF_ICON_PNG: &[u8] = include_bytes!("../icons/128x128.png");
static SELF_SYNC_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn is_finder_app(app_path: &str, bundle_id: Option<&str>) -> bool {
    bundle_id == Some(FINDER_BUNDLE_ID) || app_path == FINDER_APP_PATH
}

pub(crate) fn is_system_protected_app(app_path: &str, bundle_id: Option<&str>) -> bool {
    is_finder_app(app_path, bundle_id) || app_path.starts_with("/System/")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppMetadata {
    pub path: String,
    pub name: String,
    pub bundle_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IconDraft {
    pub existing_id: Option<String>,
    pub source_path: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IconPreview {
    pub icon_id: String,
    pub name: String,
    pub preview_data_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FaithfulIconPreview {
    pub icon_id: String,
    pub name: String,
    pub preview_data_url: String,
    pub content_ratio: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LargeIconPreview {
    pub icon_id: String,
    pub name: String,
    pub preview_data_url: String,
    pub content_ratio: f64,
    pub is_opaque: bool,
    pub width: usize,
    pub height: usize,
}

fn open_store<R: Runtime>(app: &AppHandle<R>) -> Result<IconStore, AppError> {
    IconStore::open_for_app(app)
}

#[tauri::command]
pub fn list_managed_apps(app: AppHandle) -> Result<Vec<AppEntry>, AppError> {
    let store = open_store(&app)?;
    let bundle = current_app_bundle_path();
    let root = builtin_icon_root(&app);
    ensure_self_entry(&store, root.as_deref(), bundle.as_deref())?;
    let config = ensure_finder_entry(&store, root.as_deref())?;
    Ok(config.apps)
}

pub fn initialize_on_startup<R: Runtime>(app: &AppHandle<R>) {
    let Ok(store) = open_store(app) else {
        return;
    };
    let bundle = current_app_bundle_path();
    let root = builtin_icon_root(app);
    let Ok(config) = ensure_self_entry(&store, root.as_deref(), bundle.as_deref()) else {
        return;
    };
    let config = ensure_finder_entry(&store, root.as_deref()).unwrap_or(config);
    sync_self_runtime_icon_from_config(&store, &config);
}

pub fn sync_self_runtime_icon_if_applied<R: Runtime>(app: &AppHandle<R>) {
    let Ok(store) = open_store(app) else {
        return;
    };
    let Ok(config) = store.load() else {
        return;
    };
    sync_self_runtime_icon_from_config(&store, &config);
}

fn sync_self_runtime_icon_from_config(store: &IconStore, config: &IconConfig) {
    let Some(self_app) = config.apps.first().filter(|entry| entry.is_self) else {
        return;
    };
    let Some(applied_id) = self_app.last_applied_icon_id.as_deref() else {
        return;
    };
    let Some(icon) = self_app.icons.iter().find(|icon| icon.id == applied_id) else {
        return;
    };
    let Ok(path) = store.icon_file(&icon.stored_file_name) else {
        return;
    };
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    let _ = sync_runtime_app_icon(&bytes);
}

pub(crate) fn ensure_self_entry(
    store: &IconStore,
    builtin_root: Option<&Path>,
    current_bundle: Option<&Path>,
) -> Result<IconConfig, AppError> {
    let _guard = SELF_SYNC_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut config = store.load()?;
    let live_path = current_bundle
        .and_then(|path| path.canonicalize().ok())
        .and_then(|path| path.to_str().map(ToOwned::to_owned))
        .unwrap_or_default();

    if config.apps.first().is_some_and(|app| app.is_self) {
        let target_path = if !live_path.is_empty()
            && config.apps[1..].iter().any(|app| app.app_path == live_path)
        {
            config.apps[0].app_path.clone()
        } else {
            live_path
        };
        let entry = &mut config.apps[0];
        if entry.app_path != target_path || entry.bundle_id.as_deref() != Some(SELF_BUNDLE_ID) {
            entry.app_path = target_path;
            entry.bundle_id = Some(SELF_BUNDLE_ID.to_string());
            store.save(&config)?;
        }
        return Ok(config);
    }

    let mut imported = Vec::new();
    if let Some(root) = builtin_root {
        append_builtin_icons(store, root, SELF_BUNDLE_ID, &mut imported)?;
    }

    let self_path = if !live_path.is_empty()
        && config.apps.iter().any(|app| app.app_path == live_path)
    {
        String::new()
    } else {
        live_path
    };

    let entry = AppEntry {
        id: new_id(),
        name: SELF_APP_NAME.to_string(),
        bundle_id: Some(SELF_BUNDLE_ID.to_string()),
        app_path: self_path,
        is_self: true,
        icons: imported,
        selected_icon_id: None,
        last_applied_icon_id: None,
        last_applied_at: None,
        last_applied_app_version: None,
    };
    let imported_files: Vec<String> = entry
        .icons
        .iter()
        .map(|icon| icon.stored_file_name.clone())
        .collect();
    config.apps.insert(0, entry);
    if let Err(error) = store.save(&config) {
        rollback_imported(store, &imported_files);
        return Err(error);
    }
    Ok(config)
}

pub(crate) fn ensure_finder_entry(
    store: &IconStore,
    builtin_root: Option<&Path>,
) -> Result<IconConfig, AppError> {
    let _guard = SELF_SYNC_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut config = store.load()?;
    if config
        .apps
        .iter()
        .any(|app| !app.is_self && is_finder_app(&app.app_path, app.bundle_id.as_deref()))
    {
        return Ok(config);
    }

    let finder_path = Path::new(FINDER_APP_PATH);
    if !finder_path.is_dir() {
        return Ok(config);
    }

    let metadata = describe_app(finder_path).unwrap_or_else(|_| AppMetadata {
        path: FINDER_APP_PATH.to_string(),
        name: "Finder".to_string(),
        bundle_id: Some(FINDER_BUNDLE_ID.to_string()),
    });

    let mut imported = Vec::new();
    if let Some(root) = builtin_root {
        append_builtin_icons(store, root, FINDER_BUNDLE_ID, &mut imported)?;
    }

    let entry = AppEntry {
        id: new_id(),
        name: metadata.name,
        bundle_id: metadata.bundle_id,
        app_path: metadata.path,
        is_self: false,
        icons: imported,
        selected_icon_id: None,
        last_applied_icon_id: None,
        last_applied_at: None,
        last_applied_app_version: None,
    };
    let imported_files: Vec<String> = entry
        .icons
        .iter()
        .map(|icon| icon.stored_file_name.clone())
        .collect();
    let insert_at = usize::from(config.apps.first().is_some_and(|app| app.is_self));
    config.apps.insert(insert_at, entry);
    if let Err(error) = store.save(&config) {
        rollback_imported(store, &imported_files);
        return Err(error);
    }
    Ok(config)
}

#[tauri::command]
pub fn describe_managed_app(path: String) -> Result<AppMetadata, AppError> {
    describe_app(Path::new(&path))
}

#[tauri::command]
pub fn create_managed_app(
    app: AppHandle,
    app_path: String,
    icons: Vec<IconDraft>,
) -> Result<AppEntry, AppError> {
    create_app_with_builtins(
        &open_store(&app)?,
        Path::new(&app_path),
        &icons,
        builtin_icon_root(&app).as_deref(),
    )
}

#[tauri::command]
pub fn list_builtin_icons(
    app: AppHandle,
    bundle_id: String,
) -> Result<Vec<BuiltinIconPreview>, AppError> {
    let Some(root) = builtin_icon_root(&app) else {
        return Ok(Vec::new());
    };
    list_builtin_previews(&root, &bundle_id)
}

#[tauri::command]
pub fn update_managed_app(
    app: AppHandle,
    id: String,
    app_path: String,
    icons: Vec<IconDraft>,
) -> Result<AppEntry, AppError> {
    update_app(&open_store(&app)?, &id, Path::new(&app_path), &icons)
}

#[tauri::command]
pub fn delete_managed_app(app: AppHandle, id: String) -> Result<(), AppError> {
    delete_app(&open_store(&app)?, &id)
}

#[tauri::command]
pub fn select_managed_icon(
    app: AppHandle,
    app_id: String,
    icon_id: String,
) -> Result<AppEntry, AppError> {
    select_icon(&open_store(&app)?, &app_id, &icon_id)
}

#[tauri::command]
pub fn clear_managed_icon_selection(app: AppHandle, app_id: String) -> Result<AppEntry, AppError> {
    clear_icon_selection(&open_store(&app)?, &app_id)
}

#[tauri::command]
pub fn add_managed_icon(
    app: AppHandle,
    app_id: String,
    source_path: String,
    name: String,
) -> Result<AppEntry, AppError> {
    add_icon(&open_store(&app)?, &app_id, Path::new(&source_path), &name)
}

#[tauri::command]
pub fn rename_managed_icon(
    app: AppHandle,
    app_id: String,
    icon_id: String,
    name: String,
) -> Result<AppEntry, AppError> {
    rename_icon(&open_store(&app)?, &app_id, &icon_id, &name)
}

#[tauri::command]
pub fn delete_managed_icon(
    app: AppHandle,
    app_id: String,
    icon_id: String,
) -> Result<AppEntry, AppError> {
    delete_single_icon(&open_store(&app)?, &app_id, &icon_id)
}

#[tauri::command]
pub fn apply_managed_icon(
    app: AppHandle,
    app_id: String,
) -> Result<crate::icon::IconApplyResult, AppError> {
    apply_selected_icon_with_bundle(
        &open_store(&app)?,
        &app_id,
        current_app_bundle_path().as_deref(),
    )
}

#[tauri::command]
pub fn apply_all_managed_icons(
    app: AppHandle,
    app_ids: Option<Vec<String>>,
) -> Result<BatchApplyResult, AppError> {
    let store = open_store(&app)?;
    let emitter = app.clone();
    let bundle = current_app_bundle_path();
    apply_all_selected_icons_with_bundle(&store, bundle.as_deref(), app_ids.as_deref(), |progress| {
        use tauri::Emitter;
        let _ = emitter.emit("batch-apply-progress", &progress);
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppVersionStatus {
    pub app_id: String,
    pub last_applied_version: String,
    pub current_version: Option<String>,
    pub may_have_updated: bool,
}

#[tauri::command]
pub fn check_managed_app_versions(app: AppHandle) -> Result<Vec<AppVersionStatus>, AppError> {
    check_app_versions_with_bundle(&open_store(&app)?, current_app_bundle_path().as_deref())
}

#[tauri::command]
pub fn dismiss_app_update_notice(app: AppHandle, app_id: String) -> Result<AppEntry, AppError> {
    dismiss_update_notice_with_bundle(
        &open_store(&app)?,
        &app_id,
        current_app_bundle_path().as_deref(),
    )
}

#[tauri::command]
pub fn restore_managed_icon(
    app: AppHandle,
    app_id: String,
) -> Result<crate::icon::IconApplyResult, AppError> {
    restore_default_icon_with_bundle(
        &open_store(&app)?,
        &app_id,
        current_app_bundle_path().as_deref(),
    )
}

#[tauri::command]
pub fn managed_icon_preview(app: AppHandle, icon_id: String) -> Result<IconPreview, AppError> {
    preview_icon(&open_store(&app)?, &icon_id)
}

#[tauri::command]
pub fn managed_icon_faithful_preview(
    app: AppHandle,
    icon_id: String,
) -> Result<FaithfulIconPreview, AppError> {
    faithful_preview_icon(&open_store(&app)?, &icon_id)
}

#[tauri::command]
pub fn managed_icon_large_preview(
    app: AppHandle,
    icon_id: String,
) -> Result<LargeIconPreview, AppError> {
    large_preview_icon(&open_store(&app)?, &icon_id)
}

#[tauri::command]
pub fn normalize_managed_icon(
    app: AppHandle,
    app_id: String,
    icon_id: String,
    apply_squircle: bool,
) -> Result<AppEntry, AppError> {
    normalize_icon_copy(&open_store(&app)?, &app_id, &icon_id, apply_squircle)
}

#[tauri::command]
pub fn managed_app_system_icon(
    app: AppHandle,
    app_id: String,
    faithful: Option<bool>,
) -> Result<String, AppError> {
    app_system_icon_with_bundle(
        &open_store(&app)?,
        &app_id,
        current_app_bundle_path().as_deref(),
        faithful.unwrap_or(false),
    )
}

#[cfg(test)]
fn app_system_icon(store: &IconStore, app_id: &str) -> Result<String, AppError> {
    app_system_icon_with_bundle(store, app_id, None, false)
}

fn app_system_icon_with_bundle(
    store: &IconStore,
    app_id: &str,
    current_bundle: Option<&Path>,
    faithful: bool,
) -> Result<String, AppError> {
    let config = store.load()?;
    let app = config
        .apps
        .iter()
        .find(|app| app.id == app_id)
        .ok_or_else(|| AppError::new(ErrorCode::TargetNotFound, "找不到该应用。"))?;
    let png = if app.is_self {
        match current_bundle {
            Some(bundle) if faithful => faithful_self_system_icon_png(bundle)?,
            Some(bundle) => self_system_icon_png(bundle)?,
            None => DEFAULT_SELF_ICON_PNG.to_vec(),
        }
    } else if faithful {
        faithful_system_icon_png(&app.app_path)?
    } else {
        system_icon_png(&app.app_path)?
    };
    Ok(format!("data:image/png;base64,{}", base64_encode(&png)))
}

#[cfg(test)]
pub fn list_apps(store: &IconStore) -> Result<Vec<AppEntry>, AppError> {
    Ok(store.load()?.apps)
}

#[tauri::command]
pub fn reorder_managed_apps(
    app: AppHandle,
    app_ids: Vec<String>,
) -> Result<Vec<AppEntry>, AppError> {
    reorder_apps(&open_store(&app)?, &app_ids)
}

fn reorder_apps(store: &IconStore, app_ids: &[String]) -> Result<Vec<AppEntry>, AppError> {
    let mut config = store.load()?;
    let invalid_order =
        || AppError::new(ErrorCode::OrderChanged, "应用列表已变化，已保留原顺序。请重试。");

    if config.apps.first().is_some_and(|app| app.is_self) {
        let self_id = config.apps[0].id.clone();
        if app_ids.iter().skip(1).any(|id| id == &self_id) {
            return Err(AppError::new(
                ErrorCode::InvalidApp,
                "本应用记录必须保持在列表第一位，不能移动。",
            ));
        }
        let non_self_ids = if app_ids.first() == Some(&self_id) {
            &app_ids[1..]
        } else {
            app_ids
        };
        if non_self_ids.len() != config.apps.len() - 1 {
            return Err(invalid_order());
        }
        let mut rest = config.apps.split_off(1);
        let mut entries: HashMap<_, _> = rest.drain(..).map(|app| (app.id.clone(), app)).collect();
        let reordered = non_self_ids
            .iter()
            .map(|id| entries.remove(id).ok_or_else(invalid_order))
            .collect::<Result<Vec<_>, _>>()?;
        config.apps.extend(reordered);
        store.save(&config)?;
        return Ok(config.apps);
    }

    if app_ids.len() != config.apps.len() {
        return Err(invalid_order());
    }
    let mut entries: HashMap<_, _> = config
        .apps
        .drain(..)
        .map(|app| (app.id.clone(), app))
        .collect();
    config.apps = app_ids
        .iter()
        .map(|id| entries.remove(id).ok_or_else(invalid_order))
        .collect::<Result<_, _>>()?;
    store.save(&config)?;
    Ok(config.apps)
}

pub fn describe_app(path: &Path) -> Result<AppMetadata, AppError> {
    let inspected = inspect_app_path(path)?;
    let plist_path = PathBuf::from(&inspected.path)
        .join("Contents")
        .join("Info.plist");
    let (plist_name, bundle_id) = read_bundle_metadata(&plist_path);
    if matches!(
        bundle_id.as_deref(),
        Some(SELF_BUNDLE_ID | LEGACY_SELF_BUNDLE_ID)
    ) {
        return Err(AppError::new(
            ErrorCode::InvalidApp,
            "Icon Manager 已固定在列表第一位，不能重复添加。",
        ));
    }
    let name = plist_name.unwrap_or(inspected.name);
    Ok(AppMetadata {
        path: inspected.path,
        name,
        bundle_id,
    })
}

#[cfg(test)]
pub fn create_app(
    store: &IconStore,
    app_path: &Path,
    icons: &[IconDraft],
) -> Result<AppEntry, AppError> {
    create_app_with_builtins(store, app_path, icons, None)
}

pub fn create_app_with_builtins(
    store: &IconStore,
    app_path: &Path,
    icons: &[IconDraft],
    builtin_root: Option<&Path>,
) -> Result<AppEntry, AppError> {
    if icons.iter().any(|icon| icon.existing_id.is_some()) {
        return Err(AppError::new(
            ErrorCode::InvalidImage,
            "新增应用只能导入新的图标文件。",
        ));
    }
    let metadata = describe_app(app_path)?;
    let mut config = store.load()?;
    if config.apps.iter().any(|app| app.app_path == metadata.path) {
        return Err(duplicate_app());
    }

    let mut imported = import_drafts(store, icons)?;
    if let (Some(root), Some(bundle_id)) = (builtin_root, metadata.bundle_id.as_deref()) {
        if let Err(error) = append_builtin_icons(store, root, bundle_id, &mut imported) {
            return Err(error);
        }
    }
    let selected_icon_id = imported.first().map(|icon| icon.id.clone());
    let entry = AppEntry {
        id: new_id(),
        name: metadata.name,
        bundle_id: metadata.bundle_id,
        app_path: metadata.path,
        is_self: false,
        icons: imported,
        selected_icon_id,
        last_applied_icon_id: None,
        last_applied_at: None,
        last_applied_app_version: None,
    };
    config.apps.push(entry.clone());
    if let Err(error) = store.save(&config) {
        for icon in &entry.icons {
            let _ = store.delete_icon(&icon.stored_file_name);
        }
        return Err(error);
    }
    Ok(entry)
}

pub fn update_app(
    store: &IconStore,
    id: &str,
    app_path: &Path,
    icons: &[IconDraft],
) -> Result<AppEntry, AppError> {
    let mut config = store.load()?;
    let Some(index) = config.apps.iter().position(|app| app.id == id) else {
        return Err(AppError::new(ErrorCode::TargetNotFound, "找不到要编辑的应用。"));
    };

    let previous = config.apps[index].clone();
    let is_finder =
        !previous.is_self && is_finder_app(&previous.app_path, previous.bundle_id.as_deref());
    if icons.is_empty() && !is_finder {
        return Err(AppError::new(ErrorCode::InvalidImage, "请至少保留一张图标。"));
    }
    let metadata = if previous.is_self || is_finder {
        let requested = app_path.to_str().unwrap_or("");
        if requested != previous.app_path {
            return Err(AppError::new(
                ErrorCode::InvalidApp,
                if previous.is_self {
                    "本应用记录已锁定目标应用，不能更改为其他应用。"
                } else {
                    "访达记录已锁定目标应用，不能更改为其他应用。"
                },
            ));
        }
        AppMetadata {
            path: previous.app_path.clone(),
            name: previous.name.clone(),
            bundle_id: previous.bundle_id.clone(),
        }
    } else {
        let metadata = describe_app(app_path)?;
        if config
            .apps
            .iter()
            .any(|app| app.id != id && app.app_path == metadata.path)
        {
            return Err(duplicate_app());
        }
        metadata
    };
    let mut next_icons = Vec::new();
    let mut imported_names = Vec::new();
    let mut seen_existing = Vec::new();
    for draft in icons {
        if let Some(existing_id) = &draft.existing_id {
            if seen_existing.iter().any(|id: &String| id == existing_id) {
                rollback_imported(store, &imported_names);
                return Err(AppError::new(ErrorCode::InvalidImage, "同一张图标不能重复保存。"));
            }
            seen_existing.push(existing_id.clone());
            let Some(existing) = previous.icons.iter().find(|icon| icon.id == *existing_id) else {
                rollback_imported(store, &imported_names);
                return Err(AppError::new(ErrorCode::TargetNotFound, "找不到要保留的图标。"));
            };
            let mut kept = existing.clone();
            kept.name = normalized_name(&draft.name, &existing.name);
            next_icons.push(kept);
        } else {
            let Some(source) = draft.source_path.as_deref() else {
                rollback_imported(store, &imported_names);
                return Err(AppError::new(ErrorCode::InvalidImage, "新图标缺少文件。"));
            };
            match store.import_icon(Path::new(source), Some(&draft.name)) {
                Ok(icon) => {
                    imported_names.push(icon.stored_file_name.clone());
                    next_icons.push(icon);
                }
                Err(error) => {
                    rollback_imported(store, &imported_names);
                    return Err(error);
                }
            }
        }
    }

    let removed: Vec<String> = previous
        .icons
        .iter()
        .filter(|icon| !next_icons.iter().any(|kept| kept.id == icon.id))
        .map(|icon| icon.stored_file_name.clone())
        .collect();
    let selected_icon_id = previous
        .selected_icon_id
        .clone()
        .filter(|selected| next_icons.iter().any(|icon| icon.id == *selected))
        .or_else(|| {
            if previous.selected_icon_id.is_some() || (!is_finder && previous.icons.is_empty()) {
                next_icons.first().map(|icon| icon.id.clone())
            } else {
                None
            }
        });
    let last_applied_icon_id = previous
        .last_applied_icon_id
        .clone()
        .filter(|applied| next_icons.iter().any(|icon| icon.id == *applied));
    let last_applied_at = if last_applied_icon_id.is_some() {
        previous.last_applied_at.clone()
    } else {
        None
    };
    let last_applied_app_version = if last_applied_icon_id.is_some() && metadata.path == previous.app_path {
        previous.last_applied_app_version.clone()
    } else {
        None
    };

    config.apps[index] = AppEntry {
        id: previous.id,
        name: metadata.name,
        bundle_id: metadata.bundle_id,
        app_path: metadata.path,
        is_self: previous.is_self,
        icons: next_icons,
        selected_icon_id,
        last_applied_icon_id,
        last_applied_at,
        last_applied_app_version,
    };
    let saved = config.apps[index].clone();
    if let Err(error) = store.save(&config) {
        rollback_imported(store, &imported_names);
        return Err(error);
    }
    for file_name in removed {
        let _ = store.delete_icon(&file_name);
    }
    Ok(saved)
}

pub fn delete_app(store: &IconStore, id: &str) -> Result<(), AppError> {
    let mut config = store.load()?;
    let Some(index) = config.apps.iter().position(|app| app.id == id) else {
        return Err(AppError::new(ErrorCode::TargetNotFound, "找不到要删除的应用。"));
    };
    if config.apps[index].is_self {
        return Err(AppError::new(
            ErrorCode::InvalidApp,
            "Icon Manager 为本应用固定记录，不能删除。",
        ));
    }
    if is_finder_app(
        &config.apps[index].app_path,
        config.apps[index].bundle_id.as_deref(),
    ) {
        return Err(AppError::new(
            ErrorCode::InvalidApp,
            "访达为内置系统应用记录，不能删除。",
        ));
    }
    let removed = config.apps.remove(index);
    store.save(&config)?;
    for icon in removed.icons {
        let _ = store.delete_icon(&icon.stored_file_name);
    }
    Ok(())
}

pub fn select_icon(store: &IconStore, app_id: &str, icon_id: &str) -> Result<AppEntry, AppError> {
    let mut config = store.load()?;
    let Some(app) = config.apps.iter_mut().find(|app| app.id == app_id) else {
        return Err(AppError::new(ErrorCode::TargetNotFound, "找不到这个应用。"));
    };
    if !app.icons.iter().any(|icon| icon.id == icon_id) {
        return Err(AppError::new(ErrorCode::TargetNotFound, "找不到要选中的图标。"));
    }
    app.selected_icon_id = Some(icon_id.to_string());
    let saved = app.clone();
    store.save(&config)?;
    Ok(saved)
}

pub fn clear_icon_selection(store: &IconStore, app_id: &str) -> Result<AppEntry, AppError> {
    let mut config = store.load()?;
    let Some(app) = config.apps.iter_mut().find(|app| app.id == app_id) else {
        return Err(AppError::new(ErrorCode::TargetNotFound, "找不到这个应用。"));
    };
    app.selected_icon_id = None;
    let saved = app.clone();
    store.save(&config)?;
    Ok(saved)
}

pub fn add_icon(
    store: &IconStore,
    app_id: &str,
    source: &Path,
    name: &str,
) -> Result<AppEntry, AppError> {
    let imported = store.import_icon(source, Some(name))?;
    let mut config = match store.load() {
        Ok(config) => config,
        Err(error) => {
            let _ = store.delete_icon(&imported.stored_file_name);
            return Err(error);
        }
    };
    let Some(app) = config.apps.iter_mut().find(|app| app.id == app_id) else {
        let _ = store.delete_icon(&imported.stored_file_name);
        return Err(AppError::new(
            ErrorCode::TargetNotFound,
            "找不到要添加图标的应用。",
        ));
    };
    if app.selected_icon_id.is_none() {
        app.selected_icon_id = Some(imported.id.clone());
    }
    app.icons.push(imported.clone());
    let saved = app.clone();
    if let Err(error) = store.save(&config) {
        let _ = store.delete_icon(&imported.stored_file_name);
        return Err(error);
    }
    Ok(saved)
}

pub fn rename_icon(
    store: &IconStore,
    app_id: &str,
    icon_id: &str,
    name: &str,
) -> Result<AppEntry, AppError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return Err(AppError::new(
            ErrorCode::InvalidImage,
            "图标名称不能为空或包含控制字符。",
        ));
    }
    let next_name: String = trimmed.chars().take(40).collect();

    let mut config = store.load()?;
    let Some(app) = config.apps.iter_mut().find(|app| app.id == app_id) else {
        return Err(AppError::new(
            ErrorCode::TargetNotFound,
            "找不到要修改图标的应用。",
        ));
    };
    let Some(icon) = app.icons.iter_mut().find(|icon| icon.id == icon_id) else {
        return Err(AppError::new(
            ErrorCode::TargetNotFound,
            "找不到要重命名的图标。",
        ));
    };
    icon.name = next_name;
    let saved = app.clone();
    store.save(&config)?;
    Ok(saved)
}

pub fn delete_single_icon(
    store: &IconStore,
    app_id: &str,
    icon_id: &str,
) -> Result<AppEntry, AppError> {
    let mut config = store.load()?;
    let Some(app) = config.apps.iter_mut().find(|app| app.id == app_id) else {
        return Err(AppError::new(
            ErrorCode::TargetNotFound,
            "找不到要删除图标的应用。",
        ));
    };
    let Some(icon_index) = app.icons.iter().position(|icon| icon.id == icon_id) else {
        return Err(AppError::new(
            ErrorCode::TargetNotFound,
            "找不到要删除的图标。",
        ));
    };
    let removed = app.icons.remove(icon_index);
    if app.selected_icon_id.as_deref() == Some(icon_id) {
        app.selected_icon_id = app.icons.first().map(|icon| icon.id.clone());
    }
    if app.last_applied_icon_id.as_deref() == Some(icon_id) {
        app.last_applied_icon_id = None;
        app.last_applied_at = None;
        app.last_applied_app_version = None;
    }
    let saved = app.clone();
    store.save(&config)?;
    let _ = store.delete_icon(&removed.stored_file_name);
    Ok(saved)
}

#[cfg(test)]
pub fn apply_selected_icon(
    store: &IconStore,
    app_id: &str,
) -> Result<crate::icon::IconApplyResult, AppError> {
    apply_selected_icon_with_bundle(store, app_id, None)
}

pub(crate) fn apply_selected_icon_with_bundle(
    store: &IconStore,
    app_id: &str,
    current_bundle: Option<&Path>,
) -> Result<crate::icon::IconApplyResult, AppError> {
    let mut config = store.load()?;
    let Some(index) = config.apps.iter().position(|app| app.id == app_id) else {
        return Err(AppError::new(
            ErrorCode::TargetNotFound,
            "找不到要应用图标的应用。",
        ));
    };
    let app = config.apps[index].clone();
    let Some(selected_id) = app.selected_icon_id.clone() else {
        return Err(AppError::new(ErrorCode::InvalidImage, "请先选中一张图标。"));
    };
    let Some(icon) = app.icons.iter().find(|icon| icon.id == selected_id) else {
        return Err(AppError::new(
            ErrorCode::InvalidImage,
            "选中的图标已经不在这个应用中。",
        ));
    };

    if app.is_self {
        let Some(bundle) = current_bundle else {
            return Err(AppError::new(
                ErrorCode::InvalidApp,
                "当前为开发模式，没有可替换的 .app 应用包。请在正式打包后的 Icon Manager.app 中执行替换。",
            ));
        };
        if !app.is_self && is_system_protected_app(&app.app_path, app.bundle_id.as_deref()) {
        return Err(AppError::new(
            ErrorCode::PermissionDenied,
            "该应用受 macOS 系统保护，无法修改系统图标；选中的自定义图标已自动在 Icon Manager 自有程序坞中生效。",
        ));
    }

    let bytes = std::fs::read(store.icon_file(&icon.stored_file_name)?)?;
        let result = apply_self_icon(bundle, bytes)?;
        if let Ok(canonical) = bundle.canonicalize()
            && let Some(bundle_str) = canonical.to_str()
            && !config.apps[1..].iter().any(|item| item.app_path == bundle_str)
        {
            config.apps[index].app_path = bundle_str.to_string();
        }
        config.apps[index].last_applied_icon_id = Some(selected_id);
        config.apps[index].last_applied_at = Some(now_rfc3339()?);
        config.apps[index].last_applied_app_version =
            read_bundle_version(&bundle.join("Contents").join("Info.plist"));
        store.save(&config)?;
        return Ok(result);
    }

    if !app.is_self && is_system_protected_app(&app.app_path, app.bundle_id.as_deref()) {
        return Err(AppError::new(
            ErrorCode::PermissionDenied,
            "该应用受 macOS 系统保护，无法修改系统图标；选中的自定义图标已自动在 Icon Manager 自有程序坞中生效。",
        ));
    }

    let bytes = std::fs::read(store.icon_file(&icon.stored_file_name)?)?;
    let result = apply_validated_icon(&app.app_path, bytes)?;
    config.apps[index].last_applied_icon_id = Some(selected_id);
    config.apps[index].last_applied_at = Some(now_rfc3339()?);
    config.apps[index].last_applied_app_version = read_bundle_version(
        &PathBuf::from(&app.app_path)
            .join("Contents")
            .join("Info.plist"),
    );
    store.save(&config)?;
    Ok(result)
}

#[cfg(test)]
pub fn restore_default_icon(
    store: &IconStore,
    app_id: &str,
) -> Result<crate::icon::IconApplyResult, AppError> {
    restore_default_icon_with_bundle(store, app_id, None)
}

pub(crate) fn restore_default_icon_with_bundle(
    store: &IconStore,
    app_id: &str,
    current_bundle: Option<&Path>,
) -> Result<crate::icon::IconApplyResult, AppError> {
    let mut config = store.load()?;
    let Some(index) = config.apps.iter().position(|app| app.id == app_id) else {
        return Err(AppError::new(
            ErrorCode::TargetNotFound,
            "找不到要恢复图标的应用。",
        ));
    };
    let saved_icons = config.apps[index].icons.clone();
    let result = if config.apps[index].is_self {
        let Some(bundle) = current_bundle else {
            return Err(AppError::new(
                ErrorCode::InvalidApp,
                "当前为开发模式，没有可恢复的 .app 应用包。请在正式打包后的 Icon Manager.app 中执行恢复。",
            ));
        };
        let cleared = clear_self_icon(bundle)?;
        if let Ok(canonical) = bundle.canonicalize()
            && let Some(bundle_str) = canonical.to_str()
            && !config.apps[1..].iter().any(|item| item.app_path == bundle_str)
        {
            config.apps[index].app_path = bundle_str.to_string();
        }
        cleared
    } else {
        if is_system_protected_app(
            &config.apps[index].app_path,
            config.apps[index].bundle_id.as_deref(),
        ) {
            return Err(AppError::new(
                ErrorCode::PermissionDenied,
                "该应用受 macOS 系统保护，未修改过系统图标，无需恢复系统图标。",
            ));
        }
        let app_path = config.apps[index].app_path.clone();
        clear_custom_icon(&app_path)?
    };
    config.apps[index].last_applied_icon_id = None;
    config.apps[index].last_applied_at = None;
    config.apps[index].last_applied_app_version = None;
    store.save(&config)?;
    if config.apps[index].icons != saved_icons {
        return Err(AppError::new(
            ErrorCode::UnknownError,
            "恢复后的图标库发生了意外变化。",
        ));
    }
    Ok(result)
}

static BATCH_APPLY_LOCK: Mutex<()> = Mutex::new(());
#[cfg(test)]
static TEST_BATCH_SERIALIZE: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchItemResult {
    pub app_id: String,
    pub app_name: String,
    pub status: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchApplyResult {
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub skipped: usize,
    pub items: Vec<BatchItemResult>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchProgress {
    pub completed: usize,
    pub total: usize,
    pub app_name: String,
    pub status: String,
}

#[cfg(test)]
pub fn apply_all_selected_icons<F>(
    store: &IconStore,
    on_progress: F,
) -> Result<BatchApplyResult, AppError>
where
    F: FnMut(BatchProgress),
{
    apply_all_selected_icons_with_bundle(store, None, None, on_progress)
}

pub(crate) fn apply_all_selected_icons_with_bundle<F>(
    store: &IconStore,
    current_bundle: Option<&Path>,
    app_ids: Option<&[String]>,
    mut on_progress: F,
) -> Result<BatchApplyResult, AppError>
where
    F: FnMut(BatchProgress),
{
    #[cfg(test)]
    let _test_guard = TEST_BATCH_SERIALIZE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let _batch_guard = match BATCH_APPLY_LOCK.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::WouldBlock) => {
            return Err(AppError::new(ErrorCode::Busy, "批量应用正在进行。"));
        }
        Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
    };
    let all_apps = store.load()?.apps;
    let apps = if let Some(requested_ids) = app_ids {
        if requested_ids.is_empty() {
            return Err(AppError::new(
                ErrorCode::InvalidApp,
                "请至少选择一个要应用的应用。",
            ));
        }
        let mut selected = Vec::with_capacity(requested_ids.len());
        let mut seen = Vec::with_capacity(requested_ids.len());
        for requested_id in requested_ids {
            if seen.iter().any(|existing| existing == requested_id) {
                continue;
            }
            let Some(app) = all_apps.iter().find(|entry| entry.id == *requested_id) else {
                return Err(AppError::new(
                    ErrorCode::TargetNotFound,
                    "批量列表中包含未知或已删除的应用。",
                ));
            };
            seen.push(requested_id.clone());
            selected.push(app.clone());
        }
        selected
    } else {
        all_apps
    };
    let total = apps.len();
    let mut items = Vec::with_capacity(total);
    for (index, app) in apps.iter().enumerate() {
        let item = if !app.is_self && is_system_protected_app(&app.app_path, app.bundle_id.as_deref()) {
            BatchItemResult {
                app_id: app.id.clone(),
                app_name: app.name.clone(),
                status: "skipped".to_string(),
                code: "SKIPPED".to_string(),
                message: "受 macOS 系统保护，自定义图标仅在自有程序坞内生效，已跳过系统替换。"
                    .to_string(),
            }
        } else if app.selected_icon_id.is_none() {
            BatchItemResult {
                app_id: app.id.clone(),
                app_name: app.name.clone(),
                status: "skipped".to_string(),
                code: "SKIPPED".to_string(),
                message: "没有选中图标，已跳过。".to_string(),
            }
        } else if app.is_self && current_bundle.is_none() {
            BatchItemResult {
                app_id: app.id.clone(),
                app_name: app.name.clone(),
                status: "skipped".to_string(),
                code: "SKIPPED".to_string(),
                message: "开发模式无 .app 应用包，已跳过。请在打包后的 Icon Manager.app 中应用。"
                    .to_string(),
            }
        } else {
            match apply_selected_icon_with_bundle(store, &app.id, current_bundle) {
                Ok(result) => BatchItemResult {
                    app_id: app.id.clone(),
                    app_name: app.name.clone(),
                    status: "success".to_string(),
                    code: result.code,
                    message: result.message,
                },
                Err(error) => BatchItemResult {
                    app_id: app.id.clone(),
                    app_name: app.name.clone(),
                    status: "failed".to_string(),
                    code: error.code.as_str().to_string(),
                    message: error.message,
                },
            }
        };
        on_progress(BatchProgress {
            completed: index + 1,
            total,
            app_name: app.name.clone(),
            status: item.status.clone(),
        });
        items.push(item);
    }
    Ok(BatchApplyResult {
        total,
        succeeded: items.iter().filter(|item| item.status == "success").count(),
        failed: items.iter().filter(|item| item.status == "failed").count(),
        skipped: items.iter().filter(|item| item.status == "skipped").count(),
        items,
    })
}

fn now_rfc3339() -> Result<String, AppError> {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .map_err(|_| AppError::new(ErrorCode::UnknownError, "无法记录应用时间。"))
}

pub fn preview_icon(store: &IconStore, icon_id: &str) -> Result<IconPreview, AppError> {
    let config = store.load()?;
    let icon = find_icon(&config, icon_id)?;
    let preview = store.read_or_generate_thumbnail(&icon.stored_file_name)?;
    Ok(IconPreview {
        icon_id: icon.id.clone(),
        name: icon.name.clone(),
        preview_data_url: format!("data:image/png;base64,{}", base64_encode(&preview)),
    })
}

pub fn faithful_preview_icon(
    store: &IconStore,
    icon_id: &str,
) -> Result<FaithfulIconPreview, AppError> {
    let config = store.load()?;
    let icon = find_icon(&config, icon_id)?;
    let (preview, content_ratio) = store.read_or_generate_faithful_preview(&icon.stored_file_name)?;
    Ok(FaithfulIconPreview {
        icon_id: icon.id.clone(),
        name: icon.name.clone(),
        preview_data_url: format!("data:image/png;base64,{}", base64_encode(&preview)),
        content_ratio,
    })
}

pub fn large_preview_icon(store: &IconStore, icon_id: &str) -> Result<LargeIconPreview, AppError> {
    let config = store.load()?;
    let icon = find_icon(&config, icon_id)?;
    let path = store.icon_file(&icon.stored_file_name)?;
    let original = std::fs::read(&path)?;
    decode_icon_bytes(&original)?;
    let preview = faithful_preview_from_bytes(&original, LARGE_PREVIEW_SIZE)?;
    Ok(LargeIconPreview {
        icon_id: icon.id.clone(),
        name: icon.name.clone(),
        preview_data_url: format!(
            "data:image/png;base64,{}",
            base64_encode(&preview.png_bytes)
        ),
        content_ratio: preview.content_ratio,
        is_opaque: preview.is_opaque,
        width: preview.original_width,
        height: preview.original_height,
    })
}

pub fn normalize_icon_copy(
    store: &IconStore,
    app_id: &str,
    icon_id: &str,
    apply_squircle: bool,
) -> Result<AppEntry, AppError> {
    let mut config = store.load()?;
    let Some(app_index) = config.apps.iter().position(|app| app.id == app_id) else {
        return Err(AppError::new(ErrorCode::TargetNotFound, "找不到这个应用。"));
    };
    let Some(icon_index) = config.apps[app_index]
        .icons
        .iter()
        .position(|icon| icon.id == icon_id)
    else {
        return Err(AppError::new(ErrorCode::TargetNotFound, "找不到要规范化的图标。"));
    };
    let original_icon = config.apps[app_index].icons[icon_index].clone();
    let original_bytes = std::fs::read(store.icon_file(&original_icon.stored_file_name)?)?;
    decode_icon_bytes(&original_bytes)?;
    let normalized_png = generate_normalized_icon_png(&original_bytes, apply_squircle)?;
    let copy_name = normalized_copy_name(&original_icon.name);
    let imported = store.import_generated_png(&normalized_png, &copy_name)?;
    config.apps[app_index]
        .icons
        .insert(icon_index + 1, imported.clone());
    let saved = config.apps[app_index].clone();
    if let Err(error) = store.save(&config) {
        let _ = store.delete_icon(&imported.stored_file_name);
        return Err(error);
    }
    Ok(saved)
}

fn find_icon<'a>(config: &'a IconConfig, icon_id: &str) -> Result<&'a IconEntry, AppError> {
    config
        .apps
        .iter()
        .flat_map(|app| app.icons.iter())
        .find(|icon| icon.id == icon_id)
        .ok_or_else(|| AppError::new(ErrorCode::TargetNotFound, "找不到要预览的图标。"))
}

fn normalized_copy_name(original: &str) -> String {
    const SUFFIX: &str = "（规范）";
    let trimmed = original.trim();
    let suffix_chars = SUFFIX.chars().count();
    let max_prefix = 40usize.saturating_sub(suffix_chars);
    let prefix: String = trimmed.chars().take(max_prefix).collect();
    if prefix.is_empty() {
        format!("图标{SUFFIX}")
    } else {
        format!("{prefix}{SUFFIX}")
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinIconPreview {
    pub name: String,
    pub format: String,
    pub preview_data_url: String,
}

fn builtin_icon_root<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    if let Ok(resource_dir) = app.path().resource_dir() {
        for candidate in [
            resource_dir.join("resources/builtin-icons"),
            resource_dir.join("builtin-icons"),
        ] {
            if candidate.is_dir() {
                return Some(candidate);
            }
        }
    }
    let development = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/builtin-icons");
    development.is_dir().then_some(development)
}

fn list_builtin_previews(
    root: &Path,
    bundle_id: &str,
) -> Result<Vec<BuiltinIconPreview>, AppError> {
    let mut previews = Vec::new();
    for file in matching_icons(root, bundle_id)? {
        let bytes = std::fs::read(&file.path)?;
        decode_icon_bytes(&bytes)?;
        let preview = faithful_preview_from_bytes(&bytes, THUMBNAIL_SIZE)?;
        previews.push(BuiltinIconPreview {
            name: file.name,
            format: file.format.to_string(),
            preview_data_url: format!(
                "data:image/png;base64,{}",
                base64_encode(&preview.png_bytes)
            ),
        });
    }
    Ok(previews)
}

fn append_builtin_icons(
    store: &IconStore,
    root: &Path,
    bundle_id: &str,
    imported: &mut Vec<IconEntry>,
) -> Result<(), AppError> {
    for file in matching_icons(root, bundle_id)? {
        match store.import_icon(&file.path, Some(&file.name)) {
            Ok(icon) => imported.push(icon),
            Err(error) => {
                rollback_imported(
                    store,
                    &imported
                        .iter()
                        .map(|icon| icon.stored_file_name.clone())
                        .collect::<Vec<_>>(),
                );
                imported.clear();
                return Err(error);
            }
        }
    }
    Ok(())
}

fn import_drafts(store: &IconStore, icons: &[IconDraft]) -> Result<Vec<IconEntry>, AppError> {
    let mut imported = Vec::new();
    for draft in icons {
        let Some(source) = draft.source_path.as_deref() else {
            let imported_names = imported
                .iter()
                .map(|icon: &IconEntry| icon.stored_file_name.clone())
                .collect::<Vec<_>>();
            rollback_imported(store, &imported_names);
            return Err(AppError::new(ErrorCode::InvalidImage, "新图标缺少文件。"));
        };
        match store.import_icon(Path::new(source), Some(&draft.name)) {
            Ok(icon) => imported.push(icon),
            Err(error) => {
                rollback_imported(
                    store,
                    &imported
                        .iter()
                        .map(|icon| icon.stored_file_name.clone())
                        .collect::<Vec<_>>(),
                );
                return Err(error);
            }
        }
    }
    Ok(imported)
}

fn rollback_imported(store: &IconStore, file_names: &[String]) {
    for file_name in file_names {
        let _ = store.delete_icon(file_name);
    }
}

fn duplicate_app() -> AppError {
    AppError::new(ErrorCode::DuplicateApp, "这个应用路径已经在列表中。")
}

fn normalized_name(requested: &str, fallback: &str) -> String {
    let trimmed = requested.trim();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.chars().take(40).collect()
    }
}

#[allow(deprecated)]
fn read_bundle_metadata(plist_path: &Path) -> (Option<String>, Option<String>) {
    let Some(path) = plist_path.to_str() else {
        return (None, None);
    };
    let Some(dictionary) = (unsafe {
        NSDictionary::<NSString, NSObject>::dictionaryWithContentsOfFile(&NSString::from_str(path))
    }) else {
        return (None, None);
    };
    let name = plist_string(&dictionary, "CFBundleDisplayName")
        .or_else(|| plist_string(&dictionary, "CFBundleName"));
    let bundle_id = plist_string(&dictionary, "CFBundleIdentifier");
    (name, bundle_id)
}

#[allow(deprecated)]
fn read_bundle_version(plist_path: &Path) -> Option<String> {
    let path = plist_path.to_str()?;
    let dictionary = unsafe {
        NSDictionary::<NSString, NSObject>::dictionaryWithContentsOfFile(&NSString::from_str(path))
    }?;
    let short = plist_string(&dictionary, "CFBundleShortVersionString")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty() && !value.chars().any(char::is_control));
    let build = plist_string(&dictionary, "CFBundleVersion")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty() && !value.chars().any(char::is_control));
    let combined = match (short, build) {
        (Some(s), Some(b)) => format!("{s} ({b})"),
        (Some(s), None) => s,
        (None, Some(b)) => b,
        (None, None) => return None,
    };
    Some(combined.chars().take(128).collect())
}

fn check_app_versions_with_bundle(
    store: &IconStore,
    current_bundle: Option<&Path>,
) -> Result<Vec<AppVersionStatus>, AppError> {
    let config = store.load()?;
    let mut results = Vec::new();
    for app in &config.apps {
        if !app.is_self && is_system_protected_app(&app.app_path, app.bundle_id.as_deref()) {
            continue;
        }
        if app.last_applied_icon_id.is_none() {
            continue;
        }
        let Some(last_applied_version) = app.last_applied_app_version.as_ref() else {
            continue;
        };
        let plist_path = if app.is_self {
            let Some(bundle) = current_bundle else {
                continue;
            };
            bundle.join("Contents").join("Info.plist")
        } else {
            PathBuf::from(&app.app_path)
                .join("Contents")
                .join("Info.plist")
        };
        let current_version = read_bundle_version(&plist_path);
        let may_have_updated = current_version
            .as_ref()
            .is_some_and(|current| current != last_applied_version);
        results.push(AppVersionStatus {
            app_id: app.id.clone(),
            last_applied_version: last_applied_version.clone(),
            current_version,
            may_have_updated,
        });
    }
    Ok(results)
}

fn dismiss_update_notice_with_bundle(
    store: &IconStore,
    app_id: &str,
    current_bundle: Option<&Path>,
) -> Result<AppEntry, AppError> {
    let mut config = store.load()?;
    let Some(app) = config.apps.iter_mut().find(|entry| entry.id == app_id) else {
        return Err(AppError::new(ErrorCode::TargetNotFound, "找不到这个应用。"));
    };
    if app.last_applied_icon_id.is_none() {
        return Err(AppError::new(
            ErrorCode::InvalidApp,
            "这个应用尚未应用过自定义图标。",
        ));
    }
    let plist_path = if app.is_self {
        let Some(bundle) = current_bundle else {
            return Err(AppError::new(
                ErrorCode::InvalidApp,
                "开发模式下无法读取本应用安装包版本。",
            ));
        };
        bundle.join("Contents").join("Info.plist")
    } else {
        PathBuf::from(&app.app_path)
            .join("Contents")
            .join("Info.plist")
    };
    if let Some(current_version) = read_bundle_version(&plist_path) {
        app.last_applied_app_version = Some(current_version);
        let saved = app.clone();
        store.save(&config)?;
        return Ok(saved);
    }
    Ok(app.clone())
}

fn plist_string(dictionary: &NSDictionary<NSString, NSObject>, key: &str) -> Option<String> {
    let object = dictionary.objectForKey(&NSString::from_str(key))?;
    let string = object.downcast::<NSString>().ok()?;
    autoreleasepool(|pool| Some(unsafe { string.to_str(pool) }.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    const TINY_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "icon-manager-catalog-{}-{}-{}",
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

    fn write_app(root: &Path, name: &str, bundle_id: &str) -> std::path::PathBuf {
        let app = root.join(format!("{name}.app"));
        fs::create_dir_all(app.join("Contents")).unwrap();
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleDisplayName</key><string>{name}</string>
<key>CFBundleIdentifier</key><string>{bundle_id}</string>
</dict></plist>"#
        );
        fs::write(app.join("Contents").join("Info.plist"), plist).unwrap();
        app
    }

    fn write_png(path: &Path) {
        fs::write(path, TINY_PNG).unwrap();
    }

    #[test]
    fn reorder_persists_and_rejects_stale_or_duplicate_ids() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let image = root.0.join("icon.png");
        write_png(&image);
        let draft = IconDraft {
            existing_id: None,
            source_path: Some(image.to_str().unwrap().to_string()),
            name: "Icon".to_string(),
        };
        let first = create_app(
            &store,
            &write_app(&root.0, "First", "app.first"),
            std::slice::from_ref(&draft),
        )
        .unwrap();
        let second = create_app(
            &store,
            &write_app(&root.0, "Second", "app.second"),
            &[draft],
        )
        .unwrap();
        let saved = reorder_apps(&store, &[second.id.clone(), first.id.clone()]).unwrap();
        assert_eq!(saved, vec![second.clone(), first.clone()]);
        let reopened = IconStore::open(&root.0).unwrap();
        assert!(reorder_apps(&reopened, std::slice::from_ref(&first.id)).is_err());
        assert!(reorder_apps(&reopened, &[second.id.clone(), second.id]).is_err());
        assert_eq!(reopened.load().unwrap().apps, saved);
    }

    #[test]
    fn creates_edits_and_deletes_without_marking_icon_applied() {
        let root = TempDir::new();
        let files = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let app = write_app(&files.0, "Sample", "app.sample.test");
        let first = files.0.join("one.png");
        let second = files.0.join("two.png");
        write_png(&first);
        write_png(&second);

        let metadata = describe_app(&app).unwrap();
        assert_eq!(metadata.name, "Sample");
        assert_eq!(metadata.bundle_id.as_deref(), Some("app.sample.test"));

        let created = create_app(
            &store,
            &app,
            &[
                IconDraft {
                    existing_id: None,
                    source_path: Some(first.to_str().unwrap().to_string()),
                    name: "One".to_string(),
                },
                IconDraft {
                    existing_id: None,
                    source_path: Some(second.to_str().unwrap().to_string()),
                    name: "Two".to_string(),
                },
            ],
        )
        .unwrap();
        assert_eq!(created.icons.len(), 2);
        assert!(created.last_applied_icon_id.is_none());
        assert_eq!(
            created.selected_icon_id.as_ref(),
            Some(&created.icons[0].id)
        );
        fs::remove_file(&first).unwrap();
        assert!(store.icon_file(&created.icons[0].stored_file_name).is_ok());

        let duplicate = create_app(
            &store,
            &app,
            &[IconDraft {
                existing_id: None,
                source_path: Some(second.to_str().unwrap().to_string()),
                name: "Again".to_string(),
            }],
        )
        .unwrap_err();
        assert_eq!(duplicate.code, ErrorCode::DuplicateApp);
        assert_eq!(list_apps(&store).unwrap().len(), 1);

        let moved = write_app(&files.0, "Moved", "app.moved.test");
        let updated = update_app(
            &store,
            &created.id,
            &moved,
            &[IconDraft {
                existing_id: Some(created.icons[0].id.clone()),
                source_path: None,
                name: "Renamed".to_string(),
            }],
        )
        .unwrap();
        assert_eq!(
            updated.app_path,
            moved.canonicalize().unwrap().to_str().unwrap()
        );
        assert_eq!(updated.icons.len(), 1);
        assert_eq!(updated.icons[0].name, "Renamed");
        assert!(store.icon_file(&created.icons[1].stored_file_name).is_err());

        delete_app(&store, &created.id).unwrap();
        assert!(list_apps(&store).unwrap().is_empty());
        assert!(store.icon_file(&updated.icons[0].stored_file_name).is_err());
    }

    #[test]
    fn selecting_an_icon_does_not_record_a_system_apply() {
        let root = TempDir::new();
        let files = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let app = write_app(&files.0, "Sample", "app.sample.test");
        let first = files.0.join("one.png");
        let second = files.0.join("two.png");
        let third = files.0.join("three.png");
        write_png(&first);
        write_png(&second);
        write_png(&third);
        let created = create_app(
            &store,
            &app,
            &[
                IconDraft {
                    existing_id: None,
                    source_path: Some(first.to_str().unwrap().to_string()),
                    name: "One".to_string(),
                },
                IconDraft {
                    existing_id: None,
                    source_path: Some(second.to_str().unwrap().to_string()),
                    name: "Two".to_string(),
                },
            ],
        )
        .unwrap();

        let selected = select_icon(&store, &created.id, &created.icons[1].id).unwrap();
        assert_eq!(
            selected.selected_icon_id.as_deref(),
            Some(created.icons[1].id.as_str())
        );
        assert!(selected.last_applied_icon_id.is_none());

        let added = add_icon(&store, &created.id, &third, "Three").unwrap();
        assert_eq!(added.icons.len(), 3);
        assert_eq!(
            added.selected_icon_id.as_deref(),
            Some(created.icons[1].id.as_str())
        );
        assert!(added.last_applied_icon_id.is_none());
        let reloaded = list_apps(&IconStore::open(&root.0).unwrap()).unwrap();
        assert_eq!(reloaded[0].selected_icon_id, added.selected_icon_id);
    }

    #[test]
    fn applying_by_saved_id_records_success_only_after_native_call() {
        let root = TempDir::new();
        let files = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let app = write_app(&files.0, "Sample", "app.sample.test");
        let png = files.0.join("one.png");
        write_png(&png);
        let created = create_app(
            &store,
            &app,
            &[IconDraft {
                existing_id: None,
                source_path: Some(png.to_str().unwrap().to_string()),
                name: "One".to_string(),
            }],
        )
        .unwrap();
        let plist_path = PathBuf::from(&created.app_path)
            .join("Contents")
            .join("Info.plist");
        let plist_before = fs::read(&plist_path).unwrap();

        fs::remove_dir_all(&created.app_path).unwrap();
        let missing = apply_selected_icon(&store, &created.id).unwrap_err();
        assert_ne!(missing.code.as_str(), "OK");
        assert!(list_apps(&store).unwrap()[0].last_applied_icon_id.is_none());

        let restored = write_app(&files.0, "Sample", "app.sample.test");
        let mut config = store.load().unwrap();
        config.apps[0].app_path = restored
            .canonicalize()
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        store.save(&config).unwrap();
        let applied = apply_selected_icon(&store, &created.id).unwrap();
        assert!(applied.success);
        let saved = list_apps(&store).unwrap();
        assert_eq!(saved[0].last_applied_icon_id, created.selected_icon_id);
        assert!(saved[0].last_applied_at.is_some());
        assert_eq!(
            fs::read(restored.join("Contents").join("Info.plist")).unwrap(),
            plist_before
        );

        let unknown =
            apply_selected_icon(&store, "99999999-9999-4999-8999-999999999999").unwrap_err();
        assert_eq!(unknown.code, ErrorCode::TargetNotFound);
    }

    #[test]
    fn restoring_default_keeps_saved_pngs_and_the_management_record() {
        let root = TempDir::new();
        let files = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let app = write_app(&files.0, "Sample", "app.sample.test");
        let png = files.0.join("one.png");
        write_png(&png);
        let created = create_app(
            &store,
            &app,
            &[IconDraft {
                existing_id: None,
                source_path: Some(png.to_str().unwrap().to_string()),
                name: "One".to_string(),
            }],
        )
        .unwrap();
        apply_selected_icon(&store, &created.id).unwrap();
        let icon_file = store.icon_file(&created.icons[0].stored_file_name).unwrap();
        let icon_bytes = fs::read(&icon_file).unwrap();

        fs::remove_dir_all(&created.app_path).unwrap();
        let missing = restore_default_icon(&store, &created.id).unwrap_err();
        assert_eq!(missing.code, ErrorCode::TargetNotFound);
        assert!(list_apps(&store).unwrap()[0].last_applied_icon_id.is_some());
        assert_eq!(fs::read(&icon_file).unwrap(), icon_bytes);

        let restored_app = write_app(&files.0, "Sample", "app.sample.test");
        let mut config = store.load().unwrap();
        config.apps[0].app_path = restored_app
            .canonicalize()
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        store.save(&config).unwrap();
        let restored = restore_default_icon(&store, &created.id).unwrap();
        assert!(restored.success);
        assert!(restored.message.contains("不会恢复"));
        let saved = list_apps(&store).unwrap();
        assert_eq!(saved.len(), 1);
        assert!(saved[0].last_applied_icon_id.is_none());
        assert_eq!(saved[0].selected_icon_id, created.selected_icon_id);
        assert_eq!(saved[0].icons.len(), 1);
        assert_eq!(
            fs::read(store.icon_file(&created.icons[0].stored_file_name).unwrap()).unwrap(),
            icon_bytes
        );
        assert!(
            app_system_icon(&store, &created.id)
                .unwrap()
                .starts_with("data:image/png;base64,iVBOR")
        );
        assert_eq!(
            app_system_icon(&store, "unknown").unwrap_err().code,
            ErrorCode::TargetNotFound
        );
    }

    #[test]
    fn batch_apply_continues_after_failure_and_skips_unselected() {
        let root = TempDir::new();
        let files = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let missing = write_app(&files.0, "Missing", "app.missing.test");
        let present = write_app(&files.0, "Present", "app.present.test");
        let skipped = write_app(&files.0, "Skipped", "app.skipped.test");
        let missing_png = files.0.join("missing.png");
        let present_png = files.0.join("present.png");
        let skipped_png = files.0.join("skipped.png");
        write_png(&missing_png);
        write_png(&present_png);
        write_png(&skipped_png);
        let draft = |path: &std::path::Path| IconDraft {
            existing_id: None,
            source_path: Some(path.to_str().unwrap().to_string()),
            name: "Icon".to_string(),
        };
        let missing_app = create_app(&store, &missing, &[draft(&missing_png)]).unwrap();
        let present_app = create_app(&store, &present, &[draft(&present_png)]).unwrap();
        let skipped_app = create_app(&store, &skipped, &[draft(&skipped_png)]).unwrap();
        fs::remove_dir_all(&missing_app.app_path).unwrap();
        let mut config = store.load().unwrap();
        config
            .apps
            .iter_mut()
            .find(|app| app.id == skipped_app.id)
            .unwrap()
            .selected_icon_id = None;
        store.save(&config).unwrap();

        let mut seen = Vec::new();
        let result =
            apply_all_selected_icons(&store, |progress| seen.push(progress.completed)).unwrap();
        assert_eq!(result.total, 3);
        assert_eq!(result.succeeded, 1);
        assert_eq!(result.failed, 1);
        assert_eq!(result.skipped, 1);
        assert_eq!(seen, vec![1, 2, 3]);
        assert_eq!(result.items[0].status, "failed");
        assert!(!result.items[0].message.is_empty());
        assert_eq!(result.items[1].status, "success");
        assert_eq!(result.items[2].status, "skipped");
        let saved = list_apps(&store).unwrap();
        assert!(
            saved
                .iter()
                .find(|app| app.id == missing_app.id)
                .unwrap()
                .last_applied_icon_id
                .is_none()
        );
        assert_eq!(
            saved
                .iter()
                .find(|app| app.id == present_app.id)
                .unwrap()
                .last_applied_icon_id
                .as_ref(),
            Some(&present_app.icons[0].id)
        );
        assert_eq!(
            saved
                .iter()
                .find(|app| app.id == skipped_app.id)
                .unwrap()
                .icons
                .len(),
            1
        );
    }

    #[test]
    fn creating_an_app_copies_matching_builtin_icons_without_applying_them() {
        let root = TempDir::new();
        let files = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let app = write_app(&files.0, "Kitty", "net.kovidgoyal.kitty");
        let builtin = files.0.join("builtin");
        fs::create_dir_all(builtin.join("kitty")).unwrap();
        write_png(&builtin.join("kitty").join("custom.png"));
        let icns = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("icons/icon.icns");
        fs::copy(icns, builtin.join("kitty").join("light.icns")).unwrap();
        fs::write(builtin.join("kitty").join("notes.txt"), b"not an icon").unwrap();

        let created = create_app_with_builtins(&store, &app, &[], Some(&builtin)).unwrap();
        assert_eq!(created.icons.len(), 2);
        assert!(
            created
                .icons
                .iter()
                .any(|icon| icon.stored_file_name.ends_with(".png"))
        );
        assert!(
            created
                .icons
                .iter()
                .any(|icon| icon.stored_file_name.ends_with(".icns"))
        );
        assert!(created.selected_icon_id.is_some());
        assert!(created.last_applied_icon_id.is_none());
        let png_id = created
            .icons
            .iter()
            .find(|icon| icon.stored_file_name.ends_with(".png"))
            .unwrap();
        let icns_id = created
            .icons
            .iter()
            .find(|icon| icon.stored_file_name.ends_with(".icns"))
            .unwrap();
        assert!(
            preview_icon(&store, &png_id.id)
                .unwrap()
                .preview_data_url
                .starts_with("data:image/png;base64,")
        );
        assert!(
            preview_icon(&store, &icns_id.id)
                .unwrap()
                .preview_data_url
                .starts_with("data:image/png;base64,")
        );

        let other = write_app(&files.0, "Other", "app.other.test");
        let empty = create_app_with_builtins(&store, &other, &[], Some(&builtin)).unwrap();
        assert!(empty.icons.is_empty());
        assert!(empty.selected_icon_id.is_none());
        assert!(empty.last_applied_icon_id.is_none());
        assert_eq!(list_apps(&store).unwrap().len(), 2);
    }

    #[test]
    fn creating_an_app_without_icons_keeps_an_empty_library() {
        let root = TempDir::new();
        let files = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let app = write_app(&files.0, "Plain", "app.plain.test");

        let created = create_app(&store, &app, &[]).unwrap();
        assert!(created.icons.is_empty());
        assert!(created.selected_icon_id.is_none());
        assert!(created.last_applied_icon_id.is_none());
        let saved = list_apps(&store).unwrap();
        assert_eq!(saved.len(), 1);
        assert!(saved[0].icons.is_empty());
    }

    #[test]
    fn initializes_self_entry_once_at_index_zero_and_syncs_bundle_path() {
        let root = TempDir::new();
        let files = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let builtin = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/builtin-icons");

        // First initialization in dev mode creates self entry with all 11 icons, unselected.
        let initial = ensure_self_entry(&store, Some(&builtin), None).unwrap();
        assert_eq!(initial.apps.len(), 1);
        let self_app = &initial.apps[0];
        assert!(self_app.is_self);
        assert_eq!(self_app.name, SELF_APP_NAME);
        assert_eq!(self_app.bundle_id.as_deref(), Some(SELF_BUNDLE_ID));
        assert_eq!(self_app.app_path, "");
        assert_eq!(self_app.icons.len(), 11);
        assert!(self_app.selected_icon_id.is_none());
        assert!(self_app.last_applied_icon_id.is_none());

        // User edits self icons; subsequent ensure_self_entry must not overwrite or re-import.
        let kept_id = self_app.icons[0].id.clone();
        let updated = update_app(
            &store,
            &self_app.id,
            Path::new(""),
            &[IconDraft {
                existing_id: Some(kept_id.clone()),
                source_path: None,
                name: "主印".to_string(),
            }],
        )
        .unwrap();
        assert_eq!(updated.icons.len(), 1);
        assert_eq!(updated.icons[0].name, "主印");
        assert!(updated.selected_icon_id.is_none());

        let mut legacy = store.load().unwrap();
        legacy.apps[0].bundle_id = Some(LEGACY_SELF_BUNDLE_ID.to_string());
        store.save(&legacy).unwrap();
        let migrated = ensure_self_entry(&store, Some(&builtin), None).unwrap();
        assert_eq!(migrated.apps[0], updated);
        assert_eq!(store.load().unwrap(), migrated);

        let bundle_a = write_app(&files.0, "Icon Manager", SELF_BUNDLE_ID);
        let synced_a = ensure_self_entry(&store, Some(&builtin), Some(&bundle_a)).unwrap();
        assert_eq!(synced_a.apps[0].icons.len(), 1);
        assert_eq!(synced_a.apps[0].icons[0].name, "主印");
        assert_eq!(
            synced_a.apps[0].app_path,
            bundle_a.canonicalize().unwrap().to_str().unwrap()
        );

        // Moving the .app bundle updates app_path dynamically.
        let moved_dir = files.0.join("Applications");
        fs::create_dir_all(&moved_dir).unwrap();
        let bundle_b = write_app(&moved_dir, "Icon Manager", SELF_BUNDLE_ID);
        let synced_b = ensure_self_entry(&store, Some(&builtin), Some(&bundle_b)).unwrap();
        assert_eq!(
            synced_b.apps[0].app_path,
            bundle_b.canonicalize().unwrap().to_str().unwrap()
        );
    }

    #[test]
    fn migrating_v3_prepends_self_entry_and_leaves_corrupt_or_future_config_untouched() {
        let root = TempDir::new();
        let files = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let builtin = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/builtin-icons");

        let kitty = write_app(&files.0, "Kitty", "net.kovidgoyal.kitty");
        let kitty_png = files.0.join("kitty.png");
        write_png(&kitty_png);
        let created = create_app(
            &store,
            &kitty,
            &[IconDraft {
                existing_id: None,
                source_path: Some(kitty_png.to_str().unwrap().to_string()),
                name: "Kitty".to_string(),
            }],
        )
        .unwrap();

        // Downgrade on-disk JSON to v3 format (without dockRingStyle / isSelf).
        let mut v3 = serde_json::to_value(store.load().unwrap()).unwrap();
        v3["schemaVersion"] = 3.into();
        v3["dockDisplayMode"] = "ball".into();
        v3["dockPosition"] = serde_json::json!({"centerX": 300, "bottomY": 40});
        v3.as_object_mut().unwrap().remove("dockRingStyle");
        v3["apps"][0].as_object_mut().unwrap().remove("isSelf");
        let config_path = root.0.join("config.json");
        fs::write(&config_path, serde_json::to_vec(&v3).unwrap()).unwrap();

        let migrated = ensure_self_entry(&store, Some(&builtin), None).unwrap();
        assert_eq!(migrated.schema_version, crate::model::CURRENT_SCHEMA_VERSION);
        assert!(migrated.fullscreen_overlay);
        assert!(migrated.snippets.is_empty());
        assert_eq!(migrated.dock_display_mode, crate::model::DockDisplayMode::Ball);
        assert_eq!(
            migrated.dock_ring_style,
            crate::model::DockRingStyle::Astrolabe
        );
        assert_eq!(migrated.apps.len(), 2);
        assert!(migrated.apps[0].is_self);
        assert_eq!(migrated.apps[1].id, created.id);
        assert!(!migrated.apps[1].is_self);

        // Corrupt and future (> 4) configs must never be overwritten or pollute icons/.
        let icons_before = fs::read_dir(store.icons_dir()).unwrap().count();
        let corrupt = b"{broken-v4";
        fs::write(&config_path, corrupt).unwrap();
        assert!(ensure_self_entry(&store, Some(&builtin), None).is_err());
        assert_eq!(fs::read(&config_path).unwrap(), corrupt);

        let future = br#"{"schemaVersion": 5, "apps": []}"#;
        fs::write(&config_path, future).unwrap();
        assert_eq!(
            ensure_self_entry(&store, Some(&builtin), None)
                .unwrap_err()
                .code,
            ErrorCode::ConfigUnsupported
        );
        assert_eq!(fs::read(&config_path).unwrap(), future);
        assert_eq!(fs::read_dir(store.icons_dir()).unwrap().count(), icons_before);
    }

    #[test]
    fn enforces_self_entry_write_protections_across_delete_rebind_create_and_reorder() {
        let root = TempDir::new();
        let files = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let builtin = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/builtin-icons");

        let config = ensure_self_entry(&store, Some(&builtin), None).unwrap();
        let self_app = config.apps[0].clone();

        // Cannot delete self.
        assert_eq!(
            delete_app(&store, &self_app.id).unwrap_err().code,
            ErrorCode::InvalidApp
        );

        // Cannot rebind self to another .app.
        let other = write_app(&files.0, "Other", "app.other.test");
        let kept_draft = IconDraft {
            existing_id: Some(self_app.icons[0].id.clone()),
            source_path: None,
            name: self_app.icons[0].name.clone(),
        };
        assert_eq!(
            update_app(&store, &self_app.id, &other, std::slice::from_ref(&kept_draft))
                .unwrap_err()
                .code,
            ErrorCode::InvalidApp
        );

        // Both release and development builds are managed by the pinned self entry.
        let self_copy = write_app(&files.0, "Icon Manager Copy", SELF_BUNDLE_ID);
        assert_eq!(describe_app(&self_copy).unwrap_err().code, ErrorCode::InvalidApp);
        assert_eq!(
            create_app(&store, &self_copy, &[]).unwrap_err().code,
            ErrorCode::InvalidApp
        );
        let legacy_copy = write_app(&files.0, "Icon Manager Legacy", LEGACY_SELF_BUNDLE_ID);
        assert_eq!(
            describe_app(&legacy_copy).unwrap_err().code,
            ErrorCode::InvalidApp
        );

        // Add two normal apps and test reorder protections.
        let first = create_app(&store, &other, &[]).unwrap();
        let second_path = write_app(&files.0, "Second", "app.second.test");
        let second = create_app(&store, &second_path, &[]).unwrap();

        // Reordering with only non-self IDs keeps self pinned at index 0.
        let reordered = reorder_apps(&store, &[second.id.clone(), first.id.clone()]).unwrap();
        assert_eq!(reordered.len(), 3);
        assert!(reordered[0].is_self);
        assert_eq!(reordered[1].id, second.id);
        assert_eq!(reordered[2].id, first.id);

        // Passing self ID at index 0 also succeeds.
        let reordered_again =
            reorder_apps(&store, &[self_app.id.clone(), first.id.clone(), second.id.clone()])
                .unwrap();
        assert_eq!(reordered_again[0].id, self_app.id);
        assert_eq!(reordered_again[1].id, first.id);
        assert_eq!(reordered_again[2].id, second.id);

        // Moving self out of index 0 is rejected.
        assert_eq!(
            reorder_apps(&store, &[first.id.clone(), self_app.id, second.id])
                .unwrap_err()
                .code,
            ErrorCode::InvalidApp
        );
    }

    #[test]
    fn self_apply_and_restore_handle_dev_skip_and_packaged_bundle_safely() {
        let root = TempDir::new();
        let files = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let builtin = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/builtin-icons");

        let config = ensure_self_entry(&store, Some(&builtin), None).unwrap();
        let self_id = config.apps[0].id.clone();
        let icon_id = config.apps[0].icons[0].id.clone();
        select_icon(&store, &self_id, &icon_id).unwrap();

        // Dev mode (no .app bundle): single apply & restore safely fail without recording success.
        assert_eq!(
            apply_selected_icon_with_bundle(&store, &self_id, None)
                .unwrap_err()
                .code,
            ErrorCode::InvalidApp
        );
        assert_eq!(
            restore_default_icon_with_bundle(&store, &self_id, None)
                .unwrap_err()
                .code,
            ErrorCode::InvalidApp
        );
        assert!(list_apps(&store).unwrap()[0].last_applied_icon_id.is_none());
        assert!(
            app_system_icon_with_bundle(&store, &self_id, None, false)
                .unwrap()
                .starts_with("data:image/png;base64,iVBOR")
        );

        // Batch apply skips self in dev mode while applying other valid apps.
        let other = write_app(&files.0, "Other", "app.other.test");
        let other_png = files.0.join("other.png");
        write_png(&other_png);
        let other_app = create_app(
            &store,
            &other,
            &[IconDraft {
                existing_id: None,
                source_path: Some(other_png.to_str().unwrap().to_string()),
                name: "Other".to_string(),
            }],
        )
        .unwrap();
        let batch_dev = apply_all_selected_icons_with_bundle(&store, None, None, |_| {}).unwrap();
        assert_eq!(batch_dev.total, 2);
        assert_eq!(batch_dev.succeeded, 1);
        assert_eq!(batch_dev.skipped, 1);
        assert_eq!(batch_dev.failed, 0);
        assert_eq!(batch_dev.items[0].app_id, self_id);
        assert_eq!(batch_dev.items[0].status, "skipped");
        assert_eq!(batch_dev.items[1].app_id, other_app.id);
        assert_eq!(batch_dev.items[1].status, "success");

        // Packaged mode (valid temp .app): apply and restore succeed without touching Contents/Info.plist.
        let self_bundle = write_app(&files.0, "Icon Manager", SELF_BUNDLE_ID);
        let plist_path = self_bundle.join("Contents").join("Info.plist");
        let plist_before = fs::read(&plist_path).unwrap();

        let applied = apply_selected_icon_with_bundle(&store, &self_id, Some(&self_bundle)).unwrap();
        assert!(applied.success);
        let after_apply = list_apps(&store).unwrap();
        assert_eq!(
            after_apply[0].last_applied_icon_id.as_deref(),
            Some(icon_id.as_str())
        );
        assert!(after_apply[0].last_applied_at.is_some());
        assert_eq!(fs::read(&plist_path).unwrap(), plist_before);
        assert!(
            app_system_icon_with_bundle(&store, &self_id, Some(&self_bundle), false)
                .unwrap()
                .starts_with("data:image/png;base64,iVBOR")
        );

        let restored = restore_default_icon_with_bundle(&store, &self_id, Some(&self_bundle)).unwrap();
        assert!(restored.success);
        let after_restore = list_apps(&store).unwrap();
        assert!(after_restore[0].last_applied_icon_id.is_none());
        assert!(after_restore[0].last_applied_at.is_none());
        assert_eq!(after_restore[0].icons.len(), 11);
        assert_eq!(fs::read(&plist_path).unwrap(), plist_before);
    }

    #[test]
    fn faithful_large_preview_and_normalize_copy_preserve_original() {
        let root = TempDir::new();
        let files = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let app = write_app(&files.0, "Sample", "app.sample.test");
        let builtin = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources/builtin-icons/GPT/五行流光终端图标.png");
        let created = create_app(
            &store,
            &app,
            &[IconDraft {
                existing_id: None,
                source_path: Some(builtin.to_str().unwrap().to_string()),
                name: "GPT".to_string(),
            }],
        )
        .unwrap();
        let icon_id = created.icons[0].id.clone();

        let faithful = faithful_preview_icon(&store, &icon_id).unwrap();
        assert!(faithful.preview_data_url.starts_with("data:image/png;base64,"));
        assert!(faithful.content_ratio > 0.7 && faithful.content_ratio <= 1.0);

        let large = large_preview_icon(&store, &icon_id).unwrap();
        assert!(large.preview_data_url.starts_with("data:image/png;base64,"));
        assert!(large.width >= 512 && large.height >= 512);

        let updated = normalize_icon_copy(&store, &created.id, &icon_id, true).unwrap();
        assert_eq!(updated.icons.len(), 2);
        assert_eq!(updated.icons[0].id, icon_id);
        assert_eq!(updated.icons[1].name, "GPT（规范）");
        assert!(
            normalize_icon_copy(&store, &created.id, "99999999-9999-4999-8999-999999999999", false)
                .is_err()
        );
    }

    #[test]
    fn rename_and_delete_single_icon_validate_ownership_and_update_pointers() {
        let root = TempDir::new();
        let files = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let app_a = write_app(&files.0, "Alpha", "app.alpha.test");
        let app_b = write_app(&files.0, "Beta", "app.beta.test");
        let png_1 = files.0.join("one.png");
        let png_2 = files.0.join("two.png");
        write_png(&png_1);
        write_png(&png_2);

        let a = create_app(
            &store,
            &app_a,
            &[
                IconDraft {
                    existing_id: None,
                    source_path: Some(png_1.to_str().unwrap().to_string()),
                    name: "One".to_string(),
                },
                IconDraft {
                    existing_id: None,
                    source_path: Some(png_2.to_str().unwrap().to_string()),
                    name: "Two".to_string(),
                },
            ],
        )
        .unwrap();
        let b = create_app(&store, &app_b, &[]).unwrap();

        // Cross-app icon access is rejected.
        assert_eq!(
            rename_icon(&store, &b.id, &a.icons[0].id, "Hijack")
                .unwrap_err()
                .code,
            ErrorCode::TargetNotFound
        );
        assert_eq!(
            delete_single_icon(&store, &b.id, &a.icons[0].id)
                .unwrap_err()
                .code,
            ErrorCode::TargetNotFound
        );

        // Blank or control names are rejected.
        assert_eq!(
            rename_icon(&store, &a.id, &a.icons[0].id, "   ")
                .unwrap_err()
                .code,
            ErrorCode::InvalidImage
        );
        let renamed = rename_icon(&store, &a.id, &a.icons[0].id, "  新名字  ").unwrap();
        assert_eq!(renamed.icons[0].name, "新名字");

        apply_selected_icon(&store, &a.id).unwrap();
        let after_delete = delete_single_icon(&store, &a.id, &a.icons[0].id).unwrap();
        assert_eq!(after_delete.icons.len(), 1);
        assert_eq!(
            after_delete.selected_icon_id.as_deref(),
            Some(a.icons[1].id.as_str())
        );
        assert!(after_delete.last_applied_icon_id.is_none());
        assert!(after_delete.last_applied_at.is_none());
        assert!(store.icon_file(&a.icons[0].stored_file_name).is_err());

        let empty_after = delete_single_icon(&store, &a.id, &a.icons[1].id).unwrap();
        assert!(empty_after.icons.is_empty());
        assert!(empty_after.selected_icon_id.is_none());
    }

    #[test]
    fn app_version_check_detects_updates_supports_dismiss_and_filtered_batch_apply() {
        let root = TempDir::new();
        let files = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let app_a = write_app(&files.0, "AppA", "app.a.test");
        let app_b = write_app(&files.0, "AppB", "app.b.test");
        let plist_a = app_a.join("Contents").join("Info.plist");
        fs::write(
            &plist_a,
            r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleDisplayName</key><string>AppA</string>
<key>CFBundleIdentifier</key><string>app.a.test</string>
<key>CFBundleShortVersionString</key><string>1.0.0</string>
<key>CFBundleVersion</key><string>10</string>
</dict></plist>"#,
        )
        .unwrap();

        let png = files.0.join("icon.png");
        write_png(&png);
        let draft = IconDraft {
            existing_id: None,
            source_path: Some(png.to_str().unwrap().to_string()),
            name: "Icon".to_string(),
        };
        let entry_a = create_app(&store, &app_a, std::slice::from_ref(&draft)).unwrap();
        let entry_b = create_app(&store, &app_b, std::slice::from_ref(&draft)).unwrap();

        // Apply only AppA first via filtered batch apply.
        assert!(
            apply_all_selected_icons_with_bundle(&store, None, Some(&[]), |_| {}).is_err()
        );
        assert_eq!(
            apply_all_selected_icons_with_bundle(
                &store,
                None,
                Some(&["99999999-9999-4999-8999-999999999999".to_string()]),
                |_| {}
            )
            .unwrap_err()
            .code,
            ErrorCode::TargetNotFound
        );
        let batch = apply_all_selected_icons_with_bundle(
            &store,
            None,
            Some(std::slice::from_ref(&entry_a.id)),
            |_| {},
        )
        .unwrap();
        assert_eq!(batch.total, 1);
        assert_eq!(batch.succeeded, 1);

        let apps_after = list_apps(&store).unwrap();
        assert_eq!(
            apps_after[0].last_applied_app_version.as_deref(),
            Some("1.0.0 (10)")
        );
        assert!(apps_after[1].last_applied_icon_id.is_none());

        // Same version -> not updated.
        let same = check_app_versions_with_bundle(&store, None).unwrap();
        assert_eq!(same.len(), 1);
        assert!(!same[0].may_have_updated);

        // Simulated app upgrade in Info.plist -> flagged as may_have_updated.
        fs::write(
            &plist_a,
            r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleDisplayName</key><string>AppA</string>
<key>CFBundleIdentifier</key><string>app.a.test</string>
<key>CFBundleShortVersionString</key><string>1.1.0</string>
<key>CFBundleVersion</key><string>12</string>
</dict></plist>"#,
        )
        .unwrap();
        let updated = check_app_versions_with_bundle(&store, None).unwrap();
        assert!(updated[0].may_have_updated);
        assert_eq!(updated[0].current_version.as_deref(), Some("1.1.0 (12)"));

        // Dismiss updates recorded version without re-applying.
        let dismissed = dismiss_update_notice_with_bundle(&store, &entry_a.id, None).unwrap();
        assert_eq!(
            dismissed.last_applied_app_version.as_deref(),
            Some("1.1.0 (12)")
        );
        assert!(
            !check_app_versions_with_bundle(&store, None).unwrap()[0].may_have_updated
        );

        // Missing version in Info.plist never causes false positive.
        apply_selected_icon(&store, &entry_b.id).unwrap();
        assert!(list_apps(&store).unwrap()[1].last_applied_app_version.is_none());

        // Restoring default clears recorded version.
        restore_default_icon(&store, &entry_a.id).unwrap();
        assert!(list_apps(&store).unwrap()[0].last_applied_app_version.is_none());
    }

    #[test]
    fn finder_and_system_protected_apps_are_dock_only_and_skipped_in_batch() {
        assert!(is_finder_app(FINDER_APP_PATH, Some(FINDER_BUNDLE_ID)));
        assert!(is_finder_app(FINDER_APP_PATH, None));
        assert!(is_finder_app("/Other/Finder.app", Some(FINDER_BUNDLE_ID)));
        assert!(!is_finder_app("/Applications/Zed.app", Some("dev.zed.Zed")));

        assert!(is_system_protected_app(FINDER_APP_PATH, Some(FINDER_BUNDLE_ID)));
        assert!(is_system_protected_app("/System/Applications/Notes.app", None));
        assert!(!is_system_protected_app("/Applications/Zed.app", Some("dev.zed.Zed")));

        let root = TempDir::new();
        let files = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let finder_png = files.0.join("finder.png");
        write_png(&finder_png);
        let finder_entry = AppEntry {
            id: new_id(),
            name: "Finder".to_string(),
            bundle_id: Some(FINDER_BUNDLE_ID.to_string()),
            app_path: FINDER_APP_PATH.to_string(),
            is_self: false,
            icons: vec![store.import_icon(&finder_png, Some("Custom Finder")).unwrap()],
            selected_icon_id: None,
            last_applied_icon_id: None,
            last_applied_at: None,
            last_applied_app_version: None,
        };
        let selected_id = finder_entry.icons[0].id.clone();
        let mut config = crate::model::empty_config();
        config.apps.push(AppEntry {
            selected_icon_id: Some(selected_id.clone()),
            ..finder_entry
        });
        let finder_id = config.apps[0].id.clone();
        store.save(&config).unwrap();

        let apply_err = apply_selected_icon(&store, &finder_id).unwrap_err();
        assert_eq!(apply_err.code, ErrorCode::PermissionDenied);

        let restore_err = restore_default_icon(&store, &finder_id).unwrap_err();
        assert_eq!(restore_err.code, ErrorCode::PermissionDenied);

        let batch = apply_all_selected_icons(&store, |_| {}).unwrap();
        assert_eq!(batch.total, 1);
        assert_eq!(batch.skipped, 1);
        assert_eq!(batch.succeeded, 0);
        assert_eq!(batch.failed, 0);

        let cleared = clear_icon_selection(&store, &finder_id).unwrap();
        assert!(cleared.selected_icon_id.is_none());
        assert_eq!(cleared.icons.len(), 1);
        assert_eq!(cleared.icons[0].id, selected_id);

        let reselected = select_icon(&store, &finder_id, &selected_id).unwrap();
        assert_eq!(reselected.selected_icon_id.as_deref(), Some(selected_id.as_str()));
    }

    #[test]
    fn initializes_builtin_finder_entry_once_unselected_and_protects_from_delete_and_rebind() {
        if !Path::new(FINDER_APP_PATH).is_dir() {
            return;
        }
        let root = TempDir::new();
        let files = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let builtin = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/builtin-icons");

        let config = ensure_self_entry(&store, Some(&builtin), None).unwrap();
        assert_eq!(config.apps.len(), 1);

        let seeded = ensure_finder_entry(&store, Some(&builtin)).unwrap();
        assert_eq!(seeded.apps.len(), 2);
        assert!(seeded.apps[0].is_self);
        let finder = &seeded.apps[1];
        assert!(!finder.is_self);
        assert!(is_finder_app(&finder.app_path, finder.bundle_id.as_deref()));
        assert_eq!(finder.icons.len(), 7);
        assert!(finder.selected_icon_id.is_none());
        assert!(finder.last_applied_icon_id.is_none());

        // Selecting an icon and adding another app + reordering must not be overwritten.
        let chosen_id = finder.icons[0].id.clone();
        select_icon(&store, &finder.id, &chosen_id).unwrap();
        let other = write_app(&files.0, "Other", "app.other.test");
        let created_other = create_app(&store, &other, &[]).unwrap();
        let self_id = seeded.apps[0].id.clone();
        reorder_apps(
            &store,
            &[self_id, created_other.id.clone(), finder.id.clone()],
        )
        .unwrap();

        let again = ensure_finder_entry(&store, Some(&builtin)).unwrap();
        assert_eq!(again.apps.len(), 3);
        assert_eq!(again.apps[1].id, created_other.id);
        assert_eq!(again.apps[2].id, finder.id);
        assert_eq!(again.apps[2].selected_icon_id.as_deref(), Some(chosen_id.as_str()));

        // Cannot delete Finder or rebind it to another .app.
        assert_eq!(
            delete_app(&store, &finder.id).unwrap_err().code,
            ErrorCode::InvalidApp
        );
        assert_eq!(
            update_app(&store, &finder.id, &other, &[]).unwrap_err().code,
            ErrorCode::InvalidApp
        );

        // Editing Finder with 0 icons is allowed and falls back cleanly to system default icon.
        let cleared = update_app(&store, &finder.id, Path::new(FINDER_APP_PATH), &[]).unwrap();
        assert!(cleared.icons.is_empty());
        assert!(cleared.selected_icon_id.is_none());
    }
}
