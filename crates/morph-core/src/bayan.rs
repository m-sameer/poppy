//! Pure-Rust front-end, specialist ensemble fusion, MSA phonemizer, and 24 kHz WAV DSP for
//! **Bayan Arabic TTS** (`https://github.com/Amawawdeh/bayan-arabic-tts`, Apache-2.0).
//!
//! Zero network I/O, zero OS audio/UI calls. The native macOS & Android shells run ONNX Runtime
//! over the 4 Bayan specialist ONNX models (`catt_eo.onnx`, `catt_ed_encoder.onnx` +
//! `catt_ed_decoder.onnx`, `rawi_ensemble.onnx`, and `tiny-voca.onnx`) downloaded on demand,
//! delegating all Arabic grapheme alignment, 6-window phonetic voting, MSA grammar/pausal rules,
//! Tiny-Voca phonemization, PM2/SM3 acoustic guards, and PCM WAV synthesis here.

use std::collections::{BTreeSet, HashMap};

use serde::Deserialize;
use unicode_normalization::UnicodeNormalization;

use crate::schema::MorphError;

const FATHA: char = '\u{064E}';
const DAMMA: char = '\u{064F}';
const KASRA: char = '\u{0650}';
const SUKUN: char = '\u{0652}';
const SHADDA: char = '\u{0651}';
const FATHATAN: char = '\u{064B}';
const DAMMATAN: char = '\u{064C}';
const KASRATAN: char = '\u{064D}';
const DAGGER: char = '\u{0670}';

/// CATT Buckwalter-ordered character inventory (`catt.py` / `catt_ed.py`), starting at ID 3 (`' '`).
const CATT_CHARS: &str = " شؤءذإأاضعحصطىظبدفغهجكلمنةقرستثوخيزآئ";

/// CATT 18-class tag table (`catt.py` / `catt_ed.py`).
const CATT_TAGS: [&str; 18] = [
    "", "", "", "", "ُّ", "ٌّ", "َّ", "ًّ", "ِّ", "ٍّ", "ً", "ٍ", "ٌ", "َ", "ِ", "ْ", "ُ", "ّ",
];

/// Tiny-Voca symbol table (`tiny/code/text.py` — append-only, exact checkpoint order).
const TINY_SYMBOLS: &[&str] = &[
    "<pad>", "<bos>", "<eos>", "<sp>", "<unk>", // 0..5 specials
    ",", ".", "?", "!", ";", ":", "…", // 5..12 punctuation
    // 29 sorted consonants (`sorted(set(CONS.values()) | {"lˤ"})`):
    "b", "d", "dʒ", "dˤ", "f", "h", "j", "k", "l", "lˤ", "m", "n", "q", "r", "s", "sˤ", "t", "tˤ",
    "w", "x", "z", "ð", "ðˤ", "ħ", "ɣ", "ʃ", "ʔ", "ʕ", "θ",
    // 8 vowels (`VOWELS` in `arabic_frontend.py`):
    "a", "i", "u", "aː", "iː", "uː", "ɑ", "ɑː",
];

const SAMPLE_RATE: u32 = 24_000;

#[inline]
fn is_mark(ch: char) -> bool {
    matches!(
        ch,
        FATHA | DAMMA | KASRA | SUKUN | SHADDA | FATHATAN | DAMMATAN | KASRATAN | DAGGER
    )
}

#[inline]
fn is_vocalic(ch: char) -> bool {
    matches!(
        ch,
        FATHA | DAMMA | KASRA | SUKUN | FATHATAN | DAMMATAN | KASRATAN
    )
}

#[inline]
fn is_arabic_word_letter(ch: char) -> bool {
    ch == 'ٱ' || (('ء'..='غ').contains(&ch) || ('ف'..='ي').contains(&ch))
}

#[inline]
fn is_sun(ch: char) -> bool {
    matches!(
        ch,
        'ت' | 'ث' | 'د' | 'ذ' | 'ر' | 'ز' | 'س' | 'ش' | 'ص' | 'ض' | 'ط' | 'ظ' | 'ل' | 'ن'
    )
}

/// NFC normalize expanding presentation forms `U+FB50..U+FDFF`, `U+FE70..U+FEFC`.
pub fn normalize_bayan_unicode(text: &str) -> String {
    let mut expanded = String::with_capacity(text.len());
    for ch in text.chars() {
        let cp = ch as u32;
        if (0xFB50..=0xFDFF).contains(&cp) || (0xFE70..=0xFEFC).contains(&cp) {
            expanded.extend(ch.nfkc());
        } else {
            expanded.push(ch);
        }
    }
    expanded.nfc().collect()
}

/// Strip all harakat + dagger alif (`bayan/text.py::bare`).
pub fn bare_arabic(text: &str) -> String {
    normalize_bayan_unicode(text)
        .chars()
        .filter(|&c| !is_mark(c) && c != 'ـ')
        .collect()
}

// ============================================================================
// 0. Number & Acronym Expansion (`bayan/tiny/code/numbers.py`)
// ============================================================================

const ONES: [&str; 10] = [
    "صفر",
    "واحد",
    "اثنان",
    "ثلاثة",
    "أربعة",
    "خمسة",
    "ستة",
    "سبعة",
    "ثمانية",
    "تسعة",
];
const TEENS: [&str; 10] = [
    "عشرة",
    "أحد عشر",
    "اثنا عشر",
    "ثلاثة عشر",
    "أربعة عشر",
    "خمسة عشر",
    "ستة عشر",
    "سبعة عشر",
    "ثمانية عشر",
    "تسعة عشر",
];
const TENS: [&str; 10] = [
    "",
    "",
    "عشرون",
    "ثلاثون",
    "أربعون",
    "خمسون",
    "ستون",
    "سبعون",
    "ثمانون",
    "تسعون",
];
const HUNDREDS: [&str; 10] = [
    "",
    "مائة",
    "مئتان",
    "ثلاثمائة",
    "أربعمائة",
    "خمسمائة",
    "ستمائة",
    "سبعمائة",
    "ثمانمائة",
    "تسعمائة",
];

fn below_1000(n: u64) -> String {
    let mut parts = Vec::new();
    let h = (n / 100) as usize;
    let rest = (n % 100) as usize;
    if h > 0 && h < 10 {
        parts.push(HUNDREDS[h].to_string());
    }
    if rest > 0 {
        if rest < 10 {
            parts.push(ONES[rest].to_string());
        } else if rest < 20 {
            parts.push(TEENS[rest - 10].to_string());
        } else {
            let t = rest / 10;
            let o = rest % 10;
            if o > 0 {
                parts.push(format!("{} و{}", ONES[o], TENS[t]));
            } else {
                parts.push(TENS[t].to_string());
            }
        }
    }
    parts.join(" و")
}

pub fn number_to_arabic_words(mut n: u64) -> String {
    if n == 0 {
        return ONES[0].to_string();
    }
    if n >= 1_000_000_000_000 {
        return n
            .to_string()
            .chars()
            .filter_map(|c| c.to_digit(10).map(|d| ONES[d as usize]))
            .collect::<Vec<_>>()
            .join(" ");
    }
    let scales = [
        (1_000_000_000u64, "مليار", "ملياران", "مليارات"),
        (1_000_000u64, "مليون", "مليونان", "ملايين"),
        (1_000u64, "ألف", "ألفان", "آلاف"),
    ];
    let mut parts = Vec::new();
    for (val, one, two, few) in scales {
        let k = n / val;
        n %= val;
        if k == 0 {
            continue;
        }
        if k == 1 {
            parts.push(one.to_string());
        } else if k == 2 {
            parts.push(two.to_string());
        } else if k <= 10 {
            parts.push(format!("{} {few}", below_1000(k)));
        } else {
            parts.push(format!("{} {one}", below_1000(k)));
        }
    }
    if n > 0 {
        parts.push(below_1000(n));
    }
    parts.join(" و")
}

