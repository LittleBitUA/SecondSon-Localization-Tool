//! Text table of `lang_*_text.xpps`.  Port of `secondson/text.py`.
//!
//! Entry block layout (see docs/FORMAT.md section 4):
//! `id\0` [pad so the header is on an even address] header `u16 N, N x (u16 a, u16 b, u16 c)` then
//! N NUL-terminated UTF-8 parts (or, without header, directly the text parts), optional zero tail.

use crate::error::Result;
use crate::xerr;
use crate::xpps::{rd_u16, rd_u64, Xpps, TYPE_TEXT};
use std::collections::{BTreeMap, HashMap};

/// One run-time variable slot of a UI string: the game inserts a number / name at byte `offset` of the (single)
/// text part.  `pos` is where the u64 offset is stored in the file; `ty` is the variable-type hash.
/// See docs/FORMAT.md section 6.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub offset: u64,
    pub ty: u64,
    pub pos: usize,
}

#[derive(Clone, Debug)]
pub struct Entry {
    /// id string (latin1 decoded)
    pub key: String,
    pub start: usize,
    pub end: usize,
    /// 'B' or 'F'
    pub table: char,
    pub index: u32,
    pub pad: Vec<u8>,
    /// `[a, b, c]` per part, or None (no header)
    pub hdr: Option<Vec<[u16; 3]>>,
    pub parts: Vec<Vec<u8>>,
    pub tail: Vec<u8>,
    /// exact original bytes of the block
    pub orig: Vec<u8>,
    pub raw_text_ok: bool,
    /// run-time variable slots (the ~63 UI strings that get a number / name inserted), else None
    pub slots: Option<Vec<Slot>>,
}

fn latin1_bytes(s: &str) -> Vec<u8> {
    s.chars().map(|c| c as u32 as u8).collect()
}

impl Entry {
    /// Serialise; `tail=None` keeps the stored tail.
    pub fn build(&self, tail: Option<&[u8]>) -> Result<Vec<u8>> {
        let mut out = latin1_bytes(&self.key);
        out.push(0);
        out.extend_from_slice(&self.pad);
        if let Some(hdr) = &self.hdr {
            let n = hdr.len();
            let hdr_len = 2 + 6 * n;
            let mut off = hdr_len;
            let mut tri: Vec<(u16, u16, usize)> = Vec::new();
            for (i, h) in hdr.iter().enumerate() {
                tri.push((h[0], h[1], off));
                off += self.parts[i].len() + 1;
            }
            if n > 0xFFFF {
                return Err(xerr!("{}: too many parts", self.key));
            }
            out.extend_from_slice(&(n as u16).to_le_bytes());
            for (a, b, c) in tri {
                if c > 0xFFFF {
                    return Err(xerr!("{}: text offset {} does not fit into u16", self.key, c));
                }
                out.extend_from_slice(&a.to_le_bytes());
                out.extend_from_slice(&b.to_le_bytes());
                out.extend_from_slice(&(c as u16).to_le_bytes());
            }
        }
        for p in &self.parts {
            out.extend_from_slice(p);
            out.push(0);
        }
        out.extend_from_slice(tail.unwrap_or(&self.tail));
        Ok(out)
    }

    pub fn text_bytes(&self) -> usize {
        self.parts.iter().map(|p| p.len() + 1).sum()
    }

    /// Parts decoded as UTF-8 (None if some part is not valid UTF-8).
    pub fn strings(&self) -> Option<Vec<String>> {
        self.parts.iter().map(|p| String::from_utf8(p.clone()).ok()).collect()
    }

    pub fn set_strings(&mut self, strs: &[String]) -> Result<()> {
        if self.hdr.is_some() && strs.len() != self.parts.len() {
            return Err(xerr!("{}: number of parts must stay {}", self.key, self.parts.len()));
        }
        self.parts = strs.iter().map(|s| s.as_bytes().to_vec()).collect();
        Ok(())
    }
}

pub fn text_object(x: &Xpps) -> Result<usize> {
    for (off, h) in &x.knli.dic {
        if *h == TYPE_TEXT {
            return Ok(*off as usize - 0x10);
        }
    }
    Err(xerr!("no text object"))
}

fn find_nul(d: &[u8], from: usize) -> Result<usize> {
    if from > d.len() {
        return Err(xerr!("string start beyond data"));
    }
    match d[from..].iter().position(|&b| b == 0) {
        Some(p) => Ok(from + p),
        None => Err(xerr!("unterminated string at {:#x}", from)),
    }
}

