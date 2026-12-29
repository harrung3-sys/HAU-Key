//! Native Win32 + GDI+ Modern HAU UI: High-DPI, Anti-Aliased, System Tray, Floating Pill, Candidate Box, Settings.

use std::cell::RefCell;
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC,
    CreateDIBSection, CreateFontW, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint,
    FillRect, GetDC, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, ReleaseDC, SelectObject,
    SetBkMode, SetTextColor, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CLEARTYPE_QUALITY,
    DIB_RGB_COLORS, DT_CALCRECT, DT_CENTER, DT_LEFT, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, HFONT,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_LCONTROL, VK_LMENU,
    VK_LSHIFT, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_SHIFT,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, GetClientRect, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo,
    GetWindowRect, GetWindowThreadProcessId, IsWindowVisible, KillTimer, LoadCursorW,
    PostQuitMessage, RegisterClassW, SendMessageW, SetCursor, SetForegroundWindow, SetTimer,
    SetWindowPos, ShowWindow, SystemParametersInfoW, TrackPopupMenu, CW_USEDEFAULT, GUITHREADINFO,
    HICON, HWND_TOPMOST, ICONINFO, ICON_BIG, ICON_SMALL, IDC_ARROW, IDC_HAND, MF_CHECKED,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, TPM_BOTTOMALIGN, TPM_LEFTALIGN, WM_APP, WM_CLOSE,
    WM_COMMAND, WM_DESTROY, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP,
    WM_SETICON, WM_TIMER, WNDCLASSW, WS_CAPTION, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_OVERLAPPED, WS_POPUP, WS_SYSMENU,
};

use crate::config::{set_windows_autostart, Hotkey, Mode, TriKeyConfig};
use crate::gdi_plus::{argb, GpCanvas};

pub const INJECTED_TAG: usize = 0x5452494B; // "TRIK"
const WM_TRAY: u32 = WM_APP + 1;
const TIMER_PILL: usize = 1;

const IDM_MODE_EN: usize = 1001;
const IDM_MODE_VI: usize = 1002;
const IDM_MODE_TC: usize = 1003;
const IDM_SETTINGS: usize = 1004;
const IDM_EXIT: usize = 1005;

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

fn get_system_dpi() -> f32 {
    unsafe {
        let user32 = LoadLibraryW(to_wide("user32.dll").as_ptr());
        if !user32.is_null() {
            if let Some(f) = GetProcAddress(user32, b"GetDpiForSystem\0".as_ptr()) {
                type DpiFn = unsafe extern "system" fn() -> u32;
                let func: DpiFn = std::mem::transmute(f);
                let d = func();
                if d >= 72 {
                    return d as f32 / 96.0;
                }
            }
        }
    }
    1.0
}

fn enable_win11_dark_frame(hwnd: HWND, rounded: bool) {
    unsafe {
        let dwm = LoadLibraryW(to_wide("dwmapi.dll").as_ptr());
        if dwm.is_null() {
            return;
        }
        let proc = GetProcAddress(dwm, b"DwmSetWindowAttribute\0".as_ptr());
        if let Some(func) = proc {
            type DwmFn = unsafe extern "system" fn(HWND, u32, *const u32, u32) -> i32;
            let dwm_set: DwmFn = std::mem::transmute(func);
            let dark: u32 = 1;
            let _ = dwm_set(hwnd, 20, &dark, 4);
            if rounded {
                let corner: u32 = 2;
                let _ = dwm_set(hwnd, 33, &corner, 4);
            }
        }
    }
}

pub fn is_key_down(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

pub fn is_caps_lock_on() -> bool {
    unsafe { (GetKeyState(VK_CAPITAL as i32) & 0x0001) != 0 }
}

pub fn modifiers_state() -> (bool, bool, bool) {
    let shift = is_key_down(VK_SHIFT) || is_key_down(VK_LSHIFT) || is_key_down(VK_RSHIFT);
    let ctrl = is_key_down(VK_CONTROL) || is_key_down(VK_LCONTROL) || is_key_down(VK_RCONTROL);
    let alt = is_key_down(VK_MENU) || is_key_down(VK_LMENU) || is_key_down(VK_RMENU);
    (shift, ctrl, alt)
}

pub fn send_backspaces(count: usize) {
    if count == 0 {
        return;
    }
    let mut inputs = Vec::with_capacity(count * 2);
    for _ in 0..count {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_BACK,
                    wScan: 0x0E,
                    dwFlags: 0,
                    time: 0,
                    dwExtraInfo: INJECTED_TAG,
                },
            },
        });
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_BACK,
                    wScan: 0x0E,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: INJECTED_TAG,
                },
            },
        });
    }
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

pub fn send_unicode_text(text: &str) {
    if text.is_empty() {
        return;
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut inputs = Vec::with_capacity(units.len() * 2);
    for unit in units {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: 0,
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE,
                    time: 0,
                    dwExtraInfo: INJECTED_TAG,
                },
            },
        });
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: 0,
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: INJECTED_TAG,
                },
            },
        });
    }
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

pub fn replace_text(backspaces: usize, new_text: &str) {
    let units: Vec<u16> = new_text.encode_utf16().collect();
    if backspaces == 0 && units.is_empty() {
        return;
    }
    let mut inputs = Vec::with_capacity((backspaces + units.len()) * 2);
    for _ in 0..backspaces {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_BACK,
                    wScan: 0x0E,
                    dwFlags: 0,
                    time: 0,
                    dwExtraInfo: INJECTED_TAG,
                },
            },
        });
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_BACK,
                    wScan: 0x0E,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: INJECTED_TAG,
                },
            },
        });
    }
    for unit in units {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: 0,
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE,
                    time: 0,
                    dwExtraInfo: INJECTED_TAG,
                },
            },
        });
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: 0,
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: INJECTED_TAG,
                },
            },
        });
    }
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

