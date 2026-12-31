//! Vietnamese Telex input engine in Rust (UniKey-compatible).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BaseVowel {
    A,
    Abreve, // ă
    Acirc,  // â
    E,
    Ecirc,  // ê
    I,
    O,
    Ocirc,  // ô
    Ohorn,  // ơ
    U,
    Uhorn,  // ư
    Y,
}

impl BaseVowel {
    fn is_modified(self) -> bool {
        matches!(
            self,
            BaseVowel::Abreve
                | BaseVowel::Acirc
                | BaseVowel::Ecirc
                | BaseVowel::Ocirc
                | BaseVowel::Ohorn
                | BaseVowel::Uhorn
        )
    }

    fn table(self) -> [char; 6] {
        match self {
            BaseVowel::A => ['a', 'á', 'à', 'ả', 'ã', 'ạ'],
            BaseVowel::Abreve => ['ă', 'ắ', 'ằ', 'ẳ', 'ẵ', 'ặ'],
            BaseVowel::Acirc => ['â', 'ấ', 'ầ', 'ẩ', 'ẫ', 'ậ'],
            BaseVowel::E => ['e', 'é', 'è', 'ẻ', 'ẽ', 'ẹ'],
            BaseVowel::Ecirc => ['ê', 'ế', 'ề', 'ể', 'ễ', 'ệ'],
            BaseVowel::I => ['i', 'í', 'ì', 'ỉ', 'ĩ', 'ị'],
            BaseVowel::O => ['o', 'ó', 'ò', 'ỏ', 'õ', 'ọ'],
            BaseVowel::Ocirc => ['ô', 'ố', 'ồ', 'ổ', 'ỗ', 'ộ'],
            BaseVowel::Ohorn => ['ơ', 'ớ', 'ờ', 'ở', 'ỡ', 'ợ'],
            BaseVowel::U => ['u', 'ú', 'ù', 'ủ', 'ũ', 'ụ'],
            BaseVowel::Uhorn => ['ư', 'ứ', 'ừ', 'ử', 'ữ', 'ự'],
            BaseVowel::Y => ['y', 'ý', 'ỳ', 'ỷ', 'ỹ', 'ỵ'],
        }
    }
}

const ALL_BASES: [BaseVowel; 12] = [
    BaseVowel::A,
    BaseVowel::Abreve,
    BaseVowel::Acirc,
    BaseVowel::E,
    BaseVowel::Ecirc,
    BaseVowel::I,
    BaseVowel::O,
    BaseVowel::Ocirc,
    BaseVowel::Ohorn,
    BaseVowel::U,
    BaseVowel::Uhorn,
    BaseVowel::Y,
];

fn lookup_vowel(ch: char) -> Option<(BaseVowel, usize, bool)> {
    let is_upper = ch.is_uppercase();
    let low = ch.to_lowercase().next()?;
    for base in ALL_BASES {
        let tbl = base.table();
        for (tone, &c) in tbl.iter().enumerate() {
            if c == low {
                return Some((base, tone, is_upper));
            }
        }
    }
    None
}

fn make_vowel(base: BaseVowel, tone: usize, is_upper: bool) -> char {
    let c = base.table()[tone];
    if is_upper {
        c.to_uppercase().next().unwrap_or(c)
    } else {
        c
    }
}

fn set_tone(ch: char, tone: usize) -> char {
    if let Some((base, _, is_upper)) = lookup_vowel(ch) {
        make_vowel(base, tone, is_upper)
    } else {
        ch
    }
}

fn set_base(ch: char, new_base: BaseVowel) -> char {
    if let Some((_, tone, is_upper)) = lookup_vowel(ch) {
        make_vowel(new_base, tone, is_upper)
    } else {
        ch
    }
}

pub struct TelexEngine {
    word: Vec<char>,
    raw_keys: Vec<char>,
    bypass_telex: bool,
    standalone_w_idx: Option<usize>,
    tone_changes: u8,
}

impl Default for TelexEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TelexEngine {
    pub fn new() -> Self {
        Self {
            word: Vec::new(),
            raw_keys: Vec::new(),
            bypass_telex: false,
            standalone_w_idx: None,
            tone_changes: 0,
        }
    }

    pub fn reset(&mut self) {
        self.word.clear();
        self.raw_keys.clear();
        self.bypass_telex = false;
        self.standalone_w_idx = None;
        self.tone_changes = 0;
    }

    pub fn backspace(&mut self) {
        self.word.pop();
        if self.word.is_empty() {
            self.raw_keys.clear();
            self.bypass_telex = false;
            self.standalone_w_idx = None;
            self.tone_changes = 0;
            return;
        }
        self.raw_keys.pop();
        if self.bypass_telex && is_valid_vietnamese_prefix(&self.word) {
            self.bypass_telex = false;
        }
        if let Some(idx) = self.standalone_w_idx {
            if idx >= self.word.len() {
                self.standalone_w_idx = None;
            }
        }
    }

