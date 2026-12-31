#![windows_subsystem = "windows"]

mod config;
mod focus_detect;
mod gdi_plus;
mod pinyin_tc;
mod telex;
mod win32_ui;

use std::cell::RefCell;
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    VK_BACK, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU,
    VK_NEXT, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_PRIOR, VK_RCONTROL,
    VK_RETURN, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, FindWindowW, GetMessageW, SetForegroundWindow,
    SetWindowsHookExW, ShowWindow, TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
    MSG, MSLLHOOKSTRUCT, SW_SHOW, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP,
    WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use config::{Hotkey, Mode, TriKeyConfig};
use pinyin_tc::PinyinTCEngine;
use telex::TelexEngine;
use win32_ui::{
    apply_mode_ui, cleanup_ui, get_caret_screen_pos, hide_candidate_ui, init_ui, is_caps_lock_on,
    is_point_in_candidate_window, replace_text, send_unicode_text, set_cand_select_callback,
    show_settings_window, to_wide, update_candidate_ui, INJECTED_TAG,
};

struct EngineState {
    config: TriKeyConfig,
    telex: TelexEngine,
    shift_down: bool,
    ctrl_down: bool,
    alt_down: bool,
    win_down: bool,
    hook: HHOOK,
    mouse_hook: HHOOK,
}

static PINYIN_ENG: OnceLock<Mutex<PinyinTCEngine>> = OnceLock::new();

fn with_pinyin<R>(f: impl FnOnce(&mut PinyinTCEngine) -> R) -> R {
    let mtx = PINYIN_ENG.get_or_init(|| Mutex::new(PinyinTCEngine::new()));
    let mut guard = mtx.lock().unwrap();
    f(&mut guard)
}

thread_local! {
    static STATE: RefCell<Option<EngineState>> = const { RefCell::new(None) };
}

fn is_modifier_vk(vk: u16) -> bool {
    matches!(
        vk,
        VK_SHIFT
            | VK_LSHIFT
            | VK_RSHIFT
            | VK_CONTROL
            | VK_LCONTROL
            | VK_RCONTROL
            | VK_MENU
            | VK_LMENU
            | VK_RMENU
            | VK_LWIN
            | VK_RWIN
    )
}

fn set_mode(mode: Mode) {
    STATE.with(|cell| {
        if let Some(st) = cell.borrow_mut().as_mut() {
            st.config.mode = mode;
            st.config.save();
            st.telex.reset();
        }
    });
    if let Some(mtx) = PINYIN_ENG.get() {
        if let Ok(mut p) = mtx.lock() {
            p.reset();
        }
    }
    focus_detect::set_tc_mode_active(mode == Mode::TC);
    apply_mode_ui(mode, true);
}

fn emit_candidates() {
    let snapshot = with_pinyin(|p| {
        if !p.is_composing() {
            None
        } else {
            Some((
                p.display_buffer(),
                p.page_candidates().to_vec(),
                p.page,
                p.total_pages(),
            ))
        }
    });

    match snapshot {
        Some((buf, cands, page, total)) => {
            let (x, y) = get_caret_screen_pos();
            update_candidate_ui(&buf, &cands, page, total, x, y);
        }
        None => hide_candidate_ui(),
    }
}