pub fn get_caret_screen_pos() -> (i32, i32) {
    unsafe {
        let fg = GetForegroundWindow();
        if !fg.is_null() {
            let tid = GetWindowThreadProcessId(fg, std::ptr::null_mut());
            let mut gui: GUITHREADINFO = std::mem::zeroed();
            gui.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
            if GetGUIThreadInfo(tid, &mut gui) != 0 && !gui.hwndCaret.is_null() {
                let mut pt = POINT {
                    x: gui.rcCaret.left,
                    y: gui.rcCaret.bottom,
                };
                if ClientToScreen(gui.hwndCaret, &mut pt) != 0 && (pt.x != 0 || pt.y != 0) {
                    return (pt.x, pt.y + 6);
                }
            }
        }
    }
    if let Some((ux, uy)) = crate::focus_detect::get_uia_caret_pos() {
        return (ux, uy);
    }
    unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut pt) != 0 {
            return (pt.x, pt.y + 24);
        }
    }
    (400, 400)
}

fn create_badge_icon(mode: Mode) -> HICON {
    let (bg, border, fg, text, font_name, font_px) = match mode {
        Mode::EN => (argb(255, 2, 132, 199), argb(255, 56, 189, 248), argb(255, 255, 255, 255), "EN", "Segoe UI", 28.0),
        Mode::VI => (argb(255, 13, 148, 136), argb(255, 45, 212, 191), argb(255, 255, 255, 255), "VI", "Segoe UI", 28.0),
        Mode::TC => (argb(255, 30, 58, 138), argb(255, 96, 165, 250), argb(255, 255, 255, 255), "繁", "Microsoft JhengHei", 34.0),
    };

    unsafe {
        let size = 64i32;
        let screen_dc = GetDC(std::ptr::null_mut());
        let mem_dc = CreateCompatibleDC(screen_dc);

        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = size;
        bmi.bmiHeader.biHeight = -size;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;

        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let hbm_color = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        let hbm_mask = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut std::ptr::null_mut(), std::ptr::null_mut(), 0);

        let old_bm = SelectObject(mem_dc, hbm_color as _);

        if let Some(gp) = GpCanvas::from_hdc(mem_dc) {
            gp.fill_round_rect(2.0, 2.0, 60.0, 60.0, 14.0, bg);
            gp.stroke_round_rect(2.0, 2.0, 60.0, 60.0, 14.0, border, 3.0);
            gp.draw_centered_text(text, font_name, font_px, 64.0, 64.0, fg);
        }

        SelectObject(mem_dc, old_bm);

        let ii = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let icon = CreateIconIndirect(&ii);

        DeleteObject(hbm_color as _);
        DeleteObject(hbm_mask as _);
        DeleteDC(mem_dc);
        ReleaseDC(std::ptr::null_mut(), screen_dc);
        icon
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HitZone {
    None,
    ModeEN,
    ModeVI,
    ModeTC,
    HkCtrlShift,
    HkAltZ,
    HkCtrlSpace,
    TogglePill,
    ToggleAuto,
    BtnHide,
    BtnExit,
}

fn s_rect(l: i32, t: i32, r: i32, b: i32, s: f32) -> RECT {
    RECT {
        left: (l as f32 * s).round() as i32,
        top: (t as f32 * s).round() as i32,
        right: (r as f32 * s).round() as i32,
        bottom: (b as f32 * s).round() as i32,
    }
}

fn rect_contains(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

fn hit_test_settings(x: i32, y: i32, s: f32) -> HitZone {
    if rect_contains(s_rect(20, 82, 420, 132, s), x, y) { return HitZone::ModeEN; }
    if rect_contains(s_rect(20, 140, 420, 190, s), x, y) { return HitZone::ModeVI; }
    if rect_contains(s_rect(20, 198, 420, 248, s), x, y) { return HitZone::ModeTC; }
    if rect_contains(s_rect(20, 284, 148, 318, s), x, y) { return HitZone::HkCtrlShift; }
    if rect_contains(s_rect(156, 284, 284, 318, s), x, y) { return HitZone::HkAltZ; }
    if rect_contains(s_rect(292, 284, 420, 318, s), x, y) { return HitZone::HkCtrlSpace; }
    if rect_contains(s_rect(20, 334, 420, 366, s), x, y) { return HitZone::TogglePill; }
    if rect_contains(s_rect(20, 370, 420, 402, s), x, y) { return HitZone::ToggleAuto; }
    if rect_contains(s_rect(150, 418, 318, 454, s), x, y) { return HitZone::BtnHide; }
    if rect_contains(s_rect(328, 418, 420, 454, s), x, y) { return HitZone::BtnExit; }
    HitZone::None
}

struct UiState {
    scale: f32,
    hwnd_tray: HWND,
    hwnd_pill: HWND,
    hwnd_cand: HWND,
    hwnd_settings: HWND,
    font_title: HFONT,
    font_ui: HFONT,
    font_ui_bold: HFONT,
    font_small: HFONT,
    font_cjk: HFONT,
    font_cjk_bold: HFONT,
    font_mono: HFONT,
    tray_icon: HICON,
    config: TriKeyConfig,
    hover: HitZone,
    pill_text: String,
    cand_pinyin: String,
    cand_items: Vec<String>,
    cand_item_bounds: Vec<(i32, i32)>,
    cand_page: usize,
    cand_total_pages: usize,
}

thread_local! {
    static UI: RefCell<Option<UiState>> = const { RefCell::new(None) };
    static MODE_CB: RefCell<Option<Box<dyn FnMut(Mode)>>> = const { RefCell::new(None) };
    static HOTKEY_CB: RefCell<Option<Box<dyn FnMut(Hotkey)>>> = const { RefCell::new(None) };
    static CAND_SELECT_CB: RefCell<Option<Box<dyn FnMut(usize)>>> = const { RefCell::new(None) };
}

pub fn set_cand_select_callback(cb: Box<dyn FnMut(usize)>) {
    CAND_SELECT_CB.with(|c| *c.borrow_mut() = Some(cb));
}

pub fn is_point_in_candidate_window(x: i32, y: i32) -> bool {
    UI.with(|cell| {
        if let Some(st) = cell.borrow().as_ref() {
            unsafe {
                if IsWindowVisible(st.hwnd_cand) == 0 {
                    return false;
                }
                let mut rc: RECT = std::mem::zeroed();
                if GetWindowRect(st.hwnd_cand, &mut rc) != 0 {
                    return x >= rc.left && x <= rc.right && y >= rc.top && y <= rc.bottom;
                }
            }
        }
        false
    })
}

fn make_font(px: i32, weight: i32, name: &str, scale: f32) -> HFONT {
    let h = -((px as f32 * scale).round() as i32);
    unsafe {
        CreateFontW(
            h, 0, 0, 0, weight, 0, 0, 0, 0, 0, 0,
            CLEARTYPE_QUALITY as u32,
            0,
            to_wide(name).as_ptr(),
        )
    }
}

pub fn init_ui(
    config: TriKeyConfig,
    on_mode_change: Box<dyn FnMut(Mode)>,
    on_hotkey_change: Box<dyn FnMut(Hotkey)>,
) {
    let s = get_system_dpi();
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());

        let font_title = make_font(21, 700, "Segoe UI", s);
        let font_ui = make_font(14, 400, "Segoe UI", s);
        let font_ui_bold = make_font(14, 700, "Segoe UI", s);
        let font_small = make_font(12, 400, "Segoe UI", s);
        let font_cjk = make_font(19, 400, "Microsoft JhengHei", s);
        let font_cjk_bold = make_font(19, 700, "Microsoft JhengHei", s);
        let font_mono = make_font(13, 700, "Consolas", s);

        let cls_tray = to_wide("TriKeyTrayCls");
        let cls_pill = to_wide("TriKeyPillCls");
        let cls_cand = to_wide("TriKeyCandCls");
        let cls_set = to_wide("TriKeySettingsCls");

        let wc_tray = WNDCLASSW {
            lpfnWndProc: Some(tray_wnd_proc),
            hInstance: hinst,
            lpszClassName: cls_tray.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc_tray);

        let wc_pill = WNDCLASSW {
            lpfnWndProc: Some(pill_wnd_proc),
            hInstance: hinst,
            lpszClassName: cls_pill.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc_pill);

        let wc_cand = WNDCLASSW {
            lpfnWndProc: Some(cand_wnd_proc),
            hInstance: hinst,
            lpszClassName: cls_cand.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc_cand);

        let wc_set = WNDCLASSW {
            lpfnWndProc: Some(settings_wnd_proc),
            hInstance: hinst,
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            lpszClassName: cls_set.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc_set);

        let hwnd_tray = CreateWindowExW(
            0, cls_tray.as_ptr(), to_wide("Harry Key").as_ptr(), WS_OVERLAPPED,
            0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), hinst, std::ptr::null(),
        );

        let hwnd_pill = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            cls_pill.as_ptr(), to_wide("").as_ptr(), WS_POPUP,
            0, 0, (140.0 * s) as i32, (28.0 * s) as i32,
            std::ptr::null_mut(), std::ptr::null_mut(), hinst, std::ptr::null(),
        );
        enable_win11_dark_frame(hwnd_pill, true);

        let hwnd_cand = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            cls_cand.as_ptr(), to_wide("").as_ptr(), WS_POPUP,
            0, 0, (360.0 * s) as i32, (78.0 * s) as i32,
            std::ptr::null_mut(), std::ptr::null_mut(), hinst, std::ptr::null(),
        );
        enable_win11_dark_frame(hwnd_cand, true);

        let hwnd_settings = CreateWindowExW(
            0,
            cls_set.as_ptr(),
            to_wide("HARRY KEY").as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            (456.0 * s).round() as i32,
            (512.0 * s).round() as i32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        enable_win11_dark_frame(hwnd_settings, true);

        let icon = create_badge_icon(config.mode);
        SendMessageW(hwnd_settings, WM_SETICON, ICON_BIG as usize, icon as isize);
        SendMessageW(hwnd_settings, WM_SETICON, ICON_SMALL as usize, icon as isize);

        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd_tray;
        nid.uID = 1;
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = icon;
        let tip = to_wide("Harry Key — EN / VI / 繁體中文");
        let n = tip.len().min(nid.szTip.len());
        nid.szTip[..n].copy_from_slice(&tip[..n]);
        Shell_NotifyIconW(NIM_ADD, &nid);

        MODE_CB.with(|c| *c.borrow_mut() = Some(on_mode_change));
        HOTKEY_CB.with(|c| *c.borrow_mut() = Some(on_hotkey_change));

        UI.with(|cell| {
            *cell.borrow_mut() = Some(UiState {
                scale: s,
                hwnd_tray,
                hwnd_pill,
                hwnd_cand,
                hwnd_settings,
                font_title,
                font_ui,
                font_ui_bold,
                font_small,
                font_cjk,
                font_cjk_bold,
                font_mono,
                tray_icon: icon,
                config,
                hover: HitZone::None,
                pill_text: String::new(),
                cand_pinyin: String::new(),
                cand_items: Vec::new(),
                cand_item_bounds: Vec::new(),
                cand_page: 0,
                cand_total_pages: 0,
            });
        });
    }
}

