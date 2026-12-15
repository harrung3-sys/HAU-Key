"""Vietnamese Telex input engine (pure Python, UniKey-compatible)."""

from __future__ import annotations

import unicodedata

# Tone indices: 0 = none, 1 = sắc (s), 2 = huyền (f), 3 = hỏi (r), 4 = ngã (x), 5 = nặng (j)
TONE_KEYS = {
    "s": 1,
    "f": 2,
    "r": 3,
    "x": 4,
    "j": 5,
    "z": 0,
}

# Base vowel -> [none, sắc, huyền, hỏi, ngã, nặng]
VOWEL_TABLE: dict[str, tuple[str, str, str, str, str, str]] = {
    "a": ("a", "á", "à", "ả", "ã", "ạ"),
    "ă": ("ă", "ắ", "ằ", "ẳ", "ẵ", "ặ"),
    "â": ("â", "ấ", "ầ", "ẩ", "ẫ", "ậ"),
    "e": ("e", "é", "è", "ẻ", "ẽ", "ẹ"),
    "ê": ("ê", "ế", "ề", "ể", "ễ", "ệ"),
    "i": ("i", "í", "ì", "ỉ", "ĩ", "ị"),
    "o": ("o", "ó", "ò", "ỏ", "õ", "ọ"),
    "ô": ("ô", "ố", "ồ", "ổ", "ỗ", "ộ"),
    "ơ": ("ơ", "ớ", "ờ", "ở", "ỡ", "ợ"),
    "u": ("u", "ú", "ù", "ủ", "ũ", "ụ"),
    "ư": ("ư", "ứ", "ừ", "ử", "ữ", "ự"),
    "y": ("y", "ý", "ỳ", "ỷ", "ỹ", "ỵ"),
}

# Reverse lookup: any Vietnamese vowel -> (base_vowel, tone_index)
REV_VOWEL: dict[str, tuple[str, int]] = {}
for _base, _forms in VOWEL_TABLE.items():
    for _tone_idx, _ch in enumerate(_forms):
        REV_VOWEL[_ch] = (_base, _tone_idx)
        REV_VOWEL[_ch.upper()] = (_base, _tone_idx)

MODIFIED_BASES = {"â", "ă", "ê", "ô", "ơ", "ư"}

# Circumflex / breve / horn mappings
CIRCUMFLEX = {"a": "â", "e": "ê", "o": "ô"}
BREVE_OR_HORN = {"a": "ă", "o": "ơ", "u": "ư"}


def _apply_case(ch_lower: str, is_upper: bool) -> str:
    return ch_lower.upper() if is_upper else ch_lower


def _set_vowel_tone(ch: str, tone: int) -> str:
    info = REV_VOWEL.get(ch)
    if not info:
        return ch
    base, _ = info
    target = VOWEL_TABLE[base][tone]
    return target.upper() if ch.isupper() else target


def _set_vowel_base(ch: str, new_base: str) -> str:
    info = REV_VOWEL.get(ch)
    if not info:
        return ch
    _, tone = info
    target = VOWEL_TABLE[new_base][tone]
    return target.upper() if ch.isupper() else target


