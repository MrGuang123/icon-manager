use std::sync::Mutex;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Sel};
use objc2::{MainThreadMarker, ffi, msg_send, sel};
use objc2_app_kit::{
    NSApplicationDidChangeScreenParametersNotification, NSEvent, NSScreen, NSStatusWindowLevel,
    NSWindow, NSWindowCollectionBehavior,
};
use objc2_foundation::NSArray;
use objc2_foundation::{NSNotificationCenter, NSOperationQueue, NSPoint, NSRect, NSSize};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use crate::model::{DockDisplayMode, DockPosition};
use crate::storage::{IconStore, StoreError};

pub const DOCK_LABEL: &str = "dock";
const DOCK_HEIGHT: f64 = 124.0;
const BALL_SIZE: f64 = 84.0;
/// Gear badge center, down and right from the ball center. Matches the collapsed badge.
const GEAR_OFFSET: f64 = 25.0;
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

#[derive(Clone, Serialize)]
pub struct DockLayout {
    view: DockView,
    dock: Surface,
    panel: Option<Surface>,
    #[serde(default)]
    ring: Vec<RingPoint>,
    #[serde(default)]
    center: Option<RingPoint>,
    #[serde(default)]
    gear: Option<RingPoint>,
}

#[derive(Default)]
pub struct DockWindowState(Mutex<Option<DockLayout>>);

fn window_error(error: tauri::Error) -> StoreError {
    StoreError::new("DOCK_WINDOW_ERROR", format!("无法操作程序坞窗口：{error}"))
}

fn ensure_dock(window: &WebviewWindow) -> Result<(), StoreError> {
    if window.label() != DOCK_LABEL {
        return Err(StoreError::new(
            "DOCK_WINDOW_ERROR",
            "只能操作自有程序坞窗口。",
        ));
    }
    Ok(())
}

fn present_on_spaces(native: &NSWindow) {
    // Status level and these behaviors keep a normal window visible across desktop
    // spaces and beside most fullscreen apps. A fullscreen app that takes over the
    // display can still cover it.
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

fn with_window<T>(
    window: &WebviewWindow,
    mtm: MainThreadMarker,
    f: impl FnOnce(&NSWindow, MainThreadMarker) -> T,
) -> Result<T, StoreError> {
    ensure_dock(window)?;
    let ptr = window.ns_window().map_err(window_error)?;
    // Tauri owns the NSWindow for this callback, which runs on the main thread.
    let native = unsafe { ptr.cast::<NSWindow>().as_ref() }
        .ok_or_else(|| StoreError::new("DOCK_WINDOW_ERROR", "程序坞窗口尚未就绪。"))?;
    Ok(f(native, mtm))
}

pub fn setup(app: &AppHandle, window: &WebviewWindow) -> Result<(), StoreError> {
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| StoreError::new("DOCK_WINDOW_ERROR", "无法初始化程序坞窗口。"))?;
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
        present_on_spaces(native);
        native.orderFrontRegardless();
    })?;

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
) -> Result<DockLayout, StoreError> {
    let config = IconStore::open_for_app(window.app_handle()).and_then(|store| store.load());
    let (count, saved) = config.map_or((0, None), |config| {
        (config.apps.len(), config.dock_position)
    });
    let desired_width = (112.0 + count as f64 * 58.0).max(264.0);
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
        .ok_or_else(|| StoreError::new("DOCK_WINDOW_ERROR", "无法在当前显示器上调整程序坞。"))?;
        if frame != native.frame() {
            native.setFrame_display(frame, true);
        }
        // Resizing can leave the window at a normal level, which fullscreen spaces cover.
        present_on_spaces(native);
        *window
            .state::<DockWindowState>()
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(layout.clone());
        Ok(layout)
    })?
}

#[tauri::command]
pub fn get_dock_display_mode(window: WebviewWindow) -> Result<DockDisplayMode, StoreError> {
    ensure_dock(&window)?;
    Ok(IconStore::open_for_app(window.app_handle())?
        .load()?
        .dock_display_mode)
}

#[tauri::command]
pub fn set_dock_display_mode(
    window: WebviewWindow,
    mode: DockDisplayMode,
) -> Result<(), StoreError> {
    ensure_dock(&window)?;
    let store = IconStore::open_for_app(window.app_handle())?;
    store.set_dock_display_mode(mode)
}

#[tauri::command]
pub fn fit_dock_window(window: WebviewWindow, view: DockView) -> Result<DockLayout, StoreError> {
    ensure_dock(&window)?;
    dispatch2::run_on_main(move |mtm| layout(&window, mtm, view, None))
}

