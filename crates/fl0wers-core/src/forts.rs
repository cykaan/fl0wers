// SPDX-License-Identifier: MIT OR Apache-2.0
//! Fortresses and towers of defence: bare stone, flat on top, with battlements; and the
//! Rumeli fortress, whose outline shows its towers (see landmarks.rs).
//!
//! Rumeli Hisarı: three great towers, Saruca Paşa's 23.3-23.8 m wide and 28 m high, Halil
//! Paşa's by the shore 23.3 m and 22 m, with twelve sides, Zağanos Paşa's 26.7 m and 21 m, and
//! thirteen small ones along the walls between them (turkiyeturizmansiklopedisi.com;
//! msxlabs.org; turkcebilgi.com). The heights of the walls and small towers are estimates.

use crate::landmarks::{lathe, p3, slab, unit, Built, Site, Skin};
use crate::mesh::{self, Mesh};
use crate::osm::Tags;
use crate::roof::{self, P2};

/// A fortress or a tower of defence by its tags. (A castle of no kind given may as well be a
/// country house with a tiled roof.)
pub fn is_fort(t: &Tags) -> bool {
    let is = |k: &str, v: &[&str]| t.get(k).is_some_and(|x| v.contains(&x.as_str()));
    let kinds = ["fort", "fortress", "citadel"];
    is(
        "castle_type",
        &["fortress", "castrum", "citadel", "kremlin"],
    ) || is("building", &kinds)
        || is("building:part", &kinds)
        || is("historic", &kinds) && !t.contains_key("castle_type")
        || is("tower:type", &["defensive"])
}

/// What is known of a few towers beyond their tags: the Red Tower of Alanya, eight-sided, 33 m
/// high, of red stone and brick, is a castle and a museum to the map. The Sheikh Zayed mosque is
/// all white marble, its domes too.
pub fn known(t: &mut Tags) {
    if t.get("name").is_some_and(|n| n == "جامع الشيخ زايد الكبير") {
        for k in ["building:colour", "roof:colour"] {
            t.entry(k.into()).or_insert_with(|| "#efece4".into());
        }
    }
    if t.get("name").is_some_and(|n| n == "Kızıl Kule") && t.contains_key("building") {
        for (k, v) in [
            ("castle_type", "fortress"),
            ("height", "33"),
            ("building:colour", "#b98468"),
            ("roof:colour", "#9c8a72"),
        ] {
            t.entry(k.into()).or_insert_with(|| v.into());
        }
    }
}

/// What its tags leave out: no windows, no roof over it, stone.
/// False: the map says otherwise, and it has a roof.
pub fn dress(t: &mut Tags) -> bool {
    let mut put = |k: &str, v: &str| {
        t.entry(k.to_string()).or_insert_with(|| v.to_string());
    };
    put("windows", "no");
    put("roof:shape", "flat");
    if !t.contains_key("building:colour") && !t.contains_key("building:material") {
        t.insert("building:colour".into(), "#b3a68c".into());
        t.entry("roof:colour".into())
            .or_insert_with(|| "#a0967f".into());
    }
    t.get("roof:shape").is_some_and(|s| s == "flat")
}

/// Battlements along a ring at height `z(p)`, on its inner side (rings of holes run the other
/// way round and have them on their outer side).
pub fn merlons(m: &mut Mesh, ring: &[P2], z: &dyn Fn(P2) -> f64) {
    let (n, thick) = (ring.len(), 0.5);
    // how far along the ring: one of 1.1 m every 2 m
    let mut left = 0.6;
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let (u, l) = unit(a, b);
        if l < 1e-6 {
            continue;
        }
        let mut s = left;
        while s < l {
            let c = [0, 1].map(|k| a[k] + u[k] * s);
            let c = [c[0] - u[1] * thick * 0.5, c[1] + u[0] * thick * 0.5];
            let z = z(c);
            slab(m, c, u, 1.1, thick, z - 0.05, z + 1.1);
            s += 2.0;
        }
        left = s - l;
    }
}

