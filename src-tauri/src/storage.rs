use std::fs::{self, File, Metadata, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager, Runtime};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::catalog::{LEGACY_SELF_BUNDLE_ID, SELF_BUNDLE_ID};
use crate::error::{AppError, ErrorCode};
use crate::icon::{decode_icon_bytes, decode_png_bytes, decode_source_icon_bytes, preview_png_bytes};
use crate::model::{
    DockDisplayMode, DockRingStyle, IconConfig, IconEntry, KeyOrbitDuration, KeyOrbitFilterMode,
    KeyOrbitFontSize, KeyOrbitTheme, MAX_SNIPPET_CONTENT_CHARS, MAX_SNIPPET_TAG_CHARS,
    MAX_SNIPPET_TITLE_CHARS, SnippetEntry, empty_config, new_id, parse_config, validate_config,
};
use crate::selection::inspect_icon_path;
use crate::thumbnail::{
    THUMBNAIL_SIZE, convert_image_to_managed_png, faithful_preview_from_bytes,
    inspect_cached_faithful_preview,
};

const CONFIG_FILE_NAME: &str = "config.json";
const ICONS_DIR_NAME: &str = "icons";
const THUMBS_DIR_NAME: &str = "thumbs";
const PREVIEWS_DIR_NAME: &str = "previews";

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyOrbitPreferencesUpdate {
    pub filter_mode: Option<KeyOrbitFilterMode>,
    pub excluded_bundle_ids: Option<Vec<String>>,
    pub font_size: Option<KeyOrbitFontSize>,
    pub duration: Option<KeyOrbitDuration>,
    pub combine_shortcuts: Option<bool>,
    pub combine_repeats: Option<bool>,
}
pub struct IconStore {
    root: PathBuf,
}

impl IconStore {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, AppError> {
        let root = root.into();
        fs::create_dir_all(root.join(ICONS_DIR_NAME))?;
        let root = root.canonicalize()?;
        Ok(Self { root })
    }

    pub fn open_for_app<R: Runtime>(app: &AppHandle<R>) -> Result<Self, AppError> {
        let directory = app.path().app_data_dir().map_err(|error| {
            AppError::new(ErrorCode::UnknownError, format!("无法获取应用数据目录：{error}"))
        })?;
        if app.config().identifier == SELF_BUNDLE_ID {
            migrate_legacy_store(&directory).map_err(|error| {
                AppError::new(error.code, format!("无法迁移旧版数据：{}", error.message))
            })?;
        }
        Self::open(directory)
    }

    pub fn load(&self) -> Result<IconConfig, AppError> {
        let path = self.config_path();
        if !path.exists() {
            return Ok(empty_config());
        }
        let text = fs::read_to_string(&path)?;
        parse_config(&text).map_err(AppError::from)
    }

    pub fn set_dock_display_mode(&self, mode: DockDisplayMode) -> Result<(), AppError> {
        let mut config = self.load()?;
        if config.dock_display_mode != mode {
            config.dock_display_mode = mode;
            self.save(&config)?;
        }
        Ok(())
    }

    pub fn set_dock_ring_style(&self, style: DockRingStyle) -> Result<(), AppError> {
        let mut config = self.load()?;
        if config.dock_ring_style != style {
            config.dock_ring_style = style;
            self.save(&config)?;
        }
        Ok(())
    }

    pub fn set_key_orbit_theme(&self, theme: KeyOrbitTheme) -> Result<(), AppError> {
        let mut config = self.load()?;
        if config.key_orbit_theme != theme {
            config.key_orbit_theme = theme;
            self.save(&config)?;
        }
        Ok(())
    }

    pub fn update_key_orbit_preferences(
        &self,
        patch: KeyOrbitPreferencesUpdate,
    ) -> Result<IconConfig, AppError> {
        let mut config = self.load()?;
        if let Some(filter_mode) = patch.filter_mode {
            config.key_orbit_filter_mode = filter_mode;
        }
        if let Some(excluded) = patch.excluded_bundle_ids {
            let mut deduped = Vec::with_capacity(excluded.len());
            for item in excluded {
                let trimmed = item.trim().to_string();
                if trimmed.is_empty()
                    || trimmed.contains('/')
                    || trimmed.contains('\0')
                    || trimmed.chars().any(char::is_control)
                    || trimmed.chars().count() > 128
                {
                    return Err(AppError::new(
                        ErrorCode::ConfigInvalid,
                        "排除应用的 Bundle Identifier 无效。",
                    ));
                }
                if !deduped.iter().any(|existing| existing == &trimmed) {
                    deduped.push(trimmed);
                }
            }
            config.key_orbit_excluded_bundle_ids = deduped;
        }
        if let Some(font_size) = patch.font_size {
            config.key_orbit_font_size = font_size;
        }
        if let Some(duration) = patch.duration {
            config.key_orbit_duration = duration;
        }
        if let Some(combine_shortcuts) = patch.combine_shortcuts {
            config.key_orbit_combine_shortcuts = combine_shortcuts;
        }
        if let Some(combine_repeats) = patch.combine_repeats {
            config.key_orbit_combine_repeats = combine_repeats;
        }
        self.save(&config)?;
        Ok(config)
    }

    pub fn set_fullscreen_overlay(&self, enabled: bool) -> Result<(), AppError> {
        let mut config = self.load()?;
        if config.fullscreen_overlay != enabled {
            config.fullscreen_overlay = enabled;
            self.save(&config)?;
        }
        Ok(())
    }

    pub fn list_snippets(&self) -> Result<Vec<SnippetEntry>, AppError> {
        Ok(self.load()?.snippets)
    }

