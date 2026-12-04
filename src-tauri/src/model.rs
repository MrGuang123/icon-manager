use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

pub const CURRENT_SCHEMA_VERSION: u32 = 1;
const MAX_LOCAL_DEV_SCHEMA_VERSION: u64 = 4;
pub const MAX_SNIPPET_TITLE_CHARS: usize = 60;
pub const MAX_SNIPPET_CONTENT_CHARS: usize = 8192;
pub const MAX_SNIPPET_TAG_CHARS: usize = 24;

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
    #[serde(default)]
    pub is_self: bool,
    pub icons: Vec<IconEntry>,
    pub selected_icon_id: Option<String>,
    pub last_applied_icon_id: Option<String>,
    pub last_applied_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_applied_app_version: Option<String>,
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DockRingStyle {
    Classic,
    Starfield,
    #[default]
    Astrolabe,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeyOrbitTheme {
    #[default]
    Gold,
    Jade,
    Frost,
    Crimson,
    Aurora,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeyOrbitFilterMode {
    #[default]
    All,
    ShortcutsAndFunction,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeyOrbitFontSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl KeyOrbitFontSize {
    pub fn scale(self) -> f64 {
        match self {
            Self::Small => 0.85,
            Self::Medium => 1.0,
            Self::Large => 1.2,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeyOrbitDuration {
    Short,
    #[default]
    Medium,
    Long,
}

impl KeyOrbitDuration {
    pub fn lifetime_ms(self) -> u64 {
        match self {
            Self::Short => 1500,
            Self::Medium => 2000,
            Self::Long => 3000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SnippetEntry {
    pub id: String,
    pub title: String,
    pub content: String,
    #[serde(default)]
    pub tag: Option<String>,
    pub created_at: String,
    pub updated_at: String,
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
    #[serde(default)]
    pub dock_ring_style: DockRingStyle,
    #[serde(default)]
    pub key_orbit_theme: KeyOrbitTheme,
    #[serde(default)]
    pub key_orbit_filter_mode: KeyOrbitFilterMode,
    #[serde(default)]
    pub key_orbit_excluded_bundle_ids: Vec<String>,
    #[serde(default)]
    pub key_orbit_font_size: KeyOrbitFontSize,
    #[serde(default)]
    pub key_orbit_duration: KeyOrbitDuration,
    #[serde(default)]
    pub key_orbit_combine_shortcuts: bool,
    #[serde(default)]
    pub key_orbit_combine_repeats: bool,
    #[serde(default = "default_fullscreen_overlay")]
    pub fullscreen_overlay: bool,
    #[serde(default)]
    pub snippets: Vec<SnippetEntry>,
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
        dock_ring_style: DockRingStyle::default(),
        key_orbit_theme: KeyOrbitTheme::default(),
        key_orbit_filter_mode: KeyOrbitFilterMode::default(),
        key_orbit_excluded_bundle_ids: Vec::new(),
        key_orbit_font_size: KeyOrbitFontSize::default(),
        key_orbit_duration: KeyOrbitDuration::default(),
        key_orbit_combine_shortcuts: false,
        key_orbit_combine_repeats: false,
        fullscreen_overlay: true,
        snippets: Vec::new(),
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
        None | Some(serde_json::Value::Null) => u64::from(CURRENT_SCHEMA_VERSION),
        Some(serde_json::Value::Number(number)) => number.as_u64().ok_or_else(|| {
            ConfigError::invalid("schemaVersion 不是有效的版本号，原始内容不会被覆盖。")
        })?,
        Some(_) => {
            return Err(ConfigError::invalid(
                "schemaVersion 必须是数字，原始内容不会被覆盖。",
            ));
        }
    };

    if version > MAX_LOCAL_DEV_SCHEMA_VERSION {
        return Err(ConfigError::UnsupportedVersion { version });
    }

    object.insert("schemaVersion".into(), CURRENT_SCHEMA_VERSION.into());
    object.remove("focusRingStyle");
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
    for (index, app) in config.apps.iter().enumerate() {
        if app.is_self && index != 0 {
            return Err(ConfigError::invalid("本应用记录只能位于列表第一位。"));
        }
        remember_id(&mut seen_ids, &app.id)?;
        validate_app(app, &mut seen_ids)?;
        if !app.app_path.is_empty() {
            if seen_paths.iter().any(|path: &String| path == &app.app_path) {
                return Err(ConfigError::invalid("配置里有重复的应用路径。"));
            }
            seen_paths.push(app.app_path.clone());
        }
    }
    for snippet in &config.snippets {
        remember_id(&mut seen_ids, &snippet.id)?;
        validate_snippet(snippet)?;
    }
    validate_excluded_bundle_ids(&config.key_orbit_excluded_bundle_ids)?;
    Ok(())
}

pub fn validate_excluded_bundle_ids(bundle_ids: &[String]) -> Result<(), ConfigError> {
    if bundle_ids.len() > 100 {
        return Err(ConfigError::invalid("排除应用列表最多支持 100 项。"));
    }
    for bundle_id in bundle_ids {
        let trimmed = bundle_id.trim();
        if trimmed.is_empty()
            || trimmed != bundle_id
            || bundle_id.contains('/')
            || bundle_id.contains('\0')
            || bundle_id.chars().any(char::is_control)
            || trimmed.chars().count() > 128
        {
            return Err(ConfigError::invalid("排除应用的 Bundle Identifier 无效。"));
        }
    }
    Ok(())
}

fn validate_app(app: &AppEntry, seen_ids: &mut Vec<String>) -> Result<(), ConfigError> {
    if app.name.trim().is_empty() {
        return Err(ConfigError::invalid("应用名称不能为空。"));
    }
    if !app.is_self || !app.app_path.is_empty() {
        validate_app_path(&app.app_path)?;
    }
    if let Some(bundle_id) = &app.bundle_id {
        if bundle_id.trim().is_empty() || bundle_id.contains('/') || bundle_id.contains('\0') {
            return Err(ConfigError::invalid("Bundle Identifier 无效。"));
        }
    }
    validate_optional_time(&app.last_applied_at, "lastAppliedAt")?;
    if let Some(version) = &app.last_applied_app_version {
        let trimmed = version.trim();
        if trimmed.is_empty()
            || version.chars().any(char::is_control)
            || trimmed.chars().count() > 128
        {
            return Err(ConfigError::invalid("lastAppliedAppVersion 无效。"));
        }
    }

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

fn validate_snippet(snippet: &SnippetEntry) -> Result<(), ConfigError> {
    let trimmed_title = snippet.title.trim();
    if trimmed_title.is_empty()
        || snippet.title.chars().any(char::is_control)
        || trimmed_title.chars().count() > MAX_SNIPPET_TITLE_CHARS
    {
        return Err(ConfigError::invalid(format!(
            "片段标题不能为空、包含控制字符或超过 {MAX_SNIPPET_TITLE_CHARS} 个字符。"
        )));
    }
    if snippet.content.trim().is_empty()
        || snippet.content.contains('\0')
        || snippet.content.chars().count() > MAX_SNIPPET_CONTENT_CHARS
    {
        return Err(ConfigError::invalid(format!(
            "片段内容不能为空、包含空字符或超过 {MAX_SNIPPET_CONTENT_CHARS} 个字符。"
        )));
    }
    if let Some(tag) = &snippet.tag {
        let trimmed_tag = tag.trim();
        if trimmed_tag.is_empty()
            || tag.chars().any(char::is_control)
            || trimmed_tag.chars().count() > MAX_SNIPPET_TAG_CHARS
        {
            return Err(ConfigError::invalid(format!(
                "片段标签不能为空白、包含控制字符或超过 {MAX_SNIPPET_TAG_CHARS} 个字符。"
            )));
        }
    }
    validate_time(&snippet.created_at, "createdAt")?;
    validate_time(&snippet.updated_at, "updatedAt")?;
    Ok(())
}

fn current_schema_version() -> u32 {
    CURRENT_SCHEMA_VERSION
}

fn default_fullscreen_overlay() -> bool {
    true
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
            is_self: false,
            icons,
            selected_icon_id: None,
            last_applied_icon_id: None,
            last_applied_at: None,
            last_applied_app_version: None,
        }
    }

    const APP_ID: &str = "11111111-1111-4111-8111-111111111111";
    const SELF_ID: &str = "00000000-0000-4000-8000-000000000000";
    const ICON_A: &str = "22222222-2222-4222-8222-222222222222";
    const ICON_B: &str = "33333333-3333-4333-8333-333333333333";

    const SNIPPET_A: &str = "55555555-5555-4555-8555-555555555555";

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
            dock_ring_style: DockRingStyle::default(),
            key_orbit_theme: KeyOrbitTheme::default(),
            key_orbit_filter_mode: KeyOrbitFilterMode::default(),
            key_orbit_excluded_bundle_ids: Vec::new(),
            key_orbit_font_size: KeyOrbitFontSize::default(),
            key_orbit_duration: KeyOrbitDuration::default(),
            key_orbit_combine_shortcuts: false,
            key_orbit_combine_repeats: false,
            fullscreen_overlay: true,
            snippets: Vec::new(),
        }
    }

    fn snippet(id: &str) -> SnippetEntry {
        SnippetEntry {
            id: id.to_string(),
            title: "查看端口占用".to_string(),
            content: "lsof -i :3000\necho done".to_string(),
            tag: Some("macOS".to_string()),
            created_at: "2026-11-27T08:00:00Z".to_string(),
            updated_at: "2026-11-27T08:00:00Z".to_string(),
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
        assert!(parsed.fullscreen_overlay);
        assert!(parsed.snippets.is_empty());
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
        for version in [
            "",
            "\"schemaVersion\": 1,",
            "\"schemaVersion\": 0,",
            "\"schemaVersion\": 2,",
            "\"schemaVersion\": 3,",
            "\"schemaVersion\": 4,",
        ] {
            let input = legacy.replacen('{', &format!("{{{version}"), 1);
            let migrated = parse_config(&input).expect("old configuration should migrate");
            assert_eq!(migrated.schema_version, CURRENT_SCHEMA_VERSION);
            assert_eq!(migrated.dock_position, None);
            assert_eq!(migrated.dock_display_mode, DockDisplayMode::Dock);
            assert_eq!(migrated.dock_ring_style, DockRingStyle::Astrolabe);
            assert!(migrated.fullscreen_overlay);
            assert!(migrated.snippets.is_empty());
            assert!(!migrated.apps[0].is_self);
            assert_eq!(migrated.apps[0].id, APP_ID);
            assert_eq!(migrated.apps[0].icons[0].id, ICON_A);
        }

        for future in [
            r#"{"schemaVersion": 5, "apps": []}"#,
            r#"{"schemaVersion": 9, "apps": []}"#,
        ] {
            let error = parse_config(future).expect_err("future schema should be rejected");
            assert!(matches!(error, ConfigError::UnsupportedVersion { .. }));
            assert!(!error.message().contains("apps: []"));
        }

        let unknown_ring_style = r#"{"schemaVersion": 1, "dockRingStyle": "nebula", "apps": []}"#;
        assert!(matches!(
            parse_config(unknown_ring_style),
            Err(ConfigError::Invalid(_))
        ));

        let legacy_focus_style = r#"{"schemaVersion": 1, "focusRingStyle": "ember", "apps": []}"#;
        assert!(parse_config(legacy_focus_style).is_ok());
    }

    #[test]
    fn validates_self_entry_position_and_paths() {
        let mut self_entry = app(SELF_ID, "", Vec::new());
        self_entry.name = "Icon Manager".to_string();
        self_entry.bundle_id = Some(crate::catalog::SELF_BUNDLE_ID.to_string());
        self_entry.is_self = true;

        let normal = app(APP_ID, "/Applications/kitty.app", Vec::new());

        let valid_dev = IconConfig {
            schema_version: CURRENT_SCHEMA_VERSION,
            apps: vec![self_entry.clone(), normal.clone()],
            dock_position: None,
            dock_display_mode: DockDisplayMode::Dock,
            dock_ring_style: DockRingStyle::Astrolabe,
            key_orbit_theme: KeyOrbitTheme::default(),
            key_orbit_filter_mode: KeyOrbitFilterMode::default(),
            key_orbit_excluded_bundle_ids: Vec::new(),
            key_orbit_font_size: KeyOrbitFontSize::default(),
            key_orbit_duration: KeyOrbitDuration::default(),
            key_orbit_combine_shortcuts: false,
            key_orbit_combine_repeats: false,
            fullscreen_overlay: true,
            snippets: Vec::new(),
        };
        validate_config(&valid_dev).expect("self entry at index 0 with empty dev path is valid");

        let mut valid_bundled = valid_dev.clone();
        valid_bundled.apps[0].app_path = "/Applications/Icon Manager.app".to_string();
        validate_config(&valid_bundled)
            .expect("self entry at index 0 with valid .app path is valid");

        let mut invalid_self_path = valid_dev.clone();
        invalid_self_path.apps[0].app_path = "relative.app".to_string();
        assert!(validate_config(&invalid_self_path).is_err());

        let not_first = IconConfig {
            schema_version: CURRENT_SCHEMA_VERSION,
            apps: vec![normal.clone(), self_entry.clone()],
            dock_position: None,
            dock_display_mode: DockDisplayMode::Dock,
            dock_ring_style: DockRingStyle::Astrolabe,
            key_orbit_theme: KeyOrbitTheme::default(),
            key_orbit_filter_mode: KeyOrbitFilterMode::default(),
            key_orbit_excluded_bundle_ids: Vec::new(),
            key_orbit_font_size: KeyOrbitFontSize::default(),
            key_orbit_duration: KeyOrbitDuration::default(),
            key_orbit_combine_shortcuts: false,
            key_orbit_combine_repeats: false,
            fullscreen_overlay: true,
            snippets: Vec::new(),
        };
        assert!(validate_config(&not_first).is_err());

        let duplicate_self = IconConfig {
            schema_version: CURRENT_SCHEMA_VERSION,
            apps: vec![self_entry.clone(), self_entry],
            dock_position: None,
            dock_display_mode: DockDisplayMode::Dock,
            dock_ring_style: DockRingStyle::Astrolabe,
            key_orbit_theme: KeyOrbitTheme::default(),
            key_orbit_filter_mode: KeyOrbitFilterMode::default(),
            key_orbit_excluded_bundle_ids: Vec::new(),
            key_orbit_font_size: KeyOrbitFontSize::default(),
            key_orbit_duration: KeyOrbitDuration::default(),
            key_orbit_combine_shortcuts: false,
            key_orbit_combine_repeats: false,
            fullscreen_overlay: true,
            snippets: Vec::new(),
        };
        assert!(validate_config(&duplicate_self).is_err());

        let mut empty_normal = normal;
        empty_normal.app_path = String::new();
        let invalid_normal = IconConfig {
            schema_version: CURRENT_SCHEMA_VERSION,
            apps: vec![empty_normal],
            dock_position: None,
            dock_display_mode: DockDisplayMode::Dock,
            dock_ring_style: DockRingStyle::Astrolabe,
            key_orbit_theme: KeyOrbitTheme::default(),
            key_orbit_filter_mode: KeyOrbitFilterMode::default(),
            key_orbit_excluded_bundle_ids: Vec::new(),
            key_orbit_font_size: KeyOrbitFontSize::default(),
            key_orbit_duration: KeyOrbitDuration::default(),
            key_orbit_combine_shortcuts: false,
            key_orbit_combine_repeats: false,
            fullscreen_overlay: true,
            snippets: Vec::new(),
        };
        assert!(validate_config(&invalid_normal).is_err());
    }

    #[test]
    fn validates_snippets_fields_and_duplicate_ids() {
        let mut config = sample();
        config.snippets = vec![
            snippet(SNIPPET_A),
            SnippetEntry {
                id: "66666666-6666-4666-8666-666666666666".to_string(),
                title: "无标签片段".to_string(),
                content: "cargo test".to_string(),
                tag: None,
                created_at: "2026-11-27T08:00:00Z".to_string(),
                updated_at: "2026-11-27T08:01:00Z".to_string(),
            },
        ];
        validate_config(&config).expect("valid snippets should pass");

        let mut bad = config.clone();
        bad.snippets[0].id = "not-a-uuid".to_string();
        assert!(validate_config(&bad).is_err());

        bad = config.clone();
        bad.snippets[0].id = APP_ID.to_string();
        assert!(validate_config(&bad).is_err());

        bad = config.clone();
        bad.snippets[1].id = SNIPPET_A.to_string();
        assert!(validate_config(&bad).is_err());

        bad = config.clone();
        bad.snippets[0].title = "   ".to_string();
        assert!(validate_config(&bad).is_err());

        bad = config.clone();
        bad.snippets[0].title = "a".repeat(MAX_SNIPPET_TITLE_CHARS + 1);
        assert!(validate_config(&bad).is_err());

        bad = config.clone();
        bad.snippets[0].title = "bad\ntitle".to_string();
        assert!(validate_config(&bad).is_err());

        bad = config.clone();
        bad.snippets[0].content = " \n\t ".to_string();
        assert!(validate_config(&bad).is_err());

        bad = config.clone();
        bad.snippets[0].content = "a".repeat(MAX_SNIPPET_CONTENT_CHARS + 1);
        assert!(validate_config(&bad).is_err());

        bad = config.clone();
        bad.snippets[0].content = "ab\0cd".to_string();
        assert!(validate_config(&bad).is_err());

        bad = config.clone();
        bad.snippets[0].tag = Some("   ".to_string());
        assert!(validate_config(&bad).is_err());

        bad = config.clone();
        bad.snippets[0].tag = Some("x".repeat(MAX_SNIPPET_TAG_CHARS + 1));
        assert!(validate_config(&bad).is_err());

        bad = config;
        bad.snippets[0].updated_at = "not-rfc3339".to_string();
        assert!(validate_config(&bad).is_err());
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
