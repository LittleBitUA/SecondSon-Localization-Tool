//! Progress statistics.  Rules (also shown in the UI):
//!  * `counted` = all segments except locked ones (technical / frozen text is excluded);
//!  * translated = status Translated | Edited | Confirmed; edited = Edited | Confirmed; confirmed = Confirmed;
//!    the three percentages are reported separately and never merged;
//!  * Draft, NeedsReview and Query segments are open work and count as not translated.
use crate::db::Db;
use crate::textutil::count_words;
use crate::types::*;
use std::collections::BTreeMap;

/// Counts and percentages only, from one covering-index aggregate (no row is read).  Used after every
/// save, so it must stay cheap even for 100 000+ segments.  Per-group progress, character and word totals
/// are left empty; [`compute`] fills them (statistics / files / overview pages).
pub fn compute_fast(db: &Db) -> Result<Stats, String> {
    let e = |x: rusqlite::Error| x.to_string();
    let mut s = Stats::default();
    let mut st = db.conn.prepare("SELECT status, locked, COUNT(*) FROM segments GROUP BY status, locked").map_err(e)?;
    let rows = st
        .query_map([], |r| Ok((r.get::<_, i32>(0)?, r.get::<_, i64>(1)? != 0, r.get::<_, i64>(2)?)))
        .map_err(e)?;
    let (mut tr, mut ed, mut cf) = (0i64, 0i64, 0i64);
    for r in rows {
        let (status, locked, n) = r.map_err(e)?;
        s.total += n;
        if locked {
            s.locked += n;
        } else {
            s.counted += n;
            if matches!(status, status::TRANSLATED | status::EDITED | status::CONFIRMED) {
                tr += n;
            }
            if matches!(status, status::EDITED | status::CONFIRMED) {
                ed += n;
            }
            if status == status::CONFIRMED {
                cf += n;
            }
        }
        match status {
            status::UNTRANSLATED => s.untranslated += n,
            status::DRAFT => s.draft += n,
            status::TRANSLATED => s.translated += n,
            status::NEEDS_REVIEW => s.needs_review += n,
            status::EDITED => s.edited += n,
            status::CONFIRMED => s.confirmed += n,
            status::QUERY => s.query += n,
            _ => {}
        }
    }
    let pct = |n: i64| if s.counted == 0 { 0.0 } else { (n as f64 * 1000.0 / s.counted as f64).round() / 10.0 };
    s.translated_pct = pct(tr);
    s.edited_pct = pct(ed);
    s.confirmed_pct = pct(cf);
    Ok(s)
}

pub fn compute(db: &Db) -> Result<Stats, String> {
    let all = db.all()?;
    let mut s = Stats { total: all.len() as i64, ..Default::default() };
    let mut by: BTreeMap<String, PrefixStat> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    for g in &all {
        if g.locked {
            s.locked += 1;
        } else {
            s.counted += 1;
        }
        match g.status {
            status::UNTRANSLATED => s.untranslated += 1,
            status::DRAFT => s.draft += 1,
            status::TRANSLATED => s.translated += 1,
            status::NEEDS_REVIEW => s.needs_review += 1,
            status::EDITED => s.edited += 1,
            status::CONFIRMED => s.confirmed += 1,
            status::QUERY => s.query += 1,
            _ => {}
        }
        let en = g.source.join("\n");
        s.words_en += count_words(&en);
        s.chars_en += en.chars().count() as i64;
        if g.status != status::UNTRANSLATED {
            let ua = g.target.join("\n");
            s.words_ua += count_words(&ua);
            s.chars_ua += ua.chars().count() as i64;
        }
        if !by.contains_key(&g.prefix) {
            order.push(g.prefix.clone());
        }
        let p = by.entry(g.prefix.clone()).or_insert_with(|| PrefixStat { prefix: g.prefix.clone(), ..Default::default() });
        if !g.locked {
            p.total += 1;
            if matches!(g.status, status::TRANSLATED | status::EDITED | status::CONFIRMED) {
                p.translated += 1;
            }
            if matches!(g.status, status::EDITED | status::CONFIRMED) {
                p.edited += 1;
            }
            if g.status == status::CONFIRMED {
                p.confirmed += 1;
            }
        }
    }
    let (mut tr, mut ed, mut cf) = (0i64, 0i64, 0i64);
    for g in all.iter().filter(|g| !g.locked) {
        if matches!(g.status, status::TRANSLATED | status::EDITED | status::CONFIRMED) {
            tr += 1;
        }
        if matches!(g.status, status::EDITED | status::CONFIRMED) {
            ed += 1;
        }
        if g.status == status::CONFIRMED {
            cf += 1;
        }
    }
    let pct = |n: i64| if s.counted == 0 { 0.0 } else { (n as f64 * 1000.0 / s.counted as f64).round() / 10.0 };
    s.translated_pct = pct(tr);
    s.edited_pct = pct(ed);
    s.confirmed_pct = pct(cf);
    s.by_prefix = order.into_iter().filter_map(|k| by.remove(&k)).collect();
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_sample;

    #[test]
    fn fast_equals_full_except_words() {
        let d = tempfile::tempdir().unwrap();
        let mut db = Db::create(&d.path().join("t.ssproj"), &[], &test_sample()).unwrap();
        db.save(1, &SaveReq { target: Some(vec!["Підтвердити".into()]), status: Some(status::CONFIRMED), ..Default::default() }).unwrap();
        db.save(3, &SaveReq { locked: Some(true), ..Default::default() }).unwrap();
        let (a, b) = (compute(&db).unwrap(), compute_fast(&db).unwrap());
        assert_eq!((a.total, a.counted, a.locked, a.untranslated, a.draft, a.translated, a.needs_review, a.edited, a.confirmed, a.query),
                   (b.total, b.counted, b.locked, b.untranslated, b.draft, b.translated, b.needs_review, b.edited, b.confirmed, b.query));
        assert_eq!((a.translated_pct, a.edited_pct, a.confirmed_pct), (b.translated_pct, b.edited_pct, b.confirmed_pct));
        assert!(b.by_prefix.is_empty() && b.words_en == 0 && b.chars_en == 0, "fast mode leaves the expensive parts empty");
    }

    #[test]
    fn rules() {
        let d = tempfile::tempdir().unwrap();
        let mut db = Db::create(&d.path().join("t.ssproj"), &[], &test_sample()).unwrap();
        let s = compute(&db).unwrap();
        assert_eq!((s.total, s.counted, s.untranslated, s.translated), (3, 3, 2, 1));
        assert_eq!(s.translated_pct, 33.3);
        db.save(1, &SaveReq { target: Some(vec!["Підтвердити".into()]), status: Some(status::CONFIRMED), ..Default::default() }).unwrap();
        db.save(3, &SaveReq { locked: Some(true), ..Default::default() }).unwrap();
        let s = compute(&db).unwrap();
        assert_eq!(s.counted, 2, "locked segments are excluded from the base");
        assert_eq!((s.confirmed, s.locked), (1, 1));
        assert_eq!(s.translated_pct, 100.0);
        assert_eq!(s.edited_pct, 50.0, "confirmed counts as edited, the translated-only one does not");
        assert_eq!(s.confirmed_pct, 50.0);
        assert!(s.words_en > 0 && s.words_ua > 0);
        assert_eq!(s.by_prefix.len(), 3);
    }
}
