//! Tauri commands: thin wrappers over `studio-logic` (database, QA, glossary, TM, search, stats) and
//! `secondson-core` (XPPS engine).  Heavy work runs on blocking threads so the window never freezes.
use secondson_core as core;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use studio_logic as logic;
use studio_logic::{glossary, qa, search, stats, tm, Db, *};
use tauri::{AppHandle, Emitter, Manager, State};

pub struct GlossaryCache {
    pub entries: Vec<GlossaryEntry>,
    pub terms: Arc<glossary::CompiledTerms>,
}

pub struct AppState {
    pub db: Mutex<Option<Db>>,
    /// glossary + prepared term set, rebuilt only after the glossary (or the project) changed
    pub glossary: Mutex<Option<Arc<GlossaryCache>>>,
}

fn invalidate_glossary(st: &Shared) {
    if let Ok(mut g) = st.glossary.lock() {
        *g = None;
    }
}

fn glossary_cache(st: &Shared, db: &Db) -> Res<Arc<GlossaryCache>> {
    let mut g = st.glossary.lock().map_err(|_| "lock".to_string())?;
    if let Some(c) = g.as_ref() {
        return Ok(c.clone());
    }
    let entries = glossary::list(&db.conn, None, None)?;
    let terms = Arc::new(glossary::CompiledTerms::new(&entries));
    let c = Arc::new(GlossaryCache { entries, terms });
    *g = Some(c.clone());
    Ok(c)
}
pub type Shared = Arc<AppState>;
type Res<T> = Result<T, String>;

fn with_db<T>(st: &Shared, f: impl FnOnce(&mut Db) -> Res<T>) -> Res<T> {
    let mut g = st.db.lock().map_err(|_| "внутрішня помилка блокування".to_string())?;
    let db = g.as_mut().ok_or("проєкт не відкрито")?;
    f(db)
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

// ------------------------------------------------------------------------------ project
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    pub name: String,
    pub db_path: String,
    pub en_path: String,
    pub ru_path: String,
    pub game_path: String,
    /// translation TXT of lang_english_text_p.xpps that is built together with the main file (optional)
    pub p_txt_path: String,
    /// text groups of the `_p` section kept in the project (0 = none)
    pub p_section_groups: i64,
    pub total: i64,
    pub prefixes: Vec<PrefixInfo>,
    pub source_sha256: String,
    /// do the stored paths exist on THIS computer (projects are passed between people)
    pub en_ok: bool,
    pub ru_ok: bool,
    pub game_ok: bool,
}
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PrefixInfo {
    pub prefix: String,
    pub total: i64,
    pub translated: i64,
}

