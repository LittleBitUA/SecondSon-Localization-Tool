//! Exact re-implementation of Pillow's `Image.resize(size, Image.LANCZOS)` for 8-bit `L` images
//! (`ImagingResample`, fixed point with `PRECISION_BITS = 22`).  Separable: the horizontal pass runs
//! first, the intermediate image is 8-bit, then the vertical pass.  A pass is skipped when that
//! dimension does not change (and the whole call returns a copy when neither changes).

const PRECISION_BITS: u32 = 32 - 8 - 2; // 22

fn sinc_filter(x: f64) -> f64 {
    if x == 0.0 {
        return 1.0;
    }
    let x = x * std::f64::consts::PI;
    x.sin() / x
}

fn lanczos_filter(x: f64) -> f64 {
    // truncated sinc
    if (-3.0..3.0).contains(&x) {
        sinc_filter(x) * sinc_filter(x / 3.0)
    } else {
        0.0
    }
}

struct Coeffs {
    ksize: usize,
    bounds: Vec<(usize, usize)>, // (xmin, count)
    kk: Vec<i32>,
}

fn precompute_coeffs(in_size: usize, out_size: usize) -> Coeffs {
    let scale = in_size as f64 / out_size as f64;
    let filterscale = if scale < 1.0 { 1.0 } else { scale };
    let support = 3.0 * filterscale;
    let ksize = (support.ceil() as usize) * 2 + 1;
    let mut bounds = Vec::with_capacity(out_size);
    let mut prekk = vec![0f64; out_size * ksize];
    for xx in 0..out_size {
        let center = (xx as f64 + 0.5) * scale;
        let ss = 1.0 / filterscale;
        // C `(int)` casts truncate toward zero
        let mut xmin = (center - support + 0.5) as i64;
        if xmin < 0 {
            xmin = 0;
        }
        let mut xmax = (center + support + 0.5) as i64;
        if xmax > in_size as i64 {
            xmax = in_size as i64;
        }
        xmax -= xmin;
        let k = &mut prekk[xx * ksize..(xx + 1) * ksize];
        let mut ww = 0.0f64;
        for x in 0..xmax.max(0) as usize {
            let w = lanczos_filter((x as f64 + xmin as f64 - center + 0.5) * ss);
            k[x] = w;
            ww += w;
        }
        for x in 0..xmax.max(0) as usize {
            if ww != 0.0 {
                k[x] /= ww;
            }
        }
        bounds.push((xmin as usize, xmax.max(0) as usize));
    }
    let kk: Vec<i32> = prekk
        .iter()
        .map(|&p| {
            if p < 0.0 {
                (-0.5 + p * (1u64 << PRECISION_BITS) as f64) as i32
            } else {
                (0.5 + p * (1u64 << PRECISION_BITS) as f64) as i32
            }
        })
        .collect();
    Coeffs { ksize, bounds, kk }
}

#[inline]
fn clip8(v: i32) -> u8 {
    let s = v >> PRECISION_BITS;
    if s < 0 {
        0
    } else if s > 255 {
        255
    } else {
        s as u8
    }
}

fn horizontal(src: &[u8], w: usize, h: usize, ow: usize) -> Vec<u8> {
    let c = precompute_coeffs(w, ow);
    let mut out = vec![0u8; ow * h];
    for y in 0..h {
        let line = &src[y * w..(y + 1) * w];
        for xx in 0..ow {
            let (xmin, n) = c.bounds[xx];
            let k = &c.kk[xx * c.ksize..];
            let mut ss: i32 = 1 << (PRECISION_BITS - 1);
            for x in 0..n {
                ss = ss.wrapping_add(line[x + xmin] as i32 * k[x]);
            }
            out[y * ow + xx] = clip8(ss);
        }
    }
    out
}

fn vertical(src: &[u8], w: usize, h: usize, oh: usize) -> Vec<u8> {
    let c = precompute_coeffs(h, oh);
    let mut out = vec![0u8; w * oh];
    for yy in 0..oh {
        let (ymin, n) = c.bounds[yy];
        let k = &c.kk[yy * c.ksize..];
        for x in 0..w {
            let mut ss: i32 = 1 << (PRECISION_BITS - 1);
            for y in 0..n {
                ss = ss.wrapping_add(src[(y + ymin) * w + x] as i32 * k[y]);
            }
            out[yy * w + x] = clip8(ss);
        }
    }
    out
}

/// Resize an `h x w` 8-bit image to `oh x ow` with Pillow's LANCZOS filter.
pub fn resize_lanczos_l(src: &[u8], w: usize, h: usize, ow: usize, oh: usize) -> Vec<u8> {
    if w == ow && h == oh {
        return src.to_vec();
    }
    let mut cur: Vec<u8>;
    let mut cw = w;
    let mut ch = h;
    let mut first: &[u8] = src;
    let tmp;
    if ow != w {
        tmp = horizontal(src, w, h, ow);
        first = &tmp;
        cw = ow;
    }
    if oh != h {
        cur = vertical(first, cw, ch, oh);
        ch = oh;
    } else {
        cur = first.to_vec();
    }
    debug_assert_eq!(cur.len(), cw * ch);
    std::mem::take(&mut cur)
}
