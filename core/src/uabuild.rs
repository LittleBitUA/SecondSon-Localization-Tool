//! Ukrainian glyph builder for the English language slot.  Port of `secondson/uabuild.py`.
//!
//! * Only fonts 0, 1, 6 (localised) and 3, 4, 5 (unlocalised, Cyrillic shapes from Russian font 0)
//!   are touched.  No existing glyph record or atlas pixel is overwritten.
//! * Cyrillic look-alikes of Latin letters become alias records (no pixels).
//! * Other letters come from the Russian atlas, rescaled with Pillow-exact Lanczos; Є є Ґ ґ are
//!   synthesised.  New pixels go to free 16-aligned holes ("holes") or to extra rows appended below
//!   the atlas ("expand").

use crate::atlas::{self, Img4};
use crate::error::Result;
use crate::fonts::{Font, FontSet, Glyph, Texture};
use crate::resample::resize_lanczos_l;
use crate::xerr;
use crate::xpps::Xpps;

pub const UA_UPPER: [u32; 33] = [
    0x0410, 0x0411, 0x0412, 0x0413, 0x0490, 0x0414, 0x0415, 0x0404, 0x0416, 0x0417, 0x0418, 0x0406, 0x0407, 0x0419,
    0x041A, 0x041B, 0x041C, 0x041D, 0x041E, 0x041F, 0x0420, 0x0421, 0x0422, 0x0423, 0x0424, 0x0425, 0x0426, 0x0427,
    0x0428, 0x0429, 0x042C, 0x042E, 0x042F,
];
pub const UA_LOWER: [u32; 33] = [
    0x0430, 0x0431, 0x0432, 0x0433, 0x0491, 0x0434, 0x0435, 0x0454, 0x0436, 0x0437, 0x0438, 0x0456, 0x0457, 0x0439,
    0x043A, 0x043B, 0x043C, 0x043D, 0x043E, 0x043F, 0x0440, 0x0441, 0x0442, 0x0443, 0x0444, 0x0445, 0x0446, 0x0447,
    0x0448, 0x0449, 0x044C, 0x044E, 0x044F,
];

/// Cyrillic letter -> Latin code point drawn identically in this typeface (alias records)
pub const LOOKALIKE: [(u32, u32); 21] = [
    (0x0410, 0x0041),
    (0x0412, 0x0042),
    (0x0415, 0x0045),
    (0x0406, 0x0049),
    (0x041A, 0x004B),
    (0x041C, 0x004D),
    (0x041D, 0x0048),
    (0x041E, 0x004F),
    (0x0420, 0x0050),
    (0x0421, 0x0043),
    (0x0422, 0x0054),
    (0x0425, 0x0058),
    (0x0430, 0x0061),
    (0x0435, 0x0065),
    (0x043E, 0x006F),
    (0x0440, 0x0070),
    (0x0441, 0x0063),
    (0x0445, 0x0078),
    (0x0456, 0x0069),
    (0x0407, 0x00CF),
    (0x0457, 0x00EF),
];
/// typographic dashes alias the hyphen glyph
pub const EXTRA_ALIAS: [(u32, u32); 2] = [(0x2013, 0x2D), (0x2014, 0x2D)];

pub const LOCALISED_FONTS: [u32; 3] = [0, 1, 6];
pub const ALL_FONTS: [u32; 6] = [0, 1, 6, 3, 4, 5];

/// Unlocalised fonts: target font -> source font of the Russian file.
pub fn unlocalised_source(fid: u32) -> Option<u32> {
    match fid {
        3 | 4 | 5 => Some(0),
        _ => None,
    }
}

pub fn ua_letters() -> Vec<u32> {
    UA_UPPER.iter().chain(UA_LOWER.iter()).copied().collect()
}

/// 8-bit single channel image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alpha {
    pub w: usize,
    pub h: usize,
    pub d: Vec<u8>,
}

impl Alpha {
    pub fn zeros(w: usize, h: usize) -> Alpha {
        Alpha { w, h, d: vec![0; w * h] }
    }
}

/// Alpha bitmap (visual orientation) + metrics for one new glyph.
#[derive(Clone, Debug)]
pub struct Bitmap {
    pub cp: u32,
    pub alpha: Alpha,
    pub xoff: i64,
    pub yoff: i64,
    pub adv: i64,
}

impl Bitmap {
    pub fn w(&self) -> usize {
        self.alpha.w
    }
    pub fn h(&self) -> usize {
        self.alpha.h
    }
}

// ----------------------------------------------------------------------------------------
// atlas access in visual orientation
// ----------------------------------------------------------------------------------------

/// Padded GPU level images -> TRUE-size images in visual (top-down) orientation.
pub fn visual(levels: &[Img4], w: usize, h: usize) -> Vec<Img4> {
    let mut out = Vec::new();
    for (k, (lw, lh)) in atlas::mip_dims(w, h, levels.len()).into_iter().enumerate() {
        let src = &levels[k];
        let mut v = Img4::zeros(lw, lh);
        for r in 0..lh {
            let srow = lh - 1 - r;
            v.d[r * lw * 4..(r + 1) * lw * 4].copy_from_slice(&src.d[srow * src.w * 4..srow * src.w * 4 + lw * 4]);
        }
        out.push(v);
    }
    out
}

/// Inverse of [`visual`]; padding bytes of the original levels are preserved.
pub fn memory(vis: &[Img4], orig_levels: &[Img4], w: usize, h: usize) -> Vec<Img4> {
    let mut out = Vec::new();
    for (k, (lw, lh)) in atlas::mip_dims(w, h, vis.len()).into_iter().enumerate() {
        let mut m = orig_levels[k].clone();
        for r in 0..lh {
            let drow = lh - 1 - r;
            m.d[drow * m.w * 4..drow * m.w * 4 + lw * 4].copy_from_slice(&vis[k].d[r * lw * 4..(r + 1) * lw * 4]);
        }
        out.push(m);
    }
    out
}

pub fn glyph_alpha(vis0: &Img4, g: &Glyph) -> Result<Alpha> {
    let (gx, gy, gw, gh) = (g.x as usize, g.y as usize, g.w as usize, g.h as usize);
    if gx + gw > vis0.w || gy + gh > vis0.h {
        return Err(xerr!("glyph U+{:04X} rectangle outside atlas", g.cp));
    }
    // numpy: channel -1 selects the last channel
    let ch = if g.channel() < 0 { 3 } else { g.channel() as usize };
    let mut a = Alpha::zeros(gw, gh);
    for y in 0..gh {
        for x in 0..gw {
            a.d[y * gw + x] = vis0.get(gy + y, gx + x, ch);
        }
    }
    Ok(a)
}

