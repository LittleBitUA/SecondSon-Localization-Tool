//! Independent verification of a patched XPPS against its original.  Port of `secondson/verify.py`.
//!
//! The check is *semantic*: every byte of the original data area is mapped through the logged
//! insertions to its new position and compared.  Pointer slots are compared after mapping their
//! value; anything that differs and is not explicitly whitelisted is reported.

use crate::xpps::Xpps;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashSet};

#[derive(Default, Debug, Clone)]
pub struct Report {
    pub errors: Vec<String>,
    pub notes: Vec<String>,
    pub stats: BTreeMap<String, String>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
    pub fn err(&mut self, m: String) {
        self.errors.push(m);
    }
    pub fn note(&mut self, m: String) {
        self.notes.push(m);
    }
    pub fn text(&self) -> String {
        let mut lines = Vec::new();
        for (k, v) in &self.stats {
            lines.push(format!("{:<34} {}", k, v));
        }
        for n in &self.notes {
            lines.push(format!("NOTE  {}", n));
        }
        for e in &self.errors {
            lines.push(format!("ERROR {}", e));
        }
        lines.push(format!("RESULT: {}", if self.ok() { "PASS" } else { "FAIL" }));
        lines.join("\n")
    }
}

fn normalised(x: &Xpps, slots_q: &[usize], slots_u: &[usize]) -> Vec<u8> {
    let mut a = x.data.clone();
    for &s in slots_q {
        if s + 8 <= a.len() {
            a[s..s + 8].fill(0);
        }
    }
    for &s in slots_u {
        if s + 4 <= a.len() {
            a[s..s + 4].fill(0);
        }
    }
    a
}

fn ranges(idx: &[usize]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if idx.is_empty() {
        return out;
    }
    let mut s = idx[0];
    let mut p = idx[0];
    for &v in &idx[1..] {
        if v == p + 1 {
            p = v;
        } else {
            out.push((s, p + 1));
            s = v;
            p = v;
        }
    }
    out.push((s, p + 1));
    out
}

