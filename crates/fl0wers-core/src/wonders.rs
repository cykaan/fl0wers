// SPDX-License-Identifier: MIT OR Apache-2.0
//! More buildings no tag can tell the form of (see landmarks.rs).
//!
//! The green dome of Mevlâna in Konya: 25 m, a drum and a cone of sixteen lobes in turquoise
//! tiles (artsandculture.google.com, trthaber.com). The library of Celsus at Ephesus: a front
//! 21 m wide and 17 m high on nine steps (V. M. Strocka, METU 2003), four pairs of columns with
//! three doors between, and on the upper storey a pediment in the middle and round ones beside
//! it (worldhistory.org). Atakule in Ankara: 125 m, a café, a terrace and a turning restaurant
//! under a dome (en.wikipedia.org), the open deck at 115 m, the one indoors at 104 m
//! (skyscraperpage.com). The Hall of Prayer for Good Harvests in Beijing: 38 m, three blue
//! roofs on three terraces of marble, 6 m high (chiculture.org.hk). The prang of Wat Arun in
//! Bangkok: 81.85 m (ancient-history-sites.com). What is not named here is from the look of it.

use crate::balyan::Frame;
use crate::landmarks::{beam, lathe, p3, slab, walls, Built, Site, Skin};
use crate::mesh::{self, Mesh};
use crate::palaces::{column, pane};
use crate::roof::{self, P2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wonder {
    Mevlana,
    Celsus,
    Atakule,
    PrayerHall,
    WatArun,
}

const STONE: Skin = ("landmark_konya_stone", [0.80, 0.74, 0.62], 0.9);
const TURQUOISE: Skin = ("landmark_turquoise", [0.10, 0.56, 0.53], 0.35);
const LEAD: Skin = ("landmark_lead", [0.52, 0.56, 0.60], 0.5);
const GOLD: Skin = ("landmark_gold", [0.88, 0.66, 0.17], 0.25);
const DARK: Skin = ("landmark_opening", [0.16, 0.13, 0.11], 0.7);
const MARBLE: Skin = ("landmark_old_marble", [0.86, 0.82, 0.73], 0.7);
const CONCRETE: Skin = ("landmark_concrete", [0.74, 0.73, 0.70], 0.85);
const GLASS: Skin = ("landmark_tower_glass", [0.30, 0.42, 0.50], 0.2);
const RED: Skin = ("landmark_lacquer", [0.56, 0.17, 0.12], 0.6);
const BLUE: Skin = ("landmark_blue_tiles", [0.12, 0.22, 0.45], 0.35);
const WHITE_MARBLE: Skin = ("landmark_white_marble", [0.90, 0.89, 0.86], 0.6);
const PORCELAIN: Skin = ("landmark_porcelain", [0.80, 0.78, 0.70], 0.6);
const PORCELAIN_DARK: Skin = ("landmark_porcelain_dark", [0.60, 0.60, 0.54], 0.6);

/// Which one these tags name.
pub fn named(name: &str) -> Option<Wonder> {
    match name {
        "Mevlâna Müzesi" | "Mevlana Müzesi" => Some(Wonder::Mevlana),
        "Celsus Kütüphanesi" | "Library of Celsus" => Some(Wonder::Celsus),
        // (the mall at its foot is the outline)
        "Atakule Alışveriş Merkezi" => Some(Wonder::Atakule),
        "祈年殿" => Some(Wonder::PrayerHall),
        "พระปรางค์วัดอรุณ" => Some(Wonder::WatArun),
        _ => None,
    }
}

pub fn build(what: Wonder, site: &Site) -> Option<Built> {
    match what {
        Wonder::Mevlana => mevlana(site),
        Wonder::Celsus => celsus(site),
        Wonder::Atakule => atakule(site),
        Wonder::PrayerHall => prayer_hall(site),
        Wonder::WatArun => {
            let (c, r) = middle(site.outer);
            (10.0..26.0)
                .contains(&r)
                .then(|| prang(c, r, 81.85, Frame::over(site.outer)))
                .flatten()
        }
    }
}

/// The middle of an outline and the radius of a circle as large.
fn middle(ring: &[P2]) -> (P2, f64) {
    let area = mesh::signed_area(ring).abs();
    (roof::centroid(ring), (area / std::f64::consts::PI).sqrt())
}

fn ccw(ring: &[P2]) -> Vec<P2> {
    let mut ring = roof::simplify(ring);
    if mesh::signed_area(&ring) < 0.0 {
        ring.reverse();
    }
    ring
}

/// A dome on its drum, from `z` up.
fn dome(b: &mut Built, c: P2, r: f64, z: f64, drum: f64) {
    lathe(
        b.of(STONE),
        c,
        &[(r * 1.04, z), (r * 1.04, z + drum)],
        16,
        0.0,
    );
    let mut line: Vec<(f64, f64)> = (0..=6)
        .map(|k| {
            let a = k as f64 * 15f64.to_radians();
            (r * a.cos(), z + drum + 0.85 * r * a.sin())
        })
        .collect();
    line[6].0 = 0.0;
    lathe(b.of(LEAD), c, &line, 16, 0.0);
    let top = z + drum + 0.85 * r;
    lathe(
        b.of(GOLD),
        c,
        &[(0.12, top - 0.1), (0.2, top + 0.4), (0.0, top + 1.2)],
        6,
        0.0,
    );
}

fn mevlana(site: &Site) -> Option<Built> {
    let is_green = |n: &String| n.contains("Hadra");
    let (_, green) = site
        .inside
        .iter()
        .find(|(t, _)| t.get("name").is_some_and(is_green))?;
    let (g, r) = middle(green);
    let ring = ccw(site.outer);
    let mut b = Built::default();
    const H: f64 = 9.0;
    walls(b.of(STONE), &ring, 0.0, H);
    roof::flat_top(&ring, &[], H, b.of(LEAD));
    for k in 0..ring.len() {
        let (p, q) = (ring[k], ring[(k + 1) % ring.len()]);
        let l = (q[0] - p[0]).hypot(q[1] - p[1]);
        let u = [(q[0] - p[0]) / l, (q[1] - p[1]) / l];
        let n = (l / 4.5) as usize;
        for i in 0..n {
            let s = l * (i as f64 + 0.5) / n as f64;
            let c = [p[0] + u[0] * s, p[1] + u[1] * s];
            pane(b.of(DARK), c, u, 1.3, (1.6, 4.0), false, 0.05);
            pane(b.of(DARK), c, u, 1.0, (5.6, 7.4), true, 0.05);
        }
    }
    // the drum and the cone, both of sixteen lobes
    lathe(
        b.of(STONE),
        g,
        &[(1.25 * r, H), (1.25 * r, 11.5), (1.1 * r, 12.2)],
        8,
        0.0,
    );
    let line = [
        (1.05 * r, 12.0),
        (1.05 * r, 18.2),
        (1.12 * r, 18.5),
        (1.12 * r, 19.1),
        (1.02 * r, 19.4),
        (0.0, 24.3),
    ];
    lathe(b.of(TURQUOISE), g, &line, 32, 0.1);
    lathe(
        b.of(GOLD),
        g,
        &[(0.2, 24.0), (0.3, 24.4), (0.0, 25.4)],
        6,
        0.0,
    );
    // the halls beside it: two large domes in the half away from the tomb, small ones round it
    let deep = |p: P2| roof::contains(&ring, p).then(|| roof::dist_to_ring(&ring, p));
    let mut taken = vec![(g, 1.3 * r)];
    let box_ = ring
        .iter()
        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, p| {
            [
                a[0].min(p[0]),
                a[1].min(p[1]),
                a[2].max(p[0]),
                a[3].max(p[1]),
            ]
        });
    for (big, drum) in [(7.6, 2.4), (7.6, 2.4), (2.7, 0.6)] {
        loop {
            // the spot with the most room; the big ones as far from the tomb as they go
            let mut best: Option<(f64, P2)> = None;
            for i in 0..60 {
                for j in 0..60 {
                    let p = [
                        box_[0] + (box_[2] - box_[0]) * (i as f64 + 0.5) / 60.0,
                        box_[1] + (box_[3] - box_[1]) * (j as f64 + 0.5) / 60.0,
                    ];
                    let far = |(c, r): &(P2, f64)| (c[0] - p[0]).hypot(c[1] - p[1]) - r;
                    let room = taken.iter().map(far).fold(f64::MAX, f64::min);
                    if deep(p).is_none_or(|d| d < big + 0.7) || room < big + 0.5 {
                        continue;
                    }
                    let score = if big > 5.0 { far(&(g, 0.0)) } else { -room };
                    if best.is_none_or(|b| score > b.0) {
                        best = Some((score, p));
                    }
                }
            }
            let Some((_, p)) = best else { break };
            dome(&mut b, p, big, H, drum);
            taken.push((p, big));
            if big > 5.0 {
                break;
            }
        }
    }
    Some(b)
}

