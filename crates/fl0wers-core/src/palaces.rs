// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Balyans' palaces on the Bosphorus, on the outlines the map gives them (see
//! landmarks.rs).
//!
//! Dolmabahçe has three storeys under a lead roof hidden by an ornate parapet that runs round
//! all of it; the middle of the Mabeyn's fronts has four plain marble columns on each of two
//! storeys, Ionic below and Corinthian above, under a triangular pediment; the Ceremonial Hall
//! is twice as high as the wings, 25 x 37 m within, and its dome, 36 m high inside, is under a
//! pyramid roof and not seen from without; the harem's garden walls are plain but for window
//! frames and pilasters (islamansiklopedisi.org.tr; nalanyilmaz.blogspot.com, after
//! G. Göncü's guide; msxlabs.org; wikipedia.org). Çırağan's sea front has the same order on
//! both its storeys, arched windows between small columns, and a stair of two arms before the
//! middle (kureansiklopedi.com); forty columns in all (ntv.com.tr). Beylerbeyi has two
//! storeys on a basement, sea front and ends in three parts with the middle one forward, single
//! and paired columns between the windows and at the corners, and a railing round the roof
//! (islamansiklopedisi.org.tr). Küçüksu, 15 x 27 m, has two storeys on a basement and a sea
//! front full of reliefs, its door over a double stair with a pool between the flights
//! (islamansiklopedisi.org.tr; haberturk.com). Heights of storeys, sizes of windows and the like are from the look of it.