// ----------------------------------------------------------------------------------------
// scaling of Russian glyphs to an English font
// ----------------------------------------------------------------------------------------

fn py_median(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = s.len();
    if n % 2 == 1 {
        s[n / 2]
    } else {
        (s[n / 2 - 1] + s[n / 2]) / 2.0
    }
}

/// Rows from the top of the bitmap that are lit over >= 60% of its width (the thickness of a top bar).
fn band_rows(a: &Alpha) -> usize {
    let mut t = 0;
    while t < a.h && (0..a.w).filter(|&x| a.d[t * a.w + x] > 128).count() as f64 >= 0.6 * a.w as f64 {
        t += 1;
    }
    t
}

fn first_run(mask: &[bool]) -> i64 {
    let mut n = 0;
    let mut started = false;
    for &v in mask {
        if v {
            n += 1;
            started = true;
        } else if started {
            break;
        }
    }
    n
}

/// `np.ceil` followed by `int()`
fn ceil_i(x: f64) -> i64 {
    x.ceil() as i64
}
/// Python `int(round(x))`
fn round_i(x: f64) -> i64 {
    x.round_ties_even() as i64
}

/// numpy slice bound normalisation (`a[start:end]` on an axis of length `len`)
fn np_bound(i: i64, len: usize) -> usize {
    if i < 0 {
        let j = i + len as i64;
        if j < 0 {
            0
        } else {
            j as usize
        }
    } else {
        std::cmp::min(i as usize, len)
    }
}

fn bar(c: &mut Alpha, x0: i64, x1: i64, y0: i64, y1: i64) {
    let ys = np_bound(std::cmp::max(0, y0), c.h);
    let ye = np_bound(y1, c.h);
    let xs = np_bound(std::cmp::max(0, x0), c.w);
    let xe = np_bound(x1, c.w);
    for y in ys..ye.max(ys) {
        for x in xs..xe.max(xs) {
            c.d[y * c.w + x] = 255;
        }
    }
}

#[derive(Clone)]
pub struct FontPair {
    pub fid: u32,
    pub en: Font,
    pub ru: Font,
    pub en_tex: Texture,
    pub ru_tex: Texture,
    pub en_vis: Vec<Img4>,
    pub ru_vis: Vec<Img4>,
    pub base_e: i64,
    pub base_r: i64,
    /// cap height of the Russian font (its H)
    pub cap_r: i64,
    /// the Russian caps font bounces its flat capitals up and down (font 6; font 1 does not)
    pub ru_jitter: bool,
    pub scale: f64,
    pub adv_scale: f64,
    pub sx: f64,
    pub caps_font: bool,
    pub stem: i64,
    pub cap_e: i64,
    pub xh_e: i64,
}

/// Restore the ~1px AA ramp of the original glyphs after resampling (float32 arithmetic).
pub fn sharpen(a: &[u8]) -> Vec<u8> {
    a.iter()
        .map(|&v| {
            let f = v as f32 / 255.0f32;
            let mut g = (f - 0.5f32) * 1.35f32 + 0.5f32;
            if g < 0.0 {
                g = 0.0;
            }
            if g > 1.0 {
                g = 1.0;
            }
            (g * 255.0f32 + 0.5f32) as u8
        })
        .collect()
}

impl FontPair {
    pub fn new(
        en_x: &Xpps,
        en_fs: &FontSet,
        ru_x: &Xpps,
        ru_fs: &FontSet,
        fid: u32,
        src_fid: Option<u32>,
    ) -> Result<FontPair> {
        let en = en_fs.font_by_id(fid)?.clone();
        let ru = ru_fs.font_by_id(src_fid.unwrap_or(fid))?.clone();
        let en_tex = en_fs.texture_for(&en)?.clone();
        let ru_tex = ru_fs.texture_for(&ru)?.clone();
        let en_vis = visual(&en_tex.levels_rgba(en_x)?, en_tex.width(), en_tex.height());
        let ru_vis = visual(&ru_tex.levels_rgba(ru_x)?, ru_tex.width(), ru_tex.height());
        let h_e = en.find('H' as u32).ok_or_else(|| xerr!("font {}: no 'H' in English font", fid))?.clone();
        let h_r = ru.find('H' as u32).ok_or_else(|| xerr!("font {}: no 'H' in Russian font", fid))?.clone();
        let base_e = h_e.yoff as i64 + h_e.h as i64;
        let base_r = h_r.yoff as i64 + h_r.h as i64;
        if h_r.h == 0 {
            return Err(xerr!("font {}: Russian 'H' has zero height", fid));
        }
        let scale = h_e.h as f64 / h_r.h as f64;
        let mut ratios = Vec::new();
        for c in ('A' as u32)..=('Z' as u32) {
            if let (Some(a), Some(b)) = (en.find(c), ru.find(c)) {
                if b.adv != 0 {
                    ratios.push(a.adv as f64 / b.adv as f64);
                }
            }
        }
        let adv_scale = if ratios.is_empty() { scale } else { py_median(&ratios) };
        let mut wr = Vec::new();
        for c in ('A' as u32)..=('Z' as u32) {
            if let (Some(a), Some(b)) = (en.find(c), ru.find(c)) {
                if b.w != 0 {
                    wr.push(a.w as f64 / b.w as f64);
                }
            }
        }
        let sx = if wr.is_empty() { scale } else { py_median(&wr) };
        let mut same = 0;
        for c in ('a' as u32)..=('z' as u32) {
            if let (Some(a), Some(b)) = (en.find(c), en.find(c - 32)) {
                if (a.x, a.y, a.w, a.h, a.channel()) == (b.x, b.y, b.w, b.h, b.channel()) {
                    same += 1;
                }
            }
        }
        let caps_font = same >= 24;
        let cap_r = h_r.h as i64;
        let bots: Vec<i64> = "БГЕНПРТШ".chars().filter_map(|c| ru.find(c as u32)).map(|g| g.yoff as i64 + g.h as i64 - base_r).collect();
        let ru_jitter = !bots.is_empty() && ((bots.iter().max().unwrap() - bots.iter().min().unwrap()) as f64) > cap_r as f64 * 0.06;
        let ga = glyph_alpha(&en_vis[0], &h_e)?;
        let ri = (h_e.h / 5) as usize;
        if ri >= ga.h {
            return Err(xerr!("font {}: 'H' glyph too small", fid));
        }
        let row: Vec<bool> = ga.d[ri * ga.w..(ri + 1) * ga.w].iter().map(|&v| v > 128).collect();
        let cnt = row.iter().filter(|&&b| b).count();
        let stem_raw = if cnt == 0 { 0 } else { first_run(&row) };
        let stem = std::cmp::max(2, stem_raw);
        let cap_e = h_e.h as i64;
        let xh_e = match en.find('x' as u32) {
            Some(g) => g.h as i64,
            None => (h_e.h as f64 * 0.75) as i64,
        };
        Ok(FontPair {
            fid,
            en,
            ru,
            en_tex,
            ru_tex,
            en_vis,
            ru_vis,
            base_e,
            base_r,
            cap_r,
            ru_jitter,
            scale,
            adv_scale,
            sx,
            caps_font,
            stem,
            cap_e,
            xh_e,
        })
    }

