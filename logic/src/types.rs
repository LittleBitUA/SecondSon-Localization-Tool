use serde::{Deserialize, Serialize};

/// Translation status of a segment.
pub mod status {
    pub const UNTRANSLATED: i32 = 0;
    pub const DRAFT: i32 = 1;
    pub const TRANSLATED: i32 = 2;
    pub const NEEDS_REVIEW: i32 = 3;
    pub const EDITED: i32 = 4;
    pub const CONFIRMED: i32 = 5;
    pub const QUERY: i32 = 6;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewSeg {
    pub id: i64,
    pub category: String,
    pub keys: Vec<String>,
    pub source: Vec<String>,
    pub target: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SegRow {
    pub id: i64,
    pub ord: i64,
    pub category: String,
    pub key: String,
    pub keys: Vec<String>,
    pub prefix: String,
    pub repeat: i64,
    pub source: Vec<String>,
    pub target: Vec<String>,
    pub status: i32,
    pub locked: bool,
    pub pinned: bool,
    pub comment: String,
    pub context: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SegQuery {
    #[serde(default)]
    pub offset: i64,
    #[serde(default = "default_limit")]
    pub limit: i64,
    #[serde(default)]
    pub statuses: Vec<i32>,
    pub category: Option<String>,
    pub prefix: Option<String>,
    pub text: Option<String>,
    #[serde(default)]
    pub only_pinned: bool,
    #[serde(default)]
    pub only_commented: bool,
    #[serde(default)]
    pub only_locked: bool,
    #[serde(default)]
    pub only_changed: bool,
    pub ids: Option<Vec<i64>>,
    pub sort: Option<String>,
    #[serde(default)]
    pub desc: bool,
    /// do not COUNT the whole result set (follow-up pages: the total is already known) -> `total = -1`
    #[serde(default)]
    pub skip_total: bool,
}
fn default_limit() -> i64 {
    200
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SegPage {
    pub rows: Vec<SegRow>,
    pub total: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveReq {
    pub target: Option<Vec<String>>,
    pub status: Option<i32>,
    pub comment: Option<String>,
    pub locked: Option<bool>,
    pub pinned: Option<bool>,
    pub context: Option<String>,
    pub batch: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRow {
    pub id: i64,
    pub segment_id: i64,
    pub key: String,
    pub batch: i64,
    pub ts: i64,
    pub old_target: Vec<String>,
    pub new_target: Vec<String>,
    pub old_status: i32,
    pub new_status: i32,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlossaryEntry {
    #[serde(default)]
    pub id: i64,
    pub en: String,
    pub ua: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub context: String,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub approved: bool,
    #[serde(default)]
    pub source: String,
    /// alternative spellings / allowed forms, separated by `;`
    #[serde(default)]
    pub variants: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TmMatch {
    pub id: i64,
    pub src: String,
    pub tgt: String,
    pub score: u32,
    pub segment_id: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QaIssue {
    pub segment_id: i64,
    pub key: String,
    /// "critical" | "error" | "warning" | "hint"
    pub level: String,
    pub code: String,
    pub message: String,
    pub suggestion: Option<String>,
    /// index of the part the problem belongs to (None = whole segment)
    pub part: Option<usize>,
}

/// A rule written by the USER (the program ships no linguistic opinions of its own).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct UserRule {
    /// text to look for in the translation (case-insensitive)
    pub bad: String,
    /// what to suggest instead (optional)
    pub good: String,
    /// note shown to the translator (optional)
    pub note: String,
}
impl Default for UserRule {
    fn default() -> Self {
        UserRule { bad: String::new(), good: String::new(), note: String::new() }
    }
}

/// QA configuration.  Defaults are conservative: only objective structural checks plus dictionary
/// *recommendations*.  Stylistic hints and user rules are opt-in.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct QaSettings {
    pub max_chars_per_line: usize,
    pub ratio_high: f64,
    pub ratio_low: f64,
    /// "off" | "hint" (default) | "warning"
    pub glossary_level: String,
    /// objective typography: space before , ; : ! ?  and unbalanced quotes/brackets
    pub check_punctuation: bool,
    /// opinions about style: apostrophe / dots / ellipsis / straight quotes / missing space after a comma
    pub style_hints: bool,
    pub user_rules: Vec<UserRule>,
}
impl Default for QaSettings {
    fn default() -> Self {
        QaSettings {
            max_chars_per_line: 0,
            ratio_high: 2.4,
            ratio_low: 0.35,
            glossary_level: "hint".into(),
            check_punctuation: true,
            style_hints: false,
            user_rules: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub segment_id: i64,
    pub key: String,
    pub field: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceItem {
    pub segment_id: i64,
    pub key: String,
    pub before: Vec<String>,
    pub after: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchOpts {
    pub query: String,
    #[serde(default)]
    pub regex: bool,
    #[serde(default)]
    pub case_sensitive: bool,
    #[serde(default)]
    pub whole_word: bool,
    /// any of "id", "source", "target", "comment", "glossary"
    #[serde(default)]
    pub fields: Vec<String>,
    #[serde(default)]
    pub only_untranslated: bool,
    #[serde(default)]
    pub only_unconfirmed: bool,
    pub prefix: Option<String>,
    #[serde(default)]
    pub limit: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub total: i64,
    pub counted: i64,
    pub untranslated: i64,
    pub draft: i64,
    pub translated: i64,
    pub needs_review: i64,
    pub edited: i64,
    pub confirmed: i64,
    pub query: i64,
    pub locked: i64,
    pub translated_pct: f64,
    pub edited_pct: f64,
    pub confirmed_pct: f64,
    pub words_en: i64,
    pub words_ua: i64,
    pub chars_en: i64,
    pub chars_ua: i64,
    pub by_prefix: Vec<PrefixStat>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrefixStat {
    pub prefix: String,
    pub total: i64,
    pub translated: i64,
    pub edited: i64,
    pub confirmed: i64,
}
