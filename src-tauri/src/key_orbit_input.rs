use std::cell::{Cell, RefCell};
use std::ffi::{CStr, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};

use objc2::MainThreadMarker;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};
use tauri::AppHandle;

use crate::error::{AppError, ErrorCode};
use crate::key_orbit_window::{
    GlyphKind, classify_single_glyph, current_input_policy, handle_captured_glyph,
};
use crate::model::KeyOrbitFilterMode;

const INPUT_MONITORING_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent";

const K_CG_SESSION_EVENT_TAP: u32 = 1;
const K_CG_HEAD_INSERT_EVENT_TAP: u32 = 0;
const K_CG_EVENT_TAP_OPTION_LISTEN_ONLY: u32 = 1;

const K_CG_EVENT_KEY_DOWN: u32 = 10;
const K_CG_EVENT_FLAGS_CHANGED: u32 = 12;
const K_CG_EVENT_TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
const K_CG_EVENT_TAP_DISABLED_BY_USER_INPUT: u32 = 0xFFFF_FFFF;

const K_CG_KEYBOARD_EVENT_AUTOREPEAT: u32 = 8;
const K_CG_KEYBOARD_EVENT_KEYCODE: u32 = 9;

const FLAG_ALPHA_SHIFT: u64 = 0x0001_0000;
const FLAG_SHIFT: u64 = 0x0002_0000;
const FLAG_CONTROL: u64 = 0x0004_0000;
const FLAG_ALTERNATE: u64 = 0x0008_0000;
const FLAG_COMMAND: u64 = 0x0010_0000;
const SHORTCUT_MODIFIER_MASK: u64 = FLAG_COMMAND | FLAG_CONTROL | FLAG_ALTERNATE;

const K_UC_KEY_ACTION_DISPLAY: u16 = 3;
const K_UC_KEY_TRANSLATE_NO_DEAD_KEYS_MASK: u32 = 1;
const CARBON_SHIFT_MODIFIER: u32 = 1 << 1; // shiftKey >> 8
const CARBON_CAPS_MODIFIER: u32 = 1 << 2; // alphaLock >> 8

const VK_RETURN: u16 = 0x24;
const VK_TAB: u16 = 0x30;
const VK_SPACE: u16 = 0x31;
const VK_DELETE: u16 = 0x33;
const VK_ESCAPE: u16 = 0x35;
const VK_RIGHT_COMMAND: u16 = 0x36;
const VK_COMMAND: u16 = 0x37;
const VK_SHIFT: u16 = 0x38;
const VK_CAPS_LOCK: u16 = 0x39;
const VK_OPTION: u16 = 0x3A;
const VK_CONTROL: u16 = 0x3B;
const VK_RIGHT_SHIFT: u16 = 0x3C;
const VK_RIGHT_OPTION: u16 = 0x3D;
const VK_RIGHT_CONTROL: u16 = 0x3E;
const VK_KEYPAD_ENTER: u16 = 0x4C;
const VK_F5: u16 = 0x60;
const VK_F6: u16 = 0x61;
const VK_F7: u16 = 0x62;
const VK_F3: u16 = 0x63;
const VK_F8: u16 = 0x64;
const VK_F9: u16 = 0x65;
const VK_F11: u16 = 0x67;
const VK_F10: u16 = 0x6D;
const VK_F12: u16 = 0x6F;
const VK_HOME: u16 = 0x73;
const VK_PAGE_UP: u16 = 0x74;
const VK_FORWARD_DELETE: u16 = 0x75;
const VK_F4: u16 = 0x76;
const VK_END: u16 = 0x77;
const VK_F2: u16 = 0x78;
const VK_PAGE_DOWN: u16 = 0x79;
const VK_F1: u16 = 0x7A;
const VK_LEFT_ARROW: u16 = 0x7B;
const VK_RIGHT_ARROW: u16 = 0x7C;
const VK_DOWN_ARROW: u16 = 0x7D;
const VK_UP_ARROW: u16 = 0x7E;

type CGEventTapCallBack = unsafe extern "C" fn(
    proxy: *mut c_void,
    event_type: u32,
    event: *mut c_void,
    user_info: *mut c_void,
) -> *mut c_void;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightListenEventAccess() -> bool;
    fn CGRequestListenEventAccess() -> bool;
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events_of_interest: u64,
        callback: CGEventTapCallBack,
        user_info: *mut c_void,
    ) -> *mut c_void;
    fn CGEventTapEnable(tap: *mut c_void, enable: bool);
    fn CGEventGetFlags(event: *mut c_void) -> u64;
    fn CGEventGetIntegerValueField(event: *mut c_void, field: u32) -> i64;
    fn CGEventKeyboardGetUnicodeString(
        event: *mut c_void,
        max_string_length: usize,
        actual_string_length: *mut usize,
        unicode_string: *mut u16,
    );
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopCommonModes: *const c_void;
    fn CFMachPortCreateRunLoopSource(
        allocator: *const c_void,
        port: *mut c_void,
        order: isize,
    ) -> *mut c_void;
    fn CFMachPortInvalidate(port: *mut c_void);
    fn CFRunLoopGetMain() -> *mut c_void;
    fn CFRunLoopAddSource(rl: *mut c_void, source: *mut c_void, mode: *const c_void);
    fn CFRunLoopRemoveSource(rl: *mut c_void, source: *mut c_void, mode: *const c_void);
    fn CFDataGetBytePtr(the_data: *const c_void) -> *const u8;
    fn CFDataGetLength(the_data: *const c_void) -> isize;
    fn CFRelease(cf: *const c_void);
    fn CFNotificationCenterGetDistributedCenter() -> *mut c_void;
    fn CFNotificationCenterAddObserver(
        center: *mut c_void,
        observer: *const c_void,
        call_back: CFNotificationCallback,
        name: *const c_void,
        object: *const c_void,
        suspension_behavior: isize,
    );
    fn CFNotificationCenterRemoveObserver(
        center: *mut c_void,
        observer: *const c_void,
        name: *const c_void,
        object: *const c_void,
    );
    fn CFArrayGetCount(the_array: *const c_void) -> isize;
    fn CFArrayGetValueAtIndex(the_array: *const c_void, idx: isize) -> *const c_void;
    fn CFStringGetCString(
        the_string: *const c_void,
        buffer: *mut c_char,
        buffer_size: isize,
        encoding: u32,
    ) -> bool;
}

