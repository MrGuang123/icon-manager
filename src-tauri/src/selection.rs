use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{AppError, ErrorCode};

const MAX_PNG_BYTES: u64 = 8 * 1024 * 1024;
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSelection {
    pub path: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PngSelection {
    pub path: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub width: u32,
    pub height: u32,
    pub preview_data_url: String,
}

#[tauri::command]
pub fn inspect_app(path: String) -> Result<AppSelection, AppError> {
    inspect_app_path(Path::new(&path))
}

#[tauri::command]
pub fn inspect_png(path: String) -> Result<PngSelection, AppError> {
    inspect_png_path(Path::new(&path))
}

pub(crate) fn inspect_app_path(path: &Path) -> Result<AppSelection, AppError> {
    inspect_app_path_inner(path, false)
}

pub(crate) fn inspect_self_app_path(path: &Path) -> Result<AppSelection, AppError> {
    inspect_app_path_inner(path, true)
}

fn inspect_app_path_inner(path: &Path, allow_self: bool) -> Result<AppSelection, AppError> {
    if !path.is_absolute() {
        return Err(AppError::new(
            ErrorCode::InvalidApp,
            "请通过文件选择器选择应用程序。",
        ));
    }
    if !has_extension(path, "app") {
        return Err(AppError::new(
            ErrorCode::InvalidApp,
            "请选择以 .app 结尾的应用程序包。",
        ));
    }

    let canonical = canonicalize_existing(path, "找不到该应用程序。")?;
    if !has_extension(&canonical, "app") || !canonical.is_dir() {
        return Err(AppError::new(
            ErrorCode::InvalidApp,
            "请选择一个应用程序包，而不是普通文件或目录。",
        ));
    }

    if !allow_self && is_current_app_bundle(&canonical) {
        return Err(AppError::new(
            ErrorCode::InvalidApp,
            "不能选择 Icon Manager 自身，请直接在列表第一位管理其图标。",
        ));
    }

    let info_plist = canonical.join("Contents").join("Info.plist");
    match fs::metadata(&info_plist) {
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => {
            return Err(AppError::new(
                ErrorCode::InvalidApp,
                "这个路径不是有效的应用程序包。",
            ));
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(AppError::new(
                ErrorCode::InvalidApp,
                "这个路径不是有效的应用程序包，缺少 Contents/Info.plist。",
            ));
        }
        Err(error) => return Err(map_io_error(error, "找不到该应用程序。")),
    }

    let file_name = file_name_string(&canonical)?;
    let name = strip_ascii_suffix_ignore_case(&file_name, ".app");
    if name.is_empty() {
        return Err(AppError::new(
            ErrorCode::InvalidApp,
            "无法读取应用程序名称。",
        ));
    }

    Ok(AppSelection {
        path: path_to_string(&canonical)?,
        name,
    })
}

pub(crate) fn inspect_png_path(path: &Path) -> Result<PngSelection, AppError> {
    if !path.is_absolute() {
        return Err(AppError::new(
            ErrorCode::InvalidImage,
            "请通过文件选择器选择 PNG 图片。",
        ));
    }
    if !has_extension(path, "png") {
        return Err(AppError::new(
            ErrorCode::InvalidImage,
            "请选择 PNG 图片。",
        ));
    }

    let canonical = canonicalize_existing(path, "找不到该 PNG 图片。")?;
    let metadata =
        fs::metadata(&canonical).map_err(|error| map_io_error(error, "找不到该 PNG 图片。"))?;
    if !metadata.is_file() {
        return Err(AppError::new(
            ErrorCode::InvalidImage,
            "请选择一个 PNG 文件。",
        ));
    }
    if metadata.len() == 0 {
        return Err(AppError::new(
            ErrorCode::InvalidImage,
            "PNG 文件是空的。",
        ));
    }
    if metadata.len() > MAX_PNG_BYTES {
        return Err(AppError::new(
            ErrorCode::InvalidImage,
            "PNG 文件超过 8 MB。",
        ));
    }

    let bytes = fs::read(&canonical).map_err(|error| map_io_error(error, "找不到该 PNG 图片。"))?;
    let (width, height) = png_dimensions(&bytes)?;

    Ok(PngSelection {
        path: path_to_string(&canonical)?,
        file_name: file_name_string(&canonical)?,
        size_bytes: metadata.len(),
        width,
        height,
        preview_data_url: format!("data:image/png;base64,{}", base64_encode(&bytes)),
    })
}

pub(crate) struct IconFile {
    pub path: PathBuf,
    pub file_name: String,
    pub size_bytes: u64,
    pub format: &'static str,
}

pub(crate) fn inspect_icon_path(path: &Path) -> Result<IconFile, AppError> {
    if !path.is_absolute() {
        return Err(AppError::new(
            ErrorCode::InvalidImage,
            "请通过文件选择器选择 PNG 或 ICNS 图标。",
        ));
    }
    let Some(format) = icon_format(path) else {
        return Err(AppError::new(
            ErrorCode::InvalidImage,
            "请选择 PNG 或 ICNS 图标。",
        ));
    };
    let canonical = canonicalize_existing(path, "找不到该图标文件。")?;
    let metadata =
        fs::metadata(&canonical).map_err(|error| map_io_error(error, "找不到该图标文件。"))?;
    if !metadata.is_file() {
        return Err(AppError::new(
            ErrorCode::InvalidImage,
            "请选择一个图标文件。",
        ));
    }
    if metadata.len() == 0 {
        return Err(AppError::new(
            ErrorCode::InvalidImage,
            "图标文件是空的。",
        ));
    }
    if metadata.len() > MAX_PNG_BYTES {
        return Err(AppError::new(
            ErrorCode::InvalidImage,
            "图标文件超过 8 MB。",
        ));
    }
    let bytes = fs::read(&canonical).map_err(|error| map_io_error(error, "找不到该图标文件。"))?;
    if format == "png" {
        png_dimensions(&bytes)?;
    } else if bytes.len() < 8 || &bytes[..4] != b"icns" {
        return Err(AppError::new(
            ErrorCode::InvalidImage,
            "这个文件不是有效的 ICNS 图标。",
        ));
    }
    Ok(IconFile {
        path: canonical.clone(),
        file_name: file_name_string(&canonical)?,
        size_bytes: metadata.len(),
        format,
    })
}

fn icon_format(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?;
    if extension.eq_ignore_ascii_case("png") {
        Some("png")
    } else if extension.eq_ignore_ascii_case("icns") {
        Some("icns")
    } else {
        None
    }
}

fn canonicalize_existing(path: &Path, missing_message: &str) -> Result<PathBuf, AppError> {
    path.canonicalize()
        .map_err(|error| map_io_error(error, missing_message))
}

pub(crate) fn map_io_error(error: std::io::Error, missing_message: &str) -> AppError {
    match error.kind() {
        ErrorKind::NotFound => {
            AppError::new(ErrorCode::TargetNotFound, missing_message)
        }
        ErrorKind::PermissionDenied => AppError::new(
            ErrorCode::PermissionDenied,
            "无法读取该文件，请检查文件权限。",
        ),
        _ => AppError::new(ErrorCode::UnknownError, format!("无法读取该文件：{error}")),
    }
}

fn has_extension(path: &Path, expected: &str) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case(expected))
}

