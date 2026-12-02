use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};

use objc2::MainThreadMarker;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};
use tauri::AppHandle;

use crate::error::{AppError, ErrorCode};
use crate::key_orbit_window::handle_captured_glyph;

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
const VK_FORWARD_DELETE: u16 = 0x75;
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
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: *const c_void;
    fn IsSecureEventInputEnabled() -> u8;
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
}

impl ModifierTapState {
    fn reset(&mut self) {
        self.last_flags = 0;
        self.pending_shift = false;
    }

    fn on_flags_changed(&mut self, keycode: u16, next_flags: u64) -> Vec<&'static str> {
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
                        emitted.push("⇧");
                    } else {
                        self.pending_shift = true;
                    }
                } else if released && self.pending_shift {
                    self.pending_shift = false;
                    emitted.push("⇧");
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
                if pressed {
                    if self.pending_shift {
                        self.pending_shift = false;
                        if (next_flags & FLAG_SHIFT) != 0 {
                            emitted.push("⇧");
                        }
                    }
                    emitted.push(glyph);
                } else if (next_flags & FLAG_SHIFT) == 0 {
                    self.pending_shift = false;
                }
            }
            VK_CAPS_LOCK => {
                let pressed =
                    (prev_flags & FLAG_ALPHA_SHIFT) == 0 && (next_flags & FLAG_ALPHA_SHIFT) != 0;
                if pressed {
                    self.pending_shift = false;
                    emitted.push("⇪");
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
    ) -> Vec<String> {
        self.last_flags = flags;
        let was_pending_shift = std::mem::take(&mut self.pending_shift);
        let Some(glyph) = resolved_glyph else {
            return Vec::new();
        };
        let mut emitted = Vec::new();
        if was_pending_shift
            && (flags & FLAG_SHIFT) != 0
            && (is_shift_preserving_special(keycode) || (flags & SHORTCUT_MODIFIER_MASK) != 0)
        {
            emitted.push("⇧".to_string());
        }
        emitted.push(glyph);
        emitted
    }

    fn on_key_down_autorepeat(&mut self, flags: u64) {
        self.last_flags = flags;
        self.pending_shift = false;
    }
}

struct TapContext {
    app: AppHandle,
    port: *mut c_void,
    state: Cell<ModifierTapState>,
}

struct TapHandle {
    port: *mut c_void,
    source: *mut c_void,
    context_ptr: *mut TapContext,
}

impl Drop for TapHandle {
    fn drop(&mut self) {
        unsafe {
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
            }
            return;
        }
        if event.is_null() {
            return;
        }
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        if unsafe { IsSecureEventInputEnabled() } != 0 {
            let mut state = context.state.get();
            state.reset();
            context.state.set(state);
            return;
        }

        let flags = unsafe { CGEventGetFlags(event) };
        let keycode_raw = unsafe { CGEventGetIntegerValueField(event, K_CG_KEYBOARD_EVENT_KEYCODE) };
        let Ok(keycode) = u16::try_from(keycode_raw) else {
            return;
        };

