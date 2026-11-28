//! Translation memory: confirmed EN/UA pairs, exact + fuzzy lookup, conflicts, TMX import/export.
use crate::db::now;
use crate::textutil::{norm, similarity};
use crate::types::TmMatch;
use rusqlite::{params, Connection};
use std::collections::BTreeMap;

pub type Result<T> = std::result::Result<T, String>;
fn e<E: std::fmt::Display>(x: E) -> String {
    x.to_string()
}

/// Add a confirmed pair.  An identical (source, target) pair only refreshes its timestamp; a
/// different target for the same source is stored as an additional variant (never overwritten).
pub fn add(conn: &Connection, src: &str, tgt: &str, segment_id: i64) -> Result<()> {
    let n = norm(src);
    if n.is_empty() || tgt.trim().is_empty() {
        return Ok(());
    }
    let existing: Option<i64> = conn
        .query_row("SELECT id FROM tm WHERE norm_src=?1 AND tgt=?2", params![n, tgt], |r| r.get(0))
        .ok();
    if let Some(id) = existing {
        conn.execute("UPDATE tm SET ts=?1, segment_id=?2 WHERE id=?3", params![now(), segment_id, id]).map_err(e)?;
    } else {
        conn.execute(
            "INSERT INTO tm(src,tgt,norm_src,len,ts,segment_id) VALUES(?1,?2,?3,?4,?5,?6)",
            params![src, tgt, n, n.chars().count() as i64, now(), segment_id],
        )
        .map_err(e)?;
    }
    Ok(())
}

pub fn count(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM tm", [], |r| r.get(0)).unwrap_or(0)
}

/// Exact and fuzzy matches (best first, at most 8).
pub fn lookup(conn: &Connection, text: &str, min_score: u32) -> Result<Vec<TmMatch>> {
    let n = norm(text);
    if n.is_empty() {
        return Ok(vec![]);
    }
    let len = n.chars().count() as f64;
    let slack = (1.0 - (min_score as f64 / 100.0)).max(0.0);
    let lo = (len * (1.0 - slack)).floor().max(0.0) as i64;
    let hi = (len * (1.0 + slack)).ceil() as i64 + 1;
    let mut st = conn
        .prepare("SELECT id, src, tgt, norm_src, segment_id FROM tm WHERE len BETWEEN ?1 AND ?2 ORDER BY ABS(len - ?3) LIMIT 3000")
        .map_err(e)?;
    let rows = st
        .query_map([lo, hi, len as i64], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?)))
        .map_err(e)?;
    let mut out = Vec::new();
    for r in rows {
        let (id, src, tgt, ns, seg) = r.map_err(e)?;
        let score = if ns == n { 100 } else { similarity(&n, &ns) };
        if score >= min_score {
            out.push(TmMatch { id, src, tgt, score, segment_id: seg });
        }
    }
    out.sort_by(|a, b| b.score.cmp(&a.score).then(a.id.cmp(&b.id)));
    out.truncate(8);
    Ok(out)
}

/// Free-text search in the memory (either language).
pub fn search(conn: &Connection, q: &str, limit: i64) -> Result<Vec<TmMatch>> {
    let q = q.to_lowercase();
    let mut st = conn.prepare("SELECT id, src, tgt, segment_id FROM tm ORDER BY id DESC").map_err(e)?;
    let rows = st
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?)))
        .map_err(e)?;
    let mut out = Vec::new();
    for r in rows {
        let (id, src, tgt, seg) = r.map_err(e)?;
        if q.is_empty() || src.to_lowercase().contains(&q) || tgt.to_lowercase().contains(&q) {
            out.push(TmMatch { id, src, tgt, score: 100, segment_id: seg });
            if out.len() as i64 >= limit {
                break;
            }
        }
    }
    Ok(out)
}

pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM tm WHERE id=?1", [id]).map_err(e)?;
    Ok(())
}

/// Sources that have more than one different translation in the memory.
pub fn conflicts(conn: &Connection) -> Result<Vec<(String, Vec<String>)>> {
    let mut st = conn.prepare("SELECT norm_src, tgt FROM tm ORDER BY norm_src, id").map_err(e)?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map_err(e)?;
    let mut m: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for r in rows {
        let (n, t) = r.map_err(e)?;
        m.entry(n).or_default().push(t);
    }
    Ok(m.into_iter().filter(|(_, v)| v.len() > 1).collect())
}

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn export_tmx(conn: &Connection) -> Result<String> {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tmx version=\"1.4\">\n<header creationtool=\"SecondSon Localization Studio\" \
         creationtoolversion=\"0.1\" segtype=\"sentence\" o-tmf=\"SecondSonTM\" adminlang=\"en\" srclang=\"en\" datatype=\"plaintext\"/>\n<body>\n",
    );
    let mut st = conn.prepare("SELECT src, tgt FROM tm ORDER BY id").map_err(e)?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map_err(e)?;
    for r in rows {
        let (s, t) = r.map_err(e)?;
        out.push_str(&format!(
            "<tu><tuv xml:lang=\"en\"><seg>{}</seg></tuv><tuv xml:lang=\"uk\"><seg>{}</seg></tuv></tu>\n",
            xml_esc(&s),
            xml_esc(&t)
        ));
    }
    out.push_str("</body>\n</tmx>\n");
    Ok(out)
}

