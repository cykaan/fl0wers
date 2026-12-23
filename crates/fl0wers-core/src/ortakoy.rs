// SPDX-License-Identifier: MIT OR Apache-2.0
//! On the shore of Ortaköy, two works of the Balyans, and across the water the fountain by the
//! Küçüksu pavilion (see landmarks.rs).
//!
//! The Büyük Mecidiye (Ortaköy) mosque: a square hall under one dome about 12 m wide on a blind
//! drum, buttress towers at its corners, wide high windows in two rows with a moulding between
//! the floors, all raised some 2 m over the quay; before it the sultan's pavilion of two plain
//! storeys, with a wing on either side, and out of that two slim minarets with one balcony each
//! (aa.com.tr; tarihgezisi.com; degisti.com; turkcebilgi.com). Its outline is the map's.
//!
//! The Esma Sultan mansion: only the brick walls of its three storeys are left from the fire of
//! 1975, and a hall of steel and glass stands within them (wikipedia.org; milliyet.com.tr);
//! rectangular windows, cornices between the storeys, triangular gables (kureansiklopedi.com).
//!
//! The Mihrişah Sultan fountain: 3.2 x 3.9 m on three steps, four faces with a round-headed
//! niche each, basins on two of them, columns in the corners, wide eaves, small turrets round
//! one dome (kureansiklopedi.com). Sizes not named here are from the look of it.

