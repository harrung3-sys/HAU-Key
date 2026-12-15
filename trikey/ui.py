"""PySide6 UI components for TriKey: System Tray, Floating Pill, Candidate Box, Settings."""

from __future__ import annotations

from PySide6.QtCore import QObject, Qt, QTimer, Signal
from PySide6.QtGui import QAction, QColor, QFont, QIcon, QPainter, QPixmap
from PySide6.QtWidgets import (
    QApplication,
    QButtonGroup,
    QCheckBox,
    QComboBox,
    QFrame,
    QHBoxLayout,
    QLabel,
    QMenu,
    QPushButton,
    QRadioButton,
    QSystemTrayIcon,
    QVBoxLayout,
    QWidget,
)

from trikey.config import HOTKEYS, TriKeyConfig, set_windows_autostart

MODE_META = {
    "EN": ("EN", "🇬🇧  English", "#2563EB", "#FFFFFF"),
    "VI": ("VI", "🇻🇳  Tiếng Việt (Telex)", "#DC2626", "#FFFFFF"),
    "TC": ("繁", "🇹🇼  繁體中文 (Pinyin)", "#403D20", "#FFDE9A"),
}


class HookBridge(QObject):
    """Thread-safe bridge from Win32 hook thread to Qt GUI thread."""

    mode_changed = Signal(str)
    candidate_updated = Signal(str, list, int, int, int, int)
    candidate_hidden = Signal()


def create_tray_icon(mode: str) -> QIcon:
    badge, _, bg_hex, fg_hex = MODE_META.get(mode, MODE_META["EN"])
    size = 64
    pm = QPixmap(size, size)
    pm.fill(Qt.GlobalColor.transparent)
    p = QPainter(pm)
    p.setRenderHint(QPainter.RenderHint.Antialiasing)
    p.setBrush(QColor(bg_hex))
    p.setPen(Qt.PenStyle.NoPen)
    p.drawRoundedRect(2, 2, size - 4, size - 4, 14, 14)

    p.setPen(QColor(fg_hex))
    font = QFont("Segoe UI" if mode != "TC" else "Microsoft JhengHei", 24 if mode != "TC" else 28, QFont.Weight.Bold)
    p.setFont(font)
    p.drawText(pm.rect(), Qt.AlignmentFlag.AlignCenter, badge)
    p.end()
    return QIcon(pm)


class FloatingPill(QWidget):
    """Brief non-focus overlay showing the active language when switching."""

    def __init__(self) -> None:
        super().__init__(
            None,
            Qt.WindowType.FramelessWindowHint
            | Qt.WindowType.WindowStaysOnTopHint
            | Qt.WindowType.Tool
            | Qt.WindowType.WindowDoesNotAcceptFocus
            | Qt.WindowType.WindowTransparentForInput,
        )
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground)
        self.setAttribute(Qt.WidgetAttribute.WA_ShowWithoutActivating)

        layout = QVBoxLayout(self)
        layout.setContentsMargins(0, 0, 0, 0)
        self._label = QLabel()
        self._label.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self._label.setStyleSheet(
            """
            QLabel {
                background-color: rgba(20, 20, 24, 230);
                color: #FFFFFF;
                border: 1.5px solid rgba(255, 222, 154, 180);
                border-radius: 14px;
                padding: 10px 20px;
                font-family: "Segoe UI", "Microsoft JhengHei";
                font-size: 15px;
                font-weight: 600;
            }
            """
        )
        layout.addWidget(self._label)

        self._timer = QTimer(self)
        self._timer.setSingleShot(True)
        self._timer.timeout.connect(self.hide)

    def show_mode(self, mode: str) -> None:
        _, title, _, _ = MODE_META.get(mode, MODE_META["EN"])
        self._label.setText(title)
        self.adjustSize()
        screen = QApplication.primaryScreen()
        if screen:
            geo = screen.availableGeometry()
            x = geo.right() - self.width() - 24
            y = geo.bottom() - self.height() - 24
            self.move(x, y)
        self.show()
        self._timer.start(1100)