type CFNotificationCallback = unsafe extern "C" fn(
    center: *mut c_void,
    observer: *mut c_void,
    name: *const c_void,
    object: *const c_void,
    user_info: *const c_void,
);

const K_CF_NOTIFICATION_SUSPENSION_BEHAVIOR_DELIVER_IMMEDIATELY: isize = 4;
const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: *const c_void;
    static kTISPropertyInputSourceLanguages: *const c_void;
    static kTISNotifySelectedKeyboardInputSourceChanged: *const c_void;
    fn IsSecureEventInputEnabled() -> u8;
    fn TISCopyCurrentKeyboardInputSource() -> *mut c_void;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *mut c_void;
    fn TISGetInputSourceProperty(
        input_source: *mut c_void,
        property_key: *const c_void,
    ) -> *const c_void;
    fn LMGetKbdType() -> u8;
}

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn UCKeyTranslate(
        key_layout_ptr: *const c_void,
        virtual_key_code: u16,
        key_action: u16,
        modifier_key_state: u32,
        keyboard_type: u32,
        key_translate_options: u32,
        dead_key_state: *mut u32,
        max_string_length: usize,
        actual_string_length: *mut usize,
        unicode_string: *mut u16,
    ) -> i32;
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct ModifierTapState {
    last_flags: u64,
    pending_shift: bool,
    pending_modifiers: u64,
}

impl ModifierTapState {
    fn reset(&mut self) {
        self.last_flags = 0;
        self.pending_shift = false;
        self.pending_modifiers = 0;
    }

    fn on_flags_changed(
        &mut self,
        keycode: u16,
        next_flags: u64,
        combine_shortcuts: bool,
    ) -> Vec<(String, GlyphKind)> {
        let prev_flags = self.last_flags;
        self.last_flags = next_flags;
        let mut emitted = Vec::new();

        match keycode {
            VK_SHIFT | VK_RIGHT_SHIFT => {
                let pressed = (prev_flags & FLAG_SHIFT) == 0 && (next_flags & FLAG_SHIFT) != 0;
                let released = (prev_flags & FLAG_SHIFT) != 0 && (next_flags & FLAG_SHIFT) == 0;
                if pressed {
                    if (next_flags & SHORTCUT_MODIFIER_MASK) != 0 {
                        self.pending_shift = false;
                        if combine_shortcuts {
                            self.pending_modifiers |= FLAG_SHIFT;
                        } else {
                            emitted.push(("⇧".to_string(), GlyphKind::Modifier));
                        }
                    } else {
                        self.pending_shift = true;
                    }
                } else if released {
                    if self.pending_shift {
                        self.pending_shift = false;
                        emitted.push(("⇧".to_string(), GlyphKind::Modifier));
                    } else if combine_shortcuts && (self.pending_modifiers & FLAG_SHIFT) != 0 {
                        self.pending_modifiers &= !FLAG_SHIFT;
                        emitted.push(("⇧".to_string(), GlyphKind::Modifier));
                    }
                }
            }
            VK_COMMAND | VK_RIGHT_COMMAND | VK_OPTION | VK_RIGHT_OPTION | VK_CONTROL
            | VK_RIGHT_CONTROL => {
                let (mask, glyph) = match keycode {
                    VK_COMMAND | VK_RIGHT_COMMAND => (FLAG_COMMAND, "⌘"),
                    VK_OPTION | VK_RIGHT_OPTION => (FLAG_ALTERNATE, "⌥"),
                    VK_CONTROL | VK_RIGHT_CONTROL => (FLAG_CONTROL, "⌃"),
                    _ => unreachable!(),
                };
                let pressed = (prev_flags & mask) == 0 && (next_flags & mask) != 0;
                let released = (prev_flags & mask) != 0 && (next_flags & mask) == 0;
                if pressed {
                    if self.pending_shift {
                        self.pending_shift = false;
                        if (next_flags & FLAG_SHIFT) != 0 {
                            if combine_shortcuts {
                                self.pending_modifiers |= FLAG_SHIFT;
                            } else {
                                emitted.push(("⇧".to_string(), GlyphKind::Modifier));
                            }
                        }
                    }
                    if combine_shortcuts {
                        self.pending_modifiers |= mask;
                    } else {
                        emitted.push((glyph.to_string(), GlyphKind::Modifier));
                    }
                } else {
                    if combine_shortcuts && released && (self.pending_modifiers & mask) != 0 {
                        self.pending_modifiers &= !mask;
                        emitted.push((glyph.to_string(), GlyphKind::Modifier));
                    }
                    if (next_flags & FLAG_SHIFT) == 0 {
                        self.pending_shift = false;
                    }
                }
            }
            VK_CAPS_LOCK => {
                let pressed =
                    (prev_flags & FLAG_ALPHA_SHIFT) == 0 && (next_flags & FLAG_ALPHA_SHIFT) != 0;
                if pressed {
                    self.pending_shift = false;
                    self.pending_modifiers = 0;
                    emitted.push(("⇪".to_string(), GlyphKind::Modifier));
                } else if (next_flags & FLAG_SHIFT) == 0 {
                    self.pending_shift = false;
                }
            }
            _ => {
                if (next_flags & FLAG_SHIFT) == 0 {
                    self.pending_shift = false;
                }
            }
        }

        emitted
    }

    fn on_key_down(
        &mut self,
        keycode: u16,
        flags: u64,
        resolved_glyph: Option<String>,
        combine_shortcuts: bool,
    ) -> Vec<(String, GlyphKind)> {
        self.last_flags = flags;
        let was_pending_shift = std::mem::take(&mut self.pending_shift);
        self.pending_modifiers = 0;
        let Some(glyph) = resolved_glyph else {
            return Vec::new();
        };
        if combine_shortcuts
            && ((flags & SHORTCUT_MODIFIER_MASK) != 0
                || ((flags & FLAG_SHIFT) != 0 && is_shift_preserving_special(keycode)))
        {
            return vec![(format_combo_glyph(flags, &glyph), GlyphKind::Combo)];
        }
        let mut emitted = Vec::new();
        if was_pending_shift
            && (flags & FLAG_SHIFT) != 0
            && (is_shift_preserving_special(keycode) || (flags & SHORTCUT_MODIFIER_MASK) != 0)
        {
            emitted.push(("⇧".to_string(), GlyphKind::Modifier));
        }
        let kind = classify_single_glyph(&glyph);
        emitted.push((glyph, kind));
        emitted
    }