use crate::landmarks::{lathe, p3, slab, unit, walls, Built, Site, Skin};
use crate::mesh::{self, Mesh};
use crate::roof::{self, P2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Palace {
    /// The Mabeyn (selamlık), with a temple front to the sea and one to the garden.
    Mabeyn,
    /// The harem and the heir's quarters, plain towards the land.
    Harem,
    /// The Ceremonial Hall (Muayede Salonu).
    Hall,
    Ciragan,
    /// Two storeys on a high basement, columns towards the sea and on both ends.
    Beylerbeyi,
    /// The pavilion of Küçüksu: two storeys on a low basement, much carved towards the sea.
    Kucuksu,
}

const STONE: Skin = ("landmark_palace_stone", [0.93, 0.91, 0.85], 0.8);
const TRIM: Skin = ("landmark_marble", [0.94, 0.93, 0.90], 0.5);
const GLASS: Skin = ("landmark_palace_glass", [0.20, 0.25, 0.30], 0.2);
const LEAD: Skin = ("landmark_palace_lead", [0.55, 0.58, 0.61], 0.6);
const GOLD: Skin = ("landmark_gold", [0.88, 0.66, 0.17], 0.25);
const RELIEF: Skin = ("landmark_palace_relief", [0.80, 0.78, 0.72], 0.8);

/// Storeys: sill and head of the windows; the cornices between; the eaves.
const STOREYS: [(f64, f64); 3] = [(0.9, 3.4), (5.2, 8.7), (10.5, 13.6)];
const BANDS: [f64; 2] = [4.3, 9.6];
const EAVES: f64 = 14.9;
/// The Hall's walls, and the tip of its roof.
const HALL: f64 = 29.0;
const TIP: f64 = 39.0;
/// Which way the sea is, from the palaces of the European shore: a little east of south.
const SEA: P2 = [0.36, -0.93];
/// And from Beylerbeyi, on the other.
const SEA_WEST: P2 = [-0.6, 0.8];
const SEA_KUCUKSU: P2 = [-0.895, 0.446];

pub fn build(what: Palace, site: &Site) -> Option<Built> {
    let mut ring = roof::simplify(site.outer);
    if mesh::signed_area(&ring) < 0.0 {
        ring.reverse();
    }
    let bay = (what == Palace::Hall)
        .then(|| round_bay(&mut ring))
        .flatten();
    let block = match what {
        Palace::Hall => Some(hall_block(&ring, bay)?),
        _ => None,
    };
    let area = mesh::signed_area(&ring).abs();
    let sizes = if what == Palace::Kucuksu {
        300.0..700.0
    } else {
        1500.0..12_000.0
    };
    if !sizes.contains(&area) || !site.holes.is_empty() {
        return None;
    }
    let mut b = Built::default();
    walls(b.of(STONE), &ring, 0.0, EAVES);
    let n = ring.len();
    let side = |i: usize| (ring[i], ring[(i + 1) % n]);
    let out = |i: usize| {
        let (u, _) = unit(side(i).0, side(i).1);
        [u[1], -u[0]]
    };
    let sea = match what {
        Palace::Beylerbeyi => SEA_WEST,
        Palace::Kucuksu => SEA_KUCUKSU,
        _ => SEA,
    };
    let to_sea = |i: usize| out(i)[0] * sea[0] + out(i)[1] * sea[1];
    // the bay in the middle of a front: of the long walls that look one way the one nearest to
    // the middle
    let middle = |way: f64| {
        let along = [-sea[1], sea[0]];
        let (lo, hi) = ring
            .iter()
            .map(|p| p[0] * along[0] + p[1] * along[1])
            .fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
        (0..n)
            .filter(|&i| {
                let l = unit(side(i).0, side(i).1).1;
                to_sea(i) * way > 0.94 && l >= if what == Palace::Kucuksu { 5.0 } else { 13.0 }
            })
            .map(|i| {
                let (p, q) = side(i);
                let s = (p[0] + q[0]) / 2.0 * along[0] + (p[1] + q[1]) / 2.0 * along[1];
                (i, (s - (lo + hi) / 2.0).abs())
            })
            .filter(|x| x.1 < 14.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|x| x.0)
    };
    let portals: Vec<usize> = match what {
        Palace::Mabeyn => [middle(1.0), middle(-1.0)].into_iter().flatten().collect(),
        Palace::Harem | Palace::Ciragan | Palace::Kucuksu => middle(1.0).into_iter().collect(),
        Palace::Hall | Palace::Beylerbeyi => Vec::new(),
    };
    for i in 0..n {
        let (p, q) = side(i);
        let columns = match what {
            Palace::Ciragan if to_sea(i) > 0.94 => 1,
            // (each end is a front of three parts too)
            Palace::Beylerbeyi if to_sea(i) > -0.5 => 2,
            Palace::Kucuksu if to_sea(i) > 0.5 => CARVED,
            Palace::Kucuksu => CARVED + 1,
            _ => 0,
        };
        // what of it is not behind the walls of the Hall proper
        let hidden = |t: f64| {
            let x = [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
            block.is_some_and(|b| roof::contains(&b, x) || roof::dist_to_ring(&b, x) < 0.6)
        };
        const CUTS: usize = 60;
        let mut from = None;
        for k in 0..=CUTS {
            let seen = k < CUTS && !hidden((k as f64 + 0.5) / CUTS as f64);
            match (seen, from) {
                (true, None) => from = Some(k),
                (false, Some(f)) => {
                    let [a, z] =
                        [f, k].map(|k| crate::landmarks::lerp(p, q, k as f64 / CUTS as f64));
                    front(&mut b, a, z, columns, portals.contains(&i));
                    from = None;
                }
                _ => {}
            }
        }
    }
    // the roof, low behind the parapet
    let (pitch, most) = (0.27, 11.0);
    match crate::skeleton::roof(&ring, &[], most) {
        Some(r) => {
            let m = b.of(LEAD);
            for s in &r.sides {
                let at = |k: usize| p3(s[k].0, EAVES + s[k].1 * pitch);
                for k in 1..s.len() - 1 {
                    m.tri(at(0), at(k), at(k + 1));
                }
            }
            for t in &r.top {
                roof::flat_top(t, &[], EAVES + most * pitch, m);
            }
        }
        None => {
            roof::flat_top(&ring, &[], EAVES, b.of(LEAD));
        }
    }
    if let Some(block) = &block {
        hall(&mut b, block);
    }
    if what == Palace::Kucuksu {
        // a pavilion, not a palace: a low basement and lower storeys
        let base = BANDS[0] + 0.35;
        for p in b.0.iter_mut().flat_map(|(_, m)| &mut m.positions) {
            let z = f64::from(p[2]);
            p[2] = (z.min(base) * 0.58 + (z - base).max(0.0) * 0.9) as f32;
        }
    }
    Some(b)
}

const CARVED: usize = 3;

/// One wall of three storeys, from `a` to `q`, outside on its right. `columns`: 0 for none, 1
/// for single ones, 2 for pairs at the corners, CARVED for none but reliefs round the windows.
fn front(b: &mut Built, a: P2, q: P2, columns: usize, portal: bool) {
    let (u, l) = unit(a, q);
    if l < 0.3 {
        return;
    }
    let out = [u[1], -u[0]];
    let at = |s: f64, t: f64| [a[0] + u[0] * s + out[0] * t, a[1] + u[1] * s + out[1] * t];
    // plinth, cornices between the storeys and at the eaves, and the parapet
    let trim = b.of(TRIM);
    for (z0, z1, deep) in [
        (0.0, 0.5, 0.5),
        (BANDS[0], BANDS[0] + 0.35, 0.5),
        (BANDS[1], BANDS[1] + 0.35, 0.5),
        (EAVES - 0.7, EAVES - 0.3, 0.7),
        (EAVES - 0.3, EAVES + 0.1, 1.3),
        (EAVES + 0.95, EAVES + 1.15, 0.5),
    ] {
        slab(trim, at(l / 2.0, 0.0), u, l + deep, deep, z0, z1);
    }
    // (two windows between columns, where there are any)
    let carved = columns == CARVED;
    // (nothing before the walls, only on them)
    let columns = if columns >= CARVED { 0 } else { columns };
    let pairs = columns == 2;
    let columns = columns > 0 && l > if pairs { 5.0 } else { 9.0 };
    let bays = if columns {
        2 * (l / 6.2).round().max(1.0) as usize
    } else {
        (l / 3.7).round().max(1.0) as usize
    };
    let step = l / bays as f64;
    // the parapet's balusters
    let posts = (l / 0.9).ceil().max(1.0) as usize;
    for k in 0..posts {
        let s = (k as f64 + 0.5) * l / posts as f64;
        let big = k % 5 == 2;
        let (w, top) = if big { (0.5, 1.45) } else { (0.22, 0.95) };
        slab(trim, at(s, 0.0), u, w, w.min(0.4), EAVES + 0.1, EAVES + top);
    }
    // pilasters (or whole columns) on the two upper storeys, windows between them
    for k in 0..=bays {
        let s = (k as f64 * step).max(0.25).min((l - 0.25).max(0.25));
        if columns && k % 2 == 0 {
            for (z0, z1) in [(BANDS[0] + 0.35, BANDS[1]), (BANDS[1] + 0.35, EAVES - 0.7)] {
                column(trim, at(s, 0.35), 0.3, z0, z1, 8);
                if pairs && (k == 0 || k == bays) {
                    let s = if k == 0 { s + 0.75 } else { s - 0.75 };
                    column(trim, at(s, 0.35), 0.3, z0, z1, 8);
                }
            }
        } else if l > 1.8 {
            slab(
                trim,
                at(s, 0.0),
                u,
                0.45,
                0.36,
                BANDS[0] + 0.35,
                EAVES - 0.7,
            );
        }
    }
    if l < 2.2 {
        return;
    }
    for k in 0..bays {
        let s = (k as f64 + 0.5) * step;
        for (f, (z0, z1)) in STOREYS.into_iter().enumerate() {
            let w = (step - 1.3).clamp(0.7, 1.55);
            let foot = at(s, 0.0);
            if carved && f > 0 {
                let z = (z0 - 0.35, z1 + 0.5);
                pane(b.of(RELIEF), foot, u, w + 1.1, z, true, 0.03);
                disc(b.of(TRIM), at(s, 0.09), u, z1 + 0.42, 0.24);
            }
            // a frame of marble, the glass in it round-headed above the ground floor
            pane(
                b.of(TRIM),
                foot,
                u,
                w + 0.5,
                (z0 - 0.25, z1 + 0.3),
                f > 0,
                0.06,
            );
            pane(b.of(GLASS), foot, u, w, (z0, z1), f > 0, 0.1);
            slab(b.of(TRIM), at(s, 0.1), u, w + 0.7, 0.4, z0 - 0.4, z0 - 0.2);
        }
    }
    match (portal, columns) {
        (true, false) if carved => horseshoe(b, at(l / 2.0, 0.0), u, out),
        (true, false) => temple(b, at(l / 2.0, 0.0), u, out),
        (true, true) => stair(b.of(TRIM), at(l / 2.0, 0.0), u, out),
        _ => {}
    }
}

/// Four columns on each of two storeys before the middle of a front, their beams, a balcony
/// between, and a pediment over the eaves.
fn temple(b: &mut Built, c: P2, u: P2, out: P2) {
    let at = |s: f64, t: f64| [c[0] + u[0] * s + out[0] * t, c[1] + u[1] * s + out[1] * t];
    let (half, deep) = (5.7, 2.2);
    let m = b.of(TRIM);
    slab(
        m,
        at(0.0, deep / 2.0),
        u,
        2.0 * half + 1.2,
        deep + 0.8,
        0.0,
        0.6,
    );
    for s in [-half, -half / 3.0, half / 3.0, half] {
        column(m, at(s, deep), 0.42, 0.6, BANDS[1] - 0.5, 12);
        column(m, at(s, deep), 0.36, BANDS[1] + 0.35, EAVES - 0.7, 12);
    }
    slab(
        m,
        at(0.0, deep / 2.0),
        u,
        2.0 * half + 1.1,
        deep + 1.1,
        BANDS[1] - 0.5,
        BANDS[1] + 0.35,
    );
    slab(
        m,
        at(0.0, deep),
        u,
        2.0 * half,
        0.16,
        BANDS[1] + 1.2,
        BANDS[1] + 1.35,
    );
    slab(
        m,
        at(0.0, deep / 2.0),
        u,
        2.0 * half + 1.3,
        deep + 1.3,
        EAVES - 0.7,
        EAVES + 0.3,
    );
    // the pediment: a gable to the front, its roof running back to the wall
    let (w, z, h) = (half + 0.75, EAVES + 0.3, 2.9);
    let (f, r) = (deep + 0.65, -1.5);
    let v = |s: f64, t: f64, z: f64| p3(at(s, t), z);
    m.tri(v(-w, f, z), v(w, f, z), v(0.0, f, z + h));
    m.tri(v(w, r, z), v(-w, r, z), v(0.0, r, z + h));
    let lead = b.of(LEAD);
    lead.quad(v(w, f, z), v(w, r, z), v(0.0, r, z + h), v(0.0, f, z + h));
    lead.quad(v(-w, r, z), v(-w, f, z), v(0.0, f, z + h), v(0.0, r, z + h));
    // its field, a shade deeper, and the gilded arms in it
    let field = b.of(STONE);
    let i = f + 0.03;
    field.tri(
        v(-w + 1.6, i, z + 0.35),
        v(w - 1.6, i, z + 0.35),
        v(0.0, i, z + h - 0.45),
    );
    disc(b.of(RELIEF), at(0.0, i + 0.03), u, z + 1.05, 0.6);
}

/// A landing before the first floor and a flight down from it to either side.
fn stair(m: &mut Mesh, c: P2, u: P2, out: P2) {
    let at = |s: f64, t: f64| [c[0] + u[0] * s + out[0] * t, c[1] + u[1] * s + out[1] * t];
    let (top, half, wide) = (BANDS[0] + 0.35, 3.0, 3.0);
    slab(m, at(0.0, wide / 2.0), u, 2.0 * half, wide, 0.0, top);
    let steps = 14;
    for side in [-1.0, 1.0] {
        for k in 0..steps {
            let s = side * (half + (k as f64 + 0.5) * 0.5);
            let z = top * (1.0 - (k + 1) as f64 / (steps + 1) as f64);
            slab(m, at(s, wide / 2.0), u, 0.5, wide, 0.0, z);
            slab(m, at(s, wide - 0.1), u, 0.12, 0.12, z, z + 1.0);
        }
    }
    for k in 0..=12 {
        let s = -half + 0.1 + k as f64 * (2.0 * half - 0.2) / 12.0;
        slab(m, at(s, wide - 0.1), u, 0.16, 0.16, top, top + 0.9);
    }
    slab(
        m,
        at(0.0, wide - 0.1),
        u,
        2.0 * half,
        0.26,
        top + 0.9,
        top + 1.05,
    );
}

/// The stairs of Küçüksu, where the map has them: from a landing before the door a flight
/// curves down on either side and parts in two. (The pool between them is on the map.)
fn horseshoe(b: &mut Built, c: P2, u: P2, out: P2) {
    let at = |s: f64, t: f64| [0, 1].map(|k| c[k] + u[k] * s + out[k] * t);
    let m = b.of(TRIM);
    let top = BANDS[0] + 0.35;
    slab(m, at(0.0, 1.2), u, 3.8, 2.4, 0.0, top);
    let line = [(1.7, 1.4), (3.1, 1.8), (4.0, 2.8), (4.2, 4.1)];
    for side in [-1.0, 1.0] {
        let mut left = 10;
        for (w, n) in line.windows(2).zip([4, 3, 3]) {
            let (p, q) = (at(side * w[0].0, w[0].1), at(side * w[1].0, w[1].1));
            let (d, l) = unit(p, q);
            for k in 0..n {
                let s = (k as f64 + 0.5) * l / n as f64;
                let x = [0, 1].map(|j| p[j] + d[j] * s);
                left -= 1;
                let z = top * (5 + left) as f64 / 15.0;
                slab(m, x, d, l / n as f64 + 0.25, 1.5, 0.0, z);
                let o = [d[1] * side, -d[0] * side];
                for r in [-0.68, 0.68] {
                    slab(
                        m,
                        [x[0] + o[0] * r, x[1] + o[1] * r],
                        d,
                        0.14,
                        0.14,
                        z,
                        z + 1.5,
                    );
                }
            }
        }
        // the last five steps, to either side
        slab(m, at(side * 4.2, 4.8), u, 1.5, 1.4, 0.0, top / 3.0);
        for k in 0..5 {
            for way in [-1.0, 1.0] {
                let s = side * 4.2 + way * (0.75 + 0.3 * (k as f64 + 0.5));
                slab(
                    m,
                    at(s, 4.8),
                    u,
                    0.3,
                    1.4,
                    0.0,
                    top / 3.0 * (4 - k) as f64 / 5.0,
                );
            }
        }
    }
    // (the rail of the landing)
    for k in 0..=8 {
        slab(
            m,
            at(k as f64 * 0.45 - 1.8, 2.3),
            u,
            0.16,
            0.16,
            top,
            top + 0.9,
        );
    }
    slab(m, at(0.0, 2.3), u, 3.8, 0.24, top + 0.9, top + 1.05);
}

/// Takes a round bay off the outline (a run of short sides): before the Hall the map has the
/// stairs there. Its middle.
fn round_bay(ring: &mut Vec<P2>) -> Option<P2> {
    let n = ring.len();
    let short = |i: usize| unit(ring[i % n], ring[(i + 1) % n]).1 < 2.6;
    let start = (0..n).find(|&i| !short(i + n - 1) && (i..i + 6).all(short))?;
    let sides = (start..start + n).take_while(|&i| short(i)).count();
    if sides + 3 >= n {
        return None;
    }
    let run: Vec<P2> = (start..=start + sides).map(|i| ring[i % n]).collect();
    let mid = [0, 1].map(|k| (run[0][k] + run[sides][k]) / 2.0);
    ring.retain(|p| !run.contains(p));
    Some(mid)
}

/// Where the Hall proper stands on its outline: between the sea front and the garden wall,
/// counterclockwise from the seaward corner on the left.
fn hall_block(ring: &[P2], bay: Option<P2>) -> Option<[P2; 4]> {
    let c = roof::centroid(ring);
    let n = ring.len();
    let shore = unit([0.0; 2], SEA).0;
    // square to the longest wall along the shore on the land side
    let (p, q, wide) = (0..n)
        .map(|i| (ring[i], ring[(i + 1) % n]))
        .map(|(p, q)| (p, q, unit(p, q)))
        .filter(|(_, _, (u, _))| u[1] * shore[0] - u[0] * shore[1] < -0.9)
        .map(|(p, q, (_, l))| (p, q, l))
        .max_by(|a, b| a.2.total_cmp(&b.2))?;
    let u = unit(q, p).0;
    let v = [u[1], -u[0]]; // to the sea
    let rel = |p: &P2| {
        let d = [p[0] - c[0], p[1] - c[1]];
        (d[0] * u[0] + d[1] * u[1], d[0] * v[0] + d[1] * v[1])
    };
    if wide < 25.0 {
        return None;
    }
    // as near to the axis of the stairs as the garden wall lets it
    let (s0, s1) = (rel(&q).0, rel(&p).0);
    let half = (wide / 2.0).min(20.0);
    let axis = bay.map_or((s0 + s1) / 2.0, |p| rel(&p).0);
    let mid = axis.max(s0 + half).min(s1 - half);
    let front = (0..n)
        .map(|i| (rel(&ring[i]), rel(&ring[(i + 1) % n])))
        .filter(|(a, b)| a.0.min(b.0) < mid + 0.5 * half && a.0.max(b.0) > mid - 0.5 * half)
        .map(|(a, b)| a.1.max(b.1))
        .fold(f64::MIN, f64::max)
        + 0.3;
    let deep = (front - rel(&p).1).min(43.0);
    let at = |s: f64, t: f64| [0, 1].map(|k| c[k] + u[k] * (mid + s) + v[k] * (front - t));
    (deep > 20.0).then(|| {
        [
            at(-half, 0.0),
            at(half, 0.0),
            at(half, deep),
            at(-half, deep),
        ]
    })
}

/// The Ceremonial Hall: a block over the wings, a row of great windows under its eaves, giant
/// columns towards the sea, and a pyramid roof with a break in its slope.
fn hall(b: &mut Built, block: &[P2; 4]) {
    let v = [1, 2].map(|k| block[k]);
    let v = unit(v[1], v[0]).0; // to the sea
    walls(b.of(STONE), block, 0.0, HALL);
    for k in 0..4 {
        let (p, q) = (block[k], block[(k + 1) % 4]);
        let (d, l) = unit(p, q);
        let o = [d[1], -d[0]];
        let on = |s: f64, t: f64| [p[0] + d[0] * s + o[0] * t, p[1] + d[1] * s + o[1] * t];
        let sea = o[0] * v[0] + o[1] * v[1] > 0.9;
        let land = o[0] * v[0] + o[1] * v[1] < -0.9;
        let trim = b.of(TRIM);
        for (z0, z1, w) in [
            (EAVES + 1.6, EAVES + 2.1, 0.7),
            (HALL - 1.6, HALL - 1.0, 0.8),
            (HALL - 0.6, HALL, 1.8),
            (HALL + 1.2, HALL + 1.45, 0.6),
        ] {
            slab(trim, on(l / 2.0, 0.0), d, l + w, w, z0, z1);
        }
        let posts = (l / 1.0).round() as usize;
        for j in 0..posts {
            let s = (j as f64 + 0.5) * l / posts as f64;
            let big = j % 6 == 3;
            let (w, z) = if big { (0.6, 2.0) } else { (0.26, 1.2) };
            slab(trim, on(s, 0.0), d, w, 0.45, HALL, HALL + z);
        }
        let bays = 5;
        let step = l / bays as f64;
        for j in 0..=bays {
            let s = (j as f64 * step).max(0.6).min(l - 0.6);
            // giant columns before the sea front, pilasters elsewhere
            if sea {
                column(trim, on(s, 0.9), 0.7, 0.5, HALL - 1.6, 14);
            } else {
                slab(trim, on(s, 0.0), d, 1.1, 0.6, EAVES + 2.1, HALL - 1.6);
            }
        }
        for j in 0..bays {
            let foot = on((j as f64 + 0.5) * step, 0.0);
            let w = step - 3.6;
            let z = (EAVES + 3.4, HALL - 3.0);
            pane(
                b.of(TRIM),
                foot,
                d,
                w + 0.8,
                (z.0 - 0.4, z.1 + 0.45),
                true,
                0.06,
            );
            pane(b.of(GLASS), foot, d, w, z, true, 0.12);
            if sea || land {
                let z = (4.4, 13.8);
                pane(
                    b.of(TRIM),
                    foot,
                    d,
                    w + 0.8,
                    (z.0 - 0.4, z.1 + 0.45),
                    true,
                    0.06,
                );
                pane(b.of(GLASS), foot, d, w, z, true, 0.12);
            }
        }
        if sea {
            slab(
                b.of(TRIM),
                on(l / 2.0, 0.6),
                d,
                l,
                1.9,
                HALL - 1.7,
                HALL - 0.6,
            );
            // the stairs to the quay
            for k in 0..6 {
                let t = 5.4 - k as f64 * 0.7;
                let z = 0.35 * (k + 1) as f64;
                slab(
                    b.of(TRIM),
                    on(l / 2.0, t / 2.0),
                    d,
                    16.0 + 2.0 * t,
                    t,
                    0.0,
                    z,
                );
            }
        }
    }
    // the roof: steep, then flatter, to a point
    let m = b.of(LEAD);
    let tip = roof::centroid(block);
    let inner = |x: f64| block.map(|p| [0, 1].map(|k| p[k] + (tip[k] - p[k]) * x));
    let (low, high) = (inner(0.02), inner(0.42));
    for k in 0..4 {
        let j = (k + 1) % 4;
        m.quad(
            p3(low[k], HALL),
            p3(low[j], HALL),
            p3(high[j], HALL + 6.6),
            p3(high[k], HALL + 6.6),
        );
        m.tri(
            p3(high[k], HALL + 6.6),
            p3(high[j], HALL + 6.6),
            p3(tip, TIP),
        );
    }
    let finial = [
        (0.3, TIP - 0.3),
        (0.3, TIP + 0.8),
        (0.6, TIP + 1.4),
        (0.1, TIP + 2.0),
        (0.0, TIP + 3.6),
    ];
    lathe(b.of(GOLD), tip, &finial, 8, 0.0);
}

/// A column with its base and capital.
pub fn column(m: &mut Mesh, c: P2, r: f64, z0: f64, z1: f64, seg: usize) {
    let profile = [
        (r * 1.35, z0),
        (r * 1.35, z0 + r * 0.6),
        (r, z0 + r * 0.9),
        (r * 0.86, z1 - r * 1.8),
        (r * 1.35, z1 - r * 0.4),
        (r * 1.35, z1),
    ];
    lathe(m, c, &profile, seg, 0.0);
}

/// A window on the wall whose foot is `c` (the wall runs along `u`, outside on its right),
/// `off` before it: square, or with a round head.
pub fn pane(m: &mut Mesh, c: P2, u: P2, wide: f64, (z0, z1): (f64, f64), round: bool, off: f64) {
    let out = [u[1], -u[0]];
    let half = wide / 2.0;
    let at = |s: f64, z: f64| {
        p3(
            [
                c[0] + u[0] * s + out[0] * off,
                c[1] + u[1] * s + out[1] * off,
            ],
            z,
        )
    };
    if !round {
        m.quad(at(-half, z0), at(half, z0), at(half, z1), at(-half, z1));
        return;
    }
    let spring = z1 - half;
    m.quad(
        at(-half, z0),
        at(half, z0),
        at(half, spring),
        at(-half, spring),
    );
    let head = |k: usize| {
        let a = k as f64 / 6.0 * std::f64::consts::PI;
        at(half * a.cos(), spring + half * a.sin())
    };
    for k in 0..6 {
        m.tri(at(0.0, spring), head(k), head(k + 1));
    }
}

pub fn disc(m: &mut Mesh, c: P2, u: P2, z: f64, r: f64) {
    let at = |k: usize| {
        let a = k as f64 / 20.0 * std::f64::consts::TAU;
        p3(
            [c[0] + u[0] * r * a.cos(), c[1] + u[1] * r * a.cos()],
            z + r * a.sin(),
        )
    };
    for k in 0..20 {
        m.tri(p3(c, z), at(k), at(k + 1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An outline along the shore: `along` and `out` (to the sea) of each corner.
    fn plan(p: &[P2]) -> Vec<P2> {
        let v = {
            let l = SEA[0].hypot(SEA[1]);
            [SEA[0] / l, SEA[1] / l]
        };
        let u = [-v[1], v[0]];
        p.iter()
            .map(|q| [u[0] * q[0] + v[0] * q[1], u[1] * q[0] + v[1] * q[1]])
            .collect()
    }

    fn made(what: Palace, ring: &[P2]) -> Option<Built> {
        build(
            what,
            &Site {
                outer: ring,
                holes: &[],
                inside: &[],
                xy: &|_, _| [0.0, 0.0],
                ground: &|_| 0.0,
                height: None,
            },
        )
    }

    fn top(b: &Built) -> f32 {
        b.0.iter()
            .filter_map(|(_, m)| m.bounds())
            .fold(0.0, |a, x| a.max(x.1[2]))
    }

    fn triangles(b: &Built, skin: &str) -> usize {
        b.0.iter()
            .filter(|(s, _)| s.0 == skin)
            .map(|(_, m)| m.indices.len() / 3)
            .sum()
    }

    #[test]
    fn a_wing_has_its_temple_fronts_in_the_middle() {
        // 90 x 40 m, the middle 28 m brought forward by 4 m on the sea side
        let ring = plan(&[
            [-45.0, 20.0],
            [-45.0, -20.0],
            [45.0, -20.0],
            [45.0, 20.0],
            [14.0, 20.0],
            [14.0, 24.0],
            [-14.0, 24.0],
            [-14.0, 20.0],
        ]);
        let b = made(Palace::Mabeyn, &ring).unwrap();
        assert!((17.0..19.5).contains(&top(&b)), "{}", top(&b));
        // two pediments: before the bay to the sea, and on the one long wall to the garden
        assert_eq!(triangles(&b, "landmark_palace_relief"), 40);
        let relief = b.0.iter().find(|(s, _)| s.0 == "landmark_palace_relief");
        let l = SEA[0].hypot(SEA[1]);
        for p in &relief.unwrap().1.positions {
            let [x, y] = [p[0], p[1]].map(f64::from);
            let to_sea = (x * SEA[0] + y * SEA[1]) / l;
            let along = (y * SEA[0] - x * SEA[1]) / l;
            assert!(!(-20.0..=24.0).contains(&to_sea), "{to_sea}");
            assert!(along.abs() < 0.7, "{along}");
        }
        // a shed is no palace
        assert!(made(
            Palace::Mabeyn,
            &plan(&[[0.0, 0.0], [0.0, 9.0], [-9.0, 9.0], [-9.0, 0.0]])
        )
        .is_none());
    }

    #[test]
    fn the_hall_is_twice_as_high_and_ends_in_a_point() {
        let ring = plan(&[[-32.0, 25.0], [-32.0, -21.0], [32.0, -21.0], [32.0, 25.0]]);
        let b = made(Palace::Hall, &ring).unwrap();
        assert!((top(&b) - (TIP as f32 + 3.6)).abs() < 1e-3);
        assert!((HALL / EAVES - 2.0).abs() < 0.1);
        // all of it over the outline, the stairs and columns apart
        let stone =
            b.0.iter()
                .find(|(s, _)| s.0 == "landmark_palace_stone")
                .unwrap();
        for p in &stone.1.positions {
            let q = [p[0] as f64, p[1] as f64];
            assert!(roof::contains(&ring, q) || roof::dist_to_ring(&ring, q) < 0.35);
        }
        // glass looks out of the walls it is in
        let glass =
            b.0.iter()
                .find(|(s, _)| s.0 == "landmark_palace_glass")
                .unwrap();
        for (p, n) in glass.1.positions.iter().zip(&glass.1.normals) {
            let q = [p[0] - n[0], p[1] - n[1]].map(f64::from);
            assert!(roof::contains(&ring, q), "{p:?} {n:?}");
        }
    }

    #[test]
    fn the_round_bay_before_the_hall_is_its_stairs() {
        let mut p = vec![[-23.0, 30.0], [-23.0, -30.0], [23.0, -30.0], [23.0, 30.0]];
        for k in 0..=10 {
            let a = k as f64 / 10.0 * std::f64::consts::PI;
            p.push([5.0 * a.cos() - 1.0, 30.0 + 5.0 * a.sin()]);
        }
        let mut ring = plan(&p);
        let mid = round_bay(&mut ring).unwrap();
        assert_eq!(ring.len(), 4);
        assert!(unit(mid, plan(&[[-1.0, 30.0]])[0]).1 < 1e-6);
        // a plain outline has none
        assert!(round_bay(&mut ring).is_none() && ring.len() == 4);
    }

    #[test]
    fn ciragan_has_stairs_and_no_pediment() {
        let ring = plan(&[[-18.0, 21.0], [-18.0, -30.0], [18.0, -30.0], [18.0, 21.0]]);
        let b = made(Palace::Ciragan, &ring).unwrap();
        assert_eq!(triangles(&b, "landmark_palace_relief"), 0);
        // the stairs stand 3 m before the sea front, nothing does before the others
        let trim = b.0.iter().find(|(s, _)| s.0 == "landmark_marble").unwrap();
        let l = SEA[0].hypot(SEA[1]);
        let far = trim
            .1
            .positions
            .iter()
            .map(|p| (f64::from(p[0]) * SEA[0] + f64::from(p[1]) * SEA[1]) / l);
        let (lo, hi) = far.fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
        assert!((hi - 24.0).abs() < 0.1 && lo > -31.0, "{lo} {hi}");
    }

    #[test]
    fn the_pavilion_of_kucuksu_is_low_and_has_its_stairs_to_the_sea() {
        // as it is mapped, from its north-eastern corner
        let ring = [
            [0.0, 0.0],
            [-4.5, -8.3],
            [-4.1, -10.0],
            [-4.3, -12.1],
            [-5.5, -14.1],
            [-7.5, -15.0],
            [-12.3, -24.7],
            [-26.0, -17.9],
            [-25.9, -13.8],
            [-23.8, -10.3],
            [-21.3, -9.3],
            [-19.7, -5.8],
            [-18.1, -2.2],
            [-18.8, 0.6],
            [-18.1, 2.5],
            [-16.2, 4.6],
            [-14.6, 5.3],
            [-13.5, 7.2],
        ];
        let b = made(Palace::Kucuksu, &ring).unwrap();
        assert!((12.0..15.0).contains(&top(&b)), "{}", top(&b));
        let far = |v: P2| {
            let all = b.0.iter().flat_map(|(_, m)| &m.positions);
            all.map(|p| f64::from(p[0]) * v[0] + f64::from(p[1]) * v[1])
                .fold(f64::MIN, f64::max)
        };
        // the sea front stands 15 m from the first corner, the stairs 5.5 m before it
        assert!(
            (far(SEA_KUCUKSU) - 20.6).abs() < 0.5,
            "{}",
            far(SEA_KUCUKSU)
        );
        assert!(far(SEA_KUCUKSU.map(|x| -x)) < 2.6);
    }
}