fn fold_indic_digits(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '٠'..='٩' => char::from_u32('0' as u32 + (c as u32 - '٠' as u32)).unwrap_or(c),
            '۰'..='۹' => char::from_u32('0' as u32 + (c as u32 - '۰' as u32)).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// Expand Western/Arabic-Indic numbers into MSA words prior to diacritization.
pub fn expand_arabic_numbers(text: &str) -> String {
    let folded = fold_indic_digits(&normalize_bayan_unicode(text));
    let chars: Vec<char> = folded.chars().collect();
    let mut out = String::with_capacity(folded.len() + 32);
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            let digits: String = chars[start..i].iter().collect();
            if let Ok(val) = digits.parse::<u64>() {
                out.push(' ');
                out.push_str(&number_to_arabic_words(val));
                if i + 1 < chars.len()
                    && matches!(chars[i], '.' | '٫')
                    && chars[i + 1].is_ascii_digit()
                {
                    i += 1;
                    let fstart = i;
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        i += 1;
                    }
                    let frac: String = chars[fstart..i].iter().collect();
                    out.push_str(" فاصلة ");
                    if frac.starts_with('0') {
                        let spelled = frac
                            .chars()
                            .filter_map(|c| c.to_digit(10).map(|d| ONES[d as usize]))
                            .collect::<Vec<_>>()
                            .join(" ");
                        out.push_str(&spelled);
                    } else if let Ok(fv) = frac.parse::<u64>() {
                        out.push_str(&number_to_arabic_words(fv));
                    }
                }
                if i < chars.len() && matches!(chars[i], '%' | '٪') {
                    i += 1;
                    out.push_str(" في المائة");
                }
                out.push(' ');
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ============================================================================
// 1. CATT-EO, CATT-ED, and Rawi Ensemble ONNX Codecs
// ============================================================================

fn catt_char_map() -> HashMap<char, i64> {
    CATT_CHARS
        .chars()
        .enumerate()
        .map(|(idx, ch)| (ch, (idx + 3) as i64))
        .collect()
}

/// Encode plain Arabic line for `catt_eo.onnx` (`src: int64 [1, L]`; `src_mask` is all-`true` `[1, 1, L, L]`).
pub fn catt_eo_encode(text: &str) -> Vec<i64> {
    let map = catt_char_map();
    let plain = text.replace('ٱ', "ا");
    let mut runs: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in plain.chars() {
        if is_arabic_word_letter(ch) && map.contains_key(&ch) && ch != ' ' {
            cur.push(ch);
        } else if !cur.is_empty() {
            runs.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        runs.push(cur);
    }
    let joined = runs.join(" ");
    joined
        .chars()
        .filter_map(|c| map.get(&c).copied())
        .collect()
}

/// Decode `catt_eo.onnx` argmax tag indices (`[L]`, values `0..18`) onto `text` losslessly.
pub fn catt_eo_decode(text: &str, tag_ids: &[i64]) -> String {
    let map = catt_char_map();
    let plain = text.replace('ٱ', "ا");
    let mut runs: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in plain.chars() {
        if is_arabic_word_letter(ch) && map.contains_key(&ch) && ch != ' ' {
            cur.push(ch);
        } else if !cur.is_empty() {
            runs.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        runs.push(cur);
    }
    let joined = runs.join(" ");
    let mut marks = joined
        .chars()
        .zip(tag_ids.iter().copied())
        .filter(|(ch, _)| *ch != ' ')
        .map(|(_, tid)| {
            CATT_TAGS
                .get(tid.clamp(0, 17) as usize)
                .copied()
                .unwrap_or("")
        });

    let mut out = String::with_capacity(text.len() * 2);
    for (orig, p) in text.chars().zip(plain.chars()) {
        out.push(orig);
        if map.contains_key(&p) && p != ' ' {
            if let Some(m) = marks.next() {
                out.push_str(m);
            }
        }
    }
    out.nfc().collect()
}

/// One chunk (<= 240 tokens) for `catt_ed_encoder.onnx` + `catt_ed_decoder.onnx`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CattEdChunk {
    /// Content token IDs (without BOS=1 / EOS=2; encoder takes `[1, *token_ids, 2]`).
    pub token_ids: Vec<i64>,
    /// Character index in the original input `text`, or `-1` for a word-boundary space token.
    pub char_positions: Vec<i32>,
}

pub fn catt_ed_chunks(text: &str) -> Vec<CattEdChunk> {
    let map = catt_char_map();
    let mut items: Vec<(i64, i32)> = Vec::new();
    let mut boundary = false;
    for (pos, ch) in text.chars().enumerate() {
        if is_mark(ch) || ch == 'ـ' {
            continue;
        }
        let lookup = if ch == 'ٱ' { 'ا' } else { ch };
        match map.get(&lookup).copied() {
            None | Some(3) => {
                boundary = true;
            }
            Some(tok) => {
                if boundary && !items.is_empty() {
                    items.push((3, -1));
                }
                boundary = false;
                items.push((tok, pos as i32));
            }
        }
    }

    let mut chunks = Vec::new();
    let mut start = 0;
    while start < items.len() {
        if items[start].0 == 3 {
            start += 1;
            continue;
        }
        let mut end = (start + 240).min(items.len());
        if end < items.len() {
            if let Some(space_at) = ((start + 1)..=end).rev().find(|&i| items[i - 1].0 == 3) {
                end = space_at;
            }
        }
        let slice = &items[start..end];
        chunks.push(CattEdChunk {
            token_ids: slice.iter().map(|x| x.0).collect(),
            char_positions: slice.iter().map(|x| x.1).collect(),
        });
        start = end;
    }
    chunks
}

pub fn catt_ed_decode(text: &str, chunks: &[CattEdChunk], chunk_tags: &[Vec<i64>]) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut pieces: Vec<String> = chars.iter().map(|c| c.to_string()).collect();
    for (chunk, tags) in chunks.iter().zip(chunk_tags.iter()) {
        for (&pos_i32, &tag) in chunk.char_positions.iter().zip(tags.iter()) {
            if pos_i32 < 0 {
                continue;
            }
            let pos = pos_i32 as usize;
            if pos >= chars.len() || (pos + 1 < chars.len() && is_mark(chars[pos + 1])) {
                continue;
            }
            let mark = CATT_TAGS
                .get(tag.clamp(0, 17) as usize)
                .copied()
                .unwrap_or("");
            if mark.contains(FATHATAN)
                && matches!(chars[pos], 'ا' | 'ى')
                && pos > 0
                && pieces[pos - 1].chars().any(|c| is_vocalic(c) && c != SUKUN)
            {
                continue;
            }
            let nfc_mark: String = mark.nfc().collect();
            pieces[pos].push_str(&nfc_mark);
        }
    }
    pieces.concat().nfc().collect()
}

#[derive(Deserialize)]
struct RawiVocab {
    char_to_idx: HashMap<String, i64>,
    diac_to_idx: HashMap<String, i64>,
}

fn rawi_clean_reading(marks: &str) -> String {
    let mut vowels: Vec<char> = marks
        .chars()
        .filter(|&c| is_vocalic(c))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if vowels.len() > 1 {
        return String::new();
    }
    let vowel = vowels.pop().map(|c| c.to_string()).unwrap_or_default();
    let shadda = if marks.contains(SHADDA) && vowel != SUKUN.to_string() {
        SHADDA.to_string()
    } else {
        String::new()
    };
    let dagger = if marks.contains(DAGGER) && (vowel.is_empty() || vowel == FATHA.to_string()) {
        DAGGER.to_string()
    } else {
        String::new()
    };
    format!("{vowel}{shadda}{dagger}")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawiPrompt {
    pub input_ids: Vec<i64>,
    pub char_offsets: Vec<u32>,
}

pub fn rawi_encode(text: &str, vocab_json: &str) -> Result<RawiPrompt, MorphError> {
    let vocab: RawiVocab = serde_json::from_str(vocab_json).map_err(|e| MorphError::Internal {
        message: format!("Invalid rawi_vocab.json: {e}"),
    })?;
    let unk = vocab.char_to_idx.get("<UNK>").copied().unwrap_or(1);
    let mut input_ids = Vec::new();
    let mut char_offsets = Vec::new();
    for (i, ch) in text.chars().enumerate() {
        for nfd_ch in ch.nfd() {
            // Skip combining marks (`Mn`) such as harakat/hamza above/below in NFD space
            if is_mark(nfd_ch) || ('\u{0653}'..='\u{065F}').contains(&nfd_ch) {
                continue;
            }
            let key = nfd_ch.to_string();
            let id = vocab.char_to_idx.get(&key).copied().unwrap_or(unk);
            input_ids.push(id);
            char_offsets.push(i as u32);
        }
    }
    Ok(RawiPrompt {
        input_ids,
        char_offsets,
    })
}

pub fn rawi_decode(
    text: &str,
    vocab_json: &str,
    char_offsets: &[u32],
    gated_cls: &[i64],
) -> Result<String, MorphError> {
    let vocab: RawiVocab = serde_json::from_str(vocab_json).map_err(|e| MorphError::Internal {
        message: format!("Invalid rawi_vocab.json: {e}"),
    })?;
    let id_to_marks: HashMap<i64, String> = vocab
        .diac_to_idx
        .into_iter()
        .map(|(s, idx)| (idx, rawi_clean_reading(&s)))
        .collect();

    let chars: Vec<char> = text.chars().collect();
    let mut pieces: Vec<String> = chars.iter().map(|c| c.to_string()).collect();

    for (&off, &cls_id) in char_offsets.iter().zip(gated_cls.iter()) {
        let i = off as usize;
        if i >= chars.len() || !is_arabic_word_letter(chars[i]) || chars[i] == 'آ' {
            continue;
        }
        if i + 1 < chars.len() && is_mark(chars[i + 1]) {
            continue;
        }
        let mut marks = id_to_marks.get(&cls_id).cloned().unwrap_or_default();
        if i + 2 < chars.len() && matches!(chars[i + 1], 'ا' | 'ى') && chars[i + 2] == FATHATAN {
            marks = if marks.contains(SHADDA) {
                SHADDA.to_string()
            } else {
                String::new()
            };
        }
        if matches!(chars[i], 'ا' | 'ى') && marks.contains(FATHATAN) && i > 0 {
            let mut prev = i - 1;
            while prev > 0 && is_mark(chars[prev]) {
                prev -= 1;
            }
            if pieces[prev..i]
                .iter()
                .any(|s| s.chars().any(|c| is_vocalic(c) && c != SUKUN))
            {
                continue;
            }
        }
        pieces[i].push_str(&marks);
    }
    Ok(pieces.concat().nfc().collect())
}

// ============================================================================
// 2. Specialist Ensemble Voting + MSA Grammar + Poppy Vocalizer Fusion
// ============================================================================

type Grapheme = (char, BTreeSet<char>);

fn parse_graphemes(word: &str) -> Vec<Grapheme> {
    let mut out: Vec<Grapheme> = Vec::new();
    for ch in normalize_bayan_unicode(word).chars() {
        if is_arabic_word_letter(ch) {
            out.push((ch, BTreeSet::new()));
        } else if is_mark(ch) {
            if let Some(last) = out.last_mut() {
                // Keep at most one vocalic mark if noisy prediction emitted two
                if is_vocalic(ch) {
                    last.1.retain(|&m| !is_vocalic(m));
                }
                if ch == SUKUN && last.1.contains(&SHADDA) {
                    continue;
                }
                if ch == SHADDA {
                    last.1.remove(&SUKUN);
                }
                last.1.insert(ch);
            }
        }
    }
    out
}

fn spell_graphemes(gs: &[Grapheme]) -> String {
    let mut s = String::new();
    for (base, marks) in gs {
        s.push(*base);
        // Canonical order: shadda before short vowel/tanwin, sukun, dagger alif
        if marks.contains(&SHADDA) {
            s.push(SHADDA);
        }
        for &m in marks {
            if m != SHADDA && m != DAGGER {
                s.push(m);
            }
        }
        if marks.contains(&DAGGER) {
            s.push(DAGGER);
        }
    }
    s.nfc().collect()
}

fn canonical_fathatan(gs: &[Grapheme]) -> Vec<Grapheme> {
    let mut out = gs.to_vec();
    for idx in 1..out.len() {
        let base = out[idx].0;
        if !matches!(base, 'ا' | 'ى') {
            continue;
        }
        let has_here = out[idx].1.contains(&FATHATAN);
        let has_prev = out[idx - 1].1.contains(&FATHATAN);
        if !has_here && !has_prev {
            continue;
        }
        if idx + 1 == out.len() && has_here && !out[idx - 1].1.contains(&DAGGER) {
            out[idx - 1].1.remove(&FATHA);
        }
        out[idx - 1].1.retain(|&m| !is_vocalic(m));
        out[idx - 1].1.insert(FATHATAN);
        out[idx].1.remove(&FATHATAN);
    }
    out
}

fn merge_authored_marks(authored: &str, predicted: &str) -> String {
    let src = parse_graphemes(authored);
    let pred = parse_graphemes(predicted);
    let skel = |gs: &[Grapheme]| -> String {
        gs.iter()
            .map(|(b, _)| if *b == 'ٱ' { 'ا' } else { *b })
            .collect()
    };
    if src.is_empty() || skel(&src) != skel(&pred) {
        return predicted.to_string();
    }
    let exp = canonical_fathatan(&src);
    let prop = canonical_fathatan(&pred);
    let mut merged = Vec::with_capacity(src.len());
    for i in 0..src.len() {
        let (base, mut auth_m) = src[i].clone();
        let has_explicit = exp[i].1.iter().any(|&m| is_vocalic(m) || m == DAGGER);
        let support_alif = i > 0
            && matches!(base, 'ا' | 'ى')
            && (auth_m.contains(&FATHATAN) || src[i - 1].1.contains(&FATHATAN));
        if !has_explicit && !support_alif {
            for &m in &prop[i].1 {
                if is_vocalic(m) || ((m == SHADDA || m == DAGGER) && !auth_m.contains(&SUKUN)) {
                    auth_m.insert(m);
                }
            }
        }
        merged.push((base, auth_m));
    }
    spell_graphemes(&merged)
}

fn extract_arabic_words(text: &str) -> Vec<(usize, usize, String)> {
    let norm = normalize_bayan_unicode(text);
    let mut spans = Vec::new();
    let mut cur_start: Option<usize> = None;
    for (byte_idx, ch) in norm.char_indices() {
        if is_arabic_word_letter(ch) || (cur_start.is_some() && (is_mark(ch) || ch == 'ـ')) {
            if cur_start.is_none() {
                cur_start = Some(byte_idx);
            }
        } else if let Some(st) = cur_start.take() {
            spans.push((st, byte_idx, norm[st..byte_idx].to_string()));
        }
    }
    if let Some(st) = cur_start {
        spans.push((st, norm.len(), norm[st..].to_string()));
    }
    spans
}

fn replace_arabic_words(original: &str, marked_words: &[String]) -> String {
    let norm = normalize_bayan_unicode(original);
    let spans = extract_arabic_words(&norm);
    if spans.len() != marked_words.len() {
        return marked_words.join(" ");
    }
    let mut out = String::with_capacity(norm.len() * 2);
    let mut cursor = 0;
    for ((st, en, orig_w), new_w) in spans.iter().zip(marked_words.iter()) {
        out.push_str(&norm[cursor..*st]);
        if bare_arabic(orig_w) == bare_arabic(new_w) {
            out.push_str(&merge_authored_marks(orig_w, new_w));
        } else {
            out.push_str(orig_w);
        }
        cursor = *en;
    }
    out.push_str(&norm[cursor..]);
    out
}

/// Fuse up to 6 specialist readings (`base`, `ed`, `rawi`, `wide`, `rwide`, `split`) plus
/// optional Poppy vocalizer reading, applying Bayan's phonetic voting & MSA linking/inflection rules.
pub fn bayans_fuse_readings(
    original_line: &str,
    specialist_candidates: &[String],
    poppy_vocalized: Option<&str>,
) -> String {
    let norm_orig = expand_arabic_numbers(original_line);
    let orig_words: Vec<String> = extract_arabic_words(&norm_orig)
        .into_iter()
        .map(|(_, _, w)| w)
        .collect();
    if orig_words.is_empty() {
        return norm_orig;
    }

    let mut all_cols: Vec<Vec<String>> = Vec::new();
    for cand in specialist_candidates {
        let ws: Vec<String> = extract_arabic_words(cand)
            .into_iter()
            .map(|(_, _, w)| supply_initial_kasra_hamza(&w))
            .collect();
        if ws.len() == orig_words.len() {
            all_cols.push(ws);
        }
    }
    if let Some(pv) = poppy_vocalized {
        let ws: Vec<String> = extract_arabic_words(pv)
            .into_iter()
            .map(|(_, _, w)| supply_initial_kasra_hamza(&w))
            .collect();
        if ws.len() == orig_words.len() {
            all_cols.push(ws);
        }
    }
    if all_cols.is_empty() {
        return norm_orig;
    }

    // Per-word majority vote grouped by identical phonetic realization (`resolve.py::proposals`)
    let mut voted: Vec<String> = Vec::with_capacity(orig_words.len());
    for j in 0..orig_words.len() {
        let mut counts: HashMap<String, (usize, Vec<String>)> = HashMap::new();
        for col in &all_cols {
            let w = &col[j];
            let ph_key = word_phoneme_signature(w);
            let entry = counts.entry(ph_key).or_insert_with(|| (0, Vec::new()));
            entry.0 += 1;
            entry.1.push(w.clone());
        }
        let best_group = counts
            .into_values()
            .max_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1[0].len().cmp(&b.1[0].len())))
            .map(|(_, list)| list)
            .unwrap_or_else(|| vec![orig_words[j].clone()]);
        // Pick most frequent spelling in winning phonetic group
        let mut spell_counts: HashMap<&str, usize> = HashMap::new();
        for s in &best_group {
            *spell_counts.entry(s.as_str()).or_insert(0) += 1;
        }
        let winner = best_group
            .iter()
            .max_by_key(|s| (spell_counts.get(s.as_str()).copied().unwrap_or(0), s.len()))
            .cloned()
            .unwrap_or_else(|| orig_words[j].clone());
        voted.push(winner);
    }

    // Apply Bayan MSA grammar/linking adjustments (`bayan/grammar.py::apply`)
    for j in 0..voted.len() {
        let src = bare_arabic(&voted[j]);
        let prev = if j > 0 {
            bare_arabic(&voted[j - 1])
        } else {
            String::new()
        };
        let after = if j + 1 < voted.len() {
            bare_arabic(&voted[j + 1])
        } else {
            String::new()
        };

        if matches!(src.as_str(), "معي" | "ومعي" | "فمعي") && after.starts_with("ال") {
            voted[j] = reinflect_word(&voted[j], FATHA);
        }
        if matches!(src.as_str(), "لكن" | "ولكن" | "فلكن")
            && after.ends_with('ا')
            && j + 1 < voted.len()
            && voted[j + 1].contains(FATHATAN)
        {
            let pref = if src.starts_with('و') {
                "وَ"
            } else if src.starts_with('ف') {
                "فَ"
            } else {
                ""
            };
            voted[j] = format!("{pref}لَكِنَّ");
        }
        if matches!(prev.as_str(), "لا" | "لم" | "ولم" | "فلم")
            && src.starts_with(['ي', 'ت', 'ن', 'أ'])
            && !src.ends_with(['و', 'ن', 'ا', 'ي'])
        {
            voted[j] = reinflect_word(&voted[j], SUKUN);
        }
        if src == "إن"
            && matches!(prev.as_str(), "ما" | "وما" | "فما")
            && bare_arabic(&norm_orig).contains("حتى")
        {
            voted[j] = "إِنْ".to_string();
        }
        if matches!(src.as_str(), "أمسية" | "الأمسية") {
            let art = if src.starts_with("ال") {
                "الْ"
            } else {
                ""
            };
            voted[j] = pin_stem(&voted[j], &format!("{art}أُمْسِيَّة"));
        }
        // Preserve any marks explicitly typed by the reader
        if orig_words[j] != bare_arabic(&orig_words[j]) {
            voted[j] = merge_authored_marks(&orig_words[j], &voted[j]);
        }
    }

    replace_arabic_words(&norm_orig, &voted)
}

fn supply_initial_kasra_hamza(word: &str) -> String {
    let mut gs = parse_graphemes(word);
    for (base, marks) in &mut gs {
        if *base == 'إ' && !marks.iter().any(|&m| is_vocalic(m)) {
            marks.insert(KASRA);
        }
    }
    spell_graphemes(&gs)
}

fn reinflect_word(word: &str, vowel: char) -> String {
    let mut gs = parse_graphemes(word);
    if let Some((_, last)) = gs.last_mut() {
        if vowel == SUKUN && last.contains(&SHADDA) {
            return word.to_string();
        }
        last.retain(|&m| !is_vocalic(m));
        last.insert(vowel);
    }
    spell_graphemes(&gs)
}

fn pin_stem(word: &str, reading: &str) -> String {
    if bare_arabic(word) != bare_arabic(reading) {
        return word.to_string();
    }
    let before = parse_graphemes(word);
    let mut target = parse_graphemes(reading);
    if let (Some((_, b_last)), Some((_, t_last))) = (before.last(), target.last_mut()) {
        if !t_last.iter().any(|&m| is_vocalic(m)) {
            for &m in b_last {
                if is_vocalic(m) {
                    t_last.insert(m);
                }
            }
        }
    }
    spell_graphemes(&target)
}

fn word_phoneme_signature(word: &str) -> String {
    let (phones, _) = msa_word_phones(word, true, false);
    phones
        .into_iter()
        .map(|(p, _)| p)
        .collect::<Vec<_>>()
        .join(" ")
}

// ============================================================================
// 3. Tiny-Voca MSA Phonemizer + PM2/SM3 Acoustic Packets (`tiny/*`, `speech.py`)
// ============================================================================

fn cons_phone(ch: char) -> Option<&'static str> {
    Some(match ch {
        'ء' | 'أ' | 'إ' | 'ؤ' | 'ئ' => "ʔ",
        'ب' => "b",
        'ت' | 'ة' => "t",
        'ث' => "θ",
        'ج' => "dʒ",
        'ح' => "ħ",
        'خ' => "x",
        'د' => "d",
        'ذ' => "ð",
        'ر' => "r",
        'ز' => "z",
        'س' => "s",
        'ش' => "ʃ",
        'ص' => "sˤ",
        'ض' => "dˤ",
        'ط' => "tˤ",
        'ظ' => "ðˤ",
        'ع' => "ʕ",
        'غ' => "ɣ",
        'ف' => "f",
        'ق' => "q",
        'ك' => "k",
        'ل' => "l",
        'م' => "m",
        'ن' => "n",
        'ه' => "h",
        'و' => "w",
        'ي' => "j",
        _ => return None,
    })
}

