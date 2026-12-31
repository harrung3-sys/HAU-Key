//! Lightweight Windows text-input & caret-position detector
//! (GetGUIThreadInfo + background UI Automation + instant click wake).
//! Keeps `WH_KEYBOARD_LL` hook at O(1) nanosecond latency via atomics.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, GUITHREADINFO,
};

static TEXT_INPUT_ACTIVE: AtomicBool = AtomicBool::new(false);
static TC_MODE_ACTIVE: AtomicBool = AtomicBool::new(false);
static LAST_FG_HWND: AtomicIsize = AtomicIsize::new(0);

static UIA_CARET_VALID: AtomicBool = AtomicBool::new(false);
static UIA_CARET_X: AtomicI32 = AtomicI32::new(0);
static UIA_CARET_Y: AtomicI32 = AtomicI32::new(0);

static WAKE_LOCK: Mutex<bool> = Mutex::new(false);
static WAKE_CV: Condvar = Condvar::new();

/// Instant O(1) check safe to call inside `WH_KEYBOARD_LL`.
#[inline]
pub fn is_text_input_focused() -> bool {
    if has_win32_caret_now() {
        return true;
    }
    TEXT_INPUT_ACTIVE.load(Ordering::Relaxed)
}

/// Returns the last UIA caret or focused input-box position `(x, y)` in screen coordinates.
#[inline]
pub fn get_uia_caret_pos() -> Option<(i32, i32)> {
    if UIA_CARET_VALID.load(Ordering::Relaxed) {
        Some((
            UIA_CARET_X.load(Ordering::Relaxed),
            UIA_CARET_Y.load(Ordering::Relaxed),
        ))
    } else {
        None
    }
}

/// Enables/disables UI Automation polling. In EN/VI modes the watcher sleeps at 0.0% CPU.
pub fn set_tc_mode_active(active: bool) {
    TC_MODE_ACTIVE.store(active, Ordering::Relaxed);
    if !active {
        TEXT_INPUT_ACTIVE.store(false, Ordering::Relaxed);
        UIA_CARET_VALID.store(false, Ordering::Relaxed);
    }
    trigger_focus_refresh();
}

/// Wakes the background watcher immediately (e.g. after a mouse click into/out of a chat box).
pub fn trigger_focus_refresh() {
    if !TC_MODE_ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    if let Ok(mut pending) = WAKE_LOCK.try_lock() {
        *pending = true;
        WAKE_CV.notify_one();
    }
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
            // Sleep completely (0.0% CPU, zero UIA polling) when NOT in Traditional Chinese mode!
            if !TC_MODE_ACTIVE.load(Ordering::Relaxed) {
                if let Ok(guard) = WAKE_LOCK.lock() {
                    let mut guard = WAKE_CV
                        .wait_while(guard, |p| !*p && !TC_MODE_ACTIVE.load(Ordering::Relaxed))
                        .unwrap_or_else(|e| e.into_inner());
                    *guard = false;
                } else {
                    std::thread::sleep(Duration::from_millis(250));
                }
                continue;
            }

            let fg = GetForegroundWindow();
            let (active, caret_pos) = if fg.is_null() || is_non_text_desktop_or_shell(fg) {
                (false, None)
            } else if !uia.is_null() {
                check_uia_focused_editable(uia)
            } else if has_win32_caret_now() {
                (true, None)
            } else {
                (false, None)
            };

            let final_active = active || has_win32_caret_now();
            TEXT_INPUT_ACTIVE.store(final_active, Ordering::Relaxed);
            if let Some((cx, cy)) = caret_pos {
                UIA_CARET_X.store(cx, Ordering::Relaxed);
                UIA_CARET_Y.store(cy, Ordering::Relaxed);
                UIA_CARET_VALID.store(true, Ordering::Relaxed);
            } else if !final_active {
                UIA_CARET_VALID.store(false, Ordering::Relaxed);
            }

            if let Ok(guard) = WAKE_LOCK.lock() {
                // Only light 500ms fallback check while in TC mode; clicks wake it immediately!
                let (mut guard, _) = WAKE_CV
                    .wait_timeout_while(guard, Duration::from_millis(500), |p| !*p)
                    .unwrap_or_else(|e| e.into_inner());
                if *guard {
                    *guard = false;
                    drop(guard);
                    std::thread::sleep(Duration::from_millis(25));
                }
            } else {
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    });
}

unsafe fn check_uia_focused_editable(uia: *mut IUIAutomation) -> (bool, Option<(i32, i32)>) {
    let vtbl = (*uia).vtbl;
    let mut el: *mut IUIAutomationElement = null_mut();
    let hr = ((*vtbl).get_focused_element)(uia, &mut el);
    if hr < 0 || el.is_null() {
        return (false, None);
    }

    let editable = is_element_editable(el);
    let pos = if editable {
        extract_element_caret_or_rect(el)
    } else {
        None
    };

    let el_vtbl = (*el).vtbl;
    ((*el_vtbl).release)(el as *mut c_void);
    (editable, pos)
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
        // Edit (50004) or editable ComboBox (50003)
        if ctrl_type == UIA_EDIT_CONTROL_TYPE_ID {
            return true;
        }
        if ctrl_type == UIA_COMBO_BOX_CONTROL_TYPE_ID && has_val_pat {
            return true;
        }
    }

    // TextEditPattern (10032) — used by modern rich chat boxes / contenteditable / VS Code / Antigravity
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