fn handle_key(vk: u16, is_up: bool) -> bool {
    // Update deterministic modifier state directly from WH_KEYBOARD_LL events
    // (GetAsyncKeyState can lag by 1 event inside low-level hooks).
    let (shift, ctrl, alt, win) = STATE.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(st) = guard.as_mut() else {
            return (false, false, false, false);
        };
        match vk {
            VK_SHIFT | VK_LSHIFT | VK_RSHIFT => st.shift_down = !is_up,
            VK_CONTROL | VK_LCONTROL | VK_RCONTROL => st.ctrl_down = !is_up,
            VK_MENU | VK_LMENU | VK_RMENU => st.alt_down = !is_up,
            VK_LWIN | VK_RWIN => st.win_down = !is_up,
            _ => {}
        }
        (st.shift_down, st.ctrl_down, st.alt_down, st.win_down)
    });

    if is_up {
        return false;
    }

    // Direct jump shortcuts: Alt + E (EN), Alt + V (VI), Alt + T (TC)
    if alt && !ctrl && !shift {
        if vk == b'E' as u16 {
            set_mode(Mode::EN);
            return true;
        }
        if vk == b'V' as u16 {
            set_mode(Mode::VI);
            return true;
        }
        if vk == b'T' as u16 {
            set_mode(Mode::TC);
            return true;
        }
    }

    // Configured cycle hotkey (Ctrl+Shift, Alt+Z, Ctrl+Space)
    let (cfg_hotkey, cfg_mode) = STATE.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|s| (s.config.hotkey, s.config.mode))
            .unwrap_or((Hotkey::CtrlShift, Mode::EN))
    });
    match cfg_hotkey {
        Hotkey::CtrlShift => {
            let is_ctrl = matches!(vk, VK_CONTROL | VK_LCONTROL | VK_RCONTROL);
            let is_shift = matches!(vk, VK_SHIFT | VK_LSHIFT | VK_RSHIFT);
            if !alt && !win && ((is_ctrl && shift) || (is_shift && ctrl)) {
                set_mode(cfg_mode.next());
                return false;
            }
        }
        Hotkey::AltZ => {
            if alt && !ctrl && !shift && !win && vk == b'Z' as u16 {
                set_mode(cfg_mode.next());
                return true;
            }
        }
        Hotkey::CtrlSpace => {
            if ctrl && !alt && !shift && !win && vk == VK_SPACE {
                set_mode(cfg_mode.next());
                return true;
            }
        }
    }

    if is_modifier_vk(vk) {
        return false;
    }
    if ctrl || alt || win {
        STATE.with(|cell| {
            if let Some(st) = cell.borrow_mut().as_mut() {
                st.telex.reset();
            }
        });
        return false;
    }

    let mode = STATE.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|s| s.config.mode)
            .unwrap_or(Mode::EN)
    });

    match mode {
        Mode::EN => false,
        Mode::VI => handle_telex(vk, shift),
        Mode::TC => handle_pinyin(vk, shift),
    }
}

fn handle_telex(vk: u16, shift: bool) -> bool {
    if focus_detect::take_foreground_changed() {
        STATE.with(|cell| {
            if let Some(st) = cell.borrow_mut().as_mut() {
                st.telex.reset();
            }
        });
    }

    if vk == VK_BACK {
        STATE.with(|cell| {
            if let Some(st) = cell.borrow_mut().as_mut() {
                st.telex.backspace();
            }
        });
        return false;
    }

    if (b'A' as u16..=b'Z' as u16).contains(&vk) {
        let upper = shift ^ is_caps_lock_on();
        let ch = (vk as u8 as char).to_ascii_lowercase();
        let ch = if upper { ch.to_ascii_uppercase() } else { ch };
        let res = STATE.with(|cell| {
            cell.borrow_mut()
                .as_mut()
                .and_then(|st| st.telex.process_char(ch))
        });
        if let Some((bs, rep)) = res {
            replace_text(bs, &rep);
            return true;
        }
        return false;
    }

    STATE.with(|cell| {
        if let Some(st) = cell.borrow_mut().as_mut() {
            st.telex.reset();
        }
    });
    false
}

