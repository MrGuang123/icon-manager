use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use objc2::runtime::AnyObject;
use objc2::{ClassType, MainThreadMarker, MainThreadOnly, define_class, ffi};
use objc2_app_kit::{
    NSPanel, NSResponder, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize};
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, EventTarget, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

use crate::dock_window::{DOCK_LABEL, key_orbit_anchor};
use crate::error::{AppError, ErrorCode};

const ORBIT_LABEL: &str = "key-orbit";
const LAYOUT_EVENT: &str = "key-orbit-layout";
const GLYPH_EVENT: &str = "key-orbit-glyph";
const CLEAR_EVENT: &str = "key-orbit-clear";
const RADIUS_X: f64 = 76.0;
const RADIUS_Y: f64 = 46.0;
const PADDING: f64 = 15.0;
const MAX_SLOTS: usize = 16;
const LIFETIME: Duration = Duration::from_millis(2000);

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct OrbitLayout {
    center_x: f64,
    center_y: f64,
    radius_x: f64,
    radius_y: f64,
    visible_slots: usize,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GlyphEvent {
    glyph: String,
    age_ms: u64,
}

#[derive(Default)]
struct Session {
    enabled: bool,
    ready: bool,
    layout: Option<OrbitLayout>,
    pending: VecDeque<(Instant, String)>,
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
    native.setStyleMask(native.styleMask() | NSWindowStyleMask::NonactivatingPanel);
    native.setIgnoresMouseEvents(true);
    native.setHidesOnDeactivate(false);
    native.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    Ok(())
}

fn layout_orbit(center: NSPoint, screen: NSRect) -> Option<(NSRect, OrbitLayout)> {
    let horizontal_space =
        (center.x - screen.origin.x).min(screen.origin.x + screen.size.width - center.x);
    let vertical_space =
        (center.y - screen.origin.y).min(screen.origin.y + screen.size.height - center.y);
    let radius_x = (horizontal_space - PADDING).min(RADIUS_X);
    let radius_y = (vertical_space - PADDING).min(RADIUS_Y);
    if radius_x < 22.0 || radius_y < 22.0 {
        return None;
    }

    let center_x = radius_x + PADDING;
    let center_y = radius_y + PADDING;
    let scale = (radius_x / RADIUS_X).min(radius_y / RADIUS_Y);
    let visible_slots = ((MAX_SLOTS - 1) as f64 * scale).floor() as usize + 1;
    let frame = NSRect::new(
        NSPoint::new(center.x - center_x, center.y - center_y),
        NSSize::new(center_x * 2.0, center_y * 2.0),
    );
    Some((
        frame,
        OrbitLayout {
            center_x,
            center_y,
            radius_x,
            radius_y,
            visible_slots,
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
    if !state.lock().enabled {
        return Ok(());
    }
    let Some(window) = app.get_webview_window(ORBIT_LABEL) else {
        return Ok(());
    };
    let Some((center, screen, level)) = key_orbit_anchor(dock, mtm)? else {
        return clear_overlay(app, mtm);
    };
    let Some((frame, layout)) = layout_orbit(center, screen) else {
        return clear_overlay(app, mtm);
    };

    let native = native_window(&window, mtm)?;
    if native.frame() != frame {
        native.setFrame_display(frame, true);
    }
    native.setLevel(level + 1);
    let should_emit = {
        let mut session = state.lock();
        let changed = session.layout != Some(layout);
        session.layout = Some(layout);
        changed && session.ready
    };
    if should_emit {
        emit(app, LAYOUT_EVENT, layout)?;
    }
    Ok(())
}

fn valid_glyph(glyph: &str) -> bool {
    let mut chars = glyph.chars();
    chars.next().is_some_and(|char| {
        (char.is_ascii_graphic() || matches!(char, '⌘' | '⇧' | '⌥' | '⌃' | '␣' | '⏎' | '⌫'))
            && chars.next().is_none()
    })
}

#[tauri::command]
pub fn set_key_orbit_enabled(window: WebviewWindow, enabled: bool) -> Result<(), AppError> {
    require_window(&window, DOCK_LABEL)?;
    dispatch2::run_on_main(move |mtm| {
        let app = window.app_handle();
        let state = app.state::<KeyOrbitState>();
        if !enabled {
            state.lock().enabled = false;
            return clear_overlay(app, mtm);
        }

        create_overlay(app, mtm)?;
        state.lock().enabled = true;
        if let Err(error) = sync_from_dock(&window, mtm) {
            state.lock().enabled = false;
            let _ = clear_overlay(app, mtm);
            return Err(error);
        }
        Ok(())
    })
}

#[tauri::command]
pub fn push_key_orbit_glyph(window: WebviewWindow, glyph: String) -> Result<(), AppError> {
    require_window(&window, DOCK_LABEL)?;
    if !valid_glyph(&glyph) {
        return Err(AppError::new(
            ErrorCode::DockWindowError,
            "按键预览仅接收单个受支持的字符。",
        ));
    }
    dispatch2::run_on_main(move |mtm| {
        let app = window.app_handle();
        let state = app.state::<KeyOrbitState>();
        if !state.lock().enabled {
            return Ok(());
        }
        sync_from_dock(&window, mtm)?;
        {
            let mut session = state.lock();
            let Some(layout) = session.layout else {
                return Ok(());
            };
            if !session.ready {
                let now = Instant::now();
                session
                    .pending
                    .retain(|(born, _)| now.duration_since(*born) < LIFETIME);
                session.pending.push_back((now, glyph));
                while session.pending.len() > layout.visible_slots {
                    session.pending.pop_front();
                }
                return Ok(());
            }
        }
        let overlay = app
            .get_webview_window(ORBIT_LABEL)
            .ok_or_else(|| window_error("预览窗口尚未就绪。"))?;
        emit(app, GLYPH_EVENT, GlyphEvent { glyph, age_ms: 0 })?;
        let native = native_window(&overlay, mtm)?;
        if !native.isVisible() {
            native.orderFrontRegardless();
        }
        Ok(())
    })
}

#[tauri::command]
pub fn key_orbit_ready(window: WebviewWindow) -> Result<(), AppError> {
    require_window(&window, ORBIT_LABEL)?;
    dispatch2::run_on_main(move |mtm| {
        let app = window.app_handle();
        let state = app.state::<KeyOrbitState>();
        let (layout, pending) = {
            let mut session = state.lock();
            session.ready = true;
            (session.layout, std::mem::take(&mut session.pending))
        };
        if let Some(layout) = layout {
            emit(app, LAYOUT_EVENT, layout)?;
            let now = Instant::now();
            let mut show = false;
            for (born, glyph) in pending
                .into_iter()
                .filter(|(born, _)| now.duration_since(*born) < LIFETIME)
            {
                let age_ms = now.duration_since(born).as_millis() as u64;
                emit(app, GLYPH_EVENT, GlyphEvent { glyph, age_ms })?;
                show = true;
            }
            if show {
                native_window(&window, mtm)?.orderFrontRegardless();
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_single_ascii_or_display_symbol() {
        for glyph in ["A", "@", "<", "⌘", "␣"] {
            assert!(valid_glyph(glyph));
        }
        for glyph in ["", " ", "\n", "ab", "⌘A", "中"] {
            assert!(!valid_glyph(glyph));
        }
    }

    #[test]
    fn edge_layout_keeps_the_ball_anchor_and_reduces_capacity() {
        let screen = NSRect::new(NSPoint::new(-900.0, 30.0), NSSize::new(900.0, 700.0));
        let (_, centered) = layout_orbit(NSPoint::new(-450.0, 400.0), screen).unwrap();
        assert_eq!(centered.visible_slots, 16);
        let center = NSPoint::new(-836.0, 94.0);
        let (frame, layout) = layout_orbit(center, screen).unwrap();
        assert_eq!(frame.origin.x, screen.origin.x);
        assert_eq!(frame.origin.x + layout.center_x, center.x);
        assert_eq!(frame.origin.y + layout.center_y, center.y);
        assert!(layout.visible_slots < centered.visible_slots);
    }
}