#[derive(Clone, Debug)]
pub struct TextTable {
    pub base: usize,
    pub b0: u64,
    pub bn: u64,
    pub f0: u64,
    pub c0: u64,
    pub b_slots: Vec<usize>,
    pub f_slots: Vec<usize>,
    pub entries: Vec<Entry>,
    pub pool_start: usize,
    pub pool_end: usize,
}

impl TextTable {
    pub fn new(x: &Xpps) -> Result<TextTable> {
        let d = &x.data[..];
        let base = text_object(x)?;
        if base + 0x60 > d.len() {
            return Err(xerr!("text object beyond data"));
        }
        let b = rd_u64(d, base + 0x30 + 16);
        let bn = rd_u64(d, base + 0x30 + 24);
        let c = rd_u64(d, base + 0x30 + 32);
        let b0 = b;
        let f0 = b + 16 * bn;
        let c0 = c;
        let n_b = (bn / 2) as usize;
        // `lang_english_text_p.xpps` of First Light has no F table (C starts before B ends): like the Python reference, zero F entries
        let n_f = if c >= f0 { ((c - f0) / 32) as usize } else { 0 };
        let b_slots: Vec<usize> = (0..n_b).map(|i| b as usize + 32 * i + 8).collect();
        let f_slots: Vec<usize> = (0..n_f).map(|i| f0 as usize + 32 * i + 24).collect();
        let mut starts: HashMap<u64, (char, u32)> = HashMap::new();
        for (i, &s) in b_slots.iter().enumerate() {
            if s + 8 > d.len() {
                return Err(xerr!("B slot beyond data"));
            }
            starts.entry(rd_u64(d, s)).or_insert(('B', i as u32));
        }
        for (i, &s) in f_slots.iter().enumerate() {
            if s + 8 > d.len() {
                return Err(xerr!("F slot beyond data"));
            }
            starts.entry(rd_u64(d, s)).or_insert(('F', i as u32));
        }
        let mut order: Vec<u64> = starts.keys().copied().collect();
        order.sort_unstable();
        let mut entries = Vec::with_capacity(order.len());
        for (k, &p) in order.iter().enumerate() {
            let limit = if k + 1 < order.len() { Some(order[k + 1] as usize) } else { None };
            entries.push(Self::parse_entry(d, p as usize, limit, starts[&p])?);
        }
        if entries.is_empty() {
            return Err(xerr!("text table is empty"));
        }
        let pool_start = order[0] as usize;
        let pool_end = entries.last().unwrap().end;
        let mut t = TextTable { base, b0, bn, f0, c0, b_slots, f_slots, entries, pool_start, pool_end };
        t.load_slots(d);
        Ok(t)
    }

    /// The fourth table of the text object (`+0x60`: ptr, count): 24-byte records `{key hash, ptr, n}` ->
    /// n x 16 bytes `{u64 byte offset, u64 variable type}`.  Port of `TextTable._load_slots`.
    fn load_slots(&mut self, d: &[u8]) {
        let at = self.base + 0x60;
        if at + 16 > d.len() {
            return;
        }
        let ptr = rd_u64(d, at) as usize;
        let cnt = rd_u64(d, at + 8) as usize;
        if cnt == 0 || cnt >= 100_000 || ptr + 24 * cnt > d.len() {
            return;
        }
        let mut by_hash: HashMap<u64, Vec<Slot>> = HashMap::new();
        for i in 0..cnt {
            let h = rd_u64(d, ptr + 24 * i);
            let lp = rd_u64(d, ptr + 24 * i + 8) as usize;
            let n = rd_u64(d, ptr + 24 * i + 16) as usize;
            if n == 0 || n >= 64 || lp + 16 * n > d.len() {
                return;
            }
            let v: Vec<Slot> = (0..n)
                .map(|j| Slot { offset: rd_u64(d, lp + 16 * j), ty: rd_u64(d, lp + 16 * j + 8), pos: lp + 16 * j })
                .collect();
            by_hash.insert(h, v);
        }
        let f0 = self.f0 as usize;
        for e in self.entries.iter_mut() {
            if e.table != 'F' {
                continue;
            }
            let rec = f0 + 32 * e.index as usize + 16;
            if rec + 8 > d.len() {
                continue;
            }
            if let Some(v) = by_hash.get(&rd_u64(d, rec)) {
                e.slots = Some(v.clone());
            }
        }
    }