    fn on_key_down_autorepeat(&mut self, flags: u64) {
        self.last_flags = flags;
        self.pending_shift = false;
        self.pending_modifiers = 0;
    }
}

fn format_combo_glyph(flags: u64, primary: &str) -> String {
    let mut out = String::new();
    if (flags & FLAG_CONTROL) != 0 {
        out.push('⌃');
    }
    if (flags & FLAG_ALTERNATE) != 0 {
        out.push('⌥');
    }
    if (flags & FLAG_SHIFT) != 0 {
        out.push('⇧');
    }
    if (flags & FLAG_COMMAND) != 0 {
        out.push('⌘');
    }
    out.push_str(primary);
    out
}

struct TapContext {
    app: AppHandle,
    port: *mut c_void,
    state: Cell<ModifierTapState>,
    secure_hint_shown: Cell<bool>,
    last_ime_indicator: Cell<&'static str>,
}

struct TapHandle {
    port: *mut c_void,
    source: *mut c_void,
    context_ptr: *mut TapContext,
}

impl Drop for TapHandle {
    fn drop(&mut self) {
        unsafe {
            let center = CFNotificationCenterGetDistributedCenter();
            if !center.is_null() {
                CFNotificationCenterRemoveObserver(
                    center,
                    self.context_ptr.cast(),
                    kTISNotifySelectedKeyboardInputSourceChanged,
                    std::ptr::null(),
                );
            }
            CGEventTapEnable(self.port, false);
            let run_loop = CFRunLoopGetMain();
            if !run_loop.is_null() {
                CFRunLoopRemoveSource(run_loop, self.source, kCFRunLoopCommonModes);
            }
            CFMachPortInvalidate(self.port);
            CFRelease(self.source.cast());
            CFRelease(self.port.cast());
            drop(Box::from_raw(self.context_ptr));
        }
    }
}

thread_local! {
    static ACTIVE_TAP: RefCell<Option<TapHandle>> = const { RefCell::new(None) };
}

pub fn has_input_monitoring_access() -> bool {
    unsafe { CGPreflightListenEventAccess() }
}

pub fn request_input_monitoring_access() -> bool {
    unsafe { CGRequestListenEventAccess() }
}

pub fn open_input_monitoring_settings() -> Result<(), AppError> {
    let url_string = NSString::from_str(INPUT_MONITORING_SETTINGS_URL);
    let ns_url = NSURL::URLWithString(&url_string)
        .ok_or_else(|| AppError::new(ErrorCode::UnknownError, "无法构造系统输入监控设置地址。"))?;
    let opened = NSWorkspace::sharedWorkspace().openURL(&ns_url);
    if !opened {
        return Err(AppError::new(
            ErrorCode::UnknownError,
            "未能打开系统设置中的「输入监控」页面。",
        ));
    }
    Ok(())
}

pub fn is_tap_active(_mtm: MainThreadMarker) -> bool {
    ACTIVE_TAP.with(|slot| slot.borrow().is_some())
}

pub fn stop_tap(_mtm: MainThreadMarker) {
    ACTIVE_TAP.with(|slot| {
        slot.borrow_mut().take();
    });
}

pub fn start_tap(app: AppHandle, mtm: MainThreadMarker) -> Result<(), AppError> {
    if is_tap_active(mtm) {
        return Ok(());
    }

    let context_box = Box::new(TapContext {
        app,
        port: std::ptr::null_mut(),
        state: Cell::new(ModifierTapState::default()),
        secure_hint_shown: Cell::new(false),
        last_ime_indicator: Cell::new(current_ime_indicator()),
    });
    let context_ptr = Box::into_raw(context_box);
    let mask = (1_u64 << K_CG_EVENT_KEY_DOWN) | (1_u64 << K_CG_EVENT_FLAGS_CHANGED);

    let port = unsafe {
        CGEventTapCreate(
            K_CG_SESSION_EVENT_TAP,
            K_CG_HEAD_INSERT_EVENT_TAP,
            K_CG_EVENT_TAP_OPTION_LISTEN_ONLY,
            mask,
            event_tap_callback,
            context_ptr.cast(),
        )
    };
    if port.is_null() {
        unsafe { drop(Box::from_raw(context_ptr)) };
        return Err(AppError::new(
            ErrorCode::PermissionDenied,
            "需要「输入监控」权限才能实时显示键盘按键。若系统设置中开关已是打开状态但仍提示未授权（常见于版本升级或重新打包后），请先在「输入监控」中选中 Icon Manager 点「-」移除旧记录，再点「+」重新添加并重启应用。",
        ));
    }

    unsafe {
        (*context_ptr).port = port;
    }

    let source = unsafe { CFMachPortCreateRunLoopSource(std::ptr::null(), port, 0) };
    if source.is_null() {
        unsafe {
            CFMachPortInvalidate(port);
            CFRelease(port.cast());
            drop(Box::from_raw(context_ptr));
        }
        return Err(AppError::new(
            ErrorCode::DockWindowError,
            "无法将系统按键监听挂载到主事件循环。",
        ));
    }

    let run_loop = unsafe { CFRunLoopGetMain() };
    if run_loop.is_null() {
        unsafe {
            CFMachPortInvalidate(port);
            CFRelease(source.cast());
            CFRelease(port.cast());
            drop(Box::from_raw(context_ptr));
        }
        return Err(AppError::new(
            ErrorCode::DockWindowError,
            "无法获取主事件循环以启用按键监听。",
        ));
    }

    unsafe {
        CFRunLoopAddSource(run_loop, source, kCFRunLoopCommonModes);
        CGEventTapEnable(port, true);
        let center = CFNotificationCenterGetDistributedCenter();
        if !center.is_null() {
            CFNotificationCenterAddObserver(
                center,
                context_ptr.cast(),
                input_source_changed_callback,
                kTISNotifySelectedKeyboardInputSourceChanged,
                std::ptr::null(),
                K_CF_NOTIFICATION_SUSPENSION_BEHAVIOR_DELIVER_IMMEDIATELY,
            );
        }
    }

    ACTIVE_TAP.with(|slot| {
        *slot.borrow_mut() = Some(TapHandle {
            port,
            source,
            context_ptr,
        });
    });
    Ok(())
}

