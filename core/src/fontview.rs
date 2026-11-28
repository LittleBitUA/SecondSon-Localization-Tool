//! Read-only font inspection for the GUI: font list, glyph table, atlas pixels and a dependency-free
//! PNG writer.  (No Python counterpart: the old Tk GUI drew the atlas with PIL.)

use crate::atlas;
use crate::error::Result;
use crate::fonts::FontSet;
use crate::uabuild;
use crate::xerr;
use crate::xpps::Xpps;
use serde::Serialize;
use std::path::Path;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FontInfo {
    pub id: u32,
    pub line_height: u32,
    pub glyph_count: u32,
    pub atlas_width: u32,
    pub atlas_height: u32,
    pub mips: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlyphInfo {
    pub cp: u32,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub xoff: i32,
    pub yoff: u32,
    pub adv: u32,
    /// 0..3 = R,G,B,A; -1 = none
    pub channel: i32,
    pub has_kern: bool,
}

/// RGBA pixels in visual (top-down) orientation; true size of the requested mip level.
#[derive(Clone, Debug)]
pub struct AtlasImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn list_fonts(path: &Path) -> Result<Vec<FontInfo>> {
    let x = Xpps::load(path)?;
    let fs = FontSet::new(&x)?;
    let mut out = Vec::new();
    for f in &fs.fonts {
        let t = fs.texture_for(f)?;
        out.push(FontInfo {
            id: f.id,
            line_height: f.line_height as u32,
            glyph_count: f.count,
            atlas_width: t.width() as u32,
            atlas_height: t.height() as u32,
            mips: t.levels() as u32,
        });
    }
    Ok(out)
}

pub fn font_glyphs(path: &Path, font_id: u32) -> Result<Vec<GlyphInfo>> {
    let x = Xpps::load(path)?;
    let fs = FontSet::new(&x)?;
    let f = fs.font_by_id(font_id)?;
    Ok(f.glyphs
        .iter()
        .map(|g| GlyphInfo {
            cp: g.cp as u32,
            x: g.x as u32,
            y: g.y as u32,
            w: g.w as u32,
            h: g.h as u32,
            xoff: g.xoff as i32,
            yoff: g.yoff as u32,
            adv: g.adv as u32,
            channel: g.channel(),
            has_kern: g.kern != 0,
        })
        .collect())
}

pub fn font_atlas_rgba(path: &Path, font_id: u32, mip: u32) -> Result<AtlasImage> {
    let x = Xpps::load(path)?;
    let fs = FontSet::new(&x)?;
    let f = fs.font_by_id(font_id)?;
    let t = fs.texture_for(f)?;
    let levels = t.levels_rgba(&x)?;
    let vis = uabuild::visual(&levels, t.width(), t.height());
    let m = (mip as usize).min(vis.len().saturating_sub(1));
    let img = vis.into_iter().nth(m).ok_or_else(|| xerr!("no mip level"))?;
    debug_assert_eq!(atlas::mip_dims(t.width(), t.height(), t.levels())[m], (img.w, img.h));
    Ok(AtlasImage { width: img.w as u32, height: img.h as u32, rgba: img.d })
}

// ---------------------------------------------------------------------------------------------
// PNG
// ---------------------------------------------------------------------------------------------

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for n in 0..256u32 {
        let mut c = n;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        table[n as usize] = c;
    }
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c = table[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &d in data {
        a = (a + d as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
}

/// Encode as PNG (stored/uncompressed deflate blocks, so no compression crate is needed).
/// `channel = Some(0..=3)` -> 8-bit greyscale of that channel; `None` -> RGB (alpha dropped).
pub fn atlas_to_png_bytes(img: &AtlasImage, channel: Option<u8>) -> Vec<u8> {
    let (w, h) = (img.width as usize, img.height as usize);
    let (color_type, bpp) = if channel.is_some() { (0u8, 1usize) } else { (2u8, 3usize) };
    let mut raw = Vec::with_capacity((w * bpp + 1) * h);
    for y in 0..h {
        raw.push(0); // filter: none
        for x in 0..w {
            let p = &img.rgba[(y * w + x) * 4..(y * w + x) * 4 + 4];
            match channel {
                Some(c) => raw.push(p[(c as usize).min(3)]),
                None => raw.extend_from_slice(&p[..3]),
            }
        }
    }
    let mut z = vec![0x78, 0x01];
    let mut i = 0;
    while i < raw.len() {
        let n = (raw.len() - i).min(65535);
        let last = i + n >= raw.len();
        z.push(if last { 1 } else { 0 });
        z.extend_from_slice(&(n as u16).to_le_bytes());
        z.extend_from_slice(&(!(n as u16)).to_le_bytes());
        z.extend_from_slice(&raw[i..i + n]);
        i += n;
    }
    if raw.is_empty() {
        z.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, color_type, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_has_valid_structure_and_checksums() {
        let img = AtlasImage { width: 3, height: 2, rgba: (0..24).map(|v| v as u8).collect() };
        let p = atlas_to_png_bytes(&img, None);
        assert_eq!(&p[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        // walk chunks and verify every CRC
        let mut i = 8;
        let mut kinds = vec![];
        while i < p.len() {
            let n = u32::from_be_bytes([p[i], p[i + 1], p[i + 2], p[i + 3]]) as usize;
            let body = &p[i + 4..i + 8 + n];
            let crc = u32::from_be_bytes([p[i + 8 + n], p[i + 9 + n], p[i + 10 + n], p[i + 11 + n]]);
            assert_eq!(crc32(body), crc);
            kinds.push(String::from_utf8_lossy(&body[..4]).to_string());
            i += 12 + n;
        }
        assert_eq!(kinds, vec!["IHDR", "IDAT", "IEND"]);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }
}
