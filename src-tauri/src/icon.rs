use std::fs;
use std::path::Path;
use std::sync::Mutex;

#[cfg(not(test))]
use dispatch2::run_on_main;
#[cfg(not(test))]
use objc2::MainThreadMarker;
use objc2::AnyThread;
#[cfg(not(test))]
use objc2_app_kit::NSApplication;
use objc2_app_kit::{NSImage, NSWorkspace, NSWorkspaceIconCreationOptions};
use objc2_foundation::{NSData, NSString};
use serde::Serialize;

use crate::error::{AppError, ErrorCode};
use crate::selection::{
    base64_encode, inspect_app_path, inspect_icon_path, inspect_self_app_path, validate_icon_magic,
};
use crate::thumbnail::{
    THUMBNAIL_SIZE, faithful_preview_from_bytes, faithful_preview_from_nsimage,
    thumbnail_png_from_bytes, thumbnail_png_from_nsimage,
};

static ICON_APPLY_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IconApplyResult {
    pub success: bool,
    pub code: String,
    pub message: String,
}

struct PreparedIcon {
    app_path: String,
    app_name: String,
    bytes: Vec<u8>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IconFilePreview {
    pub file_name: String,
    pub preview_data_url: String,
    pub width: usize,
    pub height: usize,
    pub low_resolution: bool,
}

#[tauri::command]
pub fn inspect_icon(path: String) -> Result<IconFilePreview, AppError> {
    let inspected = inspect_icon_path(Path::new(&path))?;
    let bytes = fs::read(&inspected.path)
        .map_err(|error| AppError::new(ErrorCode::UnknownError, format!("无法读取该图标文件：{error}")))?;
    if bytes.len() as u64 != inspected.size_bytes {
        return Err(invalid_image("图标文件在读取时发生了变化，请重新选择。"));
    }
    decode_source_icon_bytes(inspected.format, &bytes)?;
    let preview = faithful_preview_from_bytes(&bytes, THUMBNAIL_SIZE)?;
    let longest = preview.original_width.max(preview.original_height);
    Ok(IconFilePreview {
        file_name: inspected.file_name,
        preview_data_url: format!(
            "data:image/png;base64,{}",
            base64_encode(&preview.png_bytes)
        ),
        width: preview.original_width,
        height: preview.original_height,
        low_resolution: longest < 512,
    })
}

pub(crate) fn apply_validated_icon(
    app_path: &str,
    png_bytes: Vec<u8>,
) -> Result<IconApplyResult, AppError> {
    let _guard = ICON_APPLY_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let app = inspect_app_path(Path::new(app_path))?;
    if let Err(error) = decode_icon_bytes(&png_bytes) {
        return Err(invalid_image(&error.message));
    }
    let prepared = PreparedIcon {
        app_path: app.path,
        app_name: app.name,
        bytes: png_bytes,
    };
    // Unit tests have no main run loop, so dispatch_sync to the main queue would wait forever.
    // The app process does run the main loop, and AppKit icon changes stay on that thread.
    #[cfg(test)]
    {
        replace_icon_on_main(prepared)
    }
    #[cfg(not(test))]
    {
        run_on_main(move |_marker| replace_icon_on_main(prepared))
    }
}

pub(crate) fn clear_custom_icon(app_path: &str) -> Result<IconApplyResult, AppError> {
    let _guard = ICON_APPLY_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let app = inspect_app_path(Path::new(app_path))?;
    #[cfg(test)]
    {
        clear_icon_on_main(app.path, app.name)
    }
    #[cfg(not(test))]
    {
        let path = app.path;
        let name = app.name;
        run_on_main(move |_marker| clear_icon_on_main(path, name))
    }
}

pub(crate) fn system_icon_png(app_path: &str) -> Result<Vec<u8>, AppError> {
    system_icon_png_inner(app_path, false)
}

pub(crate) fn faithful_system_icon_png(app_path: &str) -> Result<Vec<u8>, AppError> {
    system_icon_png_inner(app_path, true)
}

fn system_icon_png_inner(app_path: &str, faithful: bool) -> Result<Vec<u8>, AppError> {
    let app = inspect_app_path(Path::new(app_path))?;
    #[cfg(test)]
    {
        system_icon_png_on_main(app.path, faithful)
    }
    #[cfg(not(test))]
    {
        run_on_main(move |_marker| system_icon_png_on_main(app.path, faithful))
    }
}

pub(crate) fn apply_self_icon(
    self_app_path: &Path,
    icon_bytes: Vec<u8>,
) -> Result<IconApplyResult, AppError> {
    let _guard = ICON_APPLY_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let app = inspect_self_app_path(self_app_path)?;
    if let Err(error) = decode_icon_bytes(&icon_bytes) {
        return Err(invalid_image(&error.message));
    }
    let prepared = PreparedIcon {
        app_path: app.path,
        app_name: app.name,
        bytes: icon_bytes,
    };
    #[cfg(test)]
    {
        replace_icon_on_main(prepared)
    }
    #[cfg(not(test))]
    {
        run_on_main(move |mtm| replace_self_icon_on_main(prepared, mtm))
    }
}

pub(crate) fn clear_self_icon(self_app_path: &Path) -> Result<IconApplyResult, AppError> {
    let _guard = ICON_APPLY_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let app = inspect_self_app_path(self_app_path)?;
    #[cfg(test)]
    {
        clear_icon_on_main(app.path, app.name)
    }
    #[cfg(not(test))]
    {
        let path = app.path;
        let name = app.name;
        run_on_main(move |mtm| clear_self_icon_on_main(path, name, mtm))
    }
}

pub(crate) fn self_system_icon_png(self_app_path: &Path) -> Result<Vec<u8>, AppError> {
    self_system_icon_png_inner(self_app_path, false)
}

pub(crate) fn faithful_self_system_icon_png(self_app_path: &Path) -> Result<Vec<u8>, AppError> {
    self_system_icon_png_inner(self_app_path, true)
}

fn self_system_icon_png_inner(self_app_path: &Path, faithful: bool) -> Result<Vec<u8>, AppError> {
    let app = inspect_self_app_path(self_app_path)?;
    #[cfg(test)]
    {
        system_icon_png_on_main(app.path, faithful)
    }
    #[cfg(not(test))]
    {
        run_on_main(move |_marker| system_icon_png_on_main(app.path, faithful))
    }
}

pub(crate) fn sync_runtime_app_icon(icon_bytes: &[u8]) -> Result<(), AppError> {
    if let Err(error) = decode_icon_bytes(icon_bytes) {
        return Err(invalid_image(&error.message));
    }
    #[cfg(test)]
    {
        Ok(())
    }
    #[cfg(not(test))]
    {
        let bytes = icon_bytes.to_vec();
        run_on_main(move |mtm| set_runtime_app_icon_on_main(&bytes, mtm))
    }
}

fn system_icon_png_on_main(app_path: String, faithful: bool) -> Result<Vec<u8>, AppError> {
    let image = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(&app_path));
    let encoded = if faithful {
        faithful_preview_from_nsimage(&image, THUMBNAIL_SIZE)
    } else {
        thumbnail_png_from_nsimage(&image)
    };
    encoded.map_err(|_| AppError::new(ErrorCode::NativeApiFailed, "无法读取应用的系统图标。"))
}

