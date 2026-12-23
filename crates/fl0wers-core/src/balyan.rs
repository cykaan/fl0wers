// SPDX-License-Identifier: MIT OR Apache-2.0
//! The small works of the Balyans round their palaces (palaces.rs): the clock tower of
//! Dolmabahçe, its two great gates, and the sea kiosks of Beylerbeyi.
//!
//! The tower is 27 m high on a base 12 m square, of four storeys that get narrower: six steps
//! on each side with a fountain at each corner, a ground floor with an arch and paired columns
//! on each face, a first floor with the sultan's monogram towards the sea and the land, a
//! plainer second, a balcony, and a clock on each face of the third (ntv.com.tr;
//! ahaber.com.tr). The Treasury Gate is like a Roman triumphal arch: the middle open, a blind
//! niche on either side, two fluted columns on high pedestals by each, a gilt oval monogram and
//! an urn above. The Sultan's Gate is hollow inside and out, one arch between two columns under
//! an onion dome with a crown, its curved wings with two columns each ending in four small
//! square towers (nalanyilmaz.blogspot.com). The kiosks stand at the ends of the sea wall under
//! roofs like tents (islamansiklopedisi.org.tr). Sizes not named here are from the look of it.

use crate::landmarks::{beam, lathe, lerp, p3, slab, unit, walls, Built, Site, Skin};
use crate::mesh::{self, Mesh};
use crate::palaces::{column, disc, pane};
use crate::roof::{self, P2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Work {
    ClockTower,
    TreasuryGate,
    SultansGate,
    SeaKiosk,
}

const STONE: Skin = ("landmark_palace_stone", [0.93, 0.91, 0.85], 0.8);
const TRIM: Skin = ("landmark_marble", [0.94, 0.93, 0.90], 0.5);
const RELIEF: Skin = ("landmark_palace_relief", [0.80, 0.78, 0.72], 0.8);
const GLASS: Skin = ("landmark_palace_glass", [0.20, 0.25, 0.30], 0.2);
const LEAD: Skin = ("landmark_palace_lead", [0.55, 0.58, 0.61], 0.6);
const DARK: Skin = ("landmark_opening", [0.16, 0.13, 0.11], 0.7);
const IRON: Skin = ("landmark_railing", [0.20, 0.20, 0.21], 0.6);
const GOLD: Skin = ("landmark_gold", [0.88, 0.66, 0.17], 0.25);

/// Which one a name in Dolmabahçe or Beylerbeyi stands for.
pub fn named(name: &str) -> Option<Work> {
    if name.starts_with("Dolmabahçe Sarayı Hazine Kapı") {
        Some(Work::TreasuryGate)
    } else if name.starts_with("Dolmabahçe Sarayı Saltanat Kapı") {
        Some(Work::SultansGate)
    } else if name.starts_with("Beylerbeyi Sarayı") && name.ends_with("Sahil Köşkü") {
        Some(Work::SeaKiosk)
    } else {
        None
    }
}

pub fn build(what: Work, site: &Site) -> Option<Built> {
    let f = Frame::over(site.outer)?;
    let fits = |long: (f64, f64), short: (f64, f64)| {
        (long.0..long.1).contains(&(2.0 * f.long)) && (short.0..short.1).contains(&(2.0 * f.short))
    };
    match what {
        Work::ClockTower => fits((7.5, 14.0), (7.5, 14.0)).then(|| clock_tower(&f)),
        Work::TreasuryGate => fits((14.0, 26.0), (3.0, 12.0)).then(|| treasury_gate(&f)),
        Work::SultansGate => fits((14.0, 26.0), (2.0, 9.0)).then(|| sultans_gate(&f)),
        Work::SeaKiosk => fits((7.0, 18.0), (6.0, 14.0)).then(|| sea_kiosk(&f)),
    }
}

/// Seen from without: `s` metres to the right of the middle along the wall, `t` before it.
#[derive(Clone, Copy)]
pub struct Frame {
    pub c: P2,
    pub u: P2,
    /// Half sizes along `u` and across.
    pub long: f64,
    pub short: f64,
}

impl Frame {
    /// Square to the longest side of a four-sided outline, or near enough.
    pub fn over(ring: &[P2]) -> Option<Frame> {
        // an outline that does not fill its box is something else
        Frame::round(ring)
            .filter(|f| mesh::signed_area(ring).abs() >= 0.85 * 4.0 * f.long * f.short)
    }

    /// The box round any outline, along its longest wall.
    pub fn round(ring: &[P2]) -> Option<Frame> {
        let ring = roof::simplify(ring);
        let n = ring.len();
        if n < 3 {
            return None;
        }
        let (mut u, mut most) = ([1.0, 0.0], 0.0);
        for i in 0..n {
            let (d, l) = unit(ring[i], ring[(i + 1) % n]);
            if l > most {
                (u, most) = (d, l);
            }
        }
        let f = Frame {
            c: [0.0; 2],
            u,
            long: 0.0,
            short: 0.0,
        };
        let v = f.out();
        let span = |d: P2| {
            ring.iter()
                .map(|p| p[0] * d[0] + p[1] * d[1])
                .fold((f64::MAX, f64::MIN), |a, x| (a.0.min(x), a.1.max(x)))
        };
        let ((s0, s1), (t0, t1)) = (span(u), span(v));
        let (s, t) = ((s0 + s1) / 2.0, (t0 + t1) / 2.0);
        Some(Frame {
            c: [0, 1].map(|k| u[k] * s + v[k] * t),
            long: (s1 - s0) / 2.0,
            short: (t1 - t0) / 2.0,
            ..f
        })
    }

    pub fn out(&self) -> P2 {
        [self.u[1], -self.u[0]]
    }

    pub fn at(&self, s: f64, t: f64) -> P2 {
        let v = self.out();
        [0, 1].map(|k| self.c[k] + self.u[k] * s + v[k] * t)
    }

    /// The same, seen from the next side round.
    pub fn turned(&self) -> Frame {
        Frame {
            u: [-self.u[1], self.u[0]],
            long: self.short,
            short: self.long,
            ..*self
        }
    }

    pub fn sides(&self) -> [Frame; 4] {
        let b = self.turned();
        let c = b.turned();
        [*self, b, c, c.turned()]
    }

    /// A box round the middle, `s` by `t` half wide.
    pub fn block(&self, m: &mut Mesh, s: f64, t: f64, z0: f64, z1: f64) {
        slab(m, self.c, self.u, 2.0 * s, 2.0 * t, z0, z1);
    }

    /// A slanting ring between two boxes round the middle: half sizes and height of each.
    pub fn slope(&self, m: &mut Mesh, a: [f64; 3], b: [f64; 3]) {
        let ring = |[s, t, z]: [f64; 3]| {
            // counterclockwise: `at` counts t to the right of u
            [(-s, t), (s, t), (s, -t), (-s, -t)].map(|(s, t)| p3(self.at(s, t), z))
        };
        let (p, q) = (ring(a), ring(b));
        for k in 0..4 {
            let j = (k + 1) % 4;
            if b[0] < 1e-6 && b[1] < 1e-6 {
                m.tri(p[k], p[j], q[k]);
            } else {
                m.quad(p[k], p[j], q[j], q[k]);
            }
        }
    }

    /// A wall `2 * half` wide with a round-headed passage through it, `deep` to both sides of
    /// the middle: `open` its half width, `spring` where the arch begins.
    fn passage(&self, m: &mut Mesh, half: f64, deep: f64, top: f64, open: f64, spring: f64) {
        let mut line = vec![(-open, 0.0)];
        for k in 0..=10 {
            let a = std::f64::consts::PI * (1.0 - k as f64 / 10.0);
            line.push((open * a.cos(), spring + open * a.sin()));
        }
        line.push((open, 0.0));
        for f in [*self, self.turned().turned()] {
            let on = |s: f64, z: f64| p3(f.at(s, deep), z);
            for (a, b) in [(-half, -open), (open, half)] {
                m.quad(on(a, 0.0), on(b, 0.0), on(b, top), on(a, top));
            }
            for w in line[1..line.len() - 1].windows(2) {
                let ((s0, z0), (s1, z1)) = (w[0], w[1]);
                m.quad(on(s0, z0), on(s1, z1), on(s1, top), on(s0, top));
            }
        }
        for w in line.windows(2) {
            let ((s0, z0), (s1, z1)) = (w[0], w[1]);
            let (f, b) = (|s| self.at(s, deep), |s| self.at(s, -deep));
            m.quad(p3(f(s0), z0), p3(b(s0), z0), p3(b(s1), z1), p3(f(s1), z1));
        }
        // its ends and its top
        let r = [(-half, deep), (half, deep), (half, -deep), (-half, -deep)];
        let r = r.map(|(s, t)| self.at(s, t));
        for k in [1, 3] {
            let (a, b) = (r[k], r[(k + 1) % 4]);
            m.quad(p3(a, 0.0), p3(b, 0.0), p3(b, top), p3(a, top));
        }
        m.quad(p3(r[0], top), p3(r[1], top), p3(r[2], top), p3(r[3], top));
    }

    /// A moulding round an arch: `r` its radius, `spring` its foot, `t` how far out.
    fn arch_band(&self, m: &mut Mesh, r: f64, spring: f64, t: f64) {
        let on = |k: usize| {
            let a = std::f64::consts::PI * k as f64 / 10.0;
            let p = self.at(-r * a.cos(), t);
            [p[0], p[1], spring + r * a.sin()]
        };
        for k in 0..10 {
            beam(m, on(k), on(k + 1), 0.16);
        }
    }

    /// The sultan's monogram: a gilt oval in a frame of leaves.
    fn monogram(&self, b: &mut Built, s: f64, t: f64, z: f64, r: f64) {
        disc(b.of(RELIEF), self.at(s, t), self.u, z, 1.35 * r);
        disc(b.of(GOLD), self.at(s, t + 0.05), self.u, z, r);
    }
}

fn clock_tower(f: &Frame) -> Built {
    let mut b = Built::default();
    let base = f.long.min(f.short);
    // six steps on each side between the corners
    const STEP: f64 = 0.2;
    let foot = 3.6;
    let podium = 6.0 * STEP;
    f.block(b.of(TRIM), foot, foot, 0.0, podium);
    let run = (base - foot) / 6.0;
    for g in f.sides() {
        for k in 0..6 {
            let far = base - k as f64 * run;
            let (z, mid) = (STEP * (k + 1) as f64, (far + foot) / 2.0);
            slab(b.of(TRIM), g.at(0.0, mid), g.u, 4.4, far - foot, 0.0, z);
        }
        // the corner to the right: a fountain of two basins
        let c = g.at(base - 1.15, base - 1.15);
        slab(b.of(TRIM), c, g.u, 2.3, 2.3, 0.0, 0.5);
        let bowl = [
            (0.35, 0.5),
            (0.28, 1.0),
            (0.95, 1.45),
            (0.95, 1.6),
            (0.2, 1.6),
            (0.16, 2.1),
            (0.55, 2.4),
            (0.55, 2.5),
            (0.1, 2.5),
            (0.0, 2.9),
        ];
        lathe(b.of(TRIM), c, &bowl, 10, 0.0);
    }
    // each storey: half width of its walls, from, to
    let storeys = [
        (2.55, podium, 8.2),
        (2.2, 8.9, 14.8),
        (1.85, 15.4, 19.6),
        (1.6, 20.0, 24.0),
    ];
    for (i, (r, z0, z1)) in storeys.into_iter().enumerate() {
        f.block(b.of(STONE), r, r, z0, z1);
        // the cornice over it, out as far as its columns
        let out = r + [0.95, 0.75, 0.35, 0.45][i];
        let next = [8.9, 15.4, 20.0, 24.6][i];
        f.block(b.of(TRIM), out - 0.2, out - 0.2, z1 - 0.35, z1);
        f.block(b.of(TRIM), out, out, z1, (z1 + next) / 2.0);
        f.block(b.of(TRIM), out - 0.15, out - 0.15, (z1 + next) / 2.0, next);
    }
    for (k, g) in f.sides().into_iter().enumerate() {
        // ground floor: pairs of columns, an arch with a barometer, a door on one side
        let (r, z0, z1) = storeys[0];
        for s in [-2.75, -2.05, 2.05, 2.75] {
            slab(b.of(TRIM), g.at(s, r + 0.4), g.u, 0.62, 0.62, z0, z0 + 1.1);
            column(b.of(TRIM), g.at(s, r + 0.4), 0.24, z0 + 1.1, z1 - 0.35, 10);
        }
        let sill = if k == 0 { z0 } else { z0 + 1.4 };
        let hole = if k == 0 { DARK } else { GLASS };
        pane(b.of(RELIEF), g.at(0.0, r), g.u, 2.7, (z0, 7.3), true, 0.04);
        pane(b.of(hole), g.at(0.0, r), g.u, 1.5, (sill, 5.4), false, 0.09);
        slab(b.of(TRIM), g.at(0.0, r), g.u, 2.0, 0.4, 5.4, 5.65);
        disc(b.of(TRIM), g.at(0.0, r + 0.09), g.u, 6.35, 0.5);
        disc(b.of(DARK), g.at(0.0, r + 0.12), g.u, 6.35, 0.38);
        // first floor: columns by the corners, a window, the monogram to the sea and the land
        let (r, z0, z1) = storeys[1];
        for s in [-1.0, 1.0] {
            slab(
                b.of(TRIM),
                g.at(s * 2.1, r + 0.3),
                g.u,
                0.56,
                0.56,
                z0,
                z0 + 0.8,
            );
            column(
                b.of(TRIM),
                g.at(s * 2.1, r + 0.3),
                0.21,
                z0 + 0.8,
                z1 - 0.35,
                10,
            );
        }
        pane(b.of(TRIM), g.at(0.0, r), g.u, 1.7, (9.5, 12.6), true, 0.05);
        pane(b.of(GLASS), g.at(0.0, r), g.u, 1.2, (9.8, 12.3), true, 0.1);
        if k % 2 == 0 {
            g.monogram(&mut b, 0.0, r + 0.08, 13.55, 0.55);
        }
        // second floor, plain
        let (r, z0, z1) = storeys[2];
        for s in [-1.0, 1.0] {
            slab(b.of(TRIM), g.at(s * (r - 0.3), r), g.u, 0.5, 0.3, z0, z1);
        }
        pane(b.of(TRIM), g.at(0.0, r), g.u, 1.5, (16.0, 18.9), true, 0.05);
        pane(b.of(GLASS), g.at(0.0, r), g.u, 1.0, (16.3, 18.6), true, 0.1);
        // the balcony, and the clock
        let edge = storeys[2].0 + 0.3;
        for i in 0..=8 {
            let s = edge * (i as f64 / 4.0 - 1.0);
            let p = g.at(s, edge);
            beam(b.of(IRON), [p[0], p[1], 20.0], [p[0], p[1], 20.9], 0.03);
        }
        let (p, q) = (g.at(-edge, edge), g.at(edge, edge));
        beam(b.of(IRON), [p[0], p[1], 20.9], [q[0], q[1], 20.9], 0.05);
        let r = storeys[3].0;
        for s in [-1.0, 1.0] {
            column(
                b.of(TRIM),
                g.at(s * (r - 0.05), r + 0.12),
                0.16,
                20.0,
                23.65,
                8,
            );
        }
        disc(b.of(DARK), g.at(0.0, r + 0.05), g.u, 22.2, 1.12);
        disc(b.of(TRIM), g.at(0.0, r + 0.09), g.u, 22.2, 1.0);
        for (long, turn, thin) in [(0.55, 0.9f64, 0.05), (0.85, -1.05, 0.035)] {
            let (p, q) = (g.at(0.0, r + 0.12), g.at(long * turn.sin(), r + 0.12));
            let tip = [q[0], q[1], 22.2 + long * turn.cos()];
            beam(b.of(DARK), [p[0], p[1], 22.2], tip, thin);
        }
        // a curved gable over each clock
        let on = |s: f64, z: f64| p3(g.at(s, r + 0.3), z);
        for i in 0..8 {
            let s = |i: usize| 1.5 * (i as f64 / 4.0 - 1.0);
            let z = |i: usize| 24.6 + 1.0 * (1.0 - (s(i) / 1.5).powi(2)).sqrt();
            let m = b.of(RELIEF);
            let (a, c) = (s(i), s(i + 1));
            m.quad(on(a, 24.6), on(c, 24.6), on(c, z(i + 1)), on(a, z(i)));
            let back = |s: f64, z: f64| p3(g.at(s, 0.6), z);
            m.quad(
                on(a, z(i)),
                on(c, z(i + 1)),
                back(c, z(i + 1)),
                back(a, z(i)),
            );
            m.quad(
                back(c, 24.6),
                back(a, 24.6),
                back(a, z(i)),
                back(c, z(i + 1)),
            );
        }
    }
    // the crown: a small dome to 27 m
    f.slope(b.of(LEAD), [1.6, 1.6, 24.6], [0.9, 0.9, 25.5]);
    let top = [
        (0.9, 25.4),
        (0.95, 25.7),
        (0.75, 26.2),
        (0.35, 26.6),
        (0.1, 26.7),
        (0.0, 27.0),
    ];
    lathe(b.of(LEAD), f.c, &top, 12, 0.0);
    b
}

fn treasury_gate(f: &Frame) -> Built {
    let mut b = Built::default();
    let (deep, open, spring) = (f.short - 0.9, 2.3, 5.2);
    // the middle of three stands higher
    let (half, low, high) = (f.long.min(9.6), 10.4, 13.2);
    f.passage(b.of(STONE), half, deep, low, open, spring);
    f.block(b.of(STONE), 4.3, deep - 0.3, low, high);
    f.block(b.of(TRIM), half + 0.3, deep + 0.9, low - 0.9, low - 0.4);
    f.block(b.of(TRIM), half + 0.5, deep + 1.1, low - 0.4, low);
    f.block(b.of(TRIM), 4.7, deep + 0.1, high - 0.4, high);
    f.slope(b.of(LEAD), [4.5, deep, high], [2.2, 0.1, high + 1.1]);
    for g in [*f, f.turned().turned()] {
        let columns = [3.15, 4.0, half - 1.45, half - 0.6];
        for s in columns.iter().flat_map(|s| [-s, *s]) {
            slab(b.of(TRIM), g.at(s, deep + 0.45), g.u, 0.8, 0.9, 0.0, 2.0);
            column(b.of(TRIM), g.at(s, deep + 0.45), 0.3, 2.0, low - 0.9, 10);
        }
        // the blind niches, and a panel over each
        for s in [-1.0, 1.0] {
            let c = g.at(s * (4.0 + half - 1.45) / 2.0, deep);
            pane(b.of(TRIM), c, g.u, 2.3, (1.2, 6.6), true, 0.05);
            pane(b.of(RELIEF), c, g.u, 1.7, (1.5, 6.3), true, 0.1);
            slab(b.of(TRIM), c, g.u, 2.3, 0.3, 7.4, 8.9);
            slab(b.of(RELIEF), c, g.u, 1.9, 0.4, 7.6, 8.7);
        }
        g.arch_band(b.of(TRIM), open + 0.15, spring, deep);
        slab(
            b.of(TRIM),
            g.at(0.0, deep),
            g.u,
            0.7,
            0.7,
            spring + open - 0.1,
            8.6,
        );
        g.monogram(&mut b, 0.0, deep - 0.22, 11.7, 0.85);
        iron_wings(b.of(IRON), &g, open, spring);
        // a turret at each end of the top
        for s in [-1.0, 1.0] {
            let c = g.at(s * (half - 1.0), deep - 0.8);
            slab(b.of(TRIM), c, g.u, 1.3, 1.3, low, low + 1.3);
            urn(b.of(TRIM), c, low + 1.3, 0.45);
        }
    }
    urn(b.of(GOLD), f.c, high + 1.0, 0.6);
    b
}

fn sultans_gate(f: &Frame) -> Built {
    let mut b = Built::default();
    let (half, open, spring, mid) = (f.long.min(10.0), 2.2, 6.0, 3.9);
    let deep = f.short.min(1.7);
    let (wall, high) = (8.2, 12.4);
    f.passage(b.of(STONE), mid, deep, high, open, spring);
    f.block(b.of(TRIM), mid + 0.4, deep + 0.7, high - 1.6, high - 1.2);
    f.block(b.of(TRIM), mid + 0.6, deep + 0.9, high - 0.4, high);
    // the onion dome and its crown
    f.slope(b.of(LEAD), [mid, deep, high], [1.5, 1.4, high + 0.9]);
    let onion = [
        (1.35, high + 0.8),
        (1.75, high + 1.5),
        (1.7, high + 2.1),
        (1.1, high + 2.9),
        (0.4, high + 3.5),
        (0.15, high + 3.9),
    ];
    lathe(b.of(LEAD), f.c, &onion, 16, 0.0);
    let crown = [
        (0.15, high + 3.8),
        (0.5, high + 4.0),
        (0.6, high + 4.4),
        (0.3, high + 4.8),
        (0.1, high + 5.0),
        (0.0, high + 5.4),
    ];
    lathe(b.of(GOLD), f.c, &crown, 8, 0.2);
    // the wings: walls that curve forward from the arch to a tower at each end, on both sides
    let (from, to) = (mid - 0.1, half - 1.2);
    let bow = deep + 1.0;
    let line = |x: f64| (from + (to - from) * x, 0.7 + (bow - 0.7) * x * x);
    const N: usize = 6;
    for g in [*f, f.turned().turned()] {
        for side in [-1.0, 1.0] {
            let p = |k: usize| {
                let (s, t) = line(k as f64 / N as f64);
                g.at(side * s, t)
            };
            for k in 0..N {
                let (a, c) = if side > 0.0 {
                    (p(k), p(k + 1))
                } else {
                    (p(k + 1), p(k))
                };
                let (u, l) = unit(a, c);
                b.of(STONE)
                    .quad(p3(a, 0.0), p3(c, 0.0), p3(c, wall), p3(a, wall));
                let m = lerp(a, c, 0.5);
                for (z0, z1, w) in [
                    (0.0, 1.0, 0.3),
                    (wall - 0.9, wall - 0.6, 0.3),
                    (wall - 0.2, wall + 0.1, 0.7),
                ] {
                    slab(b.of(TRIM), m, u, l + 0.12, w, z0, z1);
                }
                // the top, back to the middle
                let back = |q: P2| {
                    let s = (q[0] - g.c[0]) * g.u[0] + (q[1] - g.c[1]) * g.u[1];
                    g.at(s, 0.0)
                };
                b.of(LEAD).quad(
                    p3(a, wall),
                    p3(c, wall),
                    p3(back(c), wall + 0.3),
                    p3(back(a), wall + 0.3),
                );
                if k == 1 || k == 4 {
                    let q = [m[0] + u[1] * 0.35, m[1] - u[0] * 0.35];
                    slab(b.of(TRIM), q, u, 0.7, 0.7, 0.0, 1.6);
                    column(b.of(TRIM), q, 0.26, 1.6, wall - 0.9, 10);
                }
                if k == 2 {
                    disc(
                        b.of(RELIEF),
                        lerp([m[0] + u[1] * 0.06, m[1] - u[0] * 0.06], c, 0.4),
                        u,
                        5.0,
                        0.75,
                    );
                }
            }
            // the tower: a window between pilasters, a broken gable
            let c = g.at(side * (half - 1.2), bow);
            let t = Frame {
                c,
                long: 1.2,
                short: 1.2,
                ..g
            };
            t.block(b.of(STONE), 1.2, 1.2, 0.0, 9.4);
            t.block(b.of(TRIM), 1.35, 1.35, 4.2, 4.6);
            t.block(b.of(TRIM), 1.5, 1.5, 9.1, 9.5);
            t.slope(b.of(LEAD), [1.4, 1.4, 9.5], [0.35, 0.35, 10.6]);
            urn(b.of(TRIM), c, 10.5, 0.3);
            for h in t.sides() {
                for s in [-1.0, 1.0] {
                    slab(b.of(TRIM), h.at(s, 1.2), h.u, 0.3, 0.2, 4.6, 9.1);
                }
                pane(
                    b.of(TRIM),
                    h.at(0.0, 1.2),
                    h.u,
                    1.25,
                    (5.2, 8.5),
                    true,
                    0.05,
                );
                pane(b.of(GLASS), h.at(0.0, 1.2), h.u, 0.8, (5.5, 8.2), true, 0.1);
            }
            // the columns by the arch
            let c = g.at(side * 3.15, deep + 0.4);
            slab(b.of(TRIM), c, g.u, 0.95, 0.95, 0.0, 2.0);
            column(b.of(TRIM), c, 0.36, 2.0, high - 1.6, 12);
        }
        g.arch_band(b.of(TRIM), open + 0.15, spring, deep);
        slab(
            b.of(TRIM),
            g.at(0.0, deep),
            g.u,
            0.7,
            0.6,
            spring + open - 0.1,
            9.4,
        );
        g.monogram(&mut b, 0.0, deep + 0.05, 10.1, 0.6);
        iron_wings(b.of(IRON), &g, open, spring);
    }
    b
}

/// Any arch of triumph on an outline of four sides: one way through, or three in a broad one,
/// columns between them on both fronts, a cornice and an attic. The sizes of the ways and the
/// order of the front are from the look of the Roman ones. `equal`: three ways of one size
/// (Hadrian's gate in Antalya).
pub fn triumphal(outer: &[P2], height: Option<f64>, equal: bool) -> Option<Built> {
    let f = Frame::over(outer)?;
    let (w, d) = (2.0 * f.long, 2.0 * f.short);
    if !(5.0..60.0).contains(&w) || !(1.5..30.0).contains(&d) {
        return None;
    }
    let h = height
        .filter(|h| (4.0..70.0).contains(h))
        .unwrap_or(w * 0.85);
    let mut b = Built::default();
    // (the columns stand on the outline, the wall behind them)
    let out = (0.03 * w).min(0.2 * d);
    let (deep, half) = (f.short - out, f.long - 0.5 * out);
    let attic = h * 0.72;
    let three = equal || w > 16.0 && w > 1.05 * h;
    let open = match (equal, three) {
        (true, _) => 0.105 * w,
        (_, true) => 0.125 * w,
        _ => 0.2 * w,
    };
    let spring = (0.55 * h - open).max(0.2 * h);
    let small = if equal {
        (0.31 * w, open, spring)
    } else {
        (0.31 * w, 0.065 * w, (0.33 * h - 0.065 * w).max(0.12 * h))
    };
    if three {
        // the middle and the two sides, each a wall with its own way
        let edge = open + (small.0 - small.1 - open) / 2.0;
        f.passage(b.of(STONE), edge, deep, attic, open, spring);
        for s in [-1.0, 1.0] {
            let g = Frame {
                c: f.at(s * (edge + half) / 2.0, 0.0),
                ..f
            };
            g.passage(
                b.of(STONE),
                (half - edge) / 2.0,
                deep,
                attic,
                small.1,
                small.2,
            );
        }
    } else {
        f.passage(b.of(STONE), half, deep, attic, open, spring);
    }
    f.block(b.of(STONE), half, deep, attic, h - 0.02 * h);
    f.block(b.of(TRIM), f.long, f.short, attic - 0.05 * h, attic);
    f.block(b.of(TRIM), half + 0.5 * out, deep + 0.5 * out, h * 0.97, h);
    let r = 0.45 * out;
    let columns: &[f64] = if three {
        &[0.185, 0.445]
    } else {
        &[0.27, 0.445]
    };
    for g in [f, f.turned().turned()] {
        for s in columns.iter().flat_map(|s| [-s * w, s * w]) {
            slab(
                b.of(TRIM),
                g.at(s, deep + out / 2.0),
                g.u,
                2.6 * r,
                out,
                0.0,
                0.16 * h,
            );
            column(
                b.of(TRIM),
                g.at(s, deep + out / 2.0),
                r,
                0.16 * h,
                attic - 0.05 * h,
                10,
            );
        }
        g.arch_band(b.of(TRIM), open + 0.1, spring, deep);
        slab(
            b.of(RELIEF),
            g.at(0.0, deep),
            g.u,
            0.5 * w,
            0.2,
            attic + 0.05 * h,
            h * 0.92,
        );
    }
    Some(b)
}

/// The gate of a town in its wall: a plain house of stone with a way through and battlements.
pub fn town_gate(outer: &[P2], height: Option<f64>) -> Option<Built> {
    const WALL: Skin = ("landmark_rubble", [0.66, 0.60, 0.51], 0.95);
    let f = Frame::over(outer)?;
    let (w, d) = (2.0 * f.long, 2.0 * f.short);
    if !(4.0..45.0).contains(&w) || !(1.5..30.0).contains(&d) {
        return None;
    }
    let h = height.filter(|h| (4.0..45.0).contains(h)).unwrap_or(9.0);
    let mut b = Built::default();
    let open = (0.2 * w).clamp(1.2, 2.4);
    let spring = (0.5 * h).min(4.2) - 0.4 * open;
    f.passage(b.of(WALL), f.long, f.short, h, open, spring);
    for g in [f, f.turned().turned()] {
        g.arch_band(b.of(WALL), open + 0.1, spring, f.short);
    }
    let ring = [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)]
        .map(|(s, t)| f.at(s * f.long, t * f.short));
    crate::forts::merlons(b.of(WALL), &ring, &|_| h);
    Some(b)
}