fn celsus(site: &Site) -> Option<Built> {
    let f = Frame::over(site.outer)?;
    // it looks east over the square, from one of its longer sides
    let f = f
        .sides()
        .into_iter()
        .filter(|s| s.long >= 0.99 * f.long.max(f.short))
        .max_by(|a, b| a.out()[0].total_cmp(&b.out()[0]))?;
    if !(8.0..15.0).contains(&f.long) || f.short < 5.0 {
        return None;
    }
    let mut b = Built::default();
    let w = 10.5; // half the front
    let front = f.short - 3.6;
    // nine steps
    const FLOOR: f64 = 1.9;
    for k in 0..9 {
        let d = front + 3.2 - 0.36 * k as f64;
        let z = FLOOR * (k + 1) as f64 / 9.0;
        let m = b.of(MARBLE);
        slab(
            m,
            f.at(0.0, (d - f.short) / 2.0),
            f.u,
            2.0 * w + 0.6,
            d + f.short,
            0.0,
            z,
        );
    }
    const FIRST: f64 = 9.3; // under the upper storey
    const TOP: f64 = 16.2;
    // the wall, with three ways in and three windows over them
    let doors = [(-6.1, 1.0), (0.0, 1.3), (6.1, 1.0)];
    let at = |s: f64, t: f64| f.at(s, t);
    let mut from = -w;
    for (s, half) in doors.into_iter().chain([(w, 0.0)]) {
        let to = s - half;
        slab(
            b.of(MARBLE),
            at((from + to) / 2.0, front),
            f.u,
            to - from,
            1.0,
            FLOOR,
            TOP - 0.8,
        );
        if half > 0.0 {
            let m = b.of(MARBLE);
            slab(
                m,
                at(s, front),
                f.u,
                2.0 * half,
                1.0,
                FLOOR + 4.6,
                FIRST + 1.2,
            );
            slab(
                m,
                at(s, front),
                f.u,
                2.0 * half,
                1.0,
                FIRST + 4.4,
                TOP - 0.8,
            );
            slab(
                m,
                at(s, front + 0.55),
                f.u,
                2.0 * half + 1.0,
                0.3,
                FLOOR + 4.6,
                FLOOR + 5.2,
            );
        }
        from = s + half;
    }
    // below: four pairs of columns under pieces of entablature of their own
    let pairs = [-9.0, -3.1, 3.1, 9.0];
    for s in pairs {
        let m = b.of(MARBLE);
        for d in [-1.15, 1.15] {
            slab(m, at(s + d, front + 1.7), f.u, 1.0, 1.0, FLOOR, FLOOR + 1.0);
            column(
                m,
                at(s + d, front + 1.7),
                0.38,
                FLOOR + 1.0,
                FIRST - 1.2,
                10,
            );
        }
        slab(m, at(s, front + 1.2), f.u, 3.4, 2.2, FIRST - 1.2, FIRST);
        // a niche with a statue between the two
        slab(
            b.of(DARK),
            at(s, front + 0.52),
            f.u,
            1.2,
            0.1,
            FLOOR + 1.2,
            FLOOR + 4.4,
        );
        let statue = [
            (0.34, FLOOR + 1.2),
            (0.3, FLOOR + 2.6),
            (0.36, FLOOR + 3.2),
            (0.16, FLOOR + 3.5),
            (0.18, FLOOR + 3.8),
            (0.0, FLOOR + 4.0),
        ];
        lathe(b.of(WHITE_MARBLE), at(s, front + 0.8), &statue, 8, 0.0);
    }
    slab(
        b.of(MARBLE),
        at(0.0, front + 0.2),
        f.u,
        2.0 * w + 0.4,
        1.8,
        FIRST - 0.5,
        FIRST,
    );
    // above: the pairs stand over the gaps, so that each door has a canopy over its window
    for (k, s) in [-6.1, 0.0, 6.1].into_iter().enumerate() {
        let m = b.of(MARBLE);
        for d in [-1.95, 1.95] {
            slab(m, at(s + d, front + 1.7), f.u, 0.8, 0.8, FIRST, FIRST + 0.7);
            column(m, at(s + d, front + 1.7), 0.3, FIRST + 0.7, TOP - 1.9, 10);
        }
        slab(m, at(s, front + 1.2), f.u, 4.9, 2.2, TOP - 1.9, TOP - 0.9);
        // three-cornered in the middle, round at the sides
        let n = if k == 1 { 2 } else { 10 };
        let line: Vec<(f64, f64)> = (0..=n)
            .map(|i| {
                let x = 2.0 * i as f64 / n as f64 - 1.0;
                let z = if k == 1 {
                    1.0 - x.abs()
                } else {
                    (1.0 - x * x).sqrt()
                };
                (2.45 * x, TOP - 0.9 + 1.55 * z)
            })
            .collect();
        for e in line.windows(2) {
            let on = |(x, z): (f64, f64), t: f64| p3(at(s + x, front + t), z);
            let mid = |t: f64| p3(at(s, front + t), TOP - 0.9);
            m.tri(mid(2.3), on(e[1], 2.3), on(e[0], 2.3));
            m.tri(mid(0.1), on(e[0], 0.1), on(e[1], 0.1));
            m.quad(on(e[1], 2.3), on(e[1], 0.1), on(e[0], 0.1), on(e[0], 2.3));
        }
    }
    for s in [-9.9, 9.9] {
        let m = b.of(MARBLE);
        column(m, at(s, front + 1.7), 0.3, FIRST, TOP - 1.9, 10);
        slab(m, at(s, front + 1.2), f.u, 1.2, 2.0, TOP - 1.9, TOP - 0.9);
    }
    slab(
        b.of(MARBLE),
        at(0.0, front),
        f.u,
        2.0 * w + 0.3,
        1.3,
        TOP - 0.9,
        TOP,
    );
    // what is left of the hall behind it: walls of brick and stone, no roof
    let back = f.short + front;
    for s in [-1.0, 1.0] {
        let c = at(s * (w - 0.8), -f.short + back / 2.0);
        let v = f.turned().u;
        slab(b.of(STONE), c, v, back, 1.2, FLOOR, FLOOR + 4.5);
    }
    slab(
        b.of(STONE),
        at(0.0, -f.short + 0.6),
        f.u,
        2.0 * w - 1.6,
        1.2,
        FLOOR,
        FLOOR + 5.5,
    );
    Some(b)
}