    pub fn create_snippet(
        &self,
        title: &str,
        content: &str,
        tag: Option<&str>,
    ) -> Result<SnippetEntry, AppError> {
        let (title, content, tag) = normalize_snippet_input(title, content, tag)?;
        let now = now_rfc3339()?;
        let entry = SnippetEntry {
            id: new_id(),
            title,
            content,
            tag,
            created_at: now.clone(),
            updated_at: now,
        };
        let mut config = self.load()?;
        config.snippets.push(entry.clone());
        self.save(&config)?;
        Ok(entry)
    }

    pub fn update_snippet(
        &self,
        id: &str,
        title: &str,
        content: &str,
        tag: Option<&str>,
    ) -> Result<SnippetEntry, AppError> {
        let (title, content, tag) = normalize_snippet_input(title, content, tag)?;
        let now = now_rfc3339()?;
        let mut config = self.load()?;
        let Some(existing) = config.snippets.iter_mut().find(|item| item.id == id) else {
            return Err(AppError::new(
                ErrorCode::TargetNotFound,
                "找不到要修改的片段。",
            ));
        };
        existing.title = title;
        existing.content = content;
        existing.tag = tag;
        existing.updated_at = now;
        let updated = existing.clone();
        self.save(&config)?;
        Ok(updated)
    }

    pub fn delete_snippet(&self, id: &str) -> Result<(), AppError> {
        let mut config = self.load()?;
        let before = config.snippets.len();
        config.snippets.retain(|item| item.id != id);
        if config.snippets.len() == before {
            return Err(AppError::new(
                ErrorCode::TargetNotFound,
                "找不到要删除的片段。",
            ));
        }
        self.save(&config)
    }

    pub fn save(&self, config: &IconConfig) -> Result<(), AppError> {
        validate_config(config).map_err(AppError::from)?;
        if self.config_path().is_file() {
            let existing = fs::read(&self.config_path())?;
            if std::str::from_utf8(&existing)
                .ok()
                .and_then(|text| parse_config(text).ok())
                .is_none()
            {
                return Err(AppError::new(
                    ErrorCode::ConfigInvalid,
                    "现有配置已损坏，已保留原文件，没有覆盖。",
                ));
            }
        }

        let mut bytes = serde_json::to_vec_pretty(config)
            .map_err(|_| AppError::new(ErrorCode::UnknownError, "无法生成配置内容。"))?;
        bytes.push(b'\n');
        self.write_atomic(&bytes)
    }

    pub fn import_icon(
        &self,
        source: &Path,
        display_name: Option<&str>,
    ) -> Result<IconEntry, AppError> {
        let inspected = inspect_icon_path(source)?;
        let raw_bytes = fs::read(&inspected.path)?;
        if raw_bytes.len() as u64 != inspected.size_bytes {
            return Err(AppError::new(
                ErrorCode::InvalidImage,
                "图标文件在读取时发生了变化，请重新选择。",
            ));
        }
        decode_source_icon_bytes(inspected.format, &raw_bytes)?;
        let (stored_ext, stored_bytes) = if inspected.format == "png" || inspected.format == "icns"
        {
            (inspected.format, raw_bytes)
        } else {
            let (converted, _, _) = convert_image_to_managed_png(&raw_bytes)?;
            ("png", converted)
        };

        let id = new_id();
        let stored_file_name = format!("{id}.{stored_ext}");
        let destination = self.managed_icon_path(&stored_file_name)?;
        {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&destination)?;
            file.write_all(&stored_bytes)?;
            file.sync_all()?;
        }

        if let Ok(thumb) = preview_png_bytes(&stored_bytes) {
            let _ = self.write_thumbnail(&stored_file_name, &thumb);
        }
        if let Ok(faithful) = faithful_preview_from_bytes(&stored_bytes, THUMBNAIL_SIZE) {
            let _ = self.write_faithful_preview(&stored_file_name, &faithful.png_bytes);
        }