class TelexEngine:
    """Stateful word-level Vietnamese Telex processor."""

    def __init__(self) -> None:
        self._word: list[str] = []

    def reset(self) -> None:
        self._word.clear()

    def backspace(self) -> None:
        if self._word:
            self._word.pop()

    @property
    def current_word(self) -> str:
        return "".join(self._word)

    def process_char(self, ch: str) -> tuple[bool, int, str]:
        """
        Process a single ASCII letter `ch`.
        Returns (handled, backspaces, replacement_text).
        If handled is False, let the OS process `ch` normally (character is still tracked).
        """
        if not ("a" <= ch.lower() <= "z"):
            self.reset()
            return False, 0, ""

        old_word = "".join(self._word)
        low = ch.lower()
        new_word_list = list(self._word)
        transformed = False

        # 1. Try dd -> đ (or undo đ -> dd)
        if low == "d" and new_word_list:
            transformed = self._try_dd(new_word_list, ch)

        # 2. Try double-vowel circumflex (aa->â, ee->ê, oo->ô)
        if not transformed and low in CIRCUMFLEX and new_word_list:
            transformed = self._try_circumflex(new_word_list, low, ch)

        # 3. Try 'w' -> ă, ơ, ư, ươ (or undo, or standalone w -> ư)
        if not transformed and low == "w":
            transformed = self._try_w(new_word_list, ch)

        # 4. Try tone mark (s, f, r, x, j, z)
        if not transformed and low in TONE_KEYS and new_word_list:
            transformed = self._try_tone(new_word_list, TONE_KEYS[low], ch)

        if not transformed:
            new_word_list.append(ch)
            # Re-normalize tone position if a vowel or consonant was appended
            self._rebalance_tone(new_word_list)

        new_word = "".join(new_word_list)
        self._word = new_word_list

        if new_word == old_word + ch:
            return False, 0, ""

        # Compute minimal diff
        common = 0
        limit = min(len(old_word), len(new_word))
        while common < limit and old_word[common] == new_word[common]:
            common += 1

        backspaces = len(old_word) - common
        replacement = new_word[common:]
        return True, backspaces, replacement

    def _try_dd(self, chars: list[str], raw_ch: str) -> bool:
        for i in range(len(chars) - 1, -1, -1):
            c = chars[i]
            if c.lower() == "d":
                chars[i] = "Đ" if c.isupper() else "đ"
                return True
            if c.lower() == "đ":
                chars[i] = "D" if c.isupper() else "d"
                chars.append(raw_ch)
                return True
        return False

    def _try_circumflex(self, chars: list[str], low: str, raw_ch: str) -> bool:
        target_base = CIRCUMFLEX[low]
        for i in range(len(chars) - 1, -1, -1):
            info = REV_VOWEL.get(chars[i])
            if not info:
                continue
            base, _ = info
            if base == low:
                chars[i] = _set_vowel_base(chars[i], target_base)
                self._rebalance_tone(chars)
                return True
            if base == target_base:
                # Undo: â + a -> aa
                chars[i] = _set_vowel_base(chars[i], low)
                chars.append(raw_ch)
                self._rebalance_tone(chars)
                return True
        return False

    def _try_w(self, chars: list[str], raw_ch: str) -> bool:
        # Check uo -> ươ pattern first (e.g. truongw -> trương, duocw -> được)
        for i in range(len(chars) - 1):
            info1 = REV_VOWEL.get(chars[i])
            info2 = REV_VOWEL.get(chars[i + 1])
            if info1 and info2:
                b1, _ = info1
                b2, _ = info2
                if b1 == "u" and b2 == "o":
                    chars[i] = _set_vowel_base(chars[i], "ư")
                    chars[i + 1] = _set_vowel_base(chars[i + 1], "ơ")
                    self._rebalance_tone(chars)
                    return True
                if b1 == "ư" and b2 == "ơ":
                    chars[i] = _set_vowel_base(chars[i], "u")
                    chars[i + 1] = _set_vowel_base(chars[i + 1], "o")
                    chars.append(raw_ch)
                    self._rebalance_tone(chars)
                    return True

        # Single vowel a/o/u -> ă/ơ/ư
        for i in range(len(chars) - 1, -1, -1):
            info = REV_VOWEL.get(chars[i])
            if not info:
                continue
            base, _ = info
            if base in BREVE_OR_HORN:
                chars[i] = _set_vowel_base(chars[i], BREVE_OR_HORN[base])
                self._rebalance_tone(chars)
                return True
            for orig, mod in BREVE_OR_HORN.items():
                if base == mod:
                    chars[i] = _set_vowel_base(chars[i], orig)
                    chars.append(raw_ch)
                    self._rebalance_tone(chars)
                    return True

        # Standalone w -> ư (e.g. w -> ư, cw -> cư)
        chars.append("Ư" if raw_ch.isupper() else "ư")
        return True

    def _vowel_indices(self, chars: list[str]) -> list[int]:
        indices = [i for i, c in enumerate(chars) if c in REV_VOWEL]
        if not indices:
            return []
        # Handle 'qu' glide: 'u' after 'q' is a consonant glide when followed by another vowel
        if (
            len(indices) >= 2
            and indices[0] > 0
            and chars[indices[0] - 1].lower() == "q"
            and REV_VOWEL[chars[indices[0]]][0] == "u"
        ):
            indices = indices[1:]
        # Handle 'gi' glide: 'i' after 'g' is a consonant glide when followed by another vowel
        elif (
            len(indices) >= 2
            and indices[0] > 0
            and chars[indices[0] - 1].lower() == "g"
            and REV_VOWEL[chars[indices[0]]][0] == "i"
        ):
            indices = indices[1:]
        return indices

    def _pick_tone_target(self, chars: list[str], v_indices: list[int]) -> int | None:
        if not v_indices:
            return None
        if len(v_indices) == 1:
            return v_indices[0]

        # Check for modified vowels (â, ă, ê, ô, ơ, ư)
        mod_indices = [i for i in v_indices if REV_VOWEL[chars[i]][0] in MODIFIED_BASES]
        if len(mod_indices) == 1:
            return mod_indices[0]
        if len(mod_indices) >= 2:
            # e.g. ươ -> put tone on ơ (second modified vowel)
            return mod_indices[-1]

        has_final_consonant = v_indices[-1] < len(chars) - 1
        if len(v_indices) == 2:
            b1 = REV_VOWEL[chars[v_indices[0]]][0]
            b2 = REV_VOWEL[chars[v_indices[1]]][0]
            pair = b1 + b2
            if has_final_consonant or pair in ("oa", "oe", "uy"):
                return v_indices[1]
            return v_indices[0]

        # 3+ vowels (e.g. oai, uoi, ieu): middle vowel
        return v_indices[1]

    def _get_current_tone(self, chars: list[str], v_indices: list[int]) -> tuple[int | None, int]:
        for i in v_indices:
            _, tone = REV_VOWEL[chars[i]]
            if tone != 0:
                return i, tone
        return None, 0

    def _try_tone(self, chars: list[str], tone: int, raw_ch: str) -> bool:
        v_indices = self._vowel_indices(chars)
        if not v_indices:
            return False

        cur_idx, cur_tone = self._get_current_tone(chars, v_indices)
        if tone == 0:
            # 'z' removes existing tone
            if cur_idx is not None:
                chars[cur_idx] = _set_vowel_tone(chars[cur_idx], 0)
                return True
            return False

        if cur_tone == tone and cur_idx is not None:
            # Undo tone (e.g. á + s -> as)
            chars[cur_idx] = _set_vowel_tone(chars[cur_idx], 0)
            chars.append(raw_ch)
            return True

        # Clear old tone if any, then apply new tone to target vowel
        if cur_idx is not None:
            chars[cur_idx] = _set_vowel_tone(chars[cur_idx], 0)

        target_idx = self._pick_tone_target(chars, v_indices)
        if target_idx is None:
            return False
        chars[target_idx] = _set_vowel_tone(chars[target_idx], tone)
        return True

    def _rebalance_tone(self, chars: list[str]) -> None:
        v_indices = self._vowel_indices(chars)
        if not v_indices:
            return
        cur_idx, cur_tone = self._get_current_tone(chars, v_indices)
        if cur_tone == 0 or cur_idx is None:
            return
        target_idx = self._pick_tone_target(chars, v_indices)
        if target_idx is not None and target_idx != cur_idx:
            chars[cur_idx] = _set_vowel_tone(chars[cur_idx], 0)
            chars[target_idx] = _set_vowel_tone(chars[target_idx], cur_tone)
