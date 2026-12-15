"""Low-level Windows keyboard hook and SendInput unicode injector."""

from __future__ import annotations

import ctypes
from ctypes import wintypes
import threading
import time
from typing import Callable

user32 = ctypes.WinDLL("user32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

WH_KEYBOARD_LL = 13
WM_KEYDOWN = 0x0100
WM_KEYUP = 0x0101
WM_SYSKEYDOWN = 0x0104
WM_SYSKEYUP = 0x0105
WM_QUIT = 0x0012

INPUT_KEYBOARD = 1
KEYEVENTF_KEYUP = 0x0002
KEYEVENTF_UNICODE = 0x0004

VK_BACK = 0x08
VK_TAB = 0x09
VK_RETURN = 0x0D
VK_SHIFT = 0x10
VK_CONTROL = 0x11
VK_MENU = 0x12
VK_CAPITAL = 0x14
VK_ESCAPE = 0x1B
VK_SPACE = 0x20
VK_PRIOR = 0x21  # Page Up
VK_NEXT = 0x22   # Page Down
VK_END = 0x23
VK_HOME = 0x24
VK_LEFT = 0x25
VK_UP = 0x26
VK_RIGHT = 0x27
VK_DOWN = 0x28
VK_DELETE = 0x2E
VK_LSHIFT = 0xA0
VK_RSHIFT = 0xA1
VK_LCONTROL = 0xA2
VK_RCONTROL = 0xA3
VK_LMENU = 0xA4
VK_RMENU = 0xA5
VK_OEM_PLUS = 0xBB
VK_OEM_COMMA = 0xBC
VK_OEM_MINUS = 0xBD
VK_OEM_PERIOD = 0xBE

INJECTED_TAG = 0x5452494B  # "TRIK"

ULONG_PTR = ctypes.c_size_t
LRESULT = ctypes.c_ssize_t
HHOOK = wintypes.HANDLE


class KBDLLHOOKSTRUCT(ctypes.Structure):
    _fields_ = [
        ("vkCode", wintypes.DWORD),
        ("scanCode", wintypes.DWORD),
        ("flags", wintypes.DWORD),
        ("time", wintypes.DWORD),
        ("dwExtraInfo", ULONG_PTR),
    ]


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [
        ("dx", wintypes.LONG),
        ("dy", wintypes.LONG),
        ("mouseData", wintypes.DWORD),
        ("dwFlags", wintypes.DWORD),
        ("time", wintypes.DWORD),
        ("dwExtraInfo", ULONG_PTR),
    ]


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [
        ("wVk", wintypes.WORD),
        ("wScan", wintypes.WORD),
        ("dwFlags", wintypes.DWORD),
        ("time", wintypes.DWORD),
        ("dwExtraInfo", ULONG_PTR),
    ]


class HARDWAREINPUT(ctypes.Structure):
    _fields_ = [
        ("uMsg", wintypes.DWORD),
        ("wParamL", wintypes.WORD),
        ("wParamH", wintypes.WORD),
    ]


class _INPUT_UNION(ctypes.Union):
    _fields_ = [
        ("mi", MOUSEINPUT),
        ("ki", KEYBDINPUT),
        ("hi", HARDWAREINPUT),
    ]


class INPUT(ctypes.Structure):
    _fields_ = [
        ("type", wintypes.DWORD),
        ("union", _INPUT_UNION),
    ]


class GUITHREADINFO(ctypes.Structure):
    _fields_ = [
        ("cbSize", wintypes.DWORD),
        ("flags", wintypes.DWORD),
        ("hwndActive", wintypes.HWND),
        ("hwndFocus", wintypes.HWND),
        ("hwndCapture", wintypes.HWND),
        ("hwndMenuOwner", wintypes.HWND),
        ("hwndMoveSize", wintypes.HWND),
        ("hwndCaret", wintypes.HWND),
        ("rcCaret", wintypes.RECT),
    ]


HOOKPROC = ctypes.WINFUNCTYPE(LRESULT, ctypes.c_int, wintypes.WPARAM, wintypes.LPARAM)

user32.SetWindowsHookExW.argtypes = [ctypes.c_int, HOOKPROC, wintypes.HINSTANCE, wintypes.DWORD]
user32.SetWindowsHookExW.restype = HHOOK
user32.CallNextHookEx.argtypes = [HHOOK, ctypes.c_int, wintypes.WPARAM, wintypes.LPARAM]
user32.CallNextHookEx.restype = LRESULT
user32.UnhookWindowsHookEx.argtypes = [HHOOK]
user32.UnhookWindowsHookEx.restype = wintypes.BOOL
user32.SendInput.argtypes = [wintypes.UINT, ctypes.POINTER(INPUT), ctypes.c_int]
user32.SendInput.restype = wintypes.UINT
user32.GetMessageW.argtypes = [ctypes.POINTER(wintypes.MSG), wintypes.HWND, wintypes.UINT, wintypes.UINT]
user32.GetMessageW.restype = wintypes.BOOL
user32.PostThreadMessageW.argtypes = [wintypes.DWORD, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
user32.PostThreadMessageW.restype = wintypes.BOOL
user32.GetAsyncKeyState.argtypes = [ctypes.c_int]
user32.GetAsyncKeyState.restype = wintypes.SHORT
user32.GetKeyState.argtypes = [ctypes.c_int]
user32.GetKeyState.restype = wintypes.SHORT
user32.GetGUIThreadInfo.argtypes = [wintypes.DWORD, ctypes.POINTER(GUITHREADINFO)]
user32.GetGUIThreadInfo.restype = wintypes.BOOL
user32.ClientToScreen.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.POINT)]
user32.ClientToScreen.restype = wintypes.BOOL