pub fn show_settings_window() {
    UI.with(|cell| {
        if let Some(st) = cell.borrow().as_ref() {
            unsafe {
                ShowWindow(st.hwnd_settings, SW_SHOW);
                SetForegroundWindow(st.hwnd_settings);
                InvalidateRect(st.hwnd_settings, std::ptr::null(), 0);
            }
        }
    });
}

pub fn cleanup_ui() {
    UI.with(|cell| {
        if let Some(st) = cell.borrow_mut().take() {
            unsafe {
                let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
                nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                nid.hWnd = st.hwnd_tray;
                nid.uID = 1;
                Shell_NotifyIconW(NIM_DELETE, &nid);
                if !st.tray_icon.is_null() {
                    DestroyIcon(st.tray_icon);
                }
            }
        }
    });
}

pub fn apply_mode_ui(mode: Mode, show_pill: bool) {
    UI.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(st) = guard.as_mut() else { return };
        st.config.mode = mode;
        let s = st.scale;

        unsafe {
            let new_icon = create_badge_icon(mode);
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = st.hwnd_tray;
            nid.uID = 1;
            nid.uFlags = NIF_ICON | NIF_TIP;
            nid.hIcon = new_icon;
            let tip = to_wide(&format!("Harry Key — {}", mode.label()));
            let n = tip.len().min(nid.szTip.len());
            nid.szTip[..n].copy_from_slice(&tip[..n]);
            Shell_NotifyIconW(NIM_MODIFY, &nid);
            if !st.tray_icon.is_null() {
                DestroyIcon(st.tray_icon);
            }
            st.tray_icon = new_icon;
            SendMessageW(st.hwnd_settings, WM_SETICON, ICON_BIG as usize, new_icon as isize);
            SendMessageW(st.hwnd_settings, WM_SETICON, ICON_SMALL as usize, new_icon as isize);

            InvalidateRect(st.hwnd_settings, std::ptr::null(), 0);

            if mode != Mode::TC {
                ShowWindow(st.hwnd_cand, SW_HIDE);
            }

            if show_pill && st.config.show_pill {
                st.pill_text = match mode {
                    Mode::EN => "EN • English".to_string(),
                    Mode::VI => "VI • Telex".to_string(),
                    Mode::TC => "繁 • Pinyin".to_string(),
                };
                let mut wa: RECT = std::mem::zeroed();
                SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut _ as *mut _, 0);
                let w = (132.0 * s).round() as i32;
                let h = (28.0 * s).round() as i32;
                let x = wa.right - w - (14.0 * s).round() as i32;
                let y = wa.bottom - h - (14.0 * s).round() as i32;
                SetWindowPos(st.hwnd_pill, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                InvalidateRect(st.hwnd_pill, std::ptr::null(), 0);
                SetTimer(st.hwnd_pill, TIMER_PILL, 750, None);
            }
        }
    });
}