    fn parse_entry(d: &[u8], p: usize, limit: Option<usize>, tag: (char, u32)) -> Result<Entry> {
        let nul = find_nul(d, p)?;
        let key: String = d[p..nul].iter().map(|&b| b as char).collect();
        let pos = nul + 1;
        let lim = match limit {
            Some(l) => l,
            None => std::cmp::min(d.len(), pos + 70000),
        };
        let mut hdr_at: Option<usize> = None;
        let upto = std::cmp::min(pos + 4, lim);
        let mut s = pos;
        while s < upto {
            if s + 2 <= d.len() {
                let n = rd_u16(d, s) as usize;
                if (1..=255).contains(&n) && s + 8 <= lim && rd_u16(d, s + 6) as usize == 2 + 6 * n {
                    hdr_at = Some(s);
                    break;
                }
            }
            s += 1;
        }
        let mut e = Entry {
            key,
            start: p,
            end: 0,
            table: tag.0,
            index: tag.1,
            pad: vec![],
            hdr: None,
            parts: vec![],
            tail: vec![],
            orig: vec![],
            raw_text_ok: true,
            slots: None,
        };
        if let Some(h) = hdr_at {
            let n = rd_u16(d, h) as usize;
            e.pad = d[pos..h].to_vec();
            let mut hdr = Vec::with_capacity(n);
            for i in 0..n {
                let o = h + 2 + 6 * i;
                if o + 6 > d.len() {
                    return Err(xerr!("header beyond data"));
                }
                hdr.push([rd_u16(d, o), rd_u16(d, o + 2), rd_u16(d, o + 4)]);
            }
            let mut q = h + 2 + 6 * n;
            for item in hdr.iter() {
                if h + item[2] as usize != q {
                    e.raw_text_ok = false;
                }
                let z = find_nul(d, q)?;
                e.parts.push(d[q..z].to_vec());
                q = z + 1;
            }
            e.hdr = Some(hdr);
            e.end = if limit.is_none() { q } else { lim };
            e.tail = if e.end > q { d[q..e.end].to_vec() } else { vec![] };
        } else {
            let rest_end = lim;
            let body: &[u8] = if pos <= rest_end { &d[pos..rest_end] } else { &[] };
            let stripped_len = body.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
            let stripped = &body[..stripped_len];
            if stripped.is_empty() {
                e.parts = vec![];
                e.tail = body.to_vec();
            } else {
                e.parts = stripped.split(|&b| b == 0).map(|s| s.to_vec()).collect();
                let used = stripped.len() + 1;
                e.tail = if used < body.len() { body[used..].to_vec() } else { vec![] };
            }
            e.end = if limit.is_some() { rest_end } else { pos + stripped.len() + 1 };
            if limit.is_none() {
                e.tail = vec![];
            }
        }
        e.orig = if p <= e.end && e.end <= d.len() { d[p..e.end].to_vec() } else { vec![] };
        Ok(e)
    }

    /// Keys of entries that do not rebuild to their original bytes.
    pub fn verify_identity(&self) -> Vec<String> {
        let mut bad = Vec::new();
        for e in &self.entries {
            match e.build(None) {
                Ok(b) if b == e.orig => {}
                _ => bad.push(e.key.clone()),
            }
        }
        bad
    }

    pub fn by_ref(&self) -> HashMap<(char, u32), usize> {
        self.entries.iter().enumerate().map(|(i, e)| ((e.table, e.index), i)).collect()
    }

    pub fn text_entries(&self) -> Vec<&Entry> {
        self.entries.iter().filter(|e| !e.parts.is_empty()).collect()
    }
}

/// The text with `{1}`, `{2}` ... written where the game inserts the run-time values (record order = number).
/// Port of `text.slot_text`.
pub fn slot_text(part: &[u8], slots: &[Slot]) -> String {
    let mut order: Vec<usize> = (0..slots.len()).collect();
    order.sort_by_key(|&i| (slots[i].offset, i));
    let mut out = String::new();
    let mut prev = 0usize;
    for i in order {
        let o = std::cmp::min(slots[i].offset as usize, part.len());
        let o = std::cmp::max(o, prev);
        out.push_str(&String::from_utf8_lossy(&part[prev..o]));
        out.push_str(&format!("{{{}}}", i + 1));
        prev = o;
    }
    out.push_str(&String::from_utf8_lossy(&part[prev..]));
    out
}

