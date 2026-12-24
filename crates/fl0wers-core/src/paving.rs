// SPDX-License-Identifier: MIT OR Apache-2.0
//! Squares: what lies on what, stone bands across them, edging round their lawns, and the
//! chains hung from posts that keep people off the grass.
//!
//! A square is one area in the map with the lawns, paths and flower beds on it mapped apart
//! (Pisa's Piazza dei Miracoli is mostly grass). Drawn in the order of their kinds the paving
//! lay over all of it. Here what lies inside a larger paved area comes out on top.
//!
//! The bands are a guess, as the map gives a surface and no pattern: slabs laid between lines
//! of another stone, 6 m apart, along the longer side. Counted apart;
//! `--no-guessed-paving` leaves them off.

use crate::mesh::{self, Mesh};
use crate::osm::Tags;
use crate::power::beam;

type P2 = [f64; 2];

pub const BANDS: &str = "squares with stone bands, guessed (--no-guessed-paving)";

/// Height of a square, and of what lies on it, over the ground. Roads (0.065 and up) lie over both.
pub const SQUARE: f64 = 0.04;
pub const ON_SQUARE: f64 = 0.05;

/// What a paved area is made of, by its surface tag: part, material, colour.
pub fn surface(t: &Tags) -> (&'static str, &'static str, [f32; 3]) {
    let s = t.get("surface").map(String::as_str).unwrap_or("");
    match s.split([':', ';']).next().unwrap_or("") {
        "asphalt" | "chipseal" => ("ground_asphalt", "parking_asphalt", [0.47, 0.47, 0.47]),
        "sett" | "cobblestone" | "unhewn_cobblestone" => {
            ("ground_sett", "cobblestone", [0.52, 0.50, 0.46])
        }
        "bricks" | "brick" => ("ground_bricks", "paving", [0.62, 0.42, 0.33]),
        "concrete" => ("ground_concrete", "concrete", [0.62, 0.62, 0.59]),
        "gravel" | "fine_gravel" | "compacted" | "pebblestone" => {
            ("ground_gravel", "gravel", [0.68, 0.63, 0.53])
        }
        "grass" => ("ground_green", "grass", [0.45, 0.60, 0.32]),
        "wood" => ("ground_wood", "wood_deck", [0.50, 0.38, 0.26]),
        "ground" | "dirt" | "earth" | "unpaved" | "sand" => {
            ("ground_earth", "dirt", [0.58, 0.50, 0.38])
        }
        _ => ("ground_paving", "paving", [0.78, 0.75, 0.69]),
    }
}

/// Whether a part is a paved area that other things may lie on.
pub fn paved(bin: &str) -> bool {
    matches!(
        bin,
        "ground_paving"
            | "ground_asphalt"
            | "ground_sett"
            | "ground_bricks"
            | "ground_concrete"
            | "ground_gravel"
            | "ground_earth"
    )
}

fn bbox(r: &[P2]) -> [f64; 4] {
    r.iter()
        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        })
}

/// For every area, the smallest larger paved one it lies in (most of its corners), if any.
/// `areas` are (outline, whether it is paved).
pub fn beds(areas: &[(&[P2], bool)]) -> Vec<Option<usize>> {
    let of: Vec<([f64; 4], f64)> = areas
        .iter()
        .map(|(r, _)| (bbox(r), mesh::signed_area(r).abs()))
        .collect();
    let paved: Vec<usize> = (0..areas.len()).filter(|&i| areas[i].1).collect();
    (0..areas.len())
        .map(|i| {
            let (b, a) = of[i];
            paved
                .iter()
                .copied()
                .filter(|&j| {
                    let (c, larger) = of[j];
                    j != i
                        && larger > 1.05 * a
                        && c[0] < b[2]
                        && c[2] > b[0]
                        && c[1] < b[3]
                        && c[3] > b[1]
                })
                .filter(|&j| {
                    let r = areas[i].0;
                    let on = r
                        .iter()
                        .filter(|p| crate::roof::contains(areas[j].0, **p))
                        .count();
                    on * 10 >= r.len() * 6
                })
                .min_by(|&x, &y| of[x].1.total_cmp(&of[y].1))
        })
        .collect()
}