fn atakule(site: &Site) -> Option<Built> {
    let (_, tower) = site
        .inside
        .iter()
        .find(|(t, _)| t.get("man_made").is_some_and(|m| m == "tower"))?;
    let (c, r) = middle(tower);
    if !(8.0..15.0).contains(&r) {
        return None;
    }
    let mut b = Built::default();
    let shaft = 0.42 * r;
    let k = r / 11.5;
    lathe(
        b.of(CONCRETE),
        c,
        &[
            (1.25 * shaft, 0.0),
            (shaft, 14.0),
            (shaft, 93.0),
            (6.6 * k, 97.0),
            (r - 0.4, 101.6),
            (r - 0.4, 102.4),
        ],
        24,
        0.0,
    );
    // ribs down the shaft
    for i in 0..8 {
        let a = i as f64 * 45f64.to_radians();
        let at = |r: f64| [c[0] + r * a.cos(), c[1] + r * a.sin()];
        let (p, q) = (at(1.3 * shaft), at(1.06 * shaft));
        beam(b.of(CONCRETE), [p[0], p[1], 0.0], [q[0], q[1], 14.0], 0.35);
        beam(b.of(CONCRETE), [q[0], q[1], 14.0], [q[0], q[1], 94.0], 0.35);
    }
    lathe(b.of(GLASS), c, &[(r - 0.7, 102.4), (r, 105.4)], 24, 0.0);
    let rim = [
        (r - 0.3, 105.4),
        (r + 0.2, 105.7),
        (r + 0.2, 106.9),
        (r - 0.1, 106.9),
    ];
    lathe(b.of(CONCRETE), c, &rim, 24, 0.0);
    lathe(
        b.of(CONCRETE),
        c,
        &[(r - 0.1, 106.9), (r - 0.1, 106.2), (0.0, 106.2)],
        24,
        0.0,
    );
    // the ball of glass: the restaurants, and the dome over them
    let ball = 7.9 * k;
    let line: Vec<(f64, f64)> = (0..=10)
        .map(|i| {
            let a = (-50.0 + 14.0 * i as f64).to_radians();
            (ball * a.cos().max(0.0), 112.3 + ball * a.sin())
        })
        .collect();
    lathe(b.of(GLASS), c, &line, 24, 0.0);
    for z in [109.0, 112.3, 115.6] {
        let q = (ball * ball - (z - 112.3f64).powi(2)).sqrt() + 0.12;
        lathe(
            b.of(CONCRETE),
            c,
            &[
                (q - 0.3, z - 0.25),
                (q, z - 0.25),
                (q, z + 0.25),
                (q - 0.3, z + 0.25),
            ],
            24,
            0.0,
        );
    }
    let top = 112.3 + ball;
    lathe(
        b.of(CONCRETE),
        c,
        &[
            (0.7, top - 0.4),
            (0.4, top + 1.5),
            (0.12, top + 1.8),
            (0.0, 125.0),
        ],
        8,
        0.0,
    );
    Some(b)
}

