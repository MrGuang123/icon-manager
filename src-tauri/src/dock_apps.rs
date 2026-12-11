use std::ffi::c_void;
use std::path::{Path, PathBuf};

use block2::RcBlock;
use objc2::rc::{Allocated, Retained, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject, NSObjectProtocol};
use objc2::{AnyThread, DefinedClass, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplicationActivationOptions, NSRunningApplication, NSWorkspace, NSWorkspaceOpenConfiguration,
};
use objc2_foundation::{
    NSDictionary, NSError, NSKeyValueObservingOptions, NSObject,
    NSObjectNSKeyValueObserverRegistration, NSString, NSURL, ns_string,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::catalog::describe_app;
use crate::error::{AppError, ErrorCode};
use crate::model::AppEntry;
use crate::storage::IconStore;

const RUNNING_CHANGED: &str = "dock-running-changed";

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = AppHandle]
    struct RunningObserver;

    unsafe impl NSObjectProtocol for RunningObserver {}

    impl RunningObserver {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn running_changed(
            &self,
            _key_path: Option<&NSString>,
            _object: Option<&AnyObject>,
            _change: Option<&NSDictionary>,
            _context: *mut c_void,
        ) {
            let _ = self.ivars().emit_to("dock", RUNNING_CHANGED, ());
        }
    }
);

struct RunningObservation {
    workspace: Retained<NSWorkspace>,
    observer: Retained<RunningObserver>,
}

impl Drop for RunningObservation {
    fn drop(&mut self) {
        // Only the registration made in observe_running_apps is removed here.
        unsafe {
            self.workspace
                .removeObserver_forKeyPath(&self.observer, ns_string!("runningApplications"));
        }
    }
}

thread_local! {
    static RUNNING_OBSERVATION: std::cell::RefCell<Option<RunningObservation>> = const { std::cell::RefCell::new(None) };
}

pub fn observe_running_apps(app: &AppHandle) {
    let workspace = NSWorkspace::sharedWorkspace();
    // NSObject's initializer completes construction of our observer with its Rust ivars.
    let observer: Retained<RunningObserver> =
        unsafe { msg_send![super(RunningObserver::alloc().set_ivars(app.clone())), init] };
    // AppKit documents runningApplications as observable. Keep the observer alive
    // on the app thread for as long as that registration is in use.
    unsafe {
        workspace.addObserver_forKeyPath_options_context(
            &observer,
            ns_string!("runningApplications"),
            NSKeyValueObservingOptions::empty(),
            std::ptr::null_mut(),
        );
    }
    RUNNING_OBSERVATION.replace(Some(RunningObservation {
        workspace,
        observer,
    }));
}

#[derive(Debug)]
struct RunningIdentity {
    path: Option<PathBuf>,
    bundle_id: Option<String>,
}

fn running_path(app: &NSRunningApplication) -> Option<PathBuf> {
    let url = app.bundleURL()?;
    if !url.isFileURL() {
        return None;
    }
    let path = PathBuf::from(url.path()?.to_string());
    path.canonicalize().ok()
}

