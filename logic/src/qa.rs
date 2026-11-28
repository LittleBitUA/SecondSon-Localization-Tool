//! Quality assurance.  Every rule only REPORTS; nothing is ever changed automatically.
//! Rules look at the structure of the game text (protected tags, real new-lines, part count) first
//! and at Ukrainian typography second.
use crate::glossary::{term_used, CompiledTerms};
use crate::textutil::*;
use crate::types::*;
use std::collections::{BTreeMap, HashMap};

pub struct QaCtx<'a> {
    pub settings: QaSettings,
    pub glossary: &'a [GlossaryEntry],
    pub terms: std::sync::Arc<CompiledTerms>,
    /// normalised source -> [(segment id, joined target)] of translated segments (consistency check)
    pub same_source: HashMap<String, Vec<(i64, String)>>,
}

impl<'a> QaCtx<'a> {
    pub fn build(settings: QaSettings, glossary: &'a [GlossaryEntry], all: &[SegRow]) -> Self {
        let mut m: HashMap<String, Vec<(i64, String)>> = HashMap::new();
        for s in all {
            if s.status >= status::DRAFT && s.target != s.source {
                m.entry(norm(&s.source.join("\n"))).or_default().push((s.id, s.target.join("\n")));
            }
        }
        QaCtx { settings, glossary, terms: std::sync::Arc::new(CompiledTerms::new(glossary)), same_source: m }
    }

    /// Same, but reuse an already prepared (cached) term set.
    pub fn with_terms(settings: QaSettings, glossary: &'a [GlossaryEntry], terms: std::sync::Arc<CompiledTerms>, all: &[SegRow]) -> Self {
        let mut c = QaCtx::build(settings, &[], all);
        c.glossary = glossary;
        c.terms = terms;
        c
    }
}

fn issue(s: &SegRow, level: &str, code: &str, msg: String, sug: Option<String>, part: Option<usize>) -> QaIssue {
    QaIssue { segment_id: s.id, key: s.key.clone(), level: level.into(), code: code.into(), message: msg, suggestion: sug, part }
}

const LATIN_TO_CYR: &[(char, char)] = &[
    ('a', 'а'), ('e', 'е'), ('o', 'о'), ('p', 'р'), ('c', 'с'), ('x', 'х'), ('i', 'і'), ('A', 'А'), ('B', 'В'), ('C', 'С'),
    ('E', 'Е'), ('H', 'Н'), ('I', 'І'), ('K', 'К'), ('M', 'М'), ('O', 'О'), ('P', 'Р'), ('T', 'Т'), ('X', 'Х'),
];

fn has_letters(s: &str) -> bool {
    s.chars().any(|c| c.is_alphabetic())
}