fn lexical_override(bare: &str) -> Option<&'static str> {
    Some(match bare {
        "هذا" => "هَٰذَا",
        "هذه" => "هَٰذِهِ",
        "هذان" => "هَٰذَانِ",
        "هذين" => "هَٰذَيْنِ",
        "هؤلاء" => "هَٰؤُلَاءِ",
        "ذلك" => "ذَٰلِكَ",
        "ذلكم" => "ذَٰلِكُمْ",
        "تلك" => "تِلْكَ",
        "لكن" => "لَٰكِنْ",
        "لكنه" => "لَٰكِنَّهُ",
        "لكنها" => "لَٰكِنَّهَا",
        "لكنني" => "لَٰكِنَّنِي",
        "لكني" => "لَٰكِنِّي",
        "أولئك" => "أُولَٰئِكَ",
        "هكذا" => "هَٰكَذَا",
        "الله" => "اَللّٰه",
        "والله" => "وَاللّٰهِ",
        "بالله" => "بِاللّٰهِ",
        "لله" => "لِلّٰهِ",
        "فالله" => "فَاللّٰه",
        "الرحمن" => "اَلرَّحْمَٰن",
        "إله" => "إِلَٰه",
        "الإله" => "اَلْإِلَٰه",
        "طه" => "طٰهٰ",
        "داود" => "دَاوُد",
        "عمرو" => "عَمْرْو",
        "مئة" => "مِئَة",
        "مائة" => "مِائَة",
        _ => return None,
    })
}