unsafe extern "C" fn input_source_changed_callback(
    _center: *mut c_void,
    observer: *mut c_void,
    _name: *const c_void,
    _object: *const c_void,
    _user_info: *const c_void,
) {
    if observer.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let context = unsafe { &*observer.cast::<TapContext>() };
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let (_, _, excluded_bundle_ids) = current_input_policy(&context.app);
        let frontmost = frontmost_bundle_id();
        if is_excluded_app(&excluded_bundle_ids, frontmost.as_deref()) {
            return;
        }
        if unsafe { IsSecureEventInputEnabled() } != 0 {
            return;
        }
        let next = current_ime_indicator();
        if next != context.last_ime_indicator.get() {
            context.last_ime_indicator.set(next);
            handle_captured_glyph(&context.app, next.to_string(), GlyphKind::Ime, mtm);
        }
    }));
}

unsafe extern "C" fn event_tap_callback(
    _proxy: *mut c_void,
    event_type: u32,
    event: *mut c_void,
    user_info: *mut c_void,
) -> *mut c_void {
    if user_info.is_null() {
        return event;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let context = unsafe { &*user_info.cast::<TapContext>() };
        if event_type == K_CG_EVENT_TAP_DISABLED_BY_TIMEOUT
            || event_type == K_CG_EVENT_TAP_DISABLED_BY_USER_INPUT
        {
            if !context.port.is_null() {
                unsafe { CGEventTapEnable(context.port, true) };
            }
            if MainThreadMarker::new().is_some() {
                let mut state = context.state.get();
                state.reset();
                context.state.set(state);
                context.secure_hint_shown.set(false);
            }
            return;
        }
        if event.is_null() {
            return;
        }
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let (filter_mode, combine_shortcuts, excluded_bundle_ids) =
            current_input_policy(&context.app);
        let frontmost = frontmost_bundle_id();
        if is_excluded_app(&excluded_bundle_ids, frontmost.as_deref()) {
            let mut state = context.state.get();
            state.reset();
            context.state.set(state);
            context.secure_hint_shown.set(false);
            return;
        }
        if unsafe { IsSecureEventInputEnabled() } != 0 {
            let mut state = context.state.get();
            state.reset();
            context.state.set(state);
            if event_type == K_CG_EVENT_KEY_DOWN {
                let autorepeat =
                    unsafe { CGEventGetIntegerValueField(event, K_CG_KEYBOARD_EVENT_AUTOREPEAT) };
                if autorepeat == 0 && !context.secure_hint_shown.get() {
                    context.secure_hint_shown.set(true);
                    handle_captured_glyph(
                        &context.app,
                        "__LOCK__".to_string(),
                        GlyphKind::Lock,
                        mtm,
                    );
                }
            }
            return;
        }
        context.secure_hint_shown.set(false);

        let flags = unsafe { CGEventGetFlags(event) };
        let keycode_raw = unsafe { CGEventGetIntegerValueField(event, K_CG_KEYBOARD_EVENT_KEYCODE) };
        let Ok(keycode) = u16::try_from(keycode_raw) else {
            return;
        };

        if event_type == K_CG_EVENT_FLAGS_CHANGED {
            let mut state = context.state.get();
            let emitted = state.on_flags_changed(keycode, flags, combine_shortcuts);
            context.state.set(state);
            for (glyph, kind) in emitted {
                handle_captured_glyph(&context.app, glyph, kind, mtm);
            }
            return;
        }

        if event_type == K_CG_EVENT_KEY_DOWN {
            let autorepeat =
                unsafe { CGEventGetIntegerValueField(event, K_CG_KEYBOARD_EVENT_AUTOREPEAT) };
            if autorepeat != 0 {
                let mut state = context.state.get();
                state.on_key_down_autorepeat(flags);
                context.state.set(state);
                return;
            }
            if !should_emit_keydown_for_filter(filter_mode, keycode, flags) {
                let mut state = context.state.get();
                state.on_key_down_autorepeat(flags);
                context.state.set(state);
                return;
            }
            let resolved = resolve_keydown_glyph(event, keycode, flags);
            let mut state = context.state.get();
            let emitted = state.on_key_down(keycode, flags, resolved, combine_shortcuts);
            context.state.set(state);
            for (glyph, kind) in emitted {
                handle_captured_glyph(&context.app, glyph, kind, mtm);
            }
        }
    }));
    event
}

fn ime_indicator_for_language(lang: Option<&str>) -> &'static str {
    let Some(lang) = lang else {
        return "A";
    };
    let lower = lang.trim().to_ascii_lowercase();
    if lower.starts_with("zh") {
        "中"
    } else if lower.starts_with("ja") {
        "あ"
    } else if lower.starts_with("ko") {
        "한"
    } else {
        "A"
    }
}

