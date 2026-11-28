//! Terminology: CRUD, CSV/TSV/XLSX import & export, term detection, duplicate/conflict detection and
//! a morphology-tolerant check that a Ukrainian term is used in a translation.
use crate::types::GlossaryEntry;
use regex::Regex;
use rusqlite::{params, Connection};

pub type Result<T> = std::result::Result<T, String>;
fn e<E: std::fmt::Display>(x: E) -> String {
    x.to_string()
}

pub const CATEGORIES: &[&str] = &[
    "Персонажі", "Локації", "Організації", "Здібності", "Предмети", "Інтерфейс", "Назви та написи", "Ігрова механіка", "Інше",
];

pub fn list(conn: &Connection, text: Option<&str>, category: Option<&str>) -> Result<Vec<GlossaryEntry>> {
    let mut st = conn
        .prepare("SELECT id,en,ua,category,context,comment,approved,source,variants FROM glossary ORDER BY lower(en), id")
        .map_err(e)?;
    let rows = st
        .query_map([], |r| {
            Ok(GlossaryEntry {
                id: r.get(0)?,
                en: r.get(1)?,
                ua: r.get(2)?,
                category: r.get(3)?,
                context: r.get(4)?,
                comment: r.get(5)?,
                approved: r.get::<_, i64>(6)? != 0,
                source: r.get(7)?,
                variants: r.get(8)?,
            })
        })
        .map_err(e)?;
    let q = text.map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty());
    let mut out = Vec::new();
    for r in rows {
        let g = r.map_err(e)?;
        if let Some(c) = category {
            if !c.is_empty() && g.category != c {
                continue;
            }
        }
        if let Some(q) = &q {
            let hay = format!("{} {} {} {} {} {} {}", g.en, g.ua, g.category, g.context, g.comment, g.source, g.variants).to_lowercase();
            if !hay.contains(q) {
                continue;
            }
        }
        out.push(g);
    }
    Ok(out)
}

pub fn upsert(conn: &Connection, g: &GlossaryEntry) -> Result<i64> {
    if g.en.trim().is_empty() || g.ua.trim().is_empty() {
        return Err("англійський термін і український відповідник обов'язкові".into());
    }
    if g.id > 0 {
        conn.execute(
            "UPDATE glossary SET en=?1,ua=?2,category=?3,context=?4,comment=?5,approved=?6,source=?7,variants=?8 WHERE id=?9",
            params![g.en.trim(), g.ua.trim(), g.category, g.context, g.comment, g.approved as i64, g.source, g.variants, g.id],
        )
        .map_err(e)?;
        Ok(g.id)
    } else {
        conn.execute(
            "INSERT INTO glossary(en,ua,category,context,comment,approved,source,variants) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![g.en.trim(), g.ua.trim(), g.category, g.context, g.comment, g.approved as i64, g.source, g.variants],
        )
        .map_err(e)?;
        Ok(conn.last_insert_rowid())
    }
}

pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM glossary WHERE id=?1", [id]).map_err(e)?;
    Ok(())
}

/// Duplicates (same EN, same UA) and conflicts (same EN, different UA).  Returns (duplicates, conflicts)
/// as lists of entry ids.
pub fn detect_problems(all: &[GlossaryEntry]) -> (Vec<Vec<i64>>, Vec<Vec<i64>>) {
    use std::collections::BTreeMap;
    let mut m: BTreeMap<String, Vec<&GlossaryEntry>> = BTreeMap::new();
    for g in all {
        m.entry(g.en.trim().to_lowercase()).or_default().push(g);
    }
    let (mut dups, mut confl) = (vec![], vec![]);
    for (_, v) in m {
        if v.len() < 2 {
            continue;
        }
        let mut uas: Vec<String> = v.iter().map(|g| g.ua.trim().to_lowercase()).collect();
        uas.sort();
        uas.dedup();
        let ids: Vec<i64> = v.iter().map(|g| g.id).collect();
        if uas.len() == 1 {
            dups.push(ids);
        } else {
            confl.push(ids);
        }
    }
    (dups, confl)
}