fn file_name_string(path: &Path) -> Result<String, AppError> {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(ToOwned::to_owned)
        .ok_or_else(|| AppError::new(ErrorCode::UnknownError, "路径包含无法显示的字符。"))
}

fn path_to_string(path: &Path) -> Result<String, AppError> {
    path.to_str()
        .map(ToOwned::to_owned)
        .ok_or_else(|| AppError::new(ErrorCode::UnknownError, "路径包含无法显示的字符。"))
}

fn strip_ascii_suffix_ignore_case(value: &str, suffix: &str) -> String {
    if value.len() >= suffix.len()
        && value[value.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
    {
        value[..value.len() - suffix.len()].to_string()
    } else {
        value.to_string()
    }
}

pub(crate) fn current_app_bundle_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    current_app_bundle_from_exe(&exe)
}

pub(crate) fn current_app_bundle_from_exe(exe: &Path) -> Option<PathBuf> {
    let canonical_exe = exe.canonicalize().ok()?;
    let bundle = app_bundle_ancestor(&canonical_exe)?;
    let canonical_bundle = bundle.canonicalize().ok()?;
    let relative = canonical_exe.strip_prefix(&canonical_bundle).ok()?;
    if !relative.starts_with("Contents")
        || !has_extension(&canonical_bundle, "app")
        || !canonical_bundle.is_dir()
    {
        return None;
    }
    let info_plist = canonical_bundle.join("Contents").join("Info.plist");
    if !fs::metadata(&info_plist).is_ok_and(|metadata| metadata.is_file()) {
        return None;
    }
    Some(canonical_bundle)
}