    pub fn from_russian(&self, cp: u32, fit: f64) -> Result<Option<Bitmap>> {
        let g = match self.ru.find(cp) {
            Some(g) => g.clone(),
            None => return Ok(None),
        };
        let sy = self.scale * fit;
        let sx = self.sx * fit;
        let src = glyph_alpha(&self.ru_vis[0], &g)?;
        let mut top_rel = self.base_r - g.yoff as i64;
        let mut bot_rel = g.yoff as i64 + g.h as i64 - self.base_r;
        if self.caps_font && self.ru_jitter {
            // The Russian caps font 6 bounces every letter up and down by design; the English caps stand on one baseline.
            // Align by the cap line: what is taller than the cap (`o` px) is a mark or a tail: Й above, Ф Ж Ю Ь on both
            // sides, the rest below.  (Port of FontPair.from_russian.)
            let o = std::cmp::max(0, g.h as i64 - self.cap_r);
            let top_over = if cp == 0x0419 {
                o
            } else if matches!(cp, 0x0424 | 0x0416 | 0x042E | 0x042C) {
                o / 2
            } else {
                0
            };
            top_rel = self.cap_r + top_over;
            bot_rel = g.h as i64 - self.cap_r - top_over;
        }
        let t = ceil_i(top_rel as f64 * sy - 1e-6);
        if t > self.base_e {
            // would poke above the line box: shrink
            return self.from_russian(cp, fit * self.base_e as f64 / t as f64 * 0.999);
        }
        let b = if bot_rel > 0 { ceil_i(bot_rel as f64 * sy - 1e-6) } else { round_i(bot_rel as f64 * sy) };
        let h2 = std::cmp::max(1, t + b) as usize;
        let w2 = std::cmp::max(1, round_i(g.w as f64 * sx)) as usize;
        if src.w == 0 || src.h == 0 {
            return Err(xerr!("glyph U+{:04X} has an empty rectangle", cp));
        }
        let im = resize_lanczos_l(&src.d, src.w, src.h, w2, h2);
        let a = sharpen(&im);
        let yoff = self.base_e - t;
        let xoff = round_i(g.xoff as f64 * sx);
        let adv = std::cmp::max(1, round_i(g.adv as f64 * self.adv_scale * fit));
        Ok(Some(Bitmap { cp, alpha: Alpha { w: w2, h: h2, d: a }, xoff, yoff, adv }))
    }

    /// Rows (relative to the rectangle of `base`) of the horizontal bar of the Latin letter `ref_cp`: the full-width
    /// row band nearest to the middle of the letter (thickness and height of the typeface's own E/e bar).
    fn crossbar_rows(&self, ref_cp: u32, base: &Glyph) -> Result<Option<(i64, i64)>> {
        let gr = match self.en.find(ref_cp) {
            Some(g) if g.channel() >= 0 && g.w != 0 => g,
            _ => return Ok(None),
        };
        let m = glyph_alpha(&self.en_vis[0], gr)?;
        let (h, w) = (m.h, m.w);
        let full: Vec<bool> = (0..h).map(|y| (0..w).filter(|&x| m.d[y * w + x] > 128).count() as f64 >= 0.6 * w as f64).collect();
        let mut bands: Vec<(usize, usize)> = vec![];
        let mut y = 0;
        while y < h {
            if full[y] {
                let mut z = y;
                while z < h && full[z] {
                    z += 1;
                }
                bands.push((y, z));
                y = z;
            } else {
                y += 1;
            }
        }
        if bands.is_empty() {
            return Ok(None);
        }
        let mut best = bands[0];
        let mut best_d = ((best.0 + best.1) as f64 / 2.0 - h as f64 / 2.0).abs();
        for &b in &bands[1..] {
            let d = ((b.0 + b.1) as f64 / 2.0 - h as f64 / 2.0).abs();
            if d < best_d {
                best = b;
                best_d = d;
            }
        }
        let d = gr.yoff as i64 - base.yoff as i64;
        Ok(Some((best.0 as i64 + d, best.1 as i64 + d)))
    }

    /// Є є Ґ ґ
    pub fn synth(&self, cp: u32) -> Result<Option<Bitmap>> {
        if cp == 0x0404 || cp == 0x0454 {
            let lat = if cp == 0x0404 { 'C' } else { 'c' } as u32;
            let refc = if cp == 0x0404 { 'E' } else { 'e' } as u32;
            let g = self.en.find(lat).ok_or_else(|| xerr!("font {}: no base glyph for U+{:04X}", self.fid, cp))?;
            let mut a = glyph_alpha(&self.en_vis[0], g)?;
            let (h, w) = (a.h as i64, a.w as i64);
            match self.crossbar_rows(refc, g)? {
                None => {
                    // no usable reference letter: old rule
                    let st = self.stem;
                    let y0 = h / 2 - st / 2 - if cp == 0x0404 { 1 } else { 0 };
                    let x0 = (w as f64 * 0.30) as i64;
                    bar(&mut a, x0, w - std::cmp::max(1, (w as f64 * 0.12) as i64), y0, y0 + st);
                }
                Some((y0, y1)) => {
                    let x1 = w - std::cmp::max(1, (w as f64 * 0.14) as i64);
                    for y in std::cmp::max(0, y0)..std::cmp::min(h, y1) {
                        let lim = std::cmp::max(1, w / 2) as usize;
                        let x0 = (0..lim.min(a.w)).find(|&x| a.d[y as usize * a.w + x] > 128).map(|x| x as i64).unwrap_or_else(|| std::cmp::max(0, (w as f64 * 0.12) as i64));
                        bar(&mut a, x0, x1, y, y + 1);
                    }
                }
            }
            return Ok(Some(Bitmap { cp, alpha: a, xoff: g.xoff as i64, yoff: g.yoff as i64, adv: g.adv as i64 }));
        }
        if cp == 0x0490 || cp == 0x0491 {
            let ru_cp = if cp == 0x0490 { 0x0413 } else { 0x0433 };
            let from = if self.caps_font && ru_cp == 0x0413 { self.synth_ge()? } else { self.from_russian(ru_cp, 1.0)? };
            let b = match from {
                Some(b) => b,
                None => return Ok(None),
            };
            // The hook is the right end of the top bar turning UP: a stroke as thick as the bar, standing on the bar and
            // never below it; its pixels are the bar's own right end repeated upwards.  (Port of the Python `synth`.)
            let (h, w) = (b.alpha.h, b.alpha.w);
            let tb = std::cmp::min(w, { let t = band_rows(&b.alpha); if t != 0 { t } else { self.stem as usize } });
            let base = if cp == 0x0490 { self.cap_e } else { self.xh_e };
            let up = std::cmp::max(3, round_i(base as f64 * 0.15));
            let upu = up as usize;
            let mut c = Alpha::zeros(w, h + upu);
            c.d[upu * w..].copy_from_slice(&b.alpha.d);
            let mid = tb / 2;
            let x1 = (0..w).rev().find(|&x| b.alpha.d[mid * w + x] > 128).map(|x| x + 1).unwrap_or(w);
            let x0 = x1.saturating_sub(tb);
            for r in 0..upu {
                let pr = (r as i64 - up).rem_euclid(tb as i64) as usize;
                for x in x0..x1 {
                    c.d[r * w + x] = b.alpha.d[pr * w + x];
                }
            }
            return Ok(Some(Bitmap { cp, alpha: c, xoff: b.xoff, yoff: b.yoff - up, adv: b.adv }));
        }
        Ok(None)
    }