fn vowel_of_marks(marks: &BTreeSet<char>, default: Option<&'static str>) -> Option<&'static str> {
    if marks.contains(&SUKUN) {
        return None;
    }
    if marks.contains(&DAGGER) {
        return Some("aː");
    }
    if marks.contains(&FATHA) {
        return Some("a");
    }
    if marks.contains(&DAMMA) {
        return Some("u");
    }
    if marks.contains(&KASRA) {
        return Some("i");
    }
    default
}

fn tanween_of_marks(marks: &BTreeSet<char>) -> Option<&'static str> {
    if marks.contains(&FATHATAN) {
        Some("a")
    } else if marks.contains(&DAMMATAN) {
        Some("u")
    } else if marks.contains(&KASRATAN) {
        Some("i")
    } else {
        None
    }
}

fn is_vowel_phone(p: &str) -> bool {
    matches!(p, "a" | "i" | "u" | "aː" | "iː" | "uː" | "ɑ" | "ɑː")
}

fn is_long_vowel(p: &str) -> bool {
    matches!(p, "aː" | "iː" | "uː" | "ɑː")
}

/// Port of `bayan/tiny/code/arabic_rules.py::word_phones`.
fn msa_word_phones(
    word: &str,
    phrase_initial: bool,
    at_pause: bool,
) -> (Vec<(String, bool)>, bool) {
    let mut gs = canonical_fathatan(&parse_graphemes(word));
    if gs.is_empty() {
        return (Vec::new(), false);
    }
    let key: String = gs
        .iter()
        .map(|(b, _)| if *b == 'ٱ' { 'ا' } else { *b })
        .collect();

    if let Some(lex) = lexical_override(&key) {
        let defs = parse_graphemes(lex);
        if defs.len() == gs.len() {
            for ((_, m), (_, h)) in gs.iter_mut().zip(defs.iter()) {
                if !m.iter().any(|&c| is_vocalic(c) || c == DAGGER) {
                    m.extend(h.iter().copied());
                } else if m.contains(&FATHA) && h.contains(&DAGGER) {
                    m.insert(DAGGER);
                }
            }
        }
    }

    let dark_lam = matches!(key.as_str(), "الله" | "والله" | "فالله");
    let mut out: Vec<(String, bool)> = Vec::new();
    let mut wasl = false;
    let mut i = 0usize;

    // Article prefix check (`article_prefix`)
    let off1 = usize::from(key.starts_with('و') || key.starts_with('ف'));
    let rem1: String = gs[off1..]
        .iter()
        .map(|(c, _)| if *c == 'ٱ' { 'ا' } else { *c })
        .collect();
    let off2 = off1 + usize::from(rem1.starts_with('ب') || rem1.starts_with('ك'));
    let rem2: String = gs[off2..]
        .iter()
        .map(|(c, _)| if *c == 'ٱ' { 'ا' } else { *c })
        .collect();
    let contracted = rem2.starts_with("لل");
    let has_al = rem2.starts_with("ال");
    let after_art = off2 + 2;

    let false_walid = off2 == 1
        && (key.starts_with('و') || key.starts_with('ف'))
        && !contracted
        && gs.len() > after_art
        && !gs[after_art - 1].1.contains(&SHADDA)
        && gs[after_art - 1]
            .1
            .iter()
            .any(|&m| is_vocalic(m) && m != SUKUN);

    if (contracted || has_al) && gs.len() > after_art && !false_walid {
        for (base, marks) in &gs[..off2 + usize::from(contracted)] {
            if let Some(c) = cons_phone(*base) {
                out.push((c.to_string(), false));
            }
            let def_v = if matches!(*base, 'ب' | 'ل') {
                "i"
            } else {
                "a"
            };
            if let Some(v) = vowel_of_marks(marks, Some(def_v)) {
                out.push((v.to_string(), false));
            }
        }
        wasl = off2 == 0 && !contracted;
        if wasl && phrase_initial {
            out.push(("ʔ".to_string(), false));
            if let Some(v) = vowel_of_marks(&gs[0].1, Some("a")) {
                out.push((v.to_string(), false));
            }
        }
        i = after_art;
        let next_base = gs[i].0;
        if key == "لله" {
            out.push(("l".to_string(), false));
            out.push(("l".to_string(), false));
            if let Some(v) = vowel_of_marks(&gs[i - 1].1, Some("aː")) {
                out.push((v.to_string(), false));
            }
        } else if is_sun(next_base) {
            if dark_lam && next_base == 'ل' {
                out.push(("l".to_string(), false));
            } else {
                gs[i].1.insert(SHADDA);
            }
        } else {
            out.push(("l".to_string(), false));
        }
    } else if matches!(gs[0].0, 'ا' | 'ٱ') {
        wasl = true;
        i = 1;
        if phrase_initial {
            out.push(("ʔ".to_string(), false));
            let def_v = if gs.len() > 2 && gs[1].1.contains(&SUKUN) && gs[2].1.contains(&DAMMA) {
                "u"
            } else {
                "i"
            };
            if let Some(v) = vowel_of_marks(&gs[0].1, Some(def_v)) {
                out.push((v.to_string(), false));
            }
        }
    }

    let silent_idx: Option<usize> = match key.as_str() {
        "أولئك" | "مائة" => Some(1),
        "عمرو" => Some(3),
        _ => None,
    };

    while i < gs.len() {
        let (base, ref marks) = gs[i];
        let prev = out.last().map(|(p, _)| p.as_str()).unwrap_or("");
        let mut is_last = i + 1 == gs.len();
        if i + 2 == gs.len() {
            let (nb, ref nm) = gs[i + 1];
            let next_support =
                matches!(nb, 'ا' | 'ى') && (nm.contains(&FATHATAN) || marks.contains(&FATHATAN));
            if next_support || silent_idx == Some(i + 1) {
                is_last = true;
            }
        }
        if silent_idx == Some(i)
            && !marks
                .iter()
                .any(|&m| (is_vocalic(m) && m != SUKUN) || m == SHADDA || m == DAGGER)
        {
            i += 1;
            continue;
        }
        if matches!(base, 'ا' | 'ى') {
            let is_support =
                i > 0 && (marks.contains(&FATHATAN) || gs[i - 1].1.contains(&FATHATAN));
            if is_support || prev == "aː" {
                // silent support alif or already lengthened by dagger alif
            } else if matches!(prev, "a" | "ɑ") {
                if let Some(last_out) = out.last_mut() {
                    last_out.0 = "aː".to_string();
                    last_out.1 = false;
                }
            } else if base == 'ا'
                && is_last
                && i > 0
                && gs[i - 1].0 == 'و'
                && matches!(prev, "uː" | "w")
            {
                // orthographic alif after plural waw (`كتبوا`)
            } else {
                out.push(("aː".to_string(), false));
            }
        } else if base == 'آ' {
            out.push(("ʔ".to_string(), false));
            out.push(("aː".to_string(), false));
        } else if matches!(base, 'و' | 'ي')
            && !marks
                .iter()
                .any(|&m| (is_vocalic(m) && m != SUKUN) || m == SHADDA || m == DAGGER)
            && ((base == 'و' && prev == "u") || (base == 'ي' && prev == "i"))
        {
            if let Some(last_out) = out.last_mut() {
                last_out.0.push('ː');
                last_out.1 = false;
            }
        } else {
            if base == 'ة' && is_last && at_pause {
                if !is_vowel_phone(prev) {
                    out.push(("a".to_string(), false));
                }
                i += 1;
                continue;
            }
            if let Some(mut cons) = cons_phone(base) {
                if base == 'ل' && dark_lam {
                    cons = "lˤ";
                }
                out.push((cons.to_string(), false));
                if marks.contains(&SHADDA) && !(base == 'ل' && dark_lam) {
                    out.push((cons.to_string(), false));
                }
                if let Some(tv) = tanween_of_marks(marks) {
                    if is_last && at_pause {
                        if tv == "a" {
                            out.push(("aː".to_string(), false));
                        }
                    } else {
                        out.push((tv.to_string(), is_last));
                        out.push(("n".to_string(), is_last));
                    }
                } else if let Some(mut sv) = vowel_of_marks(marks, None) {
                    if key == "داود" && i == 2 && sv == "u" {
                        sv = "uː";
                    }
                    let is_short = matches!(sv, "a" | "i" | "u");
                    if !(is_last && at_pause && is_short) {
                        out.push((sv.to_string(), is_last && is_short));
                    }
                }
            }
        }
        i += 1;
    }

    (out, wasl)
}

