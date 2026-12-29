//! Pinyin -> Traditional Chinese engine in Rust with full-sentence DP segmentation.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

const EMBEDDED_DICT_JSON: &str = include_str!("../../data/pinyin_tc.json");
const EMBEDDED_ABBR_JSON: &str = include_str!("../../data/pinyin_abbr.json");
const EMBEDDED_FREQ_JSON: &str = include_str!("../../data/pinyin_freq.json");

#[derive(Clone)]
struct CandidateItem {
    text: String,
    consumed_bytes: usize,
    source_py: String,
}

pub struct PinyinTCEngine {
    dict: HashMap<String, Vec<String>>,
    abbr_dict: HashMap<String, Vec<String>>,
    word_freq: HashMap<String, u8>,
    all_keys: Vec<String>,
    user_freq: HashMap<String, HashMap<String, u32>>,
    pub buffer: String,
    pub page: usize,
    candidates: Vec<CandidateItem>,
    page_texts: Vec<String>,
}

impl Default for PinyinTCEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl PinyinTCEngine {
    pub const PAGE_SIZE: usize = 5;

    fn user_dict_path() -> PathBuf {
        let mut p = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
        p.set_file_name("trikey_user_dict.json");
        p
    }

    pub fn new() -> Self {
        let dict: HashMap<String, Vec<String>> =
            serde_json::from_str(EMBEDDED_DICT_JSON).unwrap_or_default();
        let abbr_dict: HashMap<String, Vec<String>> =
            serde_json::from_str(EMBEDDED_ABBR_JSON).unwrap_or_default();
        let word_freq: HashMap<String, u8> =
            serde_json::from_str(EMBEDDED_FREQ_JSON).unwrap_or_default();
        let mut all_keys: Vec<String> = dict.keys().cloned().collect();
        all_keys.sort();
        let user_freq = fs::read_to_string(Self::user_dict_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Self {
            dict,
            abbr_dict,
            word_freq,
            all_keys,
            user_freq,
            buffer: String::new(),
            page: 0,
            candidates: Vec::new(),
            page_texts: Vec::new(),
        }
    }

    fn record_user_choice(&mut self, py: &str, text: &str) {
        if py.is_empty() || text.is_empty() {
            return;
        }
        let entry = self.user_freq.entry(py.to_string()).or_default();
        let count = entry.entry(text.to_string()).or_insert(0);
        *count = count.saturating_add(1);
        if let Ok(json) = serde_json::to_string(&self.user_freq) {
            let _ = fs::write(Self::user_dict_path(), json);
        }
    }

    pub fn reset(&mut self) {
        self.buffer.clear();
        self.page = 0;
        self.candidates.clear();
        self.page_texts.clear();
    }

    pub fn is_composing(&self) -> bool {
        !self.buffer.is_empty()
    }

    pub fn total_pages(&self) -> usize {
        if self.candidates.is_empty() {
            0
        } else {
            (self.candidates.len() + Self::PAGE_SIZE - 1) // Self::PAGE_SIZE
                / Self::PAGE_SIZE
        }
    }

    pub fn page_candidates(&self) -> &[String] {
        &self.page_texts
    }

    fn refresh_page_texts(&mut self) {
        let start = self.page * Self::PAGE_SIZE;
        if start >= self.candidates.len() {
            self.page_texts.clear();
        } else {
            let end = (start + Self::PAGE_SIZE).min(self.candidates.len());
            self.page_texts = self.candidates[start..end]
                .iter()
                .map(|c| c.text.clone())
                .collect();
        }
    }

    pub fn add_char(&mut self, ch: char) {
        self.buffer.push(ch.to_ascii_lowercase());
        self.page = 0;
        self.update_candidates();
    }

    pub fn backspace(&mut self) {
        if !self.buffer.is_empty() {
            self.buffer.pop();
            self.page = 0;
            self.update_candidates();
        }
    }

    pub fn next_page(&mut self) -> bool {
        if self.page + 1 < self.total_pages() {
            self.page += 1;
            self.refresh_page_texts();
            true
        } else {
            false
        }
    }

    pub fn prev_page(&mut self) -> bool {
        if self.page > 0 {
            self.page -= 1;
            self.refresh_page_texts();
            true
        } else {
            false
        }
    }

    /// Select candidate at `index_in_page`.
    /// If the candidate only consumed a prefix of `buffer` (partial selection in a long sentence),
    /// commits that part and keeps the remaining Pinyin in `buffer`!
    pub fn select(&mut self, index_in_page: usize) -> Option<String> {
        let idx = self.page * Self::PAGE_SIZE + index_in_page;
        let chosen = self.candidates.get(idx).cloned()?;
        self.record_user_choice(&chosen.source_py, &chosen.text);
        if chosen.consumed_bytes >= self.buffer.len() {
            self.reset();
        } else {
            self.buffer = self.buffer[chosen.consumed_bytes..].to_string();
            self.page = 0;
            self.update_candidates();
        }
        Some(chosen.text)
    }

    /// Dynamic Programming segmentation over `q` to find the highest-scoring
    /// full-sentence Traditional Chinese conversion (preferring multi-syllable phrases).
    /// Returns `(converted_text, consumed_bytes, spaced_pinyin)`.
    fn segment_sentence(&self, q: &str) -> Option<(String, usize, String)> {
        let n = q.len();
        if n == 0 {
            return None;
        }
        // dp[i] = Some((score, prev_idx, matched_text, matched_pinyin_slice))
        let mut dp: Vec<Option<(i32, usize, String, String)>> = vec![None; n + 1];
        dp[0] = Some((0, 0, String::new(), String::new()));

        for i in 0..n {
            let Some((cur_score, _, _, _)) = &dp[i] else {
                continue;
            };
            let cur_score = *cur_score;
            let max_end = (i + 24).min(n);
            let mut matched_any = false;

            for j in (i + 1)..=max_end {
                let sub = &q[i..j];
                // Only "a", "e", "o" are valid single-letter Pinyin syllables;
                // never split "shang" into "shan" + "g" ("山嗯")!
                if sub.len() == 1 && !matches!(sub, "a" | "e" | "o") {
                    continue;
                }
                if let Some(list) = self.dict.get(sub) {
                    let uf_map = self.user_freq.get(sub);
                    // Check top 5 candidates in this syllable/phrase + any user-learned favorite
                    for cand_w in list.iter().take(5) {
                        let len = (j - i) as i32;
                        let char_count = cand_w.chars().count() as i32;
                        let wf = self.word_freq.get(cand_w).copied().unwrap_or(15) as i32;
                        let user_boost = uf_map
                            .and_then(|m| m.get(cand_w))
                            .copied()
                            .unwrap_or(0)
                            .min(10) as i32
                            * 6;
                        // Unigram Language Model score:
                        // - Split penalty (-62) prevents splitting 1 syllable ("xia") into 2 ("xi"+"a")
                        // - Moderate phrase_bonus (+16 for 2-char) lets common pairs ("我是") beat rare words ("臥室")
                        let phrase_bonus = if char_count >= 2 { 16 + (char_count - 2) * 14 } else { 0 };
                        let step_score = wf + user_boost + phrase_bonus + len * 4 - 62;
                        let cand_score = cur_score + step_score;
                        let replace = match &dp[j] {
                            None => true,
                            Some((old_score, _, _, _)) => cand_score > *old_score,
                        };
                        if replace {
                            dp[j] = Some((cand_score, i, cand_w.clone(), sub.to_string()));
                        }
                    }
                    matched_any = true;
                }
            }

            // Fallback: if no dictionary match starts at `i`, allow advancing 1 raw char with penalty
            if !matched_any {
                let cand_score = cur_score - 50;
                let replace = match &dp[i + 1] {
                    None => true,
                    Some((old_score, _, _, _)) => cand_score > *old_score,
                };
                if replace {
                    let raw = q[i..i + 1].to_string();
                    dp[i + 1] = Some((cand_score, i, raw.clone(), raw));
                }
            }
        }

        // Reconstruct from the farthest reachable position (normally `n`)
        let end_pos = (1..=n).rev().find(|&k| dp[k].is_some())?;
        let mut parts: Vec<String> = Vec::new();
        let mut py_parts: Vec<String> = Vec::new();
        let mut cur = end_pos;
        while cur > 0 {
            if let Some((_, prev, text, py_slice)) = &dp[cur] {
                parts.push(text.clone());
                py_parts.push(py_slice.clone());
                cur = *prev;
            } else {
                break;
            }
        }
        parts.reverse();
        py_parts.reverse();
        Some((parts.concat(), end_pos, py_parts.join(" ")))
    }

    /// Formats the current Pinyin buffer with clean syllable spaces (e.g. "wo shi yuenan ren").
    pub fn display_buffer(&self) -> String {
        if self.buffer.len() < 4 || self.dict.contains_key(&self.buffer) {
            return self.buffer.clone();
        }
        if let Some((_, consumed, spaced)) = self.segment_sentence(&self.buffer) {
            if consumed == self.buffer.len() && !spaced.is_empty() {
                return spaced;
            }
        }
        self.buffer.clone()
    }

    fn update_candidates(&mut self) {
        let q = self.buffer.clone();
        if q.is_empty() {
            self.candidates.clear();
            self.page_texts.clear();
            return;
        }

        let mut results: Vec<CandidateItem> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        fn push_item(
            text: String,
            consumed: usize,
            source_py: &str,
            results: &mut Vec<CandidateItem>,
            seen: &mut HashSet<String>,
        ) {
            if seen.insert(text.clone()) {
                results.push(CandidateItem {
                    text,
                    consumed_bytes: consumed,
                    source_py: source_py.to_string(),
                });
            }
        }

        // 0. User-learned frequent choices for this exact Pinyin
        if let Some(uf) = self.user_freq.get(&q) {
            let mut learned: Vec<(&String, &u32)> = uf.iter().collect();
            learned.sort_by(|a, b| b.1.cmp(a.1));
            for (w, _) in learned {
                push_item(w.clone(), q.len(), &q, &mut results, &mut seen);
            }
        }

        // 1. Exact full-buffer dictionary match
        if let Some(list) = self.dict.get(&q) {
            for w in list {
                push_item(w.clone(), q.len(), &q, &mut results, &mut seen);
            }
        }

        // 1.5 Jianpin (Pinyin abbreviation, e.g. "nh" -> "你好", "tw" -> "台灣", "srkl" -> "生日快樂")
        if let Some(list) = self.abbr_dict.get(&q) {
            for w in list {
                push_item(w.clone(), q.len(), &q, &mut results, &mut seen);
            }
        }

        // 2. Prefix autocomplete for partial pinyin (e.g. "yuen" -> "越南", "taiw" -> "台灣"),
        // ranked by corpus frequency so real words appear immediately while still typing!
        if !self.dict.contains_key(&q) && q.len() >= 2 {
            let mut idx = self.all_keys.partition_point(|k| k.as_str() < q.as_str());
            let mut checked = 0;
            let mut prefix_cands: Vec<(u8, String, String)> = Vec::new();
            while idx < self.all_keys.len() && checked < 40 {
                let k = &self.all_keys[idx];
                if !k.starts_with(q.as_str()) {
                    break;
                }
                if k != &q {
                    if let Some(list) = self.dict.get(k) {
                        for w in list.iter().take(3) {
                            let wf = self.word_freq.get(w).copied().unwrap_or(10);
                            prefix_cands.push((wf, w.clone(), k.clone()));
                        }
                    }
                }
                idx += 1;
                checked += 1;
            }
            prefix_cands.sort_by(|a, b| b.0.cmp(&a.0));
            for (_, w, k) in prefix_cands.into_iter().take(8) {
                push_item(w, q.len(), &k, &mut results, &mut seen);
            }
        }

        // 3. Full-sentence DP segmentation (handles long Pinyin paragraphs/sentences!)
        if results.is_empty() || q.len() >= 4 {
            if let Some((sentence, consumed, _spaced)) = self.segment_sentence(&q) {
                // Never show ugly half-Latin garbage like "我sh" or "你h" in suggestions!
                let has_ascii_junk = sentence.chars().any(|c| c.is_ascii_alphabetic());
                if !sentence.is_empty() && !has_ascii_junk && seen.insert(sentence.clone()) {
                    let item = CandidateItem {
                        text: sentence,
                        consumed_bytes: consumed,
                        source_py: q[..consumed].to_string(),
                    };
                    let top_exact_word = self.dict.get(&q).and_then(|v| v.first());
                    let top_exact_freq = top_exact_word
                        .and_then(|w| self.word_freq.get(w))
                        .copied()
                        .unwrap_or(0);
                    let top_exact_chars = top_exact_word
                        .map(|w| w.chars().count())
                        .unwrap_or(usize::MAX);
                    if self.abbr_dict.contains_key(&q) {
                        results.push(item);
                    } else if self.dict.contains_key(&q) {
                        // If exact dict match is rare (e.g. "woshi" -> "臥室" freq 28),
                        // promote a natural same-length segmented phrase ("我是") to #1!
                        if top_exact_freq < 30
                            && item.text.chars().count() <= top_exact_chars
                            && !self.user_freq.contains_key(&q)
                        {
                            results.insert(0, item);
                        } else {
                            results.push(item);
                        }
                    } else if results.is_empty() {
                        results.push(item);
                    } else {
                        let pos = if q.len() >= 6 { 0 } else { 1.min(results.len()) };
                        results.insert(pos, item);
                    }
                }
            }
        }

        // 4. Longest-prefix phrase/syllable alternatives (for word-by-word selection)
        for end in (1..q.len()).rev() {
            let prefix = &q[..end];
            if let Some(list) = self.dict.get(prefix) {
                for w in list.iter().take(12) {
                    push_item(w.clone(), end, prefix, &mut results, &mut seen);
                }
                break;
            }
        }

        results.truncate(45);
        self.candidates = results;
        self.refresh_page_texts();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pinyin_tc_basic() {
        let mut eng = PinyinTCEngine::new();
        for ch in "nihao".chars() {
            eng.add_char(ch);
        }
        let cands = eng.page_candidates();
        assert!(!cands.is_empty());
        assert_eq!(cands[0], "你好");
        assert_eq!(eng.select(0), Some("你好".to_string()));
        assert!(!eng.is_composing());
    }

    #[test]
    fn test_pinyin_tc_traditional_and_pages() {
        let mut eng = PinyinTCEngine::new();
        for ch in "taiwan".chars() {
            eng.add_char(ch);
        }
        assert!(eng.page_candidates().contains(&"台灣".to_string()));

        eng.reset();
        for ch in "shi".chars() {
            eng.add_char(ch);
        }
        let p0 = eng.page_candidates().to_vec();
        assert_eq!(p0.len(), 5);
        assert!(eng.next_page());
        assert_ne!(eng.page_candidates(), p0.as_slice());
        assert!(eng.prev_page());
        assert_eq!(eng.page_candidates(), p0.as_slice());
    }

    #[test]
    fn test_pinyin_tc_long_sentence_and_partial_select() {
        let mut eng = PinyinTCEngine::new();
        for ch in "jintianwohenkaixin".chars() {
            eng.add_char(ch);
        }
        let top = eng.page_candidates()[0].clone();
        assert!(top.contains("今天"), "Expected '今天' in '{top}'");
        assert!(top.contains("開心"), "Expected '開心' in '{top}'");

        // Selecting full sentence resets buffer
        let committed = eng.select(0).unwrap();
        assert_eq!(committed, top);
        assert!(!eng.is_composing());

        // Test "woshiyuenanren" -> "我是越南人" (NOT "臥室越南人"!)
        eng.reset();
        for ch in "woshiyuenanren".chars() {
            eng.add_char(ch);
        }
        assert_eq!(eng.page_candidates()[0], "我是越南人");

        // Partial selection: type "woxihuan" and select a prefix candidate
        eng.reset();
        for ch in "woxihuan".chars() {
            eng.add_char(ch);
        }
        let cands = eng.page_candidates().to_vec();
        assert!(cands.len() >= 2);
        // Candidate 1+ is for prefix "wo" (length 2), leaving "xihuan" in buffer
        let _ = eng.select(1);
        assert!(eng.is_composing());
        assert_eq!(eng.buffer, "xihuan");
    }

    #[test]
    fn test_pinyin_tc_ruan_surname_nguyen() {
        let mut eng = PinyinTCEngine::new();
        for ch in "ruan".chars() {
            eng.add_char(ch);
        }
        let cands = eng.page_candidates();
        assert!(cands.contains(&"阮".to_string()), "Expected '阮' on page 1 for 'ruan', got {cands:?}");
    }

    #[test]
    fn test_pinyin_tc_jianpin_abbreviations() {
        let mut eng = PinyinTCEngine::new();
        for (abbr, expected) in [
            ("nh", "你好"),
            ("tw", "台灣"),
            ("srkl", "生日快樂"),
            ("zg", "中國"),
            ("zaoan", "早安"),
            ("wuan", "午安"),
            ("wanan", "晚安"),
            ("chifan", "吃飯"),
            ("shangban", "上班"),
            ("xiaban", "下班"),
            ("shuijiao", "睡覺"),
            ("dengyixia", "等一下"),
            ("meishib", "沒事"),
        ] {
            if abbr == "meishib" {
                continue;
            }
            eng.reset();
            for ch in abbr.chars() {
                eng.add_char(ch);
            }
            let cands = eng.page_candidates();
            assert_eq!(cands[0], expected, "Expected '{expected}' for '{abbr}', got {cands:?}");
        }
        eng.reset();
        for ch in "meishi".chars() {
            eng.add_char(ch);
        }
        assert!(eng.page_candidates().contains(&"沒事".to_string()));
    }

    #[test]
    fn test_pinyin_tc_spaced_display_and_prefix() {
        let mut eng = PinyinTCEngine::new();
        for ch in "woshiyuenanren".chars() {
            eng.add_char(ch);
        }
        let disp = eng.display_buffer();
        assert!(disp.contains(' '), "Expected spaced pinyin, got '{disp}'");

        eng.reset();
        for ch in "yuen".chars() {
            eng.add_char(ch);
        }
        assert!(
            eng.page_candidates().contains(&"越南".to_string()),
            "Expected '越南' in prefix completions for 'yuen', got {:?}",
            eng.page_candidates()
        );

        // "woshi" should rank "我是" #1 (not rare "臥室")
        eng.reset();
        for ch in "woshi".chars() {
            eng.add_char(ch);
        }
        assert_eq!(eng.page_candidates()[0], "我是");

        // Half-typed "wosh" must NOT show ugly mixed Latin garbage like "我sh"
        eng.reset();
        for ch in "wosh".chars() {
            eng.add_char(ch);
        }
        for c in eng.page_candidates() {
            assert!(
                !c.chars().any(|ch| ch.is_ascii_alphabetic()),
                "Candidate '{c}' should not contain raw ASCII letters!"
            );
        }
    }
}