pub fn info_of(db: &Db) -> Res<ProjectInfo> {
    let en_path = db.meta_get("en_path").unwrap_or_default();
    let ru_path = db.meta_get("ru_path").unwrap_or_default();
    let game_path = db.meta_get("game_path").unwrap_or_default();
    let total: i64 = db.conn.query_row("SELECT COUNT(*) FROM segments", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    Ok(ProjectInfo {
        name: db.meta_get("name").unwrap_or_else(|| "Проєкт".into()),
        db_path: db.path.to_string_lossy().into(),
        en_ok: !en_path.is_empty() && Path::new(&en_path).is_file(),
        ru_ok: !ru_path.is_empty() && Path::new(&ru_path).is_file(),
        game_ok: !game_path.is_empty() && Path::new(&game_path).is_dir(),
        en_path,
        ru_path,
        game_path,
        p_txt_path: db.meta_get("p_txt_path").unwrap_or_default(),
        p_section_groups: db.meta_get("p_section").map(|p| count_blocks(&p) as i64).unwrap_or(0),
        total,
        prefixes: db.prefixes()?.into_iter().map(|(prefix, total, translated)| PrefixInfo { prefix, total, translated }).collect(),
        source_sha256: db.meta_get("source_sha256").unwrap_or_default(),
    })
}

fn sha256_file(p: &Path) -> Res<String> {
    use sha2::{Digest, Sha256};
    let b = std::fs::read(p).map_err(|e| format!("{}: {}", p.display(), e))?;
    Ok(Sha256::digest(&b).iter().map(|x| format!("{:02x}", x)).collect())
}

pub fn groups_of(db: &Db) -> Res<Vec<core::SegmentGroup>> {
    Ok(db
        .all()?
        .into_iter()
        .map(|s| core::SegmentGroup { n: s.id as u32, category: s.category, keys: s.keys, original: s.source, entries: vec![], member_slots: vec![] })
        .collect())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateReq {
    pub en_path: String,
    pub ru_path: String,
    pub db_path: String,
    pub txt_path: Option<String>,
    pub name: Option<String>,
}

#[tauri::command]
pub async fn project_create(state: State<'_, Shared>, req: CreateReq) -> Res<ProjectInfo> {
    let st = state.inner().clone();
    blocking(move || {
        let en = PathBuf::from(&req.en_path);
        let groups = core::load_groups(&en).map_err(|e| e.to_string())?;
        let mut segs: Vec<NewSeg> = groups
            .iter()
            .map(|g| NewSeg { id: g.n as i64, category: g.category.clone(), keys: g.keys.clone(), source: g.original.clone(), target: g.original.clone() })
            .collect();
        let mut report = None;
        let mut p_section: Option<String> = None;
        if let Some(t) = &req.txt_path {
            let raw = std::fs::read_to_string(t).map_err(|e| format!("{}: {}", t, e))?;
            p_section = p_section_of(&raw);
            let (tr, rep) = core::import_translation(&groups, raw.trim_start_matches('\u{feff}'));
            if !rep.errors.is_empty() {
                return Err(format!("файл перекладу містить помилки: {}", rep.errors.iter().take(5).cloned().collect::<Vec<_>>().join("; ")));
            }
            for s in segs.iter_mut() {
                if let Some(p) = tr.get(&(s.id as u32)) {
                    s.target = p.clone();
                }
            }
            report = Some(rep);
        }
        let name = req.name.clone().unwrap_or_else(|| "inFAMOUS: Second Son (UA)".into());
        let mut meta = vec![
            ("name".to_string(), name),
            ("en_path".to_string(), req.en_path.clone()),
            ("ru_path".to_string(), req.ru_path.clone()),
            ("source_sha256".to_string(), sha256_file(&en)?),
            ("created".to_string(), db_now().to_string()),
        ];
        if let Some(r) = report {
            meta.push(("initial_import".to_string(), format!("{} змінених записів", r.changed_entries)));
        }
        let mut db = Db::create(Path::new(&req.db_path), &meta, &segs)?;
        if let Some(p) = &p_section {
            db.meta_set("p_section", p)?;
        }
        let info = info_of(&db)?;
        invalidate_glossary(&st);
        *st.db.lock().map_err(|_| "lock")? = Some(db);
        Ok(info)
    })
    .await
}

fn db_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// The English file must be the one the project was made from: same text groups with the same ids.
/// (Group numbers and ids are what the translation is stored under; a different file would silently shift them.)
pub fn verify_en_matches(db: &Db, path: &Path) -> Res<()> {
    if !path.is_file() {
        return Err(format!("файл не знайдено: {}", path.display()));
    }
    let groups = core::load_groups(path).map_err(|e| format!("це не англійський lang_english_text.xpps: {}", e))?;
    let rows = db.all()?;
    if groups.len() != rows.len() {
        return Err(format!("цей файл містить {} текстових груп, а проєкт — {}: це інша версія файлу", groups.len(), rows.len()));
    }
    for (g, r) in groups.iter().zip(rows.iter()) {
        if g.n as i64 != r.id || g.keys != r.keys || !source_matches(&g.original, &r.source) {
            return Err(format!("цей файл не збігається з проєктом (відрізняється запис №{}): потрібен той самий чистий оригінал, з якого створено проєкт", r.id));
        }
    }
    Ok(())
}



/// Name of the game file a project/quick build is for: `lang_english_text.xpps`, or e.g. `lang_english_text_p.xpps`
/// (photo mode, stencil art ...).  Taken from the English file's own name (a `.studio-backup` suffix is ignored).
pub fn target_name(en: &str) -> String {
    let name = en.rsplit(|c| c == '/' || c == '\\').next().unwrap_or("").to_string();
    let name = name.strip_suffix(".studio-backup").unwrap_or(&name).to_string();
    let l = name.to_ascii_lowercase();
    if l.starts_with("lang_english_text") && l.ends_with(".xpps") { name } else { "lang_english_text.xpps".to_string() }
}

/// Fonts only exist in the main text file; `lang_english_text_p.xpps` has none (text only).
fn has_fonts(path: &Path) -> bool {
    core::list_fonts(path).map(|f| !f.is_empty()).unwrap_or(false)
}


/// A patch folder next to the game folder (`CUSA00004-patch`, `CUSA00004-UPDATE` ...) can hold its OWN copy of the same file;
/// the game reads that one first (found with a user's `lang_english_text_p.xpps`: the copy in `CUSA00004` was ignored).  Replace
/// every such copy that is the same game's file (same text groups as `reference`); each keeps a `.studio-backup`.  Only
/// files that already exist are replaced, nothing is created.
pub fn install_siblings(built: &Path, game_dir: &Path, name: &str, reference: &[core::SegmentGroup]) -> Res<Vec<String>> {
    let mut out = vec![];
    let Some(cusa_dir) = game_dir.parent().and_then(|p| p.parent()) else { return Ok(out) };
    let Some(parent) = cusa_dir.parent() else { return Ok(out) };
    let id: String = cusa_dir.file_name().map(|n| n.to_string_lossy().chars().take(9).collect::<String>().to_ascii_uppercase()).unwrap_or_default();
    if !id.starts_with("CUSA") {
        return Ok(out);
    }
    let Ok(rd) = std::fs::read_dir(parent) else { return Ok(out) };
    let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir() && p != cusa_dir).collect();
    dirs.sort();
    for dir in dirs {
        let n = dir.file_name().map(|n| n.to_string_lossy().to_ascii_uppercase()).unwrap_or_default();
        if !n.starts_with(&id) {
            continue;
        }
        let cache = dir.join("art").join("cache");
        let target = cache.join(name);
        if !target.is_file() {
            continue;
        }
        let orig = original_in(&cache, name);
        let same = core::load_groups(&orig).map(|g| g.len() == reference.len() && g.iter().zip(reference.iter()).all(|(a, b)| a.keys == b.keys)).unwrap_or(false);
        if !same {
            out.push(format!("пропущено (інша версія файлу): {}", target.display()));
            continue;
        }
        let backup = cache.join(format!("{}.studio-backup", name));
        if !backup.exists() {
            std::fs::copy(&target, &backup).map_err(|e| format!("не вдалося зберегти резервну копію {}: {}", backup.display(), e))?;
        }
        let tmp = cache.join(format!(".{}.tmp", name));
        std::fs::copy(built, &tmp).map_err(|e| format!("{}: {}", tmp.display(), e))?;
        std::fs::rename(&tmp, &target).map_err(|e| { let _ = std::fs::remove_file(&tmp); format!("{}: {}", target.display(), e) })?;
        out.push(format!("також встановлено: {}", target.display()));
    }
    Ok(out)
}

/// The English file a project was made from may be the game's own `lang_english_text.xpps`.  The first install
/// REPLACES that file with the translation (the installer keeps the untouched original next to it as
/// `lang_english_text.xpps.studio-backup`), so later builds must not read it as the English source: the groups would
/// differ (equal translations merge) and every number after the first merge would shift.
/// Returns the file to build from: `en` itself when it is the project's original, else the backup when that is.
pub fn pick_clean_english(db: &Db, en: &Path) -> Res<PathBuf> {
    if verify_en_matches(db, en).is_ok() {
        return Ok(en.to_path_buf());
    }
    let backup = en.with_file_name(format!("{}.studio-backup", target_name(&en.to_string_lossy())));
    if backup.is_file() && verify_en_matches(db, &backup).is_ok() {
        return Ok(backup);
    }
    match verify_en_matches(db, en) {
        Err(e) => Err(format!(
            "англійський файл проєкту ({}) — не чистий оригінал: {}. Імовірно, у нього вже встановлено переклад. Проєкт → Файли проєкту… — вкажіть чистий оригінал (або lang_english_text.xpps.studio-backup поруч)",
            en.display(),
            e
        )),
        Ok(()) => Ok(en.to_path_buf()),
    }
}

/// The engine shows `{1}`, `{2}` markers in the source of the UI strings that get a run-time value inserted
/// (docs/FORMAT.md section 6).  Projects made before that keep the plain text: both forms are the same source.
fn source_matches(engine: &[String], stored: &[String]) -> bool {
    engine == stored
        || (engine.len() == 1 && stored.len() == 1 && core::text::marker_count(&engine[0]) > 0 && core::text::strip_markers(&engine[0]) == stored[0])
}

/// Bring the project's sources in line with the engine's (markers shown).  A not yet translated segment follows;
/// a real translation of such a string stays as it is and the QA asks for the markers.  Returns how many changed.
pub fn migrate_slots(db: &mut Db, en: &Path) -> Res<usize> {
    let groups = core::load_groups(en).map_err(|e| e.to_string())?;
    let rows = db.all()?;
    if groups.len() != rows.len() {
        return Ok(0);
    }
    let mut items = Vec::new();
    for (g, r) in groups.iter().zip(rows.iter()) {
        if g.n as i64 != r.id || g.keys != r.keys {
            return Ok(0);
        }
        if g.original != r.source && source_matches(&g.original, &r.source) {
            items.push((r.id, g.original.clone()));
        }
    }
    if items.is_empty() {
        return Ok(0);
    }
    db.migrate_sources(&items)
}

/// Places where the originals may lie next to the project / the program (checked in this order).
fn candidate_dirs(db: &Db) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = db.path.parent() {
        v.push(d.to_path_buf());
        v.push(d.join("Оригінали"));
        v.push(d.join("originals"));
        v.push(d.join("Originals"));
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        v.push(d.join("Оригінали"));
        v.push(d.clone());
    }
    v
}

/// When a stored path is missing on this computer, look for the same file next to the project / program
/// (the English one only if it really matches the project) and remember it.  Returns what was changed.
pub fn auto_relink(db: &Db) -> Vec<String> {
    let mut notes = Vec::new();
    for (key, file, is_en) in [("en_path", "lang_english_text.xpps", true), ("ru_path", "lang_russian_text.xpps", false)] {
        let cur = db.meta_get(key).unwrap_or_default();
        if !cur.is_empty() && Path::new(&cur).is_file() {
            continue;
        }
        for d in candidate_dirs(db) {
            let p = d.join(file);
            if !p.is_file() {
                continue;
            }
            if is_en && verify_en_matches(db, &p).is_err() {
                continue;
            }
            if db.meta_set(key, &p.to_string_lossy()).is_ok() {
                notes.push(format!("{} знайдено автоматично: {}", file, p.display()));
            }
            break;
        }
    }
    notes
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelinkReq {
    pub en_path: Option<String>,
    pub ru_path: Option<String>,
    pub game_path: Option<String>,
}

/// Point the project at files on this computer.  The English file is verified against the project.
#[tauri::command]
pub async fn project_relink(state: State<'_, Shared>, req: RelinkReq) -> Res<ProjectInfo> {
    let st = state.inner().clone();
    blocking(move || {
        with_db(&st, |db| {
            if let Some(p) = req.en_path.as_deref().filter(|p| !p.is_empty()) {
                verify_en_matches(db, Path::new(p))?;
                migrate_slots(db, Path::new(p))?;
                db.meta_set("en_path", p)?;
                db.meta_set("source_sha256", &sha256_file(Path::new(p))?)?;
            }
            if let Some(p) = req.ru_path.as_deref().filter(|p| !p.is_empty()) {
                core::list_fonts(Path::new(p)).map_err(|e| format!("це не російський lang_russian_text.xpps: {}", e))?;
                db.meta_set("ru_path", p)?;
            }
            if let Some(p) = req.game_path.as_deref() {
                db.meta_set("game_path", p)?;
            }
            info_of(db)
        })
    })
    .await
}

#[tauri::command]
pub async fn project_open(state: State<'_, Shared>, db_path: String) -> Res<ProjectInfo> {
    let st = state.inner().clone();
    blocking(move || {
        let mut db = Db::open(Path::new(&db_path))?;
        let _notes = auto_relink(&db);
        // best effort: show the run-time slot markers in the sources (needs the English file to be found)
        if let Some(en) = db.meta_get("en_path").filter(|p| Path::new(p).is_file()) {
            let _ = migrate_slots(&mut db, Path::new(&en));
        }
        let info = info_of(&db)?;
        invalidate_glossary(&st);
        *st.db.lock().map_err(|_| "lock")? = Some(db);
        Ok(info)
    })
    .await
}

#[tauri::command]
pub fn project_close(state: State<'_, Shared>) -> Res<()> {
    *state.db.lock().map_err(|_| "lock".to_string())? = None;
    Ok(())
}

#[tauri::command]
pub fn project_info(state: State<'_, Shared>) -> Res<ProjectInfo> {
    with_db(&state, |db| info_of(db))
}

#[tauri::command]
pub fn project_set_meta(state: State<'_, Shared>, key: String, value: String) -> Res<()> {
    if !["name", "game_path", "en_path", "ru_path", "p_txt_path"].contains(&key.as_str()) {
        return Err("недозволений ключ".into());
    }
    with_db(&state, |db| db.meta_set(&key, &value))
}

#[tauri::command]
pub fn backup_now(state: State<'_, Shared>, keep: usize) -> Res<String> {
    with_db(&state, |db| {
        let dir = db.path.parent().ok_or("немає теки проєкту")?.join("backups");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let stem = db.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "project".into());
        let dest = dir.join(format!("{}-{}.ssproj", stem, db_now()));
        db.backup_to(&dest)?;
        // keep only the newest `keep` copies
        let mut files: Vec<_> = std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).filter(|p| p.extension().map(|x| x == "ssproj").unwrap_or(false)).collect();
        files.sort();
        while keep > 0 && files.len() > keep {
            let _ = std::fs::remove_file(files.remove(0));
        }
        Ok(dest.to_string_lossy().into())
    })
}