    /// Г for the caps display fonts: the Latin E (its own stem and top bar, with the font's texture) without the middle and
    /// bottom bars.  Port of `FontPair.synth_ge`.
    pub fn synth_ge(&self) -> Result<Option<Bitmap>> {
        let g = match self.en.find('E' as u32) {
            Some(g) if g.channel() >= 0 && g.w != 0 => g,
            _ => return Ok(None),
        };
        let mut a = glyph_alpha(&self.en_vis[0], g)?;
        let (h, w) = (a.h as i64, a.w);
        let top = self.top_band('E' as u32)? as i64;
        let rows = self.crossbar_rows('E' as u32, g)?;
        let y0 = std::cmp::max(0, top + 2);
        let y1 = std::cmp::min(h, rows.map(|r| r.0).unwrap_or(h / 2) - 2);
        if top <= 0 || y1 <= y0 {
            return Ok(None);
        }
        // stem = the columns lit in at least half of the rows between the top bar and the middle bar (the worn font 6 has
        // holes in its stem, so the first lit run of a row is too narrow)
        let n = (y1 - y0) as usize;
        let lit: Vec<bool> = (0..w).map(|x| (y0 as usize..y1 as usize).filter(|&y| a.d[y * w + x] > 128).count() * 2 >= n).collect();
        let first = match lit.iter().position(|&v| v) {
            Some(f) => f,
            None => return Ok(None),
        };
        let mut stem_end = first;
        while stem_end < w && lit[stem_end] {
            stem_end += 1;
        }
        for y in (top as usize)..a.h {
            for x in std::cmp::min(w, stem_end)..w {
                a.d[y * w + x] = 0;
            }
        }
        let adv = g.adv as i64 - std::cmp::max(2, round_i(g.adv as f64 * 0.08));
        Ok(Some(Bitmap { cp: 0x0413, alpha: a, xoff: g.xoff as i64, yoff: g.yoff as i64, adv }))
    }

    /// Thickness of the top bar of the Latin letter `ref_cp` (rows from the top lit over >= 60% of the width).
    fn top_band(&self, ref_cp: u32) -> Result<usize> {
        let g = match self.en.find(ref_cp) {
            Some(g) if g.channel() >= 0 && g.w != 0 => g,
            _ => return Ok(0),
        };
        let m = glyph_alpha(&self.en_vis[0], g)?;
        let mut t = 0;
        while t < m.h && (0..m.w).filter(|&x| m.d[t * m.w + x] > 128).count() as f64 >= 0.6 * m.w as f64 {
            t += 1;
        }
        Ok(t)
    }

    /// І for the caps display fonts: the Latin I (stem pixels kept) with a slab serif bar at the top and at the
    /// bottom, as thick as the top bar of E and about 2.4 stems wide.  Port of `FontPair.slab_i`.
    pub fn slab_i(&self) -> Result<Option<Bitmap>> {
        let g = match self.en.find('I' as u32) {
            Some(g) if g.channel() >= 0 && g.w != 0 => g,
            _ => return Ok(None),
        };
        let a = glyph_alpha(&self.en_vis[0], g)?;
        let (h, w) = (a.h, a.w);
        let st = std::cmp::max(2, (0..w).filter(|&x| a.d[(h / 2) * w + x] > 128).count() as i64);
        let tb = self.top_band('E' as u32)?;
        let t = if tb != 0 { tb } else { std::cmp::max(2, round_i(self.stem as f64 * 0.75)) as usize };
        let sw = std::cmp::max(w + 2, std::cmp::min((st as f64 * 2.4) as usize, (w as f64 * 1.9) as usize));
        let mut out = Alpha::zeros(sw, h);
        let x0 = (sw - w) / 2;
        for y in 0..h {
            out.d[y * sw + x0..y * sw + x0 + w].copy_from_slice(&a.d[y * w..y * w + w]);
        }
        for y in 0..std::cmp::min(t, h) {
            out.d[y * sw..(y + 1) * sw].fill(255);
        }
        for y in h.saturating_sub(t)..h {
            out.d[y * sw..(y + 1) * sw].fill(255);
        }
        let b_old = (g.adv as f64 - g.w as f64) / 2.0;
        let b_new = std::cmp::max(2, round_i(b_old * 0.65));
        Ok(Some(Bitmap { cp: 0x0406, alpha: out, xoff: b_new, yoff: g.yoff as i64, adv: sw as i64 + 2 * b_new }))
    }

    /// `mark` (cropped to its lit columns) centred above `body`.  Port of `FontPair._put_mark`.
    fn put_mark(body: &Alpha, mark: &[u8], mark_w: usize, mark_h: usize) -> Alpha {
        let lit: Vec<usize> = (0..mark_w).filter(|&x| (0..mark_h).any(|y| mark[y * mark_w + x] > 40)).collect();
        let (c0, c1) = (lit.first().copied().unwrap_or(0), lit.last().map(|&x| x + 1).unwrap_or(0));
        let (mw, w, h) = (c1 - c0, body.w, body.h);
        let width = std::cmp::max(w, mw);
        let mut out = Alpha::zeros(width, mark_h + h);
        let (bx, mx) = ((width - w) / 2, (width - mw) / 2);
        for y in 0..h {
            out.d[(mark_h + y) * width + bx..(mark_h + y) * width + bx + w].copy_from_slice(&body.d[y * w..(y + 1) * w]);
        }
        for y in 0..mark_h {
            out.d[y * width + mx..y * width + mx + mw].copy_from_slice(&mark[y * mark_w + c0..y * mark_w + c1]);
        }
        out
    }