fn link_wasl(
    previous: &mut Vec<(String, bool)>,
    current: &mut [(String, bool)],
    previous_word: &str,
) {
    let Some((tail, opt)) = previous.last().cloned() else {
        return;
    };
    if let Some(shortened) = match tail.as_str() {
        "aː" => Some("a"),
        "iː" => Some("i"),
        "uː" => Some("u"),
        "ɑː" => Some("ɑ"),
        _ => None,
    } {
        if let Some(last) = previous.last_mut() {
            *last = (shortened.to_string(), false);
        }
    } else if !is_vowel_phone(&tail) {
        let bare = bare_arabic(previous_word);
        let mut helper = if matches!(
            bare.as_str(),
            "هم" | "أنتم" | "لكم" | "عليهم" | "بكم" | "منهم"
        ) {
            "u"
        } else {
            "i"
        };
        if matches!(bare.as_str(), "من" | "ومن" | "فمن") {
            let gs = parse_graphemes(previous_word);
            if gs.len() >= 2 {
                let mim = &gs[gs.len() - 2].1;
                if mim.contains(&KASRA) || (bare == "من" && !mim.contains(&FATHA)) {
                    helper = "a";
                }
            }
        }
        previous.push((helper.to_string(), false));
    } else if opt {
        if let Some(last) = previous.last_mut() {
            last.1 = false;
        }
    }

    if previous.last().is_some_and(|(p, _)| p == "i") {
        for (ph, _) in current.iter_mut() {
            if ph == "lˤ" {
                *ph = "l".to_string();
            }
        }
    }
}

