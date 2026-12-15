use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    EN,
    VI,
    TC,
}

impl Mode {
    pub fn next(self) -> Self {
        match self {
            Mode::EN => Mode::VI,
            Mode::VI => Mode::TC,
            Mode::TC => Mode::EN,
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Mode::EN => "EN",
            Mode::VI => "VI",
            Mode::TC => "繁",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::EN => "English (EN)",
            Mode::VI => "Tiếng Việt (Telex)",
            Mode::TC => "繁體中文 (Pinyin)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hotkey {
    CtrlShift,
    AltZ,
    CtrlSpace,
}

impl Hotkey {
    pub fn label(self) -> &'static str {
        match self {
            Hotkey::CtrlShift => "Ctrl + Shift",
            Hotkey::AltZ => "Alt + Z",
            Hotkey::CtrlSpace => "Ctrl + Space",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriKeyConfig {
    pub mode: Mode,
    pub hotkey: Hotkey,
    pub show_pill: bool,
    pub autostart: bool,
}

impl Default for TriKeyConfig {
    fn default() -> Self {
        Self {
            mode: Mode::VI,
            hotkey: Hotkey::CtrlShift,
            show_pill: true,
            autostart: false,
        }
    }
}

impl TriKeyConfig {
    pub fn config_path() -> PathBuf {
        let mut p = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
        p.set_file_name("trikey_config.json");
        p
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<TriKeyConfig>(&text) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn set_windows_autostart(enabled: bool) {
    let subkey = to_wide_null(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let value_name = to_wide_null("HAU Key");
    let mut hkey: HKEY = std::ptr::null_mut();

    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_SET_VALUE, &mut hkey) != 0 {
            return;
        }
        if enabled {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = format!("\"{}\"", exe.display());
                let cmd_w = to_wide_null(&cmd);
                let byte_len = (cmd_w.len() * 2) as u32;
                let _ = RegSetValueExW(
                    hkey,
                    value_name.as_ptr(),
                    0,
                    REG_SZ,
                    cmd_w.as_ptr() as *const u8,
                    byte_len,
                );
            }
        } else {
            let _ = RegDeleteValueW(hkey, value_name.as_ptr());
        }
        let _ = RegCloseKey(hkey);
    }
}