pub fn update_candidate_ui(
    pinyin: &str,
    items: &[String],
    page: usize,
    total_pages: usize,
    x: i32,
    y: i32,
) {
    UI.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(st) = guard.as_mut() else { return };
        if pinyin.is_empty() {
            unsafe { ShowWindow(st.hwnd_cand, SW_HIDE) };
            return;
        }
        st.cand_pinyin = pinyin.to_string();
        st.cand_items = items.to_vec();
        st.cand_page = page;
        st.cand_total_pages = total_pages;

        let s = st.scale;
        let pad_x = (12.0 * s).round() as i32;
        let inner_pad = (8.0 * s).round() as i32;
        let gap = (4.0 * s).round() as i32;
        let item_gap = (6.0 * s).round() as i32;
        let h = (78.0 * s).round() as i32;

        // Measure exact pixel widths so candidates are NEVER truncated!
        let mut bounds: Vec<(i32, i32)> = Vec::with_capacity(items.len());
        let measured_w = unsafe {
            let hdc = GetDC(st.hwnd_cand);
            let mut cur_x = pad_x;
            for (i, word) in items.iter().enumerate() {
                let num_txt = format!("{}.", i + 1);
                let num_w = measure_text_width(hdc, st.font_small, &num_txt);
                let word_font = if i == 0 { st.font_cjk_bold } else { st.font_cjk };
                let word_w = measure_text_width(hdc, word_font, word);
                let item_w = inner_pad + num_w + gap + word_w + inner_pad;
                bounds.push((cur_x, cur_x + item_w));
                cur_x += item_w + item_gap;
            }
            let row_w = if items.is_empty() {
                (220.0 * s).round() as i32
            } else {
                cur_x - item_gap + pad_x
            };
            let header_w = measure_text_width(hdc, st.font_mono, &format!("{}|", pinyin))
                + pad_x * 2
                + (76.0 * s).round() as i32;
            ReleaseDC(st.hwnd_cand, hdc);
            row_w.max(header_w)
        };
        st.cand_item_bounds = bounds;
        let w = measured_w.clamp((220.0 * s).round() as i32, (980.0 * s).round() as i32);

        unsafe {
            let mut wa: RECT = std::mem::zeroed();
            let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if !hmon.is_null() && GetMonitorInfoW(hmon, &mut mi) != 0 {
                wa = mi.rcWork;
            } else {
                SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut _ as *mut _, 0);
            }
            let pad = (8.0 * s).round() as i32;
            let px = x.clamp(wa.left + pad, (wa.right - w - pad).max(wa.left + pad));
            let py = if y + h > wa.bottom - pad {
                (y - h - (32.0 * s).round() as i32).max(wa.top + pad)
            } else {
                y.max(wa.top + pad)
            };

            SetWindowPos(st.hwnd_cand, HWND_TOPMOST, px, py, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            ShowWindow(st.hwnd_cand, SW_SHOWNOACTIVATE);
            InvalidateRect(st.hwnd_cand, std::ptr::null(), 0);
        }
    });
}