pub fn check_segment(s: &SegRow, ctx: &QaCtx) -> Vec<QaIssue> {
    let mut out = Vec::new();
    if s.locked || s.status == status::UNTRANSLATED {
        return out;
    }
    let cfg = &ctx.settings;
    if s.target.len() != s.source.len() {
        out.push(issue(s, "critical", "parts_mismatch", format!("Частин: {} замість {}", s.target.len(), s.source.len()), None, None));
        return out;
    }
    for (i, (src, tgt)) in s.source.iter().zip(&s.target).enumerate() {
        let part = if s.source.len() > 1 { Some(i) } else { None };
        let pn = if s.source.len() > 1 { format!(" (частина {})", i + 1) } else { String::new() };
        if tgt.trim().is_empty() {
            out.push(issue(s, "critical", "empty", format!("Порожній переклад{}", pn), None, part));
            continue;
        }
        if tgt == src {
            continue; // untouched part: nothing to check
        }
        // ---- protected tags / placeholders
        let (ts, tt) = (tags(src), tags(tgt));
        if ts != tt {
            let mut a = ts.clone();
            let mut b = tt.clone();
            a.sort();
            b.sort();
            if a != b {
                let missing: Vec<String> = a.iter().filter(|x| !b.contains(x)).cloned().collect();
                let extra: Vec<String> = b.iter().filter(|x| !a.contains(x)).cloned().collect();
                let mut m = format!("Теги не збігаються{}", pn);
                if !missing.is_empty() {
                    m += &format!(". Пропущено: {}", missing.join(" "));
                }
                if !extra.is_empty() {
                    m += &format!(". Зайве: {}", extra.join(" "));
                }
                if missing.is_empty() && extra.is_empty() {
                    m += &format!(". Кількість: {} у оригіналі, {} у перекладі", ts.len(), tt.len());
                }
                out.push(issue(s, "error", "tags", m, None, part));
            } else {
                out.push(issue(s, "warning", "tags_order", format!("Порядок тегів відрізняється від оригіналу{}", pn), None, part));
            }
        }
        // ---- run-time slots: the build needs {1}..{k} once each and in this order (a missing / extra one is
        // already reported above as a tag problem)
        let (ms, mt) = (slot_nums(src), slot_nums(tgt));
        if !ms.is_empty() {
            let mut sorted = mt.clone();
            sorted.sort_unstable();
            if sorted == (1..=ms.len()).collect::<Vec<_>>() && mt != sorted {
                out.push(issue(
                    s,
                    "error",
                    "slots_order",
                    format!("Позначки {{1}}{{2}}… мають іти по порядку: гра підставляє значення саме в цьому порядку{}", pn),
                    None,
                    part,
                ));
            }
        }
        // ---- real line breaks vs literal sequences
        let (ns, nt) = (newlines(src), newlines(tgt));
        if ns != nt {
            out.push(issue(s, "error", "newlines", format!("Переносів рядка: {} у оригіналі, {} у перекладі{}", ns, nt, pn), None, part));
        }
        let lit_t = literal_escapes(tgt);
        let lit_s = literal_escapes(src);
        if lit_t.len() > lit_s.len() {
            out.push(issue(
                s,
                "error",
                "literal_escape",
                format!("Буквальна послідовність {} у тексті. Це не справжній перенос рядка (нічого не замінюю автоматично){}", lit_t.join(" "), pn),
                None,
                part,
            ));
        }
        // ---- characters the fonts cannot draw
        let mut missing: Vec<char> = tgt.chars().filter(|c| !font_supports(*c)).collect();
        missing.sort();
        missing.dedup();
        if !missing.is_empty() {
            let list: String = missing.iter().map(|c| format!("«{}» U+{:04X}", c, *c as u32)).collect::<Vec<_>>().join(", ");
            let sug = if missing.contains(&'\u{02BC}') { Some("Замініть ʼ (U+02BC) на апостроф ’ (U+2019) — він є у шрифті".to_string()) } else { None };
            out.push(issue(s, "error", "missing_glyph", format!("У шрифтах немає гліфів: {}{}", list, pn), sug, part));
        }
        // ---- whitespace
        if tgt.contains("  ") && !src.contains("  ") {
            out.push(issue(s, "warning", "double_space", format!("Подвійні пробіли{}", pn), None, part));
        }
        let (ls, lt) = (src.starts_with(' '), tgt.starts_with(' '));
        let (es, et) = (src.ends_with(' '), tgt.ends_with(' '));
        if ls != lt || es != et {
            out.push(issue(
                s,
                "warning",
                "edge_space",
                format!("Пробіли на краях відрізняються від оригіналу (початок: {}→{}, кінець: {}→{}){}", ls, lt, es, et, pn),
                None,
                part,
            ));
        }
        // ---- script mixing
        for w in tgt.split(|c: char| !c.is_alphabetic() && c != '\'' && c != '\u{2019}') {
            let cy = w.chars().any(is_cyrillic);
            let la = w.chars().any(is_latin_letter);
            if cy && la {
                let fixed: String = w.chars().map(|c| LATIN_TO_CYR.iter().find(|(l, _)| *l == c).map(|(_, y)| *y).unwrap_or(c)).collect();
                let sug = if fixed.chars().all(|c| !is_latin_letter(c)) { Some(format!("Можливо, мало бути «{}» (латинські літери-двійники)", fixed)) } else { None };
                out.push(issue(s, "error", "mixed_script", format!("Змішано кирилицю й латиницю в слові «{}»{}", w, pn), sug, part));
            }
        }
        // ---- untranslated English
        let latin_words: Vec<&str> = tgt
            .split(|c: char| !c.is_alphabetic())
            .filter(|w| w.chars().count() >= 3 && w.chars().all(|c| c.is_ascii_alphabetic()))
            .collect();
        if latin_words.len() >= 2 && has_letters(tgt) {
            out.push(issue(s, "warning", "english_left", format!("Схоже, лишився англійський текст: {}{}", latin_words.join(" "), pn), None, part));
        }
        // ---- length
        let (cs, ct) = (src.chars().count() as f64, tgt.chars().count() as f64);
        if cs >= 12.0 {
            if ct / cs > cfg.ratio_high {
                out.push(issue(s, "warning", "too_long", format!("Підозріло довгий переклад: {} проти {} символів{}", ct as usize, cs as usize, pn), None, part));
            } else if ct / cs < cfg.ratio_low {
                out.push(issue(s, "warning", "too_short", format!("Підозріло короткий переклад: {} проти {} символів{}", ct as usize, cs as usize, pn), None, part));
            }
        }
        if cfg.max_chars_per_line > 0 {
            for (li, line) in tgt.split('\n').enumerate() {
                let visible: usize = line.chars().filter(|c| !is_pua(*c)).count();
                if visible > cfg.max_chars_per_line {
                    out.push(issue(s, "error", "limit", format!("Рядок {} перевищує ліміт: {} / {}{}", li + 1, visible, cfg.max_chars_per_line, pn), None, part));
                }
            }
        }
        // ---- typography
        if cfg.check_punctuation {
            punctuation(s, tgt, src, &pn, part, cfg.style_hints, &mut out);
        }
        // ---- rules written by the user
        if !cfg.user_rules.is_empty() {
            let low = tgt.to_lowercase();
            for r in &cfg.user_rules {
                let bad = r.bad.trim().to_lowercase();
                if !bad.is_empty() && low.contains(&bad) {
                    let msg = if r.note.trim().is_empty() { format!("Ваше правило: «{}»{}", r.bad.trim(), pn) } else { format!("{}{}", r.note.trim(), pn) };
                    let sug = if r.good.trim().is_empty() { None } else { Some(r.good.trim().to_string()) };
                    out.push(issue(s, "hint", "user_rule", msg, sug, part));
                }
            }
        }
    }
    // ---- glossary (recommendations from the dictionary)
    glossary_check(s, ctx, &mut out);
    // ---- consistency across segments
    if let Some(v) = ctx.same_source.get(&norm(&s.source.join("\n"))) {
        let me = s.target.join("\n");
        if v.iter().any(|(id, t)| *id != s.id && *t != me) {
            out.push(issue(s, "hint", "inconsistent", "Однаковий оригінал перекладено по-різному в інших сегментах".into(), None, None));
        }
    }
    out
}

