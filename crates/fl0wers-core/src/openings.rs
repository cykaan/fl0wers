// SPDX-License-Identifier: AGPL-3.0-or-later
//! Find windows, doors and shop fronts in a rectified facade photo, by rule (no AI model,
//! so no licence trouble). The photo is front-on at a known scale (pixels per metre), its
//! bottom row at the foot of the wall.
//!
//! 1. Wall colour: in vertical strips 3.5 m wide, the wall is the brighter part (the upper
//!    quarter of lightness); its median colour is the strip's reference.
//! 2. Opening pixels: clearly darker than the wall, or clearly another colour - but not sky
//!    (bright and bluish) and not plants (green).
//! 3. Blobs of such pixels are split along sill rows and pier columns *before* any are
//!    rejected (two windows touching through a dark band stay two windows).
//! 4. Rejections, each with its reason: too small, a thin strip, a band across the whole
//!    width (shadow under the eaves, a balcony's shade), touching the top (eaves, sky), mostly
//!    green (a tree), a flat dark band along the foot (plinth).
//! 5. On the ground floor an opening reaching the ground is a door up to 2.2 m wide, a shop
//!    front when wider.
//! 6. Storeys and bays: window centres grouped into rows (storey pitch) and, inside rows,
//!    a column pitch with the phase that catches most centres.

use serde_json::json;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Window,
    Door,
    Shop,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Window => "window",
            Kind::Door => "door",
            Kind::Shop => "shop",
        }
    }
}

/// One opening, metres: x from the left edge, z up from the foot of the wall.
#[derive(Debug, Clone, Copy)]
pub struct Opening {
    pub kind: Kind,
    pub x0: f64,
    pub x1: f64,
    pub z0: f64,
    pub z1: f64,
}