unsafe fn extract_element_caret_or_rect(el: *mut IUIAutomationElement) -> Option<(i32, i32)> {
    let vtbl = (*el).vtbl;

    // 1. Try TextPattern -> GetSelection() -> GetBoundingRectangles() for exact text cursor
    let mut txt_pat: *mut IUIAutomationTextPattern = null_mut();
    if ((*vtbl).get_current_pattern)(
        el,
        UIA_TEXT_PATTERN_ID,
        &mut txt_pat as *mut *mut IUIAutomationTextPattern as *mut *mut c_void,
    ) >= 0
        && !txt_pat.is_null()
    {
        let tp_vtbl = (*txt_pat).vtbl;
        let mut arr: *mut IUIAutomationTextRangeArray = null_mut();
        let hr_sel = ((*tp_vtbl).get_selection)(txt_pat, &mut arr);
        let mut found_caret: Option<(i32, i32)> = None;

        if hr_sel >= 0 && !arr.is_null() {
            let arr_vtbl = (*arr).vtbl;
            let mut len: i32 = 0;
            if ((*arr_vtbl).get_length)(arr, &mut len) >= 0 && len > 0 {
                let mut rng: *mut IUIAutomationTextRange = null_mut();
                if ((*arr_vtbl).get_element)(arr, 0, &mut rng) >= 0 && !rng.is_null() {
                    let rng_vtbl = (*rng).vtbl;
                    let mut sa: *mut c_void = null_mut();
                    if ((*rng_vtbl).get_bounding_rectangles)(rng, &mut sa) >= 0 && !sa.is_null() {
                        found_caret = read_first_rect_from_safearray(sa);
                        SafeArrayDestroy(sa);
                    }
                    ((*rng_vtbl).release)(rng as *mut c_void);
                }
            }
            ((*arr_vtbl).release)(arr as *mut c_void);
        }
        ((*tp_vtbl).release)(txt_pat as *mut c_void);

        if found_caret.is_some() {
            return found_caret;
        }
    }

    // 2. Fallback: exact bounding rectangle of the focused chat/input box
    let mut rc: RECT = std::mem::zeroed();
    if ((*vtbl).get_current_bounding_rectangle)(el, &mut rc) >= 0
        && (rc.right > rc.left && rc.bottom > rc.top)
    {
        return Some((rc.left + 8, rc.bottom + 6));
    }

    None
}

unsafe fn read_first_rect_from_safearray(sa: *mut c_void) -> Option<(i32, i32)> {
    let mut lb: i32 = 0;
    let mut ub: i32 = -1;
    if SafeArrayGetLBound(sa, 1, &mut lb) < 0 || SafeArrayGetUBound(sa, 1, &mut ub) < 0 {
        return None;
    }
    if ub - lb + 1 < 4 {
        return None;
    }
    let mut data_ptr: *mut f64 = null_mut();
    if SafeArrayAccessData(sa, &mut data_ptr as *mut *mut f64 as *mut *mut c_void) < 0
        || data_ptr.is_null()
    {
        return None;
    }
    let left = *data_ptr.add(0);
    let top = *data_ptr.add(1);
    let height = *data_ptr.add(3);
    SafeArrayUnaccessData(sa);

    if left.is_finite() && top.is_finite() && height.is_finite() && (left != 0.0 || top != 0.0) {
        Some((left.round() as i32, (top + height.max(18.0)).round() as i32 + 6))
    } else {
        None
    }
}

// --- Minimal COM & UIAutomation FFI ---

const COINIT_APARTMENTTHREADED: u32 = 0x2;
const CLSCTX_INPROC_SERVER: u32 = 0x1;

const UIA_VALUE_PATTERN_ID: i32 = 10002;
const UIA_TEXT_PATTERN_ID: i32 = 10014;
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