/// Categories whose entries are whole labels / titles (buttons, menu items, quest and graffiti names).
fn is_label_category(c: &str) -> bool {
    matches!(c, "Інтерфейс" | "Назви та написи")
}

/// Comparable form of a short text: lower case, no icon codes, no surrounding punctuation, single spaces.
fn label_norm(s: &str) -> String {
    let t: String = s.chars().filter(|c| !is_pua(*c)).collect();
    let t = t.to_lowercase();
    let t = t.trim_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ':' | '!' | '?' | '…' | '"' | '«' | '»' | '“' | '”' | '’' | '\''));
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The dictionary only RECOMMENDS: a label entry (UI string, title) applies when the whole segment is that
/// label, never to a word inside a sentence (so "On" does not fire on "Come on"); names and terms apply to
/// whole words inside sentences; very short generic words never apply inside sentences.
fn glossary_check(s: &SegRow, ctx: &QaCtx, out: &mut Vec<QaIssue>) {
    let level = match ctx.settings.glossary_level.as_str() {
        "off" => return,
        "warning" => "warning",
        _ => "hint",
    };
    let src_all = s.source.join("\n");
    let tgt_all = s.target.join("\n");
    let src_norm = label_norm(&src_all);
    for g in ctx.terms.find(&src_all) {
        let label = is_label_category(&g.category);
        if label {
            if label_norm(&g.en) != src_norm {
                continue;
            }
        } else if g.en.trim().chars().count() <= 3 && g.category != "Персонажі" {
            continue;
        }
        if term_used(&tgt_all, g) {
            continue;
        }
        let (lv, msg) = if label {
            ("hint", format!("Словник пропонує для цього напису: «{}»", g.ua))
        } else {
            (level, format!("У словнику: «{}» → «{}»", g.en, g.ua))
        };
        out.push(issue(s, lv, "glossary", msg, Some(g.ua.clone()), None));
    }
}