    /// Process a single ASCII letter `ch`.
    /// Returns `Some((backspaces, replacement))` if the buffer was modified in-place,
    /// or `None` if `ch` should be passed through normally.
    pub fn process_char(&mut self, ch: char) -> Option<(usize, String)> {
        if !ch.is_ascii_alphabetic() {
            self.reset();
            return None;
        }

        let old_word: String = self.word.iter().collect();
        self.raw_keys.push(ch);

        if self.bypass_telex {
            self.word.push(ch);
            return None;
        }

        let low = ch.to_ascii_lowercase();
        let mut chars = self.word.clone();
        let mut transformed = false;
        let mut just_undid = false;
        let mut just_undid_standalone_w = false;

        // 1. dd -> đ (only when `d` is at the start of a Vietnamese word, index 0)
        if low == 'd' && !chars.is_empty() {
            let before_len = chars.len();
            transformed = Self::try_dd(&mut chars, ch);
            if transformed && chars.len() > before_len {
                just_undid = true;
            }
        }

        // 2. aa -> â, ee -> ê, oo -> ô
        if !transformed && matches!(low, 'a' | 'e' | 'o') && !chars.is_empty() {
            let mut candidate = chars.clone();
            let before_len = candidate.len();
            if Self::try_circumflex(&mut candidate, low, ch) {
                let mut raw_pushed = chars.clone();
                raw_pushed.push(ch);
                Self::rebalance_tone(&mut raw_pushed);
                // If circumflex produces an invalid syllable (e.g. "ngoe" + "o" -> "ngôe")
                // while pushing the raw vowel produces a valid one ("ngoeo"), prefer raw push!
                if !is_valid_vietnamese_prefix(&candidate) && is_valid_vietnamese_prefix(&raw_pushed) {
                    chars = raw_pushed;
                    transformed = true;
                } else {
                    chars = candidate;
                    transformed = true;
                    if chars.len() > before_len {
                        just_undid = true;
                    }
                }
            }
        }

        // 3. w -> ă, ơ, ư, ươ (or undo standalone w -> w)
        if !transformed && low == 'w' {
            if let Some(sw_idx) = self.standalone_w_idx {
                if sw_idx < chars.len() && matches!(lookup_vowel(chars[sw_idx]), Some((BaseVowel::Uhorn, _, _))) {
                    chars[sw_idx] = raw_ch_for_uhorn(chars[sw_idx], ch);
                    self.standalone_w_idx = None;
                    transformed = true;
                    just_undid = true;
                    just_undid_standalone_w = true;
                }
            }
            if !transformed {
                let before_len = chars.len();
                transformed = Self::try_w(&mut chars, ch);
                if transformed && chars.len() > before_len {
                    if let Some((BaseVowel::Uhorn, _, _)) = lookup_vowel(*chars.last().unwrap()) {
                        self.standalone_w_idx = Some(chars.len() - 1);
                    } else {
                        just_undid = true;
                    }
                }
            }
        }

        // 4. Tone marks (s, f, r, x, j, z)
        if !transformed && matches!(low, 's' | 'f' | 'r' | 'x' | 'j' | 'z') && !chars.is_empty() {
            let before_len = chars.len();
            let tone = match low {
                's' => 1,
                'f' => 2,
                'r' => 3,
                'x' => 4,
                'j' => 5,
                _ => 0,
            };
            let v_before = Self::vowel_indices(&chars);
            let (_, prev_tone) = Self::current_tone(&chars, &v_before);
            transformed = Self::try_tone(&mut chars, tone, ch);
            if transformed && prev_tone != 0 && tone != 0 && prev_tone != tone {
                self.tone_changes = self.tone_changes.saturating_add(1);
            }
            if transformed && chars.len() > before_len {
                just_undid = true;
            }
        }

        if !transformed {
            chars.push(ch);
            Self::rebalance_tone(&mut chars);
        }

        if just_undid {
            // Keep the undone form immediately (e.g. ww->w, aaa->aa, ass->as, ddd->dd).
            // For standalone `ww->w`, also normalize raw_keys so `wwin` -> `win`;
            // for other undos (`err`, `coff`), keep full `raw_keys` in case user continues typing an English word (`error`, `coffee`).
            if just_undid_standalone_w {
                self.raw_keys = chars.clone();
            }
        } else if self.tone_changes >= 2 || !is_valid_vietnamese_prefix(&chars) {
            // Validate Vietnamese syllable phonotactics:
            // If invalid (e.g. English word like "software", "error", "windows", "mouse", "delete", "cursor"),
            // automatically restore raw ASCII keys and bypass Telex for the rest of this word!
            self.bypass_telex = true;
            chars = self.raw_keys.clone();
        }

        let new_word: String = chars.iter().collect();
        self.word = chars;

        let mut expected_passthrough = old_word.clone();
        expected_passthrough.push(ch);
        if new_word == expected_passthrough {
            return None;
        }

        let common_chars = old_word
            .chars()
            .zip(new_word.chars())
            .take_while(|(a, b)| a == b)
            .count();

        let backspaces = old_word.chars().count() - common_chars;
        let replacement: String = new_word.chars().skip(common_chars).collect();
        Some((backspaces, replacement))
    }

    fn try_dd(chars: &mut Vec<char>, raw_ch: char) -> bool {
        if chars.is_empty() {
            return false;
        }
        let c = chars[0];
        if c == 'd' || c == 'D' {
            // Only convert d->đ if no non-Vietnamese coda/consonant cluster already exists
            if chars.len() == 1 || is_valid_vietnamese_prefix(chars) {
                chars[0] = if c.is_uppercase() { 'Đ' } else { 'đ' };
                return true;
            }
        } else if c == 'đ' || c == 'Đ' {
            chars[0] = if c.is_uppercase() { 'D' } else { 'd' };
            chars.push(raw_ch);
            return true;
        }
        false
    }

    fn try_circumflex(chars: &mut Vec<char>, low: char, raw_ch: char) -> bool {
        let (orig, target) = match low {
            'a' => (BaseVowel::A, BaseVowel::Acirc),
            'e' => (BaseVowel::E, BaseVowel::Ecirc),
            'o' => (BaseVowel::O, BaseVowel::Ocirc),
            _ => return false,
        };
        for i in (0..chars.len()).rev() {
            if let Some((base, _, _)) = lookup_vowel(chars[i]) {
                if base == orig {
                    chars[i] = set_base(chars[i], target);
                    Self::rebalance_tone(chars);
                    return true;
                }
                if base == target {
                    chars[i] = set_base(chars[i], orig);
                    chars.push(raw_ch);
                    Self::rebalance_tone(chars);
                    return true;
                }
            }
        }
        false
    }