    /// Ї for the thin caps font 1: the slab-serif І with the font's own two dots.  Port of `FontPair.serif_ji`.
    pub fn serif_ji(&self) -> Result<Option<Bitmap>> {
        let i = match self.slab_i()? {
            Some(i) => i,
            None => return Ok(None),
        };
        let g = match self.en.find(0xCF) {
            Some(g) if g.channel() >= 0 && g.h as i64 > self.cap_e => g,
            _ => return Ok(None),
        };
        let extra = (g.h as i64 - self.cap_e) as usize;
        let a = glyph_alpha(&self.en_vis[0], g)?;
        let out = Self::put_mark(&i.alpha, &a.d[..extra * a.w], a.w, extra);
        let grow = out.w as i64 - i.alpha.w as i64;
        Ok(Some(Bitmap { cp: 0x0407, alpha: out, xoff: i.xoff - grow / 2, yoff: i.yoff - extra as i64, adv: i.adv }))
    }

    /// Й for the thin caps font 1: the mirrored Latin N with slab serifs and the breve of the Russian Й.
    /// Port of `FontPair.serif_short_i`.
    pub fn serif_short_i(&self) -> Result<Option<Bitmap>> {
        let n = match self.en.find('N' as u32) {
            Some(g) if g.channel() >= 0 && g.w != 0 => g,
            _ => return Ok(None),
        };
        let ru = match self.from_russian(0x0419, 1.0)? {
            Some(r) if r.alpha.h as i64 > self.cap_e => r,
            _ => return Ok(None),
        };
        let src = glyph_alpha(&self.en_vis[0], n)?;
        let (w, h) = (src.w, src.h);
        let tb = self.top_band('E' as u32)?;
        let t = if tb != 0 { tb } else { std::cmp::max(2, round_i(self.stem as f64 * 0.75)) as usize };
        let mut a = Alpha::zeros(w, h);
        for y in 0..h {
            for x in 0..w {
                a.d[y * w + x] = src.d[y * w + (w - 1 - x)];
            }
        }
        let (y0, y1) = (h / 4, 3 * h / 4);
        let mut st = 0;
        while st < w && (y0..y1).filter(|&y| a.d[y * w + st] > 128).count() * 10 > (y1 - y0) * 9 {
            st += 1;
        }
        let st = std::cmp::max(st, self.stem as usize);
        let pad = std::cmp::max(2, round_i(st as f64 * 0.45)) as usize;
        let bw = w + 2 * pad;
        let mut b = Alpha::zeros(bw, h);
        for y in 0..h {
            b.d[y * bw + pad..y * bw + pad + w].copy_from_slice(&a.d[y * w..(y + 1) * w]);
        }
        for (x0, x1) in [(0, std::cmp::min(bw, st + 2 * pad)), (w.saturating_sub(st), bw)] {
            for y in (0..std::cmp::min(t, h)).chain(h.saturating_sub(t)..h) {
                b.d[y * bw + x0..y * bw + x1].fill(255);
            }
        }
        let extra = (ru.alpha.h as i64 - self.cap_e) as usize;
        let out = Self::put_mark(&b, &ru.alpha.d[..extra * ru.alpha.w], ru.alpha.w, extra);
        let left = std::cmp::max(2, round_i((n.adv as f64 - n.w as f64) / 2.0 * 0.65));
        let cap_yoff = self.en.find('H' as u32).map(|g| g.yoff as i64).unwrap_or(0);
        let adv = out.w as i64 + 2 * left;
        Ok(Some(Bitmap { cp: 0x0419, alpha: out, xoff: left, yoff: cap_yoff - extra as i64, adv }))
    }

    /// Bitmap for a Ukrainian letter that is *not* an alias.
    pub fn bitmap_for(&self, cp: u32) -> Result<Option<Bitmap>> {
        if matches!(cp, 0x0404 | 0x0454 | 0x0490 | 0x0491) {
            return self.synth(cp);
        }
        if cp == 0x0413 && self.caps_font {
            if let Some(b) = self.synth_ge()? {
                return Ok(Some(b));
            }
        }
        self.from_russian(cp, 1.0)
    }
}

// ----------------------------------------------------------------------------------------
// placement
// ----------------------------------------------------------------------------------------

pub const BLOCK: usize = 16;
pub const GLYPH_MARGIN: i64 = 8;

fn ceil_to(v: usize, m: usize) -> usize {
    (v + m - 1) / m * m
}

/// bool (h, w, 4): texels claimed by existing glyph rectangles (visual orientation)
pub struct Occ {
    pub w: usize,
    pub h: usize,
    pub d: Vec<bool>,
}

pub fn occupancy(font: &Font, tex_w: usize, tex_h: usize) -> Occ {
    let mut occ = Occ { w: tex_w, h: tex_h, d: vec![false; tex_w * tex_h * 4] };
    for g in &font.glyphs {
        if g.channel() >= 0 && g.w != 0 && g.h != 0 {
            let c = g.channel() as usize;
            let (x0, y0) = (g.x as usize, g.y as usize);
            for y in y0..std::cmp::min(y0 + g.h as usize, tex_h) {
                for x in x0..std::cmp::min(x0 + g.w as usize, tex_w) {
                    occ.d[(y * tex_w + x) * 4 + c] = true;
                }
            }
        }
    }
    occ
}