        Ok(IconEntry {
            id,
            name: display_name_from(display_name.unwrap_or(&inspected.file_name)),
            stored_file_name,
            created_at: now_rfc3339()?,
        })
    }

    pub fn import_generated_png(
        &self,
        png_bytes: &[u8],
        display_name: &str,
    ) -> Result<IconEntry, AppError> {
        decode_png_bytes(png_bytes)?;
        let id = new_id();
        let stored_file_name = format!("{id}.png");
        let destination = self.managed_icon_path(&stored_file_name)?;
        {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&destination)?;
            file.write_all(png_bytes)?;
            file.sync_all()?;
        }

        if let Ok(thumb) = preview_png_bytes(png_bytes) {
            let _ = self.write_thumbnail(&stored_file_name, &thumb);
        }
        if let Ok(faithful) = faithful_preview_from_bytes(png_bytes, THUMBNAIL_SIZE) {
            let _ = self.write_faithful_preview(&stored_file_name, &faithful.png_bytes);
        }

        Ok(IconEntry {
            id,
            name: display_name_from(display_name),
            stored_file_name,
            created_at: now_rfc3339()?,
        })
    }

    pub fn delete_icon(&self, stored_file_name: &str) -> Result<(), AppError> {
        let path = self.managed_icon_path(stored_file_name)?;
        if !path.exists() {
            return Err(AppError::new(
                ErrorCode::TargetNotFound,
                "找不到要删除的图标文件。",
            ));
        }
        let metadata = fs::symlink_metadata(&path)?;
        if !metadata.file_type().is_file() {
            return Err(AppError::new(
                ErrorCode::InvalidImage,
                "只能删除本工具托管的图标文件。",
            ));
        }
        fs::remove_file(&path)?;
        if let Ok(thumb_path) = self.managed_thumb_path(stored_file_name)
            && fs::symlink_metadata(&thumb_path).is_ok_and(|meta| meta.file_type().is_file())
        {
            let _ = fs::remove_file(&thumb_path);
        }
        if let Ok(preview_path) = self.managed_preview_path(stored_file_name)
            && fs::symlink_metadata(&preview_path).is_ok_and(|meta| meta.file_type().is_file())
        {
            let _ = fs::remove_file(&preview_path);
        }
        Ok(())
    }

    pub fn icon_file(&self, stored_file_name: &str) -> Result<PathBuf, AppError> {
        let path = self.managed_icon_path(stored_file_name)?;
        if !path.is_file() {
            return Err(AppError::new(
                ErrorCode::TargetNotFound,
                "找不到托管的图标文件。",
            ));
        }
        Ok(path)
    }

    pub fn read_or_generate_thumbnail(&self, stored_file_name: &str) -> Result<Vec<u8>, AppError> {
        let icon_path = self.icon_file(stored_file_name)?;
        let thumb_path = self.managed_thumb_path(stored_file_name)?;
        if fs::symlink_metadata(&thumb_path).is_ok_and(|meta| meta.file_type().is_file())
            && let Ok(cached) = fs::read(&thumb_path)
            && is_valid_cached_thumbnail(&cached)
        {
            return Ok(cached);
        }

        let original = fs::read(&icon_path)?;
        let thumb = preview_png_bytes(&original)?;
        let _ = self.write_thumbnail(stored_file_name, &thumb);
        Ok(thumb)
    }

    pub fn read_or_generate_faithful_preview(
        &self,
        stored_file_name: &str,
    ) -> Result<(Vec<u8>, f64), AppError> {
        let icon_path = self.icon_file(stored_file_name)?;
        let preview_path = self.managed_preview_path(stored_file_name)?;
        if fs::symlink_metadata(&preview_path).is_ok_and(|meta| meta.file_type().is_file())
            && let Ok(cached) = fs::read(&preview_path)
            && let Some(content_ratio) = inspect_cached_faithful_preview(&cached)
        {
            return Ok((cached, content_ratio));
        }

        let original = fs::read(&icon_path)?;
        decode_icon_bytes(&original)?;
        let preview = faithful_preview_from_bytes(&original, THUMBNAIL_SIZE)?;
        let _ = self.write_faithful_preview(stored_file_name, &preview.png_bytes);
        Ok((preview.png_bytes, preview.content_ratio))
    }

    fn config_path(&self) -> PathBuf {
        self.root.join(CONFIG_FILE_NAME)
    }

    pub(crate) fn icons_dir(&self) -> PathBuf {
        self.root.join(ICONS_DIR_NAME)
    }

    fn thumbs_dir(&self) -> PathBuf {
        self.icons_dir().join(THUMBS_DIR_NAME)
    }

    fn previews_dir(&self) -> PathBuf {
        self.icons_dir().join(PREVIEWS_DIR_NAME)
    }

    fn managed_thumb_path(&self, stored_file_name: &str) -> Result<PathBuf, AppError> {
        self.managed_cache_path(&self.thumbs_dir(), stored_file_name, "缩略图")
    }

    fn managed_preview_path(&self, stored_file_name: &str) -> Result<PathBuf, AppError> {
        self.managed_cache_path(&self.previews_dir(), stored_file_name, "预览图")
    }

    fn managed_cache_path(
        &self,
        cache_dir: &Path,
        stored_file_name: &str,
        label: &str,
    ) -> Result<PathBuf, AppError> {
        if !is_managed_icon_name(stored_file_name) {
            return Err(AppError::new(
                ErrorCode::InvalidImage,
                "只能处理本工具生成的图标文件名。",
            ));
        }
        let path = cache_dir.join(format!("{stored_file_name}.png"));
        if path.parent() != Some(cache_dir) {
            return Err(AppError::new(
                ErrorCode::InvalidImage,
                format!("{label}路径超出了本工具的数据目录。"),
            ));
        }
        Ok(path)
    }

    fn write_thumbnail(&self, stored_file_name: &str, bytes: &[u8]) -> Result<(), AppError> {
        let thumb_path = self.managed_thumb_path(stored_file_name)?;
        self.write_cached_png(&self.thumbs_dir(), &thumb_path, bytes)
    }

    fn write_faithful_preview(&self, stored_file_name: &str, bytes: &[u8]) -> Result<(), AppError> {
        let preview_path = self.managed_preview_path(stored_file_name)?;
        self.write_cached_png(&self.previews_dir(), &preview_path, bytes)
    }

    fn write_cached_png(
        &self,
        cache_dir: &Path,
        destination: &Path,
        bytes: &[u8],
    ) -> Result<(), AppError> {
        fs::create_dir_all(cache_dir)?;
        let temporary = cache_dir.join(format!(".{}.tmp", new_id()));
        let write_result = (|| -> Result<(), AppError> {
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
        if let Err(error) = fs::rename(&temporary, destination) {
            let _ = fs::remove_file(&temporary);
            return Err(error.into());
        }
        Ok(())
    }

    fn managed_icon_path(&self, stored_file_name: &str) -> Result<PathBuf, AppError> {
        if !is_managed_icon_name(stored_file_name) {
            return Err(AppError::new(
                ErrorCode::InvalidImage,
                "只能处理本工具生成的图标文件名。",
            ));
        }
        let icons_dir = self.icons_dir();
        let path = icons_dir.join(stored_file_name);
        if path.parent() != Some(icons_dir.as_path()) {
            return Err(AppError::new(
                ErrorCode::InvalidImage,
                "图标路径超出了本工具的数据目录。",
            ));
        }
        Ok(path)
    }

    fn write_atomic(&self, bytes: &[u8]) -> Result<(), AppError> {
        let temporary = self.root.join(format!(".{}.tmp", new_id()));
        let write_result = (|| -> Result<(), AppError> {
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

fn migrate_legacy_store(root: &Path) -> Result<(), AppError> {
    let Some(parent) = root.parent() else {
        return Ok(());
    };
    let config = root.join(CONFIG_FILE_NAME);
    if directory_exists(root)? && metadata_if_present(&config)?.is_some() {
        return require_regular_file(&config);
    }

    let legacy = parent.join(LEGACY_SELF_BUNDLE_ID);
    let legacy_config = legacy.join(CONFIG_FILE_NAME);
    if !directory_exists(&legacy)? || metadata_if_present(&legacy_config)?.is_none() {
        return Ok(());
    }
    require_regular_file(&legacy_config)?;

    fs::create_dir_all(root)?;
    directory_exists(root)?;
    let legacy_icons = legacy.join(ICONS_DIR_NAME);
    let icons = root.join(ICONS_DIR_NAME);
    if directory_exists(&legacy_icons)? {
        copy_legacy_icons(&legacy_icons, &icons, is_managed_icon_name)?;
        copy_legacy_icons(
            &legacy_icons.join(THUMBS_DIR_NAME),
            &icons.join(THUMBS_DIR_NAME),
            |name| name.strip_suffix(".png").is_some_and(is_managed_icon_name),
        )?;
        copy_legacy_icons(
            &legacy_icons.join(PREVIEWS_DIR_NAME),
            &icons.join(PREVIEWS_DIR_NAME),
            |name| name.strip_suffix(".png").is_some_and(is_managed_icon_name),
        )?;
    }

    // Publishing the config last makes an interrupted copy safe to retry.
    copy_file_if_missing(&legacy_config, &config)?;
    Ok(())
}

fn copy_legacy_icons(
    source: &Path,
    destination: &Path,
    is_managed_name: impl Fn(&str) -> bool,
) -> Result<(), AppError> {
    if !directory_exists(source)? {
        return Ok(());
    }
    fs::create_dir_all(destination)?;
    directory_exists(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        if !name.to_str().is_some_and(&is_managed_name) {
            continue;
        }
        let source_file = entry.path();
        let destination_file = destination.join(name);
        if !copy_file_if_missing(&source_file, &destination_file)? {
            require_regular_file(&destination_file)?;
            if fs::read(source_file)? != fs::read(destination_file)? {
                return Err(AppError::new(
                    ErrorCode::ConfigInvalid,
                    "新版目录中存在同名但内容不同的图标，已保留两份文件。",
                ));
            }
        }
    }
    Ok(())
}

fn copy_file_if_missing(source: &Path, destination: &Path) -> Result<bool, AppError> {
    require_regular_file(source)?;
    if metadata_if_present(destination)?.is_some() {
        return Ok(false);
    }
    let temporary = destination.with_file_name(format!(".{}.tmp", new_id()));
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)?;
    let result = (|| -> Result<bool, AppError> {
        std::io::copy(&mut File::open(source)?, &mut output)?;
        output.sync_all()?;
        // A hard link publishes the complete copy without replacing a concurrent writer's file.
        match fs::hard_link(&temporary, destination) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
            Err(error) => Err(error.into()),
        }
    })();
    let _ = fs::remove_file(&temporary);
    result
}

fn metadata_if_present(path: &Path) -> Result<Option<Metadata>, AppError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn directory_exists(path: &Path) -> Result<bool, AppError> {
    match metadata_if_present(path)? {
        None => Ok(false),
        Some(metadata) if metadata.is_dir() => Ok(true),
        Some(_) => Err(AppError::new(
            ErrorCode::ConfigInvalid,
            "迁移目录必须是真实目录。",
        )),
    }
}

fn require_regular_file(path: &Path) -> Result<(), AppError> {
    if fs::symlink_metadata(path)?.is_file() {
        return Ok(());
    }
    Err(AppError::new(
        ErrorCode::ConfigInvalid,
        "迁移文件必须是普通文件。",
    ))
}

fn is_valid_cached_thumbnail(bytes: &[u8]) -> bool {
    if bytes.len() < 24 || !bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return false;
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]) as usize;
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]) as usize;
    width == THUMBNAIL_SIZE && height == THUMBNAIL_SIZE && decode_png_bytes(bytes).is_ok()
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