        if event_type == K_CG_EVENT_FLAGS_CHANGED {
            let mut state = context.state.get();
            let emitted = state.on_flags_changed(keycode, flags);
            context.state.set(state);
            for glyph in emitted {
                handle_captured_glyph(&context.app, glyph.to_string(), mtm);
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
            let resolved = resolve_keydown_glyph(event, keycode, flags);
            let mut state = context.state.get();
            let emitted = state.on_key_down(keycode, flags, resolved);
            context.state.set(state);
            for glyph in emitted {
                handle_captured_glyph(&context.app, glyph, mtm);
            }
        }
    }));
    event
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

    #[test]
    fn modifier_state_reports_non_shift_modifier_key_down_edges() {
        let mut state = ModifierTapState::default();
        assert_eq!(state.on_flags_changed(VK_COMMAND, FLAG_COMMAND), vec!["⌘"]);
        assert_eq!(state.on_flags_changed(VK_COMMAND, FLAG_COMMAND), Vec::<&str>::new());
        assert_eq!(state.on_flags_changed(VK_COMMAND, 0), Vec::<&str>::new());
        assert_eq!(
            state.on_flags_changed(VK_RIGHT_COMMAND, FLAG_COMMAND),
            vec!["⌘"]
        );
        assert_eq!(
            state.on_flags_changed(VK_RIGHT_COMMAND, 0),
            Vec::<&str>::new()
        );
        assert_eq!(
            state.on_flags_changed(VK_RIGHT_OPTION, FLAG_ALTERNATE),
            vec!["⌥"]
        );
        assert_eq!(
            state.on_flags_changed(VK_RIGHT_CONTROL, FLAG_ALTERNATE | FLAG_CONTROL),
            vec!["⌃"]
        );
        assert_eq!(
            state.on_flags_changed(
                VK_CAPS_LOCK,
                FLAG_ALTERNATE | FLAG_CONTROL | FLAG_ALPHA_SHIFT
            ),
            vec!["⇪"]
        );
        assert_eq!(
            state.on_flags_changed(VK_CAPS_LOCK, FLAG_ALTERNATE | FLAG_CONTROL),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn shift_hides_modifier_glyph_for_uppercase_symbols_and_space() {
        let mut state = ModifierTapState::default();
        assert_eq!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT), Vec::<&str>::new());
        assert_eq!(state.on_key_down(0x00, FLAG_SHIFT, Some("A".into())), vec!["A"]);
        assert_eq!(state.on_key_down(0x0B, FLAG_SHIFT, Some("B".into())), vec!["B"]);
        assert_eq!(state.on_flags_changed(VK_SHIFT, 0), Vec::<&str>::new());

        assert_eq!(
            state.on_flags_changed(VK_RIGHT_SHIFT, FLAG_SHIFT),
            Vec::<&str>::new()
        );
        assert_eq!(state.on_key_down(0x13, FLAG_SHIFT, Some("@".into())), vec!["@"]);
        assert_eq!(state.on_key_down(0x14, FLAG_SHIFT, Some("#".into())), vec!["#"]);
        assert_eq!(
            state.on_key_down(VK_SPACE, FLAG_SHIFT, Some("␣".into())),
            vec!["␣"]
        );
        assert_eq!(state.on_flags_changed(VK_RIGHT_SHIFT, 0), Vec::<&str>::new());
    }

    #[test]
    fn solo_shift_tap_emits_on_release_once() {
        let mut state = ModifierTapState::default();
        assert_eq!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT), Vec::<&str>::new());
        assert_eq!(state.on_flags_changed(VK_SHIFT, 0), vec!["⇧"]);

        assert_eq!(
            state.on_flags_changed(VK_RIGHT_SHIFT, FLAG_SHIFT),
            Vec::<&str>::new()
        );
        assert_eq!(state.on_flags_changed(VK_RIGHT_SHIFT, 0), vec!["⇧"]);

        // Holding both Shift keys and releasing one after another only emits once when Shift clears.
        assert_eq!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT), Vec::<&str>::new());
        assert_eq!(
            state.on_flags_changed(VK_RIGHT_SHIFT, FLAG_SHIFT),
            Vec::<&str>::new()
        );
        assert_eq!(state.on_flags_changed(VK_SHIFT, 0), vec!["⇧"]);
    }

    #[test]
    fn shift_with_shortcut_modifiers_preserves_actual_order() {
        // Shift -> Cmd -> A => ["⇧", "⌘"], then ["A"]
        let mut state = ModifierTapState::default();
        assert_eq!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT), Vec::<&str>::new());
        assert_eq!(
            state.on_flags_changed(VK_COMMAND, FLAG_SHIFT | FLAG_COMMAND),
            vec!["⇧", "⌘"]
        );
        assert_eq!(
            state.on_key_down(0x00, FLAG_SHIFT | FLAG_COMMAND, Some("A".into())),
            vec!["A"]
        );
        assert_eq!(state.on_flags_changed(VK_COMMAND, FLAG_SHIFT), Vec::<&str>::new());
        assert_eq!(state.on_flags_changed(VK_SHIFT, 0), Vec::<&str>::new());

        // Shift -> Opt -> F => ["⇧", "⌥"], then ["F"]
        assert_eq!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT), Vec::<&str>::new());
        assert_eq!(
            state.on_flags_changed(VK_OPTION, FLAG_SHIFT | FLAG_ALTERNATE),
            vec!["⇧", "⌥"]
        );
        assert_eq!(
            state.on_key_down(0x03, FLAG_SHIFT | FLAG_ALTERNATE, Some("F".into())),
            vec!["F"]
        );
        assert_eq!(state.on_flags_changed(VK_OPTION, FLAG_SHIFT), Vec::<&str>::new());
        assert_eq!(state.on_flags_changed(VK_SHIFT, 0), Vec::<&str>::new());

        // Cmd -> Shift -> A => ["⌘"], ["⇧"], ["A"]
        assert_eq!(state.on_flags_changed(VK_COMMAND, FLAG_COMMAND), vec!["⌘"]);
        assert_eq!(
            state.on_flags_changed(VK_SHIFT, FLAG_COMMAND | FLAG_SHIFT),
            vec!["⇧"]
        );
        assert_eq!(
            state.on_key_down(0x00, FLAG_COMMAND | FLAG_SHIFT, Some("A".into())),
            vec!["A"]
        );
        assert_eq!(state.on_flags_changed(VK_SHIFT, FLAG_COMMAND), Vec::<&str>::new());
        assert_eq!(state.on_flags_changed(VK_COMMAND, 0), Vec::<&str>::new());
    }

    #[test]
    fn shift_with_navigation_or_editing_specials_flushes_shift_once() {
        let mut state = ModifierTapState::default();
        assert_eq!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT), Vec::<&str>::new());
        assert_eq!(
            state.on_key_down(VK_TAB, FLAG_SHIFT, Some("⇥".into())),
            vec!["⇧", "⇥"]
        );
        assert_eq!(state.on_flags_changed(VK_SHIFT, 0), Vec::<&str>::new());

        // Holding Shift while pressing LeftArrow twice prepends ⇧ only before the first arrow.
        assert_eq!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT), Vec::<&str>::new());
        assert_eq!(
            state.on_key_down(VK_LEFT_ARROW, FLAG_SHIFT, Some("←".into())),
            vec!["⇧", "←"]
        );
        assert_eq!(
            state.on_key_down(VK_LEFT_ARROW, FLAG_SHIFT, Some("←".into())),
            vec!["←"]
        );
        assert_eq!(state.on_flags_changed(VK_SHIFT, 0), Vec::<&str>::new());

        for (keycode, glyph) in [
            (VK_RETURN, "⏎"),
            (VK_DELETE, "⌫"),
            (VK_FORWARD_DELETE, "⌦"),
            (VK_ESCAPE, "⎋"),
        ] {
            assert_eq!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT), Vec::<&str>::new());
            assert_eq!(
                state.on_key_down(keycode, FLAG_SHIFT, Some(glyph.into())),
                vec!["⇧", glyph]
            );
            assert_eq!(state.on_flags_changed(VK_SHIFT, 0), Vec::<&str>::new());
        }
    }

    #[test]
    fn unmapped_key_capslock_and_reset_clear_pending_shift() {
        // Shift + unmapped key (e.g. F1 0x7A) must not leak ⇧ on release.
        let mut state = ModifierTapState::default();
        assert_eq!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT), Vec::<&str>::new());
        assert_eq!(state.on_key_down(0x7A, FLAG_SHIFT, None), Vec::<String>::new());
        assert_eq!(state.on_flags_changed(VK_SHIFT, 0), Vec::<&str>::new());

        // Shift + CapsLock emits only ⇪.
        assert_eq!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT), Vec::<&str>::new());
        assert_eq!(
            state.on_flags_changed(VK_CAPS_LOCK, FLAG_SHIFT | FLAG_ALPHA_SHIFT),
            vec!["⇪"]
        );
        assert_eq!(
            state.on_flags_changed(VK_SHIFT, FLAG_ALPHA_SHIFT),
            Vec::<&str>::new()
        );
        assert_eq!(
            state.on_flags_changed(VK_CAPS_LOCK, 0),
            Vec::<&str>::new()
        );

        // Secure input / tap re-enable reset drops pending_shift.
        assert_eq!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT), Vec::<&str>::new());
        state.reset();
        assert_eq!(state.on_flags_changed(VK_SHIFT, 0), Vec::<&str>::new());

        // Autorepeat drops pending_shift as well.
        assert_eq!(state.on_flags_changed(VK_SHIFT, FLAG_SHIFT), Vec::<&str>::new());
        state.on_key_down_autorepeat(FLAG_SHIFT);
        assert_eq!(state.on_flags_changed(VK_SHIFT, 0), Vec::<&str>::new());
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
}