#[derive(Debug, Default)]
pub struct Found {
    pub openings: Vec<Opening>,
    /// (reason, count) of blobs that were not openings.
    pub rejected: Vec<(&'static str, usize)>,
    /// Storey height and the z of the lowest window row's sill, when rows were found.
    pub storey_pitch: Option<f64>,
    pub storeys: usize,
    /// Bay spacing along the wall and where the first bay centre sits.
    pub bay_pitch: Option<f64>,
    pub bay_phase: Option<f64>,
}

impl Found {
    pub fn to_json(&self) -> serde_json::Value {
        json!({
            "openings": self.openings.iter().map(|o| json!({
                "kind": o.kind.name(),
                "x0": round2(o.x0), "x1": round2(o.x1), "z0": round2(o.z0), "z1": round2(o.z1)
            })).collect::<Vec<_>>(),
            "rejected": self.rejected.iter().map(|(r, n)| json!({"reason": r, "count": n})).collect::<Vec<_>>(),
            "storeys": self.storeys,
            "storey_pitch_m": self.storey_pitch.map(round2),
            "bay_pitch_m": self.bay_pitch.map(round2),
            "bay_phase_m": self.bay_phase.map(round2),
        })
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// `rgb`: w*h*3 bytes, top row first. `ppm`: pixels per metre. `sens`: 0..1, higher finds
/// more (fainter) openings; 0.5 is the default.
pub fn find(rgb: &[u8], w: usize, h: usize, ppm: f64, sens: f64) -> Found {
    let mut found = Found::default();
    if w < 8 || h < 8 || rgb.len() < w * h * 3 {
        return found;
    }
    let px = |x: usize, y: usize| {
        let i = (y * w + x) * 3;
        [rgb[i] as f32, rgb[i + 1] as f32, rgb[i + 2] as f32]
    };
    let light = |c: [f32; 3]| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
    let sky = |c: [f32; 3]| light(c) > 150.0 && c[2] > c[0] + 8.0 && c[2] >= c[1];
    let green = |c: [f32; 3]| {
        let s = c[0] + c[1] + c[2] + 1.0;
        (2.0 * c[1] - c[0] - c[2]) / s > 0.08 && c[1] > c[0]
    };

    // 1. wall reference per 3.5 m strip
    let strip = ((3.5 * ppm) as usize).max(8);
    let nstrips = w.div_ceil(strip);
    let mut refs = Vec::with_capacity(nstrips);
    for s in 0..nstrips {
        let (xa, xb) = (s * strip, ((s + 1) * strip).min(w));
        let mut ls: Vec<(f32, [f32; 3])> = Vec::new();
        for y in (0..h).step_by(2) {
            for x in (xa..xb).step_by(2) {
                let c = px(x, y);
                if !sky(c) && !green(c) {
                    ls.push((light(c), c));
                }
            }
        }
        if ls.len() < 20 {
            refs.push(None);
            continue;
        }
        ls.sort_by(|a, b| a.0.total_cmp(&b.0));
        let q = &ls[ls.len() * 3 / 4..];
        let mut ch: [Vec<f32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        for (_, c) in q {
            for k in 0..3 {
                ch[k].push(c[k]);
            }
        }
        let med = |v: &mut Vec<f32>| {
            v.sort_by(|a, b| a.total_cmp(b));
            v[v.len() / 2]
        };
        let col = [med(&mut ch[0]), med(&mut ch[1]), med(&mut ch[2])];
        refs.push(Some((ls[ls.len() * 3 / 4].0, col)));
    }

    // 2. opening mask
    let dark_k = 0.80 - 0.15 * sens as f32; // darker than this share of the wall's lightness
    let colour_t = 70.0 - 30.0 * sens as f32;
    // local texture: glass, frames and reflections vary; spandrels, soffits and painted
    // bands are flat. Lightness spread in a ~0.25 m window, from integral images.
    let lum: Vec<f64> = (0..w * h).map(|i| light(px(i % w, i / w)) as f64).collect();
    let (mut s1, mut s2) = (
        vec![0.0f64; (w + 1) * (h + 1)],
        vec![0.0f64; (w + 1) * (h + 1)],
    );
    for y in 0..h {
        for x in 0..w {
            let v = lum[y * w + x];
            let i = (y + 1) * (w + 1) + x + 1;
            s1[i] = v + s1[i - 1] + s1[i - w - 1] - s1[i - w - 2];
            s2[i] = v * v + s2[i - 1] + s2[i - w - 1] - s2[i - w - 2];
        }
    }
    let rad = ((0.12 * ppm) as usize).max(2);
    let spread = |x: usize, y: usize| {
        let (x0, y0) = (x.saturating_sub(rad), y.saturating_sub(rad));
        let (x1, y1) = ((x + rad + 1).min(w), (y + rad + 1).min(h));
        let n = ((x1 - x0) * (y1 - y0)) as f64;
        let sum = |t: &[f64]| {
            t[y1 * (w + 1) + x1] - t[y0 * (w + 1) + x1] - t[y1 * (w + 1) + x0]
                + t[y0 * (w + 1) + x0]
        };
        let m = sum(&s1) / n;
        (sum(&s2) / n - m * m).max(0.0).sqrt()
    };
    let flat_t = 7.0 - 3.0 * sens;
    let mut mask = vec![false; w * h];
    let mut greenm = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let c = px(x, y);
            if green(c) {
                greenm[y * w + x] = true;
            }
            let Some((l_ref, col)) = refs[x / strip] else {
                continue;
            };
            if sky(c) {
                continue;
            }
            let l = light(c);
            let dc = ((c[0] - col[0]).powi(2) + (c[1] - col[1]).powi(2) + (c[2] - col[2]).powi(2))
                .sqrt();
            // a flat surface only counts when it is really dark (deep glass, an open door)
            let textured = spread(x, y) > flat_t;
            if (l < l_ref * dark_k || (dc > colour_t && l < l_ref))
                && (textured || l < l_ref * 0.45)
            {
                mask[y * w + x] = true;
            }
        }
    }
    // light clean-up: a 3x3 majority removes speckle
    let mut m2 = mask.clone();
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let mut n = 0;
            for dy in 0..3 {
                for dx in 0..3 {
                    n += mask[(y + dy - 1) * w + x + dx - 1] as u8;
                }
            }
            m2[y * w + x] = n >= 5;
        }
    }
    let mask = m2;