/// Smallest empty distance between two different glyph rectangles of the same channel in the
/// ORIGINAL atlas (constant per font; the padding the font generator used).
pub fn native_gap(font: &Font) -> i64 {
    let mut rects: Vec<(i64, i64, i64, i64, i32)> = font
        .glyphs
        .iter()
        .filter(|g| g.channel() >= 0 && g.w != 0 && g.h != 0)
        .map(|g| (g.x as i64, g.y as i64, g.w as i64, g.h as i64, g.channel()))
        .collect();
    rects.sort();
    rects.dedup();
    let mut best = 999i64;
    for a in &rects {
        for b in &rects {
            if a == b || a.4 != b.4 {
                continue;
            }
            let dx = std::cmp::max(std::cmp::max(b.0 - (a.0 + a.2), a.0 - (b.0 + b.2)), 0);
            let dy = std::cmp::max(std::cmp::max(b.1 - (a.1 + a.3), a.1 - (b.1 + b.3)), 0);
            if dx == 0 && dy == 0 {
                continue;
            }
            best = std::cmp::min(best, std::cmp::max(dx, dy));
        }
    }
    if best < 999 {
        best
    } else {
        GLYPH_MARGIN * 2
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub x: usize,
    pub y: usize,
    pub c: usize,
    pub bw: usize,
    pub bh: usize,
    pub bx: usize,
    pub by: usize,
}

pub type Plan = Vec<(u32, Place)>;

/// Greedy 16-aligned block placement.
pub fn plan_holes(occ: &Occ, bitmaps: &[Bitmap], margin: usize) -> std::result::Result<Plan, String> {
    let (h, w) = (occ.h, occ.w);
    let (gh, gw) = (h / BLOCK, w / BLOCK);
    let mut blk = vec![false; gh * gw * 4]; // True = block not free in that channel
    for c in 0..4 {
        for by in 0..gh {
            for bx in 0..gw {
                let mut any = false;
                'o: for y in by * BLOCK..(by + 1) * BLOCK {
                    for x in bx * BLOCK..(bx + 1) * BLOCK {
                        if occ.d[(y * w + x) * 4 + c] {
                            any = true;
                            break 'o;
                        }
                    }
                }
                blk[(by * gw + bx) * 4 + c] = any;
            }
        }
    }
    let mut plan = Vec::new();
    let mut order: Vec<&Bitmap> = bitmaps.iter().collect();
    order.sort_by_key(|b| -((b.w() * b.h()) as i64)); // stable, like Python sorted()
    for bm in order {
        let bw = ceil_to(bm.w() + 2 * margin, BLOCK) / BLOCK;
        let bh = ceil_to(bm.h() + 2 * margin, BLOCK) / BLOCK;
        let mut found: Option<(usize, usize, usize)> = None;
        if gh >= bh && gw >= bw {
            'search: for by in 0..=(gh - bh) {
                for bx in 0..=(gw - bw) {
                    for c in 0..4 {
                        let mut free = true;
                        'chk: for yy in by..by + bh {
                            for xx in bx..bx + bw {
                                if blk[(yy * gw + xx) * 4 + c] {
                                    free = false;
                                    break 'chk;
                                }
                            }
                        }
                        if free {
                            found = Some((bx, by, c));
                            break 'search;
                        }
                    }
                }
            }
        }
        let (bx, by, c) = match found {
            Some(f) => f,
            None => return Err(format!("no free space for U+{:04X} ({}x{})", bm.cp, bm.w(), bm.h())),
        };
        for yy in by..by + bh {
            for xx in bx..bx + bw {
                blk[(yy * gw + xx) * 4 + c] = true;
            }
        }
        plan.push((
            bm.cp,
            Place { x: bx * BLOCK + margin, y: by * BLOCK + margin, c, bw: bw * BLOCK, bh: bh * BLOCK, bx: bx * BLOCK, by: by * BLOCK },
        ));
    }
    Ok(plan)
}

/// Shelf packing into new rows below the old atlas.  Returns (plan, extra_rows).
pub fn plan_expand(tex_w: usize, tex_h: usize, bitmaps: &[Bitmap], margin: usize) -> (Plan, usize) {
    let mut plan = Vec::new();
    let mut order: Vec<&Bitmap> = bitmaps.iter().collect();
    order.sort_by_key(|b| (-(b.h() as i64), -(b.w() as i64)));
    // per-channel cursor: x, y, shelf height
    let mut cur: [[usize; 3]; 4] = [[0, tex_h + margin, 0]; 4];
    let mut rows_used = 0usize;
    for bm in order {
        let (bw, bh) = (bm.w() + 2 * margin, bm.h() + 2 * margin);
        let mut best: Option<(usize, usize, usize, usize, usize)> = None;
        for c in 0..4 {
            let [mut x, mut y, mut sh] = cur[c];
            if x + bw > tex_w {
                x = 0;
                y += sh;
                sh = 0;
            }
            let cand = (y + std::cmp::max(sh, bh), c, x, y, sh);
            if best.map_or(true, |b| cand < b) {
                best = Some(cand);
            }
        }
        let (_, c, x, y, sh) = best.unwrap();
        plan.push((bm.cp, Place { x: x + margin, y: y + margin, c, bw, bh, bx: x, by: y }));
        cur[c] = [x + bw, y, std::cmp::max(sh, bh)];
        rows_used = std::cmp::max(rows_used, y + std::cmp::max(sh, bh) + margin - tex_h);
    }
    let extra = ceil_to(rows_used, 256); // keep every mip level aligned
    (plan, std::cmp::max(extra, 256))
}

// ----------------------------------------------------------------------------------------
// applying a plan
// ----------------------------------------------------------------------------------------

/// 2x2 box filter of an (h, w, 4) array with even sizes.
pub fn box_down(a: &Img4) -> Result<Img4> {
    if a.w % 2 != 0 || a.h % 2 != 0 {
        return Err(xerr!("box_down needs even sizes, got {}x{}", a.w, a.h));
    }
    let (ow, oh) = (a.w / 2, a.h / 2);
    let mut o = Img4::zeros(ow, oh);
    for y in 0..oh {
        for x in 0..ow {
            for c in 0..4 {
                let s = a.get(2 * y, 2 * x, c) as i32
                    + a.get(2 * y + 1, 2 * x, c) as i32
                    + a.get(2 * y, 2 * x + 1, c) as i32
                    + a.get(2 * y + 1, 2 * x + 1, c) as i32;
                o.set(y, x, c, ((s + 2) / 4) as u8);
            }
        }
    }
    Ok(o)
}

pub fn paint(vis0: &mut Img4, bm: &Bitmap, x: usize, y: usize, c: usize) -> Result<()> {
    if y + bm.h() > vis0.h || x + bm.w() > vis0.w {
        return Err(xerr!("glyph U+{:04X} does not fit at ({}, {})", bm.cp, x, y));
    }
    for yy in 0..bm.h() {
        for xx in 0..bm.w() {
            let cur = vis0.get(y + yy, x + xx, c);
            vis0.set(y + yy, x + xx, c, std::cmp::max(cur, bm.alpha.d[yy * bm.w() + xx]));
        }
    }
    Ok(())
}

fn find_bm<'a>(bitmaps: &'a [Bitmap], cp: u32) -> &'a Bitmap {
    bitmaps.iter().find(|b| b.cp == cp).expect("bitmap for planned cp")
}

