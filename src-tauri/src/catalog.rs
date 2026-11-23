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
use crate::icon::{apply_validated_icon, clear_custom_icon, preview_png_bytes, system_icon_png};
use crate::model::{AppEntry, IconEntry, new_id};
use crate::selection::{base64_encode, inspect_app_path};
use crate::storage::{IconStore, StoreError};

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

fn open_store<R: Runtime>(app: &AppHandle<R>) -> Result<IconStore, StoreError> {
    IconStore::open_for_app(app)
}

#[tauri::command]
pub fn list_managed_apps(app: AppHandle) -> Result<Vec<AppEntry>, StoreError> {
    list_apps(&open_store(&app)?)
}

#[tauri::command]
pub fn describe_managed_app(path: String) -> Result<AppMetadata, StoreError> {
    describe_app(Path::new(&path))
}

#[tauri::command]
pub fn create_managed_app(
    app: AppHandle,
    app_path: String,
    icons: Vec<IconDraft>,
) -> Result<AppEntry, StoreError> {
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
) -> Result<Vec<BuiltinIconPreview>, StoreError> {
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
) -> Result<AppEntry, StoreError> {
    update_app(&open_store(&app)?, &id, Path::new(&app_path), &icons)
}

#[tauri::command]
pub fn delete_managed_app(app: AppHandle, id: String) -> Result<(), StoreError> {
    delete_app(&open_store(&app)?, &id)
}

#[tauri::command]
pub fn select_managed_icon(
    app: AppHandle,
    app_id: String,
    icon_id: String,
) -> Result<AppEntry, StoreError> {
    select_icon(&open_store(&app)?, &app_id, &icon_id)
}

#[tauri::command]
pub fn add_managed_icon(
    app: AppHandle,
    app_id: String,
    source_path: String,
    name: String,
) -> Result<AppEntry, StoreError> {
    add_icon(&open_store(&app)?, &app_id, Path::new(&source_path), &name)
}

#[tauri::command]
pub fn apply_managed_icon(
    app: AppHandle,
    app_id: String,
) -> Result<crate::icon::IconApplyResult, StoreError> {
    apply_selected_icon(&open_store(&app)?, &app_id)
}

#[tauri::command]
pub fn apply_all_managed_icons(app: AppHandle) -> Result<BatchApplyResult, StoreError> {
    let store = open_store(&app)?;
    let emitter = app.clone();
    apply_all_selected_icons(&store, |progress| {
        use tauri::Emitter;
        let _ = emitter.emit("batch-apply-progress", &progress);
    })
}

#[tauri::command]
pub fn restore_managed_icon(
    app: AppHandle,
    app_id: String,
) -> Result<crate::icon::IconApplyResult, StoreError> {
    restore_default_icon(&open_store(&app)?, &app_id)
}

#[tauri::command]
pub fn managed_icon_preview(app: AppHandle, icon_id: String) -> Result<IconPreview, StoreError> {
    preview_icon(&open_store(&app)?, &icon_id)
}

#[tauri::command]
pub fn managed_app_system_icon(app: AppHandle, app_id: String) -> Result<String, StoreError> {
    app_system_icon(&open_store(&app)?, &app_id)
}

fn app_system_icon(store: &IconStore, app_id: &str) -> Result<String, StoreError> {
    let config = store.load()?;
    let app = config
        .apps
        .iter()
        .find(|app| app.id == app_id)
        .ok_or_else(|| StoreError::new("TARGET_NOT_FOUND", "找不到该应用。"))?;
    let png = system_icon_png(&app.app_path)
        .map_err(|error| StoreError::new(&error.code, error.message))?;
    Ok(format!("data:image/png;base64,{}", base64_encode(&png)))
}

pub fn list_apps(store: &IconStore) -> Result<Vec<AppEntry>, StoreError> {
    Ok(store.load()?.apps)
}