#[link(name = "oleaut32")]
extern "system" {
    fn SafeArrayGetLBound(psa: *mut c_void, n_dim: u32, pl_lbound: *mut i32) -> i32;
    fn SafeArrayGetUBound(psa: *mut c_void, n_dim: u32, pl_ubound: *mut i32) -> i32;
    fn SafeArrayAccessData(psa: *mut c_void, ppv_data: *mut *mut c_void) -> i32;
    fn SafeArrayUnaccessData(psa: *mut c_void) -> i32;
    fn SafeArrayDestroy(psa: *mut c_void) -> i32;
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
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32, // 0
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,                                        // 1
    release: unsafe extern "system" fn(*mut c_void) -> u32,                                        // 2
    _set_focus: *const c_void,                                                                     // 3
    _get_runtime_id: *const c_void,                                                                // 4
    _find_first: *const c_void,                                                                    // 5
    _find_all: *const c_void,                                                                      // 6
    _find_first_build_cache: *const c_void,                                                        // 7
    _find_all_build_cache: *const c_void,                                                          // 8
    _build_updated_cache: *const c_void,                                                           // 9
    _get_current_property_value: *const c_void,                                                    // 10
    _get_current_property_value_ex: *const c_void,                                                 // 11
    _get_cached_property_value: *const c_void,                                                     // 12
    _get_cached_property_value_ex: *const c_void,                                                  // 13
    _get_current_pattern_as: *const c_void,                                                        // 14
    _get_cached_pattern_as: *const c_void,                                                         // 15
    get_current_pattern:
        unsafe extern "system" fn(*mut IUIAutomationElement, i32, *mut *mut c_void) -> i32,        // 16
    _get_cached_pattern: *const c_void,                                                            // 17
    _get_cached_parent: *const c_void,                                                             // 18
    _get_cached_children: *const c_void,                                                           // 19
    _get_current_process_id: *const c_void,                                                        // 20
    get_current_control_type:
        unsafe extern "system" fn(*mut IUIAutomationElement, *mut i32) -> i32,                     // 21
    _get_current_localized_control_type: *const c_void,                                            // 22
    _get_current_name: *const c_void,                                                              // 23
    _get_current_accelerator_key: *const c_void,                                                   // 24
    _get_current_access_key: *const c_void,                                                        // 25
    _get_current_has_keyboard_focus: *const c_void,                                                // 26
    _get_current_is_keyboard_focusable: *const c_void,                                             // 27
    get_current_is_enabled:
        unsafe extern "system" fn(*mut IUIAutomationElement, *mut i32) -> i32,                     // 28
    _get_current_automation_id: *const c_void,                                                     // 29
    _get_current_class_name: *const c_void,                                                        // 30
    _get_current_help_text: *const c_void,                                                         // 31
    _get_current_culture: *const c_void,                                                           // 32
    _get_current_is_control_element: *const c_void,                                                // 33
    _get_current_is_content_element: *const c_void,                                                // 34
    _get_current_is_password: *const c_void,                                                       // 35
    _get_current_native_window_handle: *const c_void,                                              // 36
    _get_current_item_type: *const c_void,                                                         // 37
    _get_current_is_offscreen: *const c_void,                                                      // 38
    _get_current_orientation: *const c_void,                                                       // 39
    _get_current_framework_id: *const c_void,                                                      // 40
    _get_current_is_required_for_form: *const c_void,                                              // 41
    _get_current_item_status: *const c_void,                                                       // 42
    get_current_bounding_rectangle:
        unsafe extern "system" fn(*mut IUIAutomationElement, *mut RECT) -> i32,                    // 43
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

#[repr(C)]
struct IUIAutomationTextPattern {
    vtbl: *const IUIAutomationTextPatternVtbl,
}

#[repr(C)]
struct IUIAutomationTextPatternVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32, // 0
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,                                        // 1
    release: unsafe extern "system" fn(*mut c_void) -> u32,                                        // 2
    _range_from_point: *const c_void,                                                              // 3
    _range_from_child: *const c_void,                                                              // 4
    get_selection:
        unsafe extern "system" fn(*mut IUIAutomationTextPattern, *mut *mut IUIAutomationTextRangeArray) -> i32, // 5
}

#[repr(C)]
struct IUIAutomationTextRangeArray {
    vtbl: *const IUIAutomationTextRangeArrayVtbl,
}

#[repr(C)]
struct IUIAutomationTextRangeArrayVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32, // 0
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,                                        // 1
    release: unsafe extern "system" fn(*mut c_void) -> u32,                                        // 2
    get_length: unsafe extern "system" fn(*mut IUIAutomationTextRangeArray, *mut i32) -> i32,      // 3
    get_element: unsafe extern "system" fn(
        *mut IUIAutomationTextRangeArray,
        i32,
        *mut *mut IUIAutomationTextRange,
    ) -> i32,                                                                                      // 4
}

#[repr(C)]
struct IUIAutomationTextRange {
    vtbl: *const IUIAutomationTextRangeVtbl,
}

#[repr(C)]
struct IUIAutomationTextRangeVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32, // 0
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,                                        // 1
    release: unsafe extern "system" fn(*mut c_void) -> u32,                                        // 2
    _clone: *const c_void,                                                                         // 3
    _compare: *const c_void,                                                                       // 4
    _compare_endpoints: *const c_void,                                                             // 5
    _expand_to_enclosing_unit: *const c_void,                                                      // 6
    _find_attribute: *const c_void,                                                                // 7
    _find_text: *const c_void,                                                                     // 8
    _get_attribute_value: *const c_void,                                                           // 9
    get_bounding_rectangles:
        unsafe extern "system" fn(*mut IUIAutomationTextRange, *mut *mut c_void) -> i32,            // 10
}