/// Write bitmaps into the visual level images (level 0 and mips 1..4 inside the blocks).
pub fn apply_holes(vis: &mut [Img4], plan: &Plan, bitmaps: &[Bitmap]) -> Result<()> {
    for (cp, p) in plan {
        let bm = find_bm(bitmaps, *cp);
        paint(&mut vis[0], bm, p.x, p.y, p.c)?;
        // exclusive block (aligned to 16): mips 1..4 derived from the block pixels
        let mut cur = Img4::zeros(p.bw, p.bh);
        for y in 0..p.bh {
            let s = ((p.by + y) * vis[0].w + p.bx) * 4;
            cur.d[y * p.bw * 4..(y + 1) * p.bw * 4].copy_from_slice(&vis[0].d[s..s + p.bw * 4]);
        }
        for k in 1..5 {
            if k >= vis.len() {
                break;
            }
            cur = box_down(&cur)?;
            let (ys, xs) = (p.by >> k, p.bx >> k);
            if ys + cur.h > vis[k].h || xs + cur.w > vis[k].w {
                return Err(xerr!("mip {} block of U+{:04X} outside level", k, cp));
            }
            for y in 0..cur.h {
                for x in 0..cur.w {
                    if vis[k].get(ys + y, xs + x, p.c) != 0 {
                        return Err(xerr!("mip {} block of U+{:04X} not empty", k, cp));
                    }
                }
            }
            for y in 0..cur.h {
                for x in 0..cur.w {
                    let v = cur.get(y, x, p.c);
                    vis[k].set(ys + y, xs + x, p.c, v);
                }
            }
        }
    }
    Ok(())
}

/// New TRUE-size visual levels for an atlas that grew by `extra` rows at the bottom.
pub fn expand_levels(vis_old: &[Img4], w: usize, h_old: usize, extra: usize, plan: &Plan, bitmaps: &[Bitmap]) -> Result<Vec<Img4>> {
    let h2 = h_old + extra;
    let n_levels = vis_old.len();
    let mut new0 = Img4::zeros(w, h2);
    new0.d[..h_old * w * 4].copy_from_slice(&vis_old[0].d);
    for (cp, p) in plan {
        paint(&mut new0, find_bm(bitmaps, *cp), p.x, p.y, p.c)?;
    }
    let mut cur_ext = Img4 { w, h: extra, d: new0.d[h_old * w * 4..].to_vec() };
    let mut out = vec![new0];
    for k in 1..n_levels {
        let lw = std::cmp::max(1, w >> k);
        let lh_old = std::cmp::max(1, h_old >> k);
        let lh_new = std::cmp::max(1, h2 >> k);
        let mut img = Img4::zeros(lw, lh_new);
        img.d[..lh_old * lw * 4].copy_from_slice(&vis_old[k].d);
        if cur_ext.h >= 2 && cur_ext.w >= 2 {
            cur_ext = box_down(&cur_ext)?;
            if lh_new > lh_old {
                let n = lh_new - lh_old;
                if cur_ext.h < n || cur_ext.w < lw {
                    return Err(xerr!("expand_levels: extension too small at mip {}", k));
                }
                for r in 0..n {
                    let s = r * cur_ext.w * 4;
                    img.d[(lh_old + r) * lw * 4..(lh_old + r + 1) * lw * 4].copy_from_slice(&cur_ext.d[s..s + lw * 4]);
                }
            }
        }
        out.push(img);
    }
    Ok(out)
}

// ----------------------------------------------------------------------------------------
// font level driver
// ----------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct FontPlan {
    /// `(glyph record, source cp)`
    pub aliases: Vec<(Glyph, u32)>,
    pub bitmaps: Vec<Bitmap>,
    pub missing: Vec<u32>,
    /// "holes" | "expand" | None (no bitmaps)
    pub mode: Option<String>,
    pub placement: Plan,
    pub extra_rows: usize,
    pub caps_font: bool,
    pub gap: i64,
}

fn u16_of(v: i64, what: &str, cp: u32) -> Result<u16> {
    u16::try_from(v).map_err(|_| xerr!("U+{:04X}: {} {} out of range for u16", cp, what, v))
}

/// Patch font `fid` of `x` (an Xpps being edited) with the full Ukrainian alphabet.  `en_x`/`ru_x`
/// (+ their FontSets) are the *pristine* files.
#[allow(clippy::too_many_arguments)]
pub fn build_font(
    x: &mut Xpps,
    en_x: &Xpps,
    en_fs: &FontSet,
    ru_x: &Xpps,
    ru_fs: &FontSet,
    fid: u32,
    mode: &str,
    log: &mut dyn FnMut(String),
) -> Result<FontPlan> {
    build_font_ex(x, en_x, en_fs, ru_x, ru_fs, fid, mode, &ua_letters(), true, log)
}

