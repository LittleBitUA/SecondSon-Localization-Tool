//! High level build: translations + Ukrainian fonts -> patched English-slot XPPS, with QA.
//! Port of `secondson/pipeline.py` (`build`).

use crate::atlas::Img4;
use crate::error::{CoreError, Result};
use crate::fonts::{Font, FontSet, Glyph};
use crate::text::{self, TextTable};
use crate::txtio::{self, ImportReport};
use crate::uabuild::{self, FontPlan};
use crate::verify;
use crate::xpps::{rd_u16, rd_u64, sha256_hex, Xpps};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Metric edit of one glyph record (fields left `None` stay unchanged).  Pixels are never touched.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlyphEdit {
    pub font: u32,
    pub cp: u32,
    #[serde(default)]
    pub x: Option<u32>,
    #[serde(default)]
    pub y: Option<u32>,
    #[serde(default)]
    pub w: Option<u32>,
    #[serde(default)]
    pub h: Option<u32>,
    #[serde(default)]
    pub xoff: Option<i32>,
    #[serde(default)]
    pub yoff: Option<u32>,
    #[serde(default)]
    pub adv: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct BuildRequest {
    pub en_xpps: PathBuf,
    pub ru_xpps: PathBuf,
    /// group number -> new parts; missing or equal-to-original = untouched
    pub translations: BTreeMap<u32, Vec<String>>,
    /// e.g. `[0,1,6,3,4,5]`; empty = no font work
    pub fonts: Vec<u32>,
    /// "auto" | "holes" | "expand"
    pub font_mode: String,
    /// final xpps; written atomically and ONLY if every QA check passed
    pub out_path: PathBuf,
    /// optional: after success, atomically copy to this file path too
    pub install_to: Option<PathBuf>,
    /// metric edits applied after the Ukrainian fonts were built (GUI "Fonts" page)
    pub glyph_edits: Vec<GlyphEdit>,
    /// alias glyphs: (font id, new code point, source code point); the new record points at the pixels
    /// of the source glyph (kerning pointer 0)
    pub extra_aliases: Vec<(u32, u32, u32)>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct BuildReport {
    pub ok: bool,
    pub sha256_output: String,
    pub size_output: u64,
    pub steps: Vec<String>,
    pub checks: Vec<String>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

// ---- checks -------------------------------------------------------------------------------------

/// Pre-existing atlas content must be unchanged at every mip level (visual orientation).
pub fn texel_check(
    orig_x: &Xpps,
    orig_fs: &FontSet,
    new_x: &Xpps,
    new_fs: &FontSet,
    fid: u32,
    plan: &FontPlan,
) -> Result<Vec<String>> {
    let fo = orig_fs.font_by_id(fid)?;
    let fnw = new_fs.font_by_id(fid)?;
    let to = orig_fs.texture_for(fo)?;
    let tn = new_fs.texture_for(fnw)?;
    let lo = to.levels_rgba(orig_x)?;
    let ln = tn.levels_rgba(new_x)?;
    let vo = uabuild::visual(&lo, to.width(), to.height());
    let vn = uabuild::visual(&ln, tn.width(), tn.height());
    let mut errs = Vec::new();
    for k in 0..vo.len() {
        let (a, b): (&Img4, &Img4) = (&vo[k], &vn[k]);
        if a.w != b.w {
            errs.push(format!("mip {} width differs", k));
            continue;
        }
        if b.h < a.h {
            errs.push(format!("mip {} shrank", k));
            continue;
        }
        let mut d = vec![false; a.h * a.w * 4];
        let mut cnt = 0usize;
        for i in 0..a.h * a.w * 4 {
            if a.d[i] != b.d[i] {
                d[i] = true;
                cnt += 1;
            }
        }
        if cnt > 0 {
            match plan.mode.as_deref() {
                Some("expand") => errs.push(format!("mip {}: {} texels of the old region changed", k, cnt)),
                Some(_) => {
                    let mut allowed = vec![false; a.h * a.w * 4];
                    for (_cp, p) in &plan.placement {
                        if k <= 4 {
                            let (y0, y1) = (p.by >> k, (p.by + p.bh) >> k);
                            let (x0, x1) = (p.bx >> k, (p.bx + p.bw) >> k);
                            for y in y0..std::cmp::min(y1, a.h) {
                                for x in x0..std::cmp::min(x1, a.w) {
                                    allowed[(y * a.w + x) * 4 + p.c] = true;
                                }
                            }
                        }
                    }
                    let bad = (0..d.len()).filter(|&i| d[i] && !allowed[i]).count();
                    if bad > 0 {
                        errs.push(format!("mip {}: {} texels changed outside planned blocks", k, bad));
                    }
                }
                None => errs.push(format!("mip {}: {} texels changed although no glyphs were planned", k, cnt)),
            }
        }
    }
    Ok(errs)
}

/// New glyph rectangles must keep `need` px of empty space to every other rectangle of the same
/// channel.
pub fn min_gap_problems(font: &Font, old_cps: &HashSet<u16>, need: i64) -> Vec<(u16, u16)> {
    let allg: Vec<&Glyph> = font.glyphs.iter().filter(|g| g.channel() >= 0 && g.w != 0 && g.h != 0).collect();
    let mut bad = Vec::new();
    let mut seen: HashSet<(u16, u16, u16, u16, i32)> = HashSet::new();
    for a in &allg {
        if old_cps.contains(&a.cp) {
            continue;
        }
        let key = (a.x, a.y, a.w, a.h, a.channel());
        if !seen.insert(key) {
            continue;
        }
        for b in &allg {
            if b.channel() != a.channel() || (b.x, b.y, b.w, b.h) == (a.x, a.y, a.w, a.h) {
                continue;
            }
            let (ax, ay, aw, ah) = (a.x as i64, a.y as i64, a.w as i64, a.h as i64);
            let (bx, by, bw, bh) = (b.x as i64, b.y as i64, b.w as i64, b.h as i64);
            let dx = std::cmp::max(std::cmp::max(bx - (ax + aw), ax - (bx + bw)), 0);
            let dy = std::cmp::max(std::cmp::max(by - (ay + ah), ay - (by + bh)), 0);
            if std::cmp::max(dx, dy) < need {
                bad.push((a.cp, b.cp));
                break;
            }
        }
    }
    bad
}

pub fn check_kerning(x: &Xpps, font: &Font) -> Vec<u16> {
    let mut bad = Vec::new();
    for g in &font.glyphs {
        if g.kern != 0 {
            let k = g.kern as usize;
            if k + 16 > x.data.len() {
                bad.push(g.cp);
                continue;
            }
            let ptr = rd_u64(&x.data, k);
            let cnt = rd_u64(&x.data, k + 8);
            if !(0 < cnt && cnt < 4096 && ptr + 4 * cnt <= x.data.len() as u64) {
                bad.push(g.cp);
            } else {
                let cps: Vec<u16> = (0..cnt as usize).map(|i| rd_u16(&x.data, ptr as usize + 4 * i)).collect();
                if cps.windows(2).any(|w| w[0] > w[1]) {
                    bad.push(g.cp);
                }
            }
        }
    }
    bad
}

// ---- atomic file writing ------------------------------------------------------------------------

fn temp_name(path: &Path) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "out".into());
    let dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    dir.join(format!(".{}.{}.{}.tmp", name, std::process::id(), nanos))
}

fn stage(path: &Path, bytes: &[u8]) -> Result<PathBuf> {
    use std::io::Write;
    if path.is_dir() {
        return Err(CoreError::Other(format!("{} is a directory", path.display())));
    }
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir).map_err(|e| CoreError::io(dir, e))?;
        }
    }
    let tmp = temp_name(path);
    let res = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(CoreError::io(&tmp, e));
    }
    Ok(tmp)
}