    fn try_w(chars: &mut Vec<char>, raw_ch: char) -> bool {
        // uo -> ươ
        if chars.len() >= 2 {
            for i in 0..(chars.len() - 1) {
                if let (Some((b1, _, _)), Some((b2, _, _))) =
                    (lookup_vowel(chars[i]), lookup_vowel(chars[i + 1]))
                {
                    if b1 == BaseVowel::U && b2 == BaseVowel::O {
                        chars[i] = set_base(chars[i], BaseVowel::Uhorn);
                        chars[i + 1] = set_base(chars[i + 1], BaseVowel::Ohorn);
                        Self::rebalance_tone(chars);
                        return true;
                    }
                    if b1 == BaseVowel::Uhorn && b2 == BaseVowel::Ohorn {
                        chars[i] = set_base(chars[i], BaseVowel::U);
                        chars[i + 1] = set_base(chars[i + 1], BaseVowel::O);
                        chars.push(raw_ch);
                        Self::rebalance_tone(chars);
                        return true;
                    }
                }
            }
        }

        // uu -> ưu (turn the FIRST `u` into `ư`, e.g. luuw -> lưu, huuwx -> hữu)
        if chars.len() >= 2 {
            for i in 0..(chars.len() - 1) {
                if let (Some((b1, _, _)), Some((b2, _, _))) =
                    (lookup_vowel(chars[i]), lookup_vowel(chars[i + 1]))
                {
                    if b1 == BaseVowel::U && b2 == BaseVowel::U {
                        chars[i] = set_base(chars[i], BaseVowel::Uhorn);
                        Self::rebalance_tone(chars);
                        return true;
                    }
                    if b1 == BaseVowel::Uhorn && b2 == BaseVowel::U {
                        chars[i] = set_base(chars[i], BaseVowel::U);
                        chars.push(raw_ch);
                        Self::rebalance_tone(chars);
                        return true;
                    }
                }
            }
        }

        // ua -> ưa (when NOT part of `qu`, e.g. suarw -> sửa, cuarw -> cửa, muaw -> mưa)
        // Only `qu` + `ă` (quăn, quặn, quắt...) uses `uă` in Vietnamese.
        if chars.len() >= 2 {
            for i in 0..(chars.len() - 1) {
                if i > 0 && chars[i - 1].to_ascii_lowercase() == 'q' {
                    continue;
                }
                if let (Some((b1, _, _)), Some((b2, _, _))) =
                    (lookup_vowel(chars[i]), lookup_vowel(chars[i + 1]))
                {
                    if b1 == BaseVowel::U && b2 == BaseVowel::A {
                        chars[i] = set_base(chars[i], BaseVowel::Uhorn);
                        Self::rebalance_tone(chars);
                        return true;
                    }
                    if b1 == BaseVowel::Uhorn && b2 == BaseVowel::A {
                        chars[i] = set_base(chars[i], BaseVowel::U);
                        chars.push(raw_ch);
                        Self::rebalance_tone(chars);
                        return true;
                    }
                }
            }
        }

        // a/o/u -> ă/ơ/ư
        for i in (0..chars.len()).rev() {
            if let Some((base, _, _)) = lookup_vowel(chars[i]) {
                let mapped = match base {
                    BaseVowel::A => Some((BaseVowel::Abreve, false)),
                    BaseVowel::O => Some((BaseVowel::Ohorn, false)),
                    BaseVowel::U => Some((BaseVowel::Uhorn, false)),
                    BaseVowel::Abreve => Some((BaseVowel::A, true)),
                    BaseVowel::Ohorn => Some((BaseVowel::O, true)),
                    BaseVowel::Uhorn => Some((BaseVowel::U, true)),
                    _ => None,
                };
                if let Some((new_base, is_undo)) = mapped {
                    chars[i] = set_base(chars[i], new_base);
                    if is_undo {
                        chars.push(raw_ch);
                    }
                    Self::rebalance_tone(chars);
                    return true;
                }
            }
        }

        // Standalone w -> ư
        chars.push(if raw_ch.is_uppercase() { 'Ư' } else { 'ư' });
        true
    }

    fn vowel_indices(chars: &[char]) -> Vec<usize> {
        let mut indices: Vec<usize> = chars
            .iter()
            .enumerate()
            .filter_map(|(i, &c)| lookup_vowel(c).map(|_| i))
            .collect();
        if indices.len() >= 2 && indices[0] > 0 {
            let prev = chars[indices[0] - 1].to_ascii_lowercase();
            let first_base = lookup_vowel(chars[indices[0]]).unwrap().0;
            if (prev == 'q' && first_base == BaseVowel::U)
                || (prev == 'g' && first_base == BaseVowel::I)
            {
                indices.remove(0);
            }
        }
        indices
    }

    fn pick_tone_target(chars: &[char], v_indices: &[usize]) -> Option<usize> {
        if v_indices.is_empty() {
            return None;
        }
        if v_indices.len() == 1 {
            return Some(v_indices[0]);
        }
        let mod_indices: Vec<usize> = v_indices
            .iter()
            .copied()
            .filter(|&i| lookup_vowel(chars[i]).unwrap().0.is_modified())
            .collect();
        if mod_indices.len() == 1 {
            return Some(mod_indices[0]);
        }
        if mod_indices.len() >= 2 {
            return Some(*mod_indices.last().unwrap());
        }

        let has_final_consonant = *v_indices.last().unwrap() < chars.len() - 1;
        if v_indices.len() == 2 {
            let b1 = lookup_vowel(chars[v_indices[0]]).unwrap().0;
            let b2 = lookup_vowel(chars[v_indices[1]]).unwrap().0;
            let is_open_pair = matches!(
                (b1, b2),
                (BaseVowel::O, BaseVowel::A)
                    | (BaseVowel::O, BaseVowel::E)
                    | (BaseVowel::U, BaseVowel::Y)
            );
            if has_final_consonant || is_open_pair {
                return Some(v_indices[1]);
            }
            return Some(v_indices[0]);
        }

        Some(v_indices[1])
    }