def is_key_down(vk: int) -> bool:
    return bool(user32.GetAsyncKeyState(vk) & 0x8000)


def is_caps_lock_on() -> bool:
    return bool(user32.GetKeyState(VK_CAPITAL) & 0x0001)


def send_backspaces(count: int) -> None:
    """Send `count` Backspace keystrokes tagged with INJECTED_TAG."""
    if count <= 0:
        return
    inputs = (INPUT * (count * 2))()
    idx = 0
    for _ in range(count):
        inputs[idx].type = INPUT_KEYBOARD
        inputs[idx].union.ki = KEYBDINPUT(VK_BACK, 0, 0, 0, INJECTED_TAG)
        idx += 1
        inputs[idx].type = INPUT_KEYBOARD
        inputs[idx].union.ki = KEYBDINPUT(VK_BACK, 0, KEYEVENTF_KEYUP, 0, INJECTED_TAG)
        idx += 1
    user32.SendInput(count * 2, inputs, ctypes.sizeof(INPUT))


def send_unicode_text(text: str) -> None:
    """Inject arbitrary Unicode text (Vietnamese / Traditional Chinese) via SendInput."""
    if not text:
        return
    # Encode as UTF-16LE code units to support surrogate pairs cleanly
    raw = text.encode("utf-16-le")
    units = [int.from_bytes(raw[i : i + 2], "little") for i in range(0, len(raw), 2)]
    inputs = (INPUT * (len(units) * 2))()
    idx = 0
    for unit in units:
        inputs[idx].type = INPUT_KEYBOARD
        inputs[idx].union.ki = KEYBDINPUT(0, unit, KEYEVENTF_UNICODE, 0, INJECTED_TAG)
        idx += 1
        inputs[idx].type = INPUT_KEYBOARD
        inputs[idx].union.ki = KEYBDINPUT(
            0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP, 0, INJECTED_TAG
        )
        idx += 1
    user32.SendInput(len(units) * 2, inputs, ctypes.sizeof(INPUT))


