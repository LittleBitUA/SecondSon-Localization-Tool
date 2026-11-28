//! Font tables, glyph records and font textures.  Port of `secondson/fonts.py`.

use crate::atlas::{self, Img4};
use crate::error::Result;
use crate::xerr;
use crate::xpps::{rd_u16, rd_u32, rd_u64, wr_u32, Xpps, TYPE_FONT, TYPE_TEXTURE};

pub const GLYPH_SIZE: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Glyph {
    pub cp: u16,
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
    pub xoff: i16,
    pub yoff: u16,
    pub adv: u16,
    pub chan: [u8; 4],
    pub f20: u32,
    pub kern: u64,
}

impl Glyph {
    pub fn unpack(raw: &[u8]) -> Glyph {
        Glyph {
            cp: rd_u16(raw, 0),
            x: rd_u16(raw, 2),
            y: rd_u16(raw, 4),
            w: rd_u16(raw, 6),
            h: rd_u16(raw, 8),
            xoff: rd_u16(raw, 10) as i16,
            yoff: rd_u16(raw, 12),
            adv: rd_u16(raw, 14),
            chan: [raw[16], raw[17], raw[18], raw[19]],
            f20: rd_u32(raw, 20),
            kern: rd_u64(raw, 24),
        }
    }

    pub fn pack(&self) -> [u8; GLYPH_SIZE] {
        let mut o = [0u8; GLYPH_SIZE];
        o[0..2].copy_from_slice(&self.cp.to_le_bytes());
        o[2..4].copy_from_slice(&self.x.to_le_bytes());
        o[4..6].copy_from_slice(&self.y.to_le_bytes());
        o[6..8].copy_from_slice(&self.w.to_le_bytes());
        o[8..10].copy_from_slice(&self.h.to_le_bytes());
        o[10..12].copy_from_slice(&self.xoff.to_le_bytes());
        o[12..14].copy_from_slice(&self.yoff.to_le_bytes());
        o[14..16].copy_from_slice(&self.adv.to_le_bytes());
        o[16..20].copy_from_slice(&self.chan);
        o[20..24].copy_from_slice(&self.f20.to_le_bytes());
        o[24..32].copy_from_slice(&self.kern.to_le_bytes());
        o
    }

    /// 0..3 (R,G,B,A) or -1 if no channel is flagged.
    pub fn channel(&self) -> i32 {
        for (i, &b) in self.chan.iter().enumerate() {
            if b == 0xFF {
                return i as i32;
            }
        }
        -1
    }
}

#[derive(Clone, Debug)]
pub struct Texture {
    /// data offset of the 0x60-byte object
    pub obj: usize,
    pub t_off: usize,
    pub words: [u32; 8],
    pub hash: u64,
}

