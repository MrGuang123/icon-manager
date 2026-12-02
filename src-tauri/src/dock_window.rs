use std::sync::Mutex;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Sel};
use objc2::{ClassType, MainThreadMarker, MainThreadOnly, define_class, ffi, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy,
    NSApplicationDidChangeScreenParametersNotification, NSEvent, NSPanel, NSResponder, NSScreen,
    NSStatusWindowLevel, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{
    NSArray, NSNotificationCenter, NSObject, NSOperationQueue, NSPoint, NSRect, NSSize,
};
use serde::{Deserialize, Serialize};
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, async_runtime};

use crate::error::{AppError, ErrorCode};
use crate::model::{DockDisplayMode, DockPosition, DockRingStyle};
use crate::storage::IconStore;

pub const DOCK_LABEL: &str = "dock";
pub const DOCK_CONTEXT_ACTION_EVENT: &str = "dock-context-action";
const DOCK_HEIGHT: f64 = 124.0;
const BALL_SIZE: f64 = 104.0;
const CENTER_BALL_SIZE: f64 = 72.0;
const RING_ICON: f64 = 64.0;
const DOCK_ICON: f64 = 46.0;
const INNER_ICON_RATIO: f64 = 0.70;
const DOCK_SLOT_WIDTH: f64 = 60.0;
const DOCK_SLOT_GAP: f64 = 4.0;
const DOCK_SLOT_STRIDE: f64 = DOCK_SLOT_WIDTH + DOCK_SLOT_GAP;
const SCREEN_MARGIN: f64 = 12.0;
const PANEL_WIDTH: f64 = 780.0;
const PANEL_HEIGHT: f64 = 580.0;
const PANEL_GAP: f64 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DockView {
    Dock,
    Ball,
    Settings,
    Ring,
    RingSettings,
    BallSettings,
}

#[derive(Clone, Copy, Serialize)]
struct Surface {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

impl Surface {
    fn in_frame(rect: NSRect, frame: NSRect) -> Self {
        Self {
            left: rect.origin.x - frame.origin.x,
            top: frame.origin.y + frame.size.height - rect.origin.y - rect.size.height,
            width: rect.size.width,
            height: rect.size.height,
        }
    }