fn apply_emphasis(phones: &[String]) -> Vec<String> {
    let is_emp = |p: &str| matches!(p, "sˤ" | "dˤ" | "tˤ" | "ðˤ" | "q" | "lˤ");
    let is_back_before = |p: &str| matches!(p, "x" | "ɣ" | "r");
    let mut out = phones.to_vec();
    for k in 0..out.len() {
        if !matches!(out[k].as_str(), "a" | "aː") {
            continue;
        }
        let prev = if k > 0 { out[k - 1].as_str() } else { "" };
        let nxt = if k + 1 < out.len() {
            out[k + 1].as_str()
        } else {
            ""
        };
        if is_emp(prev) || is_back_before(prev) || is_emp(nxt) {
            out[k] = if out[k] == "a" {
                "ɑ".to_string()
            } else {
                "ɑː".to_string()
            };
        }
    }
    out
}

fn syllable_stress(phones: &[String]) -> Option<usize> {
    let vidx: Vec<usize> = phones
        .iter()
        .enumerate()
        .filter(|(_, p)| is_vowel_phone(p))
        .map(|(i, _)| i)
        .collect();
    if vidx.is_empty() {
        return None;
    }
    let mut syl: Vec<(usize, u8)> = Vec::with_capacity(vidx.len());
    for (j, &k) in vidx.iter().enumerate() {
        let raw_coda = if j + 1 < vidx.len() {
            (vidx[j + 1] as isize) - (k as isize) - 2
        } else {
            (phones.len() as isize) - (k as isize) - 1
        };
        let coda = raw_coda.max(0) as usize;
        let long = usize::from(is_long_vowel(&phones[k]));
        let weight = if long == 0 && coda == 0 {
            1
        } else if long + coda == 1 {
            2
        } else {
            3
        };
        syl.push((k, weight));
    }
    let n = syl.len();
    if n == 1 {
        Some(syl[0].0)
    } else if syl[n - 1].1 == 3 {
        Some(syl[n - 1].0)
    } else if syl[n - 2].1 >= 2 || n == 2 {
        Some(syl[n - 2].0)
    } else {
        Some(syl[n - 3].0)
    }
}