impl Texture {
    pub fn new(x: &Xpps, obj: usize) -> Result<Texture> {
        let t_off = obj + 0x28;
        if t_off + 32 > x.data.len() || obj + 0x50 > x.data.len() {
            return Err(xerr!("texture object beyond data"));
        }
        let mut words = [0u32; 8];
        for (i, w) in words.iter_mut().enumerate() {
            *w = rd_u32(&x.data, t_off + 4 * i);
        }
        Ok(Texture { obj, t_off, words, hash: rd_u64(&x.data, obj + 0x48) })
    }
    pub fn base(&self) -> usize {
        self.words[0] as usize
    }
    pub fn width(&self) -> usize {
        (self.words[2] & 0x3FFF) as usize + 1
    }
    pub fn height(&self) -> usize {
        ((self.words[2] >> 14) & 0x3FFF) as usize + 1
    }
    pub fn levels(&self) -> usize {
        ((self.words[3] >> 16) & 0xF) as usize + 1
    }
    pub fn tiling_index(&self) -> u32 {
        (self.words[3] >> 20) & 0x1F
    }
    pub fn data_format(&self) -> u32 {
        (self.words[1] >> 20) & 0x3F
    }
    pub fn num_format(&self) -> u32 {
        (self.words[1] >> 26) & 0xF
    }
    pub fn byte_size(&self) -> usize {
        atlas::chain_bytes(self.width(), self.height(), self.levels())
    }
    pub fn check_supported(&self) -> Result<()> {
        if self.data_format() != 10 || self.num_format() != 0 || self.tiling_index() != 13 {
            return Err(xerr!(
                "unsupported texture format dfmt={} nfmt={} tile={}",
                self.data_format(),
                self.num_format(),
                self.tiling_index()
            ));
        }
        Ok(())
    }
    pub fn raw<'a>(&self, x: &'a Xpps) -> Result<&'a [u8]> {
        let (b, n) = (self.base(), self.byte_size());
        if b + n > x.data.len() {
            return Err(xerr!("texture pixels beyond data"));
        }
        Ok(&x.data[b..b + n])
    }
    pub fn levels_rgba(&self, x: &Xpps) -> Result<Vec<Img4>> {
        self.check_supported()?;
        atlas::decode_chain(self.raw(x)?, self.width(), self.height(), self.levels())
    }
    pub fn set_levels(&self, x: &mut Xpps, imgs: &[Img4]) -> Result<()> {
        let b = atlas::encode_chain(imgs, self.width(), self.height())?;
        if b.len() != self.byte_size() {
            return Err(xerr!("re-encoded atlas has wrong size"));
        }
        let base = self.base();
        x.data[base..base + b.len()].copy_from_slice(&b);
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct Font {
    /// data offset of the font table
    pub base: usize,
    pub id: u32,
    pub name_hash: u64,
    pub tex_hash: u64,
    pub line_height: u16,
    pub unk36: u16,
    pub scale: f32,
    pub uv_scale: (f32, f32),
    pub glyph_ptr: usize,
    pub count: u32,
    pub glyphs: Vec<Glyph>,
}

impl Font {
    pub fn new(x: &Xpps, base: usize) -> Result<Font> {
        if base + 0x58 > x.data.len() {
            return Err(xerr!("font table beyond data"));
        }
        let d = &x.data;
        let glyph_ptr = rd_u64(d, base + 0x38) as usize;
        let count = rd_u32(d, base + 0x40);
        if glyph_ptr != base + 0x58 {
            return Err(xerr!("font {:#x}: glyph array not directly after header", base));
        }
        if glyph_ptr + GLYPH_SIZE * count as usize > d.len() {
            return Err(xerr!("font {:#x}: glyph array beyond data", base));
        }
        let glyphs = (0..count as usize)
            .map(|i| Glyph::unpack(&d[glyph_ptr + GLYPH_SIZE * i..glyph_ptr + GLYPH_SIZE * (i + 1)]))
            .collect();
        Ok(Font {
            base,
            id: rd_u32(d, base + 0x20),
            name_hash: rd_u64(d, base + 0x18),
            tex_hash: rd_u64(d, base + 0x28),
            line_height: rd_u16(d, base + 0x34),
            unk36: rd_u16(d, base + 0x36),
            scale: f32::from_le_bytes([d[base + 0x30], d[base + 0x31], d[base + 0x32], d[base + 0x33]]),
            uv_scale: (
                f32::from_le_bytes([d[base + 0x50], d[base + 0x51], d[base + 0x52], d[base + 0x53]]),
                f32::from_le_bytes([d[base + 0x54], d[base + 0x55], d[base + 0x56], d[base + 0x57]]),
            ),
            glyph_ptr,
            count,
            glyphs,
        })
    }

    pub fn find(&self, cp: u32) -> Option<&Glyph> {
        self.glyphs.iter().find(|g| g.cp as u32 == cp)
    }

    pub fn index_of(&self, cp: u32) -> i64 {
        self.glyphs.iter().position(|g| g.cp as u32 == cp).map_or(-1, |i| i as i64)
    }

    pub fn sorted_insert_index(&self, cp: u16) -> usize {
        let mut i = 0;
        while i < self.glyphs.len() && self.glyphs[i].cp < cp {
            i += 1;
        }
        i
    }

    /// Insert `glyph` keeping the array sorted; every file offset is fixed up.
    pub fn insert_glyph(&mut self, x: &mut Xpps, glyph: Glyph) -> Result<usize> {
        if self.find(glyph.cp as u32).is_some() {
            return Err(xerr!("U+{:04X} already present in font {}", glyph.cp, self.id));
        }
        let idx = self.sorted_insert_index(glyph.cp);
        let at = self.glyph_ptr + GLYPH_SIZE * idx;
        // the glyph-array pointer (== at when idx == 0) must stay on the array start
        x.insert_bytes(at, &glyph.pack(), idx != 0)?;
        if glyph.kern != 0 {
            x.knli.ptr_slots.push(at + 0x18);
        }
        self.glyphs.insert(idx, glyph);
        self.count += 1;
        wr_u32(&mut x.data, self.base + 0x40, self.count);
        Ok(idx)
    }
}

#[derive(Clone, Debug)]
pub struct FontSet {
    pub textures: Vec<Texture>,
    pub fonts: Vec<Font>,
}

impl FontSet {
    pub fn new(x: &Xpps) -> Result<FontSet> {
        let mut textures = Vec::new();
        let mut fonts = Vec::new();
        for (off, h) in &x.knli.dic {
            if *h == TYPE_TEXTURE {
                textures.push(Texture::new(x, *off as usize - 0x20)?);
            }
        }
        for (off, h) in &x.knli.dic {
            if *h == TYPE_FONT {
                fonts.push(Font::new(x, *off as usize - 0x10)?);
            }
        }
        Ok(FontSet { textures, fonts })
    }

    pub fn texture_for(&self, font: &Font) -> Result<&Texture> {
        self.textures
            .iter()
            .find(|t| t.hash == font.tex_hash)
            .ok_or_else(|| xerr!("no texture for font {}", font.id))
    }

    pub fn font_by_id(&self, fid: u32) -> Result<&Font> {
        self.fonts.iter().find(|f| f.id == fid).ok_or_else(|| xerr!("font id {} not found", fid))
    }
}