/// Write `bytes` to `path` through a temp file in the same directory + rename.  On failure no
/// partial file (and no temp file) is left behind.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    atomic_write_all(&[path], bytes)
}

/// Stage all targets first, then rename; nothing is replaced unless every temp file was written.
pub fn atomic_write_all(targets: &[&Path], bytes: &[u8]) -> Result<()> {
    let mut staged: Vec<(PathBuf, &Path)> = Vec::new();
    for t in targets {
        match stage(t, bytes) {
            Ok(tmp) => staged.push((tmp, t)),
            Err(e) => {
                for (tmp, _) in &staged {
                    let _ = std::fs::remove_file(tmp);
                }
                return Err(e);
            }
        }
    }
    let mut first_err: Option<CoreError> = None;
    for (tmp, t) in &staged {
        if first_err.is_some() {
            let _ = std::fs::remove_file(tmp);
            continue;
        }
        if let Err(e) = std::fs::rename(tmp, t) {
            let _ = std::fs::remove_file(tmp);
            first_err = Some(CoreError::io(t, e));
        }
    }
    match first_err {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

// ---- build --------------------------------------------------------------------------------------

fn fail(mut rep: BuildReport, msg: String) -> BuildReport {
    rep.errors.push(msg);
    rep.ok = false;
    rep
}

fn py_bool(b: bool) -> &'static str {
    if b {
        "True"
    } else {
        "False"
    }
}

/// Build the patched file; if every check passes the result is written atomically to
/// `req.out_path` (and `req.install_to`).  Problems found while validating the request or while
/// building are reported in `BuildReport::errors` with `ok = false` (nothing is written); `Err`
/// is reserved for I/O errors and unreadable inputs.
pub fn build(req: &BuildRequest, progress: &dyn Fn(&str)) -> Result<BuildReport> {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build_inner(req, progress)));
    match r {
        Ok(v) => v,
        Err(p) => {
            let msg = if let Some(s) = p.downcast_ref::<&str>() {
                s.to_string()
            } else if let Some(s) = p.downcast_ref::<String>() {
                s.clone()
            } else {
                "unknown panic".to_string()
            };
            Err(CoreError::Other(format!("internal error: {}", msg)))
        }
    }
}