#[tauri::command]
pub fn dock_pointer_inside(window: WebviewWindow) -> Result<bool, StoreError> {
    ensure_dock(&window)?;
    dispatch2::run_on_main(move |mtm| {
        with_window(&window, mtm, |native, _| {
            contains(native.frame(), NSEvent::mouseLocation())
        })
    })
}

#[tauri::command]
pub fn begin_dock_drag(window: WebviewWindow) -> Result<DockPosition, StoreError> {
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
pub fn finish_dock_drag(window: WebviewWindow, start: DockPosition) -> Result<bool, StoreError> {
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

const RING_ICON: f64 = 64.0;
const RING_PITCH: f64 = 100.0;
const RING_MIN_RADIUS: f64 = 84.0;
const RING_PAD: f64 = 22.0;

struct RingGeometry {
    width: f64,
    height: f64,
    center: RingPoint,
    gear: RingPoint,
    apps: Vec<RingPoint>,
}

fn ring_capacity(radius: f64) -> usize {
    ((std::f64::consts::TAU * radius) / RING_PITCH)
        .floor()
        .max(1.0) as usize
}

fn ring_radius_for(count: usize) -> f64 {
    if count == 0 {
        return RING_MIN_RADIUS;
    }
    (count as f64 * RING_PITCH / std::f64::consts::TAU).max(RING_MIN_RADIUS)
}

fn place_arc(center: &RingPoint, radius: f64, count: usize, out: &mut Vec<RingPoint>) {
    for index in 0..count {
        let angle =
            -std::f64::consts::FRAC_PI_2 + std::f64::consts::TAU * index as f64 / count as f64;
        out.push(RingPoint {
            x: center.x + radius * angle.cos(),
            y: center.y + radius * angle.sin(),
        });
    }
}

fn gear_point(center: RingPoint) -> RingPoint {
    RingPoint {
        x: center.x + GEAR_OFFSET,
        y: center.y + GEAR_OFFSET,
    }
}

fn ring_geometry(count: usize, max_span: f64) -> RingGeometry {
    if count == 0 {
        let center = RingPoint {
            x: BALL_SIZE / 2.0,
            y: BALL_SIZE / 2.0,
        };
        return RingGeometry {
            width: BALL_SIZE,
            height: BALL_SIZE,
            center,
            gear: gear_point(center),
            apps: Vec::new(),
        };
    }
    let max_radius = ((max_span - RING_PAD * 2.0 - RING_ICON) / 2.0).max(RING_MIN_RADIUS);
    let wanted = ring_radius_for(count);
    let (outer, inner, outer_count) = if wanted <= max_radius && ring_capacity(wanted) >= count {
        (wanted.min(max_radius), None, count)
    } else {
        let outer = max_radius;
        let outer_count = ring_capacity(outer).min(count);
        let rest = count - outer_count;
        let inner = (rest > 0).then(|| ring_radius_for(rest).min((outer - RING_PITCH).max(RING_ICON)));
        (outer, inner, outer_count)
    };
    let extent = outer + RING_ICON / 2.0 + RING_PAD;
    let center = RingPoint {
        x: extent,
        y: extent,
    };
    let mut apps = Vec::with_capacity(count);
    place_arc(&center, outer, outer_count, &mut apps);
    if let Some(inner) = inner {
        place_arc(&center, inner, count - outer_count, &mut apps);
    }
    RingGeometry {
        width: extent * 2.0,
        height: extent * 2.0,
        center,
        gear: gear_point(center),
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
            gear: ring.as_ref().map(|geometry| geometry.gear),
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
        let gear = layout.gear.unwrap();
        let (center_x, center_y) = point_on_screen(frame, &layout, center);
        assert!((center_x - f64::from(saved.center_x)).abs() < 1.0);
        assert!((center_y - (f64::from(saved.bottom_y) + BALL_SIZE / 2.0)).abs() < 1.0);
        assert!((gear.x - center.x - GEAR_OFFSET).abs() < 0.1);
        assert!((gear.y - center.y - GEAR_OFFSET).abs() < 0.1);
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
        assert!(crowded.apps.len() == 28);
        let outer = crowded
            .apps
            .iter()
            .map(|point| (point.y - crowded.center.y).hypot(point.x - crowded.center.x))
            .fold(0.0_f64, f64::max);
        let inner = crowded
            .apps
            .iter()
            .map(|point| (point.y - crowded.center.y).hypot(point.x - crowded.center.x))
            .fold(outer, f64::min);
        assert!(outer - inner > 40.0);
    }
}
