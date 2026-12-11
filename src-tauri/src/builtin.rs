use std::fs;
use std::path::{Path, PathBuf};

use crate::catalog::{FINDER_BUNDLE_ID, SELF_BUNDLE_ID};
use crate::error::{AppError, ErrorCode};

/// Bundle identifiers verified from the installed apps on this machine.
const BUNDLE_DIRECTORIES: &[(&str, &str)] = &[
    ("com.openai.codex", "GPT"),
    ("com.anthropic.claudefordesktop", "claude"),
    ("com.deepseek.dsh", "dsh"),
    ("dev.herdr.app", "herdr图标"),
    ("com.tencent.xinWeChat", "微信"),
    ("com.todesktop.230313mzl4w4u92", "cursor"),
    ("com.googlecode.iterm2", "iterm2"),
    ("net.kovidgoyal.kitty", "kitty"),
    ("com.google.antigravity", "antigravity"),
    (FINDER_BUNDLE_ID, "finder"),
    (SELF_BUNDLE_ID, "icon-manager"),
];

pub(crate) struct BuiltinFile {
    pub name: String,
    pub path: PathBuf,
    pub format: &'static str,
}

pub(crate) fn matching_icons(root: &Path, bundle_id: &str) -> Result<Vec<BuiltinFile>, AppError> {
    let Some(directory_name) = BUNDLE_DIRECTORIES
        .iter()
        .find(|(bundle, _)| *bundle == bundle_id)
        .map(|(_, directory)| *directory)
    else {
        return Ok(Vec::new());
    };
    let root = root
        .canonicalize()
        .map_err(|_| AppError::new(ErrorCode::InvalidImage, "内置图标目录无效。"))?;
    let directory = root.join(directory_name);
    if !directory.exists() {
        return Ok(Vec::new());
    }
    let directory = directory
        .canonicalize()
        .map_err(|_| AppError::new(ErrorCode::InvalidImage, "内置图标目录无效。"))?;
    if !directory.starts_with(&root) {
        return Err(AppError::new(ErrorCode::InvalidImage, "内置图标目录无效。"));
    }

    let mut files = Vec::new();
    for entry in fs::read_dir(&directory)
        .map_err(|_| AppError::new(ErrorCode::InvalidImage, "无法读取内置图标。"))?
    {
        let entry = entry.map_err(|_| AppError::new(ErrorCode::InvalidImage, "无法读取内置图标。"))?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)
            .map_err(|_| AppError::new(ErrorCode::InvalidImage, "无法读取内置图标。"))?;
        if !metadata.file_type().is_file() {
            continue;
        }
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if file_name.starts_with('.') {
            continue;
        }
        let Some(format) = icon_format(file_name) else {
            continue;
        };
        let canonical = path
            .canonicalize()
            .map_err(|_| AppError::new(ErrorCode::InvalidImage, "无法读取内置图标。"))?;
        if !canonical.starts_with(&directory) {
            return Err(AppError::new(ErrorCode::InvalidImage, "内置图标路径无效。"));
        }
        files.push(BuiltinFile {
            name: display_name(file_name),
            path: canonical,
            format,
        });
    }
    files.sort_by(|left, right| left.path.file_name().cmp(&right.path.file_name()));
    Ok(files)
}

fn icon_format(file_name: &str) -> Option<&'static str> {
    let extension = file_name.rsplit_once('.')?.1;
    if extension.eq_ignore_ascii_case("png") {
        Some("png")
    } else if extension.eq_ignore_ascii_case("icns") {
        Some("icns")
    } else {
        None
    }
}

fn display_name(file_name: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn matches_only_the_verified_directory_and_icon_files() {
        let root = std::env::temp_dir().join(format!("builtin-icons-{}", uuid::Uuid::new_v4()));
        let kitty = root.join("kitty");
        fs::create_dir_all(&kitty).unwrap();
        fs::write(kitty.join("b.png"), b"png").unwrap();
        fs::write(kitty.join("a.icns"), b"icns").unwrap();
        fs::write(kitty.join("notes.txt"), b"text").unwrap();
        fs::write(kitty.join(".hidden.png"), b"hidden").unwrap();
        symlink(kitty.join("b.png"), kitty.join("link.png")).unwrap();
        fs::create_dir_all(root.join("GPT")).unwrap();
        fs::write(root.join("GPT").join("other.png"), b"other").unwrap();

        let matched = matching_icons(&root, "net.kovidgoyal.kitty").unwrap();
        let names: Vec<_> = matched
            .iter()
            .map(|file| file.path.file_name().unwrap().to_str().unwrap())
            .collect();
        assert_eq!(names, vec!["a.icns", "b.png"]);
        assert!(
            matching_icons(&root, "com.cmuxterm.app")
                .unwrap()
                .is_empty()
        );
        assert_eq!(matching_icons(&root, "com.openai.codex").unwrap().len(), 1);
        fs::create_dir_all(root.join("antigravity")).unwrap();
        fs::write(root.join("antigravity").join("ag.png"), b"png").unwrap();
        assert_eq!(
            matching_icons(&root, "com.google.antigravity")
                .unwrap()
                .len(),
            1
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn bundled_resources_match_every_registered_app_with_expected_pngs() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/builtin-icons");
        for (bundle_id, _) in BUNDLE_DIRECTORIES {
            let matched = matching_icons(&root, bundle_id).unwrap();
            let expected = if *bundle_id == SELF_BUNDLE_ID {
                11
            } else {
                7
            };
            assert_eq!(
                matched.len(),
                expected,
                "expected {expected} builtin icons for {bundle_id}, got {}",
                matched.len()
            );
            assert!(
                matched.iter().all(|file| file.format == "png"),
                "expected all builtin icons for {bundle_id} to be PNG"
            );
        }
    }
}