fn is_current_app_bundle(candidate: &Path) -> bool {
    current_app_bundle_path().is_some_and(|own_bundle| own_bundle == candidate)
}

fn app_bundle_ancestor(path: &Path) -> Option<PathBuf> {
    path.ancestors().find_map(|ancestor| {
        if has_extension(ancestor, "app") {
            Some(ancestor.to_path_buf())
        } else {
            None
        }
    })
}

fn read_png_u32(bytes: &[u8]) -> Result<u32, AppError> {
    let raw: [u8; 4] = bytes
        .try_into()
        .map_err(|_| AppError::new(ErrorCode::InvalidImage, "文件不是有效的 PNG。"))?;
    Ok(u32::from_be_bytes(raw))
}

fn png_dimensions(bytes: &[u8]) -> Result<(u32, u32), AppError> {
    if bytes.len() < 24 || bytes[..8] != PNG_SIGNATURE || &bytes[12..16] != b"IHDR" {
        return Err(AppError::new(
            ErrorCode::InvalidImage,
            "文件不是有效的 PNG。",
        ));
    }

    let width = read_png_u32(&bytes[16..20])?;
    let height = read_png_u32(&bytes[20..24])?;
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return Err(AppError::new(
            ErrorCode::InvalidImage,
            "PNG 尺寸无效。",
        ));
    }

    Ok((width, height))
}

pub(crate) fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::with_capacity(data.len().div_ceil(3) * 4);
    let mut index = 0;

    while index + 3 <= data.len() {
        let value = ((data[index] as u32) << 16)
            | ((data[index + 1] as u32) << 8)
            | (data[index + 2] as u32);
        output.push(TABLE[((value >> 18) & 0x3F) as usize] as char);
        output.push(TABLE[((value >> 12) & 0x3F) as usize] as char);
        output.push(TABLE[((value >> 6) & 0x3F) as usize] as char);
        output.push(TABLE[(value & 0x3F) as usize] as char);
        index += 3;
    }

    let remaining = data.len() - index;
    if remaining == 1 {
        let value = (data[index] as u32) << 16;
        output.push(TABLE[((value >> 18) & 0x3F) as usize] as char);
        output.push(TABLE[((value >> 12) & 0x3F) as usize] as char);
        output.push('=');
        output.push('=');
    } else if remaining == 2 {
        let value = ((data[index] as u32) << 16) | ((data[index + 1] as u32) << 8);
        output.push(TABLE[((value >> 18) & 0x3F) as usize] as char);
        output.push(TABLE[((value >> 12) & 0x3F) as usize] as char);
        output.push(TABLE[((value >> 6) & 0x3F) as usize] as char);
        output.push('=');
    }

    output
}

