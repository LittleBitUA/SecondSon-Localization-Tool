//! Global search and bulk replace over the project.  Replace works on the translation only, shows a
//! preview first and is applied as one undoable batch.
use crate::db::Db;
use crate::textutil::fold;
use crate::types::*;
use regex::{Regex, RegexBuilder};

pub type Result<T> = std::result::Result<T, String>;

fn build_re(o: &SearchOpts) -> Result<Regex> {
    let pat = if o.regex { o.query.clone() } else { regex::escape(&o.query) };
    let pat = if o.whole_word { format!(r"(?:^|[^\p{{L}}\p{{N}}_])(?:{})(?:$|[^\p{{L}}\p{{N}}_])", pat) } else { pat };
    RegexBuilder::new(&pat)
        .case_insensitive(!o.case_sensitive)
        .size_limit(10_000_000)
        .build()
        .map_err(|e| format!("некоректний вираз: {}", e))
}

fn wants(o: &SearchOpts, f: &str) -> bool {
    o.fields.is_empty() || o.fields.iter().any(|x| x == f)
}

pub fn run(db: &Db, o: &SearchOpts, glossary: &[GlossaryEntry]) -> Result<Vec<Hit>> {
    if o.query.is_empty() {
        return Ok(vec![]);
    }
    let re = build_re(o)?;
    let limit = if o.limit == 0 { 5000 } else { o.limit };
    let mut hits = Vec::new();
    for s in db.all()? {
        if o.only_untranslated && s.status != status::UNTRANSLATED {
            continue;
        }
        if o.only_unconfirmed && s.status == status::CONFIRMED {
            continue;
        }
        if let Some(p) = &o.prefix {
            if !p.is_empty() && &s.prefix != p {
                continue;
            }
        }
        let mut push = |field: &str, text: String| {
            if hits.len() < limit {
                hits.push(Hit { segment_id: s.id, key: s.key.clone(), field: field.into(), text });
            }
        };
        if wants(o, "id") && s.keys.iter().any(|k| re.is_match(k)) {
            push("id", s.keys.join(", "));
        }
        if wants(o, "source") {
            let t = s.source.join("\n");
            if re.is_match(&t) {
                push("source", t);
            }
        }
        if wants(o, "target") {
            let t = s.target.join("\n");
            if re.is_match(&t) {
                push("target", t);
            }
        }
        if wants(o, "comment") && re.is_match(&s.comment) {
            push("comment", s.comment.clone());
        }
        if hits.len() >= limit {
            break;
        }
    }
    if o.fields.iter().any(|x| x == "glossary") {
        for g in glossary {
            if re.is_match(&g.en) || re.is_match(&g.ua) || re.is_match(&g.comment) {
                hits.push(Hit { segment_id: 0, key: format!("glossary:{}", g.id), field: "glossary".into(), text: format!("{} → {}", g.en, g.ua) });
            }
        }
    }
    Ok(hits)
}

/// Replace inside the translation text.  `with` may use `$1`-style groups when `regex` is on.
pub fn replace_preview(db: &Db, o: &SearchOpts, with: &str) -> Result<Vec<ReplaceItem>> {
    if o.query.is_empty() {
        return Ok(vec![]);
    }
    let re = build_re(o)?;
    let rep: String = if o.regex { with.to_string() } else { with.replace('$', "$$") };
    let mut out = Vec::new();
    for s in db.all()? {
        if s.locked || s.status == status::UNTRANSLATED {
            continue; // never touch untranslated text or locked segments
        }
        if o.only_unconfirmed && s.status == status::CONFIRMED {
            continue;
        }
        if let Some(p) = &o.prefix {
            if !p.is_empty() && &s.prefix != p {
                continue;
            }
        }
        let after: Vec<String> = s.target.iter().map(|t| if o.whole_word { replace_whole(&re, t, &rep) } else { re.replace_all(t, rep.as_str()).into_owned() }).collect();
        if after != s.target {
            out.push(ReplaceItem { segment_id: s.id, key: s.key.clone(), before: s.target.clone(), after });
        }
    }
    Ok(out)
}

