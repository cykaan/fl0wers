// SPDX-License-Identifier: MIT OR Apache-2.0
//! Statues, tombs and keeps no tag can tell the form of (see landmarks.rs).
//!
//! The Statue of Liberty: 46.05 m from the top of the pedestal, itself 46.94 m, to the torch;
//! 33.86 m from heel to crown, the head 5.26 m, the right arm 12.8 m, the waist 10.67 m wide,
//! the tablet 7.19 x 4.14 x 0.61 m (nps.gov), a crown of seven rays (nps.gov), green copper and
//! a gilt flame. Christ the Redeemer: 30 m on a pedestal of 8 m, 28 m from hand to hand, the
//! tunic 8.5 m wide, the head 3.75 m, of soapstone (structurae.net). The hall of honour of
//! Anıtkabir: a hall within a colonnade of eight square pillars on the short sides and fourteen
//! on the long (hurriyet.com.tr), as high as the map has them. A Japanese keep: a foot of stone,
//! a third of its height, then white walls under one roof over the other, five at Himeji
//! (nippon.com; himejicastle.jp). What is not named here is from the look of it.

use crate::balyan::Frame;
use crate::landmarks::{beam, lathe, p3, slab, walls, Built, Site, Skin};
use crate::mesh::{self, Mesh};
use crate::roof::{self, P2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Monument {
    Liberty,
    Redeemer,
    Anitkabir,
    Keep,
}

const COPPER: Skin = ("landmark_verdigris", [0.50, 0.70, 0.64], 0.7);
const GOLD: Skin = ("landmark_gold", [0.88, 0.66, 0.17], 0.25);
const SOAPSTONE: Skin = ("landmark_soapstone", [0.82, 0.82, 0.77], 0.8);
const TRAVERTINE: Skin = ("landmark_travertine", [0.85, 0.77, 0.61], 0.85);
const TRAVERTINE_DARK: Skin = ("landmark_travertine_dark", [0.69, 0.60, 0.45], 0.85);
const DARK: Skin = ("landmark_opening", [0.16, 0.13, 0.11], 0.7);
const FOOT: Skin = ("landmark_keep_stone", [0.60, 0.58, 0.53], 0.95);
const PLASTER: Skin = ("landmark_plaster", [0.94, 0.94, 0.92], 0.8);
const TILES: Skin = ("landmark_keep_tiles", [0.38, 0.41, 0.45], 0.7);

pub fn build(what: Monument, site: &Site) -> Option<Built> {
    match what {
        Monument::Liberty => liberty(site),
        Monument::Redeemer => redeemer(site),
        Monument::Anitkabir => anitkabir(site),
        Monument::Keep => keep(site),
    }
}

/// A body through ellipses one over the other: how far to the right and out its middle, half
/// width and depth, height of each. `folds` > 0 lets a robe fall in folds.
fn body(m: &mut Mesh, f: &Frame, line: &[[f64; 5]], seg: usize, folds: f64) {
    let at = |[s, t, rs, rt, z]: [f64; 5], k: usize| {
        let a = (k % seg) as f64 / seg as f64 * std::f64::consts::TAU;
        let r = if k.is_multiple_of(2) {
            1.0
        } else {
            1.0 - folds
        };
        // (`at` counts out to the right of u: the other way round for faces that look out)
        p3(f.at(s + r * rs * a.cos(), t - r * rt * a.sin()), z)
    };
    for w in line.windows(2) {
        for k in 0..seg {
            m.quad(at(w[0], k), at(w[0], k + 1), at(w[1], k + 1), at(w[1], k));
        }
    }
    let (a, z) = (line[0], line[line.len() - 1]);
    for k in 0..seg {
        m.tri(p3(f.at(z[0], z[1]), z[4]), at(z, k), at(z, k + 1));
        m.tri(p3(f.at(a[0], a[1]), a[4]), at(a, k + 1), at(a, k));
    }
}

/// A round limb between two points (right, out, up), thinner or thicker towards the end.
fn limb(m: &mut Mesh, f: &Frame, a: [f64; 3], b: [f64; 3], ra: f64, rb: f64) {
    let world = |[s, t, z]: [f64; 3]| {
        let p = f.at(s, t);
        [p[0], p[1], z]
    };
    let (a, b) = (world(a), world(b));
    const N: usize = 6;
    for k in 0..N {
        let at = |i: usize| {
            let t = i as f64 / N as f64;
            [0, 1, 2].map(|j| a[j] + (b[j] - a[j]) * t)
        };
        let half = (ra + (rb - ra) * (k as f64 + 0.5) / N as f64) * 0.88;
        beam(m, at(k), at(k + 1), half);
    }
}

/// The frame of an outline, turned so that it looks as near as can be towards `way`.
fn looking(outer: &[P2], way: P2) -> Option<Frame> {
    let f = Frame::over(outer)?;
    f.sides().into_iter().max_by(|a, b| {
        let near = |g: &Frame| g.out()[0] * way[0] + g.out()[1] * way[1];
        near(a).total_cmp(&near(b))
    })
}

fn liberty(site: &Site) -> Option<Built> {
    // the top of the pedestal: the smallest part of the map in it that is square
    let (_, top) = site
        .inside
        .iter()
        .filter(|(t, _)| t.contains_key("min_height") && t.contains_key("height"))
        .filter(|(_, r)| Frame::over(r).is_some_and(|f| f.long < 1.3 * f.short))
        .min_by(|a, b| {
            let area = |r: &[P2]| mesh::signed_area(r).abs();
            area(&a.1).total_cmp(&area(&b.1))
        })?;
    // she looks out to sea, south-east
    let f = looking(top, [0.7, -0.7])?;
    let z = 46.94;
    let mut b = Built::default();
    let m = b.of(COPPER);
    f.block(m, 6.6, 6.6, z - 0.3, z + 0.6);
    let robe = [
        [0.0, 0.0, 6.0, 5.4, z + 0.5],
        [0.0, 0.0, 5.6, 5.0, z + 4.0],
        [0.1, 0.1, 5.2, 4.7, z + 10.0],
        [0.2, 0.2, 5.3, 4.6, z + 15.0],
        [0.2, 0.2, 5.0, 4.2, z + 20.0],
        [0.0, 0.1, 5.1, 4.0, z + 24.0],
        [-0.1, 0.0, 4.6, 3.1, z + 26.6],
        [-0.2, 0.0, 2.2, 1.9, z + 28.0],
        [-0.2, 0.0, 1.3, 1.4, z + 28.8],
    ];
    body(m, &f, &robe, 28, 0.13);
    // a sash of the robe across it
    limb(m, &f, [-4.4, 1.6, z + 24.5], [4.6, 3.6, z + 15.5], 1.5, 1.7);
    let head = [
        [-0.2, 0.1, 0.9, 1.0, z + 28.4],
        [-0.2, 0.2, 1.5, 1.7, z + 29.8],
        [-0.2, 0.1, 1.7, 1.9, z + 31.4],
        [-0.2, 0.0, 1.6, 1.8, z + 32.9],
        [-0.2, -0.1, 0.8, 0.9, z + 33.86],
    ];
    body(m, &f, &head, 14, 0.0);
    // the crown and its seven rays
    body(
        m,
        &f,
        &[
            [-0.2, 0.2, 2.0, 2.2, z + 32.0],
            [-0.2, 0.2, 2.1, 2.3, z + 32.9],
        ],
        14,
        0.0,
    );
    for k in 0..7 {
        let a = (k as f64 * 30.0 - 90.0f64).to_radians();
        let (s, c) = (a.sin(), a.cos());
        let from = [-0.2 + 1.8 * s, 0.2 + 0.9 * c, z + 32.5 + 0.9 * c];
        let to = [-0.2 + 4.3 * s, 0.2 + 1.9 * c, z + 32.9 + 3.6 * c];
        limb(m, &f, from, to, 0.3, 0.06);
    }
    // the right arm, on the left of who looks at her, and the torch
    limb(
        m,
        &f,
        [-3.6, 0.2, z + 25.6],
        [-5.3, 0.9, z + 31.8],
        2.0,
        1.5,
    );
    limb(
        m,
        &f,
        [-5.3, 0.9, z + 31.4],
        [-4.9, 1.3, z + 38.4],
        1.5,
        0.9,
    );
    let hand = f.at(-4.9, 1.3);
    let torch = [
        (0.35, z + 37.4),
        (0.5, z + 40.6),
        (1.7, z + 41.4),
        (1.75, z + 42.4),
        (1.5, z + 42.4),
        (1.5, z + 41.7),
        (0.0, z + 41.7),
    ];
    lathe(m, hand, &torch, 12, 0.0);
    // the left arm holds the tablet to her side
    limb(m, &f, [4.0, 0.2, z + 25.4], [5.0, 1.4, z + 20.2], 1.7, 1.3);
    limb(m, &f, [5.0, 1.4, z + 20.2], [4.2, 4.2, z + 20.4], 1.3, 0.9);
    slab(m, f.at(4.4, 4.3), f.u, 4.14, 0.61, z + 18.6, z + 25.8);
    let flame = [
        (0.6, z + 41.7),
        (1.25, z + 43.0),
        (1.0, z + 44.3),
        (0.4, z + 45.4),
        (0.0, z + 46.05),
    ];
    lathe(b.of(GOLD), hand, &flame, 9, 0.12);
    Some(b)
}

fn redeemer(site: &Site) -> Option<Built> {
    if !(30.0..160.0).contains(&mesh::signed_area(site.outer).abs()) {
        return None;
    }
    // over the bay, to the east
    let f = looking(site.outer, [1.0, 0.1])?;
    let mut b = Built::default();
    let mut ring = roof::simplify(site.outer);
    if mesh::signed_area(&ring) < 0.0 {
        ring.reverse();
    }
    const Z: f64 = 8.0;
    walls(b.of(FOOT), &ring, 0.0, Z - 0.6);
    roof::flat_top(&ring, &[], Z - 0.6, b.of(FOOT));
    let m = b.of(SOAPSTONE);
    f.block(m, 3.6, 3.4, Z - 0.6, Z + 0.1);
    let robe = [
        [0.0, 0.0, 3.0, 2.9, Z],
        [0.0, 0.0, 2.7, 2.6, Z + 3.0],
        [0.0, 0.0, 2.6, 2.4, Z + 10.0],
        [0.0, 0.0, 2.9, 2.3, Z + 16.0],
        [0.0, 0.0, 3.5, 2.2, Z + 21.0],
        [0.0, 0.0, 4.2, 2.0, Z + 23.6],
        [0.0, 0.0, 2.2, 1.6, Z + 25.4],
        [0.0, 0.1, 0.9, 0.9, Z + 26.2],
    ];
    body(m, &f, &robe, 24, 0.1);
    let head = [
        [0.0, 0.3, 0.8, 0.9, Z + 25.9],
        [0.0, 0.5, 1.2, 1.3, Z + 27.2],
        [0.0, 0.4, 1.35, 1.5, Z + 28.6],
        [0.0, 0.2, 0.7, 0.8, Z + 30.0],
    ];
    body(m, &f, &head, 12, 0.0);
    // the arms, with the wide sleeves hanging from them
    for side in [-1.0, 1.0] {
        limb(
            m,
            &f,
            [side * 2.6, 0.0, Z + 23.2],
            [side * 11.2, 0.3, Z + 22.8],
            1.5,
            0.95,
        );
        limb(
            m,
            &f,
            [side * 11.0, 0.3, Z + 22.8],
            [side * 14.0, 0.5, Z + 22.7],
            0.65,
            0.35,
        );
        let on = |s: f64, t: f64, z: f64| p3(f.at(side * s, t), z);
        for t in [-0.7, 0.9] {
            let (a, c) = (on(3.0, t, Z + 22.6), on(11.0, t, Z + 22.2));
            let (d, e) = (on(9.6, t, Z + 19.6), on(3.4, t, Z + 17.4));
            // both faces: cloth
            m.quad(a, c, d, e);
            m.quad(e, d, c, a);
        }
        let (a, c) = (on(9.6, -0.7, Z + 19.6), on(9.6, 0.9, Z + 19.6));
        let (d, e) = (on(3.4, 0.9, Z + 17.4), on(3.4, -0.7, Z + 17.4));
        m.quad(a, c, d, e);
        m.quad(e, d, c, a);
    }
    Some(b)
}

fn anitkabir(site: &Site) -> Option<Built> {
    let f = Frame::over(site.outer)?;
    if !(50.0..75.0).contains(&(2.0 * f.long)) || !(38.0..62.0).contains(&(2.0 * f.short)) {
        return None;
    }
    // the pillars are parts on the map: as high as it says
    let high = site
        .inside
        .iter()
        .filter_map(|(t, _)| t.get("height")?.parse::<f64>().ok())
        .fold(0.0, f64::max);
    let high = if (12.0..30.0).contains(&high) {
        high
    } else {
        21.0
    };
    let mut b = Built::default();
    let (l, w) = (f.long, f.short);
    let floor = 1.6;
    for k in 0..4 {
        let d = 0.5 * k as f64;
        let z = floor * (k + 1) as f64 / 4.0;
        f.block(b.of(TRAVERTINE_DARK), l + 1.5 - d, w + 1.5 - d, 0.0, z);
    }
    // the pillars, the great beam over them, the hall within, higher than the galleries
    let beam_z = high - 2.6;
    for g in f.sides() {
        let n = if g.long > g.short { 14 } else { 8 };
        for k in 0..n {
            let s = (2.0 * g.long - 2.2) * (k as f64 / (n - 1) as f64 - 0.5);
            slab(
                b.of(TRAVERTINE),
                g.at(s, g.short - 1.1),
                g.u,
                2.2,
                2.2,
                floor,
                beam_z,
            );
        }
        // a frieze of small blocks under the edge of the roof
        let m = (2.0 * g.long / 1.6) as usize;
        for k in 0..m {
            let s = 2.0 * g.long * ((k as f64 + 0.5) / m as f64 - 0.5);
            slab(
                b.of(TRAVERTINE_DARK),
                g.at(s, g.short),
                g.u,
                0.8,
                0.3,
                high - 1.2,
                high - 0.6,
            );
        }
    }
    f.block(b.of(TRAVERTINE), l, w, beam_z, high - 0.4);
    f.block(b.of(TRAVERTINE_DARK), l + 0.35, w + 0.35, high - 0.4, high);
    let (hl, hw) = (l - 7.5, w - 7.5);
    f.block(b.of(TRAVERTINE_DARK), hl, hw, floor, beam_z);
    f.block(b.of(TRAVERTINE), hl - 4.0, hw - 4.0, high, high + 1.5);
    // the way in from the square, the great window behind the sarcophagus opposite; doors of
    // the side galleries
    for g in f.sides() {
        let (deep, short) = (g.short - 7.5, g.long < g.short);
        let wide = if short { 9.0 } else { 3.0 };
        let c = g.at(0.0, deep);
        slab(b.of(TRAVERTINE), c, g.u, wide + 2.0, 0.5, floor, 0.8 * high);
        slab(b.of(DARK), c, g.u, wide, 0.7, floor, 0.8 * high - 1.0);
        if !short {
            for s in [-0.6, -0.3, 0.3, 0.6] {
                let c = g.at(s * g.long, deep);
                slab(b.of(DARK), c, g.u, 2.4, 0.4, floor + 4.0, 0.7 * high);
            }
        }
    }
    Some(b)
}

fn keep(site: &Site) -> Option<Built> {
    let f = Frame::over(site.outer)?;
    let (l, w) = (f.long, f.short);
    if l > 40.0 || w < 3.0 {
        return None;
    }
    let high = site
        .height
        .filter(|h| (6.0..70.0).contains(h))
        .unwrap_or(1.5 * w + 6.0);
    let mut b = Built::default();
    // a small one stands on the wall of its yard, a great one on a foot of its own
    let tiers = ((high / 8.5).round() as usize).clamp(2, 5);
    let foot = if high > 25.0 { 0.32 * high } else { 1.0 };
    f.slope(b.of(FOOT), [l, w, 0.0], [0.93 * l, 0.93 * w, foot]);
    let ridge = 0.13 * (high - foot);
    let step = (high - foot - ridge) / tiers as f64;
    let mut z = foot;
    // each storey stands in from the one under it
    let size = |i: usize| 0.93 - 0.47 * i as f64 / tiers as f64;
    for i in 0..tiers {
        let (a, c) = (l * size(i), w * size(i));
        f.block(b.of(PLASTER), a, c, z - 0.2, z + step);
        for g in f.sides() {
            let (a, c) = (g.long * size(i), g.short * size(i));
            let n = (2.0 * a / 2.6).floor().max(1.0) as usize;
            for k in 0..n {
                let s = 2.0 * a * ((k as f64 + 0.5) / n as f64 - 0.5);
                let mid = z + 0.52 * step;
                slab(b.of(DARK), g.at(s, c), g.u, 0.9, 0.16, mid - 0.7, mid + 0.6);
            }
        }
        let eaves = z + step - 0.35;
        let out = 1.0 + 0.035 * w;
        if i + 1 < tiers {
            // a skirt of tiles up to the next storey, its corners a little higher
            let (p, q) = (l * size(i + 1), w * size(i + 1));
            let rise = 0.55 * ((a - p).min(c - q) + out);
            f.slope(
                b.of(TILES),
                [a + out, c + out, eaves],
                [p, q, eaves + rise.min(0.6 * step)],
            );
            f.slope(
                b.of(PLASTER),
                [a, c, eaves - 0.01],
                [a + out, c + out, eaves - 0.01],
            );
            // a gable in the middle of the long sides, on every other roof
            if i % 2 == 0 {
                for g in f.sides().into_iter().filter(|g| g.long > g.short) {
                    let (half, t) = (0.28 * g.long * size(i), g.short * size(i) + 0.6 * out);
                    gable(&mut b, &g, half, t, 0.45 * t, eaves + 0.25, 0.62 * half);
                }
            }
        } else {
            // the top roof: hips below, a gable above
            let k = 0.45;
            let (p, q) = (a * 0.8, c * k);
            let mid = eaves + 0.5 * ridge;
            f.slope(b.of(TILES), [a + out, c + out, eaves], [p, q, mid]);
            f.slope(
                b.of(PLASTER),
                [a, c, eaves - 0.01],
                [a + out, c + out, eaves - 0.01],
            );
            let g = if f.long > f.short { f } else { f.turned() };
            let (p, q) = (g.long * size(i) * 0.8, g.short * size(i) * k);
            for h in [g.turned(), g.turned().turned().turned()] {
                gable(&mut b, &h, q, p, 0.0, mid, high - mid);
            }
            for s in [-1.0, 1.0] {
                let c = g.at(s * (p - 0.4), 0.0);
                lathe(
                    b.of(GOLD),
                    c,
                    &[(0.28, high - 0.1), (0.4, high + 0.5), (0.0, high + 1.4)],
                    6,
                    0.0,
                );
            }
        }
        z += step;
    }
    Some(b)
}

/// A gable looking out at `t`, its two slopes running back to `back`.
fn gable(b: &mut Built, g: &Frame, half: f64, t: f64, back: f64, z: f64, high: f64) {
    let on = |s: f64, t: f64, z: f64| p3(g.at(s, t), z);
    b.of(PLASTER)
        .tri(on(-half, t, z), on(half, t, z), on(0.0, t, z + high));
    let m = b.of(TILES);
    let (h, o) = (half + 0.35, t + 0.35);
    m.quad(
        on(h, o, z),
        on(h, back, z),
        on(0.0, back, z + high + 0.2),
        on(0.0, o, z + high + 0.2),
    );
    m.quad(
        on(-h, back, z),
        on(-h, o, z),
        on(0.0, o, z + high + 0.2),
        on(0.0, back, z + high + 0.2),
    );
}

/// Standing stones: the outline, a little narrower at the top.
pub fn stone(m: &mut Mesh, ring: &[P2], z: f64, high: f64) {
    let mut ring = ring.to_vec();
    if mesh::signed_area(&ring) < 0.0 {
        ring.reverse();
    }
    let c = roof::centroid(&ring);
    let top: Vec<P2> = ring
        .iter()
        .map(|p| [c[0] + (p[0] - c[0]) * 0.86, c[1] + (p[1] - c[1]) * 0.86])
        .collect();
    let n = ring.len();
    for k in 0..n {
        let j = (k + 1) % n;
        m.quad(
            p3(ring[k], z - 0.3),
            p3(ring[j], z - 0.3),
            p3(top[j], z + high),
            p3(top[k], z + high),
        );
    }
    roof::flat_top(&top, &[], z + high, m);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osm::Tags;

    fn square(a: f64, b: f64) -> Vec<P2> {
        vec![[-a, -b], [a, -b], [a, b], [-a, b]]
    }

    fn made(
        what: Monument,
        outer: &[P2],
        inside: &[(&Tags, Vec<P2>)],
        h: Option<f64>,
    ) -> Option<Built> {
        let site = Site {
            outer,
            holes: &[],
            inside,
            xy: &|_, _| [0.0, 0.0],
            ground: &|_| 0.0,
            height: h,
        };
        build(what, &site)
    }

    fn bounds(b: &Built) -> ([f32; 3], [f32; 3]) {
        let mut out = ([f32::MAX; 3], [f32::MIN; 3]);
        for (lo, hi) in b.0.iter().filter_map(|(_, m)| m.bounds()) {
            for k in 0..3 {
                out.0[k] = out.0[k].min(lo[k]);
                out.1[k] = out.1[k].max(hi[k]);
            }
        }
        out
    }

    #[test]
    fn liberty_reaches_93_metres() {
        let t: Tags = [("min_height", "23"), ("height", "46.9")]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .into();
        let b = made(
            Monument::Liberty,
            &square(38.0, 38.0),
            &[(&t, square(7.7, 7.7))],
            None,
        );
        let (lo, hi) = bounds(&b.unwrap());
        assert!((hi[2] - 92.99).abs() < 0.02 && lo[2] > 46.0);
        // no pedestal on the map: nowhere to stand
        assert!(made(Monument::Liberty, &square(38.0, 38.0), &[], None).is_none());
    }

    #[test]
    fn the_redeemer_is_38_high_and_28_wide() {
        let b = made(Monument::Redeemer, &square(3.6, 4.0), &[], None).unwrap();
        let (lo, hi) = bounds(&b);
        assert!((hi[2] - 38.0).abs() < 0.02);
        // he looks east: the arms reach north and south
        assert!((hi[1] - lo[1] - 28.0).abs() < 1.5 && hi[0] - lo[0] < 9.0);
    }

    #[test]
    fn a_keep_is_as_high_as_the_map_says_and_narrows() {
        let b = made(Monument::Keep, &square(15.0, 12.0), &[], Some(46.4)).unwrap();
        let (_, hi) = bounds(&b);
        assert!((46.4..48.5).contains(&hi[2]), "{}", hi[2]);
        let white = b.0.iter().find(|(s, _)| s.0 == "landmark_plaster").unwrap();
        let wide = |z0: f32, z1: f32| {
            let p = white.1.positions.iter().filter(|p| p[2] > z0 && p[2] < z1);
            p.fold(0.0f32, |a, p| a.max(p[0]))
        };
        assert!(wide(15.0, 20.0) > wide(38.0, 44.0) + 3.0);
        assert!(made(Monument::Keep, &square(90.0, 12.0), &[], None).is_none());
    }

    #[test]
    fn the_hall_of_honour_has_its_forty_pillars() {
        let b = made(Monument::Anitkabir, &square(30.9, 25.5), &[], None).unwrap();
        assert!((20.0..24.0).contains(&bounds(&b).1[2]));
        assert!(made(Monument::Anitkabir, &square(10.0, 8.0), &[], None).is_none());
    }
}
