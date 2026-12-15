"""Configuration management for TriKey."""

from __future__ import annotations

import json
import os
import winreg
from dataclasses import asdict, dataclass
from pathlib import Path

APP_NAME = "TriKey"
ROOT_DIR = Path(__file__).resolve().parent.parent
DATA_DIR = ROOT_DIR / "data"
CONFIG_PATH = ROOT_DIR / "config.json"

MODES = ("EN", "VI", "TC")

HOTKEYS = {
    "ctrl+shift": "Ctrl + Shift",
    "alt+z": "Alt + Z",
    "ctrl+space": "Ctrl + Space",
}


@dataclass
class TriKeyConfig:
    mode: str = "VI"
    hotkey: str = "ctrl+shift"
    show_pill: bool = True
    autostart: bool = False

    @classmethod
    def load(cls, path: Path = CONFIG_PATH) -> "TriKeyConfig":
        if path.exists():
            try:
                data = json.loads(path.read_text(encoding="utf-8"))
                cfg = cls(
                    mode=data.get("mode", "VI") if data.get("mode") in MODES else "VI",
                    hotkey=data.get("hotkey", "ctrl+shift")
                    if data.get("hotkey") in HOTKEYS
                    else "ctrl+shift",
                    show_pill=bool(data.get("show_pill", True)),
                    autostart=bool(data.get("autostart", False)),
                )
                return cfg
            except Exception:
                pass
        return cls()

    def save(self, path: Path = CONFIG_PATH) -> None:
        path.write_text(
            json.dumps(asdict(self), indent=2, ensure_ascii=False),
            encoding="utf-8",
        )


def set_windows_autostart(enabled: bool, command: str | None = None) -> bool:
    """Register or remove TriKey from Windows HKCU Run registry key."""
    key_path = r"Software\Microsoft\Windows\CurrentVersion\Run"
    try:
        with winreg.OpenKey(
            winreg.HKEY_CURRENT_USER, key_path, 0, winreg.KEY_SET_VALUE
        ) as key:
            if enabled:
                if not command:
                    import sys

                    exe = sys.executable
                    main_py = str(ROOT_DIR / "main.py")
                    if exe.lower().endswith("python.exe"):
                        pythonw = Path(exe).with_name("pythonw.exe")
                        if pythonw.exists():
                            exe = str(pythonw)
                    command = f'"{exe}" "{main_py}"' if exe.lower().endswith(("python.exe", "pythonw.exe")) else f'"{exe}"'
                winreg.SetValueEx(key, APP_NAME, 0, winreg.REG_SZ, command)
            else:
                try:
                    winreg.DeleteValue(key, APP_NAME)
                except FileNotFoundError:
                    pass
        return True
    except OSError:
        return False