/// [`build_font`] with an explicit letter set and the `extras` (dash aliases) switch
/// (Python `build_font(letters=..., extras=...)`).
#[allow(clippy::too_many_arguments)]
pub fn build_font_ex(
    x: &mut Xpps,
    en_x: &Xpps,
    en_fs: &FontSet,
    ru_x: &Xpps,
    ru_fs: &FontSet,
    fid: u32,
    mode: &str,
    letters: &[u32],
    extras: bool,
    log: &mut dyn FnMut(String),
) -> Result<FontPlan> {
    let src_fid = unlocalised_source(fid);
    let fp = FontPair::new(en_x, en_fs, ru_x, ru_fs, fid, src_fid)?;
    let mut plan = FontPlan::default();
    let en = &fp.en;
    let present: std::collections::HashSet<u32> = en.glyphs.iter().map(|g| g.cp as u32).collect();
    let caps = fp.caps_font;
    let targets: Vec<u32> = if caps { UA_UPPER.to_vec() } else { letters.to_vec() };
    for &cp in &targets {
        if present.contains(&cp) {
            continue;
        }
        if caps && cp == 0x0417 {
            // caps fonts: З is an alias of the digit 3 of the same font (no pixels)
            if let Some(src) = en.find('3' as u32) {
                let mut g = src.clone();
                g.cp = cp as u16;
                g.kern = 0;
                plan.aliases.push((g, src.cp as u32));
                continue;
            }
        }
        if caps && cp == 0x0406 {
            // caps fonts: slab-serif І (new bitmap)
            if let Some(bm) = fp.slab_i()? {
                plan.bitmaps.push(bm);
                continue;
            }
        }
        if caps && fid == 1 && (cp == 0x0419 || cp == 0x0407) {
            // thin caps font 1: slab-serif Й and Ї to match the new І
            let bm = if cp == 0x0419 { fp.serif_short_i()? } else { fp.serif_ji()? };
            if let Some(bm) = bm {
                plan.bitmaps.push(bm);
                continue;
            }
        }
        if let Some(&(_, lat)) = LOOKALIKE.iter().find(|(k, _)| *k == cp) {
            if let Some(src) = en.find(lat) {
                let mut g = src.clone();
                g.cp = cp as u16;
                g.kern = 0;
                plan.aliases.push((g, src.cp as u32));
                continue;
            }
        }
        match fp.bitmap_for(cp)? {
            None => plan.missing.push(cp),
            Some(bm) => plan.bitmaps.push(bm),
        }
    }
    plan.caps_font = caps;
    for &(cp, lat) in EXTRA_ALIAS.iter().filter(|_| extras) {
        if !present.contains(&cp) {
            if let Some(src) = en.find(lat) {
                let mut g = src.clone();
                g.cp = cp as u16;
                g.kern = 0;
                plan.aliases.push((g, src.cp as u32));
            }
        }
    }
    // ---- atlas ----------------------------------------------------------------------------
    let tex = &fp.en_tex;
    let (w, h) = (tex.width(), tex.height());
    let mut new_levels_vis: Option<Vec<Img4>> = None;
    if !plan.bitmaps.is_empty() {
        let gap = native_gap(en);
        let margin = ((gap + 1) / 2) as usize;
        plan.gap = gap;
        let occ = occupancy(en, w, h);
        let mut chosen = mode.to_string();
        let mut pl: Option<Plan> = None;
        if mode == "auto" || mode == "holes" {
            match plan_holes(&occ, &plan.bitmaps, margin) {
                Ok(p) => {
                    pl = Some(p);
                    chosen = "holes".to_string();
                }
                Err(e) => {
                    if mode == "holes" {
                        return Err(xerr!("{}", e));
                    }
                    log(format!("font {}: holes mode impossible ({}) -> expand", fid, e));
                    chosen = "expand".to_string();
                }
            }
        }
        if chosen == "holes" {
            let pl = pl.unwrap();
            let mut vis: Vec<Img4> = fp.en_vis.clone();
            apply_holes(&mut vis, &pl, &plan.bitmaps)?;
            plan.mode = Some("holes".into());
            plan.placement = pl;
            new_levels_vis = Some(vis);
        } else {
            let (pl, extra) = plan_expand(w, h, &plan.bitmaps, margin);
            plan.mode = Some("expand".into());
            plan.placement = pl;
            plan.extra_rows = extra;
            new_levels_vis = Some(expand_levels(&fp.en_vis, w, h, extra, &plan.placement, &plan.bitmaps)?);
        }
    }
    // ---- write texture ---------------------------------------------------------------------
    if let Some(nv) = &new_levels_vis {
        let cur_fs = FontSet::new(x)?;
        let font = cur_fs.font_by_id(fid)?;
        let texture = cur_fs.texture_for(font)?.clone();
        if plan.mode.as_deref() == Some("holes") {
            let mem = memory(nv, &texture.levels_rgba(x)?, w, h);
            texture.set_levels(x, &mem)?;
        } else {
            let h2 = h + plan.extra_rows;
            let old_size = texture.byte_size();
            let mut mem = Vec::new();
            for (k, (lw, lh)) in atlas::mip_dims(w, h2, nv.len()).into_iter().enumerate() {
                let mut img = Img4::zeros(atlas::pad8(lw), atlas::pad8(lh));
                for i in 0..lh {
                    let vr = lh - 1 - i;
                    img.d[i * img.w * 4..i * img.w * 4 + lw * 4].copy_from_slice(&nv[k].d[vr * lw * 4..(vr + 1) * lw * 4]);
                }
                mem.push(img);
            }
            let data = atlas::encode_chain(&mem, w, h2)?;
            x.replace_bytes(texture.base(), old_size, &data)?;
            let cur_fs = FontSet::new(x)?;
            let font = cur_fs.font_by_id(fid)?;
            let texture = cur_fs.texture_for(font)?;
            let t = texture.t_off;
            let w2 = x.u32(t + 8);
            let w2 = (w2 & !(0x3FFFu32 << 14)) | ((((h2 - 1) as u32) & 0x3FFF) << 14);
            x.set_u32(t + 8, w2);
            let fbase = font.base;
            let uv0 = (1.0f64 / w as f64) as f32;
            let uv1 = (1.0f64 / h2 as f64) as f32;
            x.data[fbase + 0x50..fbase + 0x54].copy_from_slice(&uv0.to_le_bytes());
            x.data[fbase + 0x54..fbase + 0x58].copy_from_slice(&uv1.to_le_bytes());
        }
    }
    // ---- glyph records -----------------------------------------------------------------------
    let mut records: Vec<(Glyph, Option<u32>)> = plan.aliases.iter().map(|(g, s)| (g.clone(), Some(*s))).collect();
    for bm in &plan.bitmaps {
        let p = plan.placement.iter().find(|(cp, _)| *cp == bm.cp).map(|(_, p)| *p).expect("placement");
        let mut chan = [0u8; 4];
        chan[p.c] = 0xFF;
        records.push((
            Glyph {
                cp: bm.cp as u16,
                x: u16_of(p.x as i64, "x", bm.cp)?,
                y: u16_of(p.y as i64, "y", bm.cp)?,
                w: u16_of(bm.w() as i64, "w", bm.cp)?,
                h: u16_of(bm.h() as i64, "h", bm.cp)?,
                xoff: i16::try_from(bm.xoff).map_err(|_| xerr!("U+{:04X}: xoff {} out of range", bm.cp, bm.xoff))?,
                yoff: u16_of(bm.yoff, "yoff", bm.cp)?,
                adv: u16_of(bm.adv, "adv", bm.cp)?,
                chan,
                f20: 0,
                kern: 0,
            },
            None,
        ));
    }
    if plan.caps_font {
        for (&up, &lo) in UA_UPPER.iter().zip(UA_LOWER.iter()) {
            if present.contains(&lo) {
                continue;
            }
            let mut g0 = if present.contains(&up) {
                en.find(up).unwrap().clone()
            } else {
                records
                    .iter()
                    .find(|(g, _)| g.cp as u32 == up)
                    .map(|(g, _)| g.clone())
                    .ok_or_else(|| xerr!("caps font {}: uppercase U+{:04X} missing", fid, up))?
            };
            g0.cp = lo as u16;
            g0.kern = 0;
            records.push((g0, Some(up)));
        }
    }
    records.sort_by_key(|(g, _)| g.cp); // stable
    for (mut g, src_cp) in records {
        let cur_fs = FontSet::new(x)?;
        let mut f = cur_fs.font_by_id(fid)?.clone();
        if let Some(s) = src_cp {
            if f.find(s).is_none() {
                return Err(xerr!("alias source U+{:04X} missing", s));
            }
            g.kern = 0; // new letters carry no kerning pairs
        }
        f.insert_glyph(x, g)?;
    }
    Ok(plan)
}