#[cfg(test)]
mod tests {
    use super::*;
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
                .expect("system time should be after the unix epoch")
                .as_nanos();
            let name = format!(
                "icon-manager-p002-{}-{}-{}",
                std::process::id(),
                nanos,
                COUNTER.fetch_add(1, Ordering::Relaxed)
            );
            let path = std::env::temp_dir().join(name);
            fs::create_dir_all(&path).expect("temp directory should be created");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write_app(root: &Path, name: &str) -> PathBuf {
        let app = root.join(name);
        fs::create_dir_all(app.join("Contents")).expect("app contents should be created");
        fs::write(app.join("Contents").join("Info.plist"), b"<plist></plist>")
            .expect("Info.plist should be written");
        app
    }

    #[test]
    fn accepts_app_bundle_and_returns_canonical_path() {
        let temp = TempDir::new();
        let app = write_app(temp.path(), "Sample App.app");

        let selected = inspect_app_path(&app).expect("valid app should be accepted");

        assert_eq!(selected.name, "Sample App");
        assert_eq!(selected.path, app.canonicalize().unwrap().to_str().unwrap());
    }

    #[test]
    fn accepts_real_system_app_when_present() {
        let candidates = [
            Path::new("/System/Applications/TextEdit.app"),
            Path::new("/System/Applications/Calculator.app"),
        ];
        let Some(app) = candidates.iter().find(|path| path.is_dir()) else {
            return;
        };

        let selected = inspect_app_path(app).expect("system app should be accepted");

        assert!(selected.path.ends_with(".app"));
        assert!(!selected.name.is_empty());
    }

    #[test]
    fn accepts_app_symlink_and_uses_target_path() {
        let temp = TempDir::new();
        let app = write_app(temp.path(), "Linked.app");
        let link = temp.path().join("Alias.app");
        std::os::unix::fs::symlink(&app, &link).expect("symlink should be created");

        let selected = inspect_app_path(&link).expect("symlink to an app should be accepted");

        assert_eq!(selected.path, app.canonicalize().unwrap().to_str().unwrap());
        assert_eq!(selected.name, "Linked");
    }

    #[test]
    fn rejects_missing_invalid_and_incomplete_apps() {
        let temp = TempDir::new();
        let missing = temp.path().join("Missing.app");
        let file_app = temp.path().join("File.app");
        let plain_dir = temp.path().join("Plain.app");
        let nested = write_app(temp.path(), "Nested.app").join("Contents");
        fs::write(&file_app, b"not an app").unwrap();
        fs::create_dir(&plain_dir).unwrap();

        assert_eq!(
            inspect_app_path(&missing).unwrap_err().code,
            ErrorCode::TargetNotFound
        );
        assert_eq!(
            inspect_app_path(Path::new("Relative.app"))
                .unwrap_err()
                .code,
            ErrorCode::InvalidApp
        );
        assert_eq!(
            inspect_app_path(&file_app).unwrap_err().code,
            ErrorCode::InvalidApp
        );
        assert_eq!(
            inspect_app_path(&plain_dir).unwrap_err().code,
            ErrorCode::InvalidApp
        );
        assert_eq!(
            inspect_app_path(&nested).unwrap_err().code,
            ErrorCode::InvalidApp
        );
        assert_eq!(
            inspect_app_path(Path::new("/usr/bin/true"))
                .unwrap_err()
                .code,
            ErrorCode::InvalidApp
        );
    }

    #[test]
    fn accepts_real_png_and_project_icon() {
        let temp = TempDir::new();
        let png = temp.path().join("icon.PNG");
        fs::write(&png, TINY_PNG).unwrap();

        let selected = inspect_png_path(&png).expect("png should be accepted");

        assert_eq!(selected.width, 1);
        assert_eq!(selected.height, 1);
        assert_eq!(selected.size_bytes, TINY_PNG.len() as u64);
        assert!(
            selected
                .preview_data_url
                .starts_with("data:image/png;base64,")
        );

        let project_icon = Path::new(env!("CARGO_MANIFEST_DIR")).join("icons/32x32.png");
        let project = inspect_png_path(&project_icon).expect("project icon should be a png");
        assert_eq!(project.width, 32);
        assert_eq!(project.height, 32);
    }