pub(crate) fn decode_png_bytes(bytes: &[u8]) -> Result<(), AppError> {
    decode_image(
        bytes,
        "系统无法解码这张 PNG。",
        "系统无法读取这张 PNG 的尺寸。",
    )
}

pub(crate) fn decode_icon_bytes(bytes: &[u8]) -> Result<(), AppError> {
    if is_png(bytes) {
        return decode_png_bytes(bytes);
    }
    if bytes.len() >= 8 && bytes.starts_with(b"icns") {
        return decode_image(
            bytes,
            "系统无法解码这个 ICNS 图标。",
            "系统无法读取这个 ICNS 图标的尺寸。",
        );
    }
    Err(AppError::new(
        ErrorCode::InvalidImage,
        "请选择 PNG 或 ICNS 图标。",
    ))
}

pub(crate) fn decode_source_icon_bytes(format: &str, bytes: &[u8]) -> Result<(), AppError> {
    validate_icon_magic(format, bytes)?;
    match format {
        "png" | "icns" => decode_icon_bytes(bytes),
        _ => decode_image(
            bytes,
            "系统无法解码这张图片。",
            "系统无法读取这张图片的尺寸。",
        ),
    }
}

pub(crate) fn preview_png_bytes(bytes: &[u8]) -> Result<Vec<u8>, AppError> {
    decode_icon_bytes(bytes)?;
    thumbnail_png_from_bytes(bytes)
}

fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A])
}

fn decode_image(bytes: &[u8], invalid: &str, no_size: &str) -> Result<(), AppError> {
    let data = NSData::with_bytes(bytes);
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
        return Err(AppError::new(ErrorCode::InvalidImage, invalid));
    };
    if !image.isValid() {
        return Err(AppError::new(ErrorCode::InvalidImage, invalid));
    }
    let size = image.size();
    if size.width <= 0.0 || size.height <= 0.0 {
        return Err(AppError::new(ErrorCode::InvalidImage, no_size));
    }
    Ok(())
}

fn replace_icon_on_main(prepared: PreparedIcon) -> Result<IconApplyResult, AppError> {
    if let Err(error) = decode_icon_bytes(&prepared.bytes) {
        return Err(invalid_image(&error.message));
    }
    let data = NSData::with_bytes(&prepared.bytes);
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
        return Err(invalid_image("系统无法解码这个图标。"));
    };

    let applied = NSWorkspace::sharedWorkspace().setIcon_forFile_options(
        Some(&image),
        &NSString::from_str(&prepared.app_path),
        NSWorkspaceIconCreationOptions::empty(),
    );

    if !applied {
        return Err(AppError::new(
            ErrorCode::NativeApiFailed,
            "系统接口返回失败，没有替换图标；接口未提供具体原因。请检查目标应用的写入权限，以及「系统设置 → 隐私与安全性 → App 管理」中是否允许 Icon Manager，然后重试。",
        ));
    }

    Ok(IconApplyResult {
        success: true,
        code: "OK".to_string(),
        message: format!(
            "已替换「{}」的图标。Finder 或 Dock 可能不会马上更新。",
            prepared.app_name
        ),
    })
}

fn clear_icon_on_main(app_path: String, app_name: String) -> Result<IconApplyResult, AppError> {
    let cleared = NSWorkspace::sharedWorkspace().setIcon_forFile_options(
        None,
        &NSString::from_str(&app_path),
        NSWorkspaceIconCreationOptions::empty(),
    );
    if !cleared {
        return Err(AppError::new(
            ErrorCode::NativeApiFailed,
            "系统接口返回失败，没有恢复默认图标；接口未提供具体原因。请检查目标应用的写入权限，以及「系统设置 → 隐私与安全性 → App 管理」中是否允许 Icon Manager，然后重试。",
        ));
    }
    Ok(IconApplyResult {
        success: true,
        code: "OK".to_string(),
        message: format!(
            "已清除「{app_name}」的自定义图标。Finder 或程序坞可能不会马上更新。这不会恢复你在使用本工具之前手动设置的其他图标，已保存的图标仍在。"
        ),
    })
}

#[cfg(not(test))]
fn replace_self_icon_on_main(
    prepared: PreparedIcon,
    mtm: MainThreadMarker,
) -> Result<IconApplyResult, AppError> {
    if let Err(error) = decode_icon_bytes(&prepared.bytes) {
        return Err(invalid_image(&error.message));
    }
    let data = NSData::with_bytes(&prepared.bytes);
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
        return Err(invalid_image("系统无法解码这个图标。"));
    };

    let applied = NSWorkspace::sharedWorkspace().setIcon_forFile_options(
        Some(&image),
        &NSString::from_str(&prepared.app_path),
        NSWorkspaceIconCreationOptions::empty(),
    );

    if !applied {
        return Err(AppError::new(
            ErrorCode::NativeApiFailed,
            "系统接口返回失败，没有替换图标；接口未提供具体原因。请检查目标应用的写入权限，以及「系统设置 → 隐私与安全性 → App 管理」中是否允许 Icon Manager，然后重试。",
        ));
    }

    // SAFETY: Running on the main thread with a freshly decoded, valid NSImage.
    unsafe {
        NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image));
    }

    Ok(IconApplyResult {
        success: true,
        code: "OK".to_string(),
        message: format!(
            "已替换「{}」的图标，并同步更新运行中的程序坞与 Cmd+Tab 图标。",
            prepared.app_name
        ),
    })
}