use crate::balyan::{urn, Frame};
use crate::landmarks::{beam, lathe, p3, slab, unit, walls, Built, Site, Skin};
use crate::mesh;
use crate::palaces::{column, disc, pane};
use crate::roof::{self, P2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shore {
    Mosque,
    Mansion,
    Fountain,
}

const STONE: Skin = ("landmark_palace_stone", [0.93, 0.91, 0.85], 0.8);
const TRIM: Skin = ("landmark_marble", [0.94, 0.93, 0.90], 0.5);
const RELIEF: Skin = ("landmark_palace_relief", [0.80, 0.78, 0.72], 0.8);
const GLASS: Skin = ("landmark_palace_glass", [0.20, 0.25, 0.30], 0.2);
const LEAD: Skin = ("landmark_palace_lead", [0.55, 0.58, 0.61], 0.6);
const GOLD: Skin = ("landmark_gold", [0.88, 0.66, 0.17], 0.25);
const BRICK: Skin = ("landmark_ruin_brick", [0.64, 0.40, 0.30], 0.95);
const STEEL: Skin = ("landmark_dark_steel", [0.24, 0.25, 0.27], 0.4);
const HALL_GLASS: Skin = ("landmark_hall_glass", [0.42, 0.55, 0.62], 0.12);

pub fn build(what: Shore, site: &Site) -> Option<Built> {
    match what {
        Shore::Mosque => mosque(site.outer),
        Shore::Mansion => mansion(&Frame::over(site.outer)?),
        Shore::Fountain => fountain(&Frame::over(site.outer)?),
    }
}

/// Floor of the mosque over the quay, the moulding between its floors, the eaves of the hall
/// and of the pavilion.
const FLOOR: f64 = 2.0;
const GALLERY: f64 = 8.8;
const HALL: f64 = 15.4;
const PAVILION: f64 = 11.6;

fn mosque(outer: &[P2]) -> Option<Built> {
    let mut ring = roof::simplify(outer);
    if mesh::signed_area(&ring) < 0.0 {
        ring.reverse();
    }
    let n = ring.len();
    // the hall: three walls of about 21 m one after the other
    let long = |i: usize| (17.0..26.0).contains(&unit(ring[i % n], ring[(i + 1) % n]).1);
    let k = (0..n).find(|&i| n > 6 && long(i) && long(i + 1) && long(i + 2))?;
    let [a, b0, c0, d] = [0, 1, 2, 3].map(|j| ring[(k + j) % n]);
    let ((v, deep), (_, wide)) = (unit(a, b0), unit(b0, c0));
    let f = Frame {
        c: [0, 1].map(|j| (a[j] + b0[j] + c0[j] + d[j]) / 4.0),
        u: [-v[1], v[0]],
        long: wide / 2.0,
        short: deep / 2.0,
    };
    // a hall that is no square is not this one
    if (deep - wide).abs() > 3.0 {
        return None;
    }
    let mut b = Built::default();
    let rest: Vec<P2> = (3..=n).map(|i| ring[(k + i) % n]).collect();
    // the way in, between the wings: a door and steps
    let t = rest
        .iter()
        .map(|p| {
            let e = [p[0] - f.c[0], p[1] - f.c[1]];
            (e[0] * f.u[0] + e[1] * f.u[1], e[0] * v[0] + e[1] * v[1])
        })
        .filter(|p| p.0.abs() < 0.9 * f.long)
        .map(|p| p.1)
        .filter(|t| *t < -f.short - 2.0)
        .fold(f64::MIN, f64::max);
    // the pavilion: every other wall
    for i in 3..n {
        let (p, q) = (ring[(k + i) % n], ring[(k + i + 1) % n]);
        plain_front(&mut b, p, q, f.at(0.0, t));
    }
    walls(b.of(STONE), &rest, 0.0, PAVILION);
    match crate::skeleton::roof(&rest, &[], 6.0) {
        Some(r) => {
            let m = b.of(LEAD);
            for s in &r.sides {
                let at = |k: usize| p3(s[k].0, PAVILION + s[k].1 * 0.25);
                for k in 1..s.len() - 1 {
                    m.tri(at(0), at(k), at(k + 1));
                }
            }
            for t in &r.top {
                roof::flat_top(t, &[], PAVILION + 1.5, m);
            }
        }
        None => {
            roof::flat_top(&rest, &[], PAVILION, b.of(LEAD));
        }
    }
    hall(&mut b, &f);
    // the minarets, out of the pavilion on either side of the hall
    for s in [-1.0, 1.0] {
        minaret(&mut b, f.at(s * (f.long + 2.2), -f.short - 3.2), f.u);
    }
    // (the wall set back between the wings is the nearest of them)
    if t > -40.0 {
        let g = f.turned().turned();
        pane(
            b.of(TRIM),
            g.at(0.0, -t),
            g.u,
            3.2,
            (FLOOR, 7.4),
            true,
            0.14,
        );
        pane(
            b.of(GLASS),
            g.at(0.0, -t),
            g.u,
            2.2,
            (FLOOR, 6.7),
            true,
            0.2,
        );
        for k in 0..10 {
            let far = 4.4 - 0.32 * k as f64;
            let z = FLOOR / 10.0 * (k + 1) as f64;
            slab(b.of(TRIM), g.at(0.0, -t + far / 2.0), g.u, 6.4, far, 0.0, z);
        }
    }
    Some(b)
}

/// A wall of the sultan's pavilion: two storeys, with little on it, no window by the door.
fn plain_front(b: &mut Built, p: P2, q: P2, door: P2) {
    let (u, l) = unit(p, q);
    if l < 0.3 {
        return;
    }
    let at = |s: f64| [p[0] + u[0] * s, p[1] + u[1] * s];
    for (z0, z1, w) in [
        (0.0, FLOOR, 0.4),
        (6.5, 6.8, 0.4),
        (PAVILION - 0.5, PAVILION, 0.9),
        (PAVILION, PAVILION + 0.8, 0.4),
    ] {
        slab(b.of(TRIM), at(l / 2.0), u, l + w, w, z0, z1);
    }
    if l < 2.2 {
        return;
    }
    let bays = (l / 3.3).round().max(1.0) as usize;
    for k in 0..bays {
        let c = at((k as f64 + 0.5) * l / bays as f64);
        for (z0, z1) in [(2.9, 5.8), (7.5, 10.4)] {
            if z0 < 7.0 && unit(c, door).1 < 2.6 {
                continue;
            }
            pane(b.of(TRIM), c, u, 1.8, (z0 - 0.3, z1 + 0.3), true, 0.05);
            pane(b.of(GLASS), c, u, 1.25, (z0, z1), true, 0.1);
        }
    }
}

fn hall(b: &mut Built, f: &Frame) {
    let ring = [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)]
        .map(|(s, t)| f.at(s * f.long, t * f.short));
    walls(b.of(STONE), &ring, 0.0, HALL);
    roof::flat_top(&ring, &[], HALL, b.of(LEAD));
    let half = f.long.min(f.short);
    for (i, g) in f.sides().into_iter().enumerate() {
        // (the third looks on the pavilion, and shows only over its roof)
        let shown = i != 2;
        let (w, t) = (g.long, g.short);
        let span = 2.0 * w;
        for (z0, z1, d) in [
            (0.0, FLOOR, 0.5),
            (GALLERY - 0.25, GALLERY + 0.25, 0.5),
            (HALL - 1.2, HALL - 0.8, 1.6),
            (HALL - 0.4, HALL, 2.4),
        ] {
            if shown || z0 > PAVILION {
                slab(b.of(TRIM), g.at(0.0, t), g.u, span + d, d, z0, z1);
            }
        }
        let (edge, inner) = (w - 1.0, (w - 1.0) / 3.0);
        for s in [-edge, -inner, inner, edge] {
            if !shown {
                break;
            }
            // a fluted column before the wall, over both rows of windows
            slab(
                b.of(TRIM),
                g.at(s, t + 0.35),
                g.u,
                1.5,
                1.3,
                0.0,
                FLOOR + 1.0,
            );
            let shaft = [
                (0.62, FLOOR + 1.0),
                (0.62, FLOOR + 1.3),
                (0.5, FLOOR + 1.5),
                (0.44, HALL - 2.1),
                (0.72, HALL - 1.2),
            ];
            lathe(b.of(TRIM), g.at(s, t + 0.4), &shaft, 16, 0.08);
        }
        for k in [-1.0, 0.0, 1.0] {
            if !shown {
                break;
            }
            let c = g.at(k * 2.0 * inner, t);
            let wide = 2.0 * inner - 1.9;
            for (z0, z1) in [(FLOOR + 1.1, GALLERY - 0.7), (GALLERY + 0.8, HALL - 1.7)] {
                pane(
                    b.of(RELIEF),
                    c,
                    g.u,
                    wide + 0.9,
                    (z0 - 0.3, z1 + 0.35),
                    true,
                    0.04,
                );
                pane(b.of(GLASS), c, g.u, wide, (z0, z1), true, 0.09);
                // the bars of the great panes
                for s in [-wide / 6.0, wide / 6.0] {
                    let c = [0, 1].map(|j| c[j] + g.u[j] * s);
                    slab(b.of(TRIM), c, g.u, 0.12, 0.26, z0, z1 - wide * 0.05);
                }
                let z = z1 - wide / 2.0;
                slab(b.of(TRIM), c, g.u, wide, 0.26, z - 0.06, z + 0.06);
            }
        }
        // the great arch that carries the dome, rising over the cornice
        let (r, high, far, near) = (half * 0.62, 3.9, half * 0.84, half * 0.45);
        let on = |s: f64, t: f64, z: f64| p3(g.at(s, t), z);
        const N: usize = 12;
        let line = |k: usize| {
            let a = std::f64::consts::PI * k as f64 / N as f64;
            (-r * a.cos(), HALL + high * a.sin())
        };
        for k in 0..N {
            let ((s0, z0), (s1, z1)) = (line(k), line(k + 1));
            let m = b.of(STONE);
            m.quad(
                on(s0, far, HALL),
                on(s1, far, HALL),
                on(s1, far, z1),
                on(s0, far, z0),
            );
            let m = b.of(LEAD);
            m.quad(
                on(s0, far, z0),
                on(s1, far, z1),
                on(s1, near, z1),
                on(s0, near, z0),
            );
            let (p, q) = (g.at(s0, far), g.at(s1, far));
            beam(b.of(TRIM), [p[0], p[1], z0], [q[0], q[1], z1], 0.22);
        }
        // the tower over the corner to its right
        let c = g.at(half * 0.8, half * 0.8);
        slab(b.of(STONE), c, g.u, 2.5, 2.5, HALL, HALL + 4.2);
        slab(b.of(TRIM), c, g.u, 3.0, 3.0, HALL + 4.0, HALL + 4.4);
        let cap = [
            (1.35, HALL + 4.4),
            (1.3, HALL + 5.0),
            (0.7, HALL + 5.7),
            (0.0, HALL + 6.0),
        ];
        lathe(b.of(LEAD), c, &cap, 12, 0.0);
        urn(b.of(TRIM), c, HALL + 5.9, 0.4);
        for h in (Frame {
            c,
            long: 1.25,
            short: 1.25,
            ..g
        })
        .sides()
        {
            pane(
                b.of(RELIEF),
                h.at(0.0, 1.25),
                h.u,
                1.2,
                (HALL + 0.7, HALL + 3.6),
                true,
                0.05,
            );
        }
    }
    // the drum, without windows, and the dome
    let r = 6.5;
    let z = HALL + 6.2;
    let drum = [
        (r + 0.5, HALL),
        (r + 0.5, z - 2.4),
        (r + 0.2, z - 2.2),
        (r + 0.2, z - 0.5),
        (r + 0.7, z - 0.4),
        (r + 0.7, z),
    ];
    lathe(b.of(STONE), f.c, &drum, 32, 0.0);
    for k in 0..16 {
        let a = k as f64 / 16.0 * std::f64::consts::TAU;
        let u = [a.cos(), a.sin()];
        let c = [0, 1].map(|j| f.c[j] + u[j] * (r + 0.25));
        slab(b.of(TRIM), c, u, 0.4, 0.6, z - 2.2, z - 0.4);
    }
    let mut cover = vec![(r + 0.7, z), (r, z + 0.3)];
    for k in 1..9 {
        let a = std::f64::consts::FRAC_PI_2 * k as f64 / 9.0;
        cover.push((r * a.cos(), z + 0.3 + 0.86 * r * a.sin()));
    }
    let top = z + 0.3 + 0.86 * r;
    cover.push((0.0, top));
    lathe(b.of(LEAD), f.c, &cover, 32, 0.0);
    let finial = [
        (0.3, top - 0.1),
        (0.12, top + 0.4),
        (0.42, top + 0.9),
        (0.1, top + 1.4),
        (0.28, top + 1.8),
        (0.0, top + 3.2),
    ];
    lathe(b.of(GOLD), f.c, &finial, 10, 0.0);
}