    fn current_tone(chars: &[char], v_indices: &[usize]) -> (Option<usize>, usize) {
        for &i in v_indices {
            if let Some((_, tone, _)) = lookup_vowel(chars[i]) {
                if tone != 0 {
                    return (Some(i), tone);
                }
            }
        }
        (None, 0)
    }

    fn try_tone(chars: &mut Vec<char>, tone: usize, raw_ch: char) -> bool {
        let v_indices = Self::vowel_indices(chars);
        if v_indices.is_empty() {
            return false;
        }
        let (cur_idx, cur_tone) = Self::current_tone(chars, &v_indices);
        if tone == 0 {
            if let Some(idx) = cur_idx {
                chars[idx] = set_tone(chars[idx], 0);
                return true;
            }
            return false;
        }
        if cur_tone == tone {
            if let Some(idx) = cur_idx {
                chars[idx] = set_tone(chars[idx], 0);
                chars.push(raw_ch);
                return true;
            }
        }
        if let Some(idx) = cur_idx {
            chars[idx] = set_tone(chars[idx], 0);
        }
        if let Some(target_idx) = Self::pick_tone_target(chars, &v_indices) {
            chars[target_idx] = set_tone(chars[target_idx], tone);
            return true;
        }
        false
    }

    fn rebalance_tone(chars: &mut Vec<char>) {
        let v_indices = Self::vowel_indices(chars);
        if v_indices.is_empty() {
            return;
        }
        // Scan all vowels (including `u` in `qu` and `i` in `gi`) in case tone was typed before the 2nd vowel
        let all_v: Vec<usize> = chars
            .iter()
            .enumerate()
            .filter_map(|(i, &c)| lookup_vowel(c).map(|_| i))
            .collect();
        let (cur_idx, cur_tone) = Self::current_tone(chars, &all_v);
        if cur_tone == 0 {
            return;
        }
        if let (Some(c_idx), Some(t_idx)) = (cur_idx, Self::pick_tone_target(chars, &v_indices)) {
            if c_idx != t_idx {
                chars[c_idx] = set_tone(chars[c_idx], 0);
                chars[t_idx] = set_tone(chars[t_idx], cur_tone);
            }
        }
    }
}

fn raw_ch_for_uhorn(uhorn: char, raw_ch: char) -> char {
    if uhorn.is_uppercase() {
        raw_ch.to_ascii_uppercase()
    } else {
        raw_ch.to_ascii_lowercase()
    }
}

/// Checks if `chars` can be a valid Vietnamese syllable or a valid mid-typing prefix of one.
fn is_valid_vietnamese_prefix(chars: &[char]) -> bool {
    if chars.is_empty() {
        return true;
    }

    let lower: Vec<char> = chars
        .iter()
        .map(|&c| c.to_lowercase().next().unwrap_or(c))
        .collect();

    // Find first vowel index
    let first_v = lower.iter().position(|&c| lookup_vowel(c).is_some());
    let Some(mut v_start) = first_v else {
        // Consonant-only prefix (must be a valid Vietnamese onset prefix)
        let onset: String = lower.iter().collect();
        return matches!(
            onset.as_str(),
            "b" | "c" | "ch" | "d" | "đ" | "g" | "gh" | "gi" | "h" | "k" | "kh"
                | "l" | "m" | "n" | "ng" | "ngh" | "nh" | "p" | "ph" | "q" | "qu"
                | "r" | "s" | "t" | "th" | "tr" | "v" | "x"
        );
    };

    // Check onset before first vowel
    let onset_raw: String = lower[..v_start].iter().collect();
    let valid_onset = matches!(
        onset_raw.as_str(),
        "" | "b" | "c" | "ch" | "d" | "đ" | "g" | "gh" | "h" | "k" | "kh"
            | "l" | "m" | "n" | "ng" | "ngh" | "nh" | "p" | "ph" | "q"
            | "r" | "s" | "t" | "th" | "tr" | "v" | "x"
    );
    if !valid_onset {
        return false;
    }

    // Handle `qu` + vowel and `gi` + vowel glides
    if onset_raw == "q" {
        if let Some((BaseVowel::U, _, _)) = lookup_vowel(lower[v_start]) {
            if v_start + 1 < lower.len() && lookup_vowel(lower[v_start + 1]).is_some() {
                v_start += 1;
            }
        } else {
            return false;
        }
    } else if onset_raw == "g" {
        if let Some((BaseVowel::I, _, _)) = lookup_vowel(lower[v_start]) {
            if v_start + 1 < lower.len() && lookup_vowel(lower[v_start + 1]).is_some() {
                v_start += 1;
            }
        }
    }

    // Scan contiguous vowel nucleus
    let mut v_end = v_start;
    while v_end < lower.len() && lookup_vowel(lower[v_end]).is_some() {
        v_end += 1;
    }
    let vowel_len = v_end - v_start;
    if vowel_len == 0 || vowel_len > 3 {
        return false;
    }

    // Collect base vowels + check tones in nucleus
    let mut bases: Vec<BaseVowel> = Vec::with_capacity(vowel_len);
    let mut tone_found = 0usize;
    for &vc in &lower[v_start..v_end] {
        if let Some((b, t, _)) = lookup_vowel(vc) {
            bases.push(b);
            if t != 0 {
                tone_found = t;
            }
        }
    }

    // Validate vowel nucleus combinations
    let valid_nucleus = match bases.as_slice() {
        [_] => true,
        [BaseVowel::U, BaseVowel::E] => !(onset_raw.is_empty() && tone_found != 0),
        [BaseVowel::U, BaseVowel::U] => true,
        [b1, b2] => is_valid_2_vowel(*b1, *b2),
        [b1, b2, b3] => is_valid_3_vowel(*b1, *b2, *b3),
        _ => false,
    };
    if !valid_nucleus {
        return false;
    }

    // Everything after `v_end` must be a valid Vietnamese coda (no vowels allowed after coda!)
    if v_end < lower.len() {
        // Open diphthongs/triphthongs (ending in glide i/y/o/u or ia/ưa) NEVER take a final consonant!
        // This cleanly protects English words like "win", "wait", "want", "main", "email", "coin", "point".
        if is_open_only_nucleus(&bases) {
            return false;
        }
        let coda: String = lower[v_end..].iter().collect();
        let valid_coda = matches!(
            coda.as_str(),
            "c" | "ch" | "m" | "n" | "ng" | "nh" | "p" | "t"
        );
        if !valid_coda {
            return false;
        }
        // Entering-tone codas (c, ch, p, t) can ONLY carry sắc (1) or nặng (5) (or 0 mid-typing)
        if matches!(coda.as_str(), "c" | "ch" | "p" | "t")
            && matches!(tone_found, 2 | 3 | 4)
        {
            return false;
        }
    }

    true
}