/// The round towers an outline (counterclockwise) bulges out in: middle and radius.
pub fn round_towers(ring: &[P2]) -> Vec<(P2, f64)> {
    let n = ring.len();
    if n < 8 {
        return Vec::new();
    }
    let side = |i: usize| unit(ring[i % n], ring[(i + 1) % n]);
    // how much the outline turns left at a corner, where both sides are short
    let turn = |i: usize| {
        let ((a, la), (b, lb)) = (side(i + n - 1), side(i));
        let t = (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]);
        (la.min(lb) < 7.5 && la.max(lb) < 9.0).then_some(t.to_degrees())
    };
    let bends = |i: usize| turn(i).is_some_and(|t| (3.0..50.0).contains(&t));
    let Some(start) = (0..n).find(|&i| !bends(i)) else {
        return Vec::new();
    };
    let (mut out, mut run) = (Vec::new(), Vec::new());
    for i in start..=start + n {
        if bends(i % n) && i < start + n {
            run.push(i % n);
            continue;
        }
        let round: f64 = run.iter().filter_map(|&k| turn(k)).sum();
        if run.len() >= 4 && round > 110.0 {
            let p: Vec<P2> = run.iter().map(|&k| ring[k]).collect();
            if let Some((c, r)) = circle(&p) {
                let off = p
                    .iter()
                    .map(|q| (unit(c, *q).1 - r).abs())
                    .fold(0.0, f64::max);
                if (1.5..20.0).contains(&r) && off < 0.15 * r + 0.3 {
                    out.push((c, r));
                }
            }
        }
        run.clear();
    }
    out
}

/// The circle nearest to these points (least squares on x² + y²).
fn circle(p: &[P2]) -> Option<(P2, f64)> {
    let n = p.len() as f64;
    let m = [0, 1].map(|k| p.iter().map(|q| q[k]).sum::<f64>() / n);
    let (mut a, mut b, mut c, mut d, mut e) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for q in p {
        let (x, y) = (q[0] - m[0], q[1] - m[1]);
        let s = x * x + y * y;
        a += x * x;
        b += x * y;
        c += y * y;
        d += x * s / 2.0;
        e += y * s / 2.0;
    }
    let det = a * c - b * b;
    if det.abs() < 1e-9 {
        return None;
    }
    let (x, y) = ((d * c - e * b) / det, (a * e - b * d) / det);
    let r = (x * x + y * y + (a + c) / n).sqrt();
    Some(([m[0] + x, m[1] + y], r))
}

const STONE: Skin = ("landmark_rubble", [0.66, 0.60, 0.51], 0.95);
const WALK: Skin = ("landmark_roof", [0.68, 0.60, 0.48], 0.95);
const DARK: Skin = ("landmark_opening", [0.16, 0.13, 0.11], 0.7);