fn handle_pinyin(vk: u16, shift: bool) -> bool {
    let fg_changed = focus_detect::take_foreground_changed();
    let mut composing = with_pinyin(|p| p.is_composing());

    if fg_changed && composing {
        with_pinyin(|p| p.reset());
        hide_candidate_ui();
        composing = false;
    }

    if composing {
        if (b'A' as u16..=b'Z' as u16).contains(&vk) {
            let ch = (vk as u8 as char).to_ascii_lowercase();
            with_pinyin(|p| p.add_char(ch));
            emit_candidates();
            return true;
        }
        if vk == VK_BACK {
            with_pinyin(|p| p.backspace());
            emit_candidates();
            return true;
        }
        if vk == VK_SPACE {
            let chosen = with_pinyin(|p| p.select(0));
            if let Some(text) = chosen {
                send_unicode_text(&text);
                emit_candidates();
                return true;
            }
            // No candidates (e.g. gibberish Pinyin): commit raw buffer and pass Space through
            let raw = with_pinyin(|p| {
                let b = p.buffer.clone();
                p.reset();
                b
            });
            hide_candidate_ui();
            if !raw.is_empty() {
                send_unicode_text(&raw);
            }
            return false;
        }
        if (b'1' as u16..=b'5' as u16).contains(&vk) && !shift {
            let idx = (vk - b'1' as u16) as usize;
            let chosen = with_pinyin(|p| p.select(idx));
            if let Some(text) = chosen {
                send_unicode_text(&text);
                emit_candidates();
            }
            return true;
        }
        if vk == VK_RETURN {
            let raw = with_pinyin(|p| {
                let b = p.buffer.clone();
                p.reset();
                b
            });
            hide_candidate_ui();
            send_unicode_text(&raw);
            return true;
        }
        if vk == VK_ESCAPE {
            with_pinyin(|p| p.reset());
            hide_candidate_ui();
            return true;
        }
        if vk == VK_OEM_PLUS || vk == VK_NEXT || vk == VK_DOWN {
            let changed = with_pinyin(|p| p.next_page());
            if changed {
                emit_candidates();
            }
            return true;
        }
        if vk == VK_OEM_MINUS || vk == VK_PRIOR || vk == VK_UP {
            let changed = with_pinyin(|p| p.prev_page());
            if changed {
                emit_candidates();
            }
            return true;
        }

        // Other keys: commit top candidate and pass key through
        let chosen = with_pinyin(|p| p.select(0));
        hide_candidate_ui();
        if let Some(text) = chosen {
            send_unicode_text(&text);
        }
        return false;
    }

    // Not composing yet — only intercept when user is actually focused in a text input box
    if !focus_detect::is_text_input_focused() {
        return false;
    }

    if (b'A' as u16..=b'Z' as u16).contains(&vk) && !shift {
        let ch = (vk as u8 as char).to_ascii_lowercase();
        with_pinyin(|p| p.add_char(ch));
        emit_candidates();
        return true;
    }

    if !shift {
        if vk == VK_OEM_COMMA {
            send_unicode_text("，");
            return true;
        }
        if vk == VK_OEM_PERIOD {
            send_unicode_text("。");
            return true;
        }
    }

    false
}

unsafe extern "system" fn ll_mouse_proc(
    n_code: i32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    let mhook = STATE.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|s| s.mouse_hook)
            .unwrap_or(std::ptr::null_mut())
    });
    if n_code >= 0 {
        let msg = w_param as u32;
        if msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN {
            // If clicking directly on the Chinese candidate box, do NOT reset Pinyin
            // so `cand_wnd_proc` can select the clicked candidate cleanly!
            let in_cand = if l_param != 0 {
                let ms = &*(l_param as *const MSLLHOOKSTRUCT);
                is_point_in_candidate_window(ms.pt.x, ms.pt.y)
            } else {
                false
            };
            if !in_cand {
                STATE.with(|cell| {
                    if let Some(st) = cell.borrow_mut().as_mut() {
                        st.telex.reset();
                    }
                });
                let was_composing = with_pinyin(|p| {
                    let c = p.is_composing();
                    if c {
                        p.reset();
                    }
                    c
                });
                if was_composing {
                    hide_candidate_ui();
                }
                focus_detect::trigger_focus_refresh();
            }
        }
    }
    CallNextHookEx(mhook, n_code, w_param, l_param)
}