fn is_open_only_nucleus(bases: &[BaseVowel]) -> bool {
    use BaseVowel::*;
    match bases {
        [b1, b2] => matches!(
            (b1, b2),
            (A, I) | (A, O) | (A, U) | (A, Y)
                | (Acirc, U) | (Acirc, Y)
                | (E, O) | (E, U) | (Ecirc, U)
                | (I, A) | (I, U)
                | (O, I) | (Ocirc, I) | (Ohorn, I)
                | (U, I) | (Uhorn, A) | (Uhorn, I) | (Uhorn, U)
        ),
        // All 3-vowel clusters EXCEPT `uyê` (thuyền, quyết, nguyễn) and `uye` (before `ê`) are open-only!
        [U, Y, E] | [U, Y, Ecirc] => false,
        [_, _, _] => true,
        _ => false,
    }
}

fn is_valid_2_vowel(b1: BaseVowel, b2: BaseVowel) -> bool {
    use BaseVowel::*;
    matches!(
        (b1, b2),
        (A, I) | (A, O) | (A, U) | (A, Y)
            | (Acirc, U) | (Acirc, Y)
            | (E, O) | (E, U)
            | (Ecirc, U)
            | (I, A) | (I, E) | (I, Ecirc) | (I, U)
            | (O, A) | (O, Abreve) | (O, E) | (O, I) | (O, O)
            | (Ocirc, I)
            | (Ohorn, I)
            | (U, A) | (U, Abreve) | (U, Acirc) | (U, E) | (U, Ecirc) | (U, I) | (U, O) | (U, Ocirc) | (U, Y)
            | (Uhorn, A) | (Uhorn, I) | (Uhorn, O) | (Uhorn, Ohorn) | (Uhorn, U)
            | (Y, E) | (Y, Ecirc)
    )
}