fn prayer_hall(site: &Site) -> Option<Built> {
    let (c, r) = middle(site.outer);
    if !(10.0..20.0).contains(&r) {
        return None;
    }
    let k = r / 14.2;
    let mut b = Built::default();
    // three round terraces with railings, and stairs on the south and the north
    for (i, wide) in [45.4, 39.8, 34.2].into_iter().enumerate() {
        let (w, z) = (wide * k, 2.0 * i as f64);
        let line = [(w, z), (w, z + 2.0), (0.0, z + 2.0)];
        lathe(b.of(WHITE_MARBLE), c, &line, 48, 0.0);
        for j in 0..48 {
            let a = (j as f64 + 0.5) * 7.5f64.to_radians();
            // (the stairs come up between)
            if a.cos().abs() < 0.11 {
                continue;
            }
            let u = [-a.sin(), a.cos()];
            let p = [c[0] + (w - 0.35) * a.cos(), c[1] + (w - 0.35) * a.sin()];
            let m = b.of(WHITE_MARBLE);
            slab(m, p, u, 0.13 * w, 0.25, z + 2.0, z + 2.9);
        }
        for side in [-1.0, 1.0] {
            for s in 0..8 {
                let d = 2.9 - 0.36 * s as f64;
                let p = [c[0], c[1] + side * (w + d / 2.0 - 0.3)];
                let top = z + 2.0 * (s + 1) as f64 / 9.0;
                slab(b.of(WHITE_MARBLE), p, [1.0, 0.0], 0.2 * w, d + 0.6, z, top);
            }
        }
    }
    // the hall: a ring of red pillars and doors, then roof over roof
    let floor = 6.0;
    lathe(
        b.of(RED),
        c,
        &[(0.80 * r, floor), (0.80 * r, 15.0)],
        24,
        0.0,
    );
    for i in 0..12 {
        let a = i as f64 * 30f64.to_radians();
        let p = [c[0] + 0.85 * r * a.cos(), c[1] + 0.85 * r * a.sin()];
        column(b.of(RED), p, 0.42, floor, 14.6, 8);
        let a = a + 15f64.to_radians();
        let u = [-a.sin(), a.cos()];
        let p = [c[0] + 0.795 * r * a.cos(), c[1] + 0.795 * r * a.sin()];
        for s in [-1.45, 0.0, 1.45] {
            let q = [p[0] + u[0] * s, p[1] + u[1] * s];
            slab(b.of(DARK), q, u, 1.1, 0.35, floor + 1.4, floor + 6.2);
        }
    }
    for (eaves, z, inner, up, wall) in [
        (r, 14.4, 0.70 * r, 18.0, 20.4),
        (0.82 * r, 20.0, 0.53 * r, 23.4, 25.8),
        (0.66 * r, 25.4, 0.0, 36.0, 0.0),
    ] {
        // painted beams under the eaves
        lathe(
            b.of(TURQUOISE),
            c,
            &[(0.86 * eaves, z - 0.9), (0.97 * eaves, z)],
            24,
            0.0,
        );
        let mut line = vec![(0.97 * eaves, z), (eaves, z), (eaves, z + 0.35)];
        for i in 1..=6 {
            let t = i as f64 / 6.0;
            // hollow, as the roofs there are: steeper towards the top
            let q = eaves + (inner.max(0.9) - eaves) * t;
            line.push((q, z + 0.35 + (up - z - 0.35) * (0.6 * t + 0.4 * t * t)));
        }
        lathe(b.of(BLUE), c, &line, 24, 0.0);
        if wall > 0.0 {
            lathe(b.of(RED), c, &[(inner, up - 0.2), (inner, wall)], 24, 0.0);
        }
    }
    let ball = [
        (0.9, 35.8),
        (1.0, 36.4),
        (0.7, 36.8),
        (1.1, 37.5),
        (0.7, 38.2),
        (0.0, 38.6),
    ];
    lathe(b.of(GOLD), c, &ball, 12, 0.0);
    Some(b)
}