fn build_inner(req: &BuildRequest, progress: &dyn Fn(&str)) -> Result<BuildReport> {
    let mut rep = BuildReport::default();
    macro_rules! step {
        ($($a:tt)*) => {{
            let s = format!($($a)*);
            progress(&s);
            rep.steps.push(s);
        }};
    }
    // ---- request validation -----------------------------------------------------------------
    if !matches!(req.font_mode.as_str(), "auto" | "holes" | "expand") {
        return Ok(fail(rep, format!("unknown font mode '{}' (auto | holes | expand)", req.font_mode)));
    }
    {
        let mut seen = HashSet::new();
        for f in &req.fonts {
            if !seen.insert(*f) {
                return Ok(fail(rep, format!("font id {} listed twice", f)));
            }
        }
    }
    let en_raw = std::fs::read(&req.en_xpps).map_err(|e| CoreError::io(&req.en_xpps, e))?;
    let orig = Xpps::parse(&en_raw)?;
    let mut x = Xpps::parse(&en_raw)?;
    {
        let fs = FontSet::new(&orig)?;
        for &f in &req.fonts {
            if fs.font_by_id(f).is_err() {
                return Ok(fail(rep, format!("invalid font id {}: not present in the English file", f)));
            }
        }
    }
    let mut allowed: Vec<(usize, usize)> = Vec::new();

    // ---------------- text ----------------------------------------------------------------------
    let t0 = TextTable::new(&orig)?;
    let t = TextTable::new(&x)?;
    if !t.verify_identity().is_empty() {
        return Ok(fail(rep, "text table does not rebuild to itself".to_string()));
    }
    let groups = txtio::groups(&t)?;
    let mut changed_entries: BTreeMap<(char, u32), Vec<String>> = BTreeMap::new();
    // run-time variable slots (docs/FORMAT.md section 6): new byte offsets for the entries that have them
    let mut changed_slots: BTreeMap<(char, u32), Vec<u64>> = BTreeMap::new();
    {
        let mut ir = ImportReport::default();
        let known: HashSet<u32> = groups.iter().map(|g| g.n).collect();
        for n in req.translations.keys() {
            if !known.contains(n) {
                ir.errors.push(format!("entry {} does not exist", n));
            }
        }
        for (n, parts) in &req.translations {
            if parts.iter().any(|p| p.contains('\0')) {
                ir.errors.push(format!("entry {}: translation contains a NUL character", n));
            }
        }
        let res = txtio::apply(&groups, &req.translations, &mut ir, None);
        if !ir.errors.is_empty() {
            rep.errors.extend(ir.errors.iter().map(|e| format!("TXT: {}", e)));
            rep.ok = false;
            return Ok(rep);
        }
        let mut slot_errors: Vec<String> = Vec::new();
        for g in &groups {
            if let Some(new) = res.get(&g.n) {
                let k = if g.original.len() == 1 { text::marker_count(&g.original[0]) } else { 0 };
                if k > 0 {
                    // the translation shows {1}.. markers: strip them, their positions become the byte offsets
                    let (plain, offs) = match text::parse_slot_text(&new[0], k) {
                        Ok(v) => v,
                        Err(m) => {
                            slot_errors.push(format!("entry {} ({}): run-time slots: {}", g.n, g.keys[0], m));
                            continue;
                        }
                    };
                    for (i, e) in g.entries.iter().enumerate() {
                        let cnt = g.member_slots.get(i).copied().unwrap_or(0);
                        if cnt == 0 || cnt > offs.len() {
                            slot_errors.push(format!("entry {} ({}): group members have incompatible slots", g.n, g.keys[0]));
                            break;
                        }
                        changed_entries.insert((e.table, e.index), vec![plain.clone()]);
                        changed_slots.insert((e.table, e.index), offs[..cnt].to_vec());
                    }
                } else {
                    for e in &g.entries {
                        changed_entries.insert((e.table, e.index), new.clone());
                    }
                }
            }
        }
        if !slot_errors.is_empty() {
            rep.errors.extend(slot_errors.iter().map(|e| format!("TXT: {}", e)));
            rep.ok = false;
            return Ok(rep);
        }
    }
    if !req.translations.is_empty() {
        let deltas = match text::apply_edits(&mut x, &t, &changed_entries) {
            Ok(d) => d,
            Err(e) => return Ok(fail(rep, format!("text: {}", e))),
        };
        let n_slots = match text::apply_slots(&mut x, &changed_slots) {
            Ok(n) => n,
            Err(e) => return Ok(fail(rep, format!("text slots: {}", e))),
        };
        let by_ref = t0.by_ref();
        for key in changed_entries.keys() {
            let e = &t0.entries[by_ref[key]];
            allowed.push((e.start, e.end));
        }
        for key in changed_slots.keys() {
            if let Some(sl) = &t0.entries[by_ref[key]].slots {
                for s in sl {
                    allowed.push((s.pos, s.pos + 8));
                }
            }
        }
        let total: i64 = deltas.values().sum();
        step!("text: {} entries rewritten, byte delta {:+}", changed_entries.len(), total);
        if n_slots > 0 {
            step!("text: run-time slot offsets rewritten for {} entries", n_slots);
        }
    }

    // ---------------- fonts ---------------------------------------------------------------------
    let mut plans: HashMap<u32, FontPlan> = HashMap::new();
    if !req.fonts.is_empty() {
        let ru_x = Xpps::load(&req.ru_xpps)?;
        let en_fs = FontSet::new(&orig)?;
        let ru_fs = FontSet::new(&ru_x)?;
        let base_fs = FontSet::new(&orig)?;
        for &fid in &req.fonts {
            let t_start = Instant::now();
            let mut msgs: Vec<String> = Vec::new();
            let p = {
                let mut log = |m: String| msgs.push(m);
                uabuild::build_font(&mut x, &orig, &en_fs, &ru_x, &ru_fs, fid, &req.font_mode, &mut log)
            };
            for m in &msgs {
                step!("{}", m);
            }
            let p = match p {
                Ok(p) => p,
                Err(e) => return Ok(fail(rep, format!("font {}: {}", fid, e))),
            };
            step!(
                "font {}: mode={}, {} alias records, {} new bitmaps, caps-font={}, +{} atlas rows ({:.1}s)",
                fid,
                p.mode.as_deref().unwrap_or("None"),
                p.aliases.len(),
                p.bitmaps.len(),
                py_bool(p.caps_font),
                p.extra_rows,
                t_start.elapsed().as_secs_f64()
            );
            let bf = base_fs.font_by_id(fid)?;
            allowed.push((bf.base + 0x40, bf.base + 0x44));
            allowed.push((bf.base + 0x50, bf.base + 0x58));
            let tx = base_fs.texture_for(bf)?;
            allowed.push((tx.base(), tx.base() + tx.byte_size()));
            allowed.push((tx.t_off + 8, tx.t_off + 12));
            plans.insert(fid, p);
        }
    }

    // ---------------- user glyph work: alias records and metric edits ------------------------------
    let mut exempt: HashSet<(u32, u16)> = HashSet::new();
    let mut aliases_added: HashMap<u32, usize> = HashMap::new();
    {
        let base_fs = FontSet::new(&orig)?;
        for &(fid, new_cp, src_cp) in &req.extra_aliases {
            if new_cp > 0xFFFF || src_cp > 0xFFFF {
                return Ok(fail(rep, format!("alias U+{:04X} -> U+{:04X}: only code points up to U+FFFF are supported", new_cp, src_cp)));
            }
            let fs = FontSet::new(&x)?;
            let mut f = match fs.font_by_id(fid) {
                Ok(f) => f.clone(),
                Err(_) => return Ok(fail(rep, format!("alias: font {} not found", fid))),
            };
            let src = match f.find(src_cp) {
                Some(g) => g.clone(),
                None => return Ok(fail(rep, format!("alias U+{:04X} -> U+{:04X} impossible in font {}", new_cp, src_cp, fid))),
            };
            if f.find(new_cp).is_some() {
                return Ok(fail(rep, format!("alias U+{:04X} -> U+{:04X} impossible in font {}", new_cp, src_cp, fid)));
            }
            let mut g = src;
            g.cp = new_cp as u16;
            g.kern = 0;
            f.insert_glyph(&mut x, g)?;
            *aliases_added.entry(fid).or_insert(0) += 1;
            if let Ok(bf) = base_fs.font_by_id(fid) {
                allowed.push((bf.base + 0x40, bf.base + 0x44)); // glyph count field of the font table
            }
            step!("font {}: alias U+{:04X} -> U+{:04X}", fid, new_cp, src_cp);
        }
        for ed in &req.glyph_edits {
            let fs = FontSet::new(&x)?;
            let f = match fs.font_by_id(ed.font) {
                Ok(f) => f.clone(),
                Err(_) => return Ok(fail(rep, format!("glyph edit: font {} not found", ed.font))),
            };
            let idx = f.index_of(ed.cp);
            if idx < 0 {
                return Ok(fail(rep, format!("glyph U+{:04X} not in font {}", ed.cp, ed.font)));
            }
            let mut g = f.glyphs[idx as usize].clone();
            let u16f = |v: Option<u32>, cur: u16| -> std::result::Result<u16, String> {
                match v {
                    None => Ok(cur),
                    Some(n) if n <= 0xFFFF => Ok(n as u16),
                    Some(n) => Err(format!("value {} does not fit into 16 bits", n)),
                }
            };
            let upd = (|| -> std::result::Result<(), String> {
                g.x = u16f(ed.x, g.x)?;
                g.y = u16f(ed.y, g.y)?;
                g.w = u16f(ed.w, g.w)?;
                g.h = u16f(ed.h, g.h)?;
                g.yoff = u16f(ed.yoff, g.yoff)?;
                g.adv = u16f(ed.adv, g.adv)?;
                if let Some(v) = ed.xoff {
                    if !(-32768..=32767).contains(&v) {
                        return Err(format!("xoff {} does not fit into 16 bits", v));
                    }
                    g.xoff = v as i16;
                }
                Ok(())
            })();
            if let Err(e) = upd {
                return Ok(fail(rep, format!("glyph edit U+{:04X} in font {}: {}", ed.cp, ed.font, e)));
            }
            let at = f.glyph_ptr + crate::fonts::GLYPH_SIZE * idx as usize;
            x.data[at..at + crate::fonts::GLYPH_SIZE].copy_from_slice(&g.pack());
            exempt.insert((ed.font, ed.cp as u16));
            // the record changed in place: whitelist its ORIGINAL bytes (when the glyph existed originally)
            if let Ok(bf) = base_fs.font_by_id(ed.font) {
                let oi = bf.index_of(ed.cp);
                if oi >= 0 {
                    let o = bf.glyph_ptr + crate::fonts::GLYPH_SIZE * oi as usize;
                    allowed.push((o, o + crate::fonts::GLYPH_SIZE));
                }
            }
            step!("font {}: metrics of U+{:04X} edited", ed.font, ed.cp);
        }
    }

    let out = x.to_bytes()?;

    // ---------------- verification of the produced bytes -------------------------------------------
    let mut new = Xpps::parse(&out)?;
    new.edits = x.edits.clone();
    let vr = verify::compare(&orig, &new, &allowed);
    let mut ok = vr.ok();
    let mut errors: Vec<String> = vr.errors.clone();
    for (k, v) in &vr.stats {
        rep.checks.push(format!("verify: {} = {}", k, v));
    }
    let reser = new.to_bytes()?;
    if sha256_hex(&reser) != sha256_hex(&out) {
        ok = false;
        errors.push("re-serialising the written file changes it".to_string());
    }
    // text checks
    match TextTable::new(&new) {
        Err(e) => {
            ok = false;
            errors.push(format!("text table of the output cannot be parsed: {}", e));
        }
        Ok(tn) => {
            if !tn.verify_identity().is_empty() {
                ok = false;
                errors.push("text blocks do not rebuild to themselves".to_string());
            }
            if !tn.entries.iter().all(|e| e.raw_text_ok) {
                ok = false;
                errors.push("header text offsets inconsistent".to_string());
            }
            let old: HashMap<(char, u32), &text::Entry> = t0.entries.iter().map(|e| ((e.table, e.index), e)).collect();
            let mut bad = 0;
            for e in &tn.entries {
                let k = (e.table, e.index);
                match old.get(&k) {
                    None => bad += 1,
                    Some(o) => {
                        if let Some(ch) = changed_entries.get(&k) {
                            if e.strings().as_ref() != Some(ch) {
                                bad += 1;
                            }
                        } else if e.parts != o.parts || e.key != o.key {
                            bad += 1;
                        }
                    }
                }
                if e.hdr.is_some() && (e.start + e.key.chars().count() + 1 + e.pad.len()) % 2 != 0 {
                    bad += 1;
                }
                // run-time slots: the offsets we wrote (or the originals), types untouched, never inside a character
                if let Some(o) = old.get(&k) {
                    match (&o.slots, &e.slots) {
                        (None, None) => {}
                        (Some(os), Some(ns)) => {
                            let want: Vec<u64> = match changed_slots.get(&k) {
                                Some(v) => v.clone(),
                                None => os.iter().map(|s| s.offset).collect(),
                            };
                            if ns.iter().map(|s| s.offset).collect::<Vec<_>>() != want
                                || ns.iter().map(|s| s.ty).collect::<Vec<_>>() != os.iter().map(|s| s.ty).collect::<Vec<_>>()
                            {
                                bad += 1;
                            }
                            if let Some(body) = e.parts.first() {
                                for s in ns {
                                    let off = s.offset as usize;
                                    if off > body.len() || (off < body.len() && (0x80..0xC0).contains(&body[off])) {
                                        bad += 1;
                                    }
                                }
                            }
                        }
                        _ => bad += 1,
                    }
                }
            }
            if bad != 0 {
                ok = false;
                errors.push(format!("{} text entries differ from expectation", bad));
            }
            rep.checks.push(format!(
                "text: {} entries re-parsed, {} rewritten, all others identical",
                tn.entries.len(),
                changed_entries.len()
            ));
        }
    }
    // font checks
    if !req.fonts.is_empty() || !req.glyph_edits.is_empty() || !req.extra_aliases.is_empty() {
        let fs_new = FontSet::new(&new)?;
        let base_fs = FontSet::new(&orig)?;
        let ua = uabuild::ua_letters();
        for fo in &base_fs.fonts {
            let fnw = match fs_new.font_by_id(fo.id) {
                Ok(f) => f,
                Err(_) => {
                    ok = false;
                    errors.push(format!("font {} missing in output", fo.id));
                    continue;
                }
            };
            let old_c: HashSet<u16> = fo.glyphs.iter().map(|g| g.cp).collect();
            let key = |g: &Glyph| (g.cp, g.x, g.y, g.w, g.h, g.xoff, g.yoff, g.adv, g.chan, g.f20);
            let old: Vec<_> = fo.glyphs.iter().map(key).collect();
            let kept: Vec<&Glyph> = fnw.glyphs.iter().filter(|g| old_c.contains(&g.cp)).collect();
            let keep: Vec<_> = kept.iter().map(|g| key(g)).collect();
            let mut errs: Vec<String> = Vec::new();
            let ex: HashSet<u16> = exempt.iter().filter(|(f, _)| *f == fo.id).map(|(_, c)| *c).collect();
            let strip = |v: &Vec<_>| -> Vec<_> { v.iter().filter(|t: &&(u16, u16, u16, u16, u16, i16, u16, u16, [u8; 4], u32)| !ex.contains(&t.0)).cloned().collect() };
            if strip(&old) != strip(&keep) {
                errs.push("existing glyph records changed".to_string());
            }
            let mut sorted_unique: Vec<u16> = fnw.glyphs.iter().map(|g| g.cp).collect();
            sorted_unique.sort_unstable();
            sorted_unique.dedup();
            if fnw.glyphs.iter().map(|g| g.cp).collect::<Vec<_>>() != sorted_unique {
                errs.push("glyph array not sorted/unique".to_string());
            }
            let kk_ok = fo.glyphs.iter().zip(kept.iter()).all(|(g1, g2)| {
                if g1.kern != 0 {
                    let m = new.map_offset(g1.kern);
                    m >= 0 && g2.kern == m as u64
                } else {
                    g2.kern == 0
                }
            });
            if !kk_ok {
                errs.push("kerning pointers of existing glyphs wrong".to_string());
            }
            if let Some(plan) = plans.get(&fo.id) {
                match texel_check(&orig, &base_fs, &new, &fs_new, fo.id, plan) {
                    Ok(e) => errs.extend(e),
                    Err(e) => errs.push(format!("texel check failed: {}", e)),
                }
                let miss: Vec<String> = ua
                    .iter()
                    .filter(|&&c| fnw.find(c).is_none())
                    .map(|&c| char::from_u32(c).unwrap().to_string())
                    .collect();
                if !miss.is_empty() {
                    errs.push(format!("missing letters: {}", miss.concat()));
                }
            } else {
                let ra = base_fs.texture_for(fo).and_then(|t| t.raw(&orig).map(|r| r.to_vec()));
                let rb = fs_new.texture_for(fnw).and_then(|t| t.raw(&new).map(|r| r.to_vec()));
                match (ra, rb) {
                    (Ok(a), Ok(b)) => {
                        if a != b {
                            errs.push("texture of untouched font changed".to_string());
                        }
                    }
                    _ => errs.push("texture of untouched font unreadable".to_string()),
                }
                if fo.glyphs.len() + aliases_added.get(&fo.id).copied().unwrap_or(0) != fnw.glyphs.len() {
                    errs.push("untouched font changed".to_string());
                }
            }
            match fs_new.texture_for(fnw) {
                Ok(tex) => {
                    if !fnw.glyphs.iter().all(|g| {
                        g.x as usize + g.w as usize <= tex.width() && g.y as usize + g.h as usize <= tex.height()
                    }) {
                        errs.push("glyph rectangle outside atlas".to_string());
                    }
                }
                Err(e) => errs.push(format!("{}", e)),
            }
            if let Some(plan) = plans.get(&fo.id) {
                let gb = min_gap_problems(fnw, &old_c, plan.gap);
                if !gb.is_empty() {
                    let l: Vec<String> = gb.iter().take(5).map(|(a, b)| format!("{:04X}/{:04X}", a, b)).collect();
                    errs.push(format!("new glyph rectangles too close to neighbours: {}", l.join(", ")));
                }
            }
            let kb = check_kerning(&new, fnw);
            if !kb.is_empty() {
                errs.push(format!("bad kerning pointers: {:?}", &kb[..std::cmp::min(5, kb.len())]));
            }
            rep.checks.push(format!(
                "font {}: {} -> {} glyphs {}",
                fo.id & 0xFF,
                fo.glyphs.len(),
                fnw.glyphs.len(),
                if errs.is_empty() { "OK".to_string() } else { format!("FAIL {}", errs.join("; ")) }
            ));
            if !errs.is_empty() {
                ok = false;
                errors.push(format!("font {}: {}", fo.id & 0xFF, errs.join("; ")));
            }
        }
    }
    rep.sha256_output = sha256_hex(&out);
    rep.size_output = out.len() as u64;
    rep.errors.extend(errors);
    rep.ok = ok;
    if ok {
        let mut targets: Vec<&Path> = vec![req.out_path.as_path()];
        if let Some(i) = &req.install_to {
            targets.push(i.as_path());
        }
        if let Err(e) = atomic_write_all(&targets, &out) {
            rep.ok = false;
            rep.errors.push(format!("writing output failed: {}", e));
        } else {
            step!("written {} ({} bytes, sha256 {})", req.out_path.display(), out.len(), rep.sha256_output);
            if let Some(i) = &req.install_to {
                step!("installed to {}", i.display());
            }
        }
    }
    Ok(rep)
}