pub fn hide_candidate_ui() {
    UI.with(|cell| {
        if let Some(st) = cell.borrow().as_ref() {
            unsafe { ShowWindow(st.hwnd_cand, SW_HIDE) };
        }
    });
}

fn trigger_mode_change(mode: Mode) {
    MODE_CB.with(|cell| {
        if let Some(cb) = cell.borrow_mut().as_mut() {
            cb(mode);
        }
    });
}

fn trigger_hotkey_change(hk: Hotkey) {
    UI.with(|cell| {
        if let Some(st) = cell.borrow_mut().as_mut() {
            st.config.hotkey = hk;
            st.config.save();
            unsafe { InvalidateRect(st.hwnd_settings, std::ptr::null(), 0) };
        }
    });
    HOTKEY_CB.with(|cell| {
        if let Some(cb) = cell.borrow_mut().as_mut() {
            cb(hk);
        }
    });
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_TRAY {
        let ev = lparam as u32;
        if ev == WM_LBUTTONUP {
            let next_mode = UI.with(|cell| cell.borrow().as_ref().map(|s| s.config.mode.next()));
            if let Some(m) = next_mode {
                trigger_mode_change(m);
            }
            return 0;
        }
        if ev == WM_RBUTTONUP {
            let cur_mode = UI.with(|cell| cell.borrow().as_ref().map(|s| s.config.mode));
            if let Some(mode) = cur_mode {
                let menu = CreatePopupMenu();
                let flag = |m: Mode| MF_STRING | if mode == m { MF_CHECKED } else { MF_UNCHECKED };
                AppendMenuW(menu, flag(Mode::EN), IDM_MODE_EN, to_wide("English (EN)").as_ptr());
                AppendMenuW(menu, flag(Mode::VI), IDM_MODE_VI, to_wide("Tiếng Việt (Telex)").as_ptr());
                AppendMenuW(menu, flag(Mode::TC), IDM_MODE_TC, to_wide("繁體中文 (Pinyin)").as_ptr());
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                AppendMenuW(menu, MF_STRING, IDM_SETTINGS, to_wide("Mở Bảng Điều Khiển (Settings)").as_ptr());
                AppendMenuW(menu, MF_STRING, IDM_EXIT, to_wide("Thoát (Exit)").as_ptr());

                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                SetForegroundWindow(hwnd);
                TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, std::ptr::null());
                DestroyMenu(menu);
            }
            return 0;
        }
    } else if msg == WM_COMMAND {
        let id = (wparam & 0xFFFF) as usize;
        match id {
            IDM_MODE_EN => trigger_mode_change(Mode::EN),
            IDM_MODE_VI => trigger_mode_change(Mode::VI),
            IDM_MODE_TC => trigger_mode_change(Mode::TC),
            IDM_SETTINGS => show_settings_window(),
            IDM_EXIT => PostQuitMessage(0),
            _ => {}
        }
        return 0;
    } else if msg == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn draw_text_rect(
    hdc: *mut std::ffi::c_void,
    font: HFONT,
    color: COLORREF,
    text: &str,
    mut rc: RECT,
    flags: u32,
) {
    let old_f = SelectObject(hdc, font as _);
    SetBkMode(hdc, TRANSPARENT as i32);
    SetTextColor(hdc, color);
    let mut w = to_wide(text);
    DrawTextW(hdc, w.as_mut_ptr(), -1, &mut rc, flags);
    SelectObject(hdc, old_f);
}

unsafe fn measure_text_width(hdc: *mut std::ffi::c_void, font: HFONT, text: &str) -> i32 {
    let old_f = SelectObject(hdc, font as _);
    let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut w = to_wide(text);
    DrawTextW(hdc, w.as_mut_ptr(), -1, &mut rc, DT_CALCRECT | DT_SINGLELINE);
    SelectObject(hdc, old_f);
    rc.right - rc.left
}