/// The walls of Rumeli Hisarı go up and down the hill with the ground, its towers stand level.
pub fn rumeli(site: &Site) -> Option<Built> {
    const WALL: f64 = 9.0;
    const DEEP: f64 = 6.0;
    let towers = round_towers(site.outer);
    if site.holes.len() != 1 || towers.len() < 8 {
        return None;
    }
    let g = site.ground;
    let mut b = Built::default();
    for ring in std::iter::once(site.outer).chain(site.holes.iter().map(Vec::as_slice)) {
        // (points close enough to follow the slope)
        let mut line = ring.to_vec();
        line.push(ring[0]);
        let mut line = mesh::densify(&line, 6.0);
        line.pop();
        for k in 0..line.len() {
            let (p, q) = (line[k], line[(k + 1) % line.len()]);
            b.of(STONE).quad(
                p3(p, g(p) - DEEP),
                p3(q, g(q) - DEEP),
                p3(q, g(q) + WALL),
                p3(p, g(p) + WALL),
            );
        }
        let towers = &towers;
        merlons(b.of(STONE), &line, &|p| {
            let hidden = towers.iter().any(|(c, r)| unit(*c, p).1 < r + 0.1);
            g(p) + if hidden { WALL - 2.0 } else { WALL }
        });
    }
    let mut walk = Mesh::default();
    roof::flat_top(site.outer, site.holes, WALL, &mut walk);
    for p in &mut walk.positions {
        p[2] += g([f64::from(p[0]), f64::from(p[1])]) as f32;
    }
    b.of(WALK).append(&walk);
    // the three great ones: the widest, the one by the shore (east), the other
    let mut great: Vec<usize> = (0..towers.len()).filter(|&i| towers[i].1 > 9.0).collect();
    great.sort_by(|&i, &j| towers[j].1.total_cmp(&towers[i].1));
    great.truncate(3);
    let shore = great
        .iter()
        .copied()
        .max_by(|&i, &j| towers[i].0[0].total_cmp(&towers[j].0[0]));
    let north = great
        .iter()
        .copied()
        .max_by(|&i, &j| towers[i].0[1].total_cmp(&towers[j].0[1]));
    for (i, &(c, r)) in towers.iter().enumerate() {
        let high = match () {
            _ if !great.contains(&i) => WALL + 3.0,
            _ if Some(i) == north => 28.0,
            _ if Some(i) == shore => 22.0,
            _ => 21.0,
        };
        let seg = if Some(i) == shore && high > 20.0 {
            12
        } else {
            24
        };
        let foot = (0..12)
            .map(|k| {
                let a = f64::from(k) / 12.0 * std::f64::consts::TAU;
                g([c[0] + r * a.cos(), c[1] + r * a.sin()])
            })
            .fold(f64::MAX, f64::min);
        let z = g(c);
        let line = [
            (r, foot - DEEP),
            (r, z + high),
            (r - 1.4, z + high),
            (r - 1.4, z + high - 0.9),
            (0.0, z + high - 0.9),
        ];
        lathe(b.of(STONE), c, &line, seg, 0.0);
        let rim: Vec<P2> = (0..seg)
            .map(|k| {
                let a = k as f64 / seg as f64 * std::f64::consts::TAU;
                [c[0] + r * a.cos(), c[1] + r * a.sin()]
            })
            .collect();
        merlons(b.of(STONE), &rim, &|_| z + high);
        // loopholes
        if high > 20.0 {
            for (row, n) in [(0.35, 6), (0.6, 8), (0.82, 10)] {
                for k in 0..n {
                    let a = (k as f64 + row) / n as f64 * std::f64::consts::TAU;
                    let flat = r * (std::f64::consts::PI / seg as f64).cos();
                    let u = [-a.sin(), a.cos()];
                    let p = [c[0] + flat * a.cos(), c[1] + flat * a.sin()];
                    slab(
                        b.of(DARK),
                        p,
                        u,
                        0.45,
                        0.7,
                        z + high * row,
                        z + high * row + 1.5,
                    );
                }
            }
        }
    }
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(p: &[(&str, &str)]) -> Tags {
        p.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    /// A square of `side` metres with a round tower of `r` on each corner, counterclockwise.
    fn castle(side: f64, r: f64) -> Vec<P2> {
        let h = side / 2.0;
        let mut out = Vec::new();
        for (k, c) in [[-h, -h], [h, -h], [h, h], [-h, h]].into_iter().enumerate() {
            // three quarters round, open to the inside
            for i in 0..=18 {
                let a = (180.0 - 45.0 + 90.0 * k as f64 + 15.0 * i as f64 - 45.0).to_radians();
                out.push([c[0] + r * a.cos(), c[1] + r * a.sin()]);
            }
        }
        out
    }

    #[test]
    fn towers_are_read_off_the_outline() {
        let t = round_towers(&castle(60.0, 5.0));
        assert_eq!(t.len(), 4);
        for (c, r) in t {
            assert!((c[0].abs() - 30.0).abs() < 0.2 && (c[1].abs() - 30.0).abs() < 0.2);
            assert!((r - 5.0).abs() < 0.1);
        }
        let plain = [[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]];
        assert!(round_towers(&plain).is_empty());
    }

    #[test]
    fn a_fort_is_told_from_a_country_house() {
        assert!(is_fort(&tags(&[
            ("building", "yes"),
            ("castle_type", "fortress")
        ])));
        assert!(is_fort(&tags(&[
            ("building", "yes"),
            ("tower:type", "defensive")
        ])));
        assert!(!is_fort(&tags(&[
            ("building", "castle"),
            ("castle_type", "stately")
        ])));
        assert!(!is_fort(&tags(&[
            ("building", "castle"),
            ("historic", "castle")
        ])));
        // what the map says of its roof stands
        let mut t = tags(&[("tower:type", "defensive"), ("roof:shape", "cone")]);
        assert!(!dress(&mut t) && t["roof:shape"] == "cone");
        let mut t = tags(&[("tower:type", "defensive")]);
        assert!(dress(&mut t) && t["windows"] == "no");
    }

    #[test]
    fn merlons_go_evenly_round() {
        let mut m = Mesh::default();
        merlons(
            &mut m,
            &[[0.0, 0.0], [20.0, 0.0], [20.0, 10.0], [0.0, 10.0]],
            &|_| 5.0,
        );
        let (lo, hi) = m.bounds().unwrap();
        assert!((hi[2] - 6.1).abs() < 1e-4 && lo[0] > -0.6 && hi[0] < 20.6);
        // 60 m round, one every two metres, five faces or six of two triangles
        assert!((30 * 10..=30 * 12).contains(&(m.indices.len() / 3)));
    }

    #[test]
    fn rumeli_goes_with_the_ground() {
        let (outer, mut hole) = (castle(160.0, 11.6), castle(150.0, 1.0));
        hole.reverse();
        let site = Site {
            outer: &outer,
            holes: &[hole],
            inside: &[],
            xy: &|_, _| [0.0, 0.0],
            ground: &|p| 0.1 * p[1],
            height: None,
        };
        // (four towers only: not this fortress)
        assert!(rumeli(&site).is_none());
    }
}
