use tauri::AppHandle;

use crate::error::AppError;
use crate::model::SnippetEntry;
use crate::storage::IconStore;

#[tauri::command]
pub fn list_snippets(app: AppHandle) -> Result<Vec<SnippetEntry>, AppError> {
    let store = IconStore::open_for_app(&app)?;
    list_snippets_in(&store)
}

#[tauri::command]
pub fn create_snippet(
    app: AppHandle,
    title: String,
    content: String,
    tag: Option<String>,
) -> Result<SnippetEntry, AppError> {
    let store = IconStore::open_for_app(&app)?;
    create_snippet_in(&store, &title, &content, tag.as_deref())
}

#[tauri::command]
pub fn update_snippet(
    app: AppHandle,
    id: String,
    title: String,
    content: String,
    tag: Option<String>,
) -> Result<SnippetEntry, AppError> {
    let store = IconStore::open_for_app(&app)?;
    update_snippet_in(&store, &id, &title, &content, tag.as_deref())
}

#[tauri::command]
pub fn delete_snippet(app: AppHandle, id: String) -> Result<(), AppError> {
    let store = IconStore::open_for_app(&app)?;
    delete_snippet_in(&store, &id)
}

pub(crate) fn list_snippets_in(store: &IconStore) -> Result<Vec<SnippetEntry>, AppError> {
    store.list_snippets()
}

pub(crate) fn create_snippet_in(
    store: &IconStore,
    title: &str,
    content: &str,
    tag: Option<&str>,
) -> Result<SnippetEntry, AppError> {
    store.create_snippet(title, content, tag)
}

pub(crate) fn update_snippet_in(
    store: &IconStore,
    id: &str,
    title: &str,
    content: &str,
    tag: Option<&str>,
) -> Result<SnippetEntry, AppError> {
    store.update_snippet(id, title, content, tag)
}

pub(crate) fn delete_snippet_in(store: &IconStore, id: &str) -> Result<(), AppError> {
    store.delete_snippet(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorCode;
    use crate::model::{MAX_SNIPPET_CONTENT_CHARS, MAX_SNIPPET_TITLE_CHARS, new_id};
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "icon-manager-snippets-{}-{}-{}",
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
    fn snippets_commands_crud_validate_and_preserve_corrupt_or_future_configs() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();

        assert!(list_snippets_in(&store).unwrap().is_empty());

        let created = create_snippet_in(
            &store,
            " 查看端口占用 ",
            "lsof -nP -iTCP:1420 | grep LISTEN",
            Some(" macOS "),
        )
        .unwrap();
        assert_eq!(created.title, "查看端口占用");
        assert_eq!(created.tag.as_deref(), Some("macOS"));

        let listed = list_snippets_in(&IconStore::open(&root.0).unwrap()).unwrap();
        assert_eq!(listed, vec![created.clone()]);

        let updated = update_snippet_in(
            &store,
            &created.id,
            "Cargo 离线测试",
            "cargo test --offline --lib",
            None,
        )
        .unwrap();
        assert_eq!(updated.id, created.id);
        assert_eq!(updated.title, "Cargo 离线测试");
        assert_eq!(updated.tag, None);

        assert_eq!(
            create_snippet_in(&store, &"x".repeat(MAX_SNIPPET_TITLE_CHARS + 1), "ok", None)
                .unwrap_err()
                .code,
            ErrorCode::ConfigInvalid
        );
        assert_eq!(
            create_snippet_in(
                &store,
                "过大内容",
                &"z".repeat(MAX_SNIPPET_CONTENT_CHARS + 1),
                None
            )
            .unwrap_err()
            .code,
            ErrorCode::ConfigInvalid
        );
        assert_eq!(
            create_snippet_in(&store, "控制字符\x07", "echo ok", None)
                .unwrap_err()
                .code,
            ErrorCode::ConfigInvalid
        );
        assert_eq!(
            update_snippet_in(&store, &new_id(), "未知", "echo hi", None)
                .unwrap_err()
                .code,
            ErrorCode::TargetNotFound
        );
        assert_eq!(
            delete_snippet_in(&store, &new_id()).unwrap_err().code,
            ErrorCode::TargetNotFound
        );

        delete_snippet_in(&store, &created.id).unwrap();
        assert!(list_snippets_in(&IconStore::open(&root.0).unwrap()).unwrap().is_empty());

        let config_path = root.0.join("config.json");
        let corrupt = b"{corrupt";
        fs::write(&config_path, corrupt).unwrap();
        assert_eq!(
            create_snippet_in(&store, "x", "y", None).unwrap_err().code,
            ErrorCode::ConfigInvalid
        );
        assert_eq!(fs::read(&config_path).unwrap(), corrupt);

        let future = br#"{"schemaVersion": 9, "apps": []}"#;
        fs::write(&config_path, future).unwrap();
        assert_eq!(
            create_snippet_in(&store, "x", "y", None).unwrap_err().code,
            ErrorCode::ConfigUnsupported
        );
        assert_eq!(fs::read(&config_path).unwrap(), future);
    }
}