class CandidateWindow(QWidget):
    """Non-focus popup showing Pinyin buffer and Traditional Chinese candidates."""

    def __init__(self) -> None:
        super().__init__(
            None,
            Qt.WindowType.FramelessWindowHint
            | Qt.WindowType.WindowStaysOnTopHint
            | Qt.WindowType.Tool
            | Qt.WindowType.WindowDoesNotAcceptFocus,
        )
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground)
        self.setAttribute(Qt.WidgetAttribute.WA_ShowWithoutActivating)

        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)

        self._card = QFrame()
        self._card.setStyleSheet(
            """
            QFrame {
                background-color: rgba(24, 24, 28, 245);
                border: 1.5px solid #403D20;
                border-radius: 10px;
            }
            """
        )
        card_layout = QVBoxLayout(self._card)
        card_layout.setContentsMargins(12, 8, 12, 8)
        card_layout.setSpacing(4)

        self._pinyin_lbl = QLabel()
        self._pinyin_lbl.setStyleSheet(
            """
            QLabel {
                color: #FFDE9A;
                font-family: "Consolas", "Segoe UI";
                font-size: 13px;
                font-weight: 600;
                border: none;
            }
            """
        )
        card_layout.addWidget(self._pinyin_lbl)

        bottom_row = QHBoxLayout()
        bottom_row.setSpacing(12)

        self._cands_lbl = QLabel()
        self._cands_lbl.setStyleSheet(
            """
            QLabel {
                color: #FFFFFF;
                font-family: "Microsoft JhengHei", "PMingLiU", "Segoe UI";
                font-size: 17px;
                border: none;
            }
            """
        )
        bottom_row.addWidget(self._cands_lbl)

        self._page_lbl = QLabel()
        self._page_lbl.setStyleSheet(
            """
            QLabel {
                color: #9CA3AF;
                font-family: "Segoe UI";
                font-size: 11px;
                border: none;
            }
            """
        )
        bottom_row.addWidget(self._page_lbl, alignment=Qt.AlignmentFlag.AlignBottom)
        card_layout.addLayout(bottom_row)

        outer.addWidget(self._card)

    def update_candidates(
        self,
        pinyin_buf: str,
        cands: list[str],
        page: int,
        total_pages: int,
        x: int,
        y: int,
    ) -> None:
        if not pinyin_buf:
            self.hide()
            return

        self._pinyin_lbl.setText(f"{pinyin_buf}_")
        if cands:
            parts = []
            for idx, word in enumerate(cands, start=1):
                if idx == 1:
                    parts.append(f"<span style='color:#FFDE9A;font-weight:bold;'>{idx}. {word}</span>")
                else:
                    parts.append(f"<span style='color:#9CA3AF;'>{idx}.</span> {word}")
            self._cands_lbl.setText("&nbsp;&nbsp;".join(parts))
            self._page_lbl.setText(f"◀ {page + 1}/{total_pages} ▶" if total_pages > 1 else "")
        else:
            self._cands_lbl.setText("<span style='color:#9CA3AF;font-size:13px;'>(Không có gợi ý — Enter để giữ chữ)</span>")
            self._page_lbl.setText("")

        self.adjustSize()
        screen = QApplication.screenAt(self.pos()) or QApplication.primaryScreen()
        if screen:
            geo = screen.availableGeometry()
            x = max(geo.left() + 8, min(x, geo.right() - self.width() - 8))
            if y + self.height() > geo.bottom() - 8:
                y = max(geo.top() + 8, y - self.height() - 32)
        self.move(x, y)
        self.show()


