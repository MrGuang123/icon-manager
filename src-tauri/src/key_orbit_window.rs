use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use objc2::runtime::AnyObject;
use objc2::{ClassType, MainThreadMarker, MainThreadOnly, define_class, ffi};
use objc2_app_kit::{
    NSPanel, NSResponder, NSStatusWindowLevel, NSWindow, NSWindowCollectionBehavior,
    NSWindowStyleMask,
};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize};
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, EventTarget, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

use crate::dock_window::{
    DOCK_CONTEXT_ACTION_EVENT, DOCK_LABEL, DockView, KeyOrbitAnchor, current_view, key_orbit_anchor,
};
use crate::error::{AppError, ErrorCode};
use crate::key_orbit_input;
use crate::model::{
    KeyOrbitDuration, KeyOrbitFilterMode, KeyOrbitFontSize, KeyOrbitTheme,
};
use crate::storage::{IconStore, KeyOrbitPreferencesUpdate};

const ORBIT_LABEL: &str = "key-orbit";
const LAYOUT_EVENT: &str = "key-orbit-layout";
const GLYPH_EVENT: &str = "key-orbit-glyph";
const CLEAR_EVENT: &str = "key-orbit-clear";
pub const STATUS_EVENT: &str = "key-orbit-status-changed";
const RADIUS_X: f64 = 76.0;
const RADIUS_Y: f64 = 46.0;
const PADDING: f64 = 30.0;
const MAX_SLOTS: usize = 16;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyOrbitStatus {
    pub enabled: bool,
    pub permission_granted: bool,
    pub theme: KeyOrbitTheme,
    pub filter_mode: KeyOrbitFilterMode,
    pub excluded_bundle_ids: Vec<String>,
    pub font_size: KeyOrbitFontSize,
    pub duration: KeyOrbitDuration,
    pub combine_shortcuts: bool,
    pub combine_repeats: bool,
}

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct OrbitLayout {
    center_x: f64,
    center_y: f64,
    radius_x: f64,
    radius_y: f64,
    visible_slots: usize,
    focus_ring_active: bool,
    theme: KeyOrbitTheme,
    font_scale: f64,
    lifetime_ms: u64,
    combine_repeats: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GlyphKind {
    #[default]
    Normal,
    Modifier,
    Action,
    Combo,
    Lock,
    Ime,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GlyphEvent {
    glyph: String,
    kind: GlyphKind,
    age_ms: u64,
    seq: u64,
}

#[derive(Default)]
struct Session {
    enabled: bool,
    ready: bool,
    focus_ring_active: bool,
    theme: KeyOrbitTheme,
    filter_mode: KeyOrbitFilterMode,
    excluded_bundle_ids: Vec<String>,
    font_size: KeyOrbitFontSize,
    duration: KeyOrbitDuration,
    combine_shortcuts: bool,
    combine_repeats: bool,
    layout: Option<OrbitLayout>,
    pending: VecDeque<(Instant, String, GlyphKind)>,
    activity_seq: u64,
}

impl Session {
    fn lifetime(&self) -> Duration {
        Duration::from_millis(self.duration.lifetime_ms())
    }

    fn next_seq(&mut self) -> u64 {
        self.activity_seq = self.activity_seq.saturating_add(1);
        self.activity_seq
    }

    fn should_hide_for_idle(&self, last_seq: u64) -> bool {
        self.pending.is_empty() && self.activity_seq == last_seq
    }
}

#[derive(Default)]
pub struct KeyOrbitState(Mutex<Session>);

impl KeyOrbitState {
    fn lock(&self) -> std::sync::MutexGuard<'_, Session> {
        self.0.lock().unwrap_or_else(|error| error.into_inner())
    }
}

define_class!(
    #[unsafe(super(NSPanel, NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "IconManagerKeyOrbitPanel"]
    struct KeyOrbitPanel;

    impl KeyOrbitPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            false
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main_window(&self) -> bool {
            false
        }
    }
);

fn window_error(error: impl std::fmt::Display) -> AppError {
    AppError::new(
        ErrorCode::DockWindowError,
        format!("无法显示按键环绕：{error}"),
    )
}