/// A prang: steep terraces with stairs, a shaft of many edges, a head like an ear of maize.
pub fn prang(c: P2, r: f64, high: f64, f: Option<Frame>) -> Option<Built> {
    let mut b = Built::default();
    let mut z = 0.0;
    // terraces, each with a dark band of figures round it
    let slim = high / r > 4.4; // the great one stands on three of them, the small on one
    let steps: &[(f64, f64)] = if slim {
        &[(1.0, 0.09), (0.8, 0.09), (0.64, 0.09), (0.5, 0.07)]
    } else {
        &[(1.0, 0.14), (0.78, 0.12)]
    };
    for (wide, tall) in steps {
        let (w, h) = (wide * r, tall * high);
        lathe(
            b.of(PORCELAIN),
            c,
            &[(w, z), (0.97 * w, z + 0.45 * h)],
            20,
            0.06,
        );
        let band = [(0.93 * w, z + 0.45 * h), (0.93 * w, z + 0.72 * h)];
        lathe(b.of(PORCELAIN_DARK), c, &band, 20, 0.06);
        let rim = [
            (0.97 * w, z + 0.72 * h),
            (w, z + 0.85 * h),
            (w, z + h),
            (0.0, z + h),
        ];
        lathe(b.of(PORCELAIN), c, &rim, 20, 0.06);
        z += h;
    }
    if let Some(f) = f.filter(|_| slim) {
        // the four steep stairs
        for g in f.sides() {
            for k in 0..24 {
                let t = 1.12 - 0.62 * k as f64 / 24.0;
                let p = [c[0] + g.out()[0] * t * r, c[1] + g.out()[1] * t * r];
                slab(
                    b.of(PORCELAIN),
                    p,
                    g.u,
                    0.16 * r,
                    0.06 * r,
                    0.0,
                    z * (k + 1) as f64 / 24.0,
                );
            }
        }
    }
    let w = if slim { 0.36 } else { 0.6 } * r;
    let rest = 0.94 * high - z;
    let line = [
        (1.0, 0.0),
        (0.92, 0.1),
        (0.98, 0.12),
        (0.8, 0.22),
        (0.86, 0.24),
        (0.7, 0.36),
        (0.76, 0.38),
        (0.66, 0.5),
        (0.7, 0.52),
        (0.66, 0.7),
        (0.6, 0.84),
        (0.42, 0.95),
        (0.1, 1.0),
    ];
    let line = line.map(|(a, t)| (a * w, z + t * rest));
    lathe(b.of(PORCELAIN), c, &line, 24, 0.16);
    let tip = z + rest;
    lathe(
        b.of(GOLD),
        c,
        &[
            (0.05 * w, tip - 0.2),
            (0.12 * w, tip + 0.02 * high),
            (0.0, high),
        ],
        6,
        0.0,
    );
    Some(b)
}