def replace_text(backspaces: int, new_text: str) -> None:
    """Delete `backspaces` characters and insert `new_text`."""
    if backspaces > 0:
        send_backspaces(backspaces)
    if new_text:
        send_unicode_text(new_text)


def get_caret_screen_pos() -> tuple[int, int]:
    """Return best-effort screen (x, y) near the active text caret or mouse cursor."""
    fg = user32.GetForegroundWindow()
    if fg:
        tid = user32.GetWindowThreadProcessId(fg, None)
        gui = GUITHREADINFO()
        gui.cbSize = ctypes.sizeof(GUITHREADINFO)
        if user32.GetGUIThreadInfo(tid, ctypes.byref(gui)) and gui.hwndCaret:
            pt = wintypes.POINT(gui.rcCaret.left, gui.rcCaret.bottom)
            if user32.ClientToScreen(gui.hwndCaret, ctypes.byref(pt)):
                if pt.x != 0 or pt.y != 0:
                    return int(pt.x), int(pt.y) + 6

    pt = wintypes.POINT()
    if user32.GetCursorPos(ctypes.byref(pt)):
        return int(pt.x), int(pt.y) + 22
    return 400, 400


class Win32KeyboardHook:
    """Manages a dedicated WH_KEYBOARD_LL thread."""

    def __init__(self, on_key: Callable[[int, int, bool, bool, bool, bool], bool]) -> None:
        """
        on_key(vk_code, scan_code, is_key_up, shift, ctrl, alt) -> suppress (bool)
        Return True to suppress the original key event.
        """
        self._on_key = on_key
        self._hook: HHOOK | None = None
        self._thread: threading.Thread | None = None
        self._thread_id: int = 0
        self._proc: HOOKPROC | None = None
        self._ready = threading.Event()

    def start(self) -> None:
        if self._thread and self._thread.is_alive():
            return
        self._ready.clear()
        self._thread = threading.Thread(target=self._run, daemon=True, name="TriKeyHook")
        self._thread.start()
        self._ready.wait(timeout=2.0)

    def stop(self) -> None:
        if self._thread_id:
            user32.PostThreadMessageW(self._thread_id, WM_QUIT, 0, 0)
        if self._thread and self._thread.is_alive():
            self._thread.join(timeout=1.5)
        self._thread_id = 0

    def _run(self) -> None:
        self._thread_id = kernel32.GetCurrentThreadId()

        @HOOKPROC
        def _callback(n_code: int, w_param: int, l_param: int) -> int:
            if n_code >= 0 and l_param:
                kb = ctypes.cast(l_param, ctypes.POINTER(KBDLLHOOKSTRUCT)).contents
                if kb.dwExtraInfo == INJECTED_TAG:
                    return user32.CallNextHookEx(self._hook, n_code, w_param, l_param)

                is_up = w_param in (WM_KEYUP, WM_SYSKEYUP)
                is_down = w_param in (WM_KEYDOWN, WM_SYSKEYDOWN)
                if is_down or is_up:
                    shift = is_key_down(VK_SHIFT) or is_key_down(VK_LSHIFT) or is_key_down(VK_RSHIFT)
                    ctrl = is_key_down(VK_CONTROL) or is_key_down(VK_LCONTROL) or is_key_down(VK_RCONTROL)
                    alt = is_key_down(VK_MENU) or is_key_down(VK_LMENU) or is_key_down(VK_RMENU)
                    try:
                        if self._on_key(kb.vkCode, kb.scanCode, is_up, shift, ctrl, alt):
                            return 1
                    except Exception:
                        pass
            return user32.CallNextHookEx(self._hook, n_code, w_param, l_param)

        self._proc = _callback
        self._hook = user32.SetWindowsHookExW(WH_KEYBOARD_LL, self._proc, None, 0)
        self._ready.set()

        msg = wintypes.MSG()
        while user32.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
            pass

        if self._hook:
            user32.UnhookWindowsHookEx(self._hook)
            self._hook = None
