//! Container model for `.xpps` resource files (KCAP + KNLI).  Port of `secondson/xpps.py`.

use crate::error::{CoreError, Result};
use crate::xerr;
use sha2::{Digest, Sha256};
use std::path::Path;

pub const HDR_SIZE: usize = 0x98;
pub const PAGE_BYTES: usize = 0x20000; // 0x8000 u16 units * 4 bytes
pub const KNLI_MAGIC: &[u8; 4] = b"KNLI";
pub const DIC_TAG: u32 = 0x43494420;
pub const END_TAG: u32 = 0x454E4420;

pub const TYPE_TEXTURE: u64 = 0xEE8B65DE084738C4;
pub const TYPE_FONT: u64 = 0x70AFB83EAAD27A6C;
pub const TYPE_TEXT: u64 = 0x5D4A6CB5C2B9BF74;

pub fn sha256_hex(b: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(b);
    let d = h.finalize();
    let mut s = String::with_capacity(64);
    for x in d.iter() {
        s.push_str(&format!("{:02x}", x));
    }
    s
}

// ---- little endian helpers ---------------------------------------------------------------
#[inline]
pub fn rd_u16(d: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([d[o], d[o + 1]])
}
#[inline]
pub fn rd_u32(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}
#[inline]
pub fn rd_u64(d: &[u8], o: usize) -> u64 {
    let mut b = [0u8; 8];
    b.copy_from_slice(&d[o..o + 8]);
    u64::from_le_bytes(b)
}
#[inline]
pub fn wr_u32(d: &mut [u8], o: usize, v: u32) {
    d[o..o + 4].copy_from_slice(&v.to_le_bytes());
}
#[inline]
pub fn wr_u64(d: &mut [u8], o: usize, v: u64) {
    d[o..o + 8].copy_from_slice(&v.to_le_bytes());
}

fn chk(raw: &[u8], need: usize, what: &str) -> Result<()> {
    if raw.len() < need {
        Err(xerr!("truncated {}", what))
    } else {
        Ok(())
    }
}

// ---- Segment / Block ---------------------------------------------------------------------
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub a: u64,
    pub flags: u32,
    pub size: u32,
    pub offset: u64,
    pub c: u64,
    pub b: u64,
}

impl Segment {
    pub fn unpack(raw: &[u8]) -> Segment {
        Segment {
            a: rd_u64(raw, 0),
            flags: rd_u32(raw, 8),
            size: rd_u32(raw, 12),
            offset: rd_u64(raw, 16),
            c: rd_u64(raw, 24),
            b: rd_u64(raw, 32),
        }
    }
    pub fn pack(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.a.to_le_bytes());
        out.extend_from_slice(&self.flags.to_le_bytes());
        out.extend_from_slice(&self.size.to_le_bytes());
        out.extend_from_slice(&self.offset.to_le_bytes());
        out.extend_from_slice(&self.c.to_le_bytes());
        out.extend_from_slice(&self.b.to_le_bytes());
    }
    pub fn end(&self) -> u64 {
        self.offset + self.size as u64
    }
    pub fn repr(&self) -> String {
        format!(
            "Segment(a={} flags={:#x} size={:#x} off={:#x} c={} b={})",
            self.a, self.flags, self.size, self.offset, self.c, self.b
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub flags: u32,
    pub size: u32,
    pub offset: u32,
}

impl Block {
    pub fn pack(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.flags.to_le_bytes());
        out.extend_from_slice(&self.size.to_le_bytes());
        out.extend_from_slice(&self.offset.to_le_bytes());
    }
    pub fn repr(&self) -> String {
        format!("Block(flags={:#x} size={:#x} off={:#x})", self.flags, self.size, self.offset)
    }
}