/// The stretches of the line through `o` along `d` that lie in `ring` and in none of `holes`,
/// by distance from `o`.
fn stretches(ring: &[P2], holes: &[&[P2]], o: P2, d: P2) -> Vec<(f64, f64)> {
    let hits = |r: &[P2]| -> Vec<f64> {
        let side = |p: P2| (p[0] - o[0]) * -d[1] + (p[1] - o[1]) * d[0];
        let mut v: Vec<f64> = (0..r.len())
            .filter_map(|i| {
                let (a, b) = (r[i], r[(i + 1) % r.len()]);
                let (x, y) = (side(a), side(b));
                ((x < 0.0) != (y < 0.0)).then(|| {
                    let t = x / (x - y);
                    let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                    (p[0] - o[0]) * d[0] + (p[1] - o[1]) * d[1]
                })
            })
            .collect();
        v.sort_by(f64::total_cmp);
        v
    };
    let pairs = |v: Vec<f64>| -> Vec<(f64, f64)> {
        (1..v.len()).step_by(2).map(|i| (v[i - 1], v[i])).collect()
    };
    let mut on = pairs(hits(ring));
    for h in holes {
        for (a, b) in pairs(hits(h)) {
            on = on
                .into_iter()
                .flat_map(|(x, y)| [(x, y.min(a)), (x.max(b), y)])
                .filter(|(x, y)| y - x > 1e-6)
                .collect();
        }
    }
    on
}

/// Draws a strip from one point to another, so wide, at the height the function gives.
type Strip<'a> = &'a dyn Fn(P2, P2, f64, &dyn Fn(P2) -> f64, &mut Mesh);

/// Bands of stone across a paved area, both ways, leaving out what lies on it. False where the
/// area is too small or narrow for them.
pub fn bands(
    ring: &[P2],
    on_it: &[&[P2]],
    z: &dyn Fn(P2) -> f64,
    strip: Strip,
    m: &mut Mesh,
) -> bool {
    const APART: f64 = 6.0;
    const WIDE: f64 = 0.35;
    let n = ring.len();
    let area = mesh::signed_area(ring).abs();
    let round: f64 = (0..n)
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            (b[0] - a[0]).hypot(b[1] - a[1])
        })
        .sum();
    // (four times the area over the edge: the width of a long strip, the side of a square)
    if area < 250.0 || 4.0 * area / round < 9.0 {
        return false;
    }
    // along its longest edge
    let Some((a, b)) = (0..n).map(|i| (ring[i], ring[(i + 1) % n])).max_by(|x, y| {
        let l = |s: &(P2, P2)| (s.1[0] - s.0[0]).hypot(s.1[1] - s.0[1]);
        l(x).total_cmp(&l(y))
    }) else {
        return false;
    };
    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    for d in [u, [-u[1], u[0]]] {
        let v = [-d[1], d[0]];
        // the first line half a slab in from that edge or its end
        let off: Vec<f64> = ring
            .iter()
            .map(|p| (p[0] - a[0]) * v[0] + (p[1] - a[1]) * v[1])
            .collect();
        let (lo, hi) = off
            .iter()
            .fold((f64::MAX, f64::MIN), |(x, y), o| (x.min(*o), y.max(*o)));
        let mut k = ((lo / APART) - 0.5).ceil();
        while (k + 0.5) * APART < hi {
            let s = (k + 0.5) * APART;
            let o = [a[0] + v[0] * s, a[1] + v[1] * s];
            for (x, y) in stretches(ring, on_it, o, d) {
                if y - x > 0.5 {
                    let at = |t: f64| [o[0] + d[0] * t, o[1] + d[1] * t];
                    strip(at(x), at(y), WIDE, z, m);
                }
            }
            k += 1.0;
        }
    }
    true
}