/// A stupa: a round foot, a bell and a spire, its foot at `z`.
pub fn stupa(b: &mut Built, c: P2, r: f64, z: f64, high: f64, skin: Skin) {
    let line = [
        (1.0, 0.0),
        (1.0, 0.1),
        (0.86, 0.12),
        (0.84, 0.3),
        (0.76, 0.46),
        (0.56, 0.58),
        (0.24, 0.64),
        (0.24, 0.72),
        (0.13, 0.74),
        (0.0, 1.0),
    ];
    let line = line.map(|(a, t)| (a * r, z + t * high));
    lathe(b.of(skin), c, &line, 14, 0.0);
}

pub const STUPA: Skin = ("landmark_stupa_stone", [0.52, 0.51, 0.48], 0.95);

/// A ball from `lo` to `hi` over an outline, as `building:shape=sphere` says.
pub fn ball(c: P2, lo: f64, hi: f64) -> Mesh {
    let (r, mid) = ((hi - lo) / 2.0, (lo + hi) / 2.0);
    let line: Vec<(f64, f64)> = (0..=12)
        .map(|k| {
            let a = (k as f64 * 15.0 - 90.0).to_radians();
            (
                if k % 12 == 0 { 0.0 } else { r * a.cos() },
                mid + r * a.sin(),
            )
        })
        .collect();
    let mut m = Mesh::default();
    lathe(&mut m, c, &line, 24, 0.0);
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osm::Tags;

    fn round(c: P2, r: f64) -> Vec<P2> {
        (0..20)
            .map(|k| {
                let a = k as f64 * 18f64.to_radians();
                [c[0] + r * a.cos(), c[1] + r * a.sin()]
            })
            .collect()
    }

    fn made(what: Wonder, outer: &[P2], inside: &[(&Tags, Vec<P2>)]) -> Option<Built> {
        build(
            what,
            &Site {
                outer,
                holes: &[],
                inside,
                xy: &|_, _| [0.0, 0.0],
                ground: &|_| 0.0,
                height: None,
            },
        )
    }

    fn top(b: &Built) -> f32 {
        let tops = b.0.iter().filter_map(|(_, m)| m.bounds());
        tops.fold(0.0, |a, (_, hi)| a.max(hi[2]))
    }

    #[test]
    fn they_are_as_high_as_they_are() {
        let tag = |k: &str, v: &str| Tags::from([(k.to_string(), v.to_string())]);
        let square = |a: f64, b: f64| vec![[-a, -b], [a, -b], [a, b], [-a, b]];
        let (green, tower) = (tag("name", "Kubbe-i Hadra"), tag("man_made", "tower"));
        let near = |what, outer: &[P2], inside: &[(&Tags, Vec<P2>)], h: f32| {
            let t = top(&made(what, outer, inside).unwrap());
            assert!((t - h).abs() < 1.2, "{what:?}: {t}");
        };
        let tomb = round([5.0, -12.0], 4.1);
        near(
            Wonder::Mevlana,
            &square(22.0, 20.0),
            &[(&green, tomb)],
            25.0,
        );
        near(Wonder::Celsus, &square(8.0, 11.1), &[], 17.0);
        let shaft = round([0.0, 0.0], 11.5);
        near(
            Wonder::Atakule,
            &square(50.0, 30.0),
            &[(&tower, shaft)],
            125.0,
        );
        near(Wonder::PrayerHall, &round([0.0, 0.0], 14.2), &[], 38.0);
        near(Wonder::WatArun, &round([0.0, 0.0], 17.5), &[], 81.85);
        // without what the map has of them there is nothing to go by
        assert!(made(Wonder::Mevlana, &square(22.0, 20.0), &[]).is_none());
        assert!(made(Wonder::Atakule, &square(50.0, 30.0), &[]).is_none());
        assert!(made(Wonder::PrayerHall, &square(50.0, 30.0), &[]).is_none());
    }

    #[test]
    fn the_domes_of_konya_do_not_run_into_each_other() {
        let green = Tags::from([("name".to_string(), "Kubbe-i Hadra".to_string())]);
        let outer = [[-22.0, -20.0], [22.0, -20.0], [22.0, 20.0], [-22.0, 20.0]];
        let b = made(
            Wonder::Mevlana,
            &outer,
            &[(&green, round([5.0, -12.0], 4.1))],
        )
        .unwrap();
        let lead = b.0.iter().find(|(s, _)| s.0 == LEAD.0).unwrap();
        // two great domes reach 9 + 2.4 + 0.85 * 7.6 m
        let high = lead.1.positions.iter().filter(|p| p[2] > 17.5).count();
        assert!(high >= 2, "{high}");
    }

    #[test]
    fn a_ball_is_round() {
        let (lo, hi) = ball([3.0, 4.0], 205.0, 235.0).bounds().unwrap();
        assert!((hi[0] - lo[0] - 30.0).abs() < 0.3 && lo[2] == 205.0 && hi[2] == 235.0);
    }
}