// ---- KNLI --------------------------------------------------------------------------------
fn decode_stream(u16s: &[u16]) -> Result<Vec<usize>> {
    let mut slots = Vec::new();
    let mut page: Option<usize> = None;
    for &v in u16s {
        if v & 0xC000 == 0xC000 {
            page = Some((v & 0x3FFF) as usize);
        } else {
            match page {
                None => return Err(xerr!("KNLI stream value before page marker")),
                Some(p) => slots.push(p * PAGE_BYTES + v as usize * 4),
            }
        }
    }
    Ok(slots)
}

fn encode_stream(slots: &[usize]) -> Result<Vec<u16>> {
    let mut out = Vec::new();
    let mut page: Option<usize> = None;
    let mut prev: Option<usize> = None;
    let mut sorted: Vec<usize> = slots.to_vec();
    sorted.sort_unstable();
    for s in sorted {
        if prev == Some(s) {
            return Err(xerr!("duplicate KNLI slot {:#x}", s));
        }
        prev = Some(s);
        if s % 4 != 0 {
            return Err(xerr!("KNLI slot {:#x} not 4-aligned", s));
        }
        let p = s / PAGE_BYTES;
        if page != Some(p) {
            out.push(0xC000 | p as u16);
            page = Some(p);
        }
        out.push(((s % PAGE_BYTES) / 4) as u16);
    }
    Ok(out)
}

#[derive(Clone, Debug)]
pub struct Knli {
    pub version: u32,
    pub hdr_extra: Vec<u32>,
    pub ptr_slots: Vec<usize>,
    pub u32_slots: Vec<usize>,
    /// `[payload_offset, type_hash]`
    pub dic: Vec<(u64, u64)>,
    pub dic_count_field: u64,
    pub pad_before_dic: usize,
}