fn minaret(b: &mut Built, c: P2, u: P2) {
    slab(b.of(STONE), c, u, 3.0, 3.0, 0.0, 14.6);
    slab(b.of(TRIM), c, u, 3.5, 3.5, 14.2, 14.7);
    let foot = [
        (1.5, 14.7),
        (1.55, 15.6),
        (1.2, 16.6),
        (1.3, 17.0),
        (1.05, 17.3),
    ];
    lathe(b.of(TRIM), c, &foot, 16, 0.0);
    lathe(b.of(STONE), c, &[(1.05, 17.3), (0.95, 32.0)], 24, 0.07);
    let balcony = [
        (0.95, 31.6),
        (1.3, 32.3),
        (1.85, 33.2),
        (1.95, 33.4),
        (1.95, 34.5),
        (1.8, 34.5),
        (1.8, 33.5),
        (0.8, 33.5),
    ];
    lathe(b.of(TRIM), c, &balcony, 16, 0.0);
    lathe(b.of(STONE), c, &[(0.85, 33.5), (0.82, 38.2)], 24, 0.07);
    let cap = [
        (0.82, 38.0),
        (1.1, 38.3),
        (1.1, 38.6),
        (0.75, 40.4),
        (0.12, 45.0),
        (0.0, 45.1),
    ];
    lathe(b.of(LEAD), c, &cap, 16, 0.0);
    let tip = [
        (0.1, 45.0),
        (0.28, 45.5),
        (0.08, 45.9),
        (0.18, 46.2),
        (0.0, 47.2),
    ];
    lathe(b.of(GOLD), c, &tip, 8, 0.0);
}