    // 3. blobs (4-connected), then split along sills and piers
    let mut label = vec![u32::MAX; w * h];
    let mut boxes: Vec<[usize; 4]> = Vec::new(); // x0, y0, x1, y1 inclusive
    let mut stack = Vec::new();
    for start in 0..w * h {
        if !mask[start] || label[start] != u32::MAX {
            continue;
        }
        let id = boxes.len() as u32;
        let mut b = [usize::MAX, usize::MAX, 0, 0];
        stack.push(start);
        label[start] = id;
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            let mut push = |j: usize| {
                if mask[j] && label[j] == u32::MAX {
                    label[j] = id;
                    stack.push(j);
                }
            };
            if x > 0 {
                push(i - 1);
            }
            if x + 1 < w {
                push(i + 1);
            }
            if y > 0 {
                push(i - w);
            }
            if y + 1 < h {
                push(i + w);
            }
        }
        boxes.push(b);
    }
    let mut pieces: Vec<[usize; 4]> = Vec::new();
    for (id, b) in boxes.iter().enumerate() {
        split(&label, w, id as u32, *b, ppm, &mut pieces, 0);
    }

    // 4. rejections
    let mut rej: std::collections::BTreeMap<&'static str, usize> = Default::default();
    let fill = |b: &[usize; 4]| {
        let mut n = 0usize;
        for y in b[1]..=b[3] {
            for x in b[0]..=b[2] {
                n += mask[y * w + x] as usize;
            }
        }
        n as f64 / ((b[2] - b[0] + 1) * (b[3] - b[1] + 1)) as f64
    };
    let green_share = |b: &[usize; 4]| {
        let mut n = 0usize;
        for y in b[1]..=b[3] {
            for x in b[0]..=b[2] {
                n += greenm[y * w + x] as usize;
            }
        }
        n as f64 / ((b[2] - b[0] + 1) * (b[3] - b[1] + 1)) as f64
    };
    let ground_px = 0.3 * ppm;
    for b in &pieces {
        let bw = (b[2] - b[0] + 1) as f64 / ppm;
        let bh = (b[3] - b[1] + 1) as f64 / ppm;
        let z0 = (h - 1 - b[3]) as f64 / ppm;
        let z1 = (h - b[1]) as f64 / ppm;
        let on_ground = ((h - 1 - b[3]) as f64) < ground_px;
        let reason = if bw < 0.35 || bh < 0.45 || bw * bh < 0.25 {
            Some("small")
        } else if bw > 7.0 * bh || bh > 8.0 * bw {
            Some("strip")
        } else if b[1] <= 1 {
            Some("touches top (eaves or sky)")
        } else if green_share(b) > 0.3 {
            Some("tree")
        } else if on_ground && bh < 0.9 && bw > 2.5 {
            Some("plinth")
        } else if (bw > 0.85 * w as f64 / ppm && bh < 1.2) || (bw > 6.0 && bh < 0.22 * bw) {
            Some("band across the wall (shadow)")
        } else if fill(b) < 0.35 {
            Some("too sparse (railing, sign, shadow)")
        } else {
            None
        };
        if let Some(r) = reason {
            *rej.entry(r).or_default() += 1;
            continue;
        }
        let kind = if on_ground && z1 > 1.8 && z1 < 4.5 {
            if bw <= 2.2 {
                Kind::Door
            } else {
                Kind::Shop
            }
        } else {
            Kind::Window
        };
        let x0 = b[0] as f64 / ppm;
        found.openings.push(Opening {
            kind,
            x0,
            x1: x0 + bw,
            z0,
            z1,
        });
    }
    found.rejected = rej.into_iter().collect();
    tidy(&mut found.openings);

    // 6. storey rows and bay columns from the windows
    let wins: Vec<&Opening> = found
        .openings
        .iter()
        .filter(|o| o.kind == Kind::Window)
        .collect();
    if wins.len() >= 2 {
        // rows: sills within 0.6 m of each other; a row needs two windows (or is the only one)
        let mut zs: Vec<f64> = wins
            .iter()
            .filter(|o| o.z1 - o.z0 >= 0.9 && (o.z1 - o.z0) * (o.x1 - o.x0) >= 0.6)
            .map(|o| o.z0)
            .collect();
        zs.sort_by(|a, b| a.total_cmp(b));
        let mut rows: Vec<Vec<f64>> = Vec::new();
        for z in zs {
            match rows.last_mut() {
                Some(r) if z - r[0] < 0.6 => r.push(z),
                _ => rows.push(vec![z]),
            }
        }
        let keep: Vec<&Vec<f64>> = rows.iter().filter(|r| r.len() >= 2).collect();
        let rows: Vec<&Vec<f64>> = if keep.is_empty() {
            rows.iter().collect()
        } else {
            keep
        };
        let centres: Vec<f64> = rows.iter().map(|r| r[r.len() / 2]).collect();
        found.storeys = rows.len();
        if centres.len() >= 2 {
            let mut d: Vec<f64> = centres.windows(2).map(|p| p[1] - p[0]).collect();
            d.sort_by(|a, b| a.total_cmp(b));
            found.storey_pitch = Some(d[d.len() / 2]);
        }
        // bays: try pitches 1.5..6 m, phase in 0.1 m steps; score = centres within 0.3 m
        let xs: Vec<f64> = wins.iter().map(|o| (o.x0 + o.x1) / 2.0).collect();
        if xs.len() >= 3 {
            // score: centres caught, then how close they sit; larger pitch wins exact ties
            // (half the pitch always fits too)
            let mut best = (0usize, f64::MAX, 0.0, 0.0);
            let mut p = 1.5;
            while p <= 6.0 {
                let mut ph = 0.0;
                while ph < p {
                    let (mut hit, mut res) = (0usize, 0.0);
                    for x in &xs {
                        let r = ((*x - ph) / p).round();
                        let d = (*x - ph - r * p).abs();
                        if r >= 0.0 && d < 0.3 {
                            hit += 1;
                            res += d;
                        }
                    }
                    let better = hit > best.0
                        || (hit == best.0 && res < best.1 - 1e-6)
                        || (hit == best.0 && (res - best.1).abs() <= 1e-6 && p > best.2);
                    if better {
                        best = (hit, res, p, ph);
                    }
                    ph += 0.05;
                }
                p += 0.05;
            }
            let best = (best.0, best.2, best.3);
            if best.0 * 10 >= xs.len() * 6 {
                found.bay_pitch = Some(best.1);
                found.bay_phase = Some(best.2);
            }
        }
    }
    found
}

