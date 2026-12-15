"""TriKey — Main application entry point."""

from __future__ import annotations

import ctypes
import subprocess
import sys
import threading

from PySide6.QtWidgets import QApplication

from trikey.config import MODES, TriKeyConfig
from trikey.pinyin_tc import PinyinTCEngine
from trikey.telex import TelexEngine
from trikey.ui import HookBridge, TrayController
from trikey.win32_hook import (
    VK_BACK,
    VK_CONTROL,
    VK_DELETE,
    VK_DOWN,
    VK_END,
    VK_ESCAPE,
    VK_HOME,
    VK_LCONTROL,
    VK_LEFT,
    VK_LMENU,
    VK_LSHIFT,
    VK_MENU,
    VK_NEXT,
    VK_OEM_COMMA,
    VK_OEM_MINUS,
    VK_OEM_PERIOD,
    VK_OEM_PLUS,
    VK_PRIOR,
    VK_RCONTROL,
    VK_RETURN,
    VK_RIGHT,
    VK_RMENU,
    VK_RSHIFT,
    VK_SHIFT,
    VK_SPACE,
    VK_TAB,
    VK_UP,
    Win32KeyboardHook,
    get_caret_screen_pos,
    is_caps_lock_on,
    replace_text,
    send_unicode_text,
)

MODIFIER_VKS = {
    VK_SHIFT,
    VK_LSHIFT,
    VK_RSHIFT,
    VK_CONTROL,
    VK_LCONTROL,
    VK_RCONTROL,
    VK_MENU,
    VK_LMENU,
    VK_RMENU,
}