    fn screen_rect(self, frame: NSRect) -> NSRect {
        NSRect::new(
            NSPoint::new(
                frame.origin.x + self.left,
                frame.origin.y + frame.size.height - self.top - self.height,
            ),
            NSSize::new(self.width, self.height),
        )
    }
}

#[derive(Clone, Copy, Serialize)]
struct RingPoint {
    x: f64,
    y: f64,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct RingSlot {
    x: f64,
    y: f64,
    ring: usize,
    slot_index: usize,
    ring_count: usize,
    radius: f64,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockMetrics {
    pub dock_height: f64,
    pub ball_wrap_size: f64,
    pub center_size: f64,
    pub ring_icon: f64,
    pub dock_icon: f64,
    pub inner_icon_ratio: f64,
    pub dock_slot_width: f64,
    pub dock_slot_gap: f64,
}

fn dock_metrics() -> DockMetrics {
    DockMetrics {
        dock_height: DOCK_HEIGHT,
        ball_wrap_size: BALL_SIZE,
        center_size: CENTER_BALL_SIZE,
        ring_icon: RING_ICON,
        dock_icon: DOCK_ICON,
        inner_icon_ratio: INNER_ICON_RATIO,
        dock_slot_width: DOCK_SLOT_WIDTH,
        dock_slot_gap: DOCK_SLOT_GAP,
    }
}

#[derive(Clone, Serialize)]
pub struct DockLayout {
    view: DockView,
    dock: Surface,
    panel: Option<Surface>,
    #[serde(default)]
    ring: Vec<RingSlot>,
    #[serde(default)]
    center: Option<RingPoint>,
    metrics: DockMetrics,
}

#[derive(Default)]
pub struct DockWindowState(Mutex<Option<DockLayout>>);

fn window_error(error: tauri::Error) -> AppError {
    AppError::new(ErrorCode::DockWindowError, format!("无法操作程序坞窗口：{error}"))
}

fn ensure_dock(window: &WebviewWindow) -> Result<(), AppError> {
    if window.label() != DOCK_LABEL {
        return Err(AppError::new(
            ErrorCode::DockWindowError,
            "只能操作自有程序坞窗口。",
        ));
    }
    Ok(())
}

define_class!(
    #[unsafe(super(NSPanel, NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "IconManagerDockPanel"]
    struct DockPanel;

    impl DockPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            true
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main_window(&self) -> bool {
            false
        }
    }
);

fn panel_style_mask(current: NSWindowStyleMask, fullscreen_overlay: bool) -> NSWindowStyleMask {
    if fullscreen_overlay {
        current | NSWindowStyleMask::NonactivatingPanel
    } else {
        current & !NSWindowStyleMask::NonactivatingPanel
    }
}

fn ensure_dock_panel(native: &NSWindow) -> Option<&NSPanel> {
    if let Some(panel) = native.downcast_ref::<NSPanel>() {
        return Some(panel);
    }
    // `NSPanel` adds no ivars beyond `NSWindow`, and zero-ivar `DockPanel` preserves `TaoWindow` layout.
    unsafe {
        ffi::object_setClass(
            std::ptr::from_ref(native).cast_mut().cast::<AnyObject>(),
            std::ptr::from_ref(DockPanel::class()),
        );
    }
    native.downcast_ref::<NSPanel>()
}

fn present_on_spaces(native: &NSWindow, fullscreen_overlay: bool) {
    if let Some(panel) = ensure_dock_panel(native) {
        let target_mask = panel_style_mask(panel.styleMask(), fullscreen_overlay);
        if target_mask != panel.styleMask() {
            panel.setStyleMask(target_mask);
        }
        // Changing `floatingPanel` resets window level to NSFloatingWindowLevel, so set level below.
        if panel.isFloatingPanel() != fullscreen_overlay {
            panel.setFloatingPanel(fullscreen_overlay);
        }
        panel.setBecomesKeyOnlyIfNeeded(false);
        panel.setWorksWhenModal(false);
    }
    native.setHidesOnDeactivate(false);
    native.setLevel(NSStatusWindowLevel);
    native.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
}

fn enable_first_click(view: &AnyObject) {
    let class: &AnyClass = unsafe { msg_send![view, class] };
    install_accepts_first_mouse(class);
    let subviews: Retained<NSArray<AnyObject>> = unsafe { msg_send![view, subviews] };
    for index in 0..subviews.count() {
        let subview = subviews.objectAtIndex(index);
        enable_first_click(&subview);
    }
}

unsafe extern "C-unwind" fn accepts_first_mouse(
    _this: *mut AnyObject,
    _sel: Sel,
    _event: *mut AnyObject,
) -> objc2::runtime::Bool {
    objc2::runtime::Bool::YES
}

fn install_accepts_first_mouse(class: &AnyClass) {
    let selector = sel!(acceptsFirstMouse:);
    let implementation: objc2::runtime::Imp =
        unsafe { std::mem::transmute(accepts_first_mouse as *const ()) };
    let added = unsafe {
        ffi::class_addMethod(
            std::ptr::from_ref(class).cast_mut(),
            selector,
            implementation,
            c"B@:@".as_ptr(),
        )
    };
    if added.as_bool() {
        return;
    }
    // The class already overrides this method. Replace that override, not NSView's.
    let Some(method) = class.instance_method(selector) else {
        return;
    };
    unsafe { method.set_implementation(implementation) };
}

fn current_layout(window: &WebviewWindow) -> Option<DockLayout> {
    window
        .state::<DockWindowState>()
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

pub fn current_view(window: &WebviewWindow) -> Option<DockView> {
    current_layout(window).map(|layout| layout.view)
}

fn with_window<T>(
    window: &WebviewWindow,
    mtm: MainThreadMarker,
    f: impl FnOnce(&NSWindow, MainThreadMarker) -> T,
) -> Result<T, AppError> {
    ensure_dock(window)?;
    let ptr = window.ns_window().map_err(window_error)?;
    // Tauri owns the NSWindow for this callback, which runs on the main thread.
    let native = unsafe { ptr.cast::<NSWindow>().as_ref() }
        .ok_or_else(|| AppError::new(ErrorCode::DockWindowError, "程序坞窗口尚未就绪。"))?;
    Ok(f(native, mtm))
}

pub fn initial_fullscreen_overlay(app: &AppHandle) -> bool {
    IconStore::open_for_app(app)
        .and_then(|store| store.load())
        .map_or(true, |config| config.fullscreen_overlay)
}

pub fn setup(
    app: &AppHandle,
    window: &WebviewWindow,
    fullscreen_overlay: bool,
) -> Result<(), AppError> {
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| AppError::new(ErrorCode::DockWindowError, "无法初始化程序坞窗口。"))?;
    let view = match get_dock_display_mode(window.clone()) {
        Ok(DockDisplayMode::Ball) => DockView::Ball,
        _ => DockView::Dock,
    };
    // If screens are temporarily unavailable, the frontend retries layout after mounting.
    let _ = layout(window, mtm, view, None);
    if let Ok(view_ptr) = window.ns_view()
        && let Some(view) = unsafe { view_ptr.cast::<AnyObject>().as_ref() }
    {
        enable_first_click(view);
    }
    with_window(window, mtm, |native, _| {
        present_on_spaces(native, fullscreen_overlay);
        native.orderFrontRegardless();
    })?;

    let dock = window.clone();
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Moved(_))
            && let Some(mtm) = MainThreadMarker::new()
        {
            let _ = crate::key_orbit_window::sync_from_dock(&dock, mtm);
        }
    });

    let handle = app.clone();
    let callback = RcBlock::new(move |_| {
        if let (Some(window), Some(mtm)) = (
            handle.get_webview_window(DOCK_LABEL),
            MainThreadMarker::new(),
        ) {
            let view = current_layout(&window).map_or(DockView::Dock, |layout| layout.view);
            if let Ok(layout) = layout(&window, mtm, view, None) {
                let _ = handle.emit_to(DOCK_LABEL, "dock-layout-changed", layout);
            }
        }
    });
    // The notification center retains the observer for the lifetime of the app.
    unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSApplicationDidChangeScreenParametersNotification),
            None,
            Some(&NSOperationQueue::mainQueue()),
            &callback,
        );
    }
    Ok(())
}

fn layout(
    window: &WebviewWindow,
    mtm: MainThreadMarker,
    view: DockView,
    preferred: Option<DockPosition>,
) -> Result<DockLayout, AppError> {
    let config = IconStore::open_for_app(window.app_handle()).and_then(|store| store.load());
    let (count, saved, fullscreen_overlay) = config.map_or((0, None, true), |config| {
        (
            config.apps.iter().filter(|app| !app.is_self).count(),
            config.dock_position,
            config.fullscreen_overlay,
        )
    });
    let desired_width = (112.0 + count as f64 * DOCK_SLOT_STRIDE).max(264.0);
    with_window(window, mtm, |native, mtm| {
        let screens = NSScreen::screens(mtm);
        let frames: Vec<_> = screens.iter().map(|screen| screen.visibleFrame()).collect();
        let (frame, layout) = dock_layout(
            &frames,
            preferred.or(saved).as_ref(),
            desired_width,
            count,
            view,
        )
        .ok_or_else(|| AppError::new(ErrorCode::DockWindowError, "无法在当前显示器上调整程序坞。"))?;
        if frame != native.frame() {
            native.setFrame_display(frame, true);
        }
        // Resizing can leave the window at a normal level, which fullscreen spaces cover.
        present_on_spaces(native, fullscreen_overlay);
        *window
            .state::<DockWindowState>()
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(layout.clone());
        let _ = crate::key_orbit_window::sync_from_dock(window, mtm);
        Ok(layout)
    })?
}

