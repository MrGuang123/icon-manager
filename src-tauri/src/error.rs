use serde::Serialize;

use crate::model::ConfigError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    InvalidApp,
    InvalidImage,
    TargetNotFound,
    PermissionDenied,
    NativeApiFailed,
    ConfigInvalid,
    ConfigUnsupported,
    DuplicateApp,
    OrderChanged,
    Busy,
    DockWindowError,
    DockTargetInvalid,
    DockOpenFailed,
    DockQuitFailed,
    DockMatchUnknown,
    DockActivationFailed,
    UnknownError,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidApp => "INVALID_APP",
            Self::InvalidImage => "INVALID_IMAGE",
            Self::TargetNotFound => "TARGET_NOT_FOUND",
            Self::PermissionDenied => "PERMISSION_DENIED",
            Self::NativeApiFailed => "NATIVE_API_FAILED",
            Self::ConfigInvalid => "CONFIG_INVALID",
            Self::ConfigUnsupported => "CONFIG_UNSUPPORTED",
            Self::DuplicateApp => "DUPLICATE_APP",
            Self::OrderChanged => "ORDER_CHANGED",
            Self::Busy => "BUSY",
            Self::DockWindowError => "DOCK_WINDOW_ERROR",
            Self::DockTargetInvalid => "DOCK_TARGET_INVALID",
            Self::DockOpenFailed => "DOCK_OPEN_FAILED",
            Self::DockQuitFailed => "DOCK_QUIT_FAILED",
            Self::DockMatchUnknown => "DOCK_MATCH_UNKNOWN",
            Self::DockActivationFailed => "DOCK_ACTIVATION_FAILED",
            Self::UnknownError => "UNKNOWN_ERROR",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
}

impl AppError {
    pub(crate) fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl From<ConfigError> for AppError {
    fn from(error: ConfigError) -> Self {
        let code = match error {
            ConfigError::UnsupportedVersion { .. } => ErrorCode::ConfigUnsupported,
            ConfigError::Invalid(_) => ErrorCode::ConfigInvalid,
        };
        Self::new(code, error.message())
    }
}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        Self::new(ErrorCode::UnknownError, format!("无法访问本地配置：{error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_codes_serialize_to_expected_strings() {
        let cases = [
            (ErrorCode::InvalidApp, "INVALID_APP"),
            (ErrorCode::InvalidImage, "INVALID_IMAGE"),
            (ErrorCode::TargetNotFound, "TARGET_NOT_FOUND"),
            (ErrorCode::PermissionDenied, "PERMISSION_DENIED"),
            (ErrorCode::NativeApiFailed, "NATIVE_API_FAILED"),
            (ErrorCode::ConfigInvalid, "CONFIG_INVALID"),
            (ErrorCode::ConfigUnsupported, "CONFIG_UNSUPPORTED"),
            (ErrorCode::DuplicateApp, "DUPLICATE_APP"),
            (ErrorCode::OrderChanged, "ORDER_CHANGED"),
            (ErrorCode::Busy, "BUSY"),
            (ErrorCode::DockWindowError, "DOCK_WINDOW_ERROR"),
            (ErrorCode::DockTargetInvalid, "DOCK_TARGET_INVALID"),
            (ErrorCode::DockOpenFailed, "DOCK_OPEN_FAILED"),
            (ErrorCode::DockQuitFailed, "DOCK_QUIT_FAILED"),
            (ErrorCode::DockMatchUnknown, "DOCK_MATCH_UNKNOWN"),
            (ErrorCode::DockActivationFailed, "DOCK_ACTIVATION_FAILED"),
            (ErrorCode::UnknownError, "UNKNOWN_ERROR"),
        ];
        for (code, expected) in cases {
            assert_eq!(code.as_str(), expected);
            let json = serde_json::to_value(AppError::new(code, "test")).unwrap();
            assert_eq!(json["code"], expected);
            assert_eq!(json["message"], "test");
        }
    }
}