class SettingsWindow(QWidget):
    """UniKey-style control panel for TriKey."""

    mode_selected = Signal(str)
    hotkey_changed = Signal(str)
    show_pill_changed = Signal(bool)
    quit_requested = Signal()

    def __init__(self, config: TriKeyConfig) -> None:
        super().__init__()
        self._config = config
        self.setWindowTitle("TriKey — Bộ gõ Anh / Việt / Phồn Thể")
        self.setWindowIcon(create_tray_icon(config.mode))
        self.setFixedWidth(400)
        self.setStyleSheet(
            """
            QWidget {
                background-color: #18181B;
                color: #F4F4F5;
                font-family: "Segoe UI", "Microsoft JhengHei";
                font-size: 13px;
            }
            QGroupBox, QFrame#panel {
                background-color: #27272A;
                border: 1px solid #3F3F46;
                border-radius: 10px;
            }
            QComboBox {
                background-color: #18181B;
                border: 1px solid #52525B;
                border-radius: 6px;
                padding: 5px 10px;
            }
            QPushButton {
                background-color: #3F3F46;
                border: none;
                border-radius: 6px;
                padding: 7px 16px;
                font-weight: 600;
            }
            QPushButton:hover {
                background-color: #52525B;
            }
            QPushButton#primary {
                background-color: #403D20;
                color: #FFDE9A;
            }
            QPushButton#primary:hover {
                background-color: #524E2A;
            }
            """
        )

        root = QVBoxLayout(self)
        root.setContentsMargins(16, 16, 16, 16)
        root.setSpacing(12)

        header = QLabel("⌨️  TriKey — Bộ gõ 3 Ngôn Ngữ")
        header.setStyleSheet("font-size: 16px; font-weight: bold; color: #FFDE9A;")
        root.addWidget(header)

        # Mode box
        mode_box = QFrame()
        mode_box.setObjectName("panel")
        ml = QVBoxLayout(mode_box)
        ml.setContentsMargins(14, 12, 14, 12)
        ml.setSpacing(8)
        ml.addWidget(QLabel("<b>Chế độ gõ hiện tại:</b>"))

        self._mode_group = QButtonGroup(self)
        self._radios: dict[str, QRadioButton] = {}
        labels = {
            "EN": "English (EN) — Gõ tiếng Anh",
            "VI": "Tiếng Việt (VI) — Kiểu gõ Telex",
            "TC": "繁體中文 (TC) — Pinyin → Tiếng Trung Phồn Thể",
        }
        for m in ("EN", "VI", "TC"):
            rb = QRadioButton(labels[m])
            rb.setChecked(config.mode == m)
            rb.toggled.connect(lambda checked, mode=m: checked and self.mode_selected.emit(mode))
            self._mode_group.addButton(rb)
            self._radios[m] = rb
            ml.addWidget(rb)
        root.addWidget(mode_box)

        # Options box
        opt_box = QFrame()
        opt_box.setObjectName("panel")
        ol = QVBoxLayout(opt_box)
        ol.setContentsMargins(14, 12, 14, 12)
        ol.setSpacing(10)

        hk_row = QHBoxLayout()
        hk_row.addWidget(QLabel("Phím tắt chuyển ngôn ngữ:"))
        self._hk_combo = QComboBox()
        for key, label in HOTKEYS.items():
            self._hk_combo.addItem(label, key)
        idx = self._hk_combo.findData(config.hotkey)
        if idx >= 0:
            self._hk_combo.setCurrentIndex(idx)
        self._hk_combo.currentIndexChanged.connect(self._on_hk_changed)
        hk_row.addWidget(self._hk_combo)
        ol.addLayout(hk_row)

        self._pill_cb = QCheckBox("Hiện thông báo nhỏ khi đổi ngôn ngữ")
        self._pill_cb.setChecked(config.show_pill)
        self._pill_cb.toggled.connect(self.show_pill_changed.emit)
        ol.addWidget(self._pill_cb)

        self._auto_cb = QCheckBox("Khởi động cùng Windows")
        self._auto_cb.setChecked(config.autostart)
        self._auto_cb.toggled.connect(self._on_autostart_toggled)
        ol.addWidget(self._auto_cb)

        tip = QLabel(
            "<span style='color:#A1A1AA;font-size:11px;'>"
            "Mẹo gõ Phồn Thể: gõ Pinyin rồi bấm <b>1–5</b> hoặc <b>Space</b> để chọn chữ, "
            "<b>- / =</b> để lật trang, <b>Enter</b> để giữ chữ Latinh."
            "</span>"
        )
        tip.setWordWrap(True)
        ol.addWidget(tip)
        root.addWidget(opt_box)

        # Buttons
        btn_row = QHBoxLayout()
        btn_row.addStretch()
        hide_btn = QPushButton("Thu nhỏ (Hide)")
        hide_btn.setObjectName("primary")
        hide_btn.clicked.connect(self.hide)
        quit_btn = QPushButton("Thoát (Exit)")
        quit_btn.clicked.connect(self.quit_requested.emit)
        btn_row.addWidget(hide_btn)
        btn_row.addWidget(quit_btn)
        root.addLayout(btn_row)

    def sync_mode(self, mode: str) -> None:
        rb = self._radios.get(mode)
        if rb and not rb.isChecked():
            rb.blockSignals(True)
            rb.setChecked(True)
            rb.blockSignals(False)
        self.setWindowIcon(create_tray_icon(mode))

    def _on_hk_changed(self) -> None:
        key = self._hk_combo.currentData()
        if key:
            self.hotkey_changed.emit(str(key))

    def _on_autostart_toggled(self, checked: bool) -> None:
        set_windows_autostart(checked)
        self._config.autostart = checked
        self._config.save()

    def closeEvent(self, event) -> None:
        # Minimize to tray instead of quitting when clicking X
        event.ignore()
        self.hide()


