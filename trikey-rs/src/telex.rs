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
    standalone_w_idx: Option<usize>,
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
            standalone_w_idx: None,
        }
    }

    pub fn reset(&mut self) {
        self.word.clear();
        self.standalone_w_idx = None;
    }

    pub fn backspace(&mut self) {
        self.word.pop();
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
        let low = ch.to_ascii_lowercase();
        let mut chars = self.word.clone();
        let mut transformed = false;

        // 1. dd -> đ
        if low == 'd' && !chars.is_empty() {
            transformed = Self::try_dd(&mut chars, ch);
        }

        // 2. aa -> â, ee -> ê, oo -> ô
        if !transformed && matches!(low, 'a' | 'e' | 'o') && !chars.is_empty() {
            transformed = Self::try_circumflex(&mut chars, low, ch);
        }

        // 3. w -> ă, ơ, ư, ươ (or undo standalone w -> w)
        if !transformed && low == 'w' {
            if let Some(sw_idx) = self.standalone_w_idx {
                if sw_idx < chars.len() && matches!(lookup_vowel(chars[sw_idx]), Some((BaseVowel::Uhorn, _, _))) {
                    chars[sw_idx] = raw_ch_for_uhorn(chars[sw_idx], ch);
                    self.standalone_w_idx = None;
                    transformed = true;
                }
            }
            if !transformed {
                let before_len = chars.len();
                transformed = Self::try_w(&mut chars, ch);
                if transformed && chars.len() == before_len + 1 {
                    if let Some((BaseVowel::Uhorn, _, _)) = lookup_vowel(*chars.last().unwrap()) {
                        self.standalone_w_idx = Some(chars.len() - 1);
                    }
                }
            }
        }

        // 4. Tone marks (s, f, r, x, j, z)
        if !transformed && matches!(low, 's' | 'f' | 'r' | 'x' | 'j' | 'z') && !chars.is_empty() {
            let tone = match low {
                's' => 1,
                'f' => 2,
                'r' => 3,
                'x' => 4,
                'j' => 5,
                _ => 0,
            };
            transformed = Self::try_tone(&mut chars, tone, ch);
        }

        if !transformed {
            chars.push(ch);
            Self::rebalance_tone(&mut chars);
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
        for i in (0..chars.len()).rev() {
            let c = chars[i];
            if c == 'd' || c == 'D' {
                chars[i] = if c.is_uppercase() { 'Đ' } else { 'đ' };
                return true;
            }
            if c == 'đ' || c == 'Đ' {
                chars[i] = if c.is_uppercase() { 'D' } else { 'd' };
                chars.push(raw_ch);
                return true;
            }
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
        let (cur_idx, cur_tone) = Self::current_tone(chars, &v_indices);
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
}