/// Import a TMX document.  Existing identical pairs are skipped; nothing is overwritten.
/// Returns (added, skipped).
pub fn import_tmx(conn: &Connection, xml: &str) -> Result<(usize, usize)> {
    use quick_xml::events::Event;
    use quick_xml::Reader;
    let mut rd = Reader::from_str(xml);
    let mut lang = String::new();
    let mut in_seg = false;
    let mut cur: Vec<(String, String)> = Vec::new();
    let (mut added, mut skipped) = (0, 0);
    loop {
        match rd.read_event().map_err(e)? {
            Event::Start(t) if t.name().as_ref() == b"tuv" => {
                lang.clear();
                for a in t.attributes().flatten() {
                    let k = a.key.as_ref();
                    if k == b"xml:lang" || k == b"lang" {
                        lang = String::from_utf8_lossy(&a.value).to_lowercase();
                    }
                }
            }
            Event::Start(t) if t.name().as_ref() == b"seg" => {
                in_seg = true;
                cur.push((lang.clone(), String::new()));
            }
            Event::Text(t) if in_seg => {
                let s = t.unescape().map_err(e)?;
                if let Some(l) = cur.last_mut() {
                    l.1.push_str(&s);
                }
            }
            Event::End(t) if t.name().as_ref() == b"seg" => in_seg = false,
            Event::End(t) if t.name().as_ref() == b"tu" => {
                let en = cur.iter().find(|(l, _)| l.starts_with("en")).map(|x| x.1.clone());
                let ua = cur.iter().find(|(l, _)| l.starts_with("uk") || l.starts_with("ua")).map(|x| x.1.clone());
                if let (Some(s), Some(t)) = (en, ua) {
                    let before = count(conn);
                    add(conn, &s, &t, 0)?;
                    if count(conn) > before {
                        added += 1;
                    } else {
                        skipped += 1;
                    }
                }
                cur.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok((added, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn conn() -> (tempfile::TempDir, Db) {
        let d = tempfile::tempdir().unwrap();
        let db = Db::create(&d.path().join("t.ssproj"), &[], &[]).unwrap();
        (d, db)
    }

    #[test]
    fn exact_fuzzy_and_variants() {
        let (_d, db) = conn();
        add(&db.conn, "Hold Sideways", "Тримайте набік", 1).unwrap();
        add(&db.conn, "Hold Sideways", "Поверніть набік", 2).unwrap();
        add(&db.conn, "Hold Sideways", "Тримайте набік", 3).unwrap();
        assert_eq!(count(&db.conn), 2, "same pair is not duplicated, a different target is kept");
        assert_eq!(conflicts(&db.conn).unwrap().len(), 1);
        let m = lookup(&db.conn, "hold  sideways", 70).unwrap();
        assert_eq!(m[0].score, 100);
        let f = lookup(&db.conn, "Hold Sideway", 70).unwrap();
        assert!(f[0].score >= 90 && f[0].score < 100);
        assert!(lookup(&db.conn, "Something else entirely", 70).unwrap().is_empty());
        assert_eq!(search(&db.conn, "набік", 10).unwrap().len(), 2);
    }

    #[test]
    fn tmx_roundtrip_with_special_chars() {
        let (_d, db) = conn();
        add(&db.conn, "A & B <x> \"q\"\n\u{F003}New", "А & Б <x> «q»\n\u{F003}Нове", 1).unwrap();
        let xml = export_tmx(&db.conn).unwrap();
        let (_d2, db2) = conn();
        let (a, s) = import_tmx(&db2.conn, &xml).unwrap();
        assert_eq!((a, s), (1, 0));
        let m = search(&db2.conn, "нове", 5).unwrap();
        assert_eq!(m[0].tgt, "А & Б <x> «q»\n\u{F003}Нове");
        let (a, s) = import_tmx(&db2.conn, &xml).unwrap();
        assert_eq!((a, s), (0, 1), "re-import does not duplicate");
    }
}
