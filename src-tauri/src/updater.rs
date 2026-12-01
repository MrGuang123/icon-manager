#[cfg(target_os = "macos")]
use objc2_app_kit::NSWorkspace;
#[cfg(target_os = "macos")]
use objc2_foundation::{NSString, NSURL};
use serde::Serialize;
use tauri::AppHandle;

use crate::error::{AppError, ErrorCode};

pub const GITHUB_RELEASES_URL: &str = "https://github.com/MrGuang123/icon-manager/releases";
const PUBKEY_PLACEHOLDER: &str = "<TAURI_UPDATER_PUBKEY>";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdaterInfo {
    pub current_version: String,
    pub releases_url: String,
    pub updater_configured: bool,
}

pub(crate) fn is_valid_pubkey_configured(raw: Option<&str>) -> bool {
    let Some(value) = raw.map(str::trim) else {
        return false;
    };
    !value.is_empty()
        && value != PUBKEY_PLACEHOLDER
        && !value.contains('<')
        && !value.contains('>')
        && value.len() >= 32
}

pub(crate) fn validate_release_url(url: &str) -> Result<&str, AppError> {
    if url == GITHUB_RELEASES_URL && url.starts_with("https://github.com/") {
        Ok(url)
    } else {
        Err(AppError::new(
            ErrorCode::InvalidApp,
            "打开发布页失败：目标地址不受信任。",
        ))
    }
}

#[tauri::command]
pub fn get_updater_info(app: AppHandle) -> UpdaterInfo {
    let pubkey = app
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|value| value.get("pubkey"))
        .and_then(|value| value.as_str());

    UpdaterInfo {
        current_version: app.package_info().version.to_string(),
        releases_url: GITHUB_RELEASES_URL.to_string(),
        updater_configured: is_valid_pubkey_configured(pubkey),
    }
}

#[tauri::command]
pub fn open_release_page() -> Result<(), AppError> {
    let target = validate_release_url(GITHUB_RELEASES_URL)?;
    #[cfg(target_os = "macos")]
    {
        let url_string = NSString::from_str(target);
        let ns_url = NSURL::URLWithString(&url_string).ok_or_else(|| {
            AppError::new(ErrorCode::UnknownError, "无法构造 GitHub Releases 地址。")
        })?;
        let opened = NSWorkspace::sharedWorkspace().openURL(&ns_url);
        if !opened {
            return Err(AppError::new(
                ErrorCode::UnknownError,
                "未能调用默认浏览器打开 GitHub Releases 页面。",
            ));
        }
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = target;
        Err(AppError::new(
            ErrorCode::InvalidApp,
            "当前平台不支持打开默认浏览器。",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pubkey_configuration_detection_rejects_empty_and_placeholders() {
        assert!(!is_valid_pubkey_configured(None));
        assert!(!is_valid_pubkey_configured(Some("")));
        assert!(!is_valid_pubkey_configured(Some("   ")));
        assert!(!is_valid_pubkey_configured(Some(PUBKEY_PLACEHOLDER)));
        assert!(!is_valid_pubkey_configured(Some("prefix-<TAURI_UPDATER_PUBKEY>")));
        assert!(!is_valid_pubkey_configured(Some("too-short-key")));
        assert!(is_valid_pubkey_configured(Some(
            "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDAxMjM0NTY3ODlBQkNERUY="
        )));
    }

    #[test]
    fn release_url_validation_allows_only_configured_github_releases() {
        assert_eq!(validate_release_url(GITHUB_RELEASES_URL), Ok(GITHUB_RELEASES_URL));
        assert!(validate_release_url("https://example.com/releases").is_err());
        assert!(validate_release_url("http://github.com/MrGuang123/icon-manager/releases").is_err());
        assert!(validate_release_url("file:///Applications/Icon%20Manager.app").is_err());
        assert!(validate_release_url("").is_err());
    }
}