// ------------------------------------------------------------------------------ segments
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SegDetail {
    pub row: SegRow,
    pub neighbours: Vec<SegRow>,
    pub glossary: Vec<GlossaryEntry>,
    pub tm: Vec<TmMatch>,
    pub qa: Vec<QaIssue>,
}

#[tauri::command]
pub fn segments_query(state: State<'_, Shared>, q: SegQuery) -> Res<SegPage> {
    with_db(&state, |db| db.query(&q))
}

#[tauri::command]
pub fn segment_position(state: State<'_, Shared>, q: SegQuery, id: i64) -> Res<Option<i64>> {
    with_db(&state, |db| db.position(&q, id))
}

#[tauri::command]
pub async fn segment_get(state: State<'_, Shared>, id: i64, qa_settings: QaSettings) -> Res<SegDetail> {
    let st = state.inner().clone();
    blocking(move || {
        let cache_state = st.clone();
        with_db(&st, |db| {
            let row = db.get(id)?;
            let neighbours = db.neighbours(id, 3)?;
            let cache = glossary_cache(&cache_state, db)?;
            let found: Vec<GlossaryEntry> = cache.terms.find(&row.source.join("\n")).into_iter().cloned().collect();
            let tmm = tm::lookup(&db.conn, &row.source.join("\n"), 60)?.into_iter().filter(|m| m.segment_id != id).collect();
            let ign = db.qa_ignore_list()?;
            let ctx = qa::QaCtx::with_terms(qa_settings.clone(), &cache.entries, cache.terms.clone(), &[row.clone()]);
            let issues: Vec<QaIssue> = qa::check_segment(&row, &ctx).into_iter().filter(|i| !ign.iter().any(|(s, c)| *s == i.segment_id && *c == i.code)).collect();
            Ok(SegDetail { row, neighbours, glossary: found, tm: tmm, qa: issues })
        })
    })
    .await
}

#[tauri::command]
pub fn segment_save(state: State<'_, Shared>, id: i64, req: SaveReq) -> Res<SegRow> {
    with_db(&state, |db| db.save(id, &req))
}

#[tauri::command]
pub fn segments_bulk(state: State<'_, Shared>, ids: Vec<i64>, req: SaveReq) -> Res<i64> {
    with_db(&state, |db| db.bulk(&ids, &req))
}

#[tauri::command]
pub fn segments_copy_source(state: State<'_, Shared>, ids: Vec<i64>) -> Res<i64> {
    with_db(&state, |db| db.copy_source_to_target(&ids))
}

#[tauri::command]
pub fn history_list(state: State<'_, Shared>, segment_id: Option<i64>, limit: i64) -> Res<Vec<HistoryRow>> {
    with_db(&state, |db| db.history(segment_id, limit))
}

#[tauri::command]
pub fn history_undo(state: State<'_, Shared>, batch: i64) -> Res<usize> {
    with_db(&state, |db| db.undo_batch(batch))
}

// ------------------------------------------------------------------------------ QA / search
#[tauri::command]
pub async fn qa_run(state: State<'_, Shared>, settings: QaSettings) -> Res<Vec<QaIssue>> {
    let st = state.inner().clone();
    blocking(move || {
        with_db(&st, |db| {
            let all = db.all()?;
            let cache = glossary_cache(&st, db)?;
            let ign = db.qa_ignore_list()?;
            Ok(qa::run_all_with_terms(&all, &cache.entries, cache.terms.clone(), settings, &ign))
        })
    })
    .await
}

#[tauri::command]
pub fn qa_ignore(state: State<'_, Shared>, id: i64, code: String, on: bool) -> Res<()> {
    with_db(&state, |db| db.qa_ignore(id, &code, on))
}

#[tauri::command]
pub async fn search_run(state: State<'_, Shared>, opts: SearchOpts) -> Res<Vec<Hit>> {
    let st = state.inner().clone();
    blocking(move || {
        with_db(&st, |db| {
            let gl = glossary::list(&db.conn, None, None)?;
            search::run(db, &opts, &gl)
        })
    })
    .await
}

#[tauri::command]
pub async fn replace_preview(state: State<'_, Shared>, opts: SearchOpts, with: String) -> Res<Vec<ReplaceItem>> {
    let st = state.inner().clone();
    blocking(move || with_db(&st, |db| search::replace_preview(db, &opts, &with))).await
}

#[tauri::command]
pub async fn replace_apply(state: State<'_, Shared>, items: Vec<ReplaceItem>) -> Res<i64> {
    let st = state.inner().clone();
    blocking(move || with_db(&st, |db| search::replace_apply(db, &items))).await
}

// ------------------------------------------------------------------------------ glossary
#[tauri::command]
pub fn glossary_list(state: State<'_, Shared>, text: Option<String>, category: Option<String>) -> Res<Vec<GlossaryEntry>> {
    with_db(&state, |db| glossary::list(&db.conn, text.as_deref(), category.as_deref()))
}

#[tauri::command]
pub fn glossary_upsert(state: State<'_, Shared>, entry: GlossaryEntry) -> Res<i64> {
    invalidate_glossary(&state);
    with_db(&state, |db| glossary::upsert(&db.conn, &entry))
}

