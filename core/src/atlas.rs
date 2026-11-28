//! GPU texture helpers for the font atlases (GCN `Thin_1dThin` RGBA8, 8x8 micro tiles with Morton
//! order inside a tile, mip chain with every level padded to 8x8).  Port of `secondson/atlas.py`.

use crate::error::Result;
use crate::xerr;

pub const TILE: usize = 8;

/// RGBA8 image, row-major, `d[(y*w + x)*4 + c]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Img4 {
    pub w: usize,
    pub h: usize,
    pub d: Vec<u8>,
}

impl Img4 {
    pub fn zeros(w: usize, h: usize) -> Img4 {
        Img4 { w, h, d: vec![0; w * h * 4] }
    }
    #[inline]
    pub fn get(&self, y: usize, x: usize, c: usize) -> u8 {
        self.d[(y * self.w + x) * 4 + c]
    }
    #[inline]
    pub fn set(&mut self, y: usize, x: usize, c: usize, v: u8) {
        self.d[(y * self.w + x) * 4 + c] = v;
    }
}

fn morton(i: usize) -> (usize, usize) {
    let x = (i & 1) | (((i >> 2) & 1) << 1) | (((i >> 4) & 1) << 2);
    let y = ((i >> 1) & 1) | (((i >> 3) & 1) << 1) | (((i >> 5) & 1) << 2);
    (x, y)
}

pub fn pad8(v: usize) -> usize {
    (v + 7) & !7
}

pub fn mip_dims(mut w: usize, mut h: usize, levels: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for _ in 0..levels {
        out.push((w, h));
        w = std::cmp::max(1, w >> 1);
        h = std::cmp::max(1, h >> 1);
    }
    out
}

pub fn level_size(w: usize, h: usize, bpp: usize) -> usize {
    pad8(w) * pad8(h) * bpp
}

/// `[(offset, w, h, size)]` for each mip level, relative to the texture start.
pub fn chain_layout(w: usize, h: usize, levels: usize) -> Vec<(usize, usize, usize, usize)> {
    let mut res = Vec::new();
    let mut off = 0;
    for (lw, lh) in mip_dims(w, h, levels) {
        let sz = level_size(lw, lh, 4);
        res.push((off, lw, lh, sz));
        off += sz;
    }
    res
}

pub fn chain_bytes(w: usize, h: usize, levels: usize) -> usize {
    let lay = chain_layout(w, h, levels);
    let l = lay.last().unwrap();
    l.0 + l.3
}

/// Bytes of one padded 1dThin level -> image of size (pad8(w), pad8(h)).
pub fn detile_level(buf: &[u8], w: usize, h: usize) -> Result<Img4> {
    let (pw, ph) = (pad8(w), pad8(h));
    let (tx, ty) = (pw / TILE, ph / TILE);
    if buf.len() < pw * ph * 4 {
        return Err(xerr!("texture level truncated"));
    }
    let mut out = Img4::zeros(pw, ph);
    for t_y in 0..ty {
        for t_x in 0..tx {
            let tile = (t_y * tx + t_x) * 256;
            for i in 0..64 {
                let (mx, my) = morton(i);
                let (y, x) = (t_y * TILE + my, t_x * TILE + mx);
                let s = tile + i * 4;
                let o = (y * pw + x) * 4;
                out.d[o..o + 4].copy_from_slice(&buf[s..s + 4]);
            }
        }
    }
    Ok(out)
}

/// Inverse of [`detile_level`]; `img` has size (pad8(w), pad8(h)).
pub fn tile_level(img: &Img4, w: usize, h: usize) -> Result<Vec<u8>> {
    let (pw, ph) = (pad8(w), pad8(h));
    if img.w != pw || img.h != ph {
        return Err(xerr!("tile_level: image is {}x{}, expected {}x{}", img.w, img.h, pw, ph));
    }
    let (tx, ty) = (pw / TILE, ph / TILE);
    let mut out = vec![0u8; pw * ph * 4];
    for t_y in 0..ty {
        for t_x in 0..tx {
            let tile = (t_y * tx + t_x) * 256;
            for i in 0..64 {
                let (mx, my) = morton(i);
                let (y, x) = (t_y * TILE + my, t_x * TILE + mx);
                let o = (y * pw + x) * 4;
                out[tile + i * 4..tile + i * 4 + 4].copy_from_slice(&img.d[o..o + 4]);
            }
        }
    }
    Ok(out)
}

pub fn decode_chain(buf: &[u8], w: usize, h: usize, levels: usize) -> Result<Vec<Img4>> {
    let mut out = Vec::new();
    for (off, lw, lh, sz) in chain_layout(w, h, levels) {
        if buf.len() < off + sz {
            return Err(xerr!("texture chain truncated"));
        }
        out.push(detile_level(&buf[off..off + sz], lw, lh)?);
    }
    Ok(out)
}

pub fn encode_chain(levels_img: &[Img4], w: usize, h: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for (img, (_off, lw, lh, sz)) in levels_img.iter().zip(chain_layout(w, h, levels_img.len())) {
        let b = tile_level(img, lw, lh)?;
        if b.len() != sz {
            return Err(xerr!("encode_chain: level size mismatch"));
        }
        out.extend_from_slice(&b);
    }
    Ok(out)
}
