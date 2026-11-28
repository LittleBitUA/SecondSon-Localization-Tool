//! Reading the game's OTHER language files (`lang_<language>_text.xpps`) for comparison with a translation.
//! Nothing here writes to the game: the files are only parsed, and their text is exported as reference TXT.
use crate::error::Result;
use crate::txtio::{esc, SegmentGroup};
use crate::load_groups;
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LangFile {
    /// "turkish" for lang_turkish_text.xpps
    pub code: String,
    pub path: String,
    pub size: u64,
}

/// `lang_<code>_text.xpps` files of a folder (the `_p` files and the English slot are not languages to compare).
pub fn scan_languages(dir: &Path) -> Result<Vec<LangFile>> {
    let mut out = vec![];
    let rd = std::fs::read_dir(dir).map_err(|e| crate::CoreError::Other(format!("{}: {}", dir.display(), e)))?;
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().to_string();
        let lower = name.to_lowercase();
        let Some(code) = lower.strip_prefix("lang_").and_then(|r| r.strip_suffix("_text.xpps")) else { continue };
        if code.is_empty() || code == "english" || !ent.path().is_file() {
            continue;
        }
        out.push(LangFile { code: code.to_string(), path: ent.path().to_string_lossy().to_string(), size: ent.metadata().map(|m| m.len()).unwrap_or(0) });
    }
    out.sort_by(|a, b| a.code.cmp(&b.code));
    Ok(out)
}

/// text id (key) -> parts of that language
pub fn language_map(path: &Path) -> Result<HashMap<String, Vec<String>>> {
    let mut m = HashMap::new();
    for g in load_groups(path)? {
        for k in &g.keys {
            m.entry(k.clone()).or_insert_with(|| g.original.clone());
        }
    }
    Ok(m)
}

pub struct ReferenceTxt {
    pub text: String,
    pub matched: u32,
    pub missing: u32,
}

/// Reference TXT of one language, numbered and headed exactly like the project's own TXT (so the files can be
/// opened side by side): the body of every entry is that language's text for the same text id.
pub fn reference_txt(groups: &[SegmentGroup], code: &str, lang: &HashMap<String, Vec<String>>) -> ReferenceTxt {
    let mut lines: Vec<String> = vec![
        format!("# inFAMOUS: Second Son - REFERENCE: language \"{}\" (lang_{}_text.xpps)", code, code),
        "# Only for comparing translations. Same numbering and headers as the project TXT; under each header is the text".into(),
        "# of this language for the same text id. DO NOT import this file into a project.".into(),
        "# [немає в цій мові] = this language has no entry with that id.".into(),
        String::new(),
    ];
    let (mut matched, mut missing) = (0u32, 0u32);
    for g in groups {
        let src = g.original.iter().map(|p| esc(p)).collect::<Vec<_>>().join(" $ ");
        let cnt = if g.keys.len() > 1 { format!(" \u{b7} x{}", g.keys.len()) } else { String::new() };
        lines.push(format!("### {}  \u{2014} {} \u{b7} {}{} \u{b7} {}", g.n, g.category, g.keys[0], cnt, src));
        match g.keys.iter().find_map(|k| lang.get(k)) {
            Some(parts) => {
                matched += 1;
                lines.push(parts.iter().map(|p| esc(p)).collect::<Vec<_>>().join("\n"));
            }
            None => {
                missing += 1;
                lines.push("[немає в цій мові]".into());
            }
        }
        lines.push(String::new());
    }
    ReferenceTxt { text: lines.join("\n"), matched, missing }
}