class TrayController(QObject):
    """Coordinates System Tray Icon, Floating Pill, Candidate Box, and Settings Window."""

    def __init__(self, config: TriKeyConfig, on_mode_change, on_quit) -> None:
        super().__init__()
        self._config = config
        self._on_mode_change = on_mode_change
        self._on_quit = on_quit

        self.pill = FloatingPill()
        self.candidates = CandidateWindow()
        self.settings = SettingsWindow(config)

        self.tray = QSystemTrayIcon(create_tray_icon(config.mode), self)
        self.tray.setToolTip("TriKey — EN / VI / 繁體中文")

        menu = QMenu()
        self._mode_actions: dict[str, QAction] = {}
        for m, (_, label, _, _) in MODE_META.items():
            act = QAction(label, menu)
            act.setCheckable(True)
            act.setChecked(config.mode == m)
            act.triggered.connect(lambda checked=False, mode=m: self._on_mode_change(mode))
            menu.addAction(act)
            self._mode_actions[m] = act

        menu.addSeparator()
        open_act = QAction("⚙️ Mở Bảng Điều Khiển (Settings)", menu)
        open_act.triggered.connect(self.show_settings)
        menu.addAction(open_act)

        quit_act = QAction("❌ Thoát (Exit)", menu)
        quit_act.triggered.connect(self._on_quit)
        menu.addAction(quit_act)

        self.tray.setContextMenu(menu)
        self.tray.activated.connect(self._on_tray_activated)
        self.tray.show()

        self.settings.mode_selected.connect(self._on_mode_change)
        self.settings.hotkey_changed.connect(self._on_hotkey_changed)
        self.settings.show_pill_changed.connect(self._on_show_pill_changed)
        self.settings.quit_requested.connect(self._on_quit)

    def show_settings(self) -> None:
        self.settings.show()
        self.settings.raise_()
        self.settings.activateWindow()

    def apply_mode_ui(self, mode: str, show_pill: bool = True) -> None:
        self.tray.setIcon(create_tray_icon(mode))
        _, title, _, _ = MODE_META.get(mode, MODE_META["EN"])
        self.tray.setToolTip(f"TriKey — {title}")
        for m, act in self._mode_actions.items():
            act.setChecked(m == mode)
        self.settings.sync_mode(mode)
        if mode != "TC":
            self.candidates.hide()
        if show_pill and self._config.show_pill:
            self.pill.show_mode(mode)

    def _on_tray_activated(self, reason: QSystemTrayIcon.ActivationReason) -> None:
        if reason == QSystemTrayIcon.ActivationReason.Trigger:
            # Left click cycles EN -> VI -> TC
            order = ("EN", "VI", "TC")
            nxt = order[(order.index(self._config.mode) + 1) % len(order)]
            self._on_mode_change(nxt)
        elif reason == QSystemTrayIcon.ActivationReason.DoubleClick:
            self.show_settings()

    def _on_hotkey_changed(self, hotkey: str) -> None:
        self._config.hotkey = hotkey
        self._config.save()

    def _on_show_pill_changed(self, enabled: bool) -> None:
        self._config.show_pill = enabled
        self._config.save()