pub struct KeyOrbitAnchor {
    pub center: NSPoint,
    pub screen: NSRect,
    pub level: isize,
    pub fullscreen_overlay: bool,
}

fn select_orbit_screen(
    screens: &[(NSRect, NSRect)],
    ball: NSRect,
    center: NSPoint,
) -> Option<NSRect> {
    screens
        .iter()
        .find(|(visible, _)| contains(*visible, center))
        .or_else(|| {
            screens
                .iter()
                .find(|(visible, _)| intersects(*visible, ball))
        })
        .or_else(|| screens.iter().find(|(_, full)| contains(*full, center)))
        .or_else(|| screens.iter().find(|(_, full)| intersects(*full, ball)))
        .map(|(_, full)| *full)
}

pub fn key_orbit_anchor(
    window: &WebviewWindow,
    mtm: MainThreadMarker,
) -> Result<Option<KeyOrbitAnchor>, AppError> {
    with_window(window, mtm, |native, mtm| {
        let layout = current_layout(window)?;
        if !matches!(layout.view, DockView::Ball | DockView::BallSettings) {
            return None;
        }
        let ball = layout.dock.screen_rect(native.frame());
        let center = NSPoint::new(
            ball.origin.x + ball.size.width / 2.0,
            ball.origin.y + ball.size.height / 2.0,
        );
        let screens = NSScreen::screens(mtm);
        let frames: Vec<_> = screens
            .iter()
            .map(|screen| (screen.visibleFrame(), screen.frame()))
            .collect();
        let screen = select_orbit_screen(&frames, ball, center)?;
        let fullscreen_overlay = native
            .styleMask()
            .contains(NSWindowStyleMask::NonactivatingPanel);
        Some(KeyOrbitAnchor {
            center,
            screen,
            level: native.level(),
            fullscreen_overlay,
        })
    })
}

#[tauri::command]
pub fn get_dock_display_mode(window: WebviewWindow) -> Result<DockDisplayMode, AppError> {
    ensure_dock(&window)?;
    Ok(IconStore::open_for_app(window.app_handle())?
        .load()?
        .dock_display_mode)
}

#[tauri::command]
pub fn set_dock_display_mode(
    window: WebviewWindow,
    mode: DockDisplayMode,
) -> Result<(), AppError> {
    ensure_dock(&window)?;
    let store = IconStore::open_for_app(window.app_handle())?;
    store.set_dock_display_mode(mode)
}

#[tauri::command]
pub fn get_dock_ring_style(window: WebviewWindow) -> Result<DockRingStyle, AppError> {
    ensure_dock(&window)?;
    Ok(IconStore::open_for_app(window.app_handle())?
        .load()?
        .dock_ring_style)
}

#[tauri::command]
pub fn set_dock_ring_style(window: WebviewWindow, style: DockRingStyle) -> Result<(), AppError> {
    ensure_dock(&window)?;
    let store = IconStore::open_for_app(window.app_handle())?;
    store.set_dock_ring_style(style)
}

#[tauri::command]
pub fn get_fullscreen_overlay(window: WebviewWindow) -> Result<bool, AppError> {
    ensure_dock(&window)?;
    Ok(IconStore::open_for_app(window.app_handle())?
        .load()?
        .fullscreen_overlay)
}