fn punctuation(s: &SegRow, tgt: &str, src: &str, pn: &str, part: Option<usize>, style: bool, out: &mut Vec<QaIssue>) {
    let chars: Vec<char> = tgt.chars().collect();
    // space before , . ; : ! ?
    let mut bad_space = false;
    let mut no_space_after = false;
    for i in 1..chars.len() {
        if chars[i - 1] == ' ' && matches!(chars[i], ',' | ';' | ':' | '!' | '?') {
            bad_space = true;
        }
        if matches!(chars[i - 1], ',' | ';' | ':') && i < chars.len() && chars[i].is_alphabetic() {
            no_space_after = true;
        }
    }
    if bad_space {
        out.push(issue(s, "warning", "space_before_punct", format!("Пробіл перед розділовим знаком{}", pn), None, part));
    }
    if style && no_space_after {
        out.push(issue(s, "hint", "space_after_punct", format!("Немає пробілу після розділового знака{}", pn), None, part));
    }
    // apostrophe
    let mut apos = false;
    for i in 1..chars.len().saturating_sub(1) {
        if (chars[i] == '\'' || chars[i] == '`') && is_cyrillic(chars[i - 1]) && is_cyrillic(chars[i + 1]) {
            apos = true;
        }
    }
    if style && apos {
        out.push(issue(s, "hint", "apostrophe", format!("Прямий апостроф між літерами{}", pn), Some("Використовуйте ’ (U+2019): він є у шрифтах і виглядає однаково у всіх гарнітурах".into()), part));
    }
    // dots
    if style && tgt.contains("..") && !tgt.contains("...") {
        out.push(issue(s, "hint", "dots", format!("Дві крапки підряд{}", pn), None, part));
    }
    if style && tgt.contains("...") && src.contains('\u{2026}') {
        out.push(issue(s, "hint", "ellipsis", format!("Оригінал використовує «…», переклад — три крапки{}", pn), Some("Замініть на … (U+2026)".into()), part));
    }
    // quotes and brackets balance
    let cnt = |c: char| tgt.chars().filter(|x| *x == c).count();
    if cnt('«') != cnt('»') || cnt('“') != cnt('”') {
        out.push(issue(s, "warning", "quotes_balance", format!("Непарні лапки{}", pn), None, part));
    }
    if cnt('(') != cnt(')') || cnt('[') != cnt(']') || cnt('{') != cnt('}') {
        out.push(issue(s, "warning", "brackets_balance", format!("Непарні дужки{}", pn), None, part));
    }
    if style && cnt('"') > 0 {
        out.push(issue(s, "hint", "straight_quotes", format!("Прямі лапки \"{}", pn), Some("Українські лапки «…» є у шрифтах".into()), part));
    }
}