/// Drop boxes lying mostly inside a bigger one; join pieces of one window split by a
/// reflection (side by side, same height, small gap).
fn tidy(o: &mut Vec<Opening>) {
    let area = |a: &Opening| (a.x1 - a.x0) * (a.z1 - a.z0);
    let inter = |a: &Opening, b: &Opening| {
        ((a.x1.min(b.x1) - a.x0.max(b.x0)).max(0.0)) * ((a.z1.min(b.z1) - a.z0.max(b.z0)).max(0.0))
    };
    o.sort_by(|a, b| area(b).total_cmp(&area(a)));
    let mut kept: Vec<Opening> = Vec::new();
    for b in o.drain(..) {
        if kept.iter().any(|a| inter(a, &b) > 0.6 * area(&b)) {
            continue;
        }
        kept.push(b);
    }
    loop {
        let mut joined = false;
        'outer: for i in 0..kept.len() {
            for j in 0..kept.len() {
                let (a, b) = (kept[i], kept[j]);
                if i == j || a.kind != Kind::Window || b.kind != Kind::Window || a.x0 > b.x0 {
                    continue;
                }
                let gap = b.x0 - a.x1;
                let vo = (a.z1.min(b.z1) - a.z0.max(b.z0)) / (a.z1 - a.z0).max(b.z1 - b.z0);
                if gap < 0.2 && vo > 0.7 && b.x1 - a.x0 < 4.0 {
                    kept[i] = Opening {
                        kind: Kind::Window,
                        x0: a.x0,
                        x1: a.x1.max(b.x1),
                        z0: a.z0.min(b.z0),
                        z1: a.z1.max(b.z1),
                    };
                    kept.remove(j);
                    joined = true;
                    break 'outer;
                }
            }
        }
        if !joined {
            break;
        }
    }
    kept.sort_by(|a, b| a.z0.total_cmp(&b.z0).then(a.x0.total_cmp(&b.x0)));
    *o = kept;
}

/// Split a blob's box where a row (sill) or a column (pier) is nearly empty, recursively.
fn split(
    label: &[u32],
    w: usize,
    id: u32,
    b: [usize; 4],
    ppm: f64,
    out: &mut Vec<[usize; 4]>,
    depth: u32,
) {
    let (bw, bh) = (b[2] - b[0] + 1, b[3] - b[1] + 1);
    let min_part = (0.4 * ppm) as usize;
    if depth > 12 || (bw < 2 * min_part && bh < 2 * min_part) {
        out.push(b);
        return;
    }
    let count = |x0: usize, y0: usize, x1: usize, y1: usize| {
        let mut n = 0usize;
        for y in y0..=y1 {
            for x in x0..=x1 {
                n += (label[y * w + x] == id) as usize;
            }
        }
        n
    };
    // the emptiest row / column away from the box ends
    let mut best: Option<(f64, bool, usize)> = None; // (fill, is_row, index)
    if bh >= 2 * min_part {
        for y in b[1] + min_part..=b[3] - min_part {
            let f = count(b[0], y, b[2], y) as f64 / bw as f64;
            if best.is_none_or(|bb| f < bb.0) {
                best = Some((f, true, y));
            }
        }
    }
    if bw >= 2 * min_part {
        for x in b[0] + min_part..=b[2] - min_part {
            let f = count(x, b[1], x, b[3]) as f64 / bh as f64;
            if best.is_none_or(|bb| f < bb.0) {
                best = Some((f, false, x));
            }
        }
    }
    match best {
        Some((f, is_row, i)) if f < 0.25 => {
            let (a, c) = if is_row {
                ([b[0], b[1], b[2], i - 1], [b[0], i + 1, b[2], b[3]])
            } else {
                ([b[0], b[1], i - 1, b[3]], [i + 1, b[1], b[2], b[3]])
            };
            for part in [a, c] {
                if let Some(t) = tighten(label, w, id, part) {
                    split(label, w, id, t, ppm, out, depth + 1);
                }
            }
        }
        _ => out.push(trim(label, w, id, b)),
    }
}