fn mansion(f: &Frame) -> Option<Built> {
    if !(35.0..65.0).contains(&(2.0 * f.long)) || !(10.0..25.0).contains(&(2.0 * f.short)) {
        return None;
    }
    let mut b = Built::default();
    const THICK: f64 = 0.8;
    // sill and head of the windows of each storey, the top of the walls
    let storeys = [(1.0, 3.6), (5.8, 9.4), (11.4, 14.0)];
    let top = 15.4;
    for g in f.sides() {
        let (w, t) = (g.long, g.short - THICK / 2.0);
        // the walls as piers with beams and sills between them: one looks through
        let bays = (2.0 * w / 3.3).round() as usize;
        let step = 2.0 * w / bays as f64;
        let hole = 1.5;
        for k in 0..=bays {
            let s = k as f64 * step - w;
            let (from, to) = (
                (s - (step - hole) / 2.0).max(-w),
                (s + (step - hole) / 2.0).min(w),
            );
            slab(
                b.of(BRICK),
                g.at((from + to) / 2.0, t),
                g.u,
                to - from,
                THICK,
                0.0,
                top,
            );
        }
        for k in 0..bays {
            let c = g.at((k as f64 + 0.5) * step - w, t);
            // a door in the middle of each end
            let door = g.long < g.short && k == bays / 2;
            let mut z = 0.0;
            for (i, (sill, head)) in storeys.into_iter().enumerate() {
                if !(door && i == 0) {
                    slab(b.of(BRICK), c, g.u, hole, THICK, z, sill);
                    slab(
                        b.of(TRIM),
                        c,
                        g.u,
                        hole + 0.3,
                        THICK + 0.2,
                        sill - 0.15,
                        sill,
                    );
                }
                slab(
                    b.of(TRIM),
                    c,
                    g.u,
                    hole + 0.5,
                    THICK + 0.16,
                    head,
                    head + 0.3,
                );
                z = head + 0.3;
            }
            slab(b.of(BRICK), c, g.u, hole, THICK, z, top);
        }
        for (z, d) in [(4.7, 0.3), (10.4, 0.3), (top, 0.6)] {
            slab(
                b.of(TRIM),
                g.at(0.0, t),
                g.u,
                2.0 * w + d,
                THICK + d,
                z - 0.2,
                z + 0.15,
            );
        }
        // the gable over the middle
        let (r, high) = (
            if g.long < g.short {
                0.75 * w
            } else {
                2.0 * step
            },
            2.6,
        );
        let on = |s: f64, t: f64, z: f64| p3(g.at(s, t), z);
        let (o, i) = (t + THICK / 2.0, t - THICK / 2.0);
        let z = top + 0.15;
        let m = b.of(BRICK);
        m.tri(on(-r, o, z), on(r, o, z), on(0.0, o, z + high));
        m.tri(on(r, i, z), on(-r, i, z), on(0.0, i, z + high));
        let m = b.of(TRIM);
        for (a, c) in [(r, 0.0), (0.0, -r)] {
            let h = |s: f64| z + high * (1.0 - s.abs() / r);
            m.quad(
                on(a, o, h(a)),
                on(a, i, h(a)),
                on(c, i, h(c)),
                on(c, o, h(c)),
            );
            let (p, q) = (g.at(a, t), g.at(c, t));
            beam(m, [p[0], p[1], h(a)], [q[0], q[1], h(c)], 0.2);
        }
        disc(b.of(TRIM), g.at(0.0, o + 0.05), g.u, z + 0.95, 0.5);
    }
    // the hall of steel and glass within
    let (s, t, high) = (f.long - 2.2, f.short - 2.2, 13.4);
    let ring = [(-s, t), (s, t), (s, -t), (-s, -t)].map(|(s, t)| f.at(s, t));
    walls(b.of(HALL_GLASS), &ring, 0.0, high);
    roof::flat_top(&ring, &[], high, b.of(HALL_GLASS));
    for g in f.sides() {
        let (w, t) = (g.long - 2.2, g.short - 2.2);
        let n = (2.0 * w / 4.0).round() as usize;
        for k in 0..=n {
            let s = 2.0 * w * k as f64 / n as f64 - w;
            slab(b.of(STEEL), g.at(s, t), g.u, 0.22, 0.3, 0.0, high + 0.15);
            if g.long > g.short {
                slab(
                    b.of(STEEL),
                    g.at(s, t / 2.0),
                    g.u,
                    0.2,
                    t,
                    high,
                    high + 0.25,
                );
            }
        }
        for z in [4.4, 9.0, high] {
            slab(
                b.of(STEEL),
                g.at(0.0, t),
                g.u,
                2.0 * w,
                0.26,
                z - 0.12,
                z + 0.12,
            );
        }
    }
    Some(b)
}