/// Same as [`run_all`] with an already prepared (cached) term set.
pub fn run_all_with_terms(all: &[SegRow], glossary: &[GlossaryEntry], terms: std::sync::Arc<CompiledTerms>, settings: QaSettings, ignore: &[(i64, String)]) -> Vec<QaIssue> {
    let ctx = QaCtx::with_terms(settings, glossary, terms, all);
    let ign: std::collections::HashSet<(i64, &str)> = ignore.iter().map(|(i, c)| (*i, c.as_str())).collect();
    let mut out = Vec::new();
    for s in all {
        for q in check_segment(s, &ctx) {
            if !ign.contains(&(q.segment_id, q.code.as_str())) {
                out.push(q);
            }
        }
    }
    out
}

/// Run QA for the whole project; issues of segments/codes the user marked as false positives are dropped.
pub fn run_all(all: &[SegRow], glossary: &[GlossaryEntry], settings: QaSettings, ignore: &[(i64, String)]) -> Vec<QaIssue> {
    let ctx = QaCtx::build(settings, glossary, all);
    let ign: std::collections::HashSet<(i64, &str)> = ignore.iter().map(|(i, c)| (*i, c.as_str())).collect();
    let mut out = Vec::new();
    for s in all {
        for q in check_segment(s, &ctx) {
            if !ign.contains(&(q.segment_id, q.code.as_str())) {
                out.push(q);
            }
        }
    }
    out
}

