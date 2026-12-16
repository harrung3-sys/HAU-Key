//! Lightweight Windows text-input detector (GetGUIThreadInfo + background UI Automation).
//! Keeps `WH_KEYBOARD_LL` hook at O(1) nanosecond latency via `AtomicBool`.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, GUITHREADINFO,
};

static TEXT_INPUT_ACTIVE: AtomicBool = AtomicBool::new(false);
static LAST_FG_HWND: AtomicIsize = AtomicIsize::new(0);

/// Instant O(1) check safe to call inside `WH_KEYBOARD_LL`.
#[inline]
pub fn is_text_input_focused() -> bool {
    // Fast-path synchronous check: if Win32 reports an active caret right now, trust it immediately.
    if has_win32_caret_now() {
        return true;
    }
    TEXT_INPUT_ACTIVE.load(Ordering::Relaxed)
}

/// Returns true if the foreground window changed since the last check (used to reset stale Pinyin).
pub fn take_foreground_changed() -> bool {
    unsafe {
        let fg = GetForegroundWindow() as isize;
        let prev = LAST_FG_HWND.swap(fg, Ordering::Relaxed);
        prev != 0 && prev != fg
    }
}

fn has_win32_caret_now() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return false;
        }
        let tid = GetWindowThreadProcessId(fg, null_mut());
        if tid == 0 {
            return false;
        }
        let mut gui: GUITHREADINFO = std::mem::zeroed();
        gui.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
        if GetGUIThreadInfo(tid, &mut gui) != 0 && !gui.hwndCaret.is_null() {
            return true;
        }
    }
    false
}

fn is_non_text_desktop_or_shell(hwnd: HWND) -> bool {
    if hwnd.is_null() {
        return true;
    }
    let mut buf = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return false;
    }
    let cls = String::from_utf16_lossy(&buf[..len as usize]);
    matches!(
        cls.as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}

pub fn start_focus_watcher() {
    std::thread::spawn(|| unsafe {
        let hr = CoInitializeEx(null(), COINIT_APARTMENTTHREADED);
        let mut uia: *mut IUIAutomation = null_mut();
        if hr >= 0 {
            let mut obj: *mut c_void = null_mut();
            let res = CoCreateInstance(
                &CLSID_CUI_AUTOMATION,
                null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_IUI_AUTOMATION,
                &mut obj,
            );
            if res >= 0 && !obj.is_null() {
                uia = obj as *mut IUIAutomation;
            }
        }

        loop {
            let fg = GetForegroundWindow();
            let active = if fg.is_null() || is_non_text_desktop_or_shell(fg) {
                false
            } else if has_win32_caret_now() {
                true
            } else if !uia.is_null() {
                check_uia_focused_editable(uia)
            } else {
                false
            };

            TEXT_INPUT_ACTIVE.store(active, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(120));
        }
    });
}

unsafe fn check_uia_focused_editable(uia: *mut IUIAutomation) -> bool {
    let vtbl = (*uia).vtbl;
    let mut el: *mut IUIAutomationElement = null_mut();
    let hr = ((*vtbl).get_focused_element)(uia, &mut el);
    if hr < 0 || el.is_null() {
        return false;
    }

    let result = is_element_editable(el);
    let el_vtbl = (*el).vtbl;
    ((*el_vtbl).release)(el as *mut c_void);
    result
}

unsafe fn is_element_editable(el: *mut IUIAutomationElement) -> bool {
    let vtbl = (*el).vtbl;

    // Must be enabled
    let mut enabled: i32 = 1;
    if ((*vtbl).get_current_is_enabled)(el, &mut enabled) >= 0 && enabled == 0 {
        return false;
    }

    // Check ControlType
    let mut ctrl_type: i32 = 0;
    let got_type = ((*vtbl).get_current_control_type)(el, &mut ctrl_type) >= 0;

    // Check ValuePattern (if present, verify !IsReadOnly)
    let mut val_pat: *mut IUIAutomationValuePattern = null_mut();
    let has_val_pat = ((*vtbl).get_current_pattern)(
        el,
        UIA_VALUE_PATTERN_ID,
        &mut val_pat as *mut *mut IUIAutomationValuePattern as *mut *mut c_void,
    ) >= 0
        && !val_pat.is_null();

    let mut is_read_only = false;
    if has_val_pat {
        let mut ro: i32 = 0;
        let vp_vtbl = (*val_pat).vtbl;
        if ((*vp_vtbl).get_current_is_read_only)(val_pat, &mut ro) >= 0 {
            is_read_only = ro != 0;
        }
        ((*vp_vtbl).release)(val_pat as *mut c_void);
    }

    if is_read_only {
        return false;
    }

    if got_type {
        // Edit (50004) or ComboBox (50003)
        if ctrl_type == UIA_EDIT_CONTROL_TYPE_ID {
            return true;
        }
        if ctrl_type == UIA_COMBO_BOX_CONTROL_TYPE_ID && has_val_pat {
            return true;
        }
    }

    // Writable ValuePattern on custom text boxes
    if has_val_pat {
        return true;
    }

    // TextEditPattern (10032) — used by modern rich editors / contenteditable / terminal
    let mut te_pat: *mut IUnknown = null_mut();
    let has_te_pat = ((*vtbl).get_current_pattern)(
        el,
        UIA_TEXT_EDIT_PATTERN_ID,
        &mut te_pat as *mut *mut IUnknown as *mut *mut c_void,
    ) >= 0
        && !te_pat.is_null();
    if has_te_pat {
        let te_vtbl = (*te_pat).vtbl;
        ((*te_vtbl).release)(te_pat as *mut c_void);
        return true;
    }

    false
}