#[tauri::command]
pub fn reorder_managed_apps(
    app: AppHandle,
    app_ids: Vec<String>,
) -> Result<Vec<AppEntry>, StoreError> {
    reorder_apps(&open_store(&app)?, &app_ids)
}

fn reorder_apps(store: &IconStore, app_ids: &[String]) -> Result<Vec<AppEntry>, StoreError> {
    let mut config = store.load()?;
    let invalid_order =
        || StoreError::new("ORDER_CHANGED", "应用列表已变化，已保留原顺序。请重试。");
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

pub fn describe_app(path: &Path) -> Result<AppMetadata, StoreError> {
    let inspected = inspect_app_path(path)?;
    let plist_path = PathBuf::from(&inspected.path)
        .join("Contents")
        .join("Info.plist");
    let (plist_name, bundle_id) = read_bundle_metadata(&plist_path);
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
) -> Result<AppEntry, StoreError> {
    create_app_with_builtins(store, app_path, icons, None)
}

pub fn create_app_with_builtins(
    store: &IconStore,
    app_path: &Path,
    icons: &[IconDraft],
    builtin_root: Option<&Path>,
) -> Result<AppEntry, StoreError> {
    if icons.iter().any(|icon| icon.existing_id.is_some()) {
        return Err(StoreError::new(
            "INVALID_IMAGE",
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
        icons: imported,
        selected_icon_id,
        last_applied_icon_id: None,
        last_applied_at: None,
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
) -> Result<AppEntry, StoreError> {
    if icons.is_empty() {
        return Err(StoreError::new("INVALID_IMAGE", "请至少保留一张图标。"));
    }
    let metadata = describe_app(app_path)?;
    let mut config = store.load()?;
    if config
        .apps
        .iter()
        .any(|app| app.id != id && app.app_path == metadata.path)
    {
        return Err(duplicate_app());
    }
    let Some(index) = config.apps.iter().position(|app| app.id == id) else {
        return Err(StoreError::new("TARGET_NOT_FOUND", "找不到要编辑的应用。"));
    };

    let previous = config.apps[index].clone();
    let mut next_icons = Vec::new();
    let mut imported_names = Vec::new();
    let mut seen_existing = Vec::new();
    for draft in icons {
        if let Some(existing_id) = &draft.existing_id {
            if seen_existing.iter().any(|id: &String| id == existing_id) {
                rollback_imported(store, &imported_names);
                return Err(StoreError::new("INVALID_IMAGE", "同一张图标不能重复保存。"));
            }
            seen_existing.push(existing_id.clone());
            let Some(existing) = previous.icons.iter().find(|icon| icon.id == *existing_id) else {
                rollback_imported(store, &imported_names);
                return Err(StoreError::new("TARGET_NOT_FOUND", "找不到要保留的图标。"));
            };
            let mut kept = existing.clone();
            kept.name = normalized_name(&draft.name, &existing.name);
            next_icons.push(kept);
        } else {
            let Some(source) = draft.source_path.as_deref() else {
                rollback_imported(store, &imported_names);
                return Err(StoreError::new("INVALID_IMAGE", "新图标缺少文件。"));
            };
            match store.import_png(Path::new(source), Some(&draft.name)) {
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
        .or_else(|| next_icons.first().map(|icon| icon.id.clone()));
    let last_applied_icon_id = previous
        .last_applied_icon_id
        .clone()
        .filter(|applied| next_icons.iter().any(|icon| icon.id == *applied));
    let last_applied_at = if last_applied_icon_id.is_some() {
        previous.last_applied_at.clone()
    } else {
        None
    };

    config.apps[index] = AppEntry {
        id: previous.id,
        name: metadata.name,
        bundle_id: metadata.bundle_id,
        app_path: metadata.path,
        icons: next_icons,
        selected_icon_id,
        last_applied_icon_id,
        last_applied_at,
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

pub fn delete_app(store: &IconStore, id: &str) -> Result<(), StoreError> {
    let mut config = store.load()?;
    let Some(index) = config.apps.iter().position(|app| app.id == id) else {
        return Err(StoreError::new("TARGET_NOT_FOUND", "找不到要删除的应用。"));
    };
    let removed = config.apps.remove(index);
    store.save(&config)?;
    for icon in removed.icons {
        let _ = store.delete_icon(&icon.stored_file_name);
    }
    Ok(())
}

pub fn select_icon(store: &IconStore, app_id: &str, icon_id: &str) -> Result<AppEntry, StoreError> {
    let mut config = store.load()?;
    let Some(app) = config.apps.iter_mut().find(|app| app.id == app_id) else {
        return Err(StoreError::new("TARGET_NOT_FOUND", "找不到这个应用。"));
    };
    if !app.icons.iter().any(|icon| icon.id == icon_id) {
        return Err(StoreError::new("TARGET_NOT_FOUND", "找不到要选中的图标。"));
    }
    app.selected_icon_id = Some(icon_id.to_string());
    let saved = app.clone();
    store.save(&config)?;
    Ok(saved)
}

pub fn add_icon(
    store: &IconStore,
    app_id: &str,
    source: &Path,
    name: &str,
) -> Result<AppEntry, StoreError> {
    let imported = store.import_png(source, Some(name))?;
    let mut config = match store.load() {
        Ok(config) => config,
        Err(error) => {
            let _ = store.delete_icon(&imported.stored_file_name);
            return Err(error);
        }
    };
    let Some(app) = config.apps.iter_mut().find(|app| app.id == app_id) else {
        let _ = store.delete_icon(&imported.stored_file_name);
        return Err(StoreError::new(
            "TARGET_NOT_FOUND",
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

pub fn apply_selected_icon(
    store: &IconStore,
    app_id: &str,
) -> Result<crate::icon::IconApplyResult, StoreError> {
    let mut config = store.load()?;
    let Some(index) = config.apps.iter().position(|app| app.id == app_id) else {
        return Err(StoreError::new(
            "TARGET_NOT_FOUND",
            "找不到要应用图标的应用。",
        ));
    };
    let app = config.apps[index].clone();
    let Some(selected_id) = app.selected_icon_id.clone() else {
        return Err(StoreError::new("INVALID_IMAGE", "请先选中一张图标。"));
    };
    let Some(icon) = app.icons.iter().find(|icon| icon.id == selected_id) else {
        return Err(StoreError::new(
            "INVALID_IMAGE",
            "选中的图标已经不在这个应用中。",
        ));
    };
    let bytes = std::fs::read(store.icon_file(&icon.stored_file_name)?)?;
    let result = apply_validated_icon(&app.app_path, bytes)
        .map_err(|error| StoreError::new(&error.code, error.message))?;
    config.apps[index].last_applied_icon_id = Some(selected_id);
    config.apps[index].last_applied_at = Some(now_rfc3339()?);
    store.save(&config)?;
    Ok(result)
}

pub fn restore_default_icon(
    store: &IconStore,
    app_id: &str,
) -> Result<crate::icon::IconApplyResult, StoreError> {
    let mut config = store.load()?;
    let Some(index) = config.apps.iter().position(|app| app.id == app_id) else {
        return Err(StoreError::new(
            "TARGET_NOT_FOUND",
            "找不到要恢复图标的应用。",
        ));
    };
    let saved_icons = config.apps[index].icons.clone();
    let app_path = config.apps[index].app_path.clone();
    let result = clear_custom_icon(&app_path)
        .map_err(|error| StoreError::new(&error.code, error.message))?;
    config.apps[index].last_applied_icon_id = None;
    config.apps[index].last_applied_at = None;
    store.save(&config)?;
    if config.apps[index].icons != saved_icons {
        return Err(StoreError::new(
            "UNKNOWN_ERROR",
            "恢复后的图标库发生了意外变化。",
        ));
    }
    Ok(result)
}

static BATCH_APPLY_LOCK: Mutex<()> = Mutex::new(());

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

pub fn apply_all_selected_icons<F>(
    store: &IconStore,
    mut on_progress: F,
) -> Result<BatchApplyResult, StoreError>
where
    F: FnMut(BatchProgress),
{
    let _batch_guard = match BATCH_APPLY_LOCK.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::WouldBlock) => {
            return Err(StoreError::new("BUSY", "批量应用正在进行。"));
        }
        Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
    };
    let apps = store.load()?.apps;
    let total = apps.len();
    let mut items = Vec::with_capacity(total);
    for (index, app) in apps.iter().enumerate() {
        let item = if app.selected_icon_id.is_none() {
            BatchItemResult {
                app_id: app.id.clone(),
                app_name: app.name.clone(),
                status: "skipped".to_string(),
                code: "SKIPPED".to_string(),
                message: "没有选中图标，已跳过。".to_string(),
            }
        } else {
            match apply_selected_icon(store, &app.id) {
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
                    code: error.code,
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

fn now_rfc3339() -> Result<String, StoreError> {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .map_err(|_| StoreError::new("UNKNOWN_ERROR", "无法记录应用时间。"))
}

pub fn preview_icon(store: &IconStore, icon_id: &str) -> Result<IconPreview, StoreError> {
    let config = store.load()?;
    let Some(icon) = config
        .apps
        .iter()
        .flat_map(|app| app.icons.iter())
        .find(|icon| icon.id == icon_id)
    else {
        return Err(StoreError::new("TARGET_NOT_FOUND", "找不到要预览的图标。"));
    };
    let bytes = std::fs::read(store.icon_file(&icon.stored_file_name)?)?;
    let preview = preview_png_bytes(&bytes)
        .map_err(|error| StoreError::new(error.code.as_str(), error.message))?;
    Ok(IconPreview {
        icon_id: icon.id.clone(),
        name: icon.name.clone(),
        preview_data_url: format!("data:image/png;base64,{}", base64_encode(&preview)),
    })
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
) -> Result<Vec<BuiltinIconPreview>, StoreError> {
    let mut previews = Vec::new();
    for file in matching_icons(root, bundle_id)? {
        let bytes = std::fs::read(&file.path)?;
        let preview = preview_png_bytes(&bytes)
            .map_err(|error| StoreError::new(error.code.as_str(), error.message))?;
        previews.push(BuiltinIconPreview {
            name: file.name,
            format: file.format.to_string(),
            preview_data_url: format!("data:image/png;base64,{}", base64_encode(&preview)),
        });
    }
    Ok(previews)
}

fn append_builtin_icons(
    store: &IconStore,
    root: &Path,
    bundle_id: &str,
    imported: &mut Vec<IconEntry>,
) -> Result<(), StoreError> {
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

fn import_drafts(store: &IconStore, icons: &[IconDraft]) -> Result<Vec<IconEntry>, StoreError> {
    let mut imported = Vec::new();
    for draft in icons {
        let Some(source) = draft.source_path.as_deref() else {
            let imported_names = imported
                .iter()
                .map(|icon: &IconEntry| icon.stored_file_name.clone())
                .collect::<Vec<_>>();
            rollback_imported(store, &imported_names);
            return Err(StoreError::new("INVALID_IMAGE", "新图标缺少文件。"));
        };
        match store.import_png(Path::new(source), Some(&draft.name)) {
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

fn duplicate_app() -> StoreError {
    StoreError::new("DUPLICATE_APP", "这个应用路径已经在列表中。")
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
        assert_eq!(duplicate.code, "DUPLICATE_APP");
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
        assert_ne!(missing.code, "OK");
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
        assert_eq!(unknown.code, "TARGET_NOT_FOUND");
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
        assert_eq!(missing.code, "TARGET_NOT_FOUND");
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
            "TARGET_NOT_FOUND"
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
        let icns = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources/builtin-icons/kitty/kitty-light13.icns");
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
}