#[cfg(not(test))]
fn clear_self_icon_on_main(
    app_path: String,
    app_name: String,
    mtm: MainThreadMarker,
) -> Result<IconApplyResult, AppError> {
    let cleared = NSWorkspace::sharedWorkspace().setIcon_forFile_options(
        None,
        &NSString::from_str(&app_path),
        NSWorkspaceIconCreationOptions::empty(),
    );
    if !cleared {
        return Err(AppError::new(
            ErrorCode::NativeApiFailed,
            "系统接口返回失败，没有恢复默认图标；接口未提供具体原因。请检查目标应用的写入权限，以及「系统设置 → 隐私与安全性 → App 管理」中是否允许 Icon Manager，然后重试。",
        ));
    }

    // SAFETY: Running on the main thread; passing None restores the bundle's default icon.
    unsafe {
        NSApplication::sharedApplication(mtm).setApplicationIconImage(None);
    }

    Ok(IconApplyResult {
        success: true,
        code: "OK".to_string(),
        message: format!(
            "已清除「{app_name}」的自定义图标，并恢复默认应用图标。已保存的图标素材仍在。"
        ),
    })
}

#[cfg(not(test))]
fn set_runtime_app_icon_on_main(bytes: &[u8], mtm: MainThreadMarker) -> Result<(), AppError> {
    let data = NSData::with_bytes(bytes);
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
        return Err(invalid_image("系统无法解码这个图标。"));
    };
    if !image.isValid() {
        return Err(invalid_image("系统无法解码这个图标。"));
    }
    // SAFETY: Running on the main thread with a valid NSImage.
    unsafe {
        NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image));
    }
    Ok(())
}

fn invalid_image(message: &str) -> AppError {
    AppError::new(ErrorCode::InvalidImage, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorCode;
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
                .expect("system time should be after the unix epoch")
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "icon-manager-p003-{}-{}-{}",
                std::process::id(),
                nanos,
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).expect("temp directory should be created");
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write_app(root: &Path) -> std::path::PathBuf {
        let app = root.join("Sample.app");
        fs::create_dir_all(app.join("Contents")).unwrap();
        fs::write(app.join("Contents").join("Info.plist"), b"<plist></plist>").unwrap();
        app
    }

    #[test]
    fn rejects_invalid_targets_before_native_call() {
        let temp = TempDir::new();
        let missing_app = apply_validated_icon(
            temp.0.join("Missing.app").to_str().unwrap(),
            TINY_PNG.to_vec(),
        )
        .expect_err("missing app should fail");
        assert_eq!(missing_app.code, ErrorCode::TargetNotFound);

        let app = write_app(&temp.0);
        let bad_png = apply_validated_icon(app.to_str().unwrap(), b"hello".to_vec())
            .expect_err("non-png should fail");
        assert_eq!(bad_png.code, ErrorCode::InvalidImage);
        assert!(!bad_png.message.contains("hello"));
    }

    #[test]
    fn replaces_icon_of_temporary_app_without_changing_info_plist() {
        let temp = TempDir::new();
        let app = write_app(&temp.0);
        let png = temp.0.join("icon.png");
        fs::write(&png, TINY_PNG).unwrap();
        let plist_path = app.join("Contents").join("Info.plist");
        let plist_before = fs::read(&plist_path).unwrap();

        let result = apply_validated_icon(app.to_str().unwrap(), TINY_PNG.to_vec())
            .expect("native icon call should return a structured result");

        assert!(result.success, "{}", result.message);
        assert_eq!(result.code, "OK");
        assert_eq!(fs::read(&plist_path).unwrap(), plist_before);
    }
}