/// Compare `orig` (untouched Xpps) with `new` (patched Xpps, `new.edits` must hold the edit log).
/// `allowed_orig_ranges`: original data ranges that may differ.
pub fn compare(orig: &Xpps, new: &Xpps, allowed_orig_ranges: &[(usize, usize)]) -> Report {
    let mut rep = Report::default();
    let n0 = orig.data.len();
    let n1 = new.data.len();
    let kseg0 = &orig.segments[orig.knli_seg];
    let lim0 = kseg0.offset as usize; // compare everything before the KNLI block

    // --- offset map -------------------------------------------------------
    let omap = new.offset_map();
    let m: Vec<i64> = (0..lim0).into_par_iter().map(|o| omap.map(o as u64)).collect();
    let mut prev = -1i64;
    let mut nonmono = false;
    for &v in &m {
        if v >= 0 {
            if prev >= 0 && v - prev < 1 {
                nonmono = true;
                break;
            }
            prev = v;
        }
    }
    if nonmono {
        rep.err("offset map not strictly increasing".to_string());
    }
    rep.stats.insert("original data bytes compared".into(), lim0.to_string());
    rep.stats.insert("inserted bytes".into(), new.edits.iter().map(|e| e.1).sum::<i64>().to_string());
    rep.stats.insert("data size orig/new".into(), format!("{:#x} / {:#x}", n0, n1));

    // --- KNLI structure --------------------------------------------------------
    let k0 = &orig.knli;
    let k1 = &new.knli;
    let mapped_ptr: HashSet<i64> = k0.ptr_slots.iter().map(|&s| m[s]).collect();
    let new_ptr: HashSet<i64> = k1.ptr_slots.iter().map(|&s| s as i64).collect();
    let mut image = vec![false; std::cmp::max(n1, 1)];
    for &v in &m {
        if v >= 0 && (v as usize) < image.len() {
            image[v as usize] = true;
        }
    }
    if !mapped_ptr.is_subset(&new_ptr) {
        rep.err("KNLI pointer slots of the original are missing after mapping".to_string());
    }
    let mut extra: Vec<i64> = new_ptr.difference(&mapped_ptr).copied().collect();
    extra.sort_unstable();
    if extra.iter().any(|&s| s >= 0 && (s as usize) < image.len() && image[s as usize]) {
        rep.err("KNLI has extra pointer slots on original bytes".to_string());
    }
    if !extra.is_empty() {
        rep.note(format!("{} new pointer slots registered inside inserted records", extra.len()));
    }
    let mut mapped_u32: Vec<i64> = k0.u32_slots.iter().map(|&s| m[s]).collect();
    mapped_u32.sort_unstable();
    let mut new_u32: Vec<i64> = k1.u32_slots.iter().map(|&s| s as i64).collect();
    new_u32.sort_unstable();
    if mapped_u32 != new_u32 {
        rep.err("KNLI u32 slot set differs after mapping".to_string());
    }
    if k0.dic.iter().map(|e| e.1).collect::<Vec<_>>() != k1.dic.iter().map(|e| e.1).collect::<Vec<_>>() {
        rep.err("DIC type order changed".to_string());
    }
    for (e0, e1) in k0.dic.iter().zip(k1.dic.iter()) {
        let exp = new.map_offset(e0.0);
        if exp != e1.0 as i64 {
            rep.err(format!("DIC offset {:#x} -> {:#x}, expected {:#x}", e0.0, e1.0, exp));
        }
    }
    rep.stats.insert("pointer slots".into(), k0.ptr_slots.len().to_string());

    // --- normalised byte comparison ------------------------------------------
    let a0 = normalised(orig, &k0.ptr_slots, &k0.u32_slots);
    let a1 = normalised(new, &k1.ptr_slots, &k1.u32_slots);
    let mut allowed = vec![false; lim0];
    for &(s, e) in allowed_orig_ranges {
        let e = std::cmp::min(e, lim0);
        if s < e {
            allowed[s..e].fill(true);
        }
    }
    // deleted original bytes must lie in whitelisted ranges
    let gone: Vec<usize> = (0..lim0).filter(|&i| m[i] < 0 && !allowed[i]).collect();
    for (s, e) in ranges(&gone).into_iter().take(10) {
        rep.err(format!("original bytes {:#x}-{:#x} deleted but not whitelisted", s, e));
    }
    // (index, whitelisted) of every live original byte whose normalised value differs
    let diffs: Vec<(usize, bool)> = (0..lim0)
        .into_par_iter()
        .filter_map(|i| {
            if m[i] < 0 {
                return None;
            }
            let j = m[i] as usize;
            let b = if j < a1.len() { a1[j] } else { 0 };
            if a0[i] != b {
                Some((i, allowed[i]))
            } else {
                None
            }
        })
        .collect();
    let good = diffs.iter().filter(|d| d.1).count();
    let bad: Vec<usize> = diffs.iter().filter(|d| !d.1).map(|d| d.0).collect();
    rep.stats.insert("bytes differing (whitelisted)".into(), good.to_string());
    rep.stats.insert("bytes differing (UNEXPECTED)".into(), bad.len().to_string());
    for (s, e) in ranges(&bad).into_iter().take(20) {
        rep.err(format!("unexpected change in original range {:#x}-{:#x} (new {:#x})", s, e, m[s]));
    }

    // --- pointer slot values ------------------------------------------------------
    let mut bad_ptr = 0;
    for &s in &k0.ptr_slots {
        let v0 = orig.q(s);
        let ns = m[s];
        let v1 = if ns >= 0 { new.q(ns as usize) as i64 } else { -2 };
        let exp = if v0 != 0 { new.map_offset(v0) } else { 0 };
        if v1 != exp {
            if s < lim0 && allowed[s] {
                continue;
            }
            bad_ptr += 1;
            if bad_ptr <= 10 {
                rep.err(format!("pointer slot {:#x}: {:#x} -> {:#x} expected {:#x}", s, v0, v1, exp));
            }
        }
    }
    rep.stats.insert("pointer value mismatches".into(), bad_ptr.to_string());
    let mut bad_u = 0;
    for &s in &k0.u32_slots {
        let v0 = orig.u32(s) as u64;
        let ns = m[s];
        let v1 = if ns >= 0 { new.u32(ns as usize) as i64 } else { -2 };
        let exp = if v0 != 0 { new.map_offset(v0) } else { 0 };
        if v1 != exp {
            bad_u += 1;
            rep.err(format!("u32 slot {:#x}: {:#x} -> {:#x} expected {:#x}", s, v0, v1, exp));
        }
    }
    rep.stats.insert("u32 slot value mismatches".into(), bad_u.to_string());

    // --- layout --------------------------------------------------------------------
    for (i, (s0, s1)) in orig.segments.iter().zip(new.segments.iter()).enumerate() {
        rep.note(format!("seg{} size {:#x} -> {:#x}, offset {:#x} -> {:#x}", i, s0.size, s1.size, s0.offset, s1.offset));
    }
    for p in new.validate() {
        rep.err(format!("validate(): {}", p));
    }
    rep
}