unsafe extern "system" fn pill_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER if wparam == TIMER_PILL => {
            KillTimer(hwnd, TIMER_PILL);
            ShowWindow(hwnd, SW_HIDE);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);

            let mem = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, rc.right, rc.bottom);
            let old_bmp = SelectObject(mem, bmp as _);

            let bg_br = CreateSolidBrush(rgb(15, 20, 30));
            FillRect(mem, &rc, bg_br);
            DeleteObject(bg_br as _);

            UI.with(|cell| {
                if let Some(st) = cell.borrow().as_ref() {
                    let s = st.scale;
                    if let Some(gp) = GpCanvas::from_hdc(mem) {
                        gp.fill_round_rect(1.0, 1.0, rc.right as f32 - 2.0, rc.bottom as f32 - 2.0, 8.0 * s, argb(255, 20, 26, 36));
                        gp.stroke_round_rect(1.0, 1.0, rc.right as f32 - 2.0, rc.bottom as f32 - 2.0, 8.0 * s, argb(255, 56, 189, 248), 1.2 * s);
                    }
                    draw_text_rect(
                        mem,
                        st.font_small,
                        rgb(56, 189, 248),
                        &st.pill_text,
                        rc,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );
                }
            });

            BitBlt(hdc, 0, 0, rc.right, rc.bottom, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old_bmp);
            DeleteObject(bmp as _);
            DeleteDC(mem);
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn cand_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_MOUSEMOVE {
        let mx = (lparam & 0xFFFF) as i16 as i32;
        let my = ((lparam >> 16) & 0xFFFF) as i16 as i32;
        let over_item = UI.with(|cell| {
            if let Some(st) = cell.borrow().as_ref() {
                let header_h = (30.0 * st.scale).round() as i32;
                if my >= header_h {
                    return st.cand_item_bounds.iter().any(|&(l, r)| mx >= l && mx <= r);
                }
            }
            false
        });
        SetCursor(LoadCursorW(std::ptr::null_mut(), if over_item { IDC_HAND } else { IDC_ARROW }));
        return 0;
    }
    if msg == WM_LBUTTONDOWN {
        let mx = (lparam & 0xFFFF) as i16 as i32;
        let my = ((lparam >> 16) & 0xFFFF) as i16 as i32;
        let clicked_idx = UI.with(|cell| {
            if let Some(st) = cell.borrow().as_ref() {
                let header_h = (30.0 * st.scale).round() as i32;
                if my >= header_h {
                    for (i, &(l, r)) in st.cand_item_bounds.iter().enumerate() {
                        if mx >= l && mx <= r {
                            return Some(i);
                        }
                    }
                }
            }
            None
        });
        if let Some(idx) = clicked_idx {
            CAND_SELECT_CB.with(|cell| {
                if let Some(cb) = cell.borrow_mut().as_mut() {
                    cb(idx);
                }
            });
        }
        return 0;
    }
    if msg == WM_PAINT {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);

        let mem = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, rc.right, rc.bottom);
        let old_bmp = SelectObject(mem, bmp as _);

        let bg_br = CreateSolidBrush(rgb(15, 20, 30));
        FillRect(mem, &rc, bg_br);
        DeleteObject(bg_br as _);

        UI.with(|cell| {
            if let Some(st) = cell.borrow().as_ref() {
                let s = st.scale;
                let pad_x = (12.0 * s).round() as i32;
                let header_h = (30.0 * s).round() as i32;

                if let Some(gp) = GpCanvas::from_hdc(mem) {
                    gp.fill_round_rect(1.0, 1.0, rc.right as f32 - 2.0, rc.bottom as f32 - 2.0, 10.0 * s, argb(255, 20, 26, 36));
                    gp.stroke_round_rect(1.0, 1.0, rc.right as f32 - 2.0, rc.bottom as f32 - 2.0, 10.0 * s, argb(255, 56, 189, 248), 1.3 * s);
                    gp.draw_line(
                        pad_x as f32,
                        header_h as f32,
                        (rc.right - pad_x) as f32,
                        header_h as f32,
                        argb(255, 30, 41, 59),
                        1.0 * s,
                    );
                }

                // Header: Pinyin + Page indicator
                draw_text_rect(
                    mem,
                    st.font_mono,
                    rgb(56, 189, 248),
                    &format!("{}|", st.cand_pinyin),
                    RECT { left: pad_x, top: (3.0 * s) as i32, right: rc.right - (60.0 * s) as i32, bottom: header_h },
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );
                if st.cand_total_pages > 1 {
                    draw_text_rect(
                        mem,
                        st.font_small,
                        rgb(148, 163, 184),
                        &format!("{}/{}", st.cand_page + 1, st.cand_total_pages),
                        RECT { left: rc.right - (64.0 * s) as i32, top: (3.0 * s) as i32, right: rc.right - pad_x, bottom: header_h },
                        DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
                    );
                }

                // Candidates row with Sky Blue pill highlight on #1
                let row_top = header_h + (5.0 * s).round() as i32;
                let row_bot = rc.bottom - (6.0 * s).round() as i32;

                if st.cand_items.is_empty() {
                    draw_text_rect(
                        mem,
                        st.font_small,
                        rgb(148, 163, 184),
                        "Enter để giữ chữ Latinh",
                        RECT { left: pad_x, top: row_top, right: rc.right - pad_x, bottom: row_bot },
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                    );
                } else {
                    let mut cur_x = pad_x;
                    for (i, word) in st.cand_items.iter().enumerate() {
                        let num_txt = format!("{}.", i + 1);
                        let num_w = measure_text_width(mem, st.font_small, &num_txt);
                        let word_font = if i == 0 { st.font_cjk_bold } else { st.font_cjk };
                        let word_w = measure_text_width(mem, word_font, word);
                        let inner_pad = (8.0 * s).round() as i32;
                        let gap = (4.0 * s).round() as i32;
                        let item_w = inner_pad + num_w + gap + word_w + inner_pad;

                        if i == 0 {
                            if let Some(gp) = GpCanvas::from_hdc(mem) {
                                gp.fill_round_rect(
                                    cur_x as f32,
                                    row_top as f32,
                                    item_w as f32,
                                    (row_bot - row_top) as f32,
                                    6.0 * s,
                                    argb(255, 19, 34, 54),
                                );
                                gp.stroke_round_rect(
                                    cur_x as f32,
                                    row_top as f32,
                                    item_w as f32,
                                    (row_bot - row_top) as f32,
                                    6.0 * s,
                                    argb(255, 56, 189, 248),
                                    1.0 * s,
                                );
                            }
                        }

                        draw_text_rect(
                            mem,
                            st.font_small,
                            if i == 0 { rgb(56, 189, 248) } else { rgb(148, 163, 184) },
                            &num_txt,
                            RECT { left: cur_x + inner_pad, top: row_top, right: cur_x + inner_pad + num_w, bottom: row_bot },
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                        );
                        draw_text_rect(
                            mem,
                            word_font,
                            if i == 0 { rgb(255, 255, 255) } else { rgb(226, 232, 240) },
                            word,
                            RECT { left: cur_x + inner_pad + num_w + gap, top: row_top, right: cur_x + item_w - inner_pad, bottom: row_bot },
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                        );

                        cur_x += item_w + (6.0 * s).round() as i32;
                    }
                }
            }
        });

        BitBlt(hdc, 0, 0, rc.right, rc.bottom, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old_bmp);
        DeleteObject(bmp as _);
        DeleteDC(mem);
        EndPaint(hwnd, &ps);
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLOSE => {
            ShowWindow(hwnd, SW_HIDE);
            0
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let s = UI.with(|c| c.borrow().as_ref().map(|st| st.scale).unwrap_or(1.0));
            let zone = hit_test_settings(x, y, s);
            let cursor = LoadCursorW(
                std::ptr::null_mut(),
                if zone != HitZone::None { IDC_HAND } else { IDC_ARROW },
            );
            SetCursor(cursor);

            let changed = UI.with(|cell| {
                let mut guard = cell.borrow_mut();
                if let Some(st) = guard.as_mut() {
                    if st.hover != zone {
                        st.hover = zone;
                        return true;
                    }
                }
                false
            });
            if changed {
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let s = UI.with(|c| c.borrow().as_ref().map(|st| st.scale).unwrap_or(1.0));
            match hit_test_settings(x, y, s) {
                HitZone::ModeEN => trigger_mode_change(Mode::EN),
                HitZone::ModeVI => trigger_mode_change(Mode::VI),
                HitZone::ModeTC => trigger_mode_change(Mode::TC),
                HitZone::HkCtrlShift => trigger_mode_change(Mode::EN),
                HitZone::HkAltZ => trigger_mode_change(Mode::VI),
                HitZone::HkCtrlSpace => trigger_mode_change(Mode::TC),
                HitZone::TogglePill => {
                    UI.with(|cell| {
                        if let Some(st) = cell.borrow_mut().as_mut() {
                            st.config.show_pill = !st.config.show_pill;
                            st.config.save();
                        }
                    });
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                HitZone::ToggleAuto => {
                    UI.with(|cell| {
                        if let Some(st) = cell.borrow_mut().as_mut() {
                            st.config.autostart = !st.config.autostart;
                            st.config.save();
                            set_windows_autostart(st.config.autostart);
                        }
                    });
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                HitZone::BtnHide => {
                    ShowWindow(hwnd, SW_HIDE);
                }
                HitZone::BtnExit => {
                    PostQuitMessage(0);
                }
                HitZone::None => {}
            }
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);

            let mem = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, rc.right, rc.bottom);
            let old_bmp = SelectObject(mem, bmp as _);

            // Background: Midnight Slate #0f141e
            let bg_br = CreateSolidBrush(rgb(15, 20, 30));
            FillRect(mem, &rc, bg_br);
            DeleteObject(bg_br as _);

            UI.with(|cell| {
                if let Some(st) = cell.borrow().as_ref() {
                    let s = st.scale;

                    // Header
                    draw_text_rect(
                        mem,
                        st.font_title,
                        rgb(56, 189, 248),
                        "Harry Key",
                        s_rect(22, 16, 340, 44, s),
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                    );
                    draw_text_rect(
                        mem,
                        st.font_small,
                        rgb(148, 163, 184),
                        "Bộ gõ 3 Ngôn Ngữ  •  EN / VI / 繁體中文",
                        s_rect(22, 44, 420, 64, s),
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                    );

                    // 3 Mode Cards (HAU Assistant Ultra Palette: #141a24 / #132236 / #192231 / #38bdf8)
                    let modes = [
                        (Mode::EN, (20, 82, 420, 132), HitZone::ModeEN, "EN", argb(255, 19, 34, 54), rgb(56, 189, 248), "English", "Gõ tiếng Anh chuẩn"),
                        (Mode::VI, (20, 140, 420, 190), HitZone::ModeVI, "VI", argb(255, 15, 41, 46), rgb(45, 212, 191), "Tiếng Việt", "Kiểu gõ Telex (aa, aw, dd, s/f/r/x/j)"),
                        (Mode::TC, (20, 198, 420, 248), HitZone::ModeTC, "繁", argb(255, 15, 20, 30), rgb(248, 250, 252), "繁體中文", "Pinyin câu dài & viết tắt (nh → 你好)"),
                    ];

                    if let Some(gp) = GpCanvas::from_hdc(mem) {
                        for (m, (l, t, r, b), hz, _badge, badge_bg, _fg, _title, _sub) in modes {
                            let active = st.config.mode == m;
                            let hovered = st.hover == hz;
                            let card_bg = if active {
                                argb(255, 19, 34, 54)
                            } else if hovered {
                                argb(255, 25, 34, 49)
                            } else {
                                argb(255, 20, 26, 36)
                            };
                            let border = if active { argb(255, 56, 189, 248) } else { argb(255, 30, 41, 59) };
                            let bw = if active { 1.4 * s } else { 1.0 * s };
                            gp.fill_round_rect(l as f32 * s, t as f32 * s, (r - l) as f32 * s, (b - t) as f32 * s, 10.0 * s, card_bg);
                            gp.stroke_round_rect(l as f32 * s, t as f32 * s, (r - l) as f32 * s, (b - t) as f32 * s, 10.0 * s, border, bw);

                            gp.fill_round_rect((l + 10) as f32 * s, (t + 9) as f32 * s, 34.0 * s, 32.0 * s, 8.0 * s, badge_bg);
                            let b_border = if active { argb(255, 56, 189, 248) } else { argb(255, 51, 65, 85) };
                            gp.stroke_round_rect((l + 10) as f32 * s, (t + 9) as f32 * s, 34.0 * s, 32.0 * s, 8.0 * s, b_border, 1.0 * s);
                        }

                        // Direct shortcut pills (Alt+E, Alt+V, Alt+T)
                        let hks = [
                            (Mode::EN, (20, 284, 148, 318), HitZone::HkCtrlShift),
                            (Mode::VI, (156, 284, 284, 318), HitZone::HkAltZ),
                            (Mode::TC, (292, 284, 420, 318), HitZone::HkCtrlSpace),
                        ];
                        for (m, (l, t, r, b), hz) in hks {
                            let active = st.config.mode == m;
                            let hovered = st.hover == hz;
                            let bg = if active {
                                argb(255, 19, 34, 54)
                            } else if hovered {
                                argb(255, 25, 34, 49)
                            } else {
                                argb(255, 20, 26, 36)
                            };
                            let border = if active { argb(255, 56, 189, 248) } else { argb(255, 30, 41, 59) };
                            gp.fill_round_rect(l as f32 * s, t as f32 * s, (r - l) as f32 * s, (b - t) as f32 * s, 8.0 * s, bg);
                            gp.stroke_round_rect(l as f32 * s, t as f32 * s, (r - l) as f32 * s, (b - t) as f32 * s, 8.0 * s, border, 1.2 * s);
                        }

                        // Toggle switches
                        for (top_y, on) in [(334, st.config.show_pill), (370, st.config.autostart)] {
                            let sx = 380.0 * s;
                            let sy = (top_y + 6) as f32 * s;
                            let sw_bg = if on { argb(255, 19, 34, 54) } else { argb(255, 25, 34, 49) };
                            let sw_border = if on { argb(255, 56, 189, 248) } else { argb(255, 51, 65, 85) };
                            gp.fill_round_rect(sx, sy, 40.0 * s, 20.0 * s, 10.0 * s, sw_bg);
                            gp.stroke_round_rect(sx, sy, 40.0 * s, 20.0 * s, 10.0 * s, sw_border, 1.0 * s);

                            let kx = if on { sx + 23.0 * s } else { sx + 3.0 * s };
                            let kcol = if on { argb(255, 56, 189, 248) } else { argb(255, 148, 163, 184) };
                            gp.fill_circle(kx, sy + 3.0 * s, 14.0 * s, kcol);
                        }

                        // Bottom buttons
                        let hide_bg = if st.hover == HitZone::BtnHide { argb(255, 25, 48, 76) } else { argb(255, 19, 34, 54) };
                        gp.fill_round_rect(150.0 * s, 418.0 * s, 168.0 * s, 36.0 * s, 8.0 * s, hide_bg);
                        gp.stroke_round_rect(150.0 * s, 418.0 * s, 168.0 * s, 36.0 * s, 8.0 * s, argb(255, 56, 189, 248), 1.2 * s);

                        let exit_bg = if st.hover == HitZone::BtnExit { argb(255, 36, 47, 66) } else { argb(255, 25, 34, 49) };
                        gp.fill_round_rect(328.0 * s, 418.0 * s, 92.0 * s, 36.0 * s, 8.0 * s, exit_bg);
                        gp.stroke_round_rect(328.0 * s, 418.0 * s, 92.0 * s, 36.0 * s, 8.0 * s, argb(255, 71, 85, 105), 1.0 * s);
                    }

                    // Draw mode texts on top
                    for (m, (l, t, r, b), _hz, badge, _bg, badge_fg, title, sub) in modes {
                        let active = st.config.mode == m;
                        draw_text_rect(
                            mem,
                            if m == Mode::TC { st.font_cjk_bold } else { st.font_ui_bold },
                            badge_fg,
                            badge,
                            s_rect(l + 10, t + 9, l + 44, b - 9, s),
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                        );
                        draw_text_rect(
                            mem,
                            st.font_ui_bold,
                            rgb(248, 250, 252),
                            title,
                            s_rect(l + 56, t + 7, r - 90, t + 27, s),
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                        );
                        draw_text_rect(
                            mem,
                            st.font_small,
                            rgb(148, 163, 184),
                            sub,
                            s_rect(l + 56, t + 25, r - 90, b - 6, s),
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                        );
                        if active {
                            draw_text_rect(
                                mem,
                                st.font_small,
                                rgb(56, 189, 248),
                                "● Đang bật",
                                s_rect(r - 88, t, r - 12, b, s),
                                DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
                            );
                        }
                    }

                    draw_text_rect(
                        mem,
                        st.font_small,
                        rgb(148, 163, 184),
                        "Phím tắt chuyển nhanh:",
                        s_rect(22, 260, 420, 280, s),
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                    );

                    for (m, (l, t, r, b), lbl) in [
                        (Mode::EN, (20, 284, 148, 318), "Alt + E  (EN)"),
                        (Mode::VI, (156, 284, 284, 318), "Alt + V  (VI)"),
                        (Mode::TC, (292, 284, 420, 318), "Alt + T  (繁)"),
                    ] {
                        let fg = if st.config.mode == m { rgb(56, 189, 248) } else { rgb(226, 232, 240) };
                        draw_text_rect(mem, st.font_small, fg, lbl, s_rect(l, t, r, b, s), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                    }

                    draw_text_rect(
                        mem,
                        st.font_ui,
                        rgb(226, 232, 240),
                        "Hiện thông báo nhỏ khi đổi ngôn ngữ",
                        s_rect(22, 334, 370, 366, s),
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                    );
                    draw_text_rect(
                        mem,
                        st.font_ui,
                        rgb(226, 232, 240),
                        "Khởi động cùng Windows",
                        s_rect(22, 370, 370, 402, s),
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                    );

                    draw_text_rect(
                        mem,
                        st.font_ui_bold,
                        rgb(56, 189, 248),
                        "Thu nhỏ (Hide)",
                        s_rect(150, 418, 318, 454, s),
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );
                    draw_text_rect(
                        mem,
                        st.font_ui_bold,
                        rgb(203, 213, 225),
                        "Thoát",
                        s_rect(328, 418, 420, 454, s),
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );
                }
            });

            BitBlt(hdc, 0, 0, rc.right, rc.bottom, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old_bmp);
            DeleteObject(bmp as _);
            DeleteDC(mem);
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