fn running_snapshot(
    workspace: &NSWorkspace,
) -> Vec<(RunningIdentity, Retained<NSRunningApplication>)> {
    workspace
        .runningApplications()
        .iter()
        .filter(|app| !app.isTerminated())
        .map(|app| {
            let identity = RunningIdentity {
                path: running_path(&app),
                bundle_id: app.bundleIdentifier().map(|id| id.to_string()),
            };
            (identity, app)
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Match {
    Running(usize),
    NotRunning,
    Unknown,
}

fn match_running<'a>(
    target: &Path,
    bundle_id: Option<&str>,
    identities: impl Iterator<Item = &'a RunningIdentity>,
) -> Match {
    let mut index = None;
    let mut ambiguous = false;
    for (i, identity) in identities.enumerate() {
        match identity.path.as_deref() {
            Some(path) if path == target => {
                if bundle_id
                    .zip(identity.bundle_id.as_deref())
                    .is_some_and(|(a, b)| a != b)
                    || index.replace(i).is_some()
                {
                    return Match::Unknown;
                }
            }
            None if bundle_id.is_some() && identity.bundle_id.as_deref() == bundle_id => {
                ambiguous = true;
            }
            _ => {}
        }
    }
    match index {
        Some(index) => Match::Running(index),
        None if ambiguous => Match::Unknown,
        None => Match::NotRunning,
    }
}

fn saved_path(app: &AppEntry) -> Result<PathBuf, AppError> {
    let path = Path::new(&app.app_path);
    let invalid = || {
        AppError::new(
            ErrorCode::DockTargetInvalid,
            "应用位置已失效或发生变化，请在图标管理中重新选择该应用。",
        )
    };
    let metadata = describe_app(path).map_err(|_| invalid())?;
    if Path::new(&metadata.path) != path
        || app
            .bundle_id
            .as_ref()
            .is_some_and(|id| metadata.bundle_id.as_ref() != Some(id))
    {
        return Err(invalid());
    }
    Ok(path.to_path_buf())
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
enum RunningStatus {
    Running,
    NotRunning,
    Unknown,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockAppStatus {
    app_id: String,
    status: RunningStatus,
}

#[tauri::command]
pub fn dock_running_apps(app: AppHandle) -> Result<Vec<DockAppStatus>, AppError> {
    let apps = IconStore::open_for_app(&app)?.load()?.apps;
    Ok(dispatch2::run_on_main(move |_| {
        let snapshot = running_snapshot(&NSWorkspace::sharedWorkspace());
        apps.into_iter()
            .filter(|app| !app.is_self)
            .map(|app| {
                let status = match saved_path(&app) {
                    Ok(path) => match match_running(
                        &path,
                        app.bundle_id.as_deref(),
                        snapshot.iter().map(|(identity, _)| identity),
                    ) {
                        Match::Running(_) => RunningStatus::Running,
                        Match::NotRunning => RunningStatus::NotRunning,
                        Match::Unknown => RunningStatus::Unknown,
                    },
                    Err(_) => RunningStatus::Unknown,
                };
                DockAppStatus {
                    app_id: app.id,
                    status,
                }
            })
            .collect()
    }))
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DockLaunchAction {
    Opened,
    Activated,
    AlreadyFront,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockLaunchResult {
    action: DockLaunchAction,
}

#[derive(Clone, Copy)]
enum LaunchPlan {
    AlreadyFront,
    Activate,
    Open { new_instance: bool },
    Rejected,
}

fn launch_plan(found: Match, active: bool, other_bundle_copy: bool) -> LaunchPlan {
    match found {
        Match::Running(_) if active => LaunchPlan::AlreadyFront,
        Match::Running(_) => LaunchPlan::Activate,
        Match::NotRunning => LaunchPlan::Open {
            new_instance: other_bundle_copy,
        },
        Match::Unknown => LaunchPlan::Rejected,
    }
}

fn other_bundle_copy<'a>(
    target: &Path,
    bundle_id: Option<&str>,
    identities: impl Iterator<Item = &'a RunningIdentity>,
) -> bool {
    let Some(bundle_id) = bundle_id else {
        return false;
    };
    identities.into_iter().any(|identity| {
        identity.bundle_id.as_deref() == Some(bundle_id) && identity.path.as_deref() != Some(target)
    })
}

fn paths_match(left: &Path, right: &Path) -> bool {
    match (left.canonicalize(), right.canonicalize()) {
        (Ok(left), Ok(right)) => left == right,
        _ => left == right,
    }
}

#[tauri::command]
pub async fn launch_dock_app(
    app: AppHandle,
    app_id: String,
) -> Result<DockLaunchResult, AppError> {
    let (sender, mut receiver) = tauri::async_runtime::channel(1);
    let handle = app.clone();
    app.run_on_main_thread(move || {
        // Lookup and revalidate the registered target on the thread that will launch it.
        let result = (|| {
            let config = IconStore::open_for_app(&handle)?.load()?;
            let entry = config
                .apps
                .iter()
                .find(|app| app.id == app_id)
                .ok_or_else(|| {
                    AppError::new(ErrorCode::TargetNotFound, "找不到这条管理记录，请重新添加应用。")
                })?;
            if entry.is_self {
                return Err(AppError::new(
                    ErrorCode::DockTargetInvalid,
                    "Icon Manager 自身不通过程序坞槽位打开。",
                ));
            }
            let path = saved_path(entry)?;
            start_or_activate(entry, path, sender.clone())
        })();
        if let Err(error) = result {
            let _ = sender.try_send(Err(error));
        }
    })
    .map_err(|_| AppError::new(ErrorCode::DockOpenFailed, "无法请求系统打开该应用。"))?;
    receiver
        .recv()
        .await
        .unwrap_or_else(|| Err(AppError::new(ErrorCode::DockOpenFailed, "未能确认应用已打开。")))
}

#[tauri::command]
pub fn quit_dock_app(app: AppHandle, app_id: String, force: bool) -> Result<(), AppError> {
    dispatch2::run_on_main(move |_| {
        let config = IconStore::open_for_app(&app)?.load()?;
        let entry = config
            .apps
            .iter()
            .find(|app| app.id == app_id)
            .ok_or_else(|| {
                AppError::new(ErrorCode::TargetNotFound, "找不到这条管理记录，请重新添加应用。")
            })?;
        if entry.is_self {
            return Err(AppError::new(
                ErrorCode::DockQuitFailed,
                "不能通过程序坞右键菜单退出 Icon Manager。",
            ));
        }
        if crate::catalog::is_finder_app(&entry.app_path, entry.bundle_id.as_deref()) {
            return Err(AppError::new(
                ErrorCode::DockQuitFailed,
                "访达是系统常驻应用，不支持通过程序坞退出。",
            ));
        }
        let path = saved_path(entry)?;
        let workspace = NSWorkspace::sharedWorkspace();
        let snapshot = running_snapshot(&workspace);
        let found = match_running(
            &path,
            entry.bundle_id.as_deref(),
            snapshot.iter().map(|(identity, _)| identity),
        );
        let Match::Running(index) = found else {
            return Err(match found {
                Match::Unknown => AppError::new(
                    ErrorCode::DockMatchUnknown,
                    "无法确认正在运行的是哪个应用副本，已取消退出。",
                ),
                _ => AppError::new(ErrorCode::DockQuitFailed, "这个应用没有在运行。"),
            });
        };
        let running = &snapshot[index].1;
        let sent = if force {
            running.forceTerminate()
        } else {
            running.terminate()
        };
        if sent {
            Ok(())
        } else {
            Err(AppError::new(
                ErrorCode::DockQuitFailed,
                if force {
                    "无法强制退出该应用。"
                } else {
                    "无法退出该应用。"
                },
            ))
        }
    })
}

fn validate_finder_entry(entry: &AppEntry) -> Result<(), AppError> {
    if entry.is_self || !crate::catalog::is_finder_app(&entry.app_path, entry.bundle_id.as_deref()) {
        return Err(AppError::new(
            ErrorCode::DockTargetInvalid,
            "只有访达记录支持新建访达窗口。",
        ));
    }
    Ok(())
}

fn run_new_finder_window_script() -> Result<(), AppError> {
    autoreleasepool(|pool| {
        let Some(class) = AnyClass::get(c"NSAppleScript") else {
            return Err(AppError::new(
                ErrorCode::DockOpenFailed,
                "系统不支持执行访达打开指令。",
            ));
        };
        let source = NSString::from_str(
            "tell application id \"com.apple.finder\"\nmake new Finder window\nactivate\nend tell",
        );
        let allocated: Allocated<AnyObject> = unsafe { msg_send![class, alloc] };
        let script: Option<Retained<AnyObject>> =
            unsafe { msg_send![allocated, initWithSource: &*source] };
        let Some(script) = script else {
            return Err(AppError::new(
                ErrorCode::DockOpenFailed,
                "无法初始化访达打开指令。",
            ));
        };
        let mut error_ptr: *mut NSDictionary<NSString, AnyObject> = std::ptr::null_mut();
        let result: Option<Retained<AnyObject>> =
            unsafe { msg_send![&*script, executeAndReturnError: &mut error_ptr] };
        if result.is_some() {
            return Ok(());
        }
        let error_dict = unsafe { error_ptr.as_ref() };
        let error_number: Option<i64> = error_dict
            .and_then(|dict| dict.objectForKey(ns_string!("NSAppleScriptErrorNumber")))
            .and_then(|obj| {
                let responds: bool =
                    unsafe { msg_send![&*obj, respondsToSelector: sel!(integerValue)] };
                responds.then(|| unsafe { msg_send![&*obj, integerValue] })
            });
        if error_number == Some(-1743) {
            return Err(AppError::new(
                ErrorCode::PermissionDenied,
                "系统未授权向访达发送「新建窗口」指令。请在「系统设置 → 隐私与安全性 → 自动化」中允许 Icon Manager 控制「访达」。",
            ));
        }
        let detail = error_dict
            .and_then(|dict| {
                dict.objectForKey(ns_string!("NSAppleScriptErrorBriefMessage"))
                    .or_else(|| dict.objectForKey(ns_string!("NSAppleScriptErrorMessage")))
            })
            .and_then(|obj| obj.downcast::<NSString>().ok())
            .map(|message| unsafe { message.to_str(pool) }.to_string())
            .filter(|message| !message.trim().is_empty());
        Err(AppError::new(
            ErrorCode::DockOpenFailed,
            match detail {
                Some(message) => format!("无法新建访达窗口：{message}"),
                None => "无法新建访达窗口。".to_string(),
            },
        ))
    })
}

#[tauri::command]
pub async fn open_new_finder_window(app: AppHandle, app_id: String) -> Result<(), AppError> {
    let config = IconStore::open_for_app(&app)?.load()?;
    let entry = config
        .apps
        .iter()
        .find(|item| item.id == app_id)
        .ok_or_else(|| {
            AppError::new(ErrorCode::TargetNotFound, "找不到这条管理记录，请重新添加应用。")
        })?;
    validate_finder_entry(entry)?;
    saved_path(entry)?;
    tauri::async_runtime::spawn_blocking(run_new_finder_window_script)
        .await
        .map_err(|error| {
            AppError::new(ErrorCode::DockOpenFailed, format!("无法新建访达窗口：{error}"))
        })?
}

fn attach_reopen_event(options: &NSWorkspaceOpenConfiguration, pid: i32) {
    // kCoreEventClass / kAEReopenApplication. Launch Services delivers this the same way
    // the system Dock does, which restores a window minimized into the Dock.
    let Some(class) = AnyClass::get(c"NSAppleEventDescriptor") else {
        return;
    };
    let target: Retained<AnyObject> =
        unsafe { msg_send![class, descriptorWithProcessIdentifier: pid] };
    let event: Retained<AnyObject> = unsafe {
        msg_send![
            class,
            appleEventWithEventClass: u32::from_be_bytes(*b"aevt"),
            eventID: u32::from_be_bytes(*b"rapp"),
            targetDescriptor: &*target,
            returnID: -1i16,
            transactionID: 0i32
        ]
    };
    let _: () = unsafe { msg_send![options, setAppleEvent: &*event] };
}

fn open_registered(
    workspace: &NSWorkspace,
    entry: &AppEntry,
    path: PathBuf,
    sender: tauri::async_runtime::Sender<Result<DockLaunchResult, AppError>>,
    new_instance: bool,
    reopen_pid: Option<i32>,
    action: DockLaunchAction,
) {
    let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(&entry.app_path), true);
    let options = NSWorkspaceOpenConfiguration::configuration();
    options.setActivates(true);
    options.setPromptsUserIfNeeded(false);
    options.setAddsToRecentItems(false);
    options.setCreatesNewApplicationInstance(new_instance);
    if let Some(pid) = reopen_pid.filter(|pid| *pid > 0) {
        attach_reopen_event(&options, pid);
    }
    let completion = RcBlock::new(
        move |opened: *mut NSRunningApplication, error: *mut NSError| {
            // AppKit owns both objects during the completion handler.
            let result = if let Some(error) = unsafe { error.as_ref() } {
                Err(AppError::new(
                    ErrorCode::DockOpenFailed,
                    format!("无法打开应用：{}", error.localizedDescription()),
                ))
            } else if unsafe { opened.as_ref() }
                .and_then(running_path)
                .is_some_and(|opened_path| paths_match(&opened_path, &path))
            {
                Ok(DockLaunchResult { action })
            } else {
                Err(AppError::new(
                    ErrorCode::DockOpenFailed,
                    "系统未返回所选路径的应用实例。",
                ))
            };
            let _ = sender.try_send(result);
        },
    );
    workspace.openApplicationAtURL_configuration_completionHandler(
        &url,
        &options,
        Some(&completion),
    );
}

fn start_or_activate(
    entry: &AppEntry,
    path: PathBuf,
    sender: tauri::async_runtime::Sender<Result<DockLaunchResult, AppError>>,
) -> Result<(), AppError> {
    let workspace = NSWorkspace::sharedWorkspace();
    let snapshot = running_snapshot(&workspace);
    let identities = snapshot.iter().map(|(identity, _)| identity);
    let found = match_running(&path, entry.bundle_id.as_deref(), identities);
    let other_copy = other_bundle_copy(
        &path,
        entry.bundle_id.as_deref(),
        snapshot.iter().map(|(identity, _)| identity),
    );
    let active = match found {
        Match::Running(index) => snapshot[index].1.isActive(),
        _ => false,
    };
    let plan = launch_plan(found, active, other_copy);
    match plan {
        LaunchPlan::Rejected => Err(AppError::new(
            ErrorCode::DockMatchUnknown,
            "无法确认正在运行的是哪个应用副本，请核对应用位置后重试。",
        )),
        LaunchPlan::AlreadyFront | LaunchPlan::Activate => {
            let Match::Running(index) = found else {
                return Err(AppError::new(
                    ErrorCode::DockActivationFailed,
                    "无法将该应用切到前台。",
                ));
            };
            let app = &snapshot[index].1;
            // Covered windows come forward here. A minimized window also needs the reopen event below.
            let _ = app.unhide();
            let _ = app.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows);
            let pid: i32 = unsafe { msg_send![app, processIdentifier] };
            let action = if matches!(plan, LaunchPlan::AlreadyFront) {
                DockLaunchAction::AlreadyFront
            } else {
                DockLaunchAction::Activated
            };
            open_registered(&workspace, entry, path, sender, false, Some(pid), action);
            Ok(())
        }
        LaunchPlan::Open { new_instance } => {
            // A new instance is required only when another copy of the same bundle is running.
            open_registered(
                &workspace,
                entry,
                path,
                sender,
                new_instance,
                None,
                DockLaunchAction::Opened,
            );
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running(path: Option<&str>, id: Option<&str>) -> RunningIdentity {
        RunningIdentity {
            path: path.map(PathBuf::from),
            bundle_id: id.map(String::from),
        }
    }

    #[test]
    fn matches_running_copy_by_path_even_without_bundle_identifier() {
        let apps = [
            running(Some("/Other/Example.app"), Some("com.example.app")),
            running(Some("/Applications/Example.app"), None),
        ];
        let target = Path::new("/Applications/Example.app");
        assert_eq!(
            match_running(target, Some("com.example.app"), apps.iter()),
            Match::Running(1)
        );
        assert_eq!(match_running(target, None, apps.iter()), Match::Running(1));
        assert_eq!(
            match_running(target, Some("com.example.app"), apps[..1].iter()),
            Match::NotRunning
        );
    }

    #[test]
    fn reports_unknown_for_ambiguous_instances() {
        let target = Path::new("/Applications/Example.app");
        let id = Some("com.example.app");
        assert_eq!(
            match_running(target, id, [running(None, id)].iter()),
            Match::Unknown
        );
        let apps = [running(target.to_str(), id), running(target.to_str(), id)];
        assert_eq!(match_running(target, id, apps.iter()), Match::Unknown);
        assert_eq!(
            match_running(target, id, std::iter::empty()),
            Match::NotRunning
        );
    }

    #[test]
    fn plans_open_activate_and_rejection() {
        assert!(matches!(
            launch_plan(Match::Running(0), true, false),
            LaunchPlan::AlreadyFront
        ));
        assert!(matches!(
            launch_plan(Match::Running(1), false, true),
            LaunchPlan::Activate
        ));
        assert!(matches!(
            launch_plan(Match::NotRunning, false, false),
            LaunchPlan::Open {
                new_instance: false
            }
        ));
        assert!(matches!(
            launch_plan(Match::NotRunning, false, true),
            LaunchPlan::Open { new_instance: true }
        ));
        assert!(matches!(
            launch_plan(Match::Unknown, false, false),
            LaunchPlan::Rejected
        ));
    }

    #[test]
    fn another_bundle_copy_does_not_include_the_target_path() {
        let target = Path::new("/Applications/Example.app");
        let id = Some("com.example.app");
        let same = running(target.to_str(), id);
        let other = running(Some("/Other/Example.app"), id);
        assert!(!other_bundle_copy(target, id, [&same].into_iter()));
        assert!(other_bundle_copy(target, id, [&same, &other].into_iter()));
        assert!(!other_bundle_copy(target, None, [&other].into_iter()));
    }

    #[test]
    fn validate_finder_entry_accepts_only_finder() {
        let base = AppEntry {
            id: "11111111-1111-4111-8111-111111111111".to_string(),
            name: "Finder".to_string(),
            bundle_id: Some(crate::catalog::FINDER_BUNDLE_ID.to_string()),
            app_path: crate::catalog::FINDER_APP_PATH.to_string(),
            is_self: false,
            icons: Vec::new(),
            selected_icon_id: None,
            last_applied_icon_id: None,
            last_applied_at: None,
            last_applied_app_version: None,
        };
        assert!(validate_finder_entry(&base).is_ok());

        let normal = AppEntry {
            name: "Zed".to_string(),
            bundle_id: Some("dev.zed.Zed".to_string()),
            app_path: "/Applications/Zed.app".to_string(),
            ..base.clone()
        };
        assert_eq!(
            validate_finder_entry(&normal).unwrap_err().code,
            ErrorCode::DockTargetInvalid
        );

        let self_entry = AppEntry {
            is_self: true,
            ..base
        };
        assert_eq!(
            validate_finder_entry(&self_entry).unwrap_err().code,
            ErrorCode::DockTargetInvalid
        );
    }
}