class TriKeyApp:
    def __init__(self) -> None:
        self.qt_app = QApplication(sys.argv)
        self.qt_app.setQuitOnLastWindowClosed(False)

        self.config = TriKeyConfig.load()
        self.telex = TelexEngine()
        self.pinyin = PinyinTCEngine()
        self._lock = threading.Lock()
        self._ctrl_shift_armed = False

        self.bridge = HookBridge()
        self.tray = TrayController(
            config=self.config,
            on_mode_change=self.set_mode,
            on_quit=self.quit,
        )

        self.bridge.mode_changed.connect(lambda m: self.tray.apply_mode_ui(m, show_pill=True))
        self.bridge.candidate_updated.connect(self.tray.candidates.update_candidates)
        self.bridge.candidate_hidden.connect(self.tray.candidates.hide)

        self.hook = Win32KeyboardHook(self._on_key)

    def start(self) -> int:
        self.tray.apply_mode_ui(self.config.mode, show_pill=False)
        self.hook.start()
        return self.qt_app.exec()

    def quit(self) -> None:
        self.hook.stop()
        self.tray.tray.hide()
        self.qt_app.quit()

    def set_mode(self, mode: str) -> None:
        if mode not in MODES:
            return
        with self._lock:
            self.config.mode = mode
            self.config.save()
            self.telex.reset()
            self.pinyin.reset()
        self.bridge.mode_changed.emit(mode)

    def cycle_mode(self) -> None:
        with self._lock:
            idx = MODES.index(self.config.mode)
            nxt = MODES[(idx + 1) % len(MODES)]
            self.config.mode = nxt
            self.config.save()
            self.telex.reset()
            self.pinyin.reset()
        self.bridge.mode_changed.emit(nxt)

    def _emit_candidates(self) -> None:
        if not self.pinyin.is_composing:
            self.bridge.candidate_hidden.emit()
            return
        x, y = get_caret_screen_pos()
        self.bridge.candidate_updated.emit(
            self.pinyin.buffer,
            self.pinyin.page_candidates(),
            self.pinyin.page,
            self.pinyin.total_pages,
            x,
            y,
        )

    def _on_key(
        self,
        vk: int,
        scan: int,
        is_up: bool,
        shift: bool,
        ctrl: bool,
        alt: bool,
    ) -> bool:
        hotkey = self.config.hotkey

        # 1. Handle Ctrl + Shift release-switch (classic UniKey / Windows IME behavior)
        if hotkey == "ctrl+shift":
            if not is_up:
                if vk in MODIFIER_VKS and ctrl and shift and not alt:
                    self._ctrl_shift_armed = True
                elif vk not in MODIFIER_VKS:
                    self._ctrl_shift_armed = False
            else:
                if self._ctrl_shift_armed and vk in (
                    VK_SHIFT,
                    VK_LSHIFT,
                    VK_RSHIFT,
                    VK_CONTROL,
                    VK_LCONTROL,
                    VK_RCONTROL,
                ):
                    self._ctrl_shift_armed = False
                    self.cycle_mode()
                    return False

        if is_up:
            return False

        # 2. Handle Alt+Z or Ctrl+Space hotkeys
        if hotkey == "alt+z" and alt and not ctrl and vk == ord("Z"):
            self.cycle_mode()
            return True
        if hotkey == "ctrl+space" and ctrl and not alt and vk == VK_SPACE:
            self.cycle_mode()
            return True

        # Ignore modifier-only presses and Ctrl/Alt shortcuts (Ctrl+C, Ctrl+V, etc.)
        if vk in MODIFIER_VKS:
            return False
        if ctrl or alt:
            with self._lock:
                self.telex.reset()
            return False

        mode = self.config.mode
        if mode == "EN":
            return False

        if mode == "VI":
            return self._handle_telex(vk, shift)

        if mode == "TC":
            return self._handle_pinyin(vk, shift)

        return False

    def _handle_telex(self, vk: int, shift: bool) -> bool:
        with self._lock:
            if vk == VK_BACK:
                self.telex.backspace()
                return False

            if ord("A") <= vk <= ord("Z"):
                upper = shift ^ is_caps_lock_on()
                ch = chr(vk) if upper else chr(vk).lower()
                handled, bs, rep = self.telex.process_char(ch)
                if handled:
                    replace_text(bs, rep)
                    return True
                return False

            # Any other key (Space, Enter, Tab, arrows, digits, punctuation) ends the word
            self.telex.reset()
            return False

    def _handle_pinyin(self, vk: int, shift: bool) -> bool:
        with self._lock:
            composing = self.pinyin.is_composing

            if composing:
                if ord("A") <= vk <= ord("Z"):
                    self.pinyin.add_char(chr(vk).lower())
                    self._emit_candidates()
                    return True

                if vk == VK_BACK:
                    self.pinyin.backspace()
                    self._emit_candidates()
                    return True

                if vk == VK_SPACE:
                    chosen = self.pinyin.select(0)
                    self.bridge.candidate_hidden.emit()
                    if chosen:
                        send_unicode_text(chosen)
                    return True

                if ord("1") <= vk <= ord("5") and not shift:
                    idx = vk - ord("1")
                    chosen = self.pinyin.select(idx)
                    if chosen:
                        self.bridge.candidate_hidden.emit()
                        send_unicode_text(chosen)
                        return True
                    return True

                if vk == VK_RETURN:
                    raw = self.pinyin.buffer
                    self.pinyin.reset()
                    self.bridge.candidate_hidden.emit()
                    if raw:
                        send_unicode_text(raw)
                    return True

                if vk == VK_ESCAPE:
                    self.pinyin.reset()
                    self.bridge.candidate_hidden.emit()
                    return True

                if vk in (VK_OEM_PLUS, VK_NEXT, VK_DOWN):
                    if self.pinyin.next_page():
                        self._emit_candidates()
                    return True

                if vk in (VK_OEM_MINUS, VK_PRIOR, VK_UP):
                    if self.pinyin.prev_page():
                        self._emit_candidates()
                    return True

                # Other keys commit first candidate and pass key through
                chosen = self.pinyin.select(0)
                self.bridge.candidate_hidden.emit()
                if chosen:
                    send_unicode_text(chosen)
                return False

            # Not composing yet:
            # Lowercase letters start Pinyin composition; Shift+Letter types English capital directly
            if ord("A") <= vk <= ord("Z") and not shift:
                self.pinyin.add_char(chr(vk).lower())
                self._emit_candidates()
                return True

            # Common Chinese punctuation when not holding Shift
            if not shift:
                if vk == VK_OEM_COMMA:
                    send_unicode_text("，")
                    return True
                if vk == VK_OEM_PERIOD:
                    send_unicode_text("。")
                    return True

            return False


_INSTANCE_MUTEX = None


def _is_trikey_exe_running() -> bool:
    """Return True if TriKey.exe is already running."""
    try:
        out = subprocess.check_output(
            ["tasklist", "/FI", "IMAGENAME eq TriKey.exe", "/NH"],
            creationflags=subprocess.CREATE_NO_WINDOW,
            text=True,
            timeout=3,
        )
        return "TriKey.exe" in out
    except Exception:
        return False


def _acquire_single_instance_lock() -> bool:
    """Ensure only one TriKey instance (exe or Python) runs at a time."""
    global _INSTANCE_MUTEX
    if _is_trikey_exe_running():
        return False

    kernel32 = ctypes.windll.kernel32
    _INSTANCE_MUTEX = kernel32.CreateMutexW(None, False, "Local\\TriKeySingleInstanceMutex")
    if not _INSTANCE_MUTEX or kernel32.GetLastError() == 183:  # ERROR_ALREADY_EXISTS
        return False
    return True


def main() -> int:
    if not _acquire_single_instance_lock():
        return 0
    app = TriKeyApp()
    return app.start()


if __name__ == "__main__":
    raise SystemExit(main())