#[tauri::command]
pub fn set_fullscreen_overlay(window: WebviewWindow, enabled: bool) -> Result<(), AppError> {
    ensure_dock(&window)?;
    let store = IconStore::open_for_app(window.app_handle())?;
    let previous = store.load()?.fullscreen_overlay;
    store.set_fullscreen_overlay(enabled)?;
    let window_for_main = window.clone();
    let applied = dispatch2::run_on_main(move |mtm| -> Result<(), AppError> {
        let policy = if enabled {
            NSApplicationActivationPolicy::Accessory
        } else {
            NSApplicationActivationPolicy::Regular
        };
        if !NSApplication::sharedApplication(mtm).setActivationPolicy(policy) {
            return Err(AppError::new(
                ErrorCode::DockWindowError,
                "系统未能切换全屏空间可见模式。",
            ));
        }
        with_window(&window_for_main, mtm, |native, _| {
            present_on_spaces(native, enabled);
            if enabled {
                native.orderOut(None);
            }
            native.orderFrontRegardless();
        })?;
        let _ = crate::key_orbit_window::sync_fullscreen_from_dock(&window_for_main, mtm, enabled);
        Ok(())
    });
    if let Err(error) = applied {
        let _ = store.set_fullscreen_overlay(previous);
        return Err(error);
    }
    if !enabled {
        crate::catalog::sync_self_runtime_icon_if_applied(window.app_handle());
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FocusMenuStatus {
    Idle,
    Running,
    Paused,
    Completed,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusMenuContext {
    pub status: FocusMenuStatus,
    #[serde(default)]
    pub remaining_label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ContextMenuEntry {
    Item {
        id: &'static str,
        label: String,
        enabled: bool,
    },
    Separator,
}

fn sanitize_remaining_label(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() || trimmed.len() > 12 {
        return None;
    }
    if trimmed
        .chars()
        .all(|character| character.is_ascii_digit() || character == ':')
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn build_context_menu_spec(
    ctx: &FocusMenuContext,
    key_orbit_enabled: bool,
) -> Vec<ContextMenuEntry> {
    let mut entries = Vec::new();
    let label = sanitize_remaining_label(ctx.remaining_label.as_deref());
    match ctx.status {
        FocusMenuStatus::Idle => {
            entries.push(ContextMenuEntry::Item {
                id: "dock:focus:start:25",
                label: "开始专注 · 25 分钟".to_string(),
                enabled: true,
            });
            entries.push(ContextMenuEntry::Item {
                id: "dock:focus:start:45",
                label: "开始专注 · 45 分钟".to_string(),
                enabled: true,
            });
            entries.push(ContextMenuEntry::Item {
                id: "dock:focus:start:60",
                label: "开始专注 · 60 分钟".to_string(),
                enabled: true,
            });
        }
        FocusMenuStatus::Running => {
            let status_text = match label {
                Some(remaining) => format!("专注中 · {remaining}"),
                None => "专注进行中".to_string(),
            };
            entries.push(ContextMenuEntry::Item {
                id: "dock:focus:status",
                label: status_text,
                enabled: false,
            });
            entries.push(ContextMenuEntry::Item {
                id: "dock:focus:toggle",
                label: "暂停专注".to_string(),
                enabled: true,
            });
            entries.push(ContextMenuEntry::Item {
                id: "dock:focus:stop",
                label: "结束专注".to_string(),
                enabled: true,
            });
        }
        FocusMenuStatus::Paused => {
            let status_text = match label {
                Some(remaining) => format!("已暂停 · {remaining}"),
                None => "专注已暂停".to_string(),
            };
            entries.push(ContextMenuEntry::Item {
                id: "dock:focus:status",
                label: status_text,
                enabled: false,
            });
            entries.push(ContextMenuEntry::Item {
                id: "dock:focus:toggle",
                label: "继续专注".to_string(),
                enabled: true,
            });
            entries.push(ContextMenuEntry::Item {
                id: "dock:focus:stop",
                label: "结束专注".to_string(),
                enabled: true,
            });
        }
        FocusMenuStatus::Completed => {
            entries.push(ContextMenuEntry::Item {
                id: "dock:focus:ack",
                label: "确认护眼提醒".to_string(),
                enabled: true,
            });
            entries.push(ContextMenuEntry::Item {
                id: "dock:focus:start:25",
                label: "再来一轮 · 25 分钟".to_string(),
                enabled: true,
            });
        }
    }
    entries.push(ContextMenuEntry::Separator);
    entries.push(ContextMenuEntry::Item {
        id: "dock:key-orbit:toggle",
        label: if key_orbit_enabled {
            "关闭显示按键".to_string()
        } else {
            "开启显示按键".to_string()
        },
        enabled: true,
    });
    entries.push(ContextMenuEntry::Separator);
    entries.push(ContextMenuEntry::Item {
        id: "dock:tab:tools",
        label: "效率工具".to_string(),
        enabled: true,
    });
    entries.push(ContextMenuEntry::Item {
        id: "dock:tab:icons",
        label: "图标设置".to_string(),
        enabled: true,
    });
    entries.push(ContextMenuEntry::Item {
        id: "dock:tab:general",
        label: "通用设置".to_string(),
        enabled: true,
    });
    entries.push(ContextMenuEntry::Separator);
    entries.push(ContextMenuEntry::Item {
        id: "dock:quit",
        label: "退出 Icon Manager".to_string(),
        enabled: true,
    });
    entries
}

pub fn handle_context_menu_event(app: &AppHandle, menu_id: &str) {
    if menu_id == "dock:quit" {
        crate::key_orbit_window::shutdown(app);
        app.exit(0);
        return;
    }
    let action = match menu_id {
        "dock:focus:start:25" => "focus:start:25",
        "dock:focus:start:45" => "focus:start:45",
        "dock:focus:start:60" => "focus:start:60",
        "dock:focus:toggle" => "focus:toggle",
        "dock:focus:stop" => "focus:stop",
        "dock:focus:ack" => "focus:ack",
        "dock:key-orbit:toggle" => "key-orbit:toggle",
        "dock:tab:tools" => "tab:tools",
        "dock:tab:icons" => "tab:icons",
        "dock:tab:general" => "tab:general",
        _ => return,
    };
    let _ = app.emit_to(DOCK_LABEL, DOCK_CONTEXT_ACTION_EVENT, action);
}

#[tauri::command]
pub async fn show_dock_context_menu(
    window: WebviewWindow,
    focus: FocusMenuContext,
) -> Result<(), AppError> {
    ensure_dock(&window)?;
    let key_orbit_enabled = crate::key_orbit_window::is_enabled(window.app_handle());
    let entries = build_context_menu_spec(&focus, key_orbit_enabled);
    async_runtime::spawn_blocking(move || -> Result<(), AppError> {
        let mut builder = MenuBuilder::new(window.app_handle());
        for entry in entries {
            builder = match entry {
                ContextMenuEntry::Separator => builder.separator(),
                ContextMenuEntry::Item { id, label, enabled } => {
                    let item = MenuItemBuilder::with_id(id, label)
                        .enabled(enabled)
                        .build(window.app_handle())
                        .map_err(window_error)?;
                    builder.item(&item)
                }
            };
        }
        let menu = builder.build().map_err(window_error)?;
        window.popup_menu(&menu).map_err(window_error)
    })
    .await
    .map_err(|error| AppError::new(ErrorCode::DockWindowError, format!("无法弹出快捷菜单：{error}")))?
}

#[tauri::command]
pub fn quit_app(window: WebviewWindow) -> Result<(), AppError> {
    ensure_dock(&window)?;
    crate::key_orbit_window::shutdown(window.app_handle());
    window.app_handle().exit(0);
    Ok(())
}

#[tauri::command]
pub fn fit_dock_window(window: WebviewWindow, view: DockView) -> Result<DockLayout, AppError> {
    ensure_dock(&window)?;
    dispatch2::run_on_main(move |mtm| layout(&window, mtm, view, None))
}

#[tauri::command]
pub fn begin_dock_drag(window: WebviewWindow) -> Result<DockPosition, AppError> {
    ensure_dock(&window)?;
    dispatch2::run_on_main(move |mtm| {
        let position = with_window(&window, mtm, |native, _| {
            current_position(&window, native.frame())
        })?;
        window.start_dragging().map_err(window_error)?;
        Ok(position)
    })
}

#[tauri::command]
pub fn finish_dock_drag(window: WebviewWindow, start: DockPosition) -> Result<bool, AppError> {
    ensure_dock(&window)?;
    dispatch2::run_on_main(move |mtm| {
        if NSEvent::pressedMouseButtons() & 1 != 0 {
            return Ok(false);
        }
        let position = with_window(&window, mtm, |native, _| {
            current_position(&window, native.frame())
        })?;
        if position == start {
            return Ok(true);
        }
        let result = (|| {
            let store = IconStore::open_for_app(window.app_handle())?;
            let mut config = store.load()?;
            config.dock_position = Some(position);
            store.save(&config)
        })();
        if let Err(error) = result {
            let view = current_layout(&window).map_or(DockView::Dock, |layout| layout.view);
            let _ = layout(&window, mtm, view, Some(start));
            return Err(error);
        }
        Ok(true)
    })
}

fn current_position(window: &WebviewWindow, frame: NSRect) -> DockPosition {
    let dock = current_layout(window).map_or(frame, |layout| layout.dock.screen_rect(frame));
    dock_position(dock)
}

fn dock_position(rect: NSRect) -> DockPosition {
    DockPosition {
        center_x: (rect.origin.x + rect.size.width / 2.0).round() as i32,
        bottom_y: rect.origin.y.round() as i32,
    }
}

const RING_PITCH: f64 = 100.0;
/// Minimum spacing between icon centers when crowded. Keeps a small buffer above RING_ICON.
const RING_MIN_PITCH: f64 = 66.0;
const RING_MIN_RADIUS: f64 = 92.0;
const RING_PAD: f64 = 38.0;

struct RingGeometry {
    width: f64,
    height: f64,
    center: RingPoint,
    apps: Vec<RingSlot>,
}

/// Minimum center-to-icon radius that clears the center Yin-Yang ball and outer bezel/flame.
fn inner_clearance_radius() -> f64 {
    let ball_clear = BALL_SIZE / 2.0 + RING_ICON / 2.0 + 4.0;
    RING_MIN_RADIUS.max(ball_clear)
}

/// Maximum number of icons on a circle of `radius` such that every adjacent chord is >= `pitch`.
fn ring_capacity_at(radius: f64, pitch: f64) -> usize {
    if radius <= 0.0 || pitch <= 0.0 {
        return 1;
    }
    let ratio = pitch / (2.0 * radius);
    if ratio >= 1.0 {
        return 1;
    }
    (std::f64::consts::PI / ratio.asin()).floor().max(1.0) as usize
}

/// Minimum circle radius that fits `count` icons with adjacent chord >= `pitch`.
fn ring_radius_for_pitch(count: usize, pitch: f64, min_radius: f64) -> f64 {
    if count <= 1 {
        return min_radius;
    }
    let needed = pitch / (2.0 * (std::f64::consts::PI / count as f64).sin());
    needed.max(min_radius)
}

fn place_arc(
    center: &RingPoint,
    radius: f64,
    count: usize,
    ring_index: usize,
    out: &mut Vec<RingSlot>,
) {
    for slot_index in 0..count {
        let angle = -std::f64::consts::FRAC_PI_2
            + std::f64::consts::TAU * slot_index as f64 / count as f64;
        out.push(RingSlot {
            x: center.x + radius * angle.cos(),
            y: center.y + radius * angle.sin(),
            ring: ring_index,
            slot_index,
            ring_count: count,
            radius,
        });
    }
}

/// Choose (outer_radius, inner_radius, outer_count) for two concentric rings without icon overlap.
fn plan_two_rings(count: usize, max_radius: f64, min_inner: f64) -> (f64, f64, usize) {
    // First try shrinking pitch within [RING_MIN_PITCH, RING_PITCH] while staying inside max_radius.
    let mut best: Option<(f64, f64, usize)> = None;
    let steps = 34;
    for step in 0..=steps {
        let t = step as f64 / steps as f64;
        let pitch = RING_PITCH - (RING_PITCH - RING_MIN_PITCH) * t;
        let outer = max_radius.max(min_inner + pitch);
        if outer > max_radius + 0.01 {
            continue;
        }
        let inner_max = outer - pitch;
        if inner_max < min_inner {
            continue;
        }
        let outer_cap = ring_capacity_at(outer, pitch);
        let inner_cap = ring_capacity_at(inner_max, pitch);
        if outer_cap + inner_cap >= count {
            let outer_count = outer_cap.min(count - 1);
            let rest = count - outer_count;
            let inner = ring_radius_for_pitch(rest, pitch, min_inner).min(inner_max);
            best = Some((outer, inner, outer_count));
            break;
        }
    }
    if let Some(plan) = best {
        return plan;
    }

    // Still crowded even at RING_MIN_PITCH inside max_radius: expand outer radius until both
    // rings fit all icons with >= RING_MIN_PITCH spacing and >= RING_MIN_PITCH radial separation.
    let pitch = RING_MIN_PITCH;
    let mut outer = max_radius.max(min_inner + pitch);
    loop {
        let inner_max = (outer - pitch).max(min_inner);
        let outer_cap = ring_capacity_at(outer, pitch);
        let inner_cap = ring_capacity_at(inner_max, pitch);
        if outer_cap + inner_cap >= count {
            let outer_count = outer_cap.min(count - 1);
            let rest = count - outer_count;
            let inner = ring_radius_for_pitch(rest, pitch, min_inner).min(inner_max);
            return (outer, inner, outer_count);
        }
        outer += 2.0;
    }
}

fn ring_geometry(count: usize, max_span: f64) -> RingGeometry {
    if count == 0 {
        let width = 240.0_f64.min(max_span.max(BALL_SIZE));
        let height = 200.0_f64.min(max_span.max(BALL_SIZE));
        let center = RingPoint {
            x: width / 2.0,
            y: height / 2.0,
        };
        return RingGeometry {
            width,
            height,
            center,
            apps: Vec::new(),
        };
    }
    let min_inner = inner_clearance_radius();
    let max_radius = ((max_span - RING_PAD * 2.0 - RING_ICON) / 2.0).max(min_inner);
    let wanted = ring_radius_for_pitch(count, RING_PITCH, min_inner);
    let (outer, inner, outer_count) =
        if wanted <= max_radius && ring_capacity_at(wanted, RING_PITCH) >= count {
            (wanted.min(max_radius), None, count)
        } else {
            let (outer, inner, outer_count) = plan_two_rings(count, max_radius, min_inner);
            (outer, Some(inner), outer_count)
        };
    let extent = outer + RING_ICON / 2.0 + RING_PAD;
    let center = RingPoint {
        x: extent,
        y: extent,
    };
    let mut apps = Vec::with_capacity(count);
    place_arc(&center, outer, outer_count, 0, &mut apps);
    if let Some(inner) = inner {
        place_arc(&center, inner, count - outer_count, 1, &mut apps);
    }
    RingGeometry {
        width: extent * 2.0,
        height: extent * 2.0,
        center,
        apps,
    }
}

fn anchored_ring_rect(screen: NSRect, anchor: &DockPosition, geometry: &RingGeometry) -> NSRect {
    let ball_center_x = f64::from(anchor.center_x);
    let ball_center_y = f64::from(anchor.bottom_y) + BALL_SIZE / 2.0;
    let width = geometry
        .width
        .min((screen.size.width - 2.0 * SCREEN_MARGIN).max(BALL_SIZE));
    let height = geometry
        .height
        .min((screen.size.height - 2.0 * SCREEN_MARGIN).max(BALL_SIZE));
    let mut x = ball_center_x - geometry.center.x;
    let mut y = ball_center_y - (height - geometry.center.y);
    let min_x = screen.origin.x + SCREEN_MARGIN;
    let min_y = screen.origin.y + SCREEN_MARGIN;
    let max_x = screen.origin.x + screen.size.width - SCREEN_MARGIN - width;
    let max_y = screen.origin.y + screen.size.height - SCREEN_MARGIN - height;
    x = if max_x >= min_x { x.clamp(min_x, max_x) } else { min_x };
    y = if max_y >= min_y { y.clamp(min_y, max_y) } else { min_y };
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

fn dock_layout(
    screens: &[NSRect],
    saved: Option<&DockPosition>,
    desired: f64,
    count: usize,
    view: DockView,
) -> Option<(NSRect, DockLayout)> {
    // AppKit lists the primary display first. mainScreen follows keyboard focus.
    let primary = *screens.first()?;
    let default_anchor = DockPosition {
        center_x: (primary.origin.x + primary.size.width / 2.0).round() as i32,
        bottom_y: (primary.origin.y + SCREEN_MARGIN).round() as i32,
    };
    let (anchor, screen) = saved
        .and_then(|anchor| {
            let ball = anchored_rect(anchor, BALL_SIZE, BALL_SIZE);
            let point = NSPoint::new(
                f64::from(anchor.center_x),
                f64::from(anchor.bottom_y) + BALL_SIZE / 2.0,
            );
            let screen = screens
                .iter()
                .find(|screen| contains(**screen, point))
                .or_else(|| screens.iter().find(|screen| intersects(ball, **screen)))?;
            Some((anchor, *screen))
        })
        .unwrap_or((&default_anchor, primary));
    let screen_width = (screen.size.width - 2.0 * SCREEN_MARGIN).max(1.0);
    let ring = matches!(view, DockView::Ring | DockView::RingSettings)
        .then(|| ring_geometry(count, screen.size.width.min(screen.size.height)));
    let dock = if let Some(geometry) = &ring {
        anchored_ring_rect(screen, anchor, geometry)
    } else if matches!(view, DockView::Ball | DockView::BallSettings) {
        anchored_rect(anchor, BALL_SIZE.min(screen_width), BALL_SIZE)
    } else {
        anchored_rect(anchor, desired.min(screen_width), DOCK_HEIGHT)
    };
    let panel = matches!(
        view,
        DockView::Settings | DockView::RingSettings | DockView::BallSettings
    )
    .then(|| settings_rect(screen, dock, screen_width));
    let frame = panel.map_or(dock, |panel| union(dock, panel));
    Some((
        frame,
        DockLayout {
            view,
            dock: Surface::in_frame(dock, frame),
            panel: panel.map(|panel| Surface::in_frame(panel, frame)),
            ring: ring
                .as_ref()
                .map(|geometry| geometry.apps.clone())
                .unwrap_or_default(),
            center: ring.as_ref().map(|geometry| geometry.center),
            metrics: dock_metrics(),
        },
    ))
}

fn anchored_rect(anchor: &DockPosition, width: f64, height: f64) -> NSRect {
    NSRect::new(
        NSPoint::new(
            f64::from(anchor.center_x) - width / 2.0,
            f64::from(anchor.bottom_y),
        ),
        NSSize::new(width, height),
    )
}

fn settings_rect(screen: NSRect, dock: NSRect, screen_width: f64) -> NSRect {
    let width = PANEL_WIDTH.min(screen_width);
    let left = screen.origin.x + SCREEN_MARGIN;
    let min_y = screen.origin.y + SCREEN_MARGIN;
    let max_y = screen.origin.y + screen.size.height - SCREEN_MARGIN;
    let above = (dock.origin.y + dock.size.height + PANEL_GAP).max(min_y);
    let below = (dock.origin.y - PANEL_GAP).min(max_y);
    let above_space = (max_y - above).max(0.0);
    let below_space = (below - min_y).max(0.0);
    let (bottom, height) = if above_space >= PANEL_HEIGHT || above_space >= below_space {
        (above, above_space.min(PANEL_HEIGHT))
    } else {
        let height = below_space.min(PANEL_HEIGHT);
        (below - height, height)
    };
    let x = (dock.origin.x + dock.size.width - width).clamp(left, left + screen_width - width);
    NSRect::new(NSPoint::new(x, bottom), NSSize::new(width, height))
}

fn contains(rect: NSRect, point: NSPoint) -> bool {
    (rect.origin.x..rect.origin.x + rect.size.width).contains(&point.x)
        && (rect.origin.y..rect.origin.y + rect.size.height).contains(&point.y)
}

fn intersects(a: NSRect, b: NSRect) -> bool {
    a.origin.x < b.origin.x + b.size.width
        && b.origin.x < a.origin.x + a.size.width
        && a.origin.y < b.origin.y + b.size.height
        && b.origin.y < a.origin.y + a.size.height
}

fn union(a: NSRect, b: NSRect) -> NSRect {
    let x = a.origin.x.min(b.origin.x);
    let y = a.origin.y.min(b.origin.y);
    let right = (a.origin.x + a.size.width).max(b.origin.x + b.size.width);
    let top = (a.origin.y + a.size.height).max(b.origin.y + b.size.height);
    NSRect::new(NSPoint::new(x, y), NSSize::new(right - x, top - y))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(x: f64, y: f64, width: f64, height: f64) -> NSRect {
        NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
    }

    #[test]
    fn shares_anchor_across_views_and_recovers_after_display_removal() {
        let primary = screen(0.0, 42.0, 1200.0, 800.0);
        let secondary = screen(-900.0, 100.0, 900.0, 620.0);
        let saved = DockPosition {
            center_x: -400,
            bottom_y: 200,
        };
        for view in [
            DockView::Dock,
            DockView::Ball,
            DockView::Settings,
            DockView::BallSettings,
        ] {
            let (frame, layout) =
                dock_layout(&[primary, secondary], Some(&saved), 400.0, 0, view).unwrap();
            assert_eq!(dock_position(layout.dock.screen_rect(frame)), saved);
            let (frame, layout) = dock_layout(&[primary], Some(&saved), 400.0, 0, view).unwrap();
            assert_eq!(
                dock_position(layout.dock.screen_rect(frame)),
                DockPosition {
                    center_x: 600,
                    bottom_y: 54
                }
            );
        }
        let (_, layout) = dock_layout(&[secondary], None, 1200.0, 0, DockView::Dock).unwrap();
        assert_eq!(layout.dock.width, 876.0);
    }

    #[test]
    fn settings_panel_fits_when_dock_is_at_the_top_and_right_edge() {
        let screen = screen(0.0, 40.0, 1024.0, 640.0);
        let saved = DockPosition {
            center_x: 990,
            bottom_y: 550,
        };
        let (frame, layout) =
            dock_layout(&[screen], Some(&saved), 320.0, 0, DockView::Settings).unwrap();
        let dock = layout.dock.screen_rect(frame);
        let panel = layout.panel.unwrap().screen_rect(frame);
        assert_eq!(dock_position(dock), saved);
        assert!(panel.origin.y + panel.size.height < dock.origin.y);
        assert!(panel.origin.x + panel.size.width <= 1024.0 - SCREEN_MARGIN);
        assert!(panel.origin.y >= 40.0 + SCREEN_MARGIN);
        assert!(panel.size.height >= 450.0);
    }

    fn point_on_screen(frame: NSRect, layout: &DockLayout, point: RingPoint) -> (f64, f64) {
        let dock = layout.dock.screen_rect(frame);
        (
            dock.origin.x + point.x,
            dock.origin.y + dock.size.height - point.y,
        )
    }

    #[test]
    fn ring_opens_around_the_ball_and_grows_a_second_circle() {
        let screen = screen(100.0, 40.0, 1600.0, 1000.0);
        let saved = DockPosition {
            center_x: 700,
            bottom_y: 400,
        };
        let (frame, layout) =
            dock_layout(&[screen], Some(&saved), 400.0, 4, DockView::Ring).unwrap();
        assert_eq!(layout.ring.len(), 4);
        let center = layout.center.unwrap();
        let (center_x, center_y) = point_on_screen(frame, &layout, center);
        assert!((center_x - f64::from(saved.center_x)).abs() < 1.0);
        assert!((center_y - (f64::from(saved.bottom_y) + BALL_SIZE / 2.0)).abs() < 1.0);
        assert!((center_x - (100.0 + 800.0)).abs() > 100.0);

        let edge = DockPosition {
            center_x: 130,
            bottom_y: 48,
        };
        let (edge_frame, _) =
            dock_layout(&[screen], Some(&edge), 400.0, 6, DockView::Ring).unwrap();
        assert!(edge_frame.origin.x >= 100.0 + SCREEN_MARGIN - 0.5);
        assert!(edge_frame.origin.y >= 40.0 + SCREEN_MARGIN - 0.5);
        assert!(edge_frame.origin.x + edge_frame.size.width <= 1700.0 - SCREEN_MARGIN + 0.5);
        assert!(edge_frame.origin.y + edge_frame.size.height <= 1040.0 - SCREEN_MARGIN + 0.5);

        let (settings_frame, settings) =
            dock_layout(&[screen], Some(&saved), 400.0, 3, DockView::BallSettings).unwrap();
        assert!(settings.panel.is_some());
        assert_eq!(
            dock_position(settings.dock.screen_rect(settings_frame)),
            saved
        );
        assert_eq!(settings.dock.width, BALL_SIZE);

        let crowded = ring_geometry(28, 430.0);
        assert_eq!(crowded.apps.len(), 28);
        let outer_slots: Vec<_> = crowded.apps.iter().filter(|slot| slot.ring == 0).collect();
        let inner_slots: Vec<_> = crowded.apps.iter().filter(|slot| slot.ring == 1).collect();
        assert!(!outer_slots.is_empty() && !inner_slots.is_empty());
        assert_eq!(outer_slots.len() + inner_slots.len(), 28);
        for (i, slot) in outer_slots.iter().enumerate() {
            assert_eq!(slot.slot_index, i);
            assert_eq!(slot.ring_count, outer_slots.len());
        }
        for (i, slot) in inner_slots.iter().enumerate() {
            assert_eq!(slot.slot_index, i);
            assert_eq!(slot.ring_count, inner_slots.len());
        }
        let outer = outer_slots[0].radius;
        let inner = inner_slots[0].radius;
        assert!(outer - inner >= RING_ICON);
        // Every pair of icons must stay at least RING_ICON apart, and none may overlap the
        // center Yin-Yang ball.
        for (i, a) in crowded.apps.iter().enumerate() {
            let dist_center = (a.x - crowded.center.x).hypot(a.y - crowded.center.y);
            assert!(
                dist_center >= CENTER_BALL_SIZE / 2.0 + RING_ICON / 2.0,
                "icon {i} overlaps center ball: dist={dist_center}"
            );
            for (j, b) in crowded.apps.iter().enumerate().skip(i + 1) {
                let dist = (a.x - b.x).hypot(a.y - b.y);
                assert!(
                    dist >= RING_ICON,
                    "icons {i} and {j} overlap: dist={dist} < {RING_ICON}"
                );
            }
        }
    }

    #[test]
    fn context_menu_spec_reflects_focus_states_and_sanitizes_labels() {
        assert_eq!(sanitize_remaining_label(Some(" 24:59 ")).as_deref(), Some("24:59"));
        assert_eq!(sanitize_remaining_label(Some("1:05:00")).as_deref(), Some("1:05:00"));
        assert_eq!(sanitize_remaining_label(Some("bad\nvalue")), None);
        assert_eq!(sanitize_remaining_label(Some("1234567890123")), None);

        let idle = build_context_menu_spec(
            &FocusMenuContext {
                status: FocusMenuStatus::Idle,
                remaining_label: None,
            },
            false,
        );
        assert!(idle.iter().any(|entry| matches!(
            entry,
            ContextMenuEntry::Item { id: "dock:focus:start:25", enabled: true, .. }
        )));
        assert!(idle.iter().any(|entry| matches!(
            entry,
            ContextMenuEntry::Item { id: "dock:key-orbit:toggle", label, enabled: true } if label == "开启显示按键"
        )));
        assert!(idle.iter().any(|entry| matches!(
            entry,
            ContextMenuEntry::Item { id: "dock:tab:tools", enabled: true, .. }
        )));
        assert!(idle.iter().any(|entry| matches!(
            entry,
            ContextMenuEntry::Item { id: "dock:quit", enabled: true, .. }
        )));

        let running = build_context_menu_spec(
            &FocusMenuContext {
                status: FocusMenuStatus::Running,
                remaining_label: Some("18:42".to_string()),
            },
            true,
        );
        assert!(running.iter().any(|entry| matches!(
            entry,
            ContextMenuEntry::Item { id: "dock:key-orbit:toggle", label, enabled: true } if label == "关闭显示按键"
        )));
        assert!(running.iter().any(|entry| matches!(
            entry,
            ContextMenuEntry::Item { id: "dock:focus:status", label, enabled: false } if label == "专注中 · 18:42"
        )));
        assert!(running.iter().any(|entry| matches!(
            entry,
            ContextMenuEntry::Item { id: "dock:focus:toggle", label, enabled: true } if label == "暂停专注"
        )));

        let paused = build_context_menu_spec(
            &FocusMenuContext {
                status: FocusMenuStatus::Paused,
                remaining_label: Some("bad!".to_string()),
            },
            false,
        );
        assert!(paused.iter().any(|entry| matches!(
            entry,
            ContextMenuEntry::Item { id: "dock:focus:status", label, enabled: false } if label == "专注已暂停"
        )));
        assert!(paused.iter().any(|entry| matches!(
            entry,
            ContextMenuEntry::Item { id: "dock:focus:toggle", label, enabled: true } if label == "继续专注"
        )));

        let completed = build_context_menu_spec(
            &FocusMenuContext {
                status: FocusMenuStatus::Completed,
                remaining_label: None,
            },
            false,
        );
        assert!(completed.iter().any(|entry| matches!(
            entry,
            ContextMenuEntry::Item { id: "dock:focus:ack", enabled: true, .. }
        )));
    }

    #[test]
    fn dock_panel_class_and_style_mask_toggle_nonactivating_panel() {
        assert_eq!(DockPanel::class().superclass(), Some(NSPanel::class()));

        let overlay_mask = panel_style_mask(NSWindowStyleMask::Borderless, true);
        assert!(overlay_mask.contains(NSWindowStyleMask::NonactivatingPanel));

        let normal_mask = panel_style_mask(
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            false,
        );
        assert!(!normal_mask.contains(NSWindowStyleMask::NonactivatingPanel));
    }

    #[test]
    fn select_orbit_screen_falls_back_near_dock_and_keeps_active_display() {
        let primary_full = screen(0.0, 0.0, 1440.0, 900.0);
        let primary_visible = screen(0.0, 72.0, 1440.0, 795.0);
        let secondary_full = screen(-1280.0, 0.0, 1280.0, 800.0);
        let secondary_visible = screen(-1280.0, 0.0, 1280.0, 775.0);
        let screens = [
            (primary_visible, primary_full),
            (secondary_visible, secondary_full),
        ];

        // Normal point inside primary visibleFrame returns primary full frame.
        let center_normal = NSPoint::new(720.0, 450.0);
        let ball_normal = screen(668.0, 398.0, 104.0, 104.0);
        assert_eq!(
            select_orbit_screen(&screens, ball_normal, center_normal),
            Some(primary_full)
        );

        // Near bottom system Dock: center falls outside visibleFrame but inside full frame.
        let center_near_dock = NSPoint::new(720.0, 56.0);
        let ball_near_dock = screen(668.0, 4.0, 104.0, 104.0);
        assert_eq!(
            select_orbit_screen(&screens, ball_near_dock, center_near_dock),
            Some(primary_full)
        );

        // Near top menu bar on secondary screen: center is above visibleFrame, inside full frame.
        let center_top_secondary = NSPoint::new(-640.0, 790.0);
        let ball_top_secondary = screen(-692.0, 738.0, 104.0, 104.0);
        assert_eq!(
            select_orbit_screen(&screens, ball_top_secondary, center_top_secondary),
            Some(secondary_full)
        );

        // Ball anchored strictly inside secondary screen does not leak to primary.
        let center_secondary = NSPoint::new(-60.0, 400.0);
        let ball_secondary = screen(-112.0, 348.0, 104.0, 104.0);
        assert_eq!(
            select_orbit_screen(&screens, ball_secondary, center_secondary),
            Some(secondary_full)
        );
    }
}