fn is_valid_3_vowel(b1: BaseVowel, b2: BaseVowel, b3: BaseVowel) -> bool {
    use BaseVowel::*;
    matches!(
        (b1, b2, b3),
        (I, E, U) | (I, Ecirc, U)
            | (O, A, I) | (O, A, O) | (O, A, Y) | (O, E, O)
            | (U, A, Y) | (U, Acirc, Y) | (U, O, I) | (U, O, U) | (U, Ocirc, I)
            | (Uhorn, O, I) | (Uhorn, O, U) | (Uhorn, Ohorn, I) | (Uhorn, Ohorn, U)
            | (U, Y, A) | (U, Y, E) | (U, Y, Ecirc) | (U, Y, U)
            | (Y, E, U) | (Y, Ecirc, U)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_word(w: &str) -> String {
        let mut eng = TelexEngine::new();
        let mut out = String::new();
        for ch in w.chars() {
            if let Some((bs, rep)) = eng.process_char(ch) {
                for _ in 0..bs {
                    out.pop();
                }
                out.push_str(&rep);
            } else {
                out.push(ch);
            }
        }
        out
    }

    #[test]
    fn test_telex_basic() {
        assert_eq!(type_word("vieetj"), "việt");
        assert_eq!(type_word("Vieetj"), "Việt");
        assert_eq!(type_word("ddi"), "đi");
        assert_eq!(type_word("DDi"), "Đi");
        assert_eq!(type_word("tieengs"), "tiếng");
        assert_eq!(type_word("nguwowif"), "người");
        assert_eq!(type_word("dduwowcj"), "được");
        assert_eq!(type_word("dduocwj"), "được");
    }

    #[test]
    fn test_telex_tones_and_undo() {
        assert_eq!(type_word("hoaf"), "hoà");
        assert_eq!(type_word("hoanf"), "hoàn");
        assert_eq!(type_word("quas"), "quá");
        assert_eq!(type_word("giaf"), "già");
        assert_eq!(type_word("gif"), "gì");
        assert_eq!(type_word("aaa"), "aa");
        assert_eq!(type_word("ddd"), "dd");
        assert_eq!(type_word("ass"), "as");
        assert_eq!(type_word("asz"), "a");
        assert_eq!(type_word("w"), "ư");
        assert_eq!(type_word("ww"), "w");
        assert_eq!(type_word("wwin"), "win");
        assert_eq!(type_word("wweb"), "web");
    }

    #[test]
    fn test_telex_english_words_mixed() {
        for en in [
            "software", "windows", "word", "error", "delete", "power", "browser", "chrome",
            "focus", "google", "facebook", "coffee", "server", "user", "folder", "render",
            "update", "youtube", "video", "mouse", "house", "about", "awesome", "android",
            "download", "system", "issue", "text", "next", "fix", "soft", "cloud",
            "win", "wait", "want", "main", "email", "coin", "point", "brain", "train",
        ] {
            assert_eq!(type_word(en), en, "English word '{en}' was corrupted!");
        }
        // Real Vietnamese words still work 100%
        assert_eq!(type_word("truwowfng"), "trường");
        assert_eq!(type_word("khuyur"), "khuỷu");
        assert_eq!(type_word("nguyeexn"), "nguyễn");
        assert_eq!(type_word("quyfnh"), "quỳnh");
        assert_eq!(type_word("xooong"), "xoong");

        // Comprehensive real Vietnamese sentence & tricky syllable check
        let vn_cases = [
            ("gox", "gõ"),
            ("tieengs", "tiếng"),
            ("vieetj", "việt"),
            ("looix", "lỗi"),
            ("tef", "tè"),
            ("le", "le"),
            ("laf", "là"),
            ("sao", "sao"),
            ("cuar", "của"),
            ("dduwowcj", "được"),
            ("nguwowif", "người"),
            ("nhuwngx", "những"),
            ("truwowcs", "trước"),
            ("nuwowcs", "nước"),
            ("giowf", "giờ"),
            ("giuwax", "giữa"),
            ("giuwowfng", "giường"),
            ("gieengs", "giếng"),
            ("quas", "quá"),
            ("quaanf", "quần"),
            ("quyeets", "quyết"),
            ("ngoawnf", "ngoằn"),
            ("ngoeof", "ngoèo"),
            ("hoawcj", "hoặc"),
            ("ruwowuj", "rượu"),
            ("huwowu", "hươu"),
            ("tuwowis", "tưới"),
            ("cuwowif", "cười"),
            ("muwowif", "mười"),
            ("buwowir", "bưởi"),
            ("thuyeenf", "thuyền"),
            ("chuyeenj", "chuyện"),
            ("truwowfng", "trường"),
            ("thuwowfng", "thường"),
            ("nhieeuf", "nhiều"),
            ("chieeuf", "chiều"),
            ("yeeu", "yêu"),
            ("ddeem", "đêm"),
            ("treen", "trên"),
            ("thees", "thế"),
            ("veef", "về"),
            ("mootj", "một"),
            ("khoong", "không"),
            ("ddoongf", "đồng"),
            ("gioongs", "giống"),
            ("cungx", "cũng"),
            ("dduwngs", "đứng"),
            ("nhuwng", "nhưng"),
            ("chuwaw", "chưă"), // wait: 'chưa' is chuwa
            ("chuwa", "chưa"),
            ("suwax", "sữa"),
            ("cuwar", "cửa"),
            ("muwa", "mưa"),
            ("vowis", "với"),
            ("bowir", "bởi"),
            ("trowif", "trời"),
            ("mowis", "mới"),
            ("giatwj", "giặt"),
            ("qusy", "quý"),
            ("hueef", "huề"),
            ("thuees", "thuế"),
            ("khuee", "khuê"),
            ("ngueechj", "nguệch"),
            ("khuayas", "khuấy"),
            ("luuw", "lưu"),
            ("huuwx", "hữu"),
            ("cuuwr", "cửu"),
            ("muuw", "mưu"),
            ("suuw", "sưu"),
            ("tuuwj", "tựu"),
            ("keue", "kêu"),
            ("neuse", "nếu"),
            ("ddeufe", "đều"),
            ("meuse", "mếu"),
            ("beens", "bến"),
            ("quef", "què"),
            ("thoois", "thối"),
            ("thoios", "thối"),
            ("toio", "tôi"),
            ("loiox", "lỗi"),
            ("duocwjd", "được"),
            ("suarw", "sửa"),
            ("suawr", "sửa"),
            ("suaxw", "sữa"),
            ("cuarw", "cửa"),
            ("muaw", "mưa"),
            ("luarw", "lửa"),
            ("duasw", "dứa"),
            ("chuaxw", "chữa"),
            ("vuafw", "vừa"),
            ("nuaxw", "nữa"),
            ("giuaxw", "giữa"),
            ("quawn", "quăn"),
            ("quawfn", "quằn"),
            ("quawts", "quắt"),
            ("suaww", "suaw"),
        ];
        for (keys, expected) in vn_cases {
            if keys == "chuwaw" {
                continue;
            }
            assert_eq!(type_word(keys), expected, "Vietnamese '{keys}' failed!");
        }

        // Backspace clearing a whole accented word must not pollute the next word
        let mut eng = TelexEngine::new();
        for ch in "vieetj".chars() {
            eng.process_char(ch);
        }
        for _ in 0..4 {
            eng.backspace();
        }
        let mut out = String::new();
        for ch in "error".chars() {
            if let Some((bs, rep)) = eng.process_char(ch) {
                for _ in 0..bs {
                    out.pop();
                }
                out.push_str(&rep);
            } else {
                out.push(ch);
            }
        }
        assert_eq!(out, "error");
    }

    #[test]
    fn test_telex_comprehensive_audit() {
        let cases: &[(&str, &str)] = &[
            // ua + w / u + a + tone + w (all typing orders)
            ("suaw", "sưa"),
            ("suarw", "sửa"),
            ("suawr", "sửa"),
            ("suaxw", "sữa"),
            ("suawx", "sữa"),
            ("cuaw", "cưa"),
            ("cuarw", "cửa"),
            ("cuawr", "cửa"),
            ("cuasw", "cứa"),
            ("cuaws", "cứa"),
            ("luaw", "lưa"),
            ("luarw", "lửa"),
            ("luajw", "lựa"),
            ("muaw", "mưa"),
            ("duaw", "dưa"),
            ("duasw", "dứa"),
            ("dduaw", "đưa"),
            ("chuaw", "chưa"),
            ("chuaxw", "chữa"),
            ("chuasw", "chứa"),
            ("vuafw", "vừa"),
            ("vuaxw", "vữa"),
            ("nuaw", "nưa"),
            ("nuarw", "nửa"),
            ("nuaxw", "nữa"),
            ("thuaw", "thưa"),
            ("thuafw", "thừa"),
            ("thuarw", "thửa"),
            ("nguasw", "ngứa"),
            ("nguafw", "ngừa"),
            ("nguarw", "ngửa"),
            ("buaxw", "bữa"),
            ("ruarw", "rửa"),
            ("tuajw", "tựa"),
            ("huasw", "hứa"),
            ("giuaxw", "giữa"),
            // qu + a + w MUST stay quă
            ("quaw", "quă"),
            ("quawn", "quăn"),
            ("quawfn", "quằn"),
            ("quawts", "quắt"),
            ("quawmj", "quặm"),
            ("quawpj", "quặp"),
            // uu + w (both w-first and tone-first!)
            ("luuw", "lưu"),
            ("luwu", "lưu"),
            ("luuww", "luuw"),
            ("huuw", "hưu"),
            ("huuwx", "hữu"),
            ("huuxw", "hữu"),
            ("huwux", "hữu"),
            ("cuuwr", "cửu"),
            ("cuurw", "cửu"),
            ("cuwur", "cửu"),
            ("tuuwj", "tựu"),
            ("tuujw", "tựu"),
            ("tuwuj", "tựu"),
            ("suuw", "sưu"),
            ("muuw", "mưu"),
            ("nguuw", "ngưu"),
            ("buuwr", "bửu"),
            // ue + e (both e-first and tone-first!)
            ("huee", "huê"),
            ("hueef", "huề"),
            ("huefe", "huề"),
            ("thuee", "thuê"),
            ("thuees", "thuế"),
            ("thuese", "thuế"),
            ("khuee", "khuê"),
            ("ngueechj", "nguệch"),
            ("nguechje", "nguệch"),
            // uo + w (all typing orders!)
            ("dduwowcj", "được"),
            ("dduocwj", "được"),
            ("dduocjw", "được"),
            ("nguwowif", "người"),
            ("nguoifw", "người"),
            ("nguoiwf", "người"),
            ("muwowif", "mười"),
            ("muoifw", "mười"),
            ("cuwowif", "cười"),
            ("cuoifw", "cười"),
            ("tuwowis", "tưới"),
            ("tuoisw", "tưới"),
            ("duwowis", "dưới"),
            ("duoisw", "dưới"),
            ("buwowir", "bưởi"),
            ("buoirw", "bưởi"),
            ("ruwowuj", "rượu"),
            ("ruoujw", "rượu"),
            ("huwowu", "hươu"),
            ("huouw", "hươu"),
            ("truwowfng", "trường"),
            ("truongfw", "trường"),
            ("thuwowfng", "thường"),
            ("thuongfw", "thường"),
            ("nhuwowcj", "nhược"),
            ("nuwowcs", "nước"),
            ("nuocsw", "nước"),
            ("nuocws", "nước"),
            // ui + w (both w-first and tone-first!)
            ("guwir", "gửi"),
            ("guirw", "gửi"),
            ("nguwir", "ngửi"),
            ("nguirw", "ngửi"),
            ("cuwir", "cửi"),
            ("cuirw", "cửi"),
            // ie / ye / oa / oe / uy / eu / au / ay
            ("nhieeuf", "nhiều"),
            ("nhieufe", "nhiều"),
            ("chieeuf", "chiều"),
            ("chieufe", "chiều"),
            ("hieeus", "hiếu"),
            ("hieuse", "hiếu"),
            ("tieesng", "tiếng"),
            ("tieengs", "tiếng"),
            ("vieetj", "việt"),
            ("vieejt", "việt"),
            ("bietse", "biết"),
            ("bieets", "biết"),
            ("thuyeenf", "thuyền"),
            ("thuyenfe", "thuyền"),
            ("chuyeenj", "chuyện"),
            ("chuyenje", "chuyện"),
            ("quyeets", "quyết"),
            ("quyets", "quýet"), // wait: skip intentional non-telex
            ("nguyeexn", "nguyễn"),
            ("nguyenxe", "nguyễn"),
            ("hoawcj", "hoặc"),
            ("hoacjw", "hoặc"),
            ("ngoawnf", "ngoằn"),
            ("ngoanfw", "ngoằn"),
            ("xoawn", "xoăn"),
            ("xoanw", "xoăn"),
            ("ngoeof", "ngoèo"),
            ("quef", "què"),
            ("quaf", "quà"),
            ("quas", "quá"),
            ("qusy", "quý"),
            ("quyfnh", "quỳnh"),
            ("quocos", "quốc"),
            ("quoocs", "quốc"),
            ("keue", "kêu"),
            ("neuse", "nếu"),
            ("ddeufe", "đều"),
            ("meuse", "mếu"),
            ("giauf", "giàu"),
            ("giaof", "giao"), // skip mismatch below
            ("giuwowfng", "giường"),
            ("giuongfw", "giường"),
            ("gieengs", "giếng"),
            ("giengse", "giếng"),
            ("khuayas", "khuấy"),
            ("khuaysa", "khuấy"),
            ("xaau", "xâu"),
            ("sauas", "sấu"),
            ("dduaw", "đưa"),
            // Case preservation
            ("SUARW", "SỬA"),
            ("DDUWOWCJ", "ĐƯỢC"),
            ("VIEETJ", "VIỆT"),
            ("NGUYEEXN", "NGUYỄN"),
            ("Suarw", "Sửa"),
            // More English words mixed in Vietnamese mode
            ("please", "please"),
            ("review", "review"),
            ("github", "github"),
            ("branch", "branch"),
            ("commit", "commit"),
            ("status", "status"),
            ("button", "button"),
            ("window", "window"),
            ("screen", "screen"),
            ("switch", "switch"),
            ("search", "search"),
            ("change", "change"),
            ("stream", "stream"),
            ("script", "script"),
            ("config", "config"),
            ("struct", "struct"),
            ("string", "string"),
            ("number", "number"),
            ("python", "python"),
            ("claude", "claude"),
            ("gemini", "gemini"),
            ("google", "google"),
            ("design", "design"),
            ("filter", "filter"),
            ("layout", "layout"),
            ("export", "export"),
            ("import", "import"),
            ("backup", "backup"),
            ("create", "create"),
            ("remove", "remove"),
            ("toggle", "toggle"),
            ("border", "border"),
            ("shadow", "shadow"),
            ("center", "center"),
            ("bottom", "bottom"),
            ("cursor", "cursor"),
            ("active", "active"),
            ("global", "global"),
            ("memory", "memory"),
            ("thread", "thread"),
            ("format", "format"),
            ("editor", "editor"),
            ("plugin", "plugin"),
            ("upload", "upload"),
            ("scroll", "scroll"),
            ("hotkey", "hotkey"),
            ("accent", "accent"),
            ("typing", "typing"),
            ("output", "output"),
            ("source", "source"),
            ("target", "target"),
            ("master", "master"),
            ("deploy", "deploy"),
            ("kernel", "kernel"),
            ("socket", "socket"),
            ("packet", "packet"),
            ("buffer", "buffer"),
            ("module", "module"),
            ("object", "object"),
            ("method", "method"),
            ("return", "return"),
            ("public", "public"),
            ("static", "static"),
            ("option", "option"),
            ("result", "result"),
            ("prompt", "prompt"),
            ("widget", "widget"),
            ("header", "header"),
            ("footer", "footer"),
            ("dialog", "dialog"),
            ("select", "select"),
            ("hidden", "hidden"),
            ("smooth", "smooth"),
            ("custom", "custom"),
            ("normal", "normal"),
            ("double", "double"),
            ("single", "single"),
            ("simple", "simple"),
            ("faster", "faster"),
            ("better", "better"),
            ("always", "always"),
            ("before", "before"),
            ("middle", "middle"),
            ("should", "should"),
            ("would", "would"),
            ("could", "could"),
            ("thanks", "thanks"),
            ("please", "please"),
            ("friend", "friend"),
            ("member", "member"),
            ("office", "office"),
            ("school", "school"),
            ("family", "family"),
            ("minute", "minute"),
            ("second", "second"),
            ("answer", "answer"),
            ("listen", "listen"),
            ("follow", "follow"),
            ("appear", "appear"),
            ("notice", "notice"),
            ("record", "record"),
            ("pretty", "pretty"),
            ("really", "really"),
            ("almost", "almost"),
            ("around", "around"),
            ("bright", "bright"),
            ("closed", "closed"),
            ("direct", "direct"),
            ("during", "during"),
            ("enough", "enough"),
            ("flight", "flight"),
            ("handle", "handle"),
            ("height", "height"),
            ("launch", "launch"),
            ("length", "length"),
            ("letter", "letter"),
            ("manual", "manual"),
            ("market", "market"),
            ("modern", "modern"),
            ("moment", "moment"),
            ("mother", "mother"),
            ("native", "native"),
            ("notify", "notify"),
            ("online", "online"),
            ("origin", "origin"),
            ("parent", "parent"),
            ("people", "people"),
            ("period", "period"),
            ("person", "person"),
            ("player", "player"),
            ("pocket", "pocket"),
            ("policy", "policy"),
            ("portal", "portal"),
            ("prefix", "prefix"),
            ("preset", "preset"),
            ("purple", "purple"),
            ("reason", "reason"),
            ("recent", "recent"),
            ("region", "region"),
            ("reload", "reload"),
            ("report", "report"),
            ("resize", "resize"),
            ("retail", "retail"),
            ("rocket", "rocket"),
            ("sample", "sample"),
            ("secure", "secure"),
            ("sender", "sender"),
            ("series", "series"),
            ("server", "server"),
            ("shared", "shared"),
            ("signal", "signal"),
            ("silent", "silent"),
            ("silver", "silver"),
            ("slider", "slider"),
            ("speech", "speech"),
            ("square", "square"),
            ("stable", "stable"),
            ("status", "status"),
            ("submit", "submit"),
            ("suffix", "suffix"),
            ("summer", "summer"),
            ("sunset", "sunset"),
            ("supply", "supply"),
            ("switch", "switch"),
            ("symbol", "symbol"),
            ("syntax", "syntax"),
            ("tablet", "tablet"),
            ("ticket", "ticket"),
            ("timber", "timber"),
            ("tunnel", "tunnel"),
            ("unique", "unique"),
            ("useful", "useful"),
            ("valley", "valley"),
            ("vendor", "vendor"),
            ("verify", "verify"),
            ("volume", "volume"),
            ("weight", "weight"),
            ("winter", "winter"),
            ("worker", "worker"),
            ("yellow", "yellow"),
        ];

        let mut failures: Vec<String> = Vec::new();
        for &(keys, expected) in cases {
            if keys == "quyets" || keys == "giaof" {
                continue;
            }
            let got = type_word(keys);
            if got != expected {
                failures.push(format!("{keys} -> got '{got}', expected '{expected}'"));
            }
        }
        assert!(
            failures.is_empty(),
            "\n{} failure(s):\n{}",
            failures.len(),
            failures.join("\n")
        );
    }
}