/// A chain hung between posts along a line: a post every 2.5 m or so and at the corners.
pub fn chain(line: &[P2], gz: &dyn Fn(f64, f64) -> f64, m: &mut Mesh) {
    const HIGH: f64 = 0.85;
    let post = |p: P2, m: &mut Mesh| {
        let g = gz(p[0], p[1]);
        beam(m, [p[0], p[1], g - 0.05], [p[0], p[1], g + HIGH], 0.09);
    };
    for (i, s) in line.windows(2).enumerate() {
        let (a, b) = (s[0], s[1]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l < 0.3 {
            continue;
        }
        let n = (l / 2.5).round().max(1.0) as usize;
        let at = |f: f64| [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
        if i == 0 {
            post(a, m);
        }
        for k in 0..n {
            let (f0, f1) = (k as f64 / n as f64, (k + 1) as f64 / n as f64);
            post(at(f1), m);
            // the chain: down to the middle and up again
            let p = |f: f64, z: f64| {
                let q = at(f);
                [q[0], q[1], gz(q[0], q[1]) + z]
            };
            let mid = p((f0 + f1) / 2.0, HIGH - 0.35);
            beam(m, p(f0, HIGH - 0.08), mid, 0.03);
            beam(m, mid, p(f1, HIGH - 0.08), 0.03);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sq(x: f64, y: f64, r: f64) -> Vec<P2> {
        vec![
            [x - r, y - r],
            [x + r, y - r],
            [x + r, y + r],
            [x - r, y + r],
        ]
    }

    #[test]
    fn a_lawn_lies_on_its_square() {
        let (square, lawn, away) = (sq(0.0, 0.0, 50.0), sq(10.0, 10.0, 8.0), sq(200.0, 0.0, 8.0));
        let small = sq(10.0, 10.0, 12.0);
        let all: Vec<(&[P2], bool)> = vec![
            (&square, true),
            (&lawn, false),
            (&away, false),
            (&small, true),
        ];
        // the lawn on the smaller paved piece, that one on the square
        assert_eq!(beds(&all), [None, Some(3), None, Some(0)]);
    }

    #[test]
    fn bands_run_across_and_leave_out_the_lawn() {
        let (square, lawn) = (sq(0.0, 0.0, 20.0), sq(0.0, 0.0, 10.0));
        let lines = std::cell::RefCell::new(Vec::new());
        let strip = |a: P2, b: P2, _: f64, _: &dyn Fn(P2) -> f64, _: &mut Mesh| {
            lines.borrow_mut().push((a, b));
        };
        let mut m = Mesh::default();
        assert!(bands(&square, &[&lawn], &|_| 0.0, &strip, &mut m));
        let l = lines.borrow();
        // seven lines each way, some of them in two pieces
        assert!(l.len() > 14, "{}", l.len());
        for (a, b) in l.iter() {
            let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            assert!(!crate::roof::contains(&lawn, mid), "{mid:?}");
            assert!(crate::roof::contains(&square, mid));
        }
        // a path is no square
        let path = vec![[0.0, 0.0], [200.0, 0.0], [200.0, 4.0], [0.0, 4.0]];
        assert!(!bands(&path, &[], &|_| 0.0, &strip, &mut m));
    }

    #[test]
    fn a_chain_hangs_between_its_posts() {
        let mut m = Mesh::default();
        chain(&[[0.0, 0.0], [10.0, 0.0]], &|_, _| 1.0, &mut m);
        let (lo, hi) = m.bounds().unwrap();
        assert!((hi[2] - 1.85).abs() < 0.1 && lo[2] < 1.0);
        let t = [("surface", "sett")]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .into();
        assert_eq!(surface(&t).0, "ground_sett");
    }
}