// --- Minimal COM & UIAutomation FFI ---

const COINIT_APARTMENTTHREADED: u32 = 0x2;
const CLSCTX_INPROC_SERVER: u32 = 0x1;

const UIA_VALUE_PATTERN_ID: i32 = 10002;
const UIA_TEXT_EDIT_PATTERN_ID: i32 = 10032;
const UIA_COMBO_BOX_CONTROL_TYPE_ID: i32 = 50003;
const UIA_EDIT_CONTROL_TYPE_ID: i32 = 50004;

#[repr(C)]
struct GUID {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

// {FF48DBA4-60EF-4201-AA87-54103EEF594E}
const CLSID_CUI_AUTOMATION: GUID = GUID {
    data1: 0xFF48DBA4,
    data2: 0x60EF,
    data3: 0x4201,
    data4: [0xAA, 0x87, 0x54, 0x10, 0x3E, 0xEF, 0x59, 0x4E],
};

// {30CBE57D-D9D0-452A-AB13-7AC5AC4825EE}
const IID_IUI_AUTOMATION: GUID = GUID {
    data1: 0x30CBE57D,
    data2: 0xD9D0,
    data3: 0x452A,
    data4: [0xAB, 0x13, 0x7A, 0xC5, 0xAC, 0x48, 0x25, 0xEE],
};

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(pv_reserved: *const c_void, dw_co_init: u32) -> i32;
    fn CoCreateInstance(
        rclsid: *const GUID,
        p_unk_outer: *mut c_void,
        dw_cls_context: u32,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> i32;
}

#[repr(C)]
struct IUnknown {
    vtbl: *const IUnknownVtbl,
}

#[repr(C)]
struct IUnknownVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct IUIAutomation {
    vtbl: *const IUIAutomationVtbl,
}

#[repr(C)]
struct IUIAutomationVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    _compare_elements: *const c_void,
    _compare_runtime_ids: *const c_void,
    _get_root_element: *const c_void,
    _element_from_handle: *const c_void,
    _element_from_point: *const c_void,
    get_focused_element:
        unsafe extern "system" fn(*mut IUIAutomation, *mut *mut IUIAutomationElement) -> i32,
}

#[repr(C)]
struct IUIAutomationElement {
    vtbl: *const IUIAutomationElementVtbl,
}

#[repr(C)]
struct IUIAutomationElementVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    _set_focus: *const c_void,                     // 3
    _get_runtime_id: *const c_void,                // 4
    _find_first: *const c_void,                    // 5
    _find_all: *const c_void,                      // 6
    _find_first_build_cache: *const c_void,        // 7
    _find_all_build_cache: *const c_void,          // 8
    _build_updated_cache: *const c_void,           // 9
    _get_current_property_value: *const c_void,    // 10
    _get_current_property_value_ex: *const c_void, // 11
    _get_cached_property_value: *const c_void,     // 12
    _get_cached_property_value_ex: *const c_void,  // 13
    _get_current_pattern_as: *const c_void,        // 14
    _get_cached_pattern_as: *const c_void,         // 15
    get_current_pattern:
        unsafe extern "system" fn(*mut IUIAutomationElement, i32, *mut *mut c_void) -> i32, // 16
    _get_cached_pattern: *const c_void,            // 17
    _get_cached_parent: *const c_void,             // 18
    _get_cached_children: *const c_void,           // 19
    _get_current_process_id: *const c_void,        // 20
    get_current_control_type:
        unsafe extern "system" fn(*mut IUIAutomationElement, *mut i32) -> i32, // 21
    _get_current_localized_control_type: *const c_void, // 22
    _get_current_name: *const c_void,              // 23
    _get_current_accelerator_key: *const c_void,   // 24
    _get_current_access_key: *const c_void,        // 25
    _get_current_has_keyboard_focus: *const c_void,// 26
    _get_current_is_keyboard_focusable: *const c_void, // 27
    get_current_is_enabled:
        unsafe extern "system" fn(*mut IUIAutomationElement, *mut i32) -> i32, // 28
}

#[repr(C)]
struct IUIAutomationValuePattern {
    vtbl: *const IUIAutomationValuePatternVtbl,
}

#[repr(C)]
struct IUIAutomationValuePatternVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    _set_value: *const c_void,
    _get_current_value: *const c_void,
    get_current_is_read_only:
        unsafe extern "system" fn(*mut IUIAutomationValuePattern, *mut i32) -> i32,
}

#[allow(dead_code)]
fn _unused(_: LPARAM) {}