/// Port of `bayan/speech.py::pausal_text` (soft `/h/` after `آ/ا + ة` at phrase break).
fn pausal_text(phrase: &str) -> String {
    let words: Vec<&str> = phrase.split_whitespace().collect();
    let mut out = Vec::with_capacity(words.len());
    for (idx, &w) in words.iter().enumerate() {
        let at_break = idx + 1 == words.len()
            || w.ends_with(['،', ',', '.', '؟', '?', '!', ':', ';', '؛', '…']);
        if at_break {
            let trimmed_punct: String = w
                .chars()
                .rev()
                .take_while(|c| {
                    matches!(c, '،' | ',' | '.' | '؟' | '?' | '!' | ':' | ';' | '؛' | '…')
                })
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let core = &w[..w.len() - trimmed_punct.len()];
            let mut gs = parse_graphemes(core);
            if gs.len() >= 2
                && gs.last().is_some_and(|(b, _)| *b == 'ة')
                && matches!(gs[gs.len() - 2].0, 'ا' | 'آ')
            {
                let last_idx = gs.len() - 1;
                gs[last_idx] = ('ه', BTreeSet::from([SUKUN]));
                out.push(format!("{}{trimmed_punct}", spell_graphemes(&gs)));
                continue;
            }
        }
        out.push(w.to_string());
    }
    out.join(" ")
}

fn split_pause_phrases(text: &str) -> Vec<(String, Option<&'static str>)> {
    let cleaned: String = normalize_bayan_unicode(text)
        .replace('ـ', "")
        .chars()
        .map(|c| {
            if matches!(
                c,
                '"' | '\'' | '«' | '»' | '“' | '”' | '(' | ')' | '[' | ']' | '{' | '}' | '*' | '_'
            ) {
                ' '
            } else {
                c
            }
        })
        .collect();

    let map_punct = |c: char| -> Option<&'static str> {
        Some(match c {
            '،' | ',' => ",",
            '.' => ".",
            '؟' | '?' => "?",
            '!' => "!",
            '؛' | ';' => ";",
            ':' => ":",
            '…' => "…",
            _ => return None,
        })
    };

    let mut out: Vec<(String, Option<&'static str>)> = Vec::new();
    let mut cur = String::new();
    for ch in cleaned.chars() {
        if let Some(p) = map_punct(ch) {
            let ph = cur.split_whitespace().collect::<Vec<_>>().join(" ");
            cur.clear();
            if !ph.is_empty() {
                out.push((ph, Some(p)));
            } else if let Some(last) = out.last_mut() {
                if last.1.is_none() {
                    last.1 = Some(p);
                }
            }
        } else {
            cur.push(ch);
        }
    }
    let tail = cur.split_whitespace().collect::<Vec<_>>().join(" ");
    if !tail.is_empty() {
        out.push((tail, None));
    }
    out
}

/// Ready-to-run synthesis packet for one sentence feeding `tiny-voca.onnx`.
#[derive(Debug, Clone, PartialEq)]
pub struct BayanSynthPacket {
    /// Diacritized Arabic sentence displayed to the reader.
    pub vowelled_text: String,
    /// Primary `tokens` tensor (`int64 [1, N]`) including PM2 zero-duration boundary guards.
    pub tokens_with_cues: Vec<i64>,
    /// Primary `stress` tensor (`int64 [1, N]`) matching `tokens_with_cues`.
    pub stress_with_cues: Vec<i64>,
    /// Positions in `durations` (`[1, N]`) that MUST have duration `0`; if any is non-zero,
    /// fall back to `tokens_no_cues` / `stress_no_cues` (`bayan/speech.py::PM2.phrase`).
    pub added_cue_indices: Vec<u32>,
    /// Fallback `tokens` tensor without injected zero-time guards.
    pub tokens_no_cues: Vec<i64>,
    /// Fallback `stress` tensor without injected zero-time guards.
    pub stress_no_cues: Vec<i64>,
    /// Tiny-Voca speaker ID (`7` for `"pm2"`, `5` for `"sm3"`).
    pub speaker_id: i64,
    /// Speaking speed (`0.91` for `"pm2"`, `1.0` for `"sm3"`).
    pub speed: f32,
}

fn symbol_id_map() -> HashMap<&'static str, i64> {
    TINY_SYMBOLS
        .iter()
        .enumerate()
        .map(|(idx, &s)| (s, idx as i64))
        .collect()
}

/// Phonemize a vowelled Arabic sentence into `tiny-voca.onnx` input tensors (`pm2` or `sm3`).
pub fn bayan_phonemize_phrase(
    vowelled_sentence: &str,
    voice: &str,
) -> Result<BayanSynthPacket, MorphError> {
    let (speaker_id, speed) = match voice {
        "sm3" => (5i64, 1.0f32),
        _ => (7i64, 0.91f32),
    };
    let sym_map = symbol_id_map();
    let is_phone = |s: &str| sym_map.get(s).is_some_and(|&id| id >= 12);

    let prepped = pausal_text(&expand_arabic_numbers(vowelled_sentence))
        .replace("الَّذِي", "اللَّذِي")
        .replace("الَّتِي", "اللَّتِي");
    let phrases = split_pause_phrases(&prepped);

    let mut symbols: Vec<String> = vec!["<bos>".to_string()];
    let mut stress: Vec<i64> = vec![0];

    for (phrase, punct) in phrases {
        let words: Vec<String> = extract_arabic_words(&phrase)
            .into_iter()
            .map(|(_, _, w)| w)
            .collect();
        if words.is_empty() {
            continue;
        }
        let mut sounded: Vec<(String, Vec<(String, bool)>)> = Vec::new();
        for (idx, w) in words.iter().enumerate() {
            let (mut phs, wasl) = msa_word_phones(w, sounded.is_empty(), idx + 1 == words.len());
            if !phs.is_empty() {
                if wasl {
                    if let Some((prev_w, prev_phs)) = sounded.last_mut() {
                        link_wasl(prev_phs, &mut phs, prev_w);
                    }
                }
                sounded.push((w.clone(), phs));
            }
        }
        for (idx, (_, phs)) in sounded.iter().enumerate() {
            if idx > 0 {
                symbols.push("<sp>".to_string());
                stress.push(0);
            }
            let raw_sounds: Vec<String> = phs.iter().map(|(p, _)| p.clone()).collect();
            let emp = apply_emphasis(&raw_sounds);
            let st_idx = syllable_stress(&emp);
            for (k, sound) in emp.into_iter().enumerate() {
                symbols.push(sound);
                stress.push(i64::from(Some(k) == st_idx));
            }
        }
        if !sounded.is_empty() {
            if let Some(p) = punct {
                symbols.push(p.to_string());
                stress.push(0);
            }
        }
    }

    if symbols.len() <= 1 {
        return Err(MorphError::Internal {
            message: "The text contains no pronounceable Arabic words.".to_string(),
        });
    }
    symbols.push("<eos>".to_string());
    stress.push(0);

    if symbols.len() > 500 {
        return Err(MorphError::Internal {
            message: "Arabic phrase exceeds 500 phonemes; split into shorter sentences."
                .to_string(),
        });
    }

    // Acoustic adjustments (`bayan/speech.py::acoustic_inputs`)
    let mut guards: Vec<usize> = Vec::new();
    if voice != "sm3" {
        // short_i_targets
        for i in 2..symbols.len() {
            if symbols[i] != "i" || stress[i] != 0 {
                continue;
            }
            let cond1 =
                i + 3 <= symbols.len() && symbols[i - 2..i + 3] == ["i", "k", "i", "<sp>", "j"];
            let cond2 =
                i + 3 <= symbols.len() && symbols[i - 2..i + 3] == ["h", "d", "i", "n", "a"];
            if cond1 || cond2 {
                stress[i] = 1;
            }
        }
        let mut start = 0usize;
        for end in 0..symbols.len() {
            if is_phone(&symbols[end]) {
                continue;
            }
            if end >= start + 7 && symbols[end - 7..end] == ["b", "a", "ɣ", "d", "aː", "d", "a"] {
                symbols[end - 3] = "ɑː".to_string();
                symbols[end - 1] = "ɑ".to_string();
                stress[end - 1] = 1;
            }
            if end >= start + 5 && symbols[end - 5..end] == ["ʕ", "u", "d", "t", "u"] {
                stress[end - 1] = 1;
                guards.push(end - 2);
            }
            if end >= start + 5 {
                for j in start..=(end - 5) {
                    if symbols[j..j + 5] == ["ʕ", "aː", "l", "i", "m"] {
                        let rem = &symbols[j + 5..end];
                        let ok = rem.is_empty()
                            || rem == ["u"]
                            || rem == ["a"]
                            || rem == ["i"]
                            || rem == ["u", "n"]
                            || rem == ["a", "n"]
                            || rem == ["i", "n"];
                        if ok {
                            if start == 1 {
                                guards.push(j + 2);
                                stress[j + 3] = 1;
                            } else {
                                guards.push(j + 4);
                            }
                        }
                    }
                }
            }
            start = end + 1;
        }
    }

    let map_ids = |syms: &[String]| -> Vec<i64> {
        syms.iter()
            .map(|s| sym_map.get(s.as_str()).copied().unwrap_or(4))
            .collect()
    };

    let tokens_no_cues = map_ids(&symbols);
    let stress_no_cues = stress.clone();

    let mut syms_cues = symbols;
    let mut stress_cues = stress;
    let mut added_cue_indices = Vec::new();
    guards.sort_unstable();
    if !guards.is_empty() && syms_cues.len() + guards.len() <= 500 {
        for g in guards {
            let pos = g + added_cue_indices.len();
            syms_cues.insert(pos, "<sp>".to_string());
            stress_cues.insert(pos, 0);
            added_cue_indices.push(pos as u32);
        }
    }
    let tokens_with_cues = map_ids(&syms_cues);

    Ok(BayanSynthPacket {
        vowelled_text: vowelled_sentence.to_string(),
        tokens_with_cues,
        stress_with_cues: stress_cues,
        added_cue_indices,
        tokens_no_cues,
        stress_no_cues,
        speaker_id,
        speed,
    })
}