fn current_ime_indicator() -> &'static str {
    let source = unsafe { TISCopyCurrentKeyboardInputSource() };
    if source.is_null() {
        return "A";
    }
    let langs = unsafe { TISGetInputSourceProperty(source, kTISPropertyInputSourceLanguages) };
    let first_lang = if !langs.is_null() && unsafe { CFArrayGetCount(langs) } > 0 {
        let cf_str = unsafe { CFArrayGetValueAtIndex(langs, 0) };
        if !cf_str.is_null() {
            let mut buf = [0 as c_char; 32];
            let ok = unsafe {
                CFStringGetCString(
                    cf_str,
                    buf.as_mut_ptr(),
                    buf.len() as isize,
                    K_CF_STRING_ENCODING_UTF8,
                )
            };
            if ok {
                unsafe { CStr::from_ptr(buf.as_ptr()) }
                    .to_str()
                    .ok()
                    .map(ToOwned::to_owned)
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };
    unsafe { CFRelease(source.cast()) };
    ime_indicator_for_language(first_lang.as_deref())
}

fn frontmost_bundle_id() -> Option<String> {
    NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .and_then(|app| app.bundleIdentifier())
        .map(|id| id.to_string())
}

fn is_excluded_app(excluded: &[String], frontmost: Option<&str>) -> bool {
    frontmost.is_some_and(|bundle_id| excluded.iter().any(|item| item == bundle_id))
}

fn should_emit_keydown_for_filter(filter_mode: KeyOrbitFilterMode, keycode: u16, flags: u64) -> bool {
    match filter_mode {
        KeyOrbitFilterMode::All => true,
        KeyOrbitFilterMode::ShortcutsAndFunction => {
            (flags & SHORTCUT_MODIFIER_MASK) != 0 || is_shift_preserving_special(keycode)
        }
    }
}

fn is_shift_preserving_special(keycode: u16) -> bool {
    matches!(
        keycode,
        VK_RETURN
            | VK_KEYPAD_ENTER
            | VK_TAB
            | VK_DELETE
            | VK_ESCAPE
            | VK_FORWARD_DELETE
            | VK_HOME
            | VK_END
            | VK_PAGE_UP
            | VK_PAGE_DOWN
            | VK_F1
            | VK_F2
            | VK_F3
            | VK_F4
            | VK_F5
            | VK_F6
            | VK_F7
            | VK_F8
            | VK_F9
            | VK_F10
            | VK_F11
            | VK_F12
            | VK_LEFT_ARROW
            | VK_RIGHT_ARROW
            | VK_DOWN_ARROW
            | VK_UP_ARROW
    )
}

fn special_glyph_for_keycode(keycode: u16) -> Option<&'static str> {
    match keycode {
        VK_RETURN | VK_KEYPAD_ENTER => Some("⏎"),
        VK_TAB => Some("⇥"),
        VK_SPACE => Some("␣"),
        VK_DELETE => Some("⌫"),
        VK_ESCAPE => Some("⎋"),
        VK_FORWARD_DELETE => Some("⌦"),
        VK_HOME => Some("↖"),
        VK_END => Some("↘"),
        VK_PAGE_UP => Some("⇞"),
        VK_PAGE_DOWN => Some("⇟"),
        VK_F1 => Some("F1"),
        VK_F2 => Some("F2"),
        VK_F3 => Some("F3"),
        VK_F4 => Some("F4"),
        VK_F5 => Some("F5"),
        VK_F6 => Some("F6"),
        VK_F7 => Some("F7"),
        VK_F8 => Some("F8"),
        VK_F9 => Some("F9"),
        VK_F10 => Some("F10"),
        VK_F11 => Some("F11"),
        VK_F12 => Some("F12"),
        VK_LEFT_ARROW => Some("←"),
        VK_RIGHT_ARROW => Some("→"),
        VK_DOWN_ARROW => Some("↓"),
        VK_UP_ARROW => Some("↑"),
        _ => None,
    }
}

fn normalize_glyph_text(text: &str, is_shortcut: bool) -> Option<String> {
    let mut chars = text.chars();
    let ch = chars.next()?;
    if chars.next().is_some() || !ch.is_ascii_graphic() {
        return None;
    }
    let normalized = if is_shortcut {
        ch.to_ascii_uppercase()
    } else {
        ch
    };
    Some(normalized.to_string())
}

fn resolve_keydown_glyph(event: *mut c_void, keycode: u16, flags: u64) -> Option<String> {
    if let Some(special) = special_glyph_for_keycode(keycode) {
        return Some(special.to_string());
    }
    let has_shortcut_modifier = (flags & SHORTCUT_MODIFIER_MASK) != 0;
    if has_shortcut_modifier {
        let shift_and_caps = carbon_shift_and_caps_modifiers(flags);
        if let Some(translated) = translate_keycode_with_current_layout(keycode, shift_and_caps)
            && let Some(glyph) = normalize_glyph_text(&translated, true)
        {
            return Some(glyph);
        }
    }
    if let Some(direct) = event_unicode_string(event)
        && let Some(glyph) = normalize_glyph_text(&direct, has_shortcut_modifier)
    {
        return Some(glyph);
    }
    let shift_and_caps = carbon_shift_and_caps_modifiers(flags);
    let translated = translate_keycode_with_current_layout(keycode, shift_and_caps)?;
    normalize_glyph_text(&translated, has_shortcut_modifier)
}

fn carbon_shift_and_caps_modifiers(flags: u64) -> u32 {
    let mut state = 0_u32;
    if (flags & FLAG_SHIFT) != 0 {
        state |= CARBON_SHIFT_MODIFIER;
    }
    if (flags & FLAG_ALPHA_SHIFT) != 0 {
        state |= CARBON_CAPS_MODIFIER;
    }
    state
}

fn event_unicode_string(event: *mut c_void) -> Option<String> {
    let mut units = [0_u16; 8];
    let mut actual_len = 0_usize;
    unsafe {
        CGEventKeyboardGetUnicodeString(event, units.len(), &mut actual_len, units.as_mut_ptr());
    }
    if actual_len == 0 || actual_len > units.len() {
        return None;
    }
    String::from_utf16(&units[..actual_len]).ok()
}