pub fn summary(issues: &[QaIssue]) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for i in issues {
        *m.entry(i.level.clone()).or_insert(0) += 1;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(id: i64, cat: &str, src: &[&str], tgt: &[&str], st: i32) -> SegRow {
        SegRow {
            id,
            ord: id,
            category: cat.into(),
            key: format!("u_test_{}", id),
            keys: vec![],
            prefix: "u_test".into(),
            repeat: 1,
            source: src.iter().map(|s| s.to_string()).collect(),
            target: tgt.iter().map(|s| s.to_string()).collect(),
            status: st,
            locked: false,
            pinned: false,
            comment: "".into(),
            context: "{}".into(),
            updated_at: 0,
        }
    }

    fn codes(s: &SegRow) -> Vec<String> {
        let ctx = QaCtx::build(QaSettings::default(), &[], &[]);
        check_segment(s, &ctx).into_iter().map(|i| i.code).collect()
    }

    #[test]
    fn untouched_and_locked_are_skipped() {
        assert!(codes(&seg(1, "UI", &["Hi"], &["Hi"], 0)).is_empty());
        let mut s = seg(1, "UI", &["Hi"], &[""], 1);
        s.locked = true;
        assert!(codes(&s).is_empty());
    }

    #[test]
    fn structure_rules() {
        assert!(codes(&seg(1, "UI", &["Hello"], &["  "], 1)).contains(&"empty".to_string()));
        assert!(codes(&seg(1, "Subtitle", &["a", "b"], &["x"], 1)).contains(&"parts_mismatch".to_string()));
        let c = codes(&seg(1, "UI", &["\u{F003}WARN\u{F003}\nLeft area\u{F005}"], &["ПОПЕРЕДЖЕННЯ\nЗалишили зону"], 2));
        assert!(c.contains(&"tags".to_string()));
        let c = codes(&seg(1, "UI", &["Press \u{F08E} to go"], &["Натисніть \u{F08E}, щоб піти"], 2));
        assert!(!c.contains(&"tags".to_string()) && !c.contains(&"tags_order".to_string()));
        let c = codes(&seg(1, "UI", &["A\nB"], &["А Б"], 2));
        assert!(c.contains(&"newlines".to_string()));
        // literal backslash-n is reported, never confused with a real new-line
        let c = codes(&seg(1, "UI", &["A\nB"], &["А\\nБ"], 2));
        assert!(c.contains(&"literal_escape".to_string()) && c.contains(&"newlines".to_string()));
    }

    #[test]
    fn placeholders_and_order() {
        let c = codes(&seg(1, "UI", &["%s found %d items"], &["Знайдено %s"], 2));
        assert!(c.contains(&"tags".to_string()));
        let c = codes(&seg(1, "UI", &["{a} and {b}"], &["{b} і {a}"], 2));
        assert!(c.contains(&"tags_order".to_string()));
    }

    #[test]
    fn run_time_slots() {
        let src = "{1} of {2} Blast Shards Collected";
        // markers missing: a tag error (the build would refuse it)
        assert!(codes(&seg(1, "UI", &[src], &["із  енергоуламків зібрано"], 2)).contains(&"tags".to_string()));
        // all markers, right order: no slot problem
        let c = codes(&seg(1, "UI", &[src], &["{1} із {2} енергоуламків зібрано"], 2));
        assert!(!c.contains(&"tags".to_string()) && !c.contains(&"slots_order".to_string()), "{:?}", c);
        // swapped order: error
        assert!(codes(&seg(1, "UI", &[src], &["{2} із {1} енергоуламків зібрано"], 2)).contains(&"slots_order".to_string()));
    }

    #[test]
    fn ukrainian_rules() {
        // style opinions are opt-in
        let c = codes(&seg(1, "UI", &["Hello world friend"], &["Прив'ят світ друже"], 2));
        assert!(!c.contains(&"apostrophe".to_string()), "no style hints by default");
        let st = QaSettings { style_hints: true, ..Default::default() };
        let ctx = QaCtx::build(st, &[], &[]);
        let c: Vec<String> = check_segment(&seg(1, "UI", &["Hello world friend"], &["Прив'ят світ друже"], 2), &ctx).into_iter().map(|i| i.code).collect();
        assert!(c.contains(&"apostrophe".to_string()));
        let c = codes(&seg(1, "UI", &["Hello world friend"], &["Привіт зʼїзд друже"], 2));
        assert!(c.contains(&"missing_glyph".to_string()), "U+02BC has no glyph");
        let c = codes(&seg(1, "UI", &["Hello world friend"], &["Прuвіт світ друже"], 2));
        assert!(c.contains(&"mixed_script".to_string()));
        let c = codes(&seg(1, "UI", &["Hello world friend"], &["Привіт , світ  друже"], 2));
        assert!(c.contains(&"space_before_punct".to_string()) && c.contains(&"double_space".to_string()));
        // the program has no built-in opinions about wording: only the user's own rules apply
        let c = codes(&seg(1, "UI", &["Take part in the event now"], &["Приймати участь у події зараз"], 2));
        assert!(!c.contains(&"calque".to_string()) && !c.contains(&"user_rule".to_string()));
        let st = QaSettings { user_rules: vec![UserRule { bad: "приймати участь".into(), good: "брати участь".into(), note: "моє правило".into() }], ..Default::default() };
        let ctx = QaCtx::build(st, &[], &[]);
        let iss = check_segment(&seg(1, "UI", &["Take part in the event now"], &["Приймати участь у події зараз"], 2), &ctx);
        assert!(iss.iter().any(|i| i.code == "user_rule" && i.suggestion.as_deref() == Some("брати участь") && i.message.starts_with("моє правило")));
        let c = codes(&seg(1, "UI", &["Take part in the event now"], &["Take part in the event now ок"], 2));
        assert!(c.contains(&"english_left".to_string()));
    }

    #[test]
    fn glossary_and_consistency() {
        let g = vec![GlossaryEntry { id: 1, en: "Conduit".into(), ua: "провідник".into(), category: "".into(), context: "".into(), comment: "".into(), approved: true, source: "".into(), variants: "".into() }];
        let a = seg(1, "UI", &["The Conduit is here"], &["Канал тут"], 2);
        let b = seg(2, "UI", &["Same text here"], &["Той самий текст"], 2);
        let c = seg(3, "Subtitle", &["Same text here"], &["Інакше"], 2);
        let all = vec![a.clone(), b.clone(), c.clone()];
        let ctx = QaCtx::build(QaSettings::default(), &g, &all);
        assert!(check_segment(&a, &ctx).iter().any(|i| i.code == "glossary"));
        assert!(check_segment(&b, &ctx).iter().any(|i| i.code == "inconsistent"));
        let ok = seg(4, "UI", &["The Conduit is here"], &["Провідник тут"], 2);
        assert!(!check_segment(&ok, &ctx).iter().any(|i| i.code == "glossary"));
    }

    fn term(en: &str, ua: &str, cat: &str) -> GlossaryEntry {
        GlossaryEntry { id: 1, en: en.into(), ua: ua.into(), category: cat.into(), context: "".into(), comment: "".into(), approved: true, source: "".into(), variants: "".into() }
    }

    fn gl_issues(settings: QaSettings, g: &[GlossaryEntry], src: &str, tgt: &str) -> Vec<QaIssue> {
        let s = seg(1, "UI", &[src], &[tgt], 2);
        let ctx = QaCtx::build(settings, g, &[]);
        check_segment(&s, &ctx).into_iter().filter(|i| i.code == "glossary").collect()
    }

    #[test]
    fn dictionary_labels_do_not_fire_inside_sentences() {
        let g = vec![term("On", "Увімк.", "Інтерфейс"), term("Hold Wireless Controller Sideways", "Тримайте ґеймпад горизонтально", "Інтерфейс")];
        // the reported false positive: «Come on» contains the word «on»
        assert!(gl_issues(QaSettings::default(), &g, "Come on", "Давай").is_empty());
        assert!(gl_issues(QaSettings::default(), &g, "Come on, we must hurry now", "Ходімо, треба поспішати").is_empty());
        // the whole segment IS the label: only a recommendation (hint), never a warning, even in strict mode
        let strict = QaSettings { glossary_level: "warning".into(), ..Default::default() };
        let v = gl_issues(strict.clone(), &g, "On", "Вкл");
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].level, "hint");
        assert!(v[0].message.starts_with("Словник пропонує"));
        assert!(gl_issues(QaSettings::default(), &g, "On", "Увімк.").is_empty());
        assert!(gl_issues(QaSettings::default(), &g, "\u{F08E} On:", "Увімк").is_empty(), "icons / punctuation around the label are ignored");
        // a long UI label that is not the whole text
        assert!(gl_issues(QaSettings::default(), &g, "Hold Wireless Controller Sideways to aim", "Тримай").is_empty());
    }

    #[test]
    fn dictionary_names_apply_in_sentences_with_the_chosen_strictness() {
        let g = vec![term("Delsin", "Делсін", "Персонажі"), term("Go", "Іти", "Ігрова механіка")];
        let off = QaSettings { glossary_level: "off".into(), ..Default::default() };
        assert!(gl_issues(off, &g, "Come on Delsin, hurry up", "Давай, швидше").is_empty());
        let v = gl_issues(QaSettings::default(), &g, "Come on Delsin, hurry up", "Давай, швидше");
        assert_eq!((v.len(), v[0].level.as_str()), (1, "hint"));
        assert!(gl_issues(QaSettings::default(), &g, "Come on Delsin, hurry up", "Давай, Делсіне").is_empty(), "case form accepted");
        let strict = QaSettings { glossary_level: "warning".into(), ..Default::default() };
        assert_eq!(gl_issues(strict, &g, "Come on Delsin, hurry up", "Давай, швидше")[0].level, "warning");
        // a short generic word is never enforced inside a sentence
        assert!(gl_issues(QaSettings::default(), &g, "Let's go now", "Ходімо зараз").is_empty());
    }

    #[test]
    fn false_positives_can_be_ignored() {
        let s = seg(7, "UI", &["Hello world friend"], &["Привіт , світ друже"], 2);
        let all = vec![s];
        let n = run_all(&all, &[], QaSettings::default(), &[]).len();
        let m = run_all(&all, &[], QaSettings::default(), &[(7, "space_before_punct".into())]).len();
        assert_eq!(n, m + 1);
    }

    #[test]
    fn limits() {
        let st = QaSettings { max_chars_per_line: 10, ..Default::default() };
        let ctx = QaCtx::build(st, &[], &[]);
        let s = seg(1, "UI", &["Hello world"], &["Привіт, чудовий світ"], 2);
        assert!(check_segment(&s, &ctx).iter().any(|i| i.code == "limit"));
    }
}