/// Approved terms prepared for fast whole-word, case-insensitive lookup.  Building it costs microseconds
/// (no regular expressions) and it owns its data, so it can be cached for the lifetime of the glossary.
#[derive(Clone, Default)]
pub struct CompiledTerms {
    items: Vec<(String, GlossaryEntry)>,
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `needle` occurs in `hay` with no word character directly before or after it (both lower-cased).
fn contains_word(hay: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut from = 0;
    while let Some(i) = hay[from..].find(needle) {
        let start = from + i;
        let end = start + needle.len();
        let before_ok = hay[..start].chars().next_back().map_or(true, |c| !is_word_char(c));
        let after_ok = hay[end..].chars().next().map_or(true, |c| !is_word_char(c));
        if before_ok && after_ok {
            return true;
        }
        // continue after the first character of this hit
        from = start + hay[start..].chars().next().map_or(1, |c| c.len_utf8());
        if from >= hay.len() {
            break;
        }
    }
    false
}

impl CompiledTerms {
    pub fn new(all: &[GlossaryEntry]) -> Self {
        CompiledTerms {
            items: all.iter().filter(|g| g.approved && !g.en.trim().is_empty()).map(|g| (g.en.trim().to_lowercase(), g.clone())).collect(),
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Approved terms that occur as whole words in an English text.
    pub fn find(&self, source: &str) -> Vec<&GlossaryEntry> {
        let low = source.to_lowercase();
        self.items.iter().filter(|(en, _)| contains_word(&low, en)).map(|(_, g)| g).collect()
    }
}

/// Approved glossary terms that occur (as whole words, case-insensitive) in an English text.
pub fn find_terms<'a>(all: &'a [GlossaryEntry], source: &str) -> Vec<&'a GlossaryEntry> {
    let low = source.to_lowercase();
    all.iter().filter(|g| g.approved && contains_word(&low, &g.en.trim().to_lowercase())).collect()
}

fn stem_len(n: usize) -> usize {
    if n >= 9 {
        n - 3
    } else if n >= 6 {
        n - 2
    } else if n >= 4 {
        n - 1
    } else {
        n
    }
}

fn words_lc(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_alphanumeric() || c == '\'' || c == '\u{2019}' || c == '-' {
            for l in c.to_lowercase() {
                cur.push(l);
            }
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Does `target` contain the Ukrainian term (in any case form) or one of its listed variants?
/// Case endings are tolerated by comparing word stems, so «Делсін» matches «Делсіна», «Делсіну».
pub fn term_used(target: &str, g: &GlossaryEntry) -> bool {
    let tw = words_lc(target);
    let forms: Vec<&str> = std::iter::once(g.ua.as_str()).chain(g.variants.split(';').map(|v| v.trim()).filter(|v| !v.is_empty())).collect();
    for f in forms {
        let fw = words_lc(f);
        if fw.is_empty() {
            continue;
        }
        let all = fw.iter().all(|w| {
            let n = w.chars().count();
            let stem: String = w.chars().take(stem_len(n)).collect();
            tw.iter().any(|t| t.starts_with(&stem))
        });
        if all {
            return true;
        }
    }
    false
}

// ------------------------------------------------------------------ import / export
const HEADERS: &[&str] = &["en", "ua", "category", "context", "comment", "approved", "source", "variants"];

fn truthy(s: &str) -> bool {
    matches!(s.trim().to_lowercase().as_str(), "1" | "true" | "yes" | "так" | "+" | "x" | "затверджено" | "approved")
}

fn header_index(h: &str) -> Option<usize> {
    let k = h.trim().trim_start_matches('\u{feff}').to_lowercase();
    let k = match k.as_str() {
        "english" | "англійський термін" | "англійська" | "term" | "en" => "en",
        "ukrainian" | "український відповідник" | "переклад" | "українська" | "ua" | "uk" => "ua",
        "категорія" | "category" => "category",
        "контекст" | "context" => "context",
        "коментар" | "comment" => "comment",
        "статус" | "статус затвердження" | "approved" | "status" => "approved",
        "джерело" | "source" => "source",
        "варіанти" | "варіанти написання" | "variants" => "variants",
        _ => return None,
    };
    HEADERS.iter().position(|x| *x == k)
}

/// Rows of strings -> entries.  The first row may be a header; otherwise columns follow HEADERS.
pub fn rows_to_entries(rows: Vec<Vec<String>>) -> Vec<GlossaryEntry> {
    let mut map: Vec<usize> = (0..HEADERS.len()).collect();
    let mut start = 0;
    if let Some(first) = rows.first() {
        let idx: Vec<Option<usize>> = first.iter().map(|h| header_index(h)).collect();
        if idx.iter().any(|x| x.is_some()) && idx.iter().filter(|x| x.is_some()).count() >= 2 {
            map = vec![usize::MAX; first.len()];
            for (c, i) in idx.iter().enumerate() {
                map[c] = i.unwrap_or(usize::MAX);
            }
            start = 1;
        }
    }
    let mut out = Vec::new();
    for r in rows.into_iter().skip(start) {
        let mut v = vec![String::new(); HEADERS.len()];
        for (c, cell) in r.iter().enumerate() {
            if let Some(&i) = map.get(c) {
                if i < HEADERS.len() {
                    v[i] = cell.trim().to_string();
                }
            }
        }
        if v[0].is_empty() || v[1].is_empty() {
            continue;
        }
        out.push(GlossaryEntry {
            id: 0,
            en: v[0].clone(),
            ua: v[1].clone(),
            category: v[2].clone(),
            context: v[3].clone(),
            comment: v[4].clone(),
            approved: truthy(&v[5]),
            source: v[6].clone(),
            variants: v[7].clone(),
        });
    }
    out
}

pub fn parse_delimited(text: &str, delim: u8) -> Result<Vec<Vec<String>>> {
    let mut rd = csv::ReaderBuilder::new().delimiter(delim).has_headers(false).flexible(true).from_reader(text.trim_start_matches('\u{feff}').as_bytes());
    let mut rows = Vec::new();
    for r in rd.records() {
        rows.push(r.map_err(e)?.iter().map(|s| s.to_string()).collect());
    }
    Ok(rows)
}

pub fn read_xlsx(path: &std::path::Path) -> Result<Vec<Vec<String>>> {
    use calamine::{open_workbook_auto, Reader};
    let mut wb = open_workbook_auto(path).map_err(e)?;
    let range = wb.worksheet_range_at(0).ok_or("у книзі немає аркушів")?.map_err(e)?;
    Ok(range.rows().map(|r| r.iter().map(|c| c.to_string()).collect()).collect())
}

pub fn write_delimited(all: &[GlossaryEntry], delim: u8) -> Result<String> {
    let mut w = csv::WriterBuilder::new().delimiter(delim).from_writer(vec![]);
    w.write_record(HEADERS).map_err(e)?;
    for g in all {
        w.write_record([g.en.as_str(), g.ua.as_str(), g.category.as_str(), g.context.as_str(), g.comment.as_str(), if g.approved { "1" } else { "0" }, g.source.as_str(), g.variants.as_str()])
            .map_err(e)?;
    }
    String::from_utf8(w.into_inner().map_err(e)?).map_err(e)
}

pub fn write_xlsx(all: &[GlossaryEntry], path: &std::path::Path) -> Result<()> {
    use rust_xlsxwriter::Workbook;
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    for (c, h) in HEADERS.iter().enumerate() {
        ws.write_string(0, c as u16, *h).map_err(e)?;
    }
    for (i, g) in all.iter().enumerate() {
        let r = (i + 1) as u32;
        let cells = [&g.en, &g.ua, &g.category, &g.context, &g.comment, &(if g.approved { "1".to_string() } else { "0".to_string() }), &g.source, &g.variants];
        for (c, v) in cells.iter().enumerate() {
            ws.write_string(r, c as u16, v.as_str()).map_err(e)?;
        }
    }
    wb.save(path).map_err(e)?;
    Ok(())
}

/// Insert imported entries, skipping exact duplicates; returns (added, skipped).
pub fn import_entries(conn: &Connection, entries: Vec<GlossaryEntry>) -> Result<(usize, usize)> {
    let existing = list(conn, None, None)?;
    let (mut a, mut s) = (0, 0);
    for g in entries {
        let dup = existing.iter().any(|x| x.en.trim().eq_ignore_ascii_case(g.en.trim()) && x.ua.trim().to_lowercase() == g.ua.trim().to_lowercase());
        if dup {
            s += 1;
        } else {
            upsert(conn, &g)?;
            a += 1;
        }
    }
    Ok((a, s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn g(en: &str, ua: &str) -> GlossaryEntry {
        GlossaryEntry { id: 0, en: en.into(), ua: ua.into(), category: "Персонажі".into(), context: "".into(), comment: "".into(), approved: true, source: "".into(), variants: "".into() }
    }

    #[test]
    fn morphology_tolerant() {
        let t = g("Delsin", "Делсін");
        assert!(term_used("Це зробив Делсін.", &t));
        assert!(term_used("Дай це Делсіну!", &t), "dative form");
        assert!(term_used("У Делсіна є сила", &t), "genitive form");
        assert!(!term_used("Це зробив Фетч.", &t));
        let m = g("Conduit", "провідник");
        assert!(term_used("Усі провідники тут", &m));
        let mut v = g("D.U.P.", "ДОЗ");
        v.variants = "Департамент об'єднаного захисту".into();
        assert!(term_used("Департамент об'єднаного захисту блокує район", &v));
    }

    #[test]
    fn find_terms_whole_word() {
        let all = vec![g("Conduit", "провідник"), g("Con", "шахрай")];
        let f = find_terms(&all, "The Conduits are here, a conduit!");
        assert_eq!(f.len(), 1, "'Conduits' (plural) is not the whole word 'Conduit'; 'conduit!' is");
        assert_eq!(f[0].en, "Conduit");
    }

    #[test]
    fn problems_and_csv_roundtrip() {
        let mut all = vec![g("Fetch", "Фетч"), g("fetch", "Фетч"), g("Eugene", "Юджин"), g("Eugene", "Євген")];
        for (i, x) in all.iter_mut().enumerate() {
            x.id = i as i64 + 1;
        }
        let (d, c) = detect_problems(&all);
        assert_eq!(d, vec![vec![1, 2]]);
        assert_eq!(c, vec![vec![3, 4]]);
        let csv = write_delimited(&all, b',').unwrap();
        let rows = parse_delimited(&csv, b',').unwrap();
        let back = rows_to_entries(rows);
        assert_eq!(back.len(), 4);
        assert_eq!(back[3].ua, "Євген");
        let tsv = write_delimited(&all, b'\t').unwrap();
        assert_eq!(rows_to_entries(parse_delimited(&tsv, b'\t').unwrap()).len(), 4);
    }

    #[test]
    fn xlsx_roundtrip_and_db() {
        let d = tempfile::tempdir().unwrap();
        let db = Db::create(&d.path().join("t.ssproj"), &[], &[]).unwrap();
        let items = vec![g("Seattle", "Сіетл"), g("Reggie", "Редґі")];
        let p = d.path().join("g.xlsx");
        write_xlsx(&items, &p).unwrap();
        let back = rows_to_entries(read_xlsx(&p).unwrap());
        assert_eq!(back.len(), 2);
        assert_eq!(back[1].ua, "Редґі");
        let (a, s) = import_entries(&db.conn, back.clone()).unwrap();
        assert_eq!((a, s), (2, 0));
        let (a, s) = import_entries(&db.conn, back).unwrap();
        assert_eq!((a, s), (0, 2));
        assert_eq!(list(&db.conn, Some("сіетл"), None).unwrap().len(), 1);
    }
}

// ------------------------------------------------------------------ editorial sheet (Google Sheets HTML export)
/// Rows of the first HTML table.  Google Sheets exports a row-number `<th>` and an empty "freeze bar" cell
/// in every row; both are dropped so that the cells line up with the header.
pub fn parse_html_rows(html: &str) -> Vec<Vec<String>> {
    let row_re = regex::Regex::new(r"(?s)<tr[^>]*>(.*?)</tr>").unwrap();
    let cell_re = regex::Regex::new(r"(?s)<(t[dh])([^>]*)>(.*?)</t[dh]>").unwrap();
    let tag_re = regex::Regex::new(r"(?s)<[^>]+>").unwrap();
    let br_re = regex::Regex::new(r"(?i)<br\s*/?>").unwrap();
    let mut rows = Vec::new();
    for r in row_re.captures_iter(html) {
        let mut cells = Vec::new();
        for c in cell_re.captures_iter(&r[1]) {
            if &c[1] == "th" || c[2].contains("freezebar") {
                continue;
            }
            let with_br = br_re.replace_all(&c[3], "\n");
            let text = tag_re.replace_all(&with_br, "");
            cells.push(unescape_html(&text).trim().to_string());
        }
        rows.push(cells);
    }
    rows
}

fn unescape_html(s: &str) -> String {
    let mut out = s.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'");
    let num = regex::Regex::new(r"&#(x?)([0-9A-Fa-f]+);").unwrap();
    out = num
        .replace_all(&out, |c: &regex::Captures| {
            let v = if c[1].is_empty() { c[2].parse::<u32>().ok() } else { u32::from_str_radix(&c[2], 16).ok() };
            v.and_then(char::from_u32).map(|ch| ch.to_string()).unwrap_or_default()
        })
        .into_owned();
    out.replace("&amp;", "&")
}

/// Sphere of the editorial sheet -> glossary category of the studio.
fn map_sphere(s: &str) -> &'static str {
    match s.trim() {
        "Персонажі" => "Персонажі",
        "Географія" => "Локації",
        "Здібності" => "Здібності",
        "Інтерфейс" => "Інтерфейс",
        "Світ і механіки" | "Карма" => "Ігрова механіка",
        "Назви" => "Назви та написи",
        "Організації" => "Організації",
        "Предмети" => "Предмети",
        _ => "Інше",
    }
}

/// "Форми / альтернативи" -> `;`-separated variants.  Notes in parentheses are cut off and items that
/// are *prohibitions* («не «Фетш»») are dropped, so a forbidden spelling can never count as allowed.
pub fn clean_variants(raw: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for part in raw.split(|c| c == ';' || c == ',') {
        let mut p = part.trim();
        if let Some(i) = p.find('(') {
            p = p[..i].trim();
        }
        let low = p.to_lowercase();
        if p.is_empty() || low.starts_with("не ") || low.starts_with("не\u{a0}") {
            continue;
        }
        if !out.iter().any(|x| x.to_lowercase() == low) {
            out.push(p.to_string());
        }
    }
    out.join("; ")
}

/// Convert the rows of the editorial sheet («ГЛОСАРІЙ»).  Returns None when the header is not recognised.
/// `Рекомендовано` and `Бренд — зберегти` become approved terms; entries that still need a check
/// (`Потрібна перевірка`, `Потрібне зображення`, `Технічне — перевірити`) are imported as NOT approved,
/// so they are shown as hints but never enforced by QA.
pub fn editorial_rows_to_entries(rows: &[Vec<String>], source_label: &str) -> Option<Vec<GlossaryEntry>> {
    let hi = rows.iter().position(|r| r.iter().any(|c| c == "English (EN)") && r.iter().any(|c| c.starts_with("Рекомендовано")))?;
    let h = &rows[hi];
    let col = |name: &str| h.iter().position(|c| c.starts_with(name));
    let (c_id, c_sph, c_en, c_ua) = (col("ID"), col("Сфера"), col("English (EN)")?, col("Рекомендовано")?);
    let (c_st, c_ctx, c_var) = (col("Статус"), col("Контекст"), col("Форми"));
    let get = |r: &Vec<String>, c: Option<usize>| c.and_then(|i| r.get(i)).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for r in rows.iter().skip(hi + 1) {
        let en = r.get(c_en).cloned().unwrap_or_default();
        let ua = r.get(c_ua).cloned().unwrap_or_default();
        if en.is_empty() || ua.is_empty() {
            continue;
        }
        let status = get(r, c_st);
        let approved = matches!(status.as_str(), "Рекомендовано" | "Бренд — зберегти");
        let sphere = get(r, c_sph);
        out.push(GlossaryEntry {
            id: 0,
            en,
            ua,
            category: map_sphere(&sphere).to_string(),
            context: get(r, c_ctx),
            comment: String::new(),
            approved,
            source: format!("{} · {} #{}", source_label, sphere, get(r, c_id)),
            variants: clean_variants(&get(r, c_var)),
        });
    }
    Some(out)
}

/// Entries from an HTML sheet export or from a ZIP of such exports (the first sheet with the glossary header).
pub fn read_editorial(path: &std::path::Path) -> Result<Vec<GlossaryEntry>> {
    let label = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "zip" {
        let f = std::fs::File::open(path).map_err(e)?;
        let mut z = zip::ZipArchive::new(f).map_err(e)?;
        for i in 0..z.len() {
            let mut file = z.by_index(i).map_err(e)?;
            if file.is_dir() || file.size() > 64 * 1024 * 1024 {
                continue;
            }
            let name = file.name().to_lowercase();
            if !(name.ends_with(".html") || name.ends_with(".htm")) {
                continue;
            }
            let mut buf = Vec::new();
            std::io::Read::read_to_end(&mut file, &mut buf).map_err(e)?;
            if let Some(v) = editorial_rows_to_entries(&parse_html_rows(&String::from_utf8_lossy(&buf)), &label) {
                return Ok(v);
            }
        }
        Err("у архіві немає таблиці глосарія (очікується аркуш із колонками «English (EN)» і «Рекомендовано (UA)»)".into())
    } else {
        let t = std::fs::read(path).map_err(e)?;
        editorial_rows_to_entries(&parse_html_rows(&String::from_utf8_lossy(&t)), &label).ok_or_else(|| "у файлі немає таблиці глосарія".to_string())
    }
}

#[cfg(test)]
mod editorial_tests {
    use super::*;

    const SHEET: &str = r#"<table><tbody>
<tr><th>1</th><td>ID</td><td>Сфера</td><td class="freezebar-cell"></td><td>Розділ</td><td>English (EN)</td><td>Рекомендовано (UA)</td><td>Статус</td><td>Контекст / примітка</td><td>Форми / альтернативи</td><td>Кількість згадок EN</td><td>Записи № (перші 10)</td><td>Ключ UI</td></tr>
<tr><th>2</th><td>1</td><td>Персонажі</td><td class="freezebar-cell"></td><td>Ім&#39;я</td><td>Delsin</td><td>Делсін</td><td>Рекомендовано</td><td>Головний герой</td><td>Делсіна, Делсінові; не «Дельсін»</td><td>195</td><td>4, 6</td><td></td></tr>
<tr><th>3</th><td>2</td><td>Назви</td><td class="freezebar-cell"></td><td>Завдання</td><td>The Tower</td><td>Вежа</td><td>Потрібна перевірка</td><td></td><td>Фетч; Деле (лише якщо Del)</td><td>5</td><td>296</td><td>u_title_cb</td></tr>
<tr><th>4</th><td>3</td><td>Географія</td><td class="freezebar-cell"></td><td>Топонім</td><td>Tom &amp; Jerry</td><td>Том і Джеррі</td><td>Бренд — зберегти</td><td></td><td></td><td>1</td><td>5</td><td></td></tr>
</tbody></table>"#;

    #[test]
    fn converts_the_editorial_layout() {
        let rows = parse_html_rows(SHEET);
        let v = editorial_rows_to_entries(&rows, "Second Son.zip").unwrap();
        assert_eq!(v.len(), 3);
        assert_eq!((v[0].en.as_str(), v[0].ua.as_str(), v[0].category.as_str(), v[0].approved), ("Delsin", "Делсін", "Персонажі", true));
        assert_eq!(v[0].variants, "Делсіна; Делсінові", "the prohibition «не Дельсін» must not become an allowed variant");
        assert!(v[0].comment.is_empty(), "the importer writes no notes of its own");
        assert_eq!(v[0].context, "Головний герой", "only the dictionary's own note is kept");
        assert_eq!(v[1].category, "Назви та написи");
        assert!(!v[1].approved, "needs-check terms are imported as proposals, not enforced");
        assert_eq!(v[1].variants, "Фетч; Деле");
        assert_eq!(v[2].en, "Tom & Jerry");
        assert!(v[2].approved);
        assert!(v[0].source.ends_with("Персонажі #1"));
    }

    #[test]
    fn unrelated_html_is_rejected() {
        assert!(editorial_rows_to_entries(&parse_html_rows("<table><tr><td>a</td></tr></table>"), "x").is_none());
    }

    #[test]
    fn real_dictionary_zip_if_present() {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Second Son.zip");
        if !p.exists() {
            eprintln!("skipped: Second Son.zip not next to the project");
            return;
        }
        let v = read_editorial(&p).unwrap();
        assert_eq!(v.len(), 640, "the dictionary has 640 terms");
        let approved = v.iter().filter(|g| g.approved).count();
        assert_eq!(approved, 435 + 5);
        let delsin = v.iter().find(|g| g.en == "Delsin").unwrap();
        assert_eq!(delsin.ua, "Делсін");
        assert!(delsin.variants.contains("Делсіна"));
        // a term that is spelled incorrectly in the dictionary's alternatives must not be allowed
        let fetch = v.iter().find(|g| g.en == "Fetch").unwrap();
        assert!(!fetch.variants.contains("Фетш"), "{}", fetch.variants);
        // morphology check works with the imported variants
        assert!(term_used("Це зробив Делсіна брат", delsin));
    }
}