fn translate_keycode_with_current_layout(keycode: u16, modifier_key_state: u32) -> Option<String> {
    let source = unsafe { TISCopyCurrentKeyboardLayoutInputSource() };
    if source.is_null() {
        return None;
    }
    let layout_data = unsafe { TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData) };
    if layout_data.is_null() {
        unsafe { CFRelease(source.cast()) };
        return None;
    }
    let layout_len = unsafe { CFDataGetLength(layout_data) };
    let layout_ptr = unsafe { CFDataGetBytePtr(layout_data) };
    if layout_ptr.is_null() || layout_len <= 0 {
        unsafe { CFRelease(source.cast()) };
        return None;
    }

    let mut dead_key_state = 0_u32;
    let mut units = [0_u16; 8];
    let mut actual_len = 0_usize;
    let keyboard_type = unsafe { LMGetKbdType() } as u32;
    let status = unsafe {
        UCKeyTranslate(
            layout_ptr.cast(),
            keycode,
            K_UC_KEY_ACTION_DISPLAY,
            modifier_key_state,
            keyboard_type,
            K_UC_KEY_TRANSLATE_NO_DEAD_KEYS_MASK,
            &mut dead_key_state,
            units.len(),
            &mut actual_len,
            units.as_mut_ptr(),
        )
    };
    unsafe { CFRelease(source.cast()) };
    if status != 0 || actual_len == 0 || actual_len > units.len() {
        return None;
    }
    String::from_utf16(&units[..actual_len]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glyphs(items: Vec<(String, GlyphKind)>) -> Vec<String> {
        items.into_iter().map(|(glyph, _)| glyph).collect()
    }

    #[test]
    fn modifier_state_reports_non_shift_modifier_key_down_edges() {
        let mut state = ModifierTapState::default();
        assert_eq!(
            glyphs(state.on_flags_changed(VK_COMMAND, FLAG_COMMAND, false)),
            vec!["⌘"]
        );
        assert!(
            state
                .on_flags_changed(VK_COMMAND, FLAG_COMMAND, false)
                .is_empty()
        );
        assert!(state.on_flags_changed(VK_COMMAND, 0, false).is_empty());
        assert_eq!(
            glyphs(state.on_flags_changed(VK_RIGHT_COMMAND, FLAG_COMMAND, false)),
            vec!["⌘"]
        );
        assert!(
            state
                .on_flags_changed(VK_RIGHT_COMMAND, 0, false)
                .is_empty()
        );
        assert_eq!(
            glyphs(state.on_flags_changed(VK_RIGHT_OPTION, FLAG_ALTERNATE, false)),
            vec!["⌥"]
        );
        assert_eq!(
            glyphs(state.on_flags_changed(VK_RIGHT_CONTROL, FLAG_ALTERNATE | FLAG_CONTROL, false)),
            vec!["⌃"]
        );
        assert_eq!(
            glyphs(state.on_flags_changed(
                VK_CAPS_LOCK,
                FLAG_ALTERNATE | FLAG_CONTROL | FLAG_ALPHA_SHIFT,
                false
            )),
            vec!["⇪"]
        );
        assert!(
            state
                .on_flags_changed(VK_CAPS_LOCK, FLAG_ALTERNATE | FLAG_CONTROL, false)
                .is_empty()
        );
    }

    #[test]
    fn shift_hides_modifier_glyph_for_uppercase_symbols_and_space() {
        let mut state = ModifierTapState::default();
        assert!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT, false).is_empty());
        assert_eq!(
            glyphs(state.on_key_down(0x00, FLAG_SHIFT, Some("A".into()), false)),
            vec!["A"]
        );
        assert_eq!(
            glyphs(state.on_key_down(0x0B, FLAG_SHIFT, Some("B".into()), false)),
            vec!["B"]
        );
        assert!(state.on_flags_changed(VK_SHIFT, 0, false).is_empty());

        assert!(
            state
                .on_flags_changed(VK_RIGHT_SHIFT, FLAG_SHIFT, false)
                .is_empty()
        );
        assert_eq!(
            glyphs(state.on_key_down(0x13, FLAG_SHIFT, Some("@".into()), false)),
            vec!["@"]
        );
        assert_eq!(
            glyphs(state.on_key_down(0x14, FLAG_SHIFT, Some("#".into()), false)),
            vec!["#"]
        );
        assert_eq!(
            glyphs(state.on_key_down(VK_SPACE, FLAG_SHIFT, Some("␣".into()), false)),
            vec!["␣"]
        );
        assert!(state.on_flags_changed(VK_RIGHT_SHIFT, 0, false).is_empty());
    }

    #[test]
    fn solo_shift_tap_emits_on_release_once() {
        let mut state = ModifierTapState::default();
        assert!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT, false).is_empty());
        assert_eq!(glyphs(state.on_flags_changed(VK_SHIFT, 0, false)), vec!["⇧"]);

        assert!(
            state
                .on_flags_changed(VK_RIGHT_SHIFT, FLAG_SHIFT, false)
                .is_empty()
        );
        assert_eq!(
            glyphs(state.on_flags_changed(VK_RIGHT_SHIFT, 0, false)),
            vec!["⇧"]
        );

        // Holding both Shift keys and releasing one after another only emits once when Shift clears.
        assert!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT, false).is_empty());
        assert!(
            state
                .on_flags_changed(VK_RIGHT_SHIFT, FLAG_SHIFT, false)
                .is_empty()
        );
        assert_eq!(glyphs(state.on_flags_changed(VK_SHIFT, 0, false)), vec!["⇧"]);
    }

    #[test]
    fn shift_with_shortcut_modifiers_preserves_actual_order() {
        // Shift -> Cmd -> A => ["⇧", "⌘"], then ["A"]
        let mut state = ModifierTapState::default();
        assert!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT, false).is_empty());
        assert_eq!(
            glyphs(state.on_flags_changed(VK_COMMAND, FLAG_SHIFT | FLAG_COMMAND, false)),
            vec!["⇧", "⌘"]
        );
        assert_eq!(
            glyphs(state.on_key_down(0x00, FLAG_SHIFT | FLAG_COMMAND, Some("A".into()), false)),
            vec!["A"]
        );
        assert!(
            state
                .on_flags_changed(VK_COMMAND, FLAG_SHIFT, false)
                .is_empty()
        );
        assert!(state.on_flags_changed(VK_SHIFT, 0, false).is_empty());

        // Shift -> Opt -> F => ["⇧", "⌥"], then ["F"]
        assert!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT, false).is_empty());
        assert_eq!(
            glyphs(state.on_flags_changed(VK_OPTION, FLAG_SHIFT | FLAG_ALTERNATE, false)),
            vec!["⇧", "⌥"]
        );
        assert_eq!(
            glyphs(state.on_key_down(0x03, FLAG_SHIFT | FLAG_ALTERNATE, Some("F".into()), false)),
            vec!["F"]
        );
        assert!(
            state
                .on_flags_changed(VK_OPTION, FLAG_SHIFT, false)
                .is_empty()
        );
        assert!(state.on_flags_changed(VK_SHIFT, 0, false).is_empty());

        // Cmd -> Shift -> A => ["⌘"], ["⇧"], ["A"]
        assert_eq!(
            glyphs(state.on_flags_changed(VK_COMMAND, FLAG_COMMAND, false)),
            vec!["⌘"]
        );
        assert_eq!(
            glyphs(state.on_flags_changed(VK_SHIFT, FLAG_COMMAND | FLAG_SHIFT, false)),
            vec!["⇧"]
        );
        assert_eq!(
            glyphs(state.on_key_down(0x00, FLAG_COMMAND | FLAG_SHIFT, Some("A".into()), false)),
            vec!["A"]
        );
        assert!(
            state
                .on_flags_changed(VK_SHIFT, FLAG_COMMAND, false)
                .is_empty()
        );
        assert!(state.on_flags_changed(VK_COMMAND, 0, false).is_empty());
    }

    #[test]
    fn shift_with_navigation_or_editing_specials_flushes_shift_once() {
        let mut state = ModifierTapState::default();
        assert!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT, false).is_empty());
        assert_eq!(
            glyphs(state.on_key_down(VK_TAB, FLAG_SHIFT, Some("⇥".into()), false)),
            vec!["⇧", "⇥"]
        );
        assert!(state.on_flags_changed(VK_SHIFT, 0, false).is_empty());

        // Holding Shift while pressing LeftArrow twice prepends ⇧ only before the first arrow.
        assert!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT, false).is_empty());
        assert_eq!(
            glyphs(state.on_key_down(VK_LEFT_ARROW, FLAG_SHIFT, Some("←".into()), false)),
            vec!["⇧", "←"]
        );
        assert_eq!(
            glyphs(state.on_key_down(VK_LEFT_ARROW, FLAG_SHIFT, Some("←".into()), false)),
            vec!["←"]
        );
        assert!(state.on_flags_changed(VK_SHIFT, 0, false).is_empty());

        for (keycode, glyph) in [
            (VK_RETURN, "⏎"),
            (VK_DELETE, "⌫"),
            (VK_FORWARD_DELETE, "⌦"),
            (VK_ESCAPE, "⎋"),
            (VK_HOME, "↖"),
            (VK_F1, "F1"),
        ] {
            assert!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT, false).is_empty());
            assert_eq!(
                glyphs(state.on_key_down(keycode, FLAG_SHIFT, Some(glyph.into()), false)),
                vec!["⇧", glyph]
            );
            assert!(state.on_flags_changed(VK_SHIFT, 0, false).is_empty());
        }
    }

    #[test]
    fn unmapped_key_capslock_and_reset_clear_pending_shift() {
        // Shift + unmapped key (e.g. unused keycode 0xFF) must not leak ⇧ on release.
        let mut state = ModifierTapState::default();
        assert!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT, false).is_empty());
        assert!(
            state
                .on_key_down(0xFF, FLAG_SHIFT, None, false)
                .is_empty()
        );
        assert!(state.on_flags_changed(VK_SHIFT, 0, false).is_empty());

        // Shift + CapsLock emits only ⇪.
        assert!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT, false).is_empty());
        assert_eq!(
            glyphs(state.on_flags_changed(VK_CAPS_LOCK, FLAG_SHIFT | FLAG_ALPHA_SHIFT, false)),
            vec!["⇪"]
        );
        assert!(
            state
                .on_flags_changed(VK_SHIFT, FLAG_ALPHA_SHIFT, false)
                .is_empty()
        );
        assert!(state.on_flags_changed(VK_CAPS_LOCK, 0, false).is_empty());

        // Secure input / tap re-enable reset drops pending_shift.
        assert!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT, false).is_empty());
        state.reset();
        assert!(state.on_flags_changed(VK_SHIFT, 0, false).is_empty());

        // Autorepeat drops pending_shift as well.
        assert!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT, false).is_empty());
        state.on_key_down_autorepeat(FLAG_SHIFT);
        assert!(state.on_flags_changed(VK_SHIFT, 0, false).is_empty());
    }

    #[test]
    fn maps_special_keycodes_and_normalizes_text() {
        assert_eq!(special_glyph_for_keycode(VK_RETURN), Some("⏎"));
        assert_eq!(special_glyph_for_keycode(VK_KEYPAD_ENTER), Some("⏎"));
        assert_eq!(special_glyph_for_keycode(VK_TAB), Some("⇥"));
        assert_eq!(special_glyph_for_keycode(VK_SPACE), Some("␣"));
        assert_eq!(special_glyph_for_keycode(VK_DELETE), Some("⌫"));
        assert_eq!(special_glyph_for_keycode(VK_ESCAPE), Some("⎋"));
        assert_eq!(special_glyph_for_keycode(VK_FORWARD_DELETE), Some("⌦"));
        assert_eq!(special_glyph_for_keycode(VK_HOME), Some("↖"));
        assert_eq!(special_glyph_for_keycode(VK_END), Some("↘"));
        assert_eq!(special_glyph_for_keycode(VK_PAGE_UP), Some("⇞"));
        assert_eq!(special_glyph_for_keycode(VK_PAGE_DOWN), Some("⇟"));
        for (keycode, label) in [
            (VK_F1, "F1"),
            (VK_F2, "F2"),
            (VK_F3, "F3"),
            (VK_F4, "F4"),
            (VK_F5, "F5"),
            (VK_F6, "F6"),
            (VK_F7, "F7"),
            (VK_F8, "F8"),
            (VK_F9, "F9"),
            (VK_F10, "F10"),
            (VK_F11, "F11"),
            (VK_F12, "F12"),
        ] {
            assert_eq!(special_glyph_for_keycode(keycode), Some(label));
            assert!(is_shift_preserving_special(keycode));
        }
        for keycode in [VK_HOME, VK_END, VK_PAGE_UP, VK_PAGE_DOWN] {
            assert!(is_shift_preserving_special(keycode));
        }
        assert_eq!(special_glyph_for_keycode(VK_LEFT_ARROW), Some("←"));
        assert_eq!(special_glyph_for_keycode(VK_RIGHT_ARROW), Some("→"));
        assert_eq!(special_glyph_for_keycode(VK_DOWN_ARROW), Some("↓"));
        assert_eq!(special_glyph_for_keycode(VK_UP_ARROW), Some("↑"));

        assert_eq!(normalize_glyph_text("a", false).as_deref(), Some("a"));
        assert_eq!(normalize_glyph_text("a", true).as_deref(), Some("A"));
        assert_eq!(normalize_glyph_text("@", false).as_deref(), Some("@"));
        assert_eq!(normalize_glyph_text(" ", false), None);
        assert_eq!(normalize_glyph_text("\x03", true), None);
        assert_eq!(normalize_glyph_text("å", true), None);
        assert_eq!(normalize_glyph_text("中", false), None);
    }

    #[test]
    fn filters_plain_typing_and_matches_excluded_bundle_ids() {
        let excluded = vec!["com.1password.1password".to_string()];
        assert!(is_excluded_app(&excluded, Some("com.1password.1password")));
        assert!(!is_excluded_app(&excluded, Some("com.apple.Terminal")));
        assert!(!is_excluded_app(&excluded, None));

        // All mode allows everything.
        assert!(should_emit_keydown_for_filter(KeyOrbitFilterMode::All, 0x00, 0));
        assert!(should_emit_keydown_for_filter(
            KeyOrbitFilterMode::All,
            VK_SPACE,
            FLAG_SHIFT
        ));

        // ShortcutsAndFunction blocks plain letters, shifted letters, and space; allows shortcuts and function/nav keys.
        assert!(!should_emit_keydown_for_filter(
            KeyOrbitFilterMode::ShortcutsAndFunction,
            0x00,
            0
        ));
        assert!(!should_emit_keydown_for_filter(
            KeyOrbitFilterMode::ShortcutsAndFunction,
            0x00,
            FLAG_SHIFT
        ));
        assert!(!should_emit_keydown_for_filter(
            KeyOrbitFilterMode::ShortcutsAndFunction,
            VK_SPACE,
            0
        ));
        assert!(should_emit_keydown_for_filter(
            KeyOrbitFilterMode::ShortcutsAndFunction,
            0x00,
            FLAG_COMMAND
        ));
        assert!(should_emit_keydown_for_filter(
            KeyOrbitFilterMode::ShortcutsAndFunction,
            VK_SPACE,
            FLAG_CONTROL
        ));
        assert!(should_emit_keydown_for_filter(
            KeyOrbitFilterMode::ShortcutsAndFunction,
            VK_F5,
            0
        ));
        assert!(should_emit_keydown_for_filter(
            KeyOrbitFilterMode::ShortcutsAndFunction,
            VK_LEFT_ARROW,
            FLAG_SHIFT
        ));
    }

    #[test]
    fn combine_shortcuts_mode_synthesizes_apple_ordered_combos_and_solo_releases() {
        let mut state = ModifierTapState::default();
        // Cmd + C => single Combo "⌘C"
        assert!(state.on_flags_changed(VK_COMMAND, FLAG_COMMAND, true).is_empty());
        assert_eq!(
            state.on_key_down(0x08, FLAG_COMMAND, Some("C".into()), true),
            vec![("⌘C".to_string(), GlyphKind::Combo)]
        );
        assert!(state.on_flags_changed(VK_COMMAND, 0, true).is_empty());

        // Cmd -> Shift -> A and Shift -> Cmd -> A both yield "⇧⌘A".
        assert!(state.on_flags_changed(VK_COMMAND, FLAG_COMMAND, true).is_empty());
        assert!(
            state
                .on_flags_changed(VK_SHIFT, FLAG_COMMAND | FLAG_SHIFT, true)
                .is_empty()
        );
        assert_eq!(
            state.on_key_down(0x00, FLAG_COMMAND | FLAG_SHIFT, Some("A".into()), true),
            vec![("⇧⌘A".to_string(), GlyphKind::Combo)]
        );
        assert!(
            state
                .on_flags_changed(VK_SHIFT, FLAG_COMMAND, true)
                .is_empty()
        );
        assert!(state.on_flags_changed(VK_COMMAND, 0, true).is_empty());

        assert!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT, true).is_empty());
        assert!(
            state
                .on_flags_changed(VK_COMMAND, FLAG_SHIFT | FLAG_COMMAND, true)
                .is_empty()
        );
        assert_eq!(
            state.on_key_down(0x00, FLAG_SHIFT | FLAG_COMMAND, Some("A".into()), true),
            vec![("⇧⌘A".to_string(), GlyphKind::Combo)]
        );
        assert!(state.on_flags_changed(VK_COMMAND, FLAG_SHIFT, true).is_empty());
        assert!(state.on_flags_changed(VK_SHIFT, 0, true).is_empty());

        // Ctrl + Opt + Shift + Cmd + F12 => "⌃⌥⇧⌘F12"
        assert_eq!(
            state.on_key_down(
                VK_F12,
                FLAG_CONTROL | FLAG_ALTERNATE | FLAG_SHIFT | FLAG_COMMAND,
                Some("F12".into()),
                true
            ),
            vec![("⌃⌥⇧⌘F12".to_string(), GlyphKind::Combo)]
        );

        // Shift + A keeps Option A (emits only "A", no ⇧).
        assert!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT, true).is_empty());
        assert_eq!(
            state.on_key_down(0x00, FLAG_SHIFT, Some("A".into()), true),
            vec![("A".to_string(), GlyphKind::Normal)]
        );
        assert!(state.on_flags_changed(VK_SHIFT, 0, true).is_empty());

        // Shift + Tab => "⇧⇥" Combo
        assert!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT, true).is_empty());
        assert_eq!(
            state.on_key_down(VK_TAB, FLAG_SHIFT, Some("⇥".into()), true),
            vec![("⇧⇥".to_string(), GlyphKind::Combo)]
        );
        assert!(state.on_flags_changed(VK_SHIFT, 0, true).is_empty());

        // Solo Cmd tap emits on release.
        assert!(state.on_flags_changed(VK_COMMAND, FLAG_COMMAND, true).is_empty());
        assert_eq!(
            state.on_flags_changed(VK_COMMAND, 0, true),
            vec![("⌘".to_string(), GlyphKind::Modifier)]
        );

        // Autorepeat and reset clear pending modifiers so release doesn't emit stale ⌘.
        assert!(state.on_flags_changed(VK_COMMAND, FLAG_COMMAND, true).is_empty());
        state.on_key_down_autorepeat(FLAG_COMMAND);
        assert!(state.on_flags_changed(VK_COMMAND, 0, true).is_empty());

        assert!(state.on_flags_changed(VK_COMMAND, FLAG_COMMAND, true).is_empty());
        state.reset();
        assert!(state.on_flags_changed(VK_COMMAND, 0, true).is_empty());
    }

    #[test]
    fn maps_ime_language_codes_to_compact_indicators() {
        assert_eq!(ime_indicator_for_language(Some("zh-Hans")), "中");
        assert_eq!(ime_indicator_for_language(Some("zh_CN")), "中");
        assert_eq!(ime_indicator_for_language(Some("ja")), "あ");
        assert_eq!(ime_indicator_for_language(Some("ko-KR")), "한");
        assert_eq!(ime_indicator_for_language(Some("en")), "A");
        assert_eq!(ime_indicator_for_language(None), "A");
    }
}