    #[test]
    fn rejects_invalid_png_paths_without_returning_file_bytes() {
        let temp = TempDir::new();
        let text = temp.path().join("notes.png");
        let empty = temp.path().join("empty.png");
        let directory = temp.path().join("folder.png");
        fs::write(&text, b"hello").unwrap();
        fs::write(&empty, b"").unwrap();
        fs::create_dir(&directory).unwrap();

        let text_error = inspect_png_path(&text).unwrap_err();
        assert_eq!(text_error.code, ErrorCode::InvalidImage);
        assert!(!text_error.message.contains("hello"));

        assert_eq!(
            inspect_png_path(&empty).unwrap_err().code,
            ErrorCode::InvalidImage
        );
        assert_eq!(
            inspect_png_path(&directory).unwrap_err().code,
            ErrorCode::InvalidImage
        );
        assert_eq!(
            inspect_png_path(&temp.path().join("missing.png"))
                .unwrap_err()
                .code,
            ErrorCode::TargetNotFound
        );
        assert_eq!(
            inspect_png_path(Path::new("relative.png"))
                .unwrap_err()
                .code,
            ErrorCode::InvalidImage
        );
        assert_eq!(
            inspect_png_path(Path::new("/etc/passwd")).unwrap_err().code,
            ErrorCode::InvalidImage
        );
    }

    #[cfg(unix)]
    #[test]
    fn rejects_unreadable_png() {
        use std::os::unix::fs::PermissionsExt;

        let temp = TempDir::new();
        let png = temp.path().join("locked.png");
        fs::write(&png, TINY_PNG).unwrap();
        fs::set_permissions(&png, fs::Permissions::from_mode(0o000)).unwrap();

        let result = inspect_png_path(&png);
        fs::set_permissions(&png, fs::Permissions::from_mode(0o644)).unwrap();

        assert_eq!(result.unwrap_err().code, ErrorCode::PermissionDenied);
    }

    #[test]
    fn resolves_current_app_bundle_only_for_valid_packaged_executable() {
        let temp = TempDir::new();
        let app = write_app(temp.path(), "Icon Manager.app");
        let macos = app.join("Contents").join("MacOS");
        fs::create_dir_all(&macos).unwrap();
        let exe = macos.join("icon-manager");
        fs::write(&exe, b"bin").unwrap();

        let resolved = current_app_bundle_from_exe(&exe).expect("packaged exe should resolve .app");
        assert_eq!(resolved, app.canonicalize().unwrap());

        let dev_bin = temp.path().join("target/debug/icon-manager");
        fs::create_dir_all(dev_bin.parent().unwrap()).unwrap();
        fs::write(&dev_bin, b"bin").unwrap();
        assert!(current_app_bundle_from_exe(&dev_bin).is_none());

        let no_plist_app = temp.path().join("Broken.app");
        let broken_macos = no_plist_app.join("Contents").join("MacOS");
        fs::create_dir_all(&broken_macos).unwrap();
        let broken_exe = broken_macos.join("icon-manager");
        fs::write(&broken_exe, b"bin").unwrap();
        assert!(current_app_bundle_from_exe(&broken_exe).is_none());

        let outside_contents = app.join("Resources");
        fs::create_dir_all(&outside_contents).unwrap();
        let helper = outside_contents.join("helper");
        fs::write(&helper, b"bin").unwrap();
        assert!(current_app_bundle_from_exe(&helper).is_none());
    }

    #[test]
    fn encodes_base64() {
        assert_eq!(base64_encode(b"hello"), "aGVsbG8=");
    }
}