fn replace_whole(re: &Regex, t: &str, rep: &str) -> String {
    // the whole-word pattern captures the neighbouring characters; keep them
    re.replace_all(t, |c: &regex::Captures| {
        let m = c.get(0).unwrap().as_str();
        let lead: String = m.chars().next().filter(|ch| !ch.is_alphanumeric() && *ch != '_').map(|c| c.to_string()).unwrap_or_default();
        let trail: String = m.chars().last().filter(|ch| !ch.is_alphanumeric() && *ch != '_').map(|c| c.to_string()).unwrap_or_default();
        format!("{}{}{}", lead, rep, trail)
    })
    .into_owned()
}

/// Apply a previously previewed replacement as ONE batch; returns the batch id (undo with `undo_batch`).
pub fn replace_apply(db: &mut Db, items: &[ReplaceItem]) -> Result<i64> {
    let batch = db.next_batch();
    for it in items {
        let cur = db.get(it.segment_id)?;
        if cur.target != it.before {
            return Err(format!("сегмент {} змінився після попереднього перегляду — повторіть пошук", it.segment_id));
        }
    }
    for it in items {
        db.save(it.segment_id, &SaveReq { target: Some(it.after.clone()), batch: Some(batch), ..Default::default() })?;
    }
    Ok(batch)
}

pub fn contains_folded(hay: &str, needle: &str) -> bool {
    fold(hay).contains(&fold(needle))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_sample;

    fn db() -> (tempfile::TempDir, Db) {
        let d = tempfile::tempdir().unwrap();
        let db = Db::create(&d.path().join("t.ssproj"), &[], &test_sample()).unwrap();
        (d, db)
    }

    #[test]
    fn search_fields_and_filters() {
        let (_d, db) = db();
        let o = SearchOpts { query: "привіт".into(), fields: vec!["target".into()], ..Default::default() };
        assert_eq!(run(&db, &o, &[]).unwrap().len(), 1);
        let o = SearchOpts { query: "^u_.*paused$".into(), regex: true, fields: vec!["id".into()], ..Default::default() };
        assert_eq!(run(&db, &o, &[]).unwrap().len(), 1);
        let o = SearchOpts { query: "confirm".into(), only_untranslated: true, ..Default::default() };
        assert_eq!(run(&db, &o, &[]).unwrap().len(), 3, "id, source and (identical) target of an untranslated segment");
        let o = SearchOpts { query: "(".into(), regex: true, ..Default::default() };
        assert!(run(&db, &o, &[]).is_err(), "bad regex is an error, not a panic");
    }

    #[test]
    fn replace_preview_apply_undo() {
        let (_d, mut db) = db();
        let o = SearchOpts { query: "Привіт".into(), case_sensitive: true, ..Default::default() };
        let pv = replace_preview(&db, &o, "Вітаю").unwrap();
        assert_eq!(pv.len(), 1);
        assert_eq!(pv[0].after[0], "Вітаю.");
        // nothing changes before apply
        assert_eq!(db.get(2).unwrap().target[0], "Привіт.");
        let b = replace_apply(&mut db, &pv).unwrap();
        assert_eq!(db.get(2).unwrap().target[0], "Вітаю.");
        db.undo_batch(b).unwrap();
        assert_eq!(db.get(2).unwrap().target[0], "Привіт.");
        // untranslated segments are never touched
        let o = SearchOpts { query: "Confirm".into(), ..Default::default() };
        assert!(replace_preview(&db, &o, "X").unwrap().is_empty());
        // stale preview is rejected
        let pv = replace_preview(&db, &SearchOpts { query: "Обережно".into(), ..Default::default() }, "Стережись").unwrap();
        db.save(2, &SaveReq { target: Some(vec!["Привіт.".into(), "Інакше!".into()]), ..Default::default() }).unwrap();
        assert!(replace_apply(&mut db, &pv).is_err());
    }

    #[test]
    fn whole_word_replace_keeps_neighbours() {
        let (_d, mut db) = db();
        db.save(2, &SaveReq { target: Some(vec!["це сон, сонце сяє".into(), "сон".into()]), ..Default::default() }).unwrap();
        let o = SearchOpts { query: "сон".into(), whole_word: true, ..Default::default() };
        let pv = replace_preview(&db, &o, "ніч").unwrap();
        assert_eq!(pv[0].after, vec!["це ніч, сонце сяє", "ніч"]);
    }
}