/// The two iron wings of a gate, standing open against the walls of the passage.
fn iron_wings(m: &mut Mesh, g: &Frame, open: f64, top: f64) {
    for side in [-1.0, 1.0] {
        let bar = |t: f64, z0: f64, z1: f64| {
            let p = g.at(side * (open - 0.15), t);
            ([p[0], p[1], z0], [p[0], p[1], z1])
        };
        for k in 0..=6 {
            let (a, c) = bar(k as f64 * open / 7.0, 0.1, top - 0.1);
            beam(m, a, c, 0.04);
        }
        for z in [0.3, 1.6, top - 0.4] {
            let (a, c) = (bar(0.0, z, z).0, bar(6.0 * open / 7.0, z, z).0);
            beam(m, a, c, 0.06);
        }
    }
}

pub fn urn(m: &mut Mesh, c: P2, z: f64, r: f64) {
    let line = [
        (0.6 * r, z),
        (0.3 * r, z + 0.5 * r),
        (r, z + 1.4 * r),
        (0.7 * r, z + 2.0 * r),
        (0.8 * r, z + 2.1 * r),
        (0.0, z + 2.9 * r),
    ];
    lathe(m, c, &line, 10, 0.0);
}

fn sea_kiosk(f: &Frame) -> Built {
    let mut b = Built::default();
    let (s, t) = (f.long - 0.6, f.short - 0.6);
    let (floor, eaves) = (0.8, 5.4);
    f.block(b.of(TRIM), f.long, f.short, 0.0, floor);
    let ring = [(-s, t), (s, t), (s, -t), (-s, -t)].map(|(s, t)| f.at(s, t));
    walls(b.of(STONE), &ring, floor, eaves);
    for g in f.sides() {
        let (half, deep) = (g.long - 0.6, g.short - 0.6);
        let bays = (2.0 * half / 2.6).round().max(1.0) as usize;
        let step = 2.0 * half / bays as f64;
        for k in 0..=bays {
            let s = (k as f64 * step - half).max(0.2 - half).min(half - 0.2);
            slab(b.of(TRIM), g.at(s, deep), g.u, 0.4, 0.3, floor, eaves);
        }
        for k in 0..bays {
            let c = g.at((k as f64 + 0.5) * step - half, deep);
            pane(
                b.of(TRIM),
                c,
                g.u,
                step - 0.7,
                (floor + 0.5, eaves - 0.5),
                true,
                0.05,
            );
            pane(
                b.of(GLASS),
                c,
                g.u,
                step - 1.1,
                (floor + 0.7, eaves - 0.7),
                true,
                0.1,
            );
        }
        slab(
            b.of(TRIM),
            g.at(0.0, deep),
            g.u,
            2.0 * half + 0.5,
            0.5,
            eaves - 0.3,
            eaves,
        );
    }
    // a roof like a tent: wide eaves, then hollow up to a point
    let line = [
        (1.0, eaves - 0.15),
        (0.72, eaves + 0.75),
        (0.46, eaves + 2.0),
        (0.24, eaves + 3.7),
        (0.09, eaves + 5.6),
        (0.0, eaves + 6.6),
    ];
    let (es, et) = (f.long + 0.3, f.short + 0.3);
    for w in line.windows(2) {
        let [a, c] = [w[0], w[1]].map(|(k, z)| [k * es, k * et, z]);
        f.slope(b.of(LEAD), a, c);
    }
    // the underside of the eaves
    f.slope(b.of(TRIM), [s, t, eaves - 0.16], [es, et, eaves - 0.16]);
    let tip = [
        (0.12, eaves + 6.2),
        (0.12, eaves + 6.9),
        (0.3, eaves + 7.2),
        (0.08, eaves + 7.6),
        (0.0, eaves + 8.3),
    ];
    lathe(b.of(GOLD), f.c, &tip, 8, 0.0);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn oblong(long: f64, short: f64, turn: f64) -> Vec<P2> {
        let (c, s) = (turn.cos(), turn.sin());
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(x, y)| (x * long / 2.0, y * short / 2.0))
            .map(|(x, y)| [50.0 + x * c - y * s, 20.0 + x * s + y * c])
            .to_vec()
    }

    fn made(what: Work, ring: &[P2]) -> Option<Built> {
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

    #[test]
    fn the_clock_tower_is_27_metres_and_stays_on_its_base() {
        let ring = oblong(11.4, 10.9, 0.55);
        let b = made(Work::ClockTower, &ring).unwrap();
        assert!((high(&b) - 27.0).abs() < 1e-3, "{}", high(&b));
        for p in b.0.iter().flat_map(|(_, m)| &m.positions) {
            let q = [p[0], p[1]].map(f64::from);
            assert!(roof::contains(&ring, q) || roof::dist_to_ring(&ring, q) < 0.05);
        }
        // a block of flats of that name is none
        assert!(made(Work::ClockTower, &oblong(30.0, 12.0, 0.0)).is_none());
    }

    #[test]
    fn one_can_walk_through_the_gates() {
        for (what, ring) in [
            (Work::TreasuryGate, oblong(19.1, 8.6, 1.9)),
            (Work::SultansGate, oblong(19.1, 3.8, 0.3)),
        ] {
            let f = Frame::over(&ring).unwrap();
            let b = made(what, &ring).unwrap();
            let v = f.out();
            for m in b.0.iter().map(|(_, m)| m) {
                for t in m.indices.chunks(3) {
                    let p = t.iter().map(|&i| m.positions[i as usize]);
                    // each corner as steps from the middle of the passage
                    let near = p.clone().all(|p| {
                        let d = [f64::from(p[0]) - f.c[0], f64::from(p[1]) - f.c[1]];
                        (d[0] * f.u[0] + d[1] * f.u[1]).abs() < 1.9
                            && (d[0] * v[0] + d[1] * v[1]).abs() < 12.0
                    });
                    assert!(!near || p.map(|p| p[2]).fold(f32::MAX, f32::min) > 5.0);
                }
            }
        }
    }

    #[test]
    fn an_arch_of_triumph_has_one_way_or_three() {
        // Constantine's, 25.7 x 7.4 m and 21 m high, and Titus's, 13.5 x 4.75 m and 15.4 m
        for (w, d, h, open, shut) in [
            (25.7, 7.4, 21.0, vec![0.0, 0.31, -0.31], vec![0.19, 0.44]),
            (13.5, 4.75, 15.4, vec![0.0, 0.15], vec![0.3, -0.4]),
        ] {
            let b = triumphal(&oblong(w, d, 0.0), Some(h), false).unwrap();
            assert!((high(&b) - h as f32).abs() < 1e-3);
            // a wall stands at that place along the front, a man's height up
            let wall = |s: f64| {
                let (x, z) = ((50.0 + s * w) as f32, 1.7f32);
                b.0.iter().any(|(_, m)| {
                    m.indices.chunks(3).any(|t| {
                        let p = [0, 1, 2].map(|k| m.positions[t[k] as usize]);
                        // only faces that look along the way
                        if (p[0][1] - p[1][1]).abs() + (p[0][1] - p[2][1]).abs() > 1e-3 {
                            return false;
                        }
                        let side = |a: [f32; 3], b: [f32; 3]| {
                            (b[0] - a[0]) * (z - a[2]) - (b[2] - a[2]) * (x - a[0])
                        };
                        let q = [side(p[0], p[1]), side(p[1], p[2]), side(p[2], p[0])];
                        q.iter().all(|v| *v >= 0.0) || q.iter().all(|v| *v <= 0.0)
                    })
                })
            };
            assert!(open.iter().all(|s| !wall(*s)), "{w}");
            assert!(shut.iter().all(|s| wall(*s)), "{w}");
        }
    }

    #[test]
    fn walls_and_roofs_look_outwards() {
        let ring = oblong(12.6, 9.6, 0.7);
        let b = made(Work::SeaKiosk, &ring).unwrap();
        for (skin, m) in &b.0 {
            if skin.0 != "landmark_palace_lead" && skin.0 != "landmark_palace_glass" {
                continue;
            }
            for (p, n) in m.positions.iter().zip(&m.normals) {
                let out = (p[0] - 50.0) * n[0] + (p[1] - 20.0) * n[1];
                assert!(out >= -1e-3 && n[2] >= -1e-3, "{skin:?} {p:?} {n:?}");
            }
        }
    }

    #[test]
    fn they_are_known_by_name() {
        let n = named;
        assert_eq!(
            n("Dolmabahçe Sarayı Hazine Kapısı"),
            Some(Work::TreasuryGate)
        );
        assert_eq!(
            n("Dolmabahçe Sarayı Saltanat Kapı"),
            Some(Work::SultansGate)
        );
        assert_eq!(
            n("Beylerbeyi Sarayı Haremlik Sahil Köşkü"),
            Some(Work::SeaKiosk)
        );
        assert_eq!(n("Dolmabahçe Sarayı İç Hazine Dairesi"), None);
    }
}
