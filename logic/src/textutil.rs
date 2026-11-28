//! Small text helpers shared by QA, TM, search and statistics.
use regex::Regex;
use std::sync::OnceLock;

pub fn is_pua(c: char) -> bool {
    ('\u{E000}'..='\u{F8FF}').contains(&c)
}

pub fn is_cyrillic(c: char) -> bool {
    ('\u{0400}'..='\u{04FF}').contains(&c)
}

pub fn is_latin_letter(c: char) -> bool {
    c.is_ascii_alphabetic() || ('\u{00C0}'..='\u{024F}').contains(&c) && c.is_alphabetic()
}

/// Virtual "file" a segment belongs to: the first two `_`-separated tokens of its id.
/// Derived purely from the id; it is only used for grouping in the UI.
pub fn prefix_of(key: &str) -> String {
    let mut it = key.splitn(3, '_');
    match (it.next(), it.next()) {
        (Some(a), Some(b)) => format!("{}_{}", a, b),
        (Some(a), None) => a.to_string(),
        _ => String::new(),
    }
}

/// `{1}`, `{2}` ... markers of the run-time slots (docs/FORMAT.md section 6), in text order.
pub fn slot_nums(s: &str) -> Vec<usize> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"\{(\d+)\}").unwrap());
    re.captures_iter(s).filter_map(|c| c[1].parse::<usize>().ok()).filter(|&n| n > 0).collect()
}

/// Lower-cased text used for case-insensitive search (SQLite LIKE only folds ASCII).
pub fn fold(s: &str) -> String {
    s.to_lowercase()
}

/// Normalised form for translation-memory matching: tags removed, lower case, single spaces.
pub fn norm(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last_space = true;
    for c in s.chars() {
        if is_pua(c) {
            continue;
        }
        if c.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            for l in c.to_lowercase() {
                out.push(l);
            }
            last_space = false;
        }
    }
    out.trim().to_string()
}

pub fn count_words(s: &str) -> i64 {
    let mut n = 0;
    let mut inw = false;
    for c in s.chars() {
        if is_pua(c) {
            inw = false;
            continue;
        }
        if c.is_alphanumeric() {
            if !inw {
                n += 1;
                inw = true;
            }
        } else if c == '\'' || c == '\u{2019}' || c == '\u{02BC}' || c == '-' {
            // stays inside a word
        } else {
            inw = false;
        }
    }
    n
}

fn placeholder_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"%\d*\$?[sdifuxX]|\{[A-Za-z0-9_.]+\}|<[^<>\n]{1,40}>").unwrap())
}

/// Ordered list of protected tokens in a text: private-use style/icon codes (``, ...) and
/// printf/brace/angle placeholders.  Real new-lines are NOT tags (they are compared separately).
pub fn tags(s: &str) -> Vec<String> {
    let mut found: Vec<(usize, String)> = Vec::new();
    for (i, c) in s.char_indices() {
        if is_pua(c) {
            found.push((i, format!("\\u{:04X}", c as u32)));
        }
    }
    for m in placeholder_re().find_iter(s) {
        found.push((m.start(), m.as_str().to_string()));
    }
    found.sort_by_key(|t| t.0);
    found.into_iter().map(|t| t.1).collect()
}

/// Number of REAL line-feed characters (never the two-character sequence backslash + n).
pub fn newlines(s: &str) -> usize {
    s.chars().filter(|&c| c == '\n').count()
}

/// Literal backslash sequences that look like escapes (`\n`, `\r`, `\t`): suspicious in game text.
pub fn literal_escapes(s: &str) -> Vec<String> {
    let mut v = Vec::new();
    let b: Vec<char> = s.chars().collect();
    for i in 0..b.len().saturating_sub(1) {
        if b[i] == '\\' && matches!(b[i + 1], 'n' | 'r' | 't') {
            v.push(format!("\\{}", b[i + 1]));
        }
    }
    v
}

/// Characters the game fonts can draw (derived from the glyph tables of font 0 after the Ukrainian
/// patch).  Private-use icon codes and the new line are handled by the engine and are allowed.
pub fn font_supports(c: char) -> bool {
    let u = c as u32;
    if is_pua(c) || c == '\n' {
        return true;
    }
    matches!(u,
        0x20..=0x7E | 0xA0..=0xAC | 0xAE..=0x12B | 0x12E..=0x137 | 0x139..=0x149 | 0x14C..=0x17E
        | 0x2013 | 0x2014 | 0x2018..=0x201A | 0x201C..=0x201E | 0x2026 | 0x2122)
        || is_ukrainian_letter(c)
}

pub fn is_ukrainian_letter(c: char) -> bool {
    "АБВГҐДЕЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЬЮЯабвгґдеєжзиіїйклмнопрстуфхцчшщьюя".contains(c)
}

/// Levenshtein distance with an upper bound (returns `bound + 1` when exceeded).
pub fn lev_bounded(a: &[char], b: &[char], bound: usize) -> usize {
    let (n, m) = (a.len(), b.len());
    if n.abs_diff(m) > bound {
        return bound + 1;
    }
    if n == 0 {
        return m;
    }
    if m == 0 {
        return n;
    }
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut cur = vec![0usize; m + 1];
    for i in 1..=n {
        cur[0] = i;
        let mut row_min = cur[0];
        for j in 1..=m {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            row_min = row_min.min(cur[j]);
        }
        if row_min > bound {
            return bound + 1;
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[m]
}

/// Similarity in percent (0..=100) of two normalised strings.
pub fn similarity(a: &str, b: &str) -> u32 {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let max = ac.len().max(bc.len());
    if max == 0 {
        return 100;
    }
    let d = lev_bounded(&ac, &bc, max);
    (((max - d.min(max)) as f64 / max as f64) * 100.0).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix() {
        assert_eq!(prefix_of("m_at_alongtheway_01_hro"), "m_at");
        assert_eq!(prefix_of("u_pause_confirm"), "u_pause");
        assert_eq!(prefix_of("single"), "single");
    }

    #[test]
    fn tags_and_newlines() {
        let t = tags("\u{F003}MISSION %s {player_name}\u{F005}\nx");
        assert_eq!(t, vec!["\\uF003", "%s", "{player_name}", "\\uF005"]);
        assert_eq!(newlines("a\nb\n"), 2);
        assert_eq!(newlines("a\\nb"), 0, "a literal backslash-n is not a newline");
        assert_eq!(literal_escapes("a\\nb\\t"), vec!["\\n", "\\t"]);
    }

    #[test]
    fn similarity_works() {
        assert_eq!(similarity("hello world", "hello world"), 100);
        assert!(similarity("hello world", "hello word") > 85);
        assert!(similarity("abc", "xyz") < 10);
    }

    #[test]
    fn charset() {
        assert!(font_supports('Ґ') && font_supports('ї') && font_supports('’') && font_supports('«'));
        assert!(!font_supports('ʼ'), "U+02BC has no glyph");
        assert!(!font_supports('ъ'));
    }

    #[test]
    fn words() {
        assert_eq!(count_words("Це — тест, п'ять слів."), 4);
    }
}