/// Every `{n}` marker (n >= 1, plain digits) in `txt`: `(n, start, end)` in byte positions.
pub fn find_markers(txt: &str) -> Vec<(usize, usize, usize)> {
    let b = txt.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'{' {
            let mut j = i + 1;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + 1 && j < b.len() && b[j] == b'}' {
                if let Ok(n) = txt[i + 1..j].parse::<usize>() {
                    if n > 0 {
                        out.push((n, i, j + 1));
                    }
                }
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// Number of consecutive markers `{1}..{k}` a (marked) original text contains: that is the slot count.
pub fn marker_count(txt: &str) -> usize {
    let mut nums: Vec<usize> = find_markers(txt).into_iter().map(|m| m.0).collect();
    nums.sort_unstable();
    if nums.iter().enumerate().all(|(i, &n)| n == i + 1) {
        nums.len()
    } else {
        0
    }
}

/// Remove the `{n}` markers: the plain text the game stores.
pub fn strip_markers(txt: &str) -> String {
    let mut out = String::with_capacity(txt.len());
    let mut prev = 0;
    for (_, a, b) in find_markers(txt) {
        out.push_str(&txt[prev..a]);
        prev = b;
    }
    out.push_str(&txt[prev..]);
    out
}

/// `(plain text, k byte offsets)`; markers `{1}..{k}` must each appear exactly once and in ascending order.
/// Port of `text.parse_slot_text`.
pub fn parse_slot_text(txt: &str, k: usize) -> std::result::Result<(String, Vec<u64>), String> {
    let marks = find_markers(txt);
    let nums: Vec<usize> = marks.iter().map(|m| m.0).collect();
    let mut sorted = nums.clone();
    sorted.sort_unstable();
    if sorted != (1..=k).collect::<Vec<_>>() {
        let need: Vec<String> = (1..=k).map(|i| i.to_string()).collect();
        let found = if nums.is_empty() { "none".to_string() } else { nums.iter().map(|n| format!("{{{}}}", n)).collect::<Vec<_>>().join(" ") };
        return Err(format!("needs each of {{{}}} exactly once (found: {})", need.join("}{"), found));
    }
    if nums != sorted {
        return Err("markers must stay in the order {1}{2}... (the game fills them in that order)".to_string());
    }
    let mut out = String::new();
    let mut offs = Vec::new();
    let mut prev = 0usize;
    let mut size = 0u64;
    for (_, a, b) in marks {
        out.push_str(&txt[prev..a]);
        size += txt[prev..a].len() as u64;
        offs.push(size);
        prev = b;
    }
    out.push_str(&txt[prev..]);
    Ok((out, offs))
}

/// Write the new slot offsets into the file.  Call AFTER `apply_edits`: the table is re-read from the edited
/// data, so every position is current.  Returns the number of entries written.
pub fn apply_slots(x: &mut Xpps, new_slots: &BTreeMap<(char, u32), Vec<u64>>) -> Result<usize> {
    if new_slots.is_empty() {
        return Ok(0);
    }
    let table = TextTable::new(x)?;
    let by = table.by_ref();
    let mut n = 0;
    for (key, offs) in new_slots {
        let e = &table.entries[*by.get(key).ok_or_else(|| xerr!("slot entry not found"))?];
        let cur = e.slots.as_ref().ok_or_else(|| xerr!("{}: has no slot table", e.key))?;
        if cur.len() != offs.len() {
            return Err(xerr!("{}: slot count changed", e.key));
        }
        for (s, &new) in cur.iter().zip(offs.iter()) {
            x.data[s.pos..s.pos + 8].copy_from_slice(&new.to_le_bytes());
        }
        n += 1;
    }
    Ok(n)
}

/// `new_strings`: `(table, index)` -> new part strings.  Entries are processed back to front; each
/// changed entry is rebuilt with a zero tail chosen so its length changes by a multiple of 16.
/// Returns `{entry_start_original: delta}`.
pub fn apply_edits(
    x: &mut Xpps,
    table: &TextTable,
    new_strings: &BTreeMap<(char, u32), Vec<String>>,
) -> Result<BTreeMap<usize, i64>> {
    let mut changes: Vec<(&Entry, &Vec<String>)> = Vec::new();
    for e in &table.entries {
        if let Some(s) = new_strings.get(&(e.table, e.index)) {
            changes.push((e, s));
        }
    }
    changes.sort_by(|a, b| b.0.start.cmp(&a.0.start));
    let mut deltas = BTreeMap::new();
    for (e, strs) in changes {
        let old_len = e.orig.len();
        let mut e2 = e.clone();
        e2.set_strings(strs)?;
        let before = e2.build(Some(&[]))?;
        let need = (old_len as i64 - before.len() as i64).rem_euclid(16) as usize;
        let tail = vec![0u8; need];
        let newb = e2.build(Some(&tail))?;
        x.replace_bytes(e.start, old_len, &newb)?;
        deltas.insert(e.start, newb.len() as i64 - old_len as i64);
    }
    Ok(deltas)
}