unsafe extern "system" fn ll_keyboard_proc(
    n_code: i32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    let hook = STATE.with(|cell| cell.borrow().as_ref().map(|s| s.hook).unwrap_or(std::ptr::null_mut()));
    if n_code >= 0 && l_param != 0 {
        let kb = &*(l_param as *const KBDLLHOOKSTRUCT);
        if kb.dwExtraInfo == INJECTED_TAG {
            return CallNextHookEx(hook, n_code, w_param, l_param);
        }
        let msg = w_param as u32;
        let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        if (is_down || is_up) && handle_key(kb.vkCode as u16, is_up) {
            return 1;
        }
    }
    CallNextHookEx(hook, n_code, w_param, l_param)
}

fn main() {
    // Enable Per-Monitor V2 DPI Awareness so fonts, icons, and borders are razor-sharp on 125%/150%/200% displays!
    unsafe {
        let user32 = windows_sys::Win32::System::LibraryLoader::LoadLibraryW(to_wide("user32.dll").as_ptr());
        if !user32.is_null() {
            if let Some(f) = windows_sys::Win32::System::LibraryLoader::GetProcAddress(
                user32,
                b"SetProcessDpiAwarenessContext\0".as_ptr(),
            ) {
                type DpiFn = unsafe extern "system" fn(isize) -> i32;
                let set_dpi: DpiFn = std::mem::transmute(f);
                let _ = set_dpi(-4); // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
            }
        }
    }
    let _gp_token = gdi_plus::init_gdiplus();

    // Single-instance check: if already running, bring Settings window to front and exit.
    unsafe {
        let cls = to_wide("TriKeySettingsCls");
        let existing = FindWindowW(cls.as_ptr(), std::ptr::null());
        if !existing.is_null() {
            ShowWindow(existing, SW_SHOW);
            SetForegroundWindow(existing);
            return;
        }
    }

    let config = TriKeyConfig::load();
    let initial_mode = config.mode;

    STATE.with(|cell| {
        *cell.borrow_mut() = Some(EngineState {
            config: config.clone(),
            telex: TelexEngine::new(),
            shift_down: false,
            ctrl_down: false,
            alt_down: false,
            win_down: false,
            hook: std::ptr::null_mut(),
            mouse_hook: std::ptr::null_mut(),
        });
    });

    init_ui(
        config,
        Box::new(|mode| set_mode(mode)),
        Box::new(|hk| {
            STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    st.config.hotkey = hk;
                    st.config.save();
                }
            });
        }),
    );
    apply_mode_ui(initial_mode, true);
    set_cand_select_callback(Box::new(|idx| {
        let chosen = with_pinyin(|p| p.select(idx));
        if let Some(text) = chosen {
            send_unicode_text(&text);
            emit_candidates();
        }
    }));
    show_settings_window();

    // Load the 40,000+ Traditional Chinese dictionary in background so startup is instant (<15ms)!
    std::thread::spawn(|| {
        let _ = PINYIN_ENG.get_or_init(|| Mutex::new(PinyinTCEngine::new()));
    });
    focus_detect::set_tc_mode_active(initial_mode == Mode::TC);
    focus_detect::start_focus_watcher();

    unsafe {
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_keyboard_proc), std::ptr::null_mut(), 0);
        let mouse_hook = SetWindowsHookExW(WH_MOUSE_LL, Some(ll_mouse_proc), std::ptr::null_mut(), 0);
        STATE.with(|cell| {
            if let Some(st) = cell.borrow_mut().as_mut() {
                st.hook = hook;
                st.mouse_hook = mouse_hook;
            }
        });

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if !hook.is_null() {
            UnhookWindowsHookEx(hook);
        }
        if !mouse_hook.is_null() {
            UnhookWindowsHookEx(mouse_hook);
        }
    }

    cleanup_ui();
}