#[tauri::command]
pub fn glossary_delete(state: State<'_, Shared>, id: i64) -> Res<()> {
    invalidate_glossary(&state);
    with_db(&state, |db| glossary::delete(&db.conn, id))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlossaryProblems {
    pub duplicates: Vec<Vec<i64>>,
    pub conflicts: Vec<Vec<i64>>,
}

#[tauri::command]
pub fn glossary_problems(state: State<'_, Shared>) -> Res<GlossaryProblems> {
    with_db(&state, |db| {
        let all = glossary::list(&db.conn, None, None)?;
        let (duplicates, conflicts) = glossary::detect_problems(&all);
        Ok(GlossaryProblems { duplicates, conflicts })
    })
}

#[tauri::command]
pub fn glossary_import(state: State<'_, Shared>, path: String) -> Res<(usize, usize)> {
    invalidate_glossary(&state);
    with_db(&state, |db| {
        let p = Path::new(&path);
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if matches!(ext.as_str(), "zip" | "html" | "htm") {
            // editorial dictionary exported from Google Sheets (HTML sheets, possibly zipped)
            return glossary::import_entries(&db.conn, glossary::read_editorial(p)?);
        }
        let rows = match ext.as_str() {
            "xlsx" | "xls" | "ods" => glossary::read_xlsx(p)?,
            "tsv" | "tab" => glossary::parse_delimited(&std::fs::read_to_string(p).map_err(|e| e.to_string())?, b'\t')?,
            _ => {
                let t = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
                let delim = if t.lines().next().map(|l| l.matches(';').count() > l.matches(',').count()).unwrap_or(false) { b';' } else { b',' };
                glossary::parse_delimited(&t, delim)?
            }
        };
        glossary::import_entries(&db.conn, glossary::rows_to_entries(rows))
    })
}

#[tauri::command]
pub fn glossary_export(state: State<'_, Shared>, path: String) -> Res<usize> {
    with_db(&state, |db| {
        let all = glossary::list(&db.conn, None, None)?;
        let p = Path::new(&path);
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        match ext.as_str() {
            "xlsx" => glossary::write_xlsx(&all, p)?,
            "tsv" => atomic_write(p, glossary::write_delimited(&all, b'\t')?.as_bytes())?,
            _ => atomic_write(p, glossary::write_delimited(&all, b',')?.as_bytes())?,
        }
        Ok(all.len())
    })
}

// ------------------------------------------------------------------------------ TM
#[tauri::command]
pub fn tm_lookup(state: State<'_, Shared>, text: String, min_score: u32) -> Res<Vec<TmMatch>> {
    with_db(&state, |db| tm::lookup(&db.conn, &text, min_score))
}

#[tauri::command]
pub fn tm_search(state: State<'_, Shared>, q: String) -> Res<Vec<TmMatch>> {
    with_db(&state, |db| tm::search(&db.conn, &q, 500))
}

#[tauri::command]
pub fn tm_delete(state: State<'_, Shared>, id: i64) -> Res<()> {
    with_db(&state, |db| tm::delete(&db.conn, id))
}

#[tauri::command]
pub fn tm_count(state: State<'_, Shared>) -> Res<i64> {
    with_db(&state, |db| Ok(tm::count(&db.conn)))
}

#[tauri::command]
pub fn tm_conflicts(state: State<'_, Shared>) -> Res<Vec<(String, Vec<String>)>> {
    with_db(&state, |db| tm::conflicts(&db.conn))
}

#[tauri::command]
pub fn tm_import_tmx(state: State<'_, Shared>, path: String) -> Res<(usize, usize)> {
    with_db(&state, |db| tm::import_tmx(&db.conn, &std::fs::read_to_string(&path).map_err(|e| e.to_string())?))
}

#[tauri::command]
pub fn tm_export_tmx(state: State<'_, Shared>, path: String) -> Res<usize> {
    with_db(&state, |db| {
        atomic_write(Path::new(&path), tm::export_tmx(&db.conn)?.as_bytes())?;
        Ok(tm::count(&db.conn) as usize)
    })
}

/// Seed the memory from all confirmed segments (idempotent).
#[tauri::command]
pub fn tm_rebuild(state: State<'_, Shared>) -> Res<i64> {
    with_db(&state, |db| {
        for s in db.all()? {
            if s.status == status::CONFIRMED && s.target != s.source {
                tm::add(&db.conn, &s.source.join("\n"), &s.target.join("\n"), s.id)?;
            }
        }
        Ok(tm::count(&db.conn))
    })
}

// ------------------------------------------------------------------------------ stats
#[tauri::command]
pub async fn stats_get(state: State<'_, Shared>, full: Option<bool>) -> Res<Stats> {
    let st = state.inner().clone();
    // `full` adds word counts (reads every text); the default is the cheap SQL-only version used after each save
    blocking(move || with_db(&st, |db| if full.unwrap_or(false) { stats::compute(db) } else { stats::compute_fast(db) })).await
}

// ------------------------------------------------------------------------------ text import / export
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Res<()> {
    let dir = path.parent().ok_or("немає теки призначення")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!(".{}.tmp", path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()));
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

pub fn translations_map(db: &Db) -> Res<BTreeMap<u32, Vec<String>>> {
    let mut m = BTreeMap::new();
    for s in db.all()? {
        if s.target != s.source {
            m.insert(s.id as u32, s.target.clone());
        }
    }
    Ok(m)
}

/// The project's TXT.  When the project holds the texts of lang_english_text_p.xpps they follow after the marker line, so the user
/// keeps ONE shared TXT.
pub fn export_txt_shared(db: &Db, groups: &[core::SegmentGroup], tr: &std::collections::BTreeMap<u32, Vec<String>>) -> String {
    let mut t = core::export_txt(groups, tr);
    if let Some(p) = db.meta_get("p_section").filter(|p| has_blocks(p)) {
        if !t.ends_with('\n') {
            t.push('\n');
        }
        t.push('\n');
        t.push_str(core::P_MARK);
        t.push('\n');
        t.push_str(&p);
    }
    t
}

#[tauri::command]
pub fn text_export(state: State<'_, Shared>, kind: String, path: String) -> Res<usize> {
    with_db(&state, |db| {
        let groups = groups_of(db)?;
        let tr = translations_map(db)?;
        let text = match kind.as_str() {
            "txt" => export_txt_shared(db, &groups, &tr),
            "json" => core::export_json(&groups, &tr),
            "tsv" => core::export_tsv(&groups, &tr),
            _ => return Err("невідомий формат".into()),
        };
        // UTF-8 without BOM, LF endings: the same bytes the Python tool wrote
        atomic_write(Path::new(&path), text.as_bytes())?;
        Ok(groups.len())
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub changed_groups: u32,
    pub changed_entries: u32,
    pub unchanged: u32,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub batch: i64,
}

#[tauri::command]
pub fn text_import(state: State<'_, Shared>, kind: String, path: String) -> Res<ImportResult> {
    with_db(&state, |db| {
        let raw = std::fs::read_to_string(&path).map_err(|e| format!("{}: {}", path, e))?;
        apply_import(db, &kind, &raw)
    })
}

/// Import a TXT/JSON/TSV text into the project and report what really changed in it.
pub fn apply_import(db: &mut Db, kind: &str, raw: &str) -> Res<ImportResult> {
    let raw = raw.trim_start_matches('\u{feff}');
    if kind == "txt" {
        // a shared TXT carries the texts of lang_english_text_p.xpps after a marker line: kept in the project, built together
        if let Some(p) = p_section_of(raw) {
            db.meta_set("p_section", &p)?;
        }
    }
    let groups = groups_of(db)?;
    let (tr, rep) = match kind {
        "txt" => core::import_txt(&groups, raw),
        "csv" => core::import_flat_csv(&groups, raw),
        "json" => core::import_json(&groups, raw),
        "tsv" => core::import_tsv(&groups, raw),
        _ => return Err("невідомий формат".into()),
    };
    let mut batch = 0;
    // the engine's own counters compare with the English source, not with what the project already contains
    let (mut saved, mut same, mut locked) = (0u32, 0u32, 0u32);
    let mut warnings = rep.warnings;
    if rep.errors.is_empty() {
        batch = db.next_batch();
        for (n, parts) in tr {
            let cur = db.get(n as i64)?;
            if cur.target == parts {
                same += 1;
            } else if cur.locked {
                locked += 1;
            } else {
                db.save(n as i64, &SaveReq { target: Some(parts), batch: Some(batch), ..Default::default() })?;
                saved += 1;
            }
        }
        if locked > 0 {
            warnings.push(format!("{} заблокованих сегментів пропущено", locked));
        }
    }
    Ok(ImportResult { changed_groups: saved, changed_entries: saved, unchanged: rep.unchanged + same, errors: rep.errors, warnings, batch })
}

// ------------------------------------------------------------------------------ build / install
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildOpts {
    pub fonts: Vec<u32>,
    pub font_mode: String,
    /// install into the game folder (the folder that contains lang_english_text.xpps)
    pub install: bool,
    /// the user confirmed overwriting the existing game file
    pub confirm_overwrite: bool,
    /// the clean lang_english_text_p.xpps; the project's `_p` section (or `p_txt_path`) is built together with the main file
    pub en_p_path: Option<String>,
    /// an explicit TXT of the `_p` file (instead of the section stored in the project)
    pub p_txt_path: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildResult {
    pub report: core::BuildReport,
    pub out_path: String,
    pub installed_to: Option<String>,
    pub game_backup: Option<String>,
    /// copies in the patch folders next to the game folder (…/CUSA00004-patch/art/cache) that were replaced as well
    pub extra_installed: Vec<String>,
    /// the `_p` file built together with this one (from the shared TXT)
    pub p_result: Option<Box<BuildResult>>,
    /// why the `_p` part could not be built (the main file was built regardless)
    pub p_error: Option<String>,
}

#[tauri::command]
pub async fn build_run(app: AppHandle, state: State<'_, Shared>, opts: BuildOpts) -> Res<BuildResult> {
    let st = state.inner().clone();
    blocking(move || {
        let (en, ru, translations, out_path, game, edits, p_stored) = with_db(&st, |db| {
            let en = db.meta_get("en_path").ok_or("не вказано англійський XPPS")?;
            // the file may be the game's own (already replaced by an earlier install): see pick_clean_english
            let en = if Path::new(&en).is_file() { pick_clean_english(db, Path::new(&en))?.to_string_lossy().to_string() } else { en };
            let ru = db.meta_get("ru_path").unwrap_or_default();
            let dir = db.path.parent().ok_or("немає теки проєкту")?.join("build");
            let edits: FontEdits = db.meta_get("font_edits").and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
            let name = target_name(&en);
            Ok((en, ru, translations_map(db)?, dir.join(name), db.meta_get("game_path").unwrap_or_default(), edits, db.meta_get("p_section")))
        })?;
        if !Path::new(&en).is_file() {
            return Err(format!("не знайдено англійський lang_english_text.xpps ({}). Це проєкт з іншого комп'ютера: Проєкт → Файли проєкту… — вкажіть файл на цьому комп'ютері", en));
        }
        // lang_english_text_p.xpps has no fonts: text only
        let fonts: Vec<u32> = if has_fonts(Path::new(&en)) { opts.fonts.clone() } else { vec![] };
        if !fonts.is_empty() && !Path::new(&ru).is_file() {
            return Err("не знайдено російський lang_russian_text.xpps (потрібен для шрифтів). Проєкт → Файли проєкту… — вкажіть файл".to_string());
        }
        let name = target_name(&en);
        let target = if opts.install {
            if game.is_empty() {
                return Err("не вказано теку гри (art/cache)".into());
            }
            Some(Path::new(&game).join(&name))
        } else {
            None
        };
        let mut backup = None;
        if let Some(t) = &target {
            if t.exists() && !opts.confirm_overwrite {
                return Err("файл у теці гри вже існує — потрібне підтвердження заміни".into());
            }
            if t.exists() {
                // keep the very first file found in the game folder as a one-time backup
                let b = t.with_file_name(format!("{}.studio-backup", name));
                if !b.exists() {
                    std::fs::copy(t, &b).map_err(|e| format!("не вдалося зберегти резервну копію: {}", e))?;
                    backup = Some(b.to_string_lossy().to_string());
                }
            }
        }
        let req = core::BuildRequest {
            en_xpps: PathBuf::from(&en),
            ru_xpps: PathBuf::from(&ru),
            translations,
            fonts,
            font_mode: opts.font_mode.clone(),
            out_path: out_path.clone(),
            install_to: target.clone(),
            glyph_edits: edits.glyph_edits,
            extra_aliases: edits.extra_aliases,
        };
        let handle = app.clone();
        let report = core::build(&req, &move |m: &str| {
            let _ = handle.emit("build-progress", m.to_string());
        })
        .map_err(|e| e.to_string())?;
        let installed = if report.ok { target.clone().map(|t| t.to_string_lossy().to_string()) } else { None };
        let extra = if report.ok && opts.install {
            let reference = core::load_groups(Path::new(&en)).map_err(|e| e.to_string())?;
            install_siblings(&out_path, Path::new(&game), &name, &reference)?
        } else {
            vec![]
        };
        let mut result = BuildResult { report, out_path: out_path.to_string_lossy().into(), installed_to: installed, game_backup: backup, extra_installed: extra, p_result: None, p_error: None };
        // the `_p` texts of the same shared TXT (stored in the project), or an explicit `_p` TXT: built together
        if result.report.ok {
            let explicit = opts.p_txt_path.as_deref().filter(|t| !t.is_empty() && Path::new(t).is_file()).and_then(|t| std::fs::read_to_string(t).ok());
            let section = match explicit {
                Some(raw) => p_section_of(&raw).or_else(|| if has_blocks(&raw) { Some(raw.trim_start_matches('\u{feff}').to_string()) } else { None }),
                None => p_stored.filter(|p| has_blocks(p)),
            };
            if let Some(section) = section {
                let en_p = opts.en_p_path.clone().unwrap_or_default();
                if en_p.is_empty() || !Path::new(&en_p).is_file() {
                    result.p_error = Some("є тексти _P, але lang_english_text_p.xpps не знайдено (поруч з основним англійським файлом чи в теці гри) — _P пропущено".into());
                } else {
                    let work = out_path.parent().and_then(|b| b.parent()).map(|p| p.to_path_buf()).unwrap_or_default();
                    let handle = app.clone();
                    let emit = move |m: &str| {
                        let _ = handle.emit("build-progress", m.to_string());
                    };
                    match build_p_text(&section, &en_p, &game, opts.install, opts.confirm_overwrite, &work, &emit) {
                        Ok(r) => result.p_result = Some(Box::new(r)),
                        Err(e) if e.contains("потрібне підтвердження") => return Err(e),
                        Err(e) => result.p_error = Some(e),
                    }
                }
            }
        }
        Ok(result)
    })
    .await
}

// ------------------------------------------------------------------------------ quick build (no project)
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickOpts {
    pub en_path: String,
    pub ru_path: String,
    pub txt_path: String,
    pub game_dir: String,
    pub fonts: Vec<u32>,
    pub install: bool,
    pub confirm_overwrite: bool,
    /// the clean lang_english_text_p.xpps: when the TXT carries a `_p` section (after the marker line) it is built too
    pub en_p_path: Option<String>,
}

/// Translation TXT -> verified lang_english_text.xpps (-> game folder), no project database needed.
pub fn quick_build_inner(opts: &QuickOpts, emit: &dyn Fn(&str)) -> Res<BuildResult> {
    {
        let en = PathBuf::from(&opts.en_path);
        let txt = PathBuf::from(&opts.txt_path);
        if !en.exists() {
            return Err("не знайдено англійський lang_english_text.xpps".into());
        }
        if !txt.exists() {
            return Err("не знайдено файл перекладу TXT".into());
        }
        // lang_english_text_p.xpps has no fonts: text only
        let fonts: Vec<u32> = if has_fonts(&en) { opts.fonts.clone() } else { vec![] };
        let name = target_name(&opts.en_path);
        if !fonts.is_empty() && !Path::new(&opts.ru_path).exists() {
            return Err("для шрифтів потрібен російський lang_russian_text.xpps".into());
        }
        let mut en = en;
        let groups = core::load_groups(&en).map_err(|e| e.to_string())?;
        let raw = std::fs::read_to_string(&txt).map_err(|e| format!("{}: {}", txt.display(), e))?;
        let (mut translations, mut rep) = core::import_translation(&groups, raw.trim_start_matches('\u{feff}'));
        if !rep.errors.is_empty() {
            // the English file may be the game's own, already replaced by an install: the installer's backup is the original
            let backup = en.with_file_name(format!("{}.studio-backup", name));
            if backup.is_file() {
                if let Ok(g2) = core::load_groups(&backup) {
                    let (t2, r2) = core::import_translation(&g2, raw.trim_start_matches('\u{feff}'));
                    if r2.errors.is_empty() {
                        en = backup;
                        translations = t2;
                        rep = r2;
                    }
                }
            }
        }
        if !rep.errors.is_empty() {
            return Err(format!("файл перекладу містить помилки ({}):\n{}", rep.errors.len(), rep.errors.iter().take(8).cloned().collect::<Vec<_>>().join("\n")));
        }
        let out_dir = txt.parent().map(|p| p.join("build")).unwrap_or_else(|| PathBuf::from("build"));
        let out_path = out_dir.join(&name);
        let target = if opts.install {
            if opts.game_dir.is_empty() {
                return Err("не вказано теку гри (art/cache)".into());
            }
            Some(Path::new(&opts.game_dir).join(&name))
        } else {
            None
        };
        let mut backup = None;
        if let Some(t) = &target {
            if t.exists() && !opts.confirm_overwrite {
                return Err("файл у теці гри вже існує — потрібне підтвердження заміни".into());
            }
            if t.exists() {
                let b = t.with_file_name(format!("{}.studio-backup", name));
                if !b.exists() {
                    std::fs::copy(t, &b).map_err(|e| format!("не вдалося зберегти резервну копію: {}", e))?;
                    backup = Some(b.to_string_lossy().to_string());
                }
            }
        }
        let req = core::BuildRequest {
            en_xpps: en,
            ru_xpps: PathBuf::from(&opts.ru_path),
            translations,
            fonts,
            font_mode: "auto".into(),
            out_path: out_path.clone(),
            install_to: target.clone(),
            ..Default::default()
        };
        let report = core::build(&req, emit).map_err(|e| e.to_string())?;
        let installed = if report.ok { target.clone().map(|t| t.to_string_lossy().to_string()) } else { None };
        let extra = if report.ok && opts.install {
            let reference = core::load_groups(&req.en_xpps).map_err(|e| e.to_string())?;
            install_siblings(&out_path, Path::new(&opts.game_dir), &name, &reference)?
        } else {
            vec![]
        };
        Ok(BuildResult { report, out_path: out_path.to_string_lossy().into(), installed_to: installed, game_backup: backup, extra_installed: extra, p_result: None, p_error: None })
    }
}


/// Blocks of a TXT start with `### N — ...` at the beginning of a line (the header comment also contains the characters `### N`).
fn has_blocks(s: &str) -> bool {
    s.lines().any(|l| l.starts_with("### "))
}
fn count_blocks(s: &str) -> usize {
    s.lines().filter(|l| l.starts_with("### ")).count()
}

/// The `_p` text of a shared TXT: the part after the marker line, when it holds at least one block.
pub fn p_section_of(raw: &str) -> Option<String> {
    let raw = raw.trim_start_matches('\u{feff}');
    core::split_p_section(raw).1.filter(|p| has_blocks(p)).map(|p| p.to_string())
}

/// Build (and install) `lang_english_text_p.xpps` from a `_p` TXT text.  Same checks and the same copies in the patch folders as
/// the main file; the work files go to `work`.
pub fn build_p_text(section: &str, en_p: &str, game_dir: &str, install: bool, confirm: bool, work: &Path, emit: &dyn Fn(&str)) -> Res<BuildResult> {
    std::fs::create_dir_all(work).map_err(|e| format!("{}: {}", work.display(), e))?;
    let tmp = work.join("_p_section.txt");
    atomic_write(&tmp, section.as_bytes())?;
    quick_build_inner(
        &QuickOpts { en_path: en_p.to_string(), ru_path: String::new(), txt_path: tmp.to_string_lossy().to_string(), game_dir: game_dir.to_string(), fonts: vec![], install, confirm_overwrite: confirm, en_p_path: None },
        emit,
    )
}

/// Put the `_p` texts into the user's TXT (after the marker line), so the main TXT and the `_p` texts are ONE file.  A section that is
/// already there is replaced.  The first time the old file is kept as `<name>.before_p.bak`.
pub fn attach_p_to_txt(main_path: &Path, p_path: &Path) -> Res<usize> {
    let main_raw = std::fs::read_to_string(main_path).map_err(|e| format!("{}: {}", main_path.display(), e))?;
    let p_raw = std::fs::read_to_string(p_path).map_err(|e| format!("{}: {}", p_path.display(), e))?;
    let p_body = p_section_of(&p_raw)
        .or_else(|| Some(p_raw.trim_start_matches('\u{feff}').to_string()).filter(|p| has_blocks(p)))
        .ok_or("у файлі _P немає блоків «### N — …»")?;
    let main_part = core::split_p_section(main_raw.trim_start_matches('\u{feff}')).0.trim_end().to_string();
    let mut out = main_part;
    out.push_str("\n\n");
    out.push_str(core::P_MARK);
    out.push('\n');
    out.push_str(p_body.trim_start_matches('\n'));
    if !out.ends_with('\n') {
        out.push('\n');
    }
    let bak = main_path.with_file_name(format!("{}.before_p.bak", main_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
    if !bak.exists() {
        std::fs::copy(main_path, &bak).map_err(|e| format!("{}: {}", bak.display(), e))?;
    }
    atomic_write(main_path, out.as_bytes())?;
    Ok(count_blocks(&p_body))
}

#[tauri::command]
pub fn txt_attach_p(main_txt: String, p_txt: String) -> Res<usize> {
    attach_p_to_txt(Path::new(&main_txt), Path::new(&p_txt))
}

/// Main file first; then the `_p` section of the same TXT (the user keeps ONE text file).
pub fn quick_build_shared(opts: &QuickOpts, emit: &dyn Fn(&str)) -> Res<BuildResult> {
    let mut res = quick_build_inner(opts, emit)?;
    let is_p = target_name(&opts.en_path) != "lang_english_text.xpps";
    if res.report.ok && !is_p {
        let raw = std::fs::read_to_string(&opts.txt_path).unwrap_or_default();
        if let Some(section) = p_section_of(&raw) {
            let en_p = opts.en_p_path.clone().unwrap_or_default();
            if en_p.is_empty() || !Path::new(&en_p).is_file() {
                res.p_error = Some("у TXT є секція _P, але lang_english_text_p.xpps не знайдено (поруч з основним англійським файлом чи в теці гри) — _P пропущено".into());
            } else {
                let work = Path::new(&opts.txt_path).parent().map(|p| p.to_path_buf()).unwrap_or_default();
                match build_p_text(&section, &en_p, &opts.game_dir, opts.install, opts.confirm_overwrite, &work, emit) {
                    Ok(r) => res.p_result = Some(Box::new(r)),
                    Err(e) if e.contains("потрібне підтвердження") => return Err(e),
                    Err(e) => res.p_error = Some(e),
                }
            }
        }
    }
    Ok(res)
}

#[tauri::command]
pub async fn quick_build(app: AppHandle, opts: QuickOpts) -> Res<BuildResult> {
    blocking(move || {
        let handle = app.clone();
        let emit = move |m: &str| {
            let _ = handle.emit("build-progress", m.to_string());
        };
        quick_build_shared(&opts, &emit)
    })
    .await
}

// ------------------------------------------------------------------------------ fonts
fn font_source(st: &Shared, source: &str) -> Res<PathBuf> {
    with_db(st, |db| {
        if source == "build" {
            let name = target_name(&db.meta_get("en_path").unwrap_or_default());
            let p = db.path.parent().ok_or("немає теки проєкту")?.join("build").join(name);
            if !p.exists() {
                return Err("збірки ще немає — спершу зберіть файл на сторінці «Експорт»".into());
            }
            Ok(p)
        } else {
            let p = PathBuf::from(db.meta_get("en_path").ok_or("не вказано англійський XPPS")?);
            if !p.is_file() {
                return Err(format!("не знайдено англійський XPPS ({}). Проєкт → Файли проєкту… — вкажіть файл на цьому комп'ютері", p.display()));
            }
            Ok(p)
        }
    })
}

#[tauri::command]
pub async fn fonts_list(state: State<'_, Shared>, source: String) -> Res<Vec<core::FontInfo>> {
    let st = state.inner().clone();
    blocking(move || core::list_fonts(&font_source(&st, &source)?).map_err(|e| e.to_string())).await
}

#[tauri::command]
pub async fn font_glyphs(state: State<'_, Shared>, source: String, font_id: u32) -> Res<Vec<core::GlyphInfo>> {
    let st = state.inner().clone();
    blocking(move || core::font_glyphs(&font_source(&st, &source)?, font_id).map_err(|e| e.to_string())).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AtlasPng {
    pub width: u32,
    pub height: u32,
    pub data_url: String,
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

#[tauri::command]
pub async fn font_atlas(state: State<'_, Shared>, source: String, font_id: u32, mip: u32, channel: i32) -> Res<AtlasPng> {
    let st = state.inner().clone();
    blocking(move || {
        let img = core::font_atlas_rgba(&font_source(&st, &source)?, font_id, mip).map_err(|e| e.to_string())?;
        let png = core::atlas_to_png_bytes(&img, if (0..4).contains(&channel) { Some(channel as u8) } else { None });
        Ok(AtlasPng { width: img.width, height: img.height, data_url: format!("data:image/png;base64,{}", base64(&png)) })
    })
    .await
}

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FontEdits {
    #[serde(default)]
    pub glyph_edits: Vec<core::GlyphEdit>,
    #[serde(default)]
    pub extra_aliases: Vec<(u32, u32, u32)>,
}

#[tauri::command]
pub fn font_edits_get(state: State<'_, Shared>) -> Res<FontEdits> {
    with_db(&state, |db| Ok(db.meta_get("font_edits").and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default()))
}

#[tauri::command]
pub fn font_edits_set(state: State<'_, Shared>, edits: FontEdits) -> Res<()> {
    with_db(&state, |db| db.meta_set("font_edits", &serde_json::to_string(&edits).map_err(|e| e.to_string())?))
}

// ------------------------------------------------------------------------------ settings / misc
/// Portable mode: when a file `portable.txt` lies next to the executable, settings are kept in
/// `<exe folder>/data` instead of the user profile, so the whole program can live on a USB stick.
pub fn portable_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.to_path_buf();
    if dir.join("portable.txt").exists() {
        Some(dir.join("data"))
    } else {
        None
    }
}

fn settings_path(app: &AppHandle) -> Res<PathBuf> {
    let d = match portable_dir() {
        Some(d) => d,
        None => app.path().app_config_dir().map_err(|e| e.to_string())?,
    };
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(d.join("settings.json"))
}

#[tauri::command]
pub fn settings_load(app: AppHandle) -> Res<Option<String>> {
    let p = settings_path(&app)?;
    if !p.exists() {
        return Ok(None);
    }
    std::fs::read_to_string(p).map(Some).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn settings_save(app: AppHandle, json: String) -> Res<()> {
    serde_json::from_str::<serde_json::Value>(&json).map_err(|e| format!("некоректний JSON налаштувань: {}", e))?;
    atomic_write(&settings_path(&app)?, json.as_bytes())
}

#[tauri::command]
pub fn write_text_file(path: String, content: String) -> Res<()> {
    atomic_write(Path::new(&path), content.as_bytes())
}

#[tauri::command]
pub fn read_text_file(path: String) -> Res<String> {
    std::fs::read_to_string(&path).map_err(|e| format!("{}: {}", path, e))
}

#[tauri::command]
pub fn path_exists(path: String) -> bool {
    Path::new(&path).exists()
}

#[derive(Serialize, Default)]
pub struct PortableDefaults {
    pub en: Option<String>,
    pub ru: Option<String>,
    pub txt: Option<String>,
    pub dict: Option<String>,
    /// lang_english_text_p.xpps (photo mode, stencil art ...) and its starting TXT
    pub en_p: Option<String>,
    pub txt_p: Option<String>,
}

/// Files shipped next to the executable (portable package): `Оригінали/…xpps`, `Переклад/EN_all_texts.txt`.
#[tauri::command]
pub fn portable_defaults() -> PortableDefaults {
    let dir = match std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        Some(d) => d,
        None => return PortableDefaults::default(),
    };
    let pick = |rel: &[&str]| {
        let mut p = dir.clone();
        for r in rel {
            p = p.join(r);
        }
        if p.exists() { Some(p.to_string_lossy().to_string()) } else { None }
    };
    PortableDefaults {
        en: pick(&["Оригінали", "lang_english_text.xpps"]),
        ru: pick(&["Оригінали", "lang_russian_text.xpps"]),
        txt: pick(&["Переклад", "EN_all_texts.txt"]),
        dict: pick(&["Словник", "Second Son.zip"]),
        en_p: pick(&["Оригінали", "lang_english_text_p.xpps"]),
        txt_p: pick(&["Переклад", "EN_p_all_texts.txt"]),
    }
}

/// Any `lang_*.xpps` -> the editable TXT with every text group (untranslated: translation = original).  No project needed.
/// Works for `lang_english_text.xpps`, `lang_english_text_p.xpps`, and the files of First Light.
pub fn xpps_to_txt_string(en_path: &Path) -> Res<(String, usize)> {
    let groups = core::load_groups(en_path).map_err(|e| format!("{}: {}", en_path.display(), e))?;
    Ok((core::export_txt(&groups, &Default::default()), groups.len()))
}

#[tauri::command]
pub async fn xpps_to_txt(en_path: String, out_path: String) -> Res<usize> {
    blocking(move || {
        let (text, n) = xpps_to_txt_string(Path::new(&en_path))?;
        atomic_write(Path::new(&out_path), text.as_bytes())?;
        Ok(n)
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameDir {
    pub path: String,
    pub cusa: String,
    /// "First Light" / "Second Son" by the CUSA folder name, "" when unknown
    pub game: String,
    /// the file in this folder (or its `.studio-backup`, the untouched original) is the one the reference was made from
    pub matches: bool,
}

fn game_name(cusa: &str) -> &'static str {
    match cusa {
        "CUSA00575" | "CUSA00897" => "First Light",
        "CUSA00004" | "CUSA00027" | "CUSA00088" | "CUSA00103" | "CUSA00103_00" => "Second Son",
        _ => "",
    }
}

/// Folders `<...>/CUSAxxxxx/art/cache` that hold a `lang_english_text.xpps`, searched in the usual places of every
/// drive (and the given extra roots).  Bounded: a few levels deep, a few thousand folders.
pub fn find_game_dirs(roots: &[PathBuf]) -> Vec<PathBuf> {
    const HINTS: [&str; 6] = ["shadps4_first_light", "shadps4", "Games", "Game", "Infamous", "inFAMOUS"];
    let mut found: Vec<PathBuf> = vec![];
    let mut budget = 20000usize;
    fn walk(dir: &Path, depth: usize, budget: &mut usize, found: &mut Vec<PathBuf>) {
        if depth > 7 || *budget == 0 {
            return;
        }
        *budget -= 1;
        let name = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let parent = dir.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let grand = dir.parent().and_then(|p| p.parent()).and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if name.eq_ignore_ascii_case("cache") && parent.eq_ignore_ascii_case("art") && grand.to_ascii_uppercase().starts_with("CUSA") {
            if dir.join("lang_english_text.xpps").is_file() {
                found.push(dir.to_path_buf());
            }
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            if e.file_type().map(|t| t.is_dir() && !t.is_symlink()).unwrap_or(false) {
                walk(&e.path(), depth + 1, budget, found);
            }
        }
    }
    for root in roots {
        let Ok(rd) = std::fs::read_dir(root) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) && HINTS.iter().any(|h| n.eq_ignore_ascii_case(h)) {
                walk(&e.path(), 0, &mut budget, &mut found);
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

fn search_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = vec![];
    if cfg!(windows) {
        for l in b'C'..=b'Z' {
            let r = PathBuf::from(format!("{}:\\", l as char));
            if r.exists() {
                roots.push(r);
            }
        }
    }
    if let Some(h) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        roots.push(PathBuf::from(h));
    }
    roots
}

/// The untouched original in a game folder: the backup made by the installer, else the file itself.
fn original_in(dir: &Path, name: &str) -> PathBuf {
    let b = dir.join(format!("{}.studio-backup", name));
    if b.is_file() { b } else { dir.join(name) }
}


// ------------------------------------------------------------------------------ which game's `_p` a TXT belongs to
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PDetect {
    /// the clean lang_english_text_p.xpps this TXT fits
    pub en: Option<String>,
    /// the game folder (…/CUSAxxxxx/art/cache) it belongs to
    pub game: Option<String>,
    /// "First Light (CUSA00575)" / "Second Son (CUSA00004)"
    pub label: String,
    pub message: String,
}

const P_NAME: &str = "lang_english_text_p.xpps";

/// Clean originals of the `_p` file that lie in `dir` or in one of its sub-folders (the installer's backup first).
fn p_originals_in(dir: &Path) -> Vec<PathBuf> {
    let mut v = vec![];
    let mut dirs = vec![dir.to_path_buf()];
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut sub: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        sub.sort();
        dirs.extend(sub);
    }
    for d in dirs {
        let c = original_in(&d, P_NAME);
        if c.is_file() {
            v.push(c);
        }
    }
    v
}

/// The `_p` original that belongs to a game folder: its own, else the one in a patch folder next to it (`CUSA00004-patch`).
fn p_original_of_game(cache: &Path) -> Option<PathBuf> {
    let own = original_in(cache, P_NAME);
    if own.is_file() {
        return Some(own);
    }
    let cusa_dir = cache.parent()?.parent()?;
    let parent = cusa_dir.parent()?;
    let id: String = cusa_dir.file_name()?.to_string_lossy().chars().take(9).collect::<String>().to_ascii_uppercase();
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(parent).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    for d in dirs {
        if d != cusa_dir && d.file_name().map(|n| n.to_string_lossy().to_ascii_uppercase().starts_with(&id)).unwrap_or(false) {
            let c = original_in(&d.join("art").join("cache"), P_NAME);
            if c.is_file() {
                return Some(c);
            }
        }
    }
    None
}

fn cusa_of(cache: &Path) -> String {
    cache.parent().and_then(|p| p.parent()).and_then(|p| p.file_name()).map(|n| n.to_string_lossy().chars().take(9).collect::<String>().to_ascii_uppercase()).unwrap_or_default()
}

/// Which clean `_p` original (and game folder) does this TXT fit?  The TXT is tried against every candidate: the same number of
/// blocks as groups and an import without errors.  Second Son and First Light have different `_p` files, so a TXT belongs to one.
pub fn detect_p(txt_raw: &str, hint_dirs: &[PathBuf], game_dirs: &[PathBuf]) -> PDetect {
    let Some(section) = p_section_of(txt_raw).or_else(|| if has_blocks(txt_raw) { Some(txt_raw.trim_start_matches('\u{feff}').to_string()) } else { None }) else {
        return PDetect { message: "у файлі немає блоків «### N — …»".into(), ..Default::default() };
    };
    let mut cands: Vec<PathBuf> = vec![];
    for d in hint_dirs {
        cands.extend(p_originals_in(d));
    }
    for g in game_dirs {
        if let Some(c) = p_original_of_game(g) {
            cands.push(c);
        }
    }
    cands.dedup();
    let blocks = count_blocks(&section);
    let mut best: Option<(usize, PathBuf)> = None;
    for c in &cands {
        let Ok(groups) = core::load_groups(c) else { continue };
        if groups.len() != blocks {
            continue;
        }
        let (_tr, rep) = core::import_translation(&groups, &section);
        if !rep.errors.is_empty() {
            continue;
        }
        let score = rep.warnings.len();
        if best.as_ref().map(|(b, _)| score < *b).unwrap_or(true) {
            best = Some((score, c.clone()));
        }
    }
    let Some((_, en)) = best else {
        return PDetect { message: format!("жоден знайдений оригінал _P не підходить до цього TXT (перевірено {} файлів, у TXT {} блоків)", cands.len(), blocks), ..Default::default() };
    };
    // the game folder: the one whose `_p` has the same text groups
    let groups = core::load_groups(&en).ok();
    let mut game = None;
    if let Some(groups) = &groups {
        for g in game_dirs {
            if let Some(o) = p_original_of_game(g) {
                if core::load_groups(&o).map(|x| x.len() == groups.len() && x.iter().zip(groups.iter()).all(|(a, b)| a.keys == b.keys)).unwrap_or(false) {
                    game = Some(g.clone());
                    break;
                }
            }
        }
    }
    let label = match &game {
        Some(g) => {
            let id = cusa_of(g);
            format!("{} ({})", game_name(&id), id)
        }
        None => String::new(),
    };
    PDetect { en: Some(en.to_string_lossy().to_string()), game: game.map(|g| g.to_string_lossy().to_string()), label, message: String::new() }
}

#[tauri::command]
pub async fn p_detect(txt_path: String, hint_dirs: Vec<String>) -> Res<PDetect> {
    blocking(move || {
        let raw = std::fs::read_to_string(&txt_path).map_err(|e| format!("{}: {}", txt_path, e))?;
        let hints: Vec<PathBuf> = hint_dirs.iter().filter(|d| !d.is_empty()).map(PathBuf::from).collect();
        Ok(detect_p(&raw, &hints, &find_game_dirs(&search_roots())))
    })
    .await
}

/// Look for game folders and say which of them fit the open project (or the given English file).
#[tauri::command]
pub async fn game_detect(state: State<'_, Shared>, en_path: Option<String>) -> Res<Vec<GameDir>> {
    let st = state.inner().clone();
    blocking(move || {
        let reference: Option<Vec<core::SegmentGroup>> = match &en_path {
            Some(p) if !p.is_empty() && Path::new(p).is_file() => core::load_groups(Path::new(p)).ok(),
            _ => None,
        };
        // the game file this is for: lang_english_text.xpps, or e.g. lang_english_text_p.xpps
        let name = match &en_path {
            Some(p) if !p.is_empty() => target_name(p),
            _ => with_db(&st, |db| Ok(target_name(&db.meta_get("en_path").unwrap_or_default()))).unwrap_or_else(|_| "lang_english_text.xpps".to_string()),
        };
        let mut out = vec![];
        for dir in find_game_dirs(&search_roots()) {
            let cusa = dir.parent().and_then(|p| p.parent()).and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let file = original_in(&dir, &name);
            let matches = if let Some(r) = &reference {
                core::load_groups(&file).map(|g| g.len() == r.len() && g.iter().zip(r.iter()).all(|(a, b)| a.keys == b.keys)).unwrap_or(false)
            } else {
                with_db(&st, |db| Ok(verify_en_matches(db, &file).is_ok())).unwrap_or(false)
            };
            out.push(GameDir { path: dir.to_string_lossy().to_string(), game: game_name(&cusa.to_ascii_uppercase()).to_string(), cusa, matches });
        }
        Ok(out)
    })
    .await
}

#[tauri::command]
pub fn app_version() -> String {
    format!("{}{}", env!("CARGO_PKG_VERSION"), if portable_dir().is_some() { " (портативна)" } else { "" })
}

#[allow(unused_imports)]
use logic as _logic_alias;

// ------------------------------------------------------------------------------ other languages (reference)
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LangResult {
    pub code: String,
    pub out_path: String,
    pub matched: u32,
    pub missing: u32,
    pub error: Option<String>,
}

/// Language files (`lang_<language>_text.xpps`) lying in a game folder.
#[tauri::command]
pub fn langs_scan(dir: String) -> Res<Vec<core::LangFile>> {
    core::scan_languages(Path::new(&dir)).map_err(|e| e.to_string())
}

/// Folder where reference TXT files go by default: `Мови` next to the project.
#[tauri::command]
pub fn langs_default_out(state: State<'_, Shared>) -> Res<String> {
    with_db(&state, |db| Ok(db.path.parent().ok_or("немає теки проєкту")?.join("Мови").to_string_lossy().to_string()))
}

/// Parse the chosen language files (read-only) and write `ref_<language>.txt` with the project's numbering.
#[tauri::command]
pub async fn langs_export(state: State<'_, Shared>, dir: String, out_dir: String, codes: Vec<String>) -> Res<Vec<LangResult>> {
    let st = state.inner().clone();
    blocking(move || {
        let groups = with_db(&st, |db| groups_of(db))?;
        let files = core::scan_languages(Path::new(&dir)).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {}", out_dir, e))?;
        let mut res = vec![];
        for code in codes {
            let Some(f) = files.iter().find(|f| f.code == code) else {
                res.push(LangResult { code, out_path: String::new(), matched: 0, missing: 0, error: Some("файл не знайдено в теці".into()) });
                continue;
            };
            let one = (|| -> Res<LangResult> {
                let map = core::language_map(Path::new(&f.path)).map_err(|e| e.to_string())?;
                let r = core::reference_txt(&groups, &f.code, &map);
                let out = Path::new(&out_dir).join(format!("ref_{}.txt", f.code));
                std::fs::write(&out, r.text.as_bytes()).map_err(|e| format!("{}: {}", out.display(), e))?;
                Ok(LangResult { code: f.code.clone(), out_path: out.to_string_lossy().to_string(), matched: r.matched, missing: r.missing, error: None })
            })();
            res.push(one.unwrap_or_else(|e| LangResult { code: f.code.clone(), out_path: String::new(), matched: 0, missing: 0, error: Some(e) }));
        }
        Ok(res)
    })
    .await
}