impl Knli {
    pub fn parse(raw: &[u8]) -> Result<Knli> {
        chk(raw, 0x14, "KNLI")?;
        if &raw[..4] != KNLI_MAGIC {
            return Err(xerr!("KNLI magic missing"));
        }
        let size = rd_u32(raw, 4) as usize;
        let ver = rd_u32(raw, 8);
        let z = rd_u32(raw, 12);
        let cnt = rd_u32(raw, 16) as usize;
        if z != 0 {
            return Err(xerr!("KNLI header word 3 != 0"));
        }
        let (hdr_extra, start) = if ver == 2 {
            chk(raw, 0x1C, "KNLI")?;
            (vec![rd_u32(raw, 0x14), rd_u32(raw, 0x18)], 0x1Cusize)
        } else if ver == 1 {
            (vec![], 0x14usize)
        } else {
            return Err(xerr!("unsupported KNLI version {}", ver));
        };
        let dic_start = size + 8;
        if dic_start + 16 > raw.len() || rd_u32(raw, dic_start) != DIC_TAG {
            return Err(xerr!("DIC tag not at KNLI.size+8"));
        }
        if dic_start < start {
            return Err(xerr!("KNLI size field inconsistent"));
        }
        let n_all = (dic_start - start) / 2;
        let u: Vec<u16> = (0..n_all).map(|i| rd_u16(raw, start + 2 * i)).collect();
        if cnt > u.len() {
            return Err(xerr!("KNLI stream count beyond header"));
        }
        let l1 = &u[..cnt];
        let mut rest: Vec<u16> = u[cnt..].to_vec();
        let mut pad = 0;
        while !rest.is_empty() && *rest.last().unwrap() == 0 && pad < 4 {
            rest.pop();
            pad += 1;
        }
        let ptr_slots = decode_stream(l1)?;
        let u32_slots = if rest.is_empty() { vec![] } else { decode_stream(&rest)? };
        let pad_before_dic = dic_start - (start + 2 * (l1.len() + rest.len()));
        let nbytes = rd_u32(raw, dic_start + 4) as u64;
        let count = rd_u64(raw, dic_start + 8);
        let mut pos = dic_start + 16;
        let mut dic = Vec::new();
        if (count as usize).checked_mul(16).map_or(true, |b| pos + b + 8 > raw.len()) {
            return Err(xerr!("DIC table beyond KNLI block"));
        }
        for _ in 0..count {
            dic.push((rd_u64(raw, pos), rd_u64(raw, pos + 8)));
            pos += 16;
        }
        let end_tag = rd_u32(raw, pos);
        let end_z = rd_u32(raw, pos + 4);
        if end_tag != END_TAG || end_z != 0 {
            return Err(xerr!("DIC END tag missing"));
        }
        pos += 8;
        if nbytes != count * 16 + 8 {
            return Err(xerr!("DIC size field mismatch"));
        }
        if pos != raw.len() {
            return Err(xerr!("trailing bytes after DIC ({})", raw.len() - pos));
        }
        Ok(Knli {
            version: ver,
            hdr_extra,
            ptr_slots,
            u32_slots,
            dic,
            dic_count_field: count,
            pad_before_dic,
        })
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let l1 = encode_stream(&self.ptr_slots)?;
        let l2 = if self.u32_slots.is_empty() { vec![] } else { encode_stream(&self.u32_slots)? };
        let mut head: Vec<u8> = Vec::new();
        head.extend_from_slice(b"KNLI");
        head.extend_from_slice(&[0; 4]); // size patched below
        head.extend_from_slice(&self.version.to_le_bytes());
        head.extend_from_slice(&0u32.to_le_bytes());
        head.extend_from_slice(&(l1.len() as u32).to_le_bytes());
        if self.version == 2 {
            for v in &self.hdr_extra {
                head.extend_from_slice(&v.to_le_bytes());
            }
        }
        let body_len = 2 * (l1.len() + l2.len());
        let stream_end = head.len() + body_len;
        let mut pad = (8 - stream_end % 8) % 8;
        if pad == 0 && self.pad_before_dic != 0 {
            pad = if self.pad_before_dic >= 8 { 8 } else { 0 };
        }
        let dic_start = stream_end + pad;
        let size = dic_start - 8;
        head[4..8].copy_from_slice(&(size as u32).to_le_bytes());
        let mut out = head;
        for v in l1.iter().chain(l2.iter()) {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend(std::iter::repeat(0u8).take(pad));
        out.extend_from_slice(&DIC_TAG.to_le_bytes());
        out.extend_from_slice(&((self.dic.len() * 16 + 8) as u32).to_le_bytes());
        out.extend_from_slice(&(self.dic.len() as u64).to_le_bytes());
        for (off, h) in &self.dic {
            out.extend_from_slice(&off.to_le_bytes());
            out.extend_from_slice(&h.to_le_bytes());
        }
        out.extend_from_slice(&END_TAG.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        Ok(out)
    }
}

// ---- offset map over the edit log ---------------------------------------------------------
/// Edit log entry: `(at, n, shift_equal)`; `n < 0` = deletion of `-n` bytes.
pub type Edit = (usize, i64, bool);

/// Piece-wise linear representation of the composition of all logged edits (equivalent to calling
/// `Xpps::map_offset` for every offset, but in O(pieces) instead of O(edits) per query).
#[derive(Clone, Debug)]
pub struct OffsetMap {
    /// `(orig_lo, orig_hi, shift)` sorted, new = orig + shift
    pieces: Vec<(i64, i64, i64)>,
}

impl OffsetMap {
    pub fn from_edits(edits: &[Edit]) -> OffsetMap {
        let mut pieces: Vec<(i64, i64, i64)> = vec![(0, i64::MAX / 4, 0)];
        for &(at, n, se) in edits {
            let at = at as i64;
            let mut out: Vec<(i64, i64, i64)> = Vec::with_capacity(pieces.len() + 2);
            if n >= 0 {
                // offsets >= t move by n
                let t = if se { at } else { at + 1 };
                for &(lo, hi, sh) in &pieces {
                    let (nlo, nhi) = (lo + sh, hi + sh);
                    if nhi <= t {
                        out.push((lo, hi, sh));
                    } else if nlo >= t {
                        out.push((lo, hi, sh + n));
                    } else {
                        let cut = t - sh; // orig offset where moving starts
                        out.push((lo, cut, sh));
                        out.push((cut, hi, sh + n));
                    }
                }
            } else {
                let d = -n;
                for &(lo, hi, sh) in &pieces {
                    let (nlo, nhi) = (lo + sh, hi + sh);
                    if nhi <= at {
                        out.push((lo, hi, sh));
                    } else if nlo >= at + d {
                        out.push((lo, hi, sh - d));
                    } else {
                        // intersects the deleted range
                        if nlo < at {
                            out.push((lo, at - sh, sh));
                        }
                        if nhi > at + d {
                            out.push((at + d - sh, hi, sh - d));
                        }
                    }
                }
            }
            pieces = out;
        }
        OffsetMap { pieces }
    }

    pub fn map(&self, off: u64) -> i64 {
        let o = off.min(i64::MAX as u64 / 8) as i64;
        let idx = self.pieces.partition_point(|p| p.0 <= o);
        if idx == 0 {
            return -1;
        }
        let p = self.pieces[idx - 1];
        if o < p.1 {
            o + p.2
        } else {
            -1
        }
    }
}

// ---- Xpps --------------------------------------------------------------------------------
#[derive(Clone, Debug)]
pub struct Xpps {
    pub hdr: Vec<u8>,
    pub seg_head: [u64; 5],
    pub segments: Vec<Segment>,
    pub seg_tail: [u64; 2],
    pub blocks: Vec<Block>,
    pub root: [u32; 5],
    pub data: Vec<u8>,
    pub knli: Knli,
    pub knli_seg: usize,
    /// structural insertions/deletions applied so far
    pub edits: Vec<Edit>,
}

impl Xpps {
    // header fields
    fn hdr_u32(&self, off: usize) -> u32 {
        rd_u32(&self.hdr, off)
    }
    pub fn kind(&self) -> u16 {
        rd_u16(&self.hdr, 6)
    }
    pub fn data_off(&self) -> u32 {
        self.hdr_u32(0x28)
    }
    pub fn data_size(&self) -> u32 {
        self.hdr_u32(0x2C)
    }
    pub fn guid(&self) -> &[u8] {
        &self.hdr[0x78..0x88]
    }
    pub fn dir_count(&self) -> u32 {
        self.root[2]
    }

    pub fn parse(raw: &[u8]) -> Result<Xpps> {
        chk(raw, HDR_SIZE, "KCAP header")?;
        if &raw[..4] != b"KCAP" {
            return Err(xerr!("not a KCAP file"));
        }
        let hdr = raw[..HDR_SIZE].to_vec();
        let meta_off = rd_u32(&hdr, 0x18) as usize;
        let meta_size = rd_u32(&hdr, 0x1C) as usize;
        let data_off = rd_u32(&hdr, 0x28) as usize;
        let data_size = rd_u32(&hdr, 0x2C) as usize;
        if meta_off != HDR_SIZE || HDR_SIZE + meta_size != data_off {
            return Err(xerr!("meta/data offsets inconsistent"));
        }
        if data_off + data_size != raw.len() {
            return Err(xerr!("file length != data_off + data_size"));
        }
        let meta = &raw[HDR_SIZE..data_off];
        chk(meta, 0x28, "metadata")?;
        let mut seg_head = [0u64; 5];
        for (i, v) in seg_head.iter_mut().enumerate() {
            *v = rd_u64(meta, 8 * i);
        }
        let nseg = seg_head[1] as usize;
        let mut pos = 0x28usize;
        let mut segments = Vec::new();
        if nseg == 0 || pos + nseg * 0x28 + 0x10 + 0x14 > meta.len() {
            return Err(xerr!("segment table beyond metadata"));
        }
        for _ in 0..nseg {
            segments.push(Segment::unpack(&meta[pos..pos + 0x28]));
            pos += 0x28;
        }
        let seg_tail = [rd_u64(meta, pos), rd_u64(meta, pos + 8)];
        pos += 0x10;
        let nblk_bytes = meta.len() - pos - 0x14;
        if nblk_bytes % 12 != 0 {
            return Err(xerr!("block table size not multiple of 12"));
        }
        let mut blocks = Vec::new();
        for i in 0..nblk_bytes / 12 {
            let o = pos + 12 * i;
            blocks.push(Block { flags: rd_u32(meta, o), size: rd_u32(meta, o + 4), offset: rd_u32(meta, o + 8) });
        }
        pos += nblk_bytes;
        let mut root = [0u32; 5];
        for (i, v) in root.iter_mut().enumerate() {
            *v = rd_u32(meta, pos + 4 * i);
        }
        let data = raw[data_off..].to_vec();
        let mut cur = 0u64;
        for s in &segments {
            if s.offset != cur {
                return Err(xerr!("segments do not tile data area"));
            }
            cur = s.end();
        }
        if cur as usize != data.len() {
            return Err(xerr!("segment table does not cover data area"));
        }
        let last = segments.last().unwrap();
        let (lo, hi) = (last.offset as usize, last.end() as usize);
        if hi - lo < 4 || &data[lo..lo + 4] != KNLI_MAGIC {
            return Err(xerr!("last segment is not KNLI"));
        }
        let knli = Knli::parse(&data[lo..hi])?;
        let knli_seg = segments.len() - 1;
        Ok(Xpps { hdr, seg_head, segments, seg_tail, blocks, root, data, knli, knli_seg, edits: Vec::new() })
    }

    pub fn load(path: &Path) -> Result<Xpps> {
        let raw = std::fs::read(path).map_err(|e| CoreError::io(path, e))?;
        Xpps::parse(&raw)
    }

    fn meta_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for v in &self.seg_head {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for s in &self.segments {
            s.pack(&mut out);
        }
        for v in &self.seg_tail {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for b in &self.blocks {
            b.pack(&mut out);
        }
        for v in &self.root {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out
    }

    /// Serialise.  The KNLI block is always re-encoded from its decoded form (and segment, block
    /// and header sizes are synchronised first).
    pub fn to_bytes(&mut self) -> Result<Vec<u8>> {
        self.sync_layout()?;
        let meta = self.meta_bytes();
        let mut hdr = self.hdr.clone();
        wr_u32(&mut hdr, 0x1C, meta.len() as u32);
        wr_u32(&mut hdr, 0x28, (HDR_SIZE + meta.len()) as u32);
        wr_u32(&mut hdr, 0x2C, self.data.len() as u32);
        let mut out = hdr;
        out.extend_from_slice(&meta);
        out.extend_from_slice(&self.data);
        Ok(out)
    }

    // raw data helpers
    #[inline]
    pub fn q(&self, off: usize) -> u64 {
        rd_u64(&self.data, off)
    }
    #[inline]
    pub fn u32(&self, off: usize) -> u32 {
        rd_u32(&self.data, off)
    }
    #[inline]
    pub fn u16(&self, off: usize) -> u16 {
        rd_u16(&self.data, off)
    }
    pub fn set_q(&mut self, off: usize, v: u64) {
        wr_u64(&mut self.data, off, v)
    }
    pub fn set_u32(&mut self, off: usize, v: u32) {
        wr_u32(&mut self.data, off, v)
    }

    pub fn segment_of(&self, off: u64) -> i64 {
        for (i, s) in self.segments.iter().enumerate() {
            if s.offset <= off && off < s.end() {
                return i as i64;
            }
        }
        -1
    }

    /// Root directory: `u32 n` at data+0, then `n` 8-byte pointers at data+8.
    pub fn directory(&self) -> Vec<u64> {
        let n = self.u32(0) as usize;
        (0..n).map(|i| self.q(8 + 8 * i)).collect()
    }

    // ---- structural editing -----------------------------------------------------------------
    /// Insert `payload` at data offset `at` (inside non-KNLI segments) and repair every offset the
    /// file is known to contain (see Python docs).  Pointers whose value equals `at` move with the
    /// following object when `shift_equal`.
    pub fn insert_bytes(&mut self, at: usize, payload: &[u8], shift_equal: bool) -> Result<()> {
        let n = payload.len();
        if n == 0 {
            return Ok(());
        }
        let kseg_off = self.segments[self.knli_seg].offset as usize;
        if at > kseg_off {
            return Err(xerr!("cannot insert inside/after the KNLI segment"));
        }
        let at64 = at as u64;
        let moved = |v: u64| if shift_equal { v >= at64 } else { v > at64 };
        let ptr_slots = std::mem::take(&mut self.knli.ptr_slots);
        let u32_slots = std::mem::take(&mut self.knli.u32_slots);
        for &s in &ptr_slots {
            let v = self.q(s);
            if v != 0 && moved(v) {
                self.set_q(s, v + n as u64);
            }
        }
        for &s in &u32_slots {
            let v = self.u32(s) as u64;
            if v != 0 && moved(v) {
                self.set_u32(s, (v + n as u64) as u32);
            }
        }
        self.data.splice(at..at, payload.iter().copied());
        let k = &mut self.knli;
        k.ptr_slots = ptr_slots.into_iter().map(|s| if s >= at { s + n } else { s }).collect();
        k.u32_slots = u32_slots.into_iter().map(|s| if s >= at { s + n } else { s }).collect();
        for e in k.dic.iter_mut() {
            if moved(e.0) {
                e.0 += n as u64;
            }
        }
        // segments
        let mut host: i64 = -1;
        for (i, s) in self.segments.iter().enumerate() {
            if i != self.knli_seg && s.offset <= at64 && at64 <= s.end() {
                host = i as i64;
                if at64 < s.end() {
                    break;
                }
            }
        }
        if host < 0 {
            return Err(xerr!("insert position not inside a segment"));
        }
        for (i, s) in self.segments.iter_mut().enumerate() {
            if i as i64 == host {
                s.size += n as u32;
            } else if i as i64 > host {
                s.offset += n as u64;
            }
        }
        // blocks
        let mut bi: i64 = -1;
        for (i, b) in self.blocks.iter().enumerate() {
            if (b.offset as u64) < at64 && at64 <= b.offset as u64 + b.size as u64 {
                bi = i as i64;
                break;
            }
        }
        if bi < 0 {
            for (i, b) in self.blocks.iter().enumerate() {
                if (b.offset as u64) <= at64 && at64 < b.offset as u64 + b.size as u64 {
                    bi = i as i64;
                    break;
                }
            }
        }
        for (i, b) in self.blocks.iter_mut().enumerate() {
            if i as i64 == bi {
                b.size += n as u32;
            } else if b.offset as u64 >= at64 {
                b.offset += n as u32;
            }
        }
        let len = self.data.len() as u32;
        wr_u32(&mut self.hdr, 0x2C, len);
        self.edits.push((at, n as i64, shift_equal));
        Ok(())
    }

    /// Map an offset of the original file through all logged edits (-1 = deleted).
    pub fn map_offset(&self, off: u64) -> i64 {
        let mut off = off as i64;
        for &(at, n, se) in &self.edits {
            let at = at as i64;
            if n >= 0 {
                if if se { off >= at } else { off > at } {
                    off += n;
                }
            } else {
                let d = -n;
                if at <= off && off < at + d {
                    return -1;
                } else if off >= at + d {
                    off -= d;
                }
            }
        }
        off
    }

    pub fn offset_map(&self) -> OffsetMap {
        OffsetMap::from_edits(&self.edits)
    }

    /// Remove `d` bytes at data offset `at` and repair all offsets.
    pub fn delete_bytes(&mut self, at: usize, d: usize) -> Result<()> {
        if d == 0 {
            return Ok(());
        }
        let kseg_off = self.segments[self.knli_seg].offset as usize;
        if at + d > kseg_off {
            return Err(xerr!("cannot delete inside/after the KNLI segment"));
        }
        for &s in self.knli.ptr_slots.iter().chain(self.knli.u32_slots.iter()) {
            if at <= s && s < at + d {
                return Err(xerr!("pointer slot {:#x} inside deleted range", s));
            }
        }
        for &s in &self.knli.ptr_slots {
            let v = self.q(s);
            if at as u64 <= v && v < (at + d) as u64 {
                return Err(xerr!("pointer {:#x} -> {:#x} points into deleted range", s, v));
            }
        }
        for &s in &self.knli.u32_slots {
            let v = self.u32(s) as u64;
            if at as u64 <= v && v < (at + d) as u64 {
                return Err(xerr!("u32 slot {:#x} points into deleted range", s));
            }
        }
        let ptr_slots = std::mem::take(&mut self.knli.ptr_slots);
        let u32_slots = std::mem::take(&mut self.knli.u32_slots);
        for &s in &ptr_slots {
            let v = self.q(s);
            if v >= (at + d) as u64 {
                self.set_q(s, v - d as u64);
            }
        }
        for &s in &u32_slots {
            let v = self.u32(s) as u64;
            if v >= (at + d) as u64 {
                self.set_u32(s, (v - d as u64) as u32);
            }
        }
        self.data.drain(at..at + d);
        let k = &mut self.knli;
        k.ptr_slots = ptr_slots.into_iter().map(|s| if s >= at + d { s - d } else { s }).collect();
        k.u32_slots = u32_slots.into_iter().map(|s| if s >= at + d { s - d } else { s }).collect();
        for e in k.dic.iter_mut() {
            if e.0 >= (at + d) as u64 {
                e.0 -= d as u64;
            } else if e.0 >= at as u64 {
                return Err(xerr!("DIC offset inside deleted range"));
            }
        }
        let mut host: i64 = -1;
        for (i, s) in self.segments.iter().enumerate() {
            if i != self.knli_seg && s.offset <= at as u64 && (at + d) as u64 <= s.end() {
                host = i as i64;
                break;
            }
        }
        if host < 0 {
            return Err(xerr!("deleted range not inside one segment"));
        }
        for (i, s) in self.segments.iter_mut().enumerate() {
            if i as i64 == host {
                s.size -= d as u32;
            } else if i as i64 > host {
                s.offset -= d as u64;
            }
        }
        for b in self.blocks.iter_mut() {
            if b.offset as usize <= at && at + d <= b.offset as usize + b.size as usize {
                b.size -= d as u32;
            } else if b.offset as usize >= at + d {
                b.offset -= d as u32;
            }
        }
        let len = self.data.len() as u32;
        wr_u32(&mut self.hdr, 0x2C, len);
        self.edits.push((at, -(d as i64), true));
        Ok(())
    }

    /// Replace `data[at..at+old_len]` by `new` (any length).
    pub fn replace_bytes(&mut self, at: usize, old_len: usize, new: &[u8]) -> Result<()> {
        if new.len() >= old_len {
            self.data[at..at + old_len].copy_from_slice(&new[..old_len]);
            if new.len() > old_len {
                self.insert_bytes(at + old_len, &new[old_len..], true)?;
            }
        } else {
            self.data[at..at + new.len()].copy_from_slice(new);
            self.delete_bytes(at + new.len(), old_len - new.len())?;
        }
        Ok(())
    }

    pub fn segment_containing_end(&self, at: u64) -> i64 {
        for (i, s) in self.segments.iter().enumerate() {
            if s.end() == at {
                return i as i64;
            }
        }
        -1
    }

    /// Re-encode KNLI and make segment/block/header sizes consistent.
    pub fn sync_layout(&mut self) -> Result<()> {
        let kb = self.knli.to_bytes()?;
        let (seg_off, old) = {
            let seg = &mut self.segments[self.knli_seg];
            let old = seg.size as usize;
            seg.size = kb.len() as u32;
            (seg.offset, old)
        };
        for b in self.blocks.iter_mut() {
            if b.offset as u64 == seg_off {
                b.size = kb.len() as u32;
            }
        }
        let so = seg_off as usize;
        self.data.splice(so..so + old, kb.iter().copied());
        let len = self.data.len() as u32;
        wr_u32(&mut self.hdr, 0x2C, len);
        Ok(())
    }

    pub fn validate(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let n = self.data.len() as u64;
        let mut cur = 0u64;
        for (i, s) in self.segments.iter().enumerate() {
            if s.offset != cur {
                problems.push(format!("segment {} does not follow previous", i));
            }
            cur = s.end();
        }
        if cur != n {
            problems.push(format!("segments cover {:#x} of {:#x} data bytes", cur, n));
        }
        let kseg = &self.segments[self.knli_seg];
        for &s in &self.knli.ptr_slots {
            if s % 8 != 0 || (s + 8) as u64 > kseg.offset {
                problems.push(format!("ptr slot {:#x} invalid", s));
                continue;
            }
            let v = self.q(s);
            if v >= kseg.offset {
                problems.push(format!("ptr slot {:#x} -> {:#x} out of range", s, v));
            }
        }
        for &s in &self.knli.u32_slots {
            if (s + 4) as u64 > kseg.offset {
                problems.push(format!("u32 slot {:#x} invalid", s));
            }
        }
        for (off, _h) in &self.knli.dic {
            if *off >= kseg.offset {
                problems.push(format!("DIC offset {:#x} out of range", off));
            }
        }
        for b in &self.blocks {
            if b.offset as u64 + b.size as u64 > n {
                problems.push(format!("block {} beyond data", b.repr()));
            }
        }
        let meta_len = self.meta_bytes().len() as u64;
        if self.data_size() as u64 != n || self.data_off() as u64 + n != HDR_SIZE as u64 + meta_len + n {
            problems.push("header size fields inconsistent".to_string());
        }
        let ko = kseg.offset as usize;
        if ko + 4 > self.data.len() || &self.data[ko..ko + 4] != KNLI_MAGIC {
            problems.push("KNLI magic lost".to_string());
        }
        let mut cur = self.seg_tail[1];
        let mut starts = std::collections::HashSet::new();
        for (i, b) in self.blocks.iter().enumerate() {
            if b.offset as u64 != cur {
                problems.push(format!("block {} starts at {:#x}, expected {:#x}", i, b.offset, cur));
            }
            starts.insert(b.offset as u64);
            cur = b.offset as u64 + b.size as u64;
        }
        if cur != n {
            problems.push(format!("blocks end at {:#x}, data ends at {:#x}", cur, n));
        }
        for (i, s) in self.segments.iter().enumerate() {
            if i != 0 && !starts.contains(&s.offset) {
                problems.push(format!("segment {} start {:#x} is not a block boundary", i, s.offset));
            }
        }
        if let Some(lb) = self.blocks.last() {
            if lb.offset as u64 != kseg.offset || lb.size != kseg.size {
                problems.push("last block does not match the KNLI segment".to_string());
            }
        }
        problems
    }

    pub fn describe(&self) -> String {
        let mut lines = Vec::new();
        let guid: String = self.guid().iter().map(|b| format!("{:02x}", b)).collect();
        lines.push(format!(
            "kind={:#x} data_off={:#x} data_size={:#x} guid={}",
            self.kind(),
            self.data_off(),
            self.data_size(),
            guid
        ));
        for (i, s) in self.segments.iter().enumerate() {
            lines.push(format!(" seg{} {}", i, s.repr()));
        }
        for (i, b) in self.blocks.iter().enumerate() {
            lines.push(format!(" blk{} {}", i, b.repr()));
        }
        let list = |v: Vec<String>| format!("[{}]", v.join(", "));
        lines.push(format!(
            " root {} tail {}",
            list(self.root.iter().map(|v| v.to_string()).collect()),
            list(self.seg_tail.iter().map(|v| v.to_string()).collect())
        ));
        lines.push(format!(
            " knli v{} ptr_slots={} u32_slots={} dic={}",
            self.knli.version,
            self.knli.ptr_slots.len(),
            self.knli.u32_slots.len(),
            self.knli.dic.len()
        ));
        lines.join("\n")
    }
}