fn require_window(window: &WebviewWindow, label: &str) -> Result<(), AppError> {
    if window.label() != label {
        return Err(AppError::new(
            ErrorCode::PermissionDenied,
            "此窗口不能操作按键环绕预览。",
        ));
    }
    Ok(())
}

fn native_window(window: &WebviewWindow, _mtm: MainThreadMarker) -> Result<&NSWindow, AppError> {
    let ptr = window.ns_window().map_err(window_error)?;
    // The webview owns this native window. All access here takes place on the main thread.
    unsafe { ptr.cast::<NSWindow>().as_ref() }.ok_or_else(|| window_error("预览窗口尚未就绪。"))
}

fn overlay_style_mask(
    current: NSWindowStyleMask,
    fullscreen_overlay: bool,
) -> NSWindowStyleMask {
    if fullscreen_overlay {
        current | NSWindowStyleMask::NonactivatingPanel
    } else {
        current & !NSWindowStyleMask::NonactivatingPanel
    }
}

fn present_overlay_on_spaces(native: &NSWindow, fullscreen_overlay: bool, level: isize) {
    if let Some(panel) = native.downcast_ref::<NSPanel>() {
        let target_mask = overlay_style_mask(panel.styleMask(), fullscreen_overlay);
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
    native.setIgnoresMouseEvents(true);
    native.setHidesOnDeactivate(false);
    native.setLevel(level);
    native.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
}

fn create_overlay(app: &AppHandle, mtm: MainThreadMarker) -> Result<(), AppError> {
    if app.get_webview_window(ORBIT_LABEL).is_some() {
        return Ok(());
    }
    let window = WebviewWindowBuilder::new(
        app,
        ORBIT_LABEL,
        WebviewUrl::App("index.html?view=key-orbit".into()),
    )
    .title("按键环绕")
    .inner_size(2.0 * (RADIUS_X + PADDING), 2.0 * (RADIUS_Y + PADDING))
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .visible(false)
    .focused(false)
    .focusable(false)
    .resizable(false)
    .disable_drag_drop_handler()
    .build()
    .map_err(window_error)?;
    let native = match native_window(&window, mtm) {
        Ok(native) => native,
        Err(error) => {
            let _ = window.destroy();
            return Err(error);
        }
    };
    // Like the Dock panel, this zero-ivar subclass preserves the original window layout.
    unsafe {
        ffi::object_setClass(
            std::ptr::from_ref(native).cast_mut().cast::<AnyObject>(),
            KeyOrbitPanel::class(),
        );
    }
    present_overlay_on_spaces(native, true, NSStatusWindowLevel + 1);
    Ok(())
}

fn layout_orbit(
    center: NSPoint,
    screen: NSRect,
    focus_ring_active: bool,
    theme: KeyOrbitTheme,
    font_size: KeyOrbitFontSize,
    duration: KeyOrbitDuration,
    combine_repeats: bool,
) -> Option<(NSRect, OrbitLayout)> {
    let font_scale = font_size.scale();
    let radius_x = RADIUS_X * font_scale;
    let radius_y = RADIUS_Y * font_scale;
    let padding = PADDING * font_scale;
    let half_w = radius_x + padding;
    let half_h = radius_y + padding;
    let left = (center.x - half_w).max(screen.origin.x);
    let right = (center.x + half_w).min(screen.origin.x + screen.size.width);
    let bottom = (center.y - half_h).max(screen.origin.y);
    let top = (center.y + half_h).min(screen.origin.y + screen.size.height);
    let width = right - left;
    let height = top - bottom;
    if width < 1.0 || height < 1.0 {
        return None;
    }

    let frame = NSRect::new(NSPoint::new(left, bottom), NSSize::new(width, height));
    Some((
        frame,
        OrbitLayout {
            center_x: center.x - left,
            center_y: top - center.y,
            radius_x,
            radius_y,
            visible_slots: MAX_SLOTS,
            focus_ring_active,
            theme,
            font_scale,
            lifetime_ms: duration.lifetime_ms(),
            combine_repeats,
        },
    ))
}

fn emit<S: Serialize + Clone>(app: &AppHandle, event: &str, payload: S) -> Result<(), AppError> {
    app.emit_to(EventTarget::webview_window(ORBIT_LABEL), event, payload)
        .map_err(window_error)
}

fn clear_overlay(app: &AppHandle, mtm: MainThreadMarker) -> Result<(), AppError> {
    let state = app.state::<KeyOrbitState>();
    let should_clear = {
        let mut session = state.lock();
        session.pending.clear();
        session.layout.take().is_some() && session.ready
    };
    if let Some(window) = app.get_webview_window(ORBIT_LABEL) {
        native_window(&window, mtm)?.orderOut(None);
        if should_clear {
            emit(app, CLEAR_EVENT, ())?;
        }
    }
    Ok(())
}

pub fn sync_from_dock(dock: &WebviewWindow, mtm: MainThreadMarker) -> Result<(), AppError> {
    let app = dock.app_handle();
    let state = app.state::<KeyOrbitState>();
    let (enabled, focus_ring_active, theme, font_size, duration, combine_repeats, lifetime) = {
        let session = state.lock();
        (
            session.enabled,
            session.focus_ring_active,
            session.theme,
            session.font_size,
            session.duration,
            session.combine_repeats,
            session.lifetime(),
        )
    };
    if !enabled {
        return Ok(());
    }
    let Some(window) = app.get_webview_window(ORBIT_LABEL) else {
        return Ok(());
    };
    let Some(KeyOrbitAnchor {
        center,
        screen,
        level,
        fullscreen_overlay,
    }) = key_orbit_anchor(dock, mtm)?
    else {
        return clear_overlay(app, mtm);
    };
    let Some((frame, layout)) = layout_orbit(
        center,
        screen,
        focus_ring_active,
        theme,
        font_size,
        duration,
        combine_repeats,
    ) else {
        return clear_overlay(app, mtm);
    };

    let native = native_window(&window, mtm)?;
    if native.frame() != frame {
        native.setFrame_display(frame, true);
    }
    present_overlay_on_spaces(native, fullscreen_overlay, level + 1);
    let (should_emit, pending) = {
        let mut session = state.lock();
        let changed = session.layout != Some(layout);
        session.layout = Some(layout);
        let pending = if session.ready && !session.pending.is_empty() {
            std::mem::take(&mut session.pending)
        } else {
            VecDeque::new()
        };
        (changed && session.ready, pending)
    };
    if should_emit {
        emit(app, LAYOUT_EVENT, layout)?;
    }
    if !pending.is_empty() {
        let now = Instant::now();
        let mut show = false;
        for (born, glyph, kind) in pending
            .into_iter()
            .filter(|(born, _, _)| now.duration_since(*born) < lifetime)
        {
            let age_ms = now.duration_since(born).as_millis() as u64;
            let seq = state.lock().next_seq();
            emit(app, GLYPH_EVENT, GlyphEvent { glyph, kind, age_ms, seq })?;
            show = true;
        }
        if show && !native.isVisible() {
            native.orderFrontRegardless();
        }
    }
    Ok(())
}

pub fn sync_fullscreen_from_dock(
    dock: &WebviewWindow,
    mtm: MainThreadMarker,
    fullscreen_overlay: bool,
) -> Result<(), AppError> {
    sync_from_dock(dock, mtm)?;
    let app = dock.app_handle();
    if let Some(window) = app.get_webview_window(ORBIT_LABEL) {
        let native = native_window(&window, mtm)?;
        if native.isVisible() {
            if fullscreen_overlay {
                native.orderOut(None);
            }
            native.orderFrontRegardless();
        }
    }
    Ok(())
}

fn valid_glyph_event(glyph: &str, kind: GlyphKind) -> bool {
    match kind {
        GlyphKind::Lock => glyph == "__LOCK__",
        GlyphKind::Ime => matches!(glyph, "中" | "あ" | "한" | "A"),
        GlyphKind::Normal => {
            let mut chars = glyph.chars();
            chars.next().is_some_and(|ch| ch.is_ascii_graphic()) && chars.next().is_none()
        }
        GlyphKind::Modifier => {
            let mut chars = glyph.chars();
            chars.next().is_some_and(is_modifier_char) && chars.next().is_none()
        }
        GlyphKind::Action => is_action_glyph(glyph),
        GlyphKind::Combo => is_valid_combo_glyph(glyph),
    }
}

pub(crate) fn classify_single_glyph(glyph: &str) -> GlyphKind {
    let mut chars = glyph.chars();
    if let Some(ch) = chars.next()
        && chars.next().is_none()
        && is_modifier_char(ch)
    {
        return GlyphKind::Modifier;
    }
    if is_action_glyph(glyph) {
        return GlyphKind::Action;
    }
    GlyphKind::Normal
}

fn is_modifier_char(ch: char) -> bool {
    matches!(ch, '⌘' | '⇧' | '⌥' | '⌃' | '⇪')
}

fn is_action_glyph(glyph: &str) -> bool {
    if is_function_key_glyph(glyph) {
        return true;
    }
    let mut chars = glyph.chars();
    chars.next().is_some_and(is_action_symbol_char) && chars.next().is_none()
}

fn is_valid_combo_glyph(glyph: &str) -> bool {
    const ORDER: [char; 4] = ['⌃', '⌥', '⇧', '⌘'];
    let mut min_order = 0usize;
    let mut mod_count = 0usize;
    let mut rest_offset = 0usize;
    for (idx, ch) in glyph.char_indices() {
        if let Some(pos) = ORDER.iter().position(|item| *item == ch) {
            if pos < min_order {
                return false;
            }
            min_order = pos + 1;
            mod_count += 1;
            rest_offset = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    if mod_count == 0 || rest_offset >= glyph.len() {
        return false;
    }
    let rest = &glyph[rest_offset..];
    valid_glyph_event(rest, GlyphKind::Normal) || valid_glyph_event(rest, GlyphKind::Action)
}

#[cfg(test)]
fn valid_glyph(glyph: &str) -> bool {
    valid_glyph_event(glyph, classify_single_glyph(glyph))
}

fn is_function_key_glyph(glyph: &str) -> bool {
    matches!(
        glyph,
        "F1" | "F2"
            | "F3"
            | "F4"
            | "F5"
            | "F6"
            | "F7"
            | "F8"
            | "F9"
            | "F10"
            | "F11"
            | "F12"
    )
}

fn is_action_symbol_char(ch: char) -> bool {
    matches!(
        ch,
        '␣' | '⏎' | '⌫' | '⇥' | '⎋' | '⌦' | '↖' | '↘' | '⇞' | '⇟' | '←' | '→' | '↑' | '↓'
    )
}

pub fn initialize_from_store(app: &AppHandle) {
    if let Ok(config) = IconStore::open_for_app(app).and_then(|store| store.load()) {
        let state = app.state::<KeyOrbitState>();
        let mut session = state.lock();
        session.theme = config.key_orbit_theme;
        session.filter_mode = config.key_orbit_filter_mode;
        session.excluded_bundle_ids = config.key_orbit_excluded_bundle_ids;
        session.font_size = config.key_orbit_font_size;
        session.duration = config.key_orbit_duration;
        session.combine_shortcuts = config.key_orbit_combine_shortcuts;
        session.combine_repeats = config.key_orbit_combine_repeats;
    }
}

pub(crate) fn current_input_policy(app: &AppHandle) -> (KeyOrbitFilterMode, bool, Vec<String>) {
    let state = app.state::<KeyOrbitState>();
    let session = state.lock();
    (
        session.filter_mode,
        session.combine_shortcuts,
        session.excluded_bundle_ids.clone(),
    )
}

pub fn is_enabled(app: &AppHandle) -> bool {
    app.state::<KeyOrbitState>().lock().enabled
}

fn current_status(app: &AppHandle) -> KeyOrbitStatus {
    let state = app.state::<KeyOrbitState>();
    let session = state.lock();
    KeyOrbitStatus {
        enabled: session.enabled,
        permission_granted: key_orbit_input::has_input_monitoring_access(),
        theme: session.theme,
        filter_mode: session.filter_mode,
        excluded_bundle_ids: session.excluded_bundle_ids.clone(),
        font_size: session.font_size,
        duration: session.duration,
        combine_shortcuts: session.combine_shortcuts,
        combine_repeats: session.combine_repeats,
    }
}

fn emit_status(app: &AppHandle, status: &KeyOrbitStatus) {
    let _ = app.emit_to(EventTarget::webview_window(DOCK_LABEL), STATUS_EVENT, status);
}

fn queue_pending_glyph(session: &mut Session, glyph: String, kind: GlyphKind, capacity: usize) {
    let now = Instant::now();
    let lifetime = session.lifetime();
    session
        .pending
        .retain(|(born, _, _)| now.duration_since(*born) < lifetime);
    session.pending.push_back((now, glyph, kind));
    while session.pending.len() > capacity.max(1) {
        session.pending.pop_front();
    }
    session.next_seq();
}

pub fn shutdown(app: &AppHandle) {
    let state = app.state::<KeyOrbitState>();
    state.lock().enabled = false;
    if let Some(mtm) = MainThreadMarker::new() {
        key_orbit_input::stop_tap(mtm);
        let _ = clear_overlay(app, mtm);
    }
}

pub fn handle_captured_glyph(
    app: &AppHandle,
    glyph: String,
    kind: GlyphKind,
    mtm: MainThreadMarker,
) {
    if !valid_glyph_event(&glyph, kind) || !is_enabled(app) {
        return;
    }
    let Some(dock) = app.get_webview_window(DOCK_LABEL) else {
        return;
    };
    let Some(view) = current_view(&dock) else {
        return;
    };
    let state = app.state::<KeyOrbitState>();

    if matches!(view, DockView::Ring) {
        let mut session = state.lock();
        let capacity = session.layout.map_or(MAX_SLOTS, |layout| layout.visible_slots);
        queue_pending_glyph(&mut session, glyph, kind, capacity);
        drop(session);
        let _ = app.emit_to(
            EventTarget::webview_window(DOCK_LABEL),
            DOCK_CONTEXT_ACTION_EVENT,
            "ring:collapse-for-key",
        );
        return;
    }

    if !matches!(view, DockView::Ball | DockView::BallSettings) {
        return;
    }

    if sync_from_dock(&dock, mtm).is_err() {
        return;
    }
    let seq = {
        let mut session = state.lock();
        let Some(layout) = session.layout else {
            return;
        };
        if !session.ready {
            queue_pending_glyph(&mut session, glyph, kind, layout.visible_slots);
            return;
        }
        session.next_seq()
    };
    let Some(overlay) = app.get_webview_window(ORBIT_LABEL) else {
        return;
    };
    if emit(
        app,
        GLYPH_EVENT,
        GlyphEvent {
            glyph,
            kind,
            age_ms: 0,
            seq,
        },
    )
    .is_err()
    {
        return;
    }
    if let Ok(native) = native_window(&overlay, mtm)
        && !native.isVisible()
    {
        native.orderFrontRegardless();
    }
}

#[tauri::command]
pub fn get_key_orbit_status(window: WebviewWindow) -> Result<KeyOrbitStatus, AppError> {
    require_window(&window, DOCK_LABEL)?;
    Ok(current_status(window.app_handle()))
}

#[tauri::command]
pub fn open_input_monitoring_settings(window: WebviewWindow) -> Result<(), AppError> {
    require_window(&window, DOCK_LABEL)?;
    dispatch2::run_on_main(|_| key_orbit_input::open_input_monitoring_settings())
}

#[tauri::command]
pub fn set_key_orbit_enabled(
    window: WebviewWindow,
    enabled: bool,
) -> Result<KeyOrbitStatus, AppError> {
    require_window(&window, DOCK_LABEL)?;
    dispatch2::run_on_main(move |mtm| {
        let app = window.app_handle();
        let state = app.state::<KeyOrbitState>();
        if !enabled {
            key_orbit_input::stop_tap(mtm);
            state.lock().enabled = false;
            clear_overlay(app, mtm)?;
            let status = current_status(app);
            emit_status(app, &status);
            return Ok(status);
        }

        if !key_orbit_input::has_input_monitoring_access() {
            let _ = key_orbit_input::request_input_monitoring_access();
            let status = current_status(app);
            emit_status(app, &status);
            return Err(AppError::new(
                ErrorCode::PermissionDenied,
                "需要「输入监控」权限才能实时显示键盘按键。若系统设置中开关已是打开状态但仍提示未授权（常见于版本升级或重新打包后），请先在「输入监控」中选中 Icon Manager 点「-」移除旧记录，再点「+」重新添加并重启应用。",
            ));
        }

        create_overlay(app, mtm)?;
        if let Err(error) = key_orbit_input::start_tap(app.clone(), mtm) {
            state.lock().enabled = false;
            let _ = clear_overlay(app, mtm);
            let status = current_status(app);
            emit_status(app, &status);
            return Err(error);
        }
        state.lock().enabled = true;
        if let Err(error) = sync_from_dock(&window, mtm) {
            key_orbit_input::stop_tap(mtm);
            state.lock().enabled = false;
            let _ = clear_overlay(app, mtm);
            let status = current_status(app);
            emit_status(app, &status);
            return Err(error);
        }
        let status = current_status(app);
        emit_status(app, &status);
        Ok(status)
    })
}

#[tauri::command]
pub fn key_orbit_ready(window: WebviewWindow) -> Result<(), AppError> {
    require_window(&window, ORBIT_LABEL)?;
    dispatch2::run_on_main(move |mtm| {
        let app = window.app_handle();
        let state = app.state::<KeyOrbitState>();
        let (layout, pending, lifetime) = {
            let mut session = state.lock();
            session.ready = true;
            (
                session.layout,
                std::mem::take(&mut session.pending),
                session.lifetime(),
            )
        };
        if let Some(layout) = layout {
            emit(app, LAYOUT_EVENT, layout)?;
            let now = Instant::now();
            let mut show = false;
            for (born, glyph, kind) in pending
                .into_iter()
                .filter(|(born, _, _)| now.duration_since(*born) < lifetime)
            {
                let age_ms = now.duration_since(born).as_millis() as u64;
                let seq = state.lock().next_seq();
                emit(app, GLYPH_EVENT, GlyphEvent { glyph, kind, age_ms, seq })?;
                show = true;
            }
            if show {
                native_window(&window, mtm)?.orderFrontRegardless();
            }
        }
        Ok(())
    })
}

#[tauri::command]
pub fn hide_key_orbit_if_idle(window: WebviewWindow, last_seq: u64) -> Result<(), AppError> {
    require_window(&window, ORBIT_LABEL)?;
    dispatch2::run_on_main(move |mtm| {
        let app = window.app_handle();
        let should_hide = app
            .state::<KeyOrbitState>()
            .lock()
            .should_hide_for_idle(last_seq);
        if should_hide {
            native_window(&window, mtm)?.orderOut(None);
        }
        Ok(())
    })
}

#[tauri::command]
pub fn set_key_orbit_theme(
    window: WebviewWindow,
    theme: KeyOrbitTheme,
) -> Result<KeyOrbitStatus, AppError> {
    require_window(&window, DOCK_LABEL)?;
    let app = window.app_handle();
    IconStore::open_for_app(app)?.set_key_orbit_theme(theme)?;
    dispatch2::run_on_main(move |_| {
        let app = window.app_handle();
        let state = app.state::<KeyOrbitState>();
        let updated_layout = {
            let mut session = state.lock();
            session.theme = theme;
            let should_emit = session.enabled && session.ready;
            if let Some(layout) = session.layout.as_mut()
                && layout.theme != theme
            {
                layout.theme = theme;
                should_emit.then_some(*layout)
            } else {
                None
            }
        };
        if let Some(layout) = updated_layout {
            emit(app, LAYOUT_EVENT, layout)?;
        }
        let status = current_status(app);
        emit_status(app, &status);
        Ok(status)
    })
}

#[tauri::command]
pub fn update_key_orbit_preferences(
    window: WebviewWindow,
    preferences: KeyOrbitPreferencesUpdate,
) -> Result<KeyOrbitStatus, AppError> {
    require_window(&window, DOCK_LABEL)?;
    let app = window.app_handle();
    let config = IconStore::open_for_app(app)?.update_key_orbit_preferences(preferences)?;
    dispatch2::run_on_main(move |mtm| {
        let app = window.app_handle();
        let state = app.state::<KeyOrbitState>();
        let enabled = {
            let mut session = state.lock();
            session.filter_mode = config.key_orbit_filter_mode;
            session.excluded_bundle_ids = config.key_orbit_excluded_bundle_ids;
            session.font_size = config.key_orbit_font_size;
            session.duration = config.key_orbit_duration;
            session.combine_shortcuts = config.key_orbit_combine_shortcuts;
            session.combine_repeats = config.key_orbit_combine_repeats;
            session.enabled
        };
        if enabled {
            sync_from_dock(&window, mtm)?;
        }
        let status = current_status(app);
        emit_status(app, &status);
        Ok(status)
    })
}

#[tauri::command]
pub fn set_key_orbit_focus_ring(window: WebviewWindow, active: bool) -> Result<(), AppError> {
    require_window(&window, DOCK_LABEL)?;
    dispatch2::run_on_main(move |_| {
        let app = window.app_handle();
        let state = app.state::<KeyOrbitState>();
        let updated_layout = {
            let mut session = state.lock();
            session.focus_ring_active = active;
            let should_emit = session.enabled && session.ready;
            if let Some(layout) = session.layout.as_mut()
                && layout.focus_ring_active != active
            {
                layout.focus_ring_active = active;
                should_emit.then_some(*layout)
            } else {
                None
            }
        };
        if let Some(layout) = updated_layout {
            emit(app, LAYOUT_EVENT, layout)?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_single_ascii_or_display_symbol() {
        for glyph in [
            "A", "@", "<", "⌘", "⇧", "⌥", "⌃", "⇪", "␣", "⏎", "⌫", "⇥", "⎋", "⌦", "↖", "↘",
            "⇞", "⇟", "←", "→", "↑", "↓", "F1", "F10", "F12",
        ] {
            assert!(valid_glyph(glyph));
        }
        for glyph in ["", " ", "\n", "ab", "F0", "F13", "⌘A", "中"] {
            assert!(!valid_glyph(glyph));
        }

        assert!(valid_glyph_event("__LOCK__", GlyphKind::Lock));
        assert!(!valid_glyph_event("🔒", GlyphKind::Lock));
        assert!(valid_glyph_event("中", GlyphKind::Ime));
        assert!(valid_glyph_event("あ", GlyphKind::Ime));
        assert!(valid_glyph_event("한", GlyphKind::Ime));
        assert!(valid_glyph_event("A", GlyphKind::Ime));
        assert!(!valid_glyph_event("B", GlyphKind::Ime));

        assert!(valid_glyph_event("⌘C", GlyphKind::Combo));
        assert!(valid_glyph_event("⇧⌘A", GlyphKind::Combo));
        assert!(valid_glyph_event("⌃⌥⇧⌘F12", GlyphKind::Combo));
        assert!(!valid_glyph_event("⌘⇧A", GlyphKind::Combo));
        assert!(!valid_glyph_event("A", GlyphKind::Combo));
        assert!(!valid_glyph_event("⌘", GlyphKind::Combo));
    }

    #[test]
    fn edge_layout_clips_to_current_display_while_preserving_orbit_and_ball_anchor() {
        let screen = NSRect::new(NSPoint::new(-900.0, 30.0), NSSize::new(900.0, 700.0));
        let (centered_frame, centered) = layout_orbit(
            NSPoint::new(-450.0, 400.0),
            screen,
            false,
            KeyOrbitTheme::Gold,
            KeyOrbitFontSize::Medium,
            KeyOrbitDuration::Medium,
            false,
        )
        .unwrap();
        assert_eq!(centered.visible_slots, MAX_SLOTS);
        assert_eq!(centered.radius_x, RADIUS_X);
        assert_eq!(centered.radius_y, RADIUS_Y);
        assert_eq!(centered.font_scale, 1.0);
        assert_eq!(centered.lifetime_ms, 2000);
        assert!(!centered.combine_repeats);
        assert!(!centered.focus_ring_active);
        assert_eq!(centered.theme, KeyOrbitTheme::Gold);
        assert_eq!(centered_frame.size.width, 2.0 * (RADIUS_X + PADDING));
        assert_eq!(centered_frame.size.height, 2.0 * (RADIUS_Y + PADDING));

        // Near bottom-left edge of a negative-x secondary display: keep full orbit and clip to screen.
        let left_bottom = NSPoint::new(-864.0, 66.0);
        let (lb_frame, lb_layout) = layout_orbit(
            left_bottom,
            screen,
            true,
            KeyOrbitTheme::Jade,
            KeyOrbitFontSize::Small,
            KeyOrbitDuration::Short,
            true,
        )
        .unwrap();
        assert_eq!(lb_frame.origin.x, screen.origin.x);
        assert_eq!(lb_frame.origin.y, screen.origin.y);
        assert_eq!(lb_layout.radius_x, RADIUS_X * 0.85);
        assert_eq!(lb_layout.radius_y, RADIUS_Y * 0.85);
        assert_eq!(lb_layout.font_scale, 0.85);
        assert_eq!(lb_layout.lifetime_ms, 1500);
        assert!(lb_layout.combine_repeats);
        assert_eq!(lb_layout.visible_slots, MAX_SLOTS);
        assert!(lb_layout.focus_ring_active);
        assert_eq!(lb_layout.theme, KeyOrbitTheme::Jade);
        assert_eq!(lb_frame.origin.x + lb_layout.center_x, left_bottom.x);
        assert_eq!(
            lb_frame.origin.y + lb_frame.size.height - lb_layout.center_y,
            left_bottom.y
        );

        // Near top-right edge: frame never spills past screen max-x or max-y.
        let right_top = NSPoint::new(-24.0, 708.0);
        let (rt_frame, rt_layout) = layout_orbit(
            right_top,
            screen,
            false,
            KeyOrbitTheme::Aurora,
            KeyOrbitFontSize::Large,
            KeyOrbitDuration::Long,
            false,
        )
        .unwrap();
        assert_eq!(
            rt_frame.origin.x + rt_frame.size.width,
            screen.origin.x + screen.size.width
        );
        assert_eq!(
            rt_frame.origin.y + rt_frame.size.height,
            screen.origin.y + screen.size.height
        );
        assert_eq!(rt_layout.radius_x, RADIUS_X * 1.2);
        assert_eq!(rt_layout.radius_y, RADIUS_Y * 1.2);
        assert_eq!(rt_layout.lifetime_ms, 3000);
        assert_eq!(rt_layout.theme, KeyOrbitTheme::Aurora);
        assert_eq!(rt_frame.origin.x + rt_layout.center_x, right_top.x);
        assert_eq!(
            rt_frame.origin.y + rt_frame.size.height - rt_layout.center_y,
            right_top.y
        );

        // Completely off-screen returns None.
        assert!(
            layout_orbit(
                NSPoint::new(300.0, 400.0),
                screen,
                false,
                KeyOrbitTheme::Gold,
                KeyOrbitFontSize::Medium,
                KeyOrbitDuration::Medium,
                false,
            )
            .is_none()
        );
    }

    #[test]
    fn overlay_style_mask_toggles_nonactivating_panel() {
        let overlay = overlay_style_mask(NSWindowStyleMask::Borderless, true);
        assert!(overlay.contains(NSWindowStyleMask::NonactivatingPanel));

        let regular = overlay_style_mask(
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            false,
        );
        assert!(!regular.contains(NSWindowStyleMask::NonactivatingPanel));
    }

    #[test]
    fn idle_hide_respects_sequence_and_pending_queue() {
        let mut session = Session::default();
        let seq1 = session.next_seq();
        assert!(session.should_hide_for_idle(seq1));

        let seq2 = session.next_seq();
        assert!(!session.should_hide_for_idle(seq1));
        assert!(session.should_hide_for_idle(seq2));

        session
            .pending
            .push_back((Instant::now(), "A".to_string(), GlyphKind::Normal));
        assert!(!session.should_hide_for_idle(seq2));
        session.pending.clear();
        assert!(session.should_hide_for_idle(seq2));
    }
}