/// Peel off edge columns and rows that are mostly empty (a seam or railing left hanging on).
fn trim(label: &[u32], w: usize, id: u32, mut b: [usize; 4]) -> [usize; 4] {
    let col = |x: usize, b: &[usize; 4]| {
        (b[1]..=b[3]).filter(|&y| label[y * w + x] == id).count() as f64 / (b[3] - b[1] + 1) as f64
    };
    let row = |y: usize, b: &[usize; 4]| {
        (b[0]..=b[2]).filter(|&x| label[y * w + x] == id).count() as f64 / (b[2] - b[0] + 1) as f64
    };
    for _ in 0..4 {
        while b[2] > b[0] && col(b[0], &b) < 0.25 {
            b[0] += 1;
        }
        while b[2] > b[0] && col(b[2], &b) < 0.25 {
            b[2] -= 1;
        }
        while b[3] > b[1] && row(b[1], &b) < 0.25 {
            b[1] += 1;
        }
        while b[3] > b[1] && row(b[3], &b) < 0.25 {
            b[3] -= 1;
        }
    }
    b
}

/// Shrink a box to the blob pixels inside it.
fn tighten(label: &[u32], w: usize, id: u32, b: [usize; 4]) -> Option<[usize; 4]> {
    if b[2] < b[0] || b[3] < b[1] {
        return None;
    }
    let mut t = [usize::MAX, usize::MAX, 0, 0];
    for y in b[1]..=b[3] {
        for x in b[0]..=b[2] {
            if label[y * w + x] == id {
                t = [t[0].min(x), t[1].min(y), t[2].max(x), t[3].max(y)];
            }
        }
    }
    (t[0] != usize::MAX).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A beige wall 12 x 9 m at 20 px/m with a 3 x 2 grid of windows (1.2 x 1.5 m), two of
    /// them joined by a dark band one pixel row high, a door on the ground and a tree.
    #[test]
    fn finds_a_window_grid_and_a_door() {
        let ppm = 20.0;
        let (w, h) = (240usize, 180usize);
        let mut img = vec![0u8; w * h * 3];
        let mut paint = |x0: f64, z0: f64, x1: f64, z1: f64, c: [u8; 3]| {
            for y in 0..h {
                for x in 0..w {
                    let (xm, zm) = (x as f64 / ppm, (h - 1 - y) as f64 / ppm);
                    if xm >= x0 && xm < x1 && zm >= z0 && zm < z1 {
                        let i = (y * w + x) * 3;
                        img[i..i + 3].copy_from_slice(&c);
                    }
                }
            }
        };
        paint(0.0, 0.0, 12.0, 9.0, [205, 190, 160]);
        let glass = [45, 55, 65];
        for row in 0..2 {
            for col in 0..3 {
                let x = 1.5 + col as f64 * 3.5;
                let z = 3.6 + row as f64 * 3.0;
                paint(x, z, x + 1.2, z + 1.5, glass);
            }
        }
        // a dark seam linking two windows of the top row (they must still come out as two)
        paint(2.7, 7.3, 5.0, 7.4, glass);
        paint(5.4, 0.0, 6.6, 2.3, [70, 50, 40]); // door
        paint(9.0, 0.0, 10.6, 2.6, [60, 120, 50]); // a tree in front
        let f = find(&img, w, h, ppm, 0.5);
        let wins = f.openings.iter().filter(|o| o.kind == Kind::Window).count();
        let doors = f.openings.iter().filter(|o| o.kind == Kind::Door).count();
        assert_eq!(wins, 6, "{f:?}");
        assert_eq!(doors, 1, "{f:?}");
        assert_eq!(f.storeys, 2);
        assert!((f.storey_pitch.unwrap() - 3.0).abs() < 0.2);
        assert!((f.bay_pitch.unwrap() - 3.5).abs() < 0.2, "{f:?}");
    }
}
