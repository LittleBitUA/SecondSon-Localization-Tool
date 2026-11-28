//! Human-editable TXT / JSON / TSV formats.  Port of `secondson/txtio.py` (byte-identical output).
//!
//! ```text
//! ### N  — Category · key [· xK] · ORIGINAL (parts joined by ' $ ', line break = ⏎)
//! translation (one line per timed subtitle part; UI strings: real line breaks allowed)
//! <blank line>
//! ```

use crate::error::Result;
use crate::text::{self, Entry, TextTable};
use crate::xerr;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

pub const LB: char = '\u{23CE}';

/// One shared TXT can carry the texts of `lang_english_text_p.xpps` (photo mode, stencil art ...) after this line.  Everything
/// before it is the main file's text exactly as before; everything after it is a complete TXT of the `_p` file (same format,
/// its own numbering).
pub const P_MARK: &str = "# ===== lang_english_text_p.xpps =====";

/// (main part, `_p` part) of a shared TXT.  The marker line itself belongs to neither.
pub fn split_p_section(raw: &str) -> (&str, Option<&str>) {
    let mut pos = 0usize;
    for line in raw.split_inclusive('\n') {
        if line.trim_end_matches(['\r', '\n']).trim() == P_MARK {
            return (&raw[..pos], Some(&raw[pos + line.len()..]));
        }
        pos += line.len();
    }
    (raw, None)
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct EntryRef {
    /// 'B' or 'F'
    pub table: char,
    pub index: u32,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct SegmentGroup {
    pub n: u32,
    /// "UI" | "Subtitle"
    pub category: String,
    pub keys: Vec<String>,
    /// real text of each part (`\n` kept as real newline).  For the ~63 UI strings that get a run-time value
    /// inserted (docs/FORMAT.md section 6) the text shows `{1}`, `{2}` ... where the game puts the values.
    pub original: Vec<String>,
    pub entries: Vec<EntryRef>,
    /// slot count of each entry of the group (same order as `entries`); empty when the group has no slots or
    /// when the group was rebuilt from a project database (then the markers in `original` say it all)
    pub member_slots: Vec<usize>,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
pub struct ImportReport {
    pub changed_groups: u32,
    pub changed_entries: u32,
    pub unchanged: u32,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

// ---- Python str helpers ---------------------------------------------------------------------
pub fn py_isspace(c: char) -> bool {
    matches!(c,
        '\t' | '\n' | '\u{0b}' | '\u{0c}' | '\r' | '\u{1c}'..='\u{1f}' | ' ' | '\u{85}' | '\u{a0}'
        | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}')
}

pub fn py_rstrip(s: &str) -> &str {
    s.trim_end_matches(py_isspace)
}

// ---- escaping ---------------------------------------------------------------------------------
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let o = ch as u32;
        if ch == '\\' {
            out.push_str("\\\\");
        } else if ch == '\n' {
            out.push(LB);
        } else if ch == '\r' {
            out.push_str("\\u000D");
        } else if o < 32 || (0xE000..=0xF8FF).contains(&o) || o == 0x2028 || o == 0x2029 || o == 0xFEFF {
            out.push_str(&format!("\\u{:04X}", o));
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn unesc(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch == '\\' && i + 1 < c.len() {
            let n = c[i + 1];
            if n == '\\' {
                out.push('\\');
                i += 2;
                continue;
            }
            if n == 'u' && i + 5 < c.len() && c[i + 2..i + 6].iter().all(|h| h.is_ascii_hexdigit()) {
                let hex: String = c[i + 2..i + 6].iter().collect();
                let v = u32::from_str_radix(&hex, 16).unwrap();
                // lone surrogates cannot exist in a Rust string
                out.push(char::from_u32(v).unwrap_or('\u{FFFD}'));
                i += 6;
                continue;
            }
        }
        out.push(if ch == LB { '\n' } else { ch });
        i += 1;
    }
    out
}

// ---- grouping ---------------------------------------------------------------------------------
pub fn editable(e: &Entry) -> bool {
    !e.parts.is_empty() && e.parts.iter().all(|p| !p.is_empty()) && (e.hdr.is_some() || e.parts.len() == 1)
}

pub fn category(e: &Entry) -> &'static str {
    if e.hdr.is_some() {
        "Subtitle"
    } else {
        "UI"
    }
}

/// Groups in first-appearance order (== Python `txtio.groups`).
pub fn groups(table: &TextTable) -> Result<Vec<SegmentGroup>> {
    let mut order: Vec<SegmentGroup> = Vec::new();
    let mut members: Vec<Vec<usize>> = Vec::new();
    let mut seen: HashMap<(&'static str, Vec<Vec<u8>>), usize> = HashMap::new();
    for (ei, e) in table.entries.iter().enumerate() {
        if !editable(e) {
            continue;
        }
        let k = (category(e), e.parts.clone());
        let idx = match seen.get(&k) {
            Some(&i) => i,
            None => {
                let original: Vec<String> = e
                    .parts
                    .iter()
                    .map(|p| String::from_utf8(p.clone()))
                    .collect::<std::result::Result<_, _>>()
                    .map_err(|_| xerr!("entry {}: text is not valid UTF-8", e.key))?;
                order.push(SegmentGroup {
                    n: order.len() as u32 + 1,
                    category: category(e).to_string(),
                    keys: vec![],
                    original,
                    entries: vec![],
                    member_slots: vec![],
                });
                members.push(vec![]);
                seen.insert(k, order.len() - 1);
                order.len() - 1
            }
        };
        order[idx].keys.push(e.key.clone());
        order[idx].entries.push(EntryRef { table: e.table, index: e.index });
        members[idx].push(ei);
    }
    // run-time slots: the primary member (most slots, first on a tie) decides where the {n} markers are shown
    for (g, ms) in order.iter_mut().zip(members.iter()) {
        let single = g.original.len() == 1;
        let counts: Vec<usize> = ms.iter().map(|&i| table.entries[i].slots.as_ref().map_or(0, |s| s.len())).collect();
        if single && counts.iter().any(|&c| c > 0) {
            let mut best = 0usize;
            for (j, &c) in counts.iter().enumerate() {
                if c > counts[best] {
                    best = j;
                }
            }
            let pe = &table.entries[ms[best]];
            g.original = vec![text::slot_text(&pe.parts[0], pe.slots.as_ref().unwrap())];
            g.member_slots = counts;
        }
    }
    Ok(order)
}

// ---- TXT ------------------------------------------------------------------------------------------
pub const HEADER: &str = "# inFAMOUS: Second Son (CUSA00004) - Ukrainian translation (English language slot)\n\
# Format: blocks separated by a blank line; '### N' = entry number (do not change!).\n\
# Header: category . key [. xK occurrences] . ORIGINAL   (\u{23CE} = line break, ' $ ' = next timed subtitle part)\n\
# Under the header: the translation. An untranslated entry keeps the original text there.\n\
# Subtitle entries: EVERY LINE of the body is one subtitle part - keep the same number of lines.\n\
# UI entries: real line breaks in the body are line breaks in the game; \u{23CE} also works.\n\
# \\uF003 \\uF005 \\uF08C ... = game style / button icon codes - keep them exactly.\n";

fn join_esc(parts: &[String]) -> String {
    parts.iter().map(|p| esc(p)).collect::<Vec<_>>().join(" $ ")
}

pub fn export_txt(groups: &[SegmentGroup], translations: &BTreeMap<u32, Vec<String>>) -> String {
    let mut lines: Vec<String> = vec![HEADER.to_string()];
    for g in groups {
        let src = join_esc(&g.original);
        let cnt = if g.keys.len() > 1 { format!(" \u{b7} x{}", g.keys.len()) } else { String::new() };
        lines.push(format!("### {}  \u{2014} {} \u{b7} {}{} \u{b7} {}", g.n, g.category, g.keys[0], cnt, src));
        let parts = translations.get(&g.n).unwrap_or(&g.original);
        lines.push(parts.iter().map(|p| esc(p)).collect::<Vec<_>>().join("\n"));
        lines.push(String::new());
    }
    lines.join("\n")
}

/// `{number: (header_text, [body lines])}`
pub fn parse_txt(raw: &str) -> std::result::Result<BTreeMap<u32, (String, Vec<String>)>, String> {
    let raw = raw.replace("\r\n", "\n").replace('\r', "\n");
    // find header matches: (match_start, match_end, number, header text)
    let b = raw.as_bytes();
    let mut matches: Vec<(usize, usize, String, String)> = Vec::new();
    let mut pos = 0usize;
    let mut line_start = 0usize;
    while line_start <= b.len() {
        if line_start >= pos && raw[line_start..].starts_with("### ") {
            // digits
            let mut i = line_start + 4;
            let ds = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if i > ds {
                let num = raw[ds..i].to_string();
                // \s+ (python str whitespace)
                let mut j = i;
                for ch in raw[i..].chars() {
                    if py_isspace(ch) {
                        j += ch.len_utf8();
                    } else {
                        break;
                    }
                }
                if j > i && raw[j..].starts_with("\u{2014} ") {
                    let hs = j + "\u{2014} ".len();
                    let he = raw[hs..].find('\n').map_or(raw.len(), |p| hs + p);
                    matches.push((line_start, he, num, raw[hs..he].to_string()));
                    pos = he;
                    // continue scanning after the match end (`he` is at a '\n' or at the end)
                    if he < raw.len() {
                        line_start = he + 1;
                        continue;
                    }
                    break;
                }
            }
        }
        match raw[line_start..].find('\n') {
            Some(p) => line_start = line_start + p + 1,
            None => break,
        }
    }
    let mut out = BTreeMap::new();
    for (i, m) in matches.iter().enumerate() {
        let end = if i + 1 < matches.len() { matches[i + 1].0 } else { raw.len() };
        let body = raw[m.1..end].trim_start_matches('\n');
        let body = body.trim_end_matches('\n');
        let n: u32 = m.2.parse().map_err(|_| format!("bad entry number {}", m.2))?;
        if out.contains_key(&n) {
            return Err(format!("duplicate entry number {}", n));
        }
        let lines: Vec<String> = if body.is_empty() { vec![] } else { body.split('\n').map(|s| s.to_string()).collect() };
        out.insert(n, (m.3.clone(), lines));
    }
    Ok(out)
}

pub(crate) fn apply(
    groups: &[SegmentGroup],
    wanted: &BTreeMap<u32, Vec<String>>,
    report: &mut ImportReport,
    heads: Option<&HashMap<u32, String>>,
) -> BTreeMap<u32, Vec<String>> {
    let mut result = BTreeMap::new();
    for g in groups {
        let n = g.n;
        let new = match wanted.get(&n) {
            Some(w) => w,
            None => continue,
        };
        // run-time slots: `original` shows {1}.. markers; the plain text is what the game file stores
        let k = if g.original.len() == 1 { text::marker_count(&g.original[0]) } else { 0 };
        let plain: Vec<String> = if k > 0 { vec![text::strip_markers(&g.original[0])] } else { g.original.clone() };
        if let Some(h) = heads {
            let src = join_esc(&g.original);
            let src_plain = join_esc(&plain);
            if let Some(head) = h.get(&n) {
                let hh = py_rstrip(head);
                if !(hh.ends_with(py_rstrip(&src)) || hh.ends_with(py_rstrip(&src_plain))) {
                    report.warnings.push(format!("entry {}: English text differs from the XPPS", n));
                }
            }
        }
        if new.len() != g.original.len() {
            report.errors.push(format!(
                "entry {} ({}): {} part(s) expected, {} given",
                n,
                g.keys[0],
                g.original.len(),
                new.len()
            ));
            continue;
        }
        if *new == g.original || *new == plain {
            report.unchanged += 1;
            continue;
        }
        if new.iter().any(|p| p.is_empty()) {
            report.errors.push(format!("entry {} ({}): empty translation", n, g.keys[0]));
            continue;
        }
        if k > 0 {
            if let Err(msg) = text::parse_slot_text(&new[0], k) {
                report.errors.push(format!("entry {} ({}): run-time slots: {}. Original: {}", n, g.keys[0], msg, g.original[0]));
                continue;
            }
        }
        report.changed_groups += 1;
        report.changed_entries += g.entries.len() as u32;
        result.insert(n, new.clone());
    }
    result
}

pub fn import_txt(groups: &[SegmentGroup], raw: &str) -> (BTreeMap<u32, Vec<String>>, ImportReport) {
    let mut report = ImportReport::default();
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    // a shared TXT: the `_p` section after the marker is not part of this file
    let raw = split_p_section(raw).0;
    let blocks = match parse_txt(raw) {
        Ok(b) => b,
        Err(e) => {
            report.errors.push(e);
            return (BTreeMap::new(), report);
        }
    };
    let mut wanted: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    let mut heads: HashMap<u32, String> = HashMap::new();
    for g in groups {
        match blocks.get(&g.n) {
            None => {
                report.errors.push(format!("entry {} missing in TXT", g.n));
                continue;
            }
            Some((head, body)) => {
                heads.insert(g.n, head.clone());
                if g.original.len() == 1 {
                    let v = if body.is_empty() {
                        String::new()
                    } else {
                        body.iter().map(|l| unesc(l)).collect::<Vec<_>>().join("\n")
                    };
                    wanted.insert(g.n, vec![v]);
                } else {
                    wanted.insert(g.n, body.iter().map(|l| unesc(l)).collect());
                }
            }
        }
    }
    let res = apply(groups, &wanted, &mut report, Some(&heads));
    (res, report)
}

// ---- JSON ----------------------------------------------------------------------------------------
#[derive(Serialize)]
struct JsonItem<'a> {
    n: u32,
    category: &'a str,
    keys: &'a [String],
    original: &'a [String],
    translation: &'a [String],
}

pub fn export_json(groups: &[SegmentGroup], translations: &BTreeMap<u32, Vec<String>>) -> String {
    let items: Vec<JsonItem> = groups
        .iter()
        .map(|g| JsonItem {
            n: g.n,
            category: &g.category,
            keys: &g.keys,
            original: &g.original,
            translation: translations.get(&g.n).unwrap_or(&g.original),
        })
        .collect();
    let mut buf = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
    items.serialize(&mut ser).expect("json serialisation");
    String::from_utf8(buf).expect("utf8")
}

pub fn import_json(groups: &[SegmentGroup], raw: &str) -> (BTreeMap<u32, Vec<String>>, ImportReport) {
    let mut report = ImportReport::default();
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let v: serde_json::Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(e) => {
            report.errors.push(format!("bad JSON: {}", e));
            return (BTreeMap::new(), report);
        }
    };
    let mut wanted: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    let arr = match v.as_array() {
        Some(a) => a,
        None => {
            report.errors.push("bad JSON: top level must be a list".to_string());
            return (BTreeMap::new(), report);
        }
    };
    for d in arr {
        let n = d.get("n").and_then(|x| x.as_u64().or_else(|| x.as_str().and_then(|s| s.trim().parse().ok())));
        let tr = d.get("translation").and_then(|t| t.as_array()).and_then(|a| {
            a.iter().map(|s| s.as_str().map(|s| s.to_string())).collect::<Option<Vec<String>>>()
        });
        match (n, tr) {
            (Some(n), Some(tr)) if n <= u32::MAX as u64 => {
                wanted.insert(n as u32, tr);
            }
            _ => report.errors.push("bad JSON item (needs 'n' and a 'translation' list of strings)".to_string()),
        }
    }
    let res = apply(groups, &wanted, &mut report, None);
    (res, report)
}

// ---- TSV ---------------------------------------------------------------------------------------------
fn tsv_join(parts: &[String]) -> String {
    parts.iter().map(|p| esc(p).replace('\t', "\\t")).collect::<Vec<_>>().join(" $ ")
}

pub fn export_tsv(groups: &[SegmentGroup], translations: &BTreeMap<u32, Vec<String>>) -> String {
    let mut rows = vec!["N\tCategory\tKey\tCount\tOriginal\tTranslation".to_string()];
    for g in groups {
        let o = tsv_join(&g.original);
        let t = tsv_join(translations.get(&g.n).unwrap_or(&g.original));
        rows.push(format!("{}\t{}\t{}\t{}\t{}\t{}", g.n, g.category, g.keys[0], g.keys.len(), o, t));
    }
    rows.join("\n") + "\n"
}

fn py_repr_prefix(s: &str) -> String {
    let t: String = s.chars().take(60).collect();
    format!("'{}'", t.replace('\\', "\\\\").replace('\'', "\\'"))
}

pub fn import_tsv(groups: &[SegmentGroup], raw: &str) -> (BTreeMap<u32, Vec<String>>, ImportReport) {
    let mut report = ImportReport::default();
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut wanted: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    let text = raw.replace("\r\n", "\n");
    for ln in text.split('\n').skip(1) {
        if ln.chars().all(py_isspace) {
            continue;
        }
        let c: Vec<&str> = ln.split('\t').collect();
        if c.len() < 6 {
            report.errors.push(format!("bad TSV row: {}", py_repr_prefix(ln)));
            continue;
        }
        let n: u32 = match c[0].trim().parse() {
            Ok(n) => n,
            Err(_) => {
                report.errors.push(format!("bad TSV row: {}", py_repr_prefix(ln)));
                continue;
            }
        };
        let parts: Vec<String> = c[5].split(" $ ").map(|p| unesc(&p.replace("\\t", "\t"))).collect();
        wanted.insert(n, parts);
    }
    // single-part entries may legitimately contain ' $ ' - rejoin
    let by_n: HashMap<u32, &SegmentGroup> = groups.iter().map(|g| (g.n, g)).collect();
    for (n, parts) in wanted.iter_mut() {
        if let Some(g) = by_n.get(n) {
            if g.original.len() == 1 && parts.len() > 1 {
                *parts = vec![parts.join(" $ ")];
            }
        }
    }
    let res = apply(groups, &wanted, &mut report, None);
    (res, report)
}

// ---- flat CSV (one row per subtitle part / UI string): id,offset,byte_length,sound_id,original,translation ----
//
// The rows are matched to the project's groups by key (`sound_id`) AND by the original text, never by the
// `offset` column.  Untranslated rows (translation empty or equal to the original) are left alone.  A row that
// cannot be placed safely (a string with run-time values whose translation lacks the `{1}` markers, a group
// whose parts the CSV only has partly) is skipped with a warning instead of failing the whole import.

/// RFC 4180 parser: quoted cells may contain commas, doubled quotes and line breaks.
pub fn parse_csv(raw: &str) -> Vec<Vec<String>> {
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let (mut rows, mut row, mut cell) = (Vec::new(), Vec::new(), String::new());
    let (mut quoted, mut was_quoted) = (false, false);
    let mut it = raw.chars().peekable();
    while let Some(c) = it.next() {
        if quoted {
            if c == '"' {
                if it.peek() == Some(&'"') {
                    cell.push('"');
                    it.next();
                } else {
                    quoted = false;
                }
            } else {
                cell.push(c);
            }
            continue;
        }
        match c {
            '"' if cell.is_empty() && !was_quoted => {
                quoted = true;
                was_quoted = true;
            }
            ',' => {
                row.push(std::mem::take(&mut cell));
                was_quoted = false;
            }
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut cell));
                was_quoted = false;
                if !(row.len() == 1 && row[0].is_empty()) {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
            }
            _ => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// True when the text starts with the flat CSV header (`sound_id`, `original`, `translation` columns).
pub fn looks_like_flat_csv(raw: &str) -> bool {
    let head = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let first = head.lines().next().unwrap_or("").to_ascii_lowercase();
    first.contains("sound_id") && first.contains("original") && first.contains("translation")
}

/// Translation text of either kind: the flat CSV above, or the project's TXT format.
pub fn import_translation(groups: &[SegmentGroup], raw: &str) -> (BTreeMap<u32, Vec<String>>, ImportReport) {
    if looks_like_flat_csv(raw) {
        import_flat_csv(groups, raw)
    } else {
        import_txt(groups, raw.strip_prefix('\u{feff}').unwrap_or(raw))
    }
}

pub fn import_flat_csv(groups: &[SegmentGroup], raw: &str) -> (BTreeMap<u32, Vec<String>>, ImportReport) {
    let mut report = ImportReport::default();
    let rows = parse_csv(raw);
    let header: Vec<String> = rows.first().map(|r| r.iter().map(|c| c.trim().to_ascii_lowercase()).collect()).unwrap_or_default();
    let col = |name: &str| header.iter().position(|h| h == name);
    let (Some(ki), Some(oi), Some(ti)) = (col("sound_id"), col("original"), col("translation")) else {
        report.errors.push("CSV: потрібні колонки sound_id, original, translation".into());
        return (BTreeMap::new(), report);
    };
    let norm = |s: &str| s.replace('\r', "");
    // consecutive rows with one sound_id are the parts of one entry
    struct Run {
        key: String,
        originals: Vec<String>,
        translations: Vec<String>,
        used: bool,
    }
    let mut runs: Vec<Run> = Vec::new();
    for r in rows.iter().skip(1) {
        if r.len() <= ki.max(oi).max(ti) {
            report.warnings.push(format!("CSV: короткий рядок пропущено: {}", r.first().cloned().unwrap_or_default()));
            continue;
        }
        let (key, orig, tr) = (r[ki].clone(), norm(&r[oi]), norm(&r[ti]));
        match runs.last_mut() {
            Some(last) if last.key == key => {
                last.originals.push(orig);
                last.translations.push(tr);
            }
            _ => runs.push(Run { key, originals: vec![orig], translations: vec![tr], used: false }),
        }
    }
    let mut by_key: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, r) in runs.iter().enumerate() {
        by_key.entry(r.key.clone()).or_default().push(i);
    }
    let mut wanted: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    let (mut no_row, mut partial, mut need_markers_n, mut untouched) = (0u32, 0u32, 0u32, 0u32);
    let mut need_markers: Vec<String> = Vec::new();
    let (mut conflicts, mut conflict_keys) = (0u32, Vec::<String>::new());
    let mut partial_keys = Vec::new();
    for g in groups {
        let k = if g.original.len() == 1 { text::marker_count(&g.original[0]) } else { 0 };
        let plain: Vec<String> = if k > 0 { vec![text::strip_markers(&g.original[0])] } else { g.original.clone() };
        let shown: Vec<String> = g.original.iter().map(|s| norm(s)).collect();
        let plain: Vec<String> = plain.iter().map(|s| norm(s)).collect();
        let cands: Vec<usize> = g.keys.iter().flat_map(|key| by_key.get(key).cloned().unwrap_or_default()).collect();
        let hit = cands.iter().copied().find(|&i| !runs[i].used && (runs[i].originals == shown || runs[i].originals == plain));
        let Some(i) = hit else {
            if cands.is_empty() {
                no_row += 1;
            } else {
                partial += 1;
                if partial_keys.len() < 5 {
                    partial_keys.push(g.keys[0].clone());
                }
            }
            continue;
        };
        runs[i].used = true;
        // the same English text under several keys is ONE group in the game file: it can hold one translation
        for &j in &cands {
            if j != i && !runs[j].used && runs[j].originals == runs[i].originals {
                runs[j].used = true;
                if runs[j].translations != runs[j].originals && runs[j].translations != runs[i].translations && runs[i].translations != runs[i].originals {
                    conflicts += 1;
                    if conflict_keys.len() < 4 {
                        conflict_keys.push(format!("{} / {}", runs[i].key, runs[j].key));
                    }
                }
            }
        }
        let tr = runs[i].translations.clone();
        if tr.iter().any(|t| t.trim().is_empty()) || tr == runs[i].originals {
            untouched += 1;
            continue;
        }
        if k > 0 && text::parse_slot_text(&tr[0], k).is_err() {
            need_markers_n += 1;
            if need_markers.len() < 5 {
                need_markers.push(g.keys[0].clone());
            }
            continue;
        }
        wanted.insert(g.n, tr);
    }
    let applied = apply(groups, &wanted, &mut report, None);
    // a partial CSV must not block the build: problems found while applying become warnings
    let errs = std::mem::take(&mut report.errors);
    report.warnings.extend(errs);
    if need_markers_n > 0 {
        report.warnings.push(format!(
            "{} рядків зі змінними (число/назва в тексті) пропущено: у перекладі немає позицій {{1}}, {{2}} — додайте їх у редакторі (наприклад {})",
            need_markers_n,
            need_markers.join(", ")
        ));
    }
    if conflicts > 0 {
        report.warnings.push(format!(
            "{} груп мають однаковий англійський текст під різними ключами, але різний переклад у CSV — взято перший (наприклад {})",
            conflicts,
            conflict_keys.join("; ")
        ));
    }
    if partial > 0 {
        report.warnings.push(format!(
            "{} груп є в CSV лише частково або з іншим текстом оригіналу — пропущено (наприклад {})",
            partial,
            partial_keys.join(", ")
        ));
    }
    if no_row > 0 {
        report.warnings.push(format!("{} груп гри немає в CSV — лишилися англійськими", no_row));
    }
    let unused = runs.iter().filter(|r| !r.used).count();
    if unused > 0 {
        report.warnings.push(format!("{} блоків CSV не відповідають жодній групі гри (інший оригінал або службові рядки)", unused));
    }
    report.unchanged += untouched;
    (applied, report)
}