fn normalize_snippet_input(
    title: &str,
    content: &str,
    tag: Option<&str>,
) -> Result<(String, String, Option<String>), AppError> {
    let trimmed_title = title.trim();
    if trimmed_title.is_empty()
        || title.chars().any(char::is_control)
        || trimmed_title.chars().count() > MAX_SNIPPET_TITLE_CHARS
    {
        return Err(AppError::new(
            ErrorCode::ConfigInvalid,
            format!("片段标题不能为空、包含控制字符或超过 {MAX_SNIPPET_TITLE_CHARS} 个字符。"),
        ));
    }
    if content.trim().is_empty()
        || content.contains('\0')
        || content.chars().count() > MAX_SNIPPET_CONTENT_CHARS
    {
        return Err(AppError::new(
            ErrorCode::ConfigInvalid,
            format!("片段内容不能为空、包含空字符或超过 {MAX_SNIPPET_CONTENT_CHARS} 个字符。"),
        ));
    }
    let normalized_tag = match tag {
        None => None,
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else if raw.chars().any(char::is_control)
                || trimmed.chars().count() > MAX_SNIPPET_TAG_CHARS
            {
                return Err(AppError::new(
                    ErrorCode::ConfigInvalid,
                    format!("片段标签不能包含控制字符或超过 {MAX_SNIPPET_TAG_CHARS} 个字符。"),
                ));
            } else {
                Some(trimmed.to_string())
            }
        }
    };
    Ok((
        trimmed_title.to_string(),
        content.to_string(),
        normalized_tag,
    ))
}