fn fountain(f: &Frame) -> Option<Built> {
    if !(3.0..9.0).contains(&(2.0 * f.long)) || !(3.0..9.0).contains(&(2.0 * f.short)) {
        return None;
    }
    let mut b = Built::default();
    for k in 0..3 {
        let d = 0.35 * k as f64;
        let z = 0.16 * (k + 1) as f64;
        f.block(b.of(TRIM), f.long - d, f.short - d, 0.0, z);
    }
    let (s, t, foot, high) = (1.95, 1.6, 0.48, 4.6);
    f.block(b.of(STONE), s, t, foot, high);
    f.block(b.of(TRIM), s + 0.12, t + 0.12, foot, foot + 0.4);
    f.block(b.of(TRIM), s + 0.15, t + 0.15, high - 0.9, high - 0.75);
    // wide eaves, a low roof up from them
    f.block(b.of(RELIEF), s + 0.6, t + 0.6, high - 0.25, high);
    f.block(b.of(RELIEF), s + 1.25, t + 1.25, high, high + 0.14);
    f.slope(
        b.of(LEAD),
        [s + 1.3, t + 1.3, high + 0.14],
        [s * 0.7, t * 0.7, high + 0.9],
    );
    f.block(b.of(STONE), s * 0.7, t * 0.7, high + 0.5, high + 1.2);
    f.block(b.of(TRIM), s * 0.75, t * 0.75, high + 1.1, high + 1.3);
    let mut cover = vec![(1.15, high + 1.2), (1.15, high + 1.6)];
    for k in 1..6 {
        let a = std::f64::consts::FRAC_PI_2 * k as f64 / 6.0;
        cover.push((1.15 * a.cos(), high + 1.6 + 1.05 * a.sin()));
    }
    cover.push((0.0, high + 2.65));
    lathe(b.of(LEAD), f.c, &cover, 16, 0.0);
    let tip = [
        (0.08, high + 2.6),
        (0.18, high + 2.9),
        (0.05, high + 3.2),
        (0.0, high + 3.7),
    ];
    lathe(b.of(GOLD), f.c, &tip, 8, 0.0);
    for (i, g) in f.sides().into_iter().enumerate() {
        let (w, t) = if i % 2 == 0 { (s, t) } else { (t, s) };
        column(
            b.of(TRIM),
            g.at(w - 0.05, t - 0.05),
            0.2,
            foot + 0.4,
            high - 0.9,
            10,
        );
        // the niche, the gilt lines of verse over it
        pane(
            b.of(TRIM),
            g.at(0.0, t),
            g.u,
            1.9,
            (foot + 0.4, 3.1),
            true,
            0.05,
        );
        pane(
            b.of(RELIEF),
            g.at(0.0, t),
            g.u,
            1.5,
            (foot + 0.4, 2.9),
            true,
            0.09,
        );
        slab(b.of(TRIM), g.at(0.0, t), g.u, 2.2, 0.16, 3.2, 3.65);
        slab(b.of(GOLD), g.at(0.0, t), g.u, 2.0, 0.2, 3.27, 3.58);
        if i % 2 == 0 {
            slab(
                b.of(TRIM),
                g.at(0.0, t + 0.35),
                g.u,
                1.5,
                0.7,
                foot + 0.1,
                foot + 0.75,
            );
        }
        // stone brackets under the eaves
        for k in -2..=2 {
            let c = g.at(k as f64 * w * 0.45, t + 0.45);
            slab(b.of(TRIM), c, g.u, 0.14, 0.9, high - 0.3, high);
        }
        let c = g.at(w * 0.95, t * 0.95);
        let turret = [
            (0.26, high + 0.4),
            (0.26, high + 1.1),
            (0.32, high + 1.15),
            (0.22, high + 1.45),
            (0.0, high + 1.75),
        ];
        lathe(b.of(LEAD), c, &turret, 8, 0.0);
    }
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(what: Shore, ring: &[P2]) -> Option<Built> {
        let site = Site {
            outer: ring,
            holes: &[],
            inside: &[],
            xy: &|_, _| [0.0, 0.0],
            ground: &|_| 0.0,
            height: None,
        };
        build(what, &site)
    }

    fn high(b: &Built) -> f32 {
        b.0.iter()
            .filter_map(|(_, m)| m.bounds())
            .fold(0.0, |a, x| a.max(x.1[2]))
    }

    /// The outline of the Ortaköy mosque as it is mapped, in metres from its first corner.
    fn ortakoy() -> Vec<P2> {
        vec![
            [0.0, 0.0],
            [8.0, 6.4],
            [16.5, -4.1],
            [14.4, -5.7],
            [18.1, -10.4],
            [14.7, -13.1],
            [27.9, -29.5],
            [11.4, -42.8],
            [-1.8, -26.4],
            [-5.3, -29.2],
            [-9.0, -24.6],
            [-11.0, -26.2],
            [-19.5, -15.7],
            [-11.5, -9.3],
            [-5.3, -17.1],
            [6.3, -7.8],
        ]
    }

    #[test]
    fn the_mosque_has_one_dome_and_two_minarets_on_its_own_outline() {
        let ring = ortakoy();
        let b = made(Shore::Mosque, &ring).unwrap();
        assert!((high(&b) - 47.2).abs() < 1e-3);
        // gold at three places: over the dome in the middle of the hall, and on both minarets
        let gold = b.0.iter().find(|(s, _)| s.0 == "landmark_gold").unwrap();
        let mut tips: Vec<P2> = Vec::new();
        for p in &gold.1.positions {
            let p = [p[0], p[1]].map(f64::from);
            if !tips.iter().any(|q| unit(p, *q).1 < 2.0) {
                tips.push(p);
            }
        }
        assert_eq!(tips.len(), 3);
        for p in &tips {
            assert!(roof::contains(&ring, *p), "{p:?}");
        }
        assert!(tips.iter().any(|p| unit(*p, [13.05, -27.95]).1 < 2.0));
        // nothing far out of the outline but the steps between the wings
        for p in b.0.iter().flat_map(|(_, m)| &m.positions) {
            let q = [p[0], p[1]].map(f64::from);
            assert!(roof::contains(&ring, q) || roof::dist_to_ring(&ring, q) < 4.6);
        }
        // a plain square is some other mosque
        let square = [[0.0, 0.0], [21.0, 0.0], [21.0, 21.0], [0.0, 21.0]];
        assert!(made(Shore::Mosque, &square).is_none());
    }

    #[test]
    fn one_looks_through_the_windows_of_the_mansion() {
        let ring = [[-24.5, -8.2], [24.5, -8.2], [24.5, 8.2], [-24.5, 8.2]];
        let b = made(Shore::Mansion, &ring).unwrap();
        // no brick crosses the middle of a window of the long wall
        let bays = (49.0f64 / 3.3).round();
        let x = 0.5 * 49.0 / bays - 24.5;
        let brick =
            b.0.iter()
                .find(|(s, _)| s.0 == "landmark_ruin_brick")
                .unwrap();
        for t in brick.1.indices.chunks(3) {
            let p = t.iter().map(|&i| brick.1.positions[i as usize]);
            let over = |k: usize, at: f64| {
                let v = p.clone().map(|p| f64::from(p[k]));
                v.clone().fold(f64::MAX, f64::min) < at && v.fold(f64::MIN, f64::max) > at
            };
            let front = p.clone().all(|p| p[1] < -7.0);
            assert!(!(front && over(0, x) && over(2, 7.6)));
        }
    }

    #[test]
    fn the_fountain_stands_on_its_steps() {
        let ring = [[-2.9, -2.5], [2.9, -2.5], [2.9, 2.5], [-2.9, 2.5]];
        let b = made(Shore::Fountain, &ring).unwrap();
        assert!((7.0..9.0).contains(&high(&b)));
        let far = b.0.iter().filter_map(|(_, m)| m.bounds());
        let far = far.fold(0.0f32, |a, x| a.max(x.1[0]));
        assert!(far < 3.4, "{far}");
        assert!(made(
            Shore::Fountain,
            &[[0.0, 0.0], [20.0, 0.0], [20.0, 9.0], [0.0, 9.0]]
        )
        .is_none());
    }
}
