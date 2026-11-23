use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

pub const CURRENT_SCHEMA_VERSION: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    Invalid(String),
    UnsupportedVersion { version: u64 },
}

impl ConfigError {
    fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }

    pub fn message(&self) -> String {
        match self {
            Self::Invalid(message) => message.clone(),
            Self::UnsupportedVersion { version } => {
                format!("配置版本 {version} 不受支持，原始配置已保留。")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IconEntry {
    pub id: String,
    pub name: String,
    pub stored_file_name: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub bundle_id: Option<String>,
    pub app_path: String,
    pub icons: Vec<IconEntry>,
    pub selected_icon_id: Option<String>,
    pub last_applied_icon_id: Option<String>,
    pub last_applied_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockPosition {
    pub center_x: i32,
    pub bottom_y: i32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DockDisplayMode {
    #[default]
    Dock,
    Ball,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IconConfig {
    #[serde(default = "current_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub apps: Vec<AppEntry>,
    #[serde(default)]
    pub dock_position: Option<DockPosition>,
    #[serde(default)]
    pub dock_display_mode: DockDisplayMode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationResult {
    pub success: bool,
    pub code: String,
    pub message: String,
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn empty_config() -> IconConfig {
    IconConfig {
        schema_version: CURRENT_SCHEMA_VERSION,
        apps: Vec::new(),
        dock_position: None,
        dock_display_mode: DockDisplayMode::default(),
    }
}

pub fn parse_config(text: &str) -> Result<IconConfig, ConfigError> {
    let mut value: serde_json::Value = serde_json::from_str(text)
        .map_err(|_| ConfigError::invalid("配置不是有效的 JSON，原始内容不会被覆盖。"))?;
    let Some(object) = value.as_object_mut() else {
        return Err(ConfigError::invalid(
            "配置必须是一个 JSON 对象，原始内容不会被覆盖。",
        ));
    };

    let version = match object.get("schemaVersion") {
        None | Some(serde_json::Value::Null) => 1,
        Some(serde_json::Value::Number(number)) => number.as_u64().ok_or_else(|| {
            ConfigError::invalid("schemaVersion 不是有效的版本号，原始内容不会被覆盖。")
        })?,
        Some(_) => {
            return Err(ConfigError::invalid(
                "schemaVersion 必须是数字，原始内容不会被覆盖。",
            ));
        }
    };

    if version > u64::from(CURRENT_SCHEMA_VERSION) {
        return Err(ConfigError::UnsupportedVersion { version });
    }

    object.insert("schemaVersion".into(), CURRENT_SCHEMA_VERSION.into());
    let config: IconConfig = serde_json::from_value(value)
        .map_err(|_| ConfigError::invalid("配置字段不符合当前结构，原始内容不会被覆盖。"))?;
    validate_config(&config)?;
    Ok(config)
}

pub fn validate_config(config: &IconConfig) -> Result<(), ConfigError> {
    if config.schema_version != CURRENT_SCHEMA_VERSION {
        return Err(ConfigError::UnsupportedVersion {
            version: u64::from(config.schema_version),
        });
    }

    let mut seen_ids = Vec::new();
    let mut seen_paths = Vec::new();
    for app in &config.apps {
        remember_id(&mut seen_ids, &app.id)?;
        validate_app(app, &mut seen_ids)?;
        if seen_paths.iter().any(|path: &String| path == &app.app_path) {
            return Err(ConfigError::invalid("配置里有重复的应用路径。"));
        }
        seen_paths.push(app.app_path.clone());
    }
    Ok(())
}

fn validate_app(app: &AppEntry, seen_ids: &mut Vec<String>) -> Result<(), ConfigError> {
    if app.name.trim().is_empty() {
        return Err(ConfigError::invalid("应用名称不能为空。"));
    }
    validate_app_path(&app.app_path)?;
    if let Some(bundle_id) = &app.bundle_id {
        if bundle_id.trim().is_empty() || bundle_id.contains('/') || bundle_id.contains('\0') {
            return Err(ConfigError::invalid("Bundle Identifier 无效。"));
        }
    }
    validate_optional_time(&app.last_applied_at, "lastAppliedAt")?;

    for icon in &app.icons {
        remember_id(seen_ids, &icon.id)?;
        if icon.name.trim().is_empty() {
            return Err(ConfigError::invalid("图标名称不能为空。"));
        }
        if !is_safe_icon_file_name(&icon.stored_file_name) {
            return Err(ConfigError::invalid("图标文件名不安全。"));
        }
        validate_time(&icon.created_at, "createdAt")?;
    }

    if let Some(selected_id) = &app.selected_icon_id {
        if !app.icons.iter().any(|icon| icon.id == *selected_id) {
            return Err(ConfigError::invalid("selectedIconId 没有对应的图标。"));
        }
    }
    if let Some(applied_id) = &app.last_applied_icon_id {
        if !app.icons.iter().any(|icon| icon.id == *applied_id) {
            return Err(ConfigError::invalid("lastAppliedIconId 没有对应的图标。"));
        }
    }
    Ok(())
}

fn remember_id(seen_ids: &mut Vec<String>, id: &str) -> Result<(), ConfigError> {
    if !is_uuid(id) {
        return Err(ConfigError::invalid("记录 ID 必须是 UUID。"));
    }
    if seen_ids.iter().any(|existing| existing == id) {
        return Err(ConfigError::invalid("配置里有重复的 ID。"));
    }
    seen_ids.push(id.to_string());
    Ok(())
}

fn validate_app_path(path: &str) -> Result<(), ConfigError> {
    let file_name = path.rsplit(['/', '\\']).next().unwrap_or("");
    if path.is_empty()
        || path.contains('\0')
        || !path.starts_with('/')
        || path.split('/').any(|part| part == "..")
        || !is_app_file_name(file_name)
    {
        return Err(ConfigError::invalid("应用路径必须是绝对路径下的 .app。"));
    }
    Ok(())
}

fn is_app_file_name(file_name: &str) -> bool {
    let suffix_start = file_name.len().saturating_sub(4);
    file_name.len() > 4
        && file_name.is_char_boundary(suffix_start)
        && file_name[suffix_start..].eq_ignore_ascii_case(".app")
}

fn is_safe_icon_file_name(name: &str) -> bool {
    let Some((stem, extension)) = name.rsplit_once('.') else {
        return false;
    };
    if !(extension.eq_ignore_ascii_case("png") || extension.eq_ignore_ascii_case("icns"))
        || stem.is_empty()
        || stem.starts_with('.')
    {
        return false;
    }
    !name.contains("..")
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
        })
}

fn validate_optional_time(value: &Option<String>, field: &str) -> Result<(), ConfigError> {
    if let Some(value) = value {
        validate_time(value, field)?;
    }
    Ok(())
}

fn validate_time(value: &str, field: &str) -> Result<(), ConfigError> {
    OffsetDateTime::parse(value, &Rfc3339)
        .map(|_| ())
        .map_err(|_| ConfigError::invalid(format!("{field} 不是有效的时间。")))
}

fn is_uuid(value: &str) -> bool {
    uuid::Uuid::parse_str(value).is_ok()
}

fn current_schema_version() -> u32 {
    CURRENT_SCHEMA_VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icon(id: &str, file_name: &str) -> IconEntry {
        IconEntry {
            id: id.to_string(),
            name: "Kitty".to_string(),
            stored_file_name: file_name.to_string(),
            created_at: "2026-11-11T08:00:00Z".to_string(),
        }
    }

    fn app(id: &str, path: &str, icons: Vec<IconEntry>) -> AppEntry {
        AppEntry {
            id: id.to_string(),
            name: "kitty".to_string(),
            bundle_id: Some("net.kovidgoyal.kitty".to_string()),
            app_path: path.to_string(),
            icons,
            selected_icon_id: None,
            last_applied_icon_id: None,
            last_applied_at: None,
        }
    }

    const APP_ID: &str = "11111111-1111-4111-8111-111111111111";
    const ICON_A: &str = "22222222-2222-4222-8222-222222222222";
    const ICON_B: &str = "33333333-3333-4333-8333-333333333333";

    fn sample() -> IconConfig {
        let mut entry = app(
            APP_ID,
            "/Applications/kitty.app",
            vec![icon(ICON_A, "kitty-a.png"), icon(ICON_B, "kitty-b.png")],
        );
        entry.selected_icon_id = Some(ICON_A.to_string());
        entry.last_applied_icon_id = Some(ICON_B.to_string());
        entry.last_applied_at = Some("2026-11-11T09:00:00Z".to_string());
        IconConfig {
            schema_version: CURRENT_SCHEMA_VERSION,
            apps: vec![entry],
            dock_position: None,
            dock_display_mode: DockDisplayMode::default(),
        }
    }

    #[test]
    fn accepts_distinct_selected_and_last_applied_icons() {
        let config = sample();
        validate_config(&config).expect("selected and last applied may differ");
        let text = serde_json::to_string(&config).unwrap();
        let parsed = parse_config(&text).expect("sample config should parse");
        assert_eq!(parsed.apps[0].selected_icon_id.as_deref(), Some(ICON_A));
        assert_eq!(parsed.apps[0].last_applied_icon_id.as_deref(), Some(ICON_B));
    }

    #[test]
    fn migrates_missing_schema_and_rejects_future_schema_without_emptying() {
        let legacy = r#"{
            "apps": [{
                "id": "11111111-1111-4111-8111-111111111111",
                "name": "kitty",
                "bundleId": "net.kovidgoyal.kitty",
                "appPath": "/Applications/kitty.app",
                "icons": [{
                    "id": "22222222-2222-4222-8222-222222222222",
                    "name": "Kitty",
                    "storedFileName": "kitty-a.png",
                    "createdAt": "2026-11-11T08:00:00Z"
                }],
                "selectedIconId": null,
                "lastAppliedIconId": null,
                "lastAppliedAt": null
            }]
        }"#;
        for version in ["", "\"schemaVersion\": 1,", "\"schemaVersion\": 0,"] {
            let input = legacy.replacen('{', &format!("{{{version}"), 1);
            let migrated = parse_config(&input).expect("old configuration should migrate");
            assert_eq!(migrated.schema_version, CURRENT_SCHEMA_VERSION);
            assert_eq!(migrated.dock_position, None);
            assert_eq!(migrated.apps[0].id, APP_ID);
            assert_eq!(migrated.apps[0].icons[0].id, ICON_A);
        }

        let future = r#"{"schemaVersion": 9, "apps": []}"#;
        let error = parse_config(future).expect_err("future schema should be rejected");
        assert!(matches!(
            error,
            ConfigError::UnsupportedVersion { version: 9 }
        ));
        assert!(!error.message().contains("apps: []"));
    }

    #[test]
    fn rejects_invalid_references_paths_and_file_names() {
        let mut config = sample();
        config.apps[0].selected_icon_id = Some("44444444-4444-4444-8444-444444444444".to_string());
        assert!(validate_config(&config).is_err());

        config = sample();
        config.apps[0].last_applied_icon_id = Some(ICON_A.to_string());
        config.apps[0].icons[1].id = ICON_A.to_string();
        assert!(validate_config(&config).is_err());

        config = sample();
        config.apps[0].app_path = "kitty.app".to_string();
        assert!(validate_config(&config).is_err());

        config = sample();
        config.apps[0].icons[0].stored_file_name = "../secret.png".to_string();
        assert!(validate_config(&config).is_err());

        config = sample();
        config.apps.push(config.apps[0].clone());
        assert!(validate_config(&config).is_err());
    }

    #[test]
    fn generated_ids_are_unique_uuids() {
        let first = new_id();
        let second = new_id();
        assert_ne!(first, second);
        assert!(is_uuid(&first));
    }

    #[test]
    fn broken_json_does_not_become_an_empty_config() {
        let error = parse_config("{").expect_err("broken json should fail");
        assert!(error.message().contains("不会被覆盖"));
        assert_eq!(empty_config().apps.len(), 0);
    }
}