/// Normalize float32 waveform outputs from `tiny-voca.onnx` and assemble a 24 kHz 16-bit mono RIFF WAV.
pub fn bayan_render_wav(phrase_waveforms: &[Vec<f32>]) -> Result<Vec<u8>, MorphError> {
    if phrase_waveforms.is_empty() {
        return Err(MorphError::Internal {
            message: "No synthesized Arabic audio frames provided.".to_string(),
        });
    }

    // Leading 50 ms silence (`1200` samples at 24 kHz)
    let mut pcm_samples: Vec<i16> = vec![0; 1200];

    for raw in phrase_waveforms {
        if raw.is_empty()
            || raw.len() >= (SAMPLE_RATE as usize) * 32
            || raw.iter().any(|x| !x.is_finite())
        {
            return Err(MorphError::Internal {
                message: "Invalid waveform returned by Tiny-Voca ONNX.".to_string(),
            });
        }
        let first = raw.iter().position(|x| x.abs() > 0.006);
        let last = raw.iter().rposition(|x| x.abs() > 0.006);
        let (Some(f_idx), Some(l_idx)) = (first, last) else {
            continue;
        };
        let slice_start = f_idx.saturating_sub(1800);
        let slice_end = (l_idx + 2300).min(raw.len());
        let mut y: Vec<f32> = raw[slice_start..slice_end].to_vec();
        if y.is_empty() {
            continue;
        }
        let fade_in = 120.min(y.len());
        for (k, sample) in y[..fade_in].iter_mut().enumerate() {
            *sample *= (k as f32) / (fade_in.max(1) as f32);
        }
        let fade_out = 240.min(y.len());
        let out_start = y.len() - fade_out;
        for (k, sample) in y[out_start..].iter_mut().enumerate() {
            *sample *= 1.0 - (k as f32) / (fade_out.max(1) as f32);
        }

        let mean_sq = y.iter().map(|v| v * v).sum::<f32>() / (y.len() as f32);
        let rms = mean_sq.sqrt().max(1e-6);
        let peak = y.iter().map(|v| v.abs()).fold(1e-6f32, f32::max);
        let gain = (0.108 / rms).min(0.89 / peak);

        for sample in y {
            let scaled = (sample * gain * 32767.0).round().clamp(-32768.0, 32767.0) as i16;
            pcm_samples.push(scaled);
        }
        // Inter-sentence pause (`4800` samples = 200 ms at 24 kHz)
        pcm_samples.extend(std::iter::repeat_n(0i16, 4800));
    }

    let data_bytes_len = (pcm_samples.len() * 2) as u32;
    let riff_len = 36 + data_bytes_len;
    let byte_rate = SAMPLE_RATE * 2;

    let mut wav = Vec::with_capacity((44 + data_bytes_len) as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_len.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM = 1
    wav.extend_from_slice(&1u16.to_le_bytes()); // Mono = 1
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align = 2
    wav.extend_from_slice(&16u16.to_le_bytes()); // 16-bit
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes_len.to_le_bytes());
    for s in pcm_samples {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    Ok(wav)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_indic_and_western_numbers_into_msa_words() {
        assert_eq!(
            expand_arabic_numbers("قرأت ٣ كتب و25 مقالة"),
            // Matches upstream `numbers.py`: digits glued to a proclitic are spaced off.
            "قرأت ثلاثة كتب و خمسة وعشرون مقالة"
        );
    }

    #[test]
    fn catt_eo_round_trips_letters_and_applies_marks() {
        let ids = catt_eo_encode("كتب العلم");
        assert_eq!(ids.len(), 9); // 3 + 1 space + 5
                                  // Tag 13 = fatha, 15 = sukun, 16 = damma, 14 = kasra
        let tags = vec![13, 13, 13, 0, 0, 15, 14, 15, 16];
        let out = catt_eo_decode("كتب العلم", &tags);
        assert_eq!(bare_arabic(&out), "كتب العلم");
        assert!(out.contains(FATHA) && out.contains(KASRA) && out.contains(DAMMA));
    }

    #[test]
    fn phonemizes_scholar_and_world_with_distinct_pm2_guards() {
        let pkt = bayan_phonemize_phrase("طَافَ الْعَالِمُ حَوْلَ الْعَالَمِ.", "pm2").expect("phonemize");
        assert_eq!(pkt.speaker_id, 7);
        assert!(!pkt.added_cue_indices.is_empty());
        assert!(pkt.tokens_with_cues.len() > pkt.tokens_no_cues.len());
    }

    #[test]
    fn renders_valid_24khz_riff_wav() {
        let mut fake_sine = Vec::with_capacity(4800);
        for i in 0..4800 {
            fake_sine.push(((i as f32) * 0.05).sin() * 0.2);
        }
        let wav = bayan_render_wav(&[fake_sine]).expect("wav");
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        let sr = u32::from_le_bytes(wav[24..28].try_into().unwrap());
        assert_eq!(sr, 24_000);
    }
}