fn now_rfc3339() -> Result<String, AppError> {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .map_err(|_| AppError::new(ErrorCode::UnknownError, "无法生成图标保存时间。"))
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
            dock_ring_style: crate::model::DockRingStyle::default(),
            key_orbit_theme: KeyOrbitTheme::default(),
            key_orbit_filter_mode: KeyOrbitFilterMode::default(),
            key_orbit_excluded_bundle_ids: Vec::new(),
            key_orbit_font_size: KeyOrbitFontSize::default(),
            key_orbit_duration: KeyOrbitDuration::default(),
            key_orbit_combine_shortcuts: false,
            key_orbit_combine_repeats: false,
            fullscreen_overlay: true,
            snippets: Vec::new(),
            apps: vec![AppEntry {
                id: new_id(),
                name: "kitty".to_string(),
                bundle_id: Some("net.kovidgoyal.kitty".to_string()),
                app_path: "/Applications/kitty.app".to_string(),
                is_self: false,
                icons: vec![icon.clone()],
                selected_icon_id: Some(icon.id.clone()),
                last_applied_icon_id: None,
                last_applied_at: None,
                last_applied_app_version: None,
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
        let imported = store.import_icon(&source, None).unwrap();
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
    fn migrates_legacy_config_and_icons_once() {
        let parent = TempDir::new();
        let legacy = IconStore::open(parent.0.join(LEGACY_SELF_BUNDLE_ID)).unwrap();
        let root = parent.0.join(SELF_BUNDLE_ID);
        let source = write_png(&parent.0.join("source.png"));
        let icon = legacy.import_icon(&source, None).unwrap();
        legacy.save(&config_with(icon.clone())).unwrap();
        legacy.create_snippet("标题", "内容", Some("分类")).unwrap();
        legacy
            .write_thumbnail(&icon.stored_file_name, b"cached")
            .unwrap();
        let legacy_config = fs::read(legacy.config_path()).unwrap();

        // An interrupted copy may have already published some icons.
        let store = IconStore::open(&root).unwrap();
        let icon_path = store.icons_dir().join(&icon.stored_file_name);
        let old_icon_path = legacy.icon_file(&icon.stored_file_name).unwrap();
        fs::copy(&old_icon_path, &icon_path).unwrap();
        migrate_legacy_store(&root).unwrap();
        assert_eq!(store.load().unwrap(), legacy.load().unwrap());
        assert_eq!(fs::read(&icon_path).unwrap(), TINY_PNG);
        let thumb = store.managed_thumb_path(&icon.stored_file_name).unwrap();
        assert_eq!(fs::read(thumb).unwrap(), b"cached");

        store.save(&empty_config()).unwrap();
        fs::remove_file(&icon_path).unwrap();
        migrate_legacy_store(&root).unwrap();
        assert_eq!(store.load().unwrap(), empty_config());
        assert!(!icon_path.exists());
        assert_eq!(fs::read(legacy.config_path()).unwrap(), legacy_config);
        assert_eq!(fs::read(old_icon_path).unwrap(), TINY_PNG);
    }

    #[test]
    fn migration_refuses_conflicts_and_symlinked_icons() {
        let parent = TempDir::new();
        let legacy = IconStore::open(parent.0.join(LEGACY_SELF_BUNDLE_ID)).unwrap();
        let store = IconStore::open(parent.0.join(SELF_BUNDLE_ID)).unwrap();
        let source = write_png(&parent.0.join("source.png"));
        let icon = legacy.import_icon(&source, None).unwrap();
        legacy.save(&config_with(icon.clone())).unwrap();
        let destination = store.icons_dir().join(&icon.stored_file_name);
        fs::write(&destination, b"different").unwrap();

        assert!(migrate_legacy_store(&store.root).is_err());
        assert!(!store.config_path().exists());
        assert_eq!(fs::read(&destination).unwrap(), b"different");
        fs::remove_file(&destination).unwrap();

        let old_icon = legacy.icon_file(&icon.stored_file_name).unwrap();
        fs::remove_file(&old_icon).unwrap();
        symlink(&source, &old_icon).unwrap();
        assert!(migrate_legacy_store(&store.root).is_err());
        assert!(!store.config_path().exists());
        assert!(!destination.exists());
        assert_eq!(fs::read(source).unwrap(), TINY_PNG);
    }

    #[test]
    fn corrupt_config_is_preserved() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let config_path = root.0.join("config.json");
        fs::write(&config_path, b"{").unwrap();

        let error = store.load().unwrap_err();
        assert_eq!(error.code, ErrorCode::ConfigInvalid);
        assert_eq!(fs::read(&config_path).unwrap(), b"{");

        let imported = store
            .import_icon(&write_png(&root.0.join("outside-source.png")), None)
            .unwrap();
        let save_error = store.save(&config_with(imported)).unwrap_err();
        assert_eq!(save_error.code, ErrorCode::ConfigInvalid);
        assert_eq!(fs::read(&config_path).unwrap(), b"{");
    }

    #[test]
    fn unsupported_config_is_preserved_even_on_save() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let config_path = root.0.join("config.json");
        let future = br#"{"schemaVersion": 9, "apps": []}"#;
        fs::write(&config_path, future).unwrap();
        assert_eq!(store.load().unwrap_err().code, ErrorCode::ConfigUnsupported);
        assert!(store.save(&empty_config()).is_err());
        assert!(store.set_dock_display_mode(DockDisplayMode::Ball).is_err());
        assert_eq!(fs::read(config_path).unwrap(), future);
    }

    #[test]
    fn display_mode_migration_and_both_modes_persist_with_catalog_and_position() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let source = write_png(&root.0.join("mode-test.png"));
        let mut config = config_with(store.import_icon(&source, None).unwrap());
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
        assert_eq!(error.code, ErrorCode::InvalidImage);
        assert!(outside.exists());
        assert!(store.icons_dir().join(&link_name).exists());
    }

    #[test]
    fn rejects_non_png_import() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let fake = root.0.join("notes.png");
        fs::write(&fake, b"hello").unwrap();
        let error = store.import_icon(&fake, None).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidImage);
        assert!(fs::read_dir(store.icons_dir()).unwrap().next().is_none());
    }

    #[test]
    fn caches_rebuilds_and_deletes_thumbnails_without_modifying_original() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let source = write_png(&root.0.join("source.png"));
        let imported = store.import_icon(&source, Some("Test")).unwrap();

        // Original file is preserved byte-for-byte.
        assert_eq!(
            fs::read(store.icon_file(&imported.stored_file_name).unwrap()).unwrap(),
            TINY_PNG
        );
        // Thumbnail is generated on import under icons/thumbs/<stored_file_name>.png.
        let thumb_path = store
            .icons_dir()
            .join("thumbs")
            .join(format!("{}.png", imported.stored_file_name));
        assert!(thumb_path.is_file());
        let cached = store
            .read_or_generate_thumbnail(&imported.stored_file_name)
            .unwrap();
        assert!(is_valid_cached_thumbnail(&cached));

        // Missing thumbnail (old data) is lazily rebuilt on preview.
        fs::remove_file(&thumb_path).unwrap();
        assert!(!thumb_path.exists());
        let rebuilt = store
            .read_or_generate_thumbnail(&imported.stored_file_name)
            .unwrap();
        assert!(thumb_path.is_file());
        assert!(is_valid_cached_thumbnail(&rebuilt));

        // Corrupted thumbnail is regenerated from original.
        fs::write(&thumb_path, b"not-a-png").unwrap();
        let repaired = store
            .read_or_generate_thumbnail(&imported.stored_file_name)
            .unwrap();
        assert!(is_valid_cached_thumbnail(&repaired));
        assert!(is_valid_cached_thumbnail(&fs::read(&thumb_path).unwrap()));

        // Deleting icon also deletes its cached thumbnail.
        store.delete_icon(&imported.stored_file_name).unwrap();
        assert!(!thumb_path.exists());
    }

    #[test]
    fn caches_rebuilds_and_deletes_faithful_previews_without_modifying_original() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let source = write_png(&root.0.join("faithful-source.png"));
        let imported = store.import_icon(&source, Some("Faithful")).unwrap();

        let preview_path = store
            .icons_dir()
            .join("previews")
            .join(format!("{}.png", imported.stored_file_name));
        assert!(preview_path.is_file());
        let (cached, ratio) = store
            .read_or_generate_faithful_preview(&imported.stored_file_name)
            .unwrap();
        assert!(is_valid_cached_thumbnail(&cached));
        assert!((0.0..=1.0).contains(&ratio));

        fs::remove_file(&preview_path).unwrap();
        let (rebuilt, rebuilt_ratio) = store
            .read_or_generate_faithful_preview(&imported.stored_file_name)
            .unwrap();
        assert!(preview_path.is_file());
        assert!(is_valid_cached_thumbnail(&rebuilt));
        assert!((rebuilt_ratio - ratio).abs() < 1e-6);

        fs::write(&preview_path, b"corrupt").unwrap();
        let (repaired, _) = store
            .read_or_generate_faithful_preview(&imported.stored_file_name)
            .unwrap();
        assert!(is_valid_cached_thumbnail(&repaired));
        assert!(is_valid_cached_thumbnail(&fs::read(&preview_path).unwrap()));

        store.delete_icon(&imported.stored_file_name).unwrap();
        assert!(!preview_path.exists());
    }

    #[test]
    fn imports_jpeg_as_png_without_modifying_source_and_rejects_spoofed_jpeg() {
        use objc2::AnyThread;
        use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSCalibratedRGBColorSpace};
        use objc2_foundation::{NSDictionary, NSSize};

        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let bitmap = unsafe {
            NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(),
                std::ptr::null_mut(),
                64,
                40,
                8,
                4,
                true,
                false,
                NSCalibratedRGBColorSpace,
                64 * 4,
                32,
            )
        }
        .unwrap();
        bitmap.setSize(NSSize::new(64.0, 40.0));
        let jpeg_data = unsafe {
            bitmap.representationUsingType_properties(NSBitmapImageFileType::JPEG, &NSDictionary::new())
        }
        .unwrap()
        .to_vec();

        let jpeg_path = root.0.join("sample.jpg");
        fs::write(&jpeg_path, &jpeg_data).unwrap();
        let imported = store.import_icon(&jpeg_path, None).unwrap();
        assert!(imported.stored_file_name.ends_with(".png"));
        assert_eq!(imported.name, "sample");
        assert_eq!(fs::read(&jpeg_path).unwrap(), jpeg_data);

        let stored_png = fs::read(store.icon_file(&imported.stored_file_name).unwrap()).unwrap();
        assert!(stored_png.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]));
        let width = u32::from_be_bytes(stored_png[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(stored_png[20..24].try_into().unwrap());
        assert_eq!((width, height), (64, 64));

        let spoofed = root.0.join("fake.jpg");
        fs::write(&spoofed, TINY_PNG).unwrap();
        assert_eq!(
            store.import_icon(&spoofed, None).unwrap_err().code,
            ErrorCode::InvalidImage
        );
    }

    #[test]
    fn pre_release_schemas_normalize_to_v1_and_preserve_mode_position_and_apps() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let source = write_png(&root.0.join("v3-icon.png"));
        let mut expected = config_with(store.import_icon(&source, None).unwrap());
        expected.dock_position = Some(crate::model::DockPosition {
            center_x: 120,
            bottom_y: 48,
        });
        expected.dock_display_mode = DockDisplayMode::Ball;

        let mut v3 = serde_json::to_value(&expected).unwrap();
        v3["schemaVersion"] = 3.into();
        v3.as_object_mut().unwrap().remove("dockRingStyle");
        v3.as_object_mut().unwrap().remove("fullscreenOverlay");
        v3.as_object_mut().unwrap().remove("snippets");
        v3["apps"][0].as_object_mut().unwrap().remove("isSelf");
        fs::write(store.config_path(), serde_json::to_vec(&v3).unwrap()).unwrap();

        let loaded = store.load().unwrap();
        assert_eq!(loaded, expected);
        assert_eq!(loaded.schema_version, 1);
        assert_eq!(
            loaded.dock_ring_style,
            crate::model::DockRingStyle::Astrolabe
        );
        assert!(loaded.fullscreen_overlay);
        assert!(loaded.snippets.is_empty());
        assert!(!loaded.apps[0].is_self);

        let mut v4 = serde_json::to_value(&expected).unwrap();
        v4["schemaVersion"] = 4.into();
        v4.as_object_mut().unwrap().remove("fullscreenOverlay");
        v4.as_object_mut().unwrap().remove("snippets");
        fs::write(store.config_path(), serde_json::to_vec(&v4).unwrap()).unwrap();
        let loaded_v4 = store.load().unwrap();
        assert_eq!(loaded_v4, expected);
        assert_eq!(loaded_v4.schema_version, 1);
        assert!(loaded_v4.fullscreen_overlay);
        assert!(loaded_v4.snippets.is_empty());

        let v5 = br#"{"schemaVersion": 5, "apps": []}"#;
        fs::write(store.config_path(), v5).unwrap();
        assert_eq!(store.load().unwrap_err().code, ErrorCode::ConfigUnsupported);
        assert!(store.save(&expected).is_err());
        assert_eq!(fs::read(store.config_path()).unwrap(), v5);
    }

    #[test]
    fn ring_style_persists_with_existing_data_and_rejects_unknown_value_without_overwriting() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let source = write_png(&root.0.join("ring-style.png"));
        let mut config = config_with(store.import_icon(&source, None).unwrap());
        config.dock_position = Some(crate::model::DockPosition {
            center_x: 420,
            bottom_y: 120,
        });
        config.dock_display_mode = DockDisplayMode::Ball;
        store.save(&config).unwrap();

        assert_eq!(store.load().unwrap().dock_ring_style, DockRingStyle::Astrolabe);

        for style in [
            DockRingStyle::Classic,
            DockRingStyle::Starfield,
            DockRingStyle::Astrolabe,
        ] {
            store.set_dock_ring_style(style).unwrap();
            config.dock_ring_style = style;
            assert_eq!(IconStore::open(&root.0).unwrap().load().unwrap(), config);
        }

        let invalid = br#"{"schemaVersion": 1, "dockRingStyle": "galaxy", "apps": []}"#;
        fs::write(store.config_path(), invalid).unwrap();
        assert_eq!(store.load().unwrap_err().code, ErrorCode::ConfigInvalid);
        assert_eq!(
            store.set_dock_ring_style(DockRingStyle::Classic).unwrap_err().code,
            ErrorCode::ConfigInvalid
        );
        assert_eq!(fs::read(store.config_path()).unwrap(), invalid);
    }

    #[test]
    fn key_orbit_theme_persists_with_existing_data_and_rejects_unknown_value_without_overwriting() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let source = write_png(&root.0.join("orbit-theme.png"));
        let mut config = config_with(store.import_icon(&source, None).unwrap());
        config.dock_position = Some(crate::model::DockPosition {
            center_x: 420,
            bottom_y: 120,
        });
        config.dock_display_mode = DockDisplayMode::Ball;
        store.save(&config).unwrap();

        assert_eq!(store.load().unwrap().key_orbit_theme, KeyOrbitTheme::Gold);

        for theme in [
            KeyOrbitTheme::Jade,
            KeyOrbitTheme::Frost,
            KeyOrbitTheme::Crimson,
            KeyOrbitTheme::Aurora,
            KeyOrbitTheme::Gold,
        ] {
            store.set_key_orbit_theme(theme).unwrap();
            config.key_orbit_theme = theme;
            assert_eq!(IconStore::open(&root.0).unwrap().load().unwrap(), config);
        }

        let invalid = br#"{"schemaVersion": 1, "keyOrbitTheme": "rainbow", "apps": []}"#;
        fs::write(store.config_path(), invalid).unwrap();
        assert_eq!(store.load().unwrap_err().code, ErrorCode::ConfigInvalid);
        assert_eq!(
            store.set_key_orbit_theme(KeyOrbitTheme::Jade).unwrap_err().code,
            ErrorCode::ConfigInvalid
        );
        assert_eq!(fs::read(store.config_path()).unwrap(), invalid);
    }

    #[test]
    fn fullscreen_overlay_persists_with_existing_data_and_preserves_corrupt_config() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let source = write_png(&root.0.join("overlay-test.png"));
        let mut config = config_with(store.import_icon(&source, None).unwrap());
        config.dock_display_mode = DockDisplayMode::Ball;
        store.save(&config).unwrap();
        assert!(store.load().unwrap().fullscreen_overlay);

        store.set_fullscreen_overlay(false).unwrap();
        config.fullscreen_overlay = false;
        assert_eq!(IconStore::open(&root.0).unwrap().load().unwrap(), config);

        store.set_fullscreen_overlay(true).unwrap();
        config.fullscreen_overlay = true;
        assert_eq!(IconStore::open(&root.0).unwrap().load().unwrap(), config);

        let corrupt = b"{not-json";
        fs::write(store.config_path(), corrupt).unwrap();
        assert_eq!(
            store.set_fullscreen_overlay(false).unwrap_err().code,
            ErrorCode::ConfigInvalid
        );
        assert_eq!(fs::read(store.config_path()).unwrap(), corrupt);
    }

    #[test]
    fn snippet_crud_persists_validates_and_preserves_apps_and_corrupt_config() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let source = write_png(&root.0.join("snippet-app.png"));
        let config = config_with(store.import_icon(&source, None).unwrap());
        store.save(&config).unwrap();

        let created = store
            .create_snippet("  查看端口  ", "lsof -i :3000\necho ok", Some("  net "))
            .unwrap();
        assert_eq!(created.title, "查看端口");
        assert_eq!(created.content, "lsof -i :3000\necho ok");
        assert_eq!(created.tag.as_deref(), Some("net"));

        let list = IconStore::open(&root.0).unwrap().list_snippets().unwrap();
        assert_eq!(list, vec![created.clone()]);
        assert_eq!(store.load().unwrap().apps, config.apps);

        let updated = store
            .update_snippet(&created.id, "Cargo 离线测试", "cargo test --offline", Some("   "))
            .unwrap();
        assert_eq!(updated.id, created.id);
        assert_eq!(updated.created_at, created.created_at);
        assert_eq!(updated.title, "Cargo 离线测试");
        assert_eq!(updated.tag, None);

        assert_eq!(
            store
                .create_snippet("  ", "echo ok", None)
                .unwrap_err()
                .code,
            ErrorCode::ConfigInvalid
        );
        assert_eq!(
            store
                .create_snippet("空内容", "  \n ", None)
                .unwrap_err()
                .code,
            ErrorCode::ConfigInvalid
        );
        assert_eq!(
            store
                .update_snippet(&new_id(), "不存在", "echo hi", None)
                .unwrap_err()
                .code,
            ErrorCode::TargetNotFound
        );

        store.delete_snippet(&created.id).unwrap();
        assert!(IconStore::open(&root.0).unwrap().list_snippets().unwrap().is_empty());
        assert_eq!(
            store.delete_snippet(&created.id).unwrap_err().code,
            ErrorCode::TargetNotFound
        );
        assert_eq!(store.load().unwrap().apps, config.apps);

        let corrupt = b"{broken-snippet";
        fs::write(store.config_path(), corrupt).unwrap();
        assert_eq!(
            store
                .create_snippet("x", "y", None)
                .unwrap_err()
                .code,
            ErrorCode::ConfigInvalid
        );
        assert_eq!(fs::read(store.config_path()).unwrap(), corrupt);
    }

    #[test]
    fn key_orbit_preferences_persist_and_reject_invalid_bundle_ids() {
        let root = TempDir::new();
        let store = IconStore::open(&root.0).unwrap();
        let source = write_png(&root.0.join("prefs.png"));
        let config = config_with(store.import_icon(&source, None).unwrap());
        store.save(&config).unwrap();

        let saved = store
            .update_key_orbit_preferences(KeyOrbitPreferencesUpdate {
                filter_mode: Some(KeyOrbitFilterMode::ShortcutsAndFunction),
                excluded_bundle_ids: Some(vec![
                    " com.1password.1password ".to_string(),
                    "com.tencent.xinWeChat".to_string(),
                    "com.1password.1password".to_string(),
                ]),
                font_size: Some(KeyOrbitFontSize::Large),
                duration: Some(KeyOrbitDuration::Long),
                combine_shortcuts: Some(true),
                combine_repeats: Some(true),
            })
            .unwrap();
        assert_eq!(
            saved.key_orbit_filter_mode,
            KeyOrbitFilterMode::ShortcutsAndFunction
        );
        assert_eq!(
            saved.key_orbit_excluded_bundle_ids,
            vec!["com.1password.1password", "com.tencent.xinWeChat"]
        );
        assert_eq!(saved.key_orbit_font_size, KeyOrbitFontSize::Large);
        assert_eq!(saved.key_orbit_duration, KeyOrbitDuration::Long);
        assert!(saved.key_orbit_combine_shortcuts);
        assert!(saved.key_orbit_combine_repeats);

        let reloaded = IconStore::open(&root.0).unwrap().load().unwrap();
        assert_eq!(reloaded, saved);

        assert_eq!(
            store
                .update_key_orbit_preferences(KeyOrbitPreferencesUpdate {
                    filter_mode: None,
                    excluded_bundle_ids: Some(vec!["bad/bundle".to_string()]),
                    font_size: None,
                    duration: None,
                    combine_shortcuts: None,
                    combine_repeats: None,
                })
                .unwrap_err()
                .code,
            ErrorCode::ConfigInvalid
        );
    }

    fn write_png(path: &Path) -> PathBuf {
        fs::write(path, TINY_PNG).unwrap();
        path.to_path_buf()
    }
}
