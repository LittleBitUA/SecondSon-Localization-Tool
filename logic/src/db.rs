//! SQLite project database (`.ssproj`).  Every write is a transaction; WAL mode protects against
//! crashes; the original source text is never modified.
use crate::textutil::{fold, norm, prefix_of};
use crate::types::*;
use rusqlite::{params, params_from_iter, types::Value, Connection, OptionalExtension, Row};
use std::path::{Path, PathBuf};

pub type Result<T> = std::result::Result<T, String>;

fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

pub const SCHEMA_VERSION: i32 = 1;

pub struct Db {
    pub conn: Connection,
    pub path: PathBuf,
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS segments(
  id INTEGER PRIMARY KEY,
  ord INTEGER NOT NULL,
  category TEXT NOT NULL,
  key TEXT NOT NULL,
  keys_json TEXT NOT NULL,
  prefix TEXT NOT NULL,
  repeat_count INTEGER NOT NULL DEFAULT 1,
  source_json TEXT NOT NULL,
  target_json TEXT NOT NULL,
  source_text TEXT NOT NULL,
  target_text TEXT NOT NULL,
  key_lc TEXT NOT NULL,
  source_lc TEXT NOT NULL,
  target_lc TEXT NOT NULL,
  source_len INTEGER NOT NULL,
  target_len INTEGER NOT NULL,
  status INTEGER NOT NULL DEFAULT 0,
  locked INTEGER NOT NULL DEFAULT 0,
  pinned INTEGER NOT NULL DEFAULT 0,
  comment TEXT NOT NULL DEFAULT '',
  context TEXT NOT NULL DEFAULT '{}',
  updated_at INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_seg_status ON segments(status);
CREATE INDEX IF NOT EXISTS idx_seg_status_locked ON segments(status, locked);
CREATE INDEX IF NOT EXISTS idx_seg_prefix ON segments(prefix);
CREATE INDEX IF NOT EXISTS idx_seg_ord ON segments(ord);
CREATE INDEX IF NOT EXISTS idx_seg_key ON segments(key);
CREATE INDEX IF NOT EXISTS idx_seg_srcnorm ON segments(source_lc);
CREATE TABLE IF NOT EXISTS history(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  segment_id INTEGER NOT NULL,
  batch INTEGER NOT NULL,
  ts INTEGER NOT NULL,
  old_target TEXT NOT NULL,
  new_target TEXT NOT NULL,
  old_status INTEGER NOT NULL,
  new_status INTEGER NOT NULL,
  note TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_hist_seg ON history(segment_id);
CREATE INDEX IF NOT EXISTS idx_hist_batch ON history(batch);
CREATE TABLE IF NOT EXISTS glossary(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  en TEXT NOT NULL, ua TEXT NOT NULL,
  category TEXT NOT NULL DEFAULT '', context TEXT NOT NULL DEFAULT '', comment TEXT NOT NULL DEFAULT '',
  approved INTEGER NOT NULL DEFAULT 0, source TEXT NOT NULL DEFAULT '', variants TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_gl_en ON glossary(en);
CREATE TABLE IF NOT EXISTS tm(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  src TEXT NOT NULL, tgt TEXT NOT NULL, norm_src TEXT NOT NULL, len INTEGER NOT NULL,
  ts INTEGER NOT NULL, segment_id INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_tm_norm ON tm(norm_src);
CREATE INDEX IF NOT EXISTS idx_tm_len ON tm(len);
CREATE TABLE IF NOT EXISTS qa_ignore(
  segment_id INTEGER NOT NULL, code TEXT NOT NULL, PRIMARY KEY(segment_id, code)
);
"#;

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn join_parts(p: &[String]) -> String {
    p.join("\n")
}

fn row_to_seg(r: &Row) -> rusqlite::Result<SegRow> {
    let keys_json: String = r.get("keys_json")?;
    let source_json: String = r.get("source_json")?;
    let target_json: String = r.get("target_json")?;
    Ok(SegRow {
        id: r.get("id")?,
        ord: r.get("ord")?,
        category: r.get("category")?,
        key: r.get("key")?,
        keys: serde_json::from_str(&keys_json).unwrap_or_default(),
        prefix: r.get("prefix")?,
        repeat: r.get("repeat_count")?,
        source: serde_json::from_str(&source_json).unwrap_or_default(),
        target: serde_json::from_str(&target_json).unwrap_or_default(),
        status: r.get("status")?,
        locked: r.get::<_, i64>("locked")? != 0,
        pinned: r.get::<_, i64>("pinned")? != 0,
        comment: r.get("comment")?,
        context: r.get("context")?,
        updated_at: r.get("updated_at")?,
    })
}

impl Db {
    /// Create a brand new project file.  Refuses to overwrite an existing file.
    pub fn create(path: &Path, meta: &[(String, String)], segs: &[NewSeg]) -> Result<Db> {
        if path.exists() {
            return Err(format!("файл проєкту вже існує: {}", path.display()));
        }
        let mut conn = Connection::open(path).map_err(e)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")
            .map_err(e)?;
        conn.execute_batch(SCHEMA).map_err(e)?;
        {
            let tx = conn.transaction().map_err(e)?;
            tx.execute("INSERT INTO meta(key,value) VALUES('schema_version',?1)", [SCHEMA_VERSION.to_string()])
                .map_err(e)?;
            tx.execute("INSERT INTO meta(key,value) VALUES('draft_migrated','1')", []).map_err(e)?;
            for (k, v) in meta {
                tx.execute("INSERT OR REPLACE INTO meta(key,value) VALUES(?1,?2)", params![k, v]).map_err(e)?;
            }
            {
                let mut st = tx
                    .prepare(
                        "INSERT INTO segments(id,ord,category,key,keys_json,prefix,repeat_count,source_json,target_json,\
                         source_text,target_text,key_lc,source_lc,target_lc,source_len,target_len,status,updated_at) \
                         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)",
                    )
                    .map_err(e)?;
                for (i, s) in segs.iter().enumerate() {
                    let key = s.keys.first().cloned().unwrap_or_default();
                    let st_text = join_parts(&s.source);
                    let tg_text = join_parts(&s.target);
                    let status = if s.target == s.source { status::UNTRANSLATED } else { status::TRANSLATED };
                    st.execute(params![
                        s.id,
                        i as i64,
                        s.category,
                        key,
                        serde_json::to_string(&s.keys).map_err(e)?,
                        prefix_of(&key),
                        s.keys.len() as i64,
                        serde_json::to_string(&s.source).map_err(e)?,
                        serde_json::to_string(&s.target).map_err(e)?,
                        st_text,
                        tg_text,
                        fold(&key),
                        fold(&st_text),
                        fold(&tg_text),
                        st_text.chars().count() as i64,
                        tg_text.chars().count() as i64,
                        status,
                        now()
                    ])
                    .map_err(e)?;
                }
            }
            tx.commit().map_err(e)?;
        }
        Ok(Db { conn, path: path.to_path_buf() })
    }

    pub fn open(path: &Path) -> Result<Db> {
        if !path.exists() {
            return Err(format!("файл проєкту не знайдено: {}", path.display()));
        }
        let conn = Connection::open(path).map_err(e)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")
            .map_err(e)?;
        let ok: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0)).map_err(e)?;
        if ok != "ok" {
            return Err(format!("база проєкту пошкоджена: {}", ok));
        }
        let ver: Option<String> = conn
            .query_row("SELECT value FROM meta WHERE key='schema_version'", [], |r| r.get(0))
            .optional()
            .map_err(|_| "це не файл проєкту SecondSon Studio".to_string())?;
        match ver.and_then(|v| v.parse::<i32>().ok()) {
            Some(v) if v <= SCHEMA_VERSION => {}
            Some(v) => return Err(format!("проєкт створено новішою версією програми (схема {})", v)),
            None => return Err("це не файл проєкту SecondSon Studio".into()),
        }
        conn.execute_batch(SCHEMA).map_err(e)?;
        let db = Db { conn, path: path.to_path_buf() };
        // One-time: older versions marked every first edit/import as "draft", so finished work was not
        // counted as translated.  Draft rows with a real translation become "translated".
        if db.meta_get("draft_migrated").is_none() {
            db.conn
                .execute("UPDATE segments SET status=?1 WHERE status=?2 AND locked=0", rusqlite::params![status::TRANSLATED, status::DRAFT])
                .map_err(e)?;
            db.meta_set("draft_migrated", "1")?;
        }
        Ok(db)
    }

    /// Replace the SOURCE text of some segments (used once per project when the engine started to show the
    /// run-time slot markers `{1}`, `{2}` in the source of ~51 UI strings).  A segment whose target still equals
    /// its old source (not translated) follows the new source; a real translation is kept as it is.
    pub fn migrate_sources(&mut self, items: &[(i64, Vec<String>)]) -> Result<usize> {
        let tx = self.conn.transaction().map_err(e)?;
        let mut n = 0;
        for (id, new_src) in items {
            let (sj, tj): (String, String) = tx
                .query_row("SELECT source_json,target_json FROM segments WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(e)?;
            let old_src: Vec<String> = serde_json::from_str(&sj).unwrap_or_default();
            let old_tgt: Vec<String> = serde_json::from_str(&tj).unwrap_or_default();
            if &old_src == new_src {
                continue;
            }
            let new_tgt = if old_tgt == old_src { new_src.clone() } else { old_tgt };
            let st_text = join_parts(new_src);
            let tg_text = join_parts(&new_tgt);
            tx.execute(
                "UPDATE segments SET source_json=?2,target_json=?3,source_text=?4,target_text=?5,source_lc=?6,target_lc=?7,\
                 source_len=?8,target_len=?9,updated_at=?10 WHERE id=?1",
                params![
                    id,
                    serde_json::to_string(new_src).map_err(e)?,
                    serde_json::to_string(&new_tgt).map_err(e)?,
                    st_text,
                    tg_text,
                    fold(&st_text),
                    fold(&tg_text),
                    st_text.chars().count() as i64,
                    tg_text.chars().count() as i64,
                    now()
                ],
            )
            .map_err(e)?;
            n += 1;
        }
        tx.commit().map_err(e)?;
        Ok(n)
    }

    pub fn meta_get(&self, key: &str) -> Option<String> {
        self.conn.query_row("SELECT value FROM meta WHERE key=?1", [key], |r| r.get(0)).ok()
    }

    pub fn meta_set(&self, key: &str, value: &str) -> Result<()> {
        self.conn
            .execute("INSERT OR REPLACE INTO meta(key,value) VALUES(?1,?2)", params![key, value])
            .map_err(e)?;
        Ok(())
    }

    // ------------------------------------------------------------------ queries
    fn where_clause(q: &SegQuery) -> (String, Vec<Value>) {
        let mut w: Vec<String> = Vec::new();
        let mut p: Vec<Value> = Vec::new();
        if !q.statuses.is_empty() {
            let ph = vec!["?"; q.statuses.len()].join(",");
            w.push(format!("status IN ({})", ph));
            for s in &q.statuses {
                p.push(Value::Integer(*s as i64));
            }
        }
        if let Some(c) = &q.category {
            if !c.is_empty() {
                w.push("category=?".into());
                p.push(Value::Text(c.clone()));
            }
        }
        if let Some(c) = &q.prefix {
            if !c.is_empty() {
                w.push("prefix=?".into());
                p.push(Value::Text(c.clone()));
            }
        }
        if q.only_pinned {
            w.push("pinned=1".into());
        }
        if q.only_locked {
            w.push("locked=1".into());
        }
        if q.only_commented {
            w.push("comment<>''".into());
        }
        if q.only_changed {
            w.push("status>0".into());
        }
        if let Some(ids) = &q.ids {
            if ids.is_empty() {
                w.push("0".into());
            } else {
                let ph = vec!["?"; ids.len()].join(",");
                w.push(format!("id IN ({})", ph));
                for i in ids {
                    p.push(Value::Integer(*i));
                }
            }
        }
        let sql = if w.is_empty() { String::new() } else { format!(" WHERE {}", w.join(" AND ")) };
        (sql, p)
    }

    /// Paged, filtered, sorted listing.
    pub fn query(&self, q: &SegQuery) -> Result<SegPage> {
        // The text filter needs the same pattern three times; build it explicitly.
        let mut q2 = q.clone();
        let text = q2.text.take();
        let (mut wsql, mut params_v) = Self::where_clause(&q2);
        if let Some(t) = text {
            let t = fold(t.trim());
            if !t.is_empty() {
                let esc = t.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
                let pat = format!("%{}%", esc);
                let cond = "(key_lc LIKE ? ESCAPE '\\' OR source_lc LIKE ? ESCAPE '\\' OR target_lc LIKE ? ESCAPE '\\')";
                wsql = if wsql.is_empty() { format!(" WHERE {}", cond) } else { format!("{} AND {}", wsql, cond) };
                for _ in 0..3 {
                    params_v.push(Value::Text(pat.clone()));
                }
            }
        }
        let total: i64 = if q.skip_total {
            -1
        } else {
            self.conn
                .query_row(&format!("SELECT COUNT(*) FROM segments{}", wsql), params_from_iter(params_v.iter()), |r| r.get(0))
                .map_err(e)?
        };
        let col = match q.sort.as_deref() {
            Some("id") => "id",
            Some("status") => "status",
            Some("key") => "key",
            Some("source") => "source_len",
            Some("target") => "target_len",
            Some("updated") => "updated_at",
            _ => "ord",
        };
        let dir = if q.desc { "DESC" } else { "ASC" };
        let sql = format!(
            "SELECT * FROM segments{} ORDER BY {} {}, ord ASC LIMIT ? OFFSET ?",
            wsql, col, dir
        );
        let mut pv = params_v.clone();
        pv.push(Value::Integer(q.limit.clamp(1, 5000)));
        pv.push(Value::Integer(q.offset.max(0)));
        let mut st = self.conn.prepare(&sql).map_err(e)?;
        let rows = st
            .query_map(params_from_iter(pv.iter()), row_to_seg)
            .map_err(e)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(e)?;
        Ok(SegPage { rows, total })
    }

    /// Row index (0-based) of segment `id` inside the result set of `q` (same sorting), or None when the
    /// segment is not part of it.  Used to scroll the table to a segment.
    pub fn position(&self, q: &SegQuery, id: i64) -> Result<Option<i64>> {
        let page = self.query(&SegQuery { ids: None, offset: 0, limit: 1, ..q.clone() })?;
        let _ = page;
        let mut q2 = q.clone();
        let text = q2.text.take();
        let (mut wsql, mut pv) = Self::where_clause(&q2);
        if let Some(t) = text {
            let t = fold(t.trim());
            if !t.is_empty() {
                let esc = t.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
                let pat = format!("%{}%", esc);
                let cond = "(key_lc LIKE ? ESCAPE '\\' OR source_lc LIKE ? ESCAPE '\\' OR target_lc LIKE ? ESCAPE '\\')";
                wsql = if wsql.is_empty() { format!(" WHERE {}", cond) } else { format!("{} AND {}", wsql, cond) };
                for _ in 0..3 {
                    pv.push(Value::Text(pat.clone()));
                }
            }
        }
        let col = match q.sort.as_deref() {
            Some("id") => "id",
            Some("status") => "status",
            Some("key") => "key",
            Some("source") => "source_len",
            Some("target") => "target_len",
            Some("updated") => "updated_at",
            _ => "ord",
        };
        // must be in the set
        let inset: i64 = self
            .conn
            .query_row(
                &format!("SELECT COUNT(*) FROM segments{} {} id=?", wsql, if wsql.is_empty() { "WHERE" } else { "AND" }),
                params_from_iter(pv.iter().cloned().chain(std::iter::once(Value::Integer(id)))),
                |r| r.get(0),
            )
            .map_err(e)?;
        if inset == 0 {
            return Ok(None);
        }
        let op = if q.desc { ">" } else { "<" };
        let sql = format!(
            "SELECT COUNT(*) FROM segments{} {} ({col}, ord) {op} (SELECT {col}, ord FROM segments WHERE id=?)",
            wsql,
            if wsql.is_empty() { "WHERE" } else { "AND" },
            col = col,
            op = op
        );
        let n: i64 = self
            .conn
            .query_row(&sql, params_from_iter(pv.iter().cloned().chain(std::iter::once(Value::Integer(id)))), |r| r.get(0))
            .map_err(e)?;
        Ok(Some(n))
    }

    pub fn get(&self, id: i64) -> Result<SegRow> {
        self.conn
            .query_row("SELECT * FROM segments WHERE id=?1", [id], row_to_seg)
            .map_err(|_| format!("сегмент {} не знайдено", id))
    }

    /// `n` rows before and after `id` in file order.
    pub fn neighbours(&self, id: i64, n: i64) -> Result<Vec<SegRow>> {
        let ord: i64 = self
            .conn
            .query_row("SELECT ord FROM segments WHERE id=?1", [id], |r| r.get(0))
            .map_err(|_| format!("сегмент {} не знайдено", id))?;
        let mut st = self
            .conn
            .prepare("SELECT * FROM segments WHERE ord BETWEEN ?1 AND ?2 ORDER BY ord")
            .map_err(e)?;
        let rows = st
            .query_map([ord - n, ord + n], row_to_seg)
            .map_err(e)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(e)?;
        Ok(rows)
    }

    pub fn all(&self) -> Result<Vec<SegRow>> {
        let mut st = self.conn.prepare("SELECT * FROM segments ORDER BY ord").map_err(e)?;
        let rows = st.query_map([], row_to_seg).map_err(e)?.collect::<rusqlite::Result<Vec<_>>>().map_err(e)?;
        Ok(rows)
    }

    pub fn prefixes(&self) -> Result<Vec<(String, i64, i64)>> {
        let mut st = self
            .conn
            .prepare("SELECT prefix, COUNT(*), SUM(CASE WHEN status>=2 THEN 1 ELSE 0 END) FROM segments GROUP BY prefix ORDER BY MIN(ord)")
            .map_err(e)?;
        let rows = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, Option<i64>>(2)?.unwrap_or(0))))
            .map_err(e)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(e)?;
        Ok(rows)
    }

    pub fn next_batch(&self) -> i64 {
        self.conn
            .query_row("SELECT COALESCE(MAX(batch),0)+1 FROM history", [], |r| r.get(0))
            .unwrap_or(1)
    }

    // ------------------------------------------------------------------ edits
    /// Save changes of one segment in a transaction, writing a history row for target/status changes.
    pub fn save(&mut self, id: i64, req: &SaveReq) -> Result<SegRow> {
        let batch = req.batch.unwrap_or_else(|| self.next_batch());
        let old = self.get(id)?;
        let tx = self.conn.transaction().map_err(e)?;
        let mut new_target = old.target.clone();
        let mut new_status = old.status;
        if let Some(t) = &req.target {
            if old.locked && *t != old.target {
                return Err("сегмент заблокований".into());
            }
            if t.len() != old.source.len() && old.category == "Subtitle" {
                return Err(format!("кількість частин має лишитися {}", old.source.len()));
            }
            new_target = t.clone();
            if *t != old.target {
                new_status = if *t == old.source {
                    status::UNTRANSLATED
                } else {
                    match old.status {
                        // a typed or imported translation is "translated"; "draft" stays a status the user picks
                        status::UNTRANSLATED => status::TRANSLATED,
                        status::EDITED | status::CONFIRMED => status::TRANSLATED,
                        s => s,
                    }
                };
            }
        }
        if let Some(s) = req.status {
            new_status = s;
        }
        let tg_text = join_parts(&new_target);
        tx.execute(
            "UPDATE segments SET target_json=?1,target_text=?2,target_lc=?3,target_len=?4,status=?5,updated_at=?6 WHERE id=?7",
            params![
                serde_json::to_string(&new_target).map_err(e)?,
                tg_text,
                fold(&tg_text),
                tg_text.chars().count() as i64,
                new_status,
                now(),
                id
            ],
        )
        .map_err(e)?;
        if let Some(c) = &req.comment {
            tx.execute("UPDATE segments SET comment=?1 WHERE id=?2", params![c, id]).map_err(e)?;
        }
        if let Some(l) = req.locked {
            tx.execute("UPDATE segments SET locked=?1 WHERE id=?2", params![l as i64, id]).map_err(e)?;
        }
        if let Some(p) = req.pinned {
            tx.execute("UPDATE segments SET pinned=?1 WHERE id=?2", params![p as i64, id]).map_err(e)?;
        }
        if let Some(c) = &req.context {
            tx.execute("UPDATE segments SET context=?1 WHERE id=?2", params![c, id]).map_err(e)?;
        }
        if new_target != old.target || new_status != old.status {
            tx.execute(
                "INSERT INTO history(segment_id,batch,ts,old_target,new_target,old_status,new_status,note) VALUES(?1,?2,?3,?4,?5,?6,?7,'')",
                params![
                    id,
                    batch,
                    now(),
                    serde_json::to_string(&old.target).map_err(e)?,
                    serde_json::to_string(&new_target).map_err(e)?,
                    old.status,
                    new_status
                ],
            )
            .map_err(e)?;
        }
        tx.commit().map_err(e)?;
        // confirmed pairs feed the translation memory
        if new_status == status::CONFIRMED && new_target != old.source {
            let _ = crate::tm::add(&self.conn, &old.source.join("\n"), &new_target.join("\n"), id);
        }
        self.get(id)
    }

    /// Apply one change to many segments in one batch (undoable with [`Db::undo_batch`]).
    pub fn bulk(&mut self, ids: &[i64], req: &SaveReq) -> Result<i64> {
        let batch = self.next_batch();
        for id in ids {
            let mut r = req.clone();
            r.batch = Some(batch);
            self.save(*id, &r)?;
        }
        Ok(batch)
    }

    pub fn copy_source_to_target(&mut self, ids: &[i64]) -> Result<i64> {
        let batch = self.next_batch();
        for id in ids {
            let s = self.get(*id)?;
            if s.locked {
                continue;
            }
            self.save(*id, &SaveReq { target: Some(s.source.clone()), status: Some(status::UNTRANSLATED), batch: Some(batch), ..Default::default() })?;
        }
        Ok(batch)
    }

    pub fn history(&self, segment_id: Option<i64>, limit: i64) -> Result<Vec<HistoryRow>> {
        let (sql, p): (String, Vec<Value>) = match segment_id {
            Some(id) => (
                "SELECT h.*, s.key FROM history h JOIN segments s ON s.id=h.segment_id WHERE h.segment_id=? ORDER BY h.id DESC LIMIT ?".into(),
                vec![Value::Integer(id), Value::Integer(limit)],
            ),
            None => (
                "SELECT h.*, s.key FROM history h JOIN segments s ON s.id=h.segment_id ORDER BY h.id DESC LIMIT ?".into(),
                vec![Value::Integer(limit)],
            ),
        };
        let mut st = self.conn.prepare(&sql).map_err(e)?;
        let rows = st
            .query_map(params_from_iter(p.iter()), |r| {
                let o: String = r.get("old_target")?;
                let n: String = r.get("new_target")?;
                Ok(HistoryRow {
                    id: r.get("id")?,
                    segment_id: r.get("segment_id")?,
                    key: r.get("key")?,
                    batch: r.get("batch")?,
                    ts: r.get("ts")?,
                    old_target: serde_json::from_str(&o).unwrap_or_default(),
                    new_target: serde_json::from_str(&n).unwrap_or_default(),
                    old_status: r.get("old_status")?,
                    new_status: r.get("new_status")?,
                    note: r.get("note")?,
                })
            })
            .map_err(e)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(e)?;
        Ok(rows)
    }

    /// Revert every change of a batch (newest first).  The reversal is itself recorded in history.
    pub fn undo_batch(&mut self, batch: i64) -> Result<usize> {
        let mut st = self
            .conn
            .prepare("SELECT segment_id, old_target, old_status FROM history WHERE batch=?1 ORDER BY id DESC")
            .map_err(e)?;
        let items: Vec<(i64, String, i32)> = st
            .query_map([batch], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(e)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(e)?;
        drop(st);
        let new_batch = self.next_batch();
        for (id, old_target, old_status) in &items {
            let t: Vec<String> = serde_json::from_str(old_target).map_err(e)?;
            self.save(*id, &SaveReq { target: Some(t), status: Some(*old_status), batch: Some(new_batch), ..Default::default() })?;
        }
        Ok(items.len())
    }

    // ------------------------------------------------------------------ misc
    pub fn qa_ignore_list(&self) -> Result<Vec<(i64, String)>> {
        let mut st = self.conn.prepare("SELECT segment_id, code FROM qa_ignore").map_err(e)?;
        let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<rusqlite::Result<Vec<_>>>().map_err(e)?;
        Ok(v)
    }

    pub fn qa_ignore(&self, id: i64, code: &str, on: bool) -> Result<()> {
        if on {
            self.conn.execute("INSERT OR IGNORE INTO qa_ignore(segment_id,code) VALUES(?1,?2)", params![id, code]).map_err(e)?;
        } else {
            self.conn.execute("DELETE FROM qa_ignore WHERE segment_id=?1 AND code=?2", params![id, code]).map_err(e)?;
        }
        Ok(())
    }

    /// Consistent copy of the database (SQLite online backup via VACUUM INTO).
    pub fn backup_to(&self, dest: &Path) -> Result<()> {
        if dest.exists() {
            std::fs::remove_file(dest).map_err(e)?;
        }
        self.conn.execute("VACUUM INTO ?1", [dest.to_string_lossy().to_string()]).map_err(e)?;
        Ok(())
    }

    pub fn tm_norm(s: &str) -> String {
        norm(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn sample() -> Vec<NewSeg> {
        vec![
            NewSeg { id: 1, category: "UI".into(), keys: vec!["u_pause_confirm".into()], source: vec!["Confirm".into()], target: vec!["Confirm".into()] },
            NewSeg {
                id: 2,
                category: "Subtitle".into(),
                keys: vec!["m_at_hammer_a10".into(), "m_at_hammer_b10".into()],
                source: vec!["Hello there.".into(), "Be careful!".into()],
                target: vec!["Привіт.".into(), "Обережно!".into()],
            },
            NewSeg { id: 3, category: "UI".into(), keys: vec!["u_title_game_paused".into()], source: vec!["PAUSED".into()], target: vec!["PAUSED".into()] },
        ]
    }

    #[test]
    fn old_draft_rows_become_translated_once() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("old.ssproj");
        {
            let db = Db::create(&p, &[], &sample()).unwrap();
            db.conn.execute("UPDATE segments SET status=?1 WHERE id=1", [status::DRAFT]).unwrap();
            db.conn.execute("DELETE FROM meta WHERE key='draft_migrated'", []).unwrap(); // a project written by an older version
        }
        let mut db = Db::open(&p).unwrap();
        assert_eq!(db.get(1).unwrap().status, status::TRANSLATED);
        // a draft the user sets deliberately afterwards survives re-opening
        db.save(1, &SaveReq { status: Some(status::DRAFT), ..Default::default() }).unwrap();
        drop(db);
        assert_eq!(Db::open(&p).unwrap().get(1).unwrap().status, status::DRAFT);
    }

    #[test]
    fn create_query_save_undo() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("t.ssproj");
        let mut db = Db::create(&p, &[("name".into(), "t".into())], &sample()).unwrap();
        assert!(Db::create(&p, &[], &[]).is_err(), "must not overwrite");
        let page = db.query(&SegQuery { limit: 10, ..Default::default() }).unwrap();
        assert_eq!(page.total, 3);
        assert_eq!(page.rows[0].status, status::UNTRANSLATED);
        assert_eq!(page.rows[1].status, status::TRANSLATED);
        assert_eq!(page.rows[1].repeat, 2);
        // Cyrillic, case-insensitive search
        let r = db.query(&SegQuery { text: Some("ПРИВІТ".into()), limit: 10, ..Default::default() }).unwrap();
        assert_eq!(r.total, 1);
        // save -> translated (counted in progress), history, undo
        let b = db.next_batch();
        let s = db.save(1, &SaveReq { target: Some(vec!["Підтвердити".into()]), batch: Some(b), ..Default::default() }).unwrap();
        assert_eq!(s.status, status::TRANSLATED);
        assert_eq!(db.history(Some(1), 10).unwrap().len(), 1);
        db.undo_batch(b).unwrap();
        let s = db.get(1).unwrap();
        assert_eq!(s.target, vec!["Confirm"]);
        assert_eq!(s.status, status::UNTRANSLATED);
        // subtitle part count is protected
        assert!(db.save(2, &SaveReq { target: Some(vec!["x".into()]), ..Default::default() }).is_err());
        // locked segments cannot change
        db.save(3, &SaveReq { locked: Some(true), ..Default::default() }).unwrap();
        assert!(db.save(3, &SaveReq { target: Some(vec!["ПАУЗА".into()]), ..Default::default() }).is_err());
        // reopen keeps everything
        drop(db);
        let db = Db::open(&p).unwrap();
        assert_eq!(db.get(2).unwrap().target[0], "Привіт.");
    }

    #[test]
    fn position_follows_sorting_and_filters() {
        let d = tempfile::tempdir().unwrap();
        let db = Db::create(&d.path().join("t.ssproj"), &[], &sample()).unwrap();
        let q = SegQuery { limit: 10, ..Default::default() };
        assert_eq!(db.position(&q, 3).unwrap(), Some(2));
        let q = SegQuery { limit: 10, statuses: vec![status::UNTRANSLATED], ..Default::default() };
        assert_eq!(db.position(&q, 3).unwrap(), Some(1));
        assert_eq!(db.position(&q, 2).unwrap(), None);
        let q = SegQuery { limit: 10, desc: true, ..Default::default() };
        assert_eq!(db.position(&q, 3).unwrap(), Some(0));
        let q = SegQuery { limit: 10, text: Some("ПРИВІТ".into()), ..Default::default() };
        assert_eq!(db.position(&q, 2).unwrap(), Some(0));
    }

    #[test]
    fn confirm_feeds_tm_and_backup() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Db::create(&dir.path().join("t.ssproj"), &[], &sample()).unwrap();
        db.save(3, &SaveReq { target: Some(vec!["ПАУЗА".into()]), status: Some(status::CONFIRMED), ..Default::default() }).unwrap();
        let m = crate::tm::lookup(&db.conn, "PAUSED", 70).unwrap();
        assert_eq!(m[0].tgt, "ПАУЗА");
        assert_eq!(m[0].score, 100);
        let b = dir.path().join("backup.ssproj");
        db.backup_to(&b).unwrap();
        assert_eq!(Db::open(&b).unwrap().get(3).unwrap().target[0], "ПАУЗА");
    }

    #[test]
    fn rejects_foreign_files() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.ssproj");
        std::fs::write(&p, b"not a database at all").unwrap();
        assert!(Db::open(&p).is_err());
    }
}

#[cfg(test)]
pub use tests::sample as test_sample;
