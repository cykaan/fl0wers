// SPDX-License-Identifier: MIT OR Apache-2.0
//! Famous buildings whose form no tag of the map can tell: a sail, a gilded shrine, a palace
//! with a mosque in it.
//!
//! The map says which building stands there (`wikidata`) and gives its outline; the form is
//! from published descriptions, named beside each. Not from the map, then, and not a guess
//! about an unknown building either: counted apart, and `--no-known-landmarks` draws the
//! outline as any other.

use crate::mesh::{self, Mesh};
use crate::osm::Tags;
use crate::roof::{self, P2};

pub const COUNT: &str =
    "famous buildings in their own shape, not from the map (--no-known-landmarks)";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Landmark {
    BurjAlArab,
    GoldenTemple,
    IshakPasha,
}

pub fn of(t: &Tags) -> Option<Landmark> {
    match t.get("wikidata")?.as_str() {
        "Q62939" => Some(Landmark::BurjAlArab),
        "Q180422" => Some(Landmark::GoldenTemple),
        "Q1501534" => Some(Landmark::IshakPasha),
        _ => None,
    }
}

/// What the builder may ask of the map round the building.
pub struct Site<'a> {
    pub outer: &'a [P2],
    pub holes: &'a [Vec<P2>],
    /// Other outlines within it (a restaurant, a mosque) with their tags.
    pub inside: &'a [(&'a Tags, Vec<P2>)],
    pub xy: &'a dyn Fn(f64, f64) -> P2,
}

/// A part: material name, colour, roughness.
type Skin = (&'static str, [f32; 3], f32);

#[derive(Default)]
pub struct Built(pub Vec<(Skin, Mesh)>);

impl Built {
    fn of(&mut self, skin: Skin) -> &mut Mesh {
        let i = self
            .0
            .iter()
            .position(|(s, _)| s.0 == skin.0)
            .unwrap_or_else(|| {
                self.0.push((skin, Mesh::default()));
                self.0.len() - 1
            });
        &mut self.0[i].1
    }
}

/// None: the outline is not what the builder knows, so it is drawn as any building.
pub fn build(what: Landmark, site: &Site) -> Option<Built> {
    match what {
        Landmark::BurjAlArab => burj(site),
        Landmark::GoldenTemple => golden_temple(site),
        Landmark::IshakPasha => ishak_pasha(site),
    }
}

fn p3(p: P2, z: f64) -> [f32; 3] {
    [p[0] as f32, p[1] as f32, z as f32]
}

fn lerp(a: P2, b: P2, t: f64) -> P2 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn unit(a: P2, b: P2) -> (P2, f64) {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    (
        [(b[0] - a[0]) / l.max(1e-9), (b[1] - a[1]) / l.max(1e-9)],
        l,
    )
}

/// The walls round `ring` (counterclockwise) from `z0` to `z1`.
fn walls(m: &mut Mesh, ring: &[P2], z0: f64, z1: f64) {
    for k in 0..ring.len() {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        m.quad(p3(a, z0), p3(b, z0), p3(b, z1), p3(a, z1));
    }
}

/// A solid turned round an upright axis: `profile` is (radius, height), from below up.
/// `ribs` > 0 flutes it.
fn lathe(m: &mut Mesh, c: P2, profile: &[(f64, f64)], seg: usize, ribs: f64) {
    let at = |r: f64, k: usize| {
        let a = (k % seg) as f64 / seg as f64 * std::f64::consts::TAU;
        let r = r * if k.is_multiple_of(2) { 1.0 } else { 1.0 - ribs };
        [c[0] + r * a.cos(), c[1] + r * a.sin()]
    };
    for w in profile.windows(2) {
        let ((r0, z0), (r1, z1)) = (w[0], w[1]);
        for k in 0..seg {
            let (a, b) = (p3(at(r0, k), z0), p3(at(r0, k + 1), z0));
            let (d, e) = (p3(at(r1, k), z1), p3(at(r1, k + 1), z1));
            match (r0 < 1e-6, r1 < 1e-6) {
                (true, true) => {}
                (true, _) => m.tri(a, e, d),
                (_, true) => m.tri(a, b, d),
                _ => m.quad(a, b, e, d),
            }
        }
    }
}

/// A pointed dome of radius `r` standing on `z`, with its finial.
fn dome(m: &mut Mesh, c: P2, r: f64, z: f64, tall: f64, seg: usize, ribs: f64) {
    let mut profile = vec![(r * 0.94, z), (r, z + 0.16 * tall * r)];
    for k in 1..7 {
        let t = k as f64 / 7.0;
        let a = t * std::f64::consts::FRAC_PI_2;
        profile.push((
            r * a.cos().powf(0.9),
            z + tall * r * (0.16 + 0.84 * a.sin()),
        ));
    }
    let top = z + tall * r;
    profile.push((r * 0.05, top + 0.05 * r));
    profile.push((r * 0.09, top + 0.16 * r));
    profile.push((0.0, top + 0.42 * r));
    lathe(m, c, &profile, seg, ribs);
}

/// A square beam from `a` to `b`, `half` its half width.
fn beam(m: &mut Mesh, a: [f64; 3], b: [f64; 3], half: f64) {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if l < 1e-6 {
        return;
    }
    let d = d.map(|v| v / l);
    // two directions across it, one of them level
    let flat = d[0].hypot(d[1]);
    let s = if flat > 1e-6 {
        [-d[1] / flat, d[0] / flat, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let t = [
        d[1] * s[2] - d[2] * s[1],
        d[2] * s[0] - d[0] * s[2],
        d[0] * s[1] - d[1] * s[0],
    ];
    let at = |p: [f64; 3], u: f64, v: f64| -> [f32; 3] {
        std::array::from_fn(|k| (p[k] + half * (u * s[k] + v * t[k])) as f32)
    };
    let c = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    for k in 0..4 {
        let (p, q) = (c[k], c[(k + 1) % 4]);
        m.quad(
            at(a, p.0, p.1),
            at(a, q.0, q.1),
            at(b, q.0, q.1),
            at(b, p.0, p.1),
        );
    }
    let cap = |e: [f64; 3]| c.map(|(u, v)| at(e, u, v));
    let ([a0, a1, a2, a3], [b0, b1, b2, b3]) = (cap(a), cap(b));
    m.quad(a3, a2, a1, a0);
    m.quad(b0, b1, b2, b3);
}

/// Panels on the wall from `a` to `b` (outside on its right), one about every `every` metres.
fn panels(m: &mut Mesh, a: P2, b: P2, every: f64, wide: f64, (z0, z1): (f64, f64)) {
    let (u, l) = unit(a, b);
    let n = (l / every).floor() as usize;
    for k in 0..n {
        let s = (k as f64 + 0.5) * l / n as f64;
        let c = [a[0] + u[0] * s, a[1] + u[1] * s];
        slab(m, c, u, wide, 0.12, z0, z1);
    }
}

/// A box `wide` along `u`, `deep` across it to both sides of `c`, from `z0` to `z1`.
fn slab(m: &mut Mesh, c: P2, u: P2, wide: f64, deep: f64, z0: f64, z1: f64) {
    roof::block(c, z0, wide, deep, z1 - z0, u[1].atan2(u[0]), m);
}

fn cap(m: &mut Mesh, ring: &[P2], z: f64) {
    roof::flat_top(ring, &[], z, m);
}

/// The Burj Al Arab: a mast at the point of a V of two wings, and on the third side, towards
/// the shore, a sail of white fabric. 321 m to the tip of the mast, the walls up to 210 m
/// (Modern Steel Construction, August 2000); floors 7 m high; the restaurant at 200 m reaches
/// 27 m out to each side of the mast; the helipad is at 210 m.
fn burj(site: &Site) -> Option<Built> {
    const FABRIC: Skin = ("landmark_fabric", [0.93, 0.94, 0.95], 0.6);
    const STEEL: Skin = ("landmark_steel", [0.88, 0.89, 0.90], 0.4);
    const GLASS: Skin = ("landmark_glass", [0.24, 0.40, 0.55], 0.15);
    const PAD: Skin = ("landmark_helipad", [0.35, 0.52, 0.42], 0.8);
    /// Where the bows of the sail would meet the mast; the top of the walls.
    const BOW: f64 = 290.0;
    const TOP: f64 = 206.0;
    let ring = site.outer;
    let n = ring.len();
    // the mast stands at the corner farthest from the rest
    let c = roof::centroid(ring);
    let far = |p: &P2| (p[0] - c[0]).hypot(p[1] - c[1]);
    let tip = (0..n).max_by(|&a, &b| far(&ring[a]).total_cmp(&far(&ring[b])))?;
    let mast = ring[tip];
    // from the mast round the building: a wing, the sail, the other wing
    let rest: Vec<P2> = (1..n).map(|k| ring[(tip + k) % n]).collect();
    let (one, two) = (*rest.first()?, *rest.last()?);
    let wing = unit(mast, one).1;
    if rest.len() < 4 || !(60.0..160.0).contains(&wing) {
        return None;
    }
    // how far the sail stands out from the mast at a height, 1 at the ground
    let out = |z: f64| (1.0 - (z / BOW).min(1.0).powf(1.8)).max(0.0).powf(0.6);
    let at = |p: P2, z: f64| lerp(mast, p, out(z));
    let mut b = Built::default();
    // two storeys of 7 m a band: glass, and the white edge of a floor
    let mut z = 0.0;
    while z < TOP - 0.1 {
        let floor = (z + 4.6).min(TOP);
        let next = (z + 7.0).min(TOP);
        for (z0, z1, skin) in [(z, floor, GLASS), (floor, next, STEEL)] {
            if z1 - z0 < 0.05 {
                continue;
            }
            for (p, q) in [(mast, one), (two, mast)] {
                b.of(skin).quad(
                    p3(at(p, z0), z0),
                    p3(at(q, z0), z0),
                    p3(at(q, z1), z1),
                    p3(at(p, z1), z1),
                );
            }
        }
        for w in rest.windows(2) {
            b.of(FABRIC).quad(
                p3(at(w[0], z), z),
                p3(at(w[1], z), z),
                p3(at(w[1], next), next),
                p3(at(w[0], next), next),
            );
        }
        z = next;
    }
    let roof: Vec<P2> = ring.iter().map(|p| at(*p, TOP)).collect();
    cap(b.of(STEEL), &roof, TOP);
    // the steel outside: the bows from the ground to the mast, three trusses on each side,
    // and beams across the sail
    let mid = rest[rest.len() / 2];
    let (ahead, _) = unit(mast, mid);
    for (corner, sign) in [(one, -1.0), (two, 1.0)] {
        let (u, _) = unit(mast, corner);
        // (out from the wing's wall)
        let side = [-u[1] * sign * 2.5, u[0] * sign * 2.5];
        let bow = |z: f64| {
            let p = at(corner, z);
            [p[0] + side[0], p[1] + side[1], z]
        };
        let pole = |z: f64| [mast[0] + side[0], mast[1] + side[1], z];
        let steps = 29;
        for k in 0..steps {
            let (z0, z1) = (
                BOW * k as f64 / steps as f64,
                BOW * (k + 1) as f64 / steps as f64,
            );
            beam(b.of(STEEL), bow(z0), bow(z1), 1.6);
        }
        for (low, high) in [(8.0, 78.0), (72.0, 142.0), (136.0, 206.0)] {
            beam(b.of(STEEL), bow(low), pole(high), 1.2);
        }
    }
    for z in [36.0, 72.0, 108.0, 142.0, 176.0] {
        for w in rest.windows(2) {
            let (p, q) = (at(w[0], z), at(w[1], z));
            beam(b.of(STEEL), [p[0], p[1], z], [q[0], q[1], z], 0.6);
        }
    }
    // the mast
    let profile = [
        (4.6, 0.0),
        (4.6, 226.0),
        (2.4, 232.0),
        (2.0, 292.0),
        (0.7, 296.0),
        (0.4, 321.0),
        (0.0, 321.5),
    ];
    lathe(b.of(STEEL), mast, &profile, 16, 0.0);
    // the restaurant: where the map has it, else over the mast's end of the wings
    let bar = site
        .inside
        .iter()
        .map(|(_, r)| r)
        .find(|r| (800.0..1800.0).contains(&mesh::signed_area(r).abs()))
        .map_or_else(
            || [mast[0] + ahead[0] * 40.0, mast[1] + ahead[1] * 40.0],
            |r| roof::centroid(r),
        );
    let across = [-ahead[1], ahead[0]];
    for (skin, wide, deep, z0, z1) in [
        (STEEL, 56.0, 15.0, 196.5, 198.0),
        (GLASS, 60.0, 18.0, 198.0, 202.5),
        (STEEL, 62.0, 19.0, 202.5, 204.0),
    ] {
        slab(b.of(skin), bar, across, wide, deep, z0, z1);
    }
    // the helipad, on arms from the roof
    let edge = unit(mast, mid).1 * out(210.0);
    let pad = [
        mast[0] + ahead[0] * (edge + 8.0),
        mast[1] + ahead[1] * (edge + 8.0),
    ];
    for s in [-6.0, 0.0, 6.0] {
        let from = [
            mast[0] + ahead[0] * (edge - 12.0) + across[0] * s,
            mast[1] + ahead[1] * (edge - 12.0) + across[1] * s,
            TOP - 6.0,
        ];
        let to = [pad[0] + across[0] * s, pad[1] + across[1] * s, 208.6];
        beam(b.of(STEEL), from, to, 0.7);
    }
    let rim = [
        (0.0, 208.8),
        (11.0, 208.8),
        (12.0, 209.4),
        (12.0, 210.0),
        (0.0, 210.0),
    ];
    lathe(b.of(PAD), pad, &rim, 24, 0.0);
    Some(b)
}

/// The Harmandir Sahib: marble below, the storey over it and the dome in gilded copper since
/// 1830. The first roof at 26 ft 9 in, a parapet of 4 ft with a kiosk at each corner, a small
/// square room in the middle, and on it a low fluted dome on a lotus (bharatonline.com;
/// designingbuildings.co.uk). The kiosks' and the room's sizes are from the look of it.
fn golden_temple(site: &Site) -> Option<Built> {
    const MARBLE: Skin = ("landmark_marble", [0.93, 0.91, 0.86], 0.5);
    const GOLD: Skin = ("landmark_gold", [0.88, 0.66, 0.17], 0.25);
    const DARK: Skin = ("landmark_opening", [0.32, 0.22, 0.10], 0.6);
    const MID: f64 = 4.2;
    const ROOF: f64 = 8.15;
    let ring = site.outer;
    let n = ring.len();
    if !(120.0..500.0).contains(&mesh::signed_area(ring).abs()) {
        return None;
    }
    let mut b = Built::default();
    walls(b.of(MARBLE), ring, 0.0, MID);
    walls(b.of(GOLD), ring, MID, ROOF);
    cap(b.of(MARBLE), ring, ROOF);
    // a cornice between the storeys and one under the parapet
    for (z, h, t) in [(MID - 0.1, 0.35, 0.7), (ROOF - 0.15, 0.3, 0.9)] {
        for k in 0..n {
            let (p, q) = (ring[k], ring[(k + 1) % n]);
            let (u, l) = unit(p, q);
            slab(b.of(GOLD), lerp(p, q, 0.5), u, l + 0.3, t, z, z + h);
        }
    }
    roof::parapet(ring, ROOF, 1.2, 0.3, b.of(GOLD));
    for k in 0..n {
        let (p, q) = (ring[k], ring[(k + 1) % n]);
        panels(b.of(DARK), p, q, 3.6, 1.7, (0.0, 2.9));
        panels(b.of(DARK), p, q, 2.6, 1.2, (MID + 0.9, MID + 2.9));
        // small domes in a row on the parapet
        let (u, l) = unit(p, q);
        let m = (l / 1.5).floor() as usize;
        for j in 0..m {
            let s = (j as f64 + 0.5) * l / m as f64;
            let c = [p[0] + u[0] * s - u[1] * 0.15, p[1] + u[1] * s + u[0] * 0.15];
            dome(b.of(GOLD), c, 0.38, ROOF + 1.2, 1.3, 8, 0.0);
        }
    }
    // squared to its longest wall
    let k = (0..n).max_by(|&i, &j| {
        let l = |k: usize| unit(ring[k], ring[(k + 1) % n]).1;
        l(i).total_cmp(&l(j))
    })?;
    let (u, _) = unit(ring[k], ring[(k + 1) % n]);
    let v = [-u[1], u[0]];
    let (c, room) = roof::deepest_point(ring, &[])?;
    let spot = |a: f64, d: f64| [c[0] + u[0] * a + v[0] * d, c[1] + u[1] * a + v[1] * d];
    let half = (room - 1.6).clamp(2.0, 5.2);
    for (sa, sd) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let p = spot(sa * half, sd * half);
        for (a, d) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let post = [
                p[0] + (u[0] * a + v[0] * d) * 0.75,
                p[1] + (u[1] * a + v[1] * d) * 0.75,
            ];
            slab(b.of(GOLD), post, u, 0.28, 0.28, ROOF, ROOF + 2.5);
        }
        slab(b.of(GOLD), p, u, 2.3, 2.3, ROOF + 2.5, ROOF + 2.75);
        dome(b.of(GOLD), p, 0.98, ROOF + 2.75, 1.15, 12, 0.06);
    }
    // the room on the roof and the great dome
    slab(b.of(GOLD), c, u, 6.0, 6.0, ROOF, ROOF + 3.0);
    slab(b.of(GOLD), c, u, 6.8, 6.8, ROOF + 3.0, ROOF + 3.3);
    let corner = |a: f64, d: f64| spot(a * 3.0, d * 3.0);
    let square = [
        corner(-1.0, -1.0),
        corner(1.0, -1.0),
        corner(1.0, 1.0),
        corner(-1.0, 1.0),
    ];
    for k in 0..4 {
        let (p, q) = (square[k], square[(k + 1) % 4]);
        panels(b.of(DARK), p, q, 2.0, 1.0, (ROOF + 0.5, ROOF + 2.4));
    }
    let lotus = [(2.7, ROOF + 3.3), (3.3, ROOF + 3.6), (2.9, ROOF + 4.0)];
    lathe(b.of(GOLD), c, &lotus, 24, 0.12);
    dome(b.of(GOLD), c, 3.0, ROOF + 3.9, 1.0, 24, 0.07);
    Some(b)
}

/// The İshak Paşa palace at Doğubayazıt: one storey of sandstone round two courts, a mosque of
/// 8.95 m square twice as high as the rest, its dome between four small domed towers, a
/// minaret of two colours of stone at its north-west corner (nomadicniko.com,
/// turkeytourorganizer.com); the great gate is 10.6 m wide, 11.8 m high and 4.8 m deep
/// (dergipark.org.tr, article 28718). No source found gives the heights of the walls and the
/// minaret: those are from the look of it.
fn ishak_pasha(site: &Site) -> Option<Built> {
    const STONE: Skin = ("landmark_sandstone", [0.79, 0.66, 0.47], 0.9);
    const DARKER: Skin = ("landmark_darkstone", [0.52, 0.38, 0.28], 0.9);
    const ROOFS: Skin = ("landmark_roof", [0.68, 0.60, 0.48], 0.95);
    const DARK: Skin = ("landmark_opening", [0.16, 0.13, 0.11], 0.7);
    const WALL: f64 = 7.5;
    let ring = site.outer;
    if site.holes.len() < 2 || mesh::signed_area(ring).abs() < 2500.0 {
        return None;
    }
    let mut b = Built::default();
    let n = ring.len();
    walls(b.of(STONE), ring, 0.0, WALL);
    roof::parapet(ring, WALL, 0.7, 0.5, b.of(STONE));
    for h in site.holes {
        // (from the court one looks at the other side of these walls)
        let mut court = h.clone();
        if mesh::signed_area(&court) > 0.0 {
            court.reverse();
        }
        walls(b.of(STONE), &court, 0.0, WALL);
        for k in 0..court.len() {
            let (p, q) = (court[k], court[(k + 1) % court.len()]);
            panels(b.of(DARK), p, q, 5.0, 1.1, (1.2, 3.0));
        }
    }
    roof::flat_top(ring, site.holes, WALL, b.of(ROOFS));
    // the rooms look out through a row of small windows high in the wall
    for k in 0..n {
        let (p, q) = (ring[k], ring[(k + 1) % n]);
        panels(b.of(DARK), p, q, 4.5, 0.9, (4.2, 5.8));
    }
    // a gate: a tall block before the wall with a deep pointed niche in it
    let gate = |b: &mut Built, p: P2, u: P2, wide: f64, high: f64, deep: f64| {
        let side = wide * 0.28;
        for s in [-1.0, 1.0] {
            let c = [
                p[0] + u[0] * s * (wide - side) / 2.0,
                p[1] + u[1] * s * (wide - side) / 2.0,
            ];
            slab(b.of(STONE), c, u, side, deep, 0.0, high);
        }
        let (inner, spring) = (wide - 2.0 * side, high * 0.55);
        slab(b.of(STONE), p, u, inner, deep, spring + inner * 0.55, high);
        // the pointed arch, in steps
        for k in 0..5 {
            let t = (k as f64 + 0.5) / 5.0;
            let gap = inner * (1.0 - t * t);
            let w = (inner - gap) / 2.0;
            let z = spring + inner * 0.55 * k as f64 / 5.0;
            for s in [-1.0, 1.0] {
                let c = [
                    p[0] + u[0] * s * (gap + w) / 2.0,
                    p[1] + u[1] * s * (gap + w) / 2.0,
                ];
                slab(b.of(STONE), c, u, w, deep, z, z + inner * 0.11);
            }
        }
        slab(b.of(DARK), p, u, inner, deep * 0.5, 0.0, spring);
        slab(
            b.of(DARKER),
            p,
            u,
            wide + 0.4,
            deep + 0.4,
            high,
            high + 0.35,
        );
    };
    // the great gate in the east wall, by the entrance the map has there
    let nearest = |rings: &[&[P2]], p: P2| -> (P2, P2) {
        let mut best = (f64::MAX, p, [1.0, 0.0]);
        for r in rings {
            for k in 0..r.len() {
                let (a, c) = (r[k], r[(k + 1) % r.len()]);
                let (u, l) = unit(a, c);
                let s = ((p[0] - a[0]) * u[0] + (p[1] - a[1]) * u[1]).clamp(0.0, l);
                let q = [a[0] + u[0] * s, a[1] + u[1] * s];
                let d = unit(p, q).1;
                if d < best.0 {
                    best = (d, q, u);
                }
            }
        }
        (best.1, best.2)
    };
    let (p, u) = nearest(&[ring], (site.xy)(39.520141, 44.129738));
    gate(&mut b, p, u, 10.6, 11.8, 4.8);
    // the second gate between the courts, the harem's at the far end of the second
    let courts: Vec<&[P2]> = site.holes.iter().map(|h| &h[..]).collect();
    let (p, u) = nearest(&courts, (site.xy)(39.520330, 44.129360));
    gate(&mut b, p, u, 7.0, 10.0, 3.0);
    let (p, u) = nearest(&courts, (site.xy)(39.520403, 44.128868));
    gate(&mut b, p, u, 6.0, 9.5, 2.4);
    // the mosque, where the map has it
    let mosque = site
        .inside
        .iter()
        .find(|(t, _)| t.get("religion").is_some_and(|r| r == "muslim"))
        .map(|(_, r)| r.clone())
        .filter(|r| r.len() == 4);
    let c = mosque
        .as_ref()
        .map_or_else(|| (site.xy)(39.520536, 44.129017), |r| roof::centroid(r));
    let u = mosque.as_ref().map_or(u, |r| unit(r[0], r[1]).0);
    let v = [-u[1], u[0]];
    let spot = |a: f64, d: f64| [c[0] + u[0] * a + v[0] * d, c[1] + u[1] * a + v[1] * d];
    const SIDE: f64 = 8.95;
    const HIGH: f64 = 2.0 * WALL;
    slab(b.of(STONE), c, u, SIDE, SIDE, 0.0, HIGH);
    slab(b.of(DARKER), c, u, SIDE + 0.5, SIDE + 0.5, HIGH - 0.3, HIGH);
    let h = SIDE / 2.0;
    let square = [spot(-h, -h), spot(h, -h), spot(h, h), spot(-h, h)];
    for k in 0..4 {
        let (p, q) = (square[k], square[(k + 1) % 4]);
        panels(b.of(DARK), p, q, 4.0, 1.0, (WALL + 2.2, WALL + 4.6));
    }
    let r = h * 0.86;
    lathe(b.of(STONE), c, &[(r, HIGH), (r, HIGH + 2.6)], 24, 0.0);
    lathe(
        b.of(DARKER),
        c,
        &[(r + 0.25, HIGH + 2.4), (r + 0.25, HIGH + 2.7)],
        24,
        0.0,
    );
    dome(b.of(ROOFS), c, r, HIGH + 2.7, 1.12, 24, 0.0);
    for p in [
        spot(1.0 - h, 1.0 - h),
        spot(h - 1.0, 1.0 - h),
        spot(h - 1.0, h - 1.0),
        spot(1.0 - h, h - 1.0),
    ] {
        lathe(b.of(STONE), p, &[(0.75, HIGH), (0.75, HIGH + 2.4)], 10, 0.0);
        dome(b.of(ROOFS), p, 0.85, HIGH + 2.4, 1.2, 10, 0.0);
    }
    // the minaret: rings of light and dark stone, one balcony, a stone cap
    let west = [spot(-h, -h), spot(h, -h), spot(h, h), spot(-h, h)]
        .into_iter()
        .max_by(|p, q| (p[1] - p[0]).total_cmp(&(q[1] - q[0])))?;
    let (o, _) = unit(c, west);
    let foot = [west[0] + o[0] * 0.9, west[1] + o[1] * 0.9];
    const RING: f64 = 1.1;
    let (balcony, shaft) = (24.0, 29.5);
    let mut z = 0.0;
    let mut dark = false;
    while z < shaft - 0.01 {
        let next = (z + RING).min(shaft);
        let r = if z < balcony { 1.35 } else { 1.05 };
        let skin = if dark { DARKER } else { STONE };
        lathe(b.of(skin), foot, &[(r, z), (r, next)], 16, 0.0);
        dark = !dark;
        z = next;
    }
    let gallery = [
        (1.35, balcony - 1.0),
        (2.15, balcony),
        (2.15, balcony + 1.0),
        (2.0, balcony + 1.0),
        (2.0, balcony + 0.1),
        (1.0, balcony + 0.1),
    ];
    lathe(b.of(STONE), foot, &gallery, 16, 0.0);
    lathe(
        b.of(ROOFS),
        foot,
        &[(1.05, shaft), (1.3, shaft), (0.0, shaft + 3.6)],
        16,
        0.0,
    );
    // the tomb before the mosque's south wall: eight sides and a pointed roof
    let south = [c[0] + 1.5, c[1] - h - 5.0];
    if site.holes.iter().any(|x| roof::contains(x, south)) {
        lathe(b.of(STONE), south, &[(2.3, 0.0), (2.3, 4.6)], 8, 0.0);
        lathe(
            b.of(ROOFS),
            south,
            &[(2.6, 4.5), (2.6, 4.8), (0.0, 8.0)],
            8,
            0.0,
        );
    }
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site<'a>(outer: &'a [P2], holes: &'a [Vec<P2>]) -> Site<'a> {
        Site {
            outer,
            holes,
            inside: &[],
            xy: &|la, lo| [(lo - 44.129) * 85_880.0, (la - 39.5204) * 111_195.0],
        }
    }

    fn top(b: &Built) -> f32 {
        b.0.iter()
            .filter_map(|(_, m)| m.bounds())
            .fold(0.0, |a, b| a.max(b.1[2]))
    }

    fn reach(b: &Built, z: (f32, f32), skin: &str) -> f32 {
        b.0.iter()
            .filter(|(s, _)| s.0 == skin)
            .flat_map(|(_, m)| &m.positions)
            .filter(|p| p[2] > z.0 && p[2] < z.1)
            .fold(0.0, |a, p| a.max(p[0].hypot(p[1])))
    }

    #[test]
    fn the_burj_is_a_sail() {
        // the mast at the origin, a V to the east
        let ring = [
            [0.0, 0.0],
            [90.0, -40.0],
            [97.0, -20.0],
            [100.0, 0.0],
            [97.0, 20.0],
            [90.0, 40.0],
        ];
        let b = build(Landmark::BurjAlArab, &site(&ring, &[])).unwrap();
        assert!((top(&b) - 321.5).abs() < 0.1);
        let (low, high) = (
            reach(&b, (-1.0, 1.0), "landmark_fabric"),
            reach(&b, (205.0, 207.0), "landmark_fabric"),
        );
        assert!((low - 100.0).abs() < 0.1);
        assert!((55.0..75.0).contains(&high), "{high}");
        // an outline that is no V is left alone
        let small = ring.map(|p| [p[0] / 4.0, p[1] / 4.0]);
        assert!(build(Landmark::BurjAlArab, &site(&small, &[])).is_none());
    }

    #[test]
    fn the_golden_temple_is_gold_over_marble() {
        let ring = [[-8.0, -7.0], [8.0, -7.0], [8.0, 7.0], [-8.0, 7.0]];
        let b = build(Landmark::GoldenTemple, &site(&ring, &[])).unwrap();
        let z = |skin: &str| {
            let m = &b.0.iter().find(|(s, _)| s.0 == skin).unwrap().1;
            let (lo, hi) = m.bounds().unwrap();
            (lo[2], hi[2])
        };
        assert_eq!(z("landmark_marble"), (0.0, 8.15));
        assert!(z("landmark_gold").0 > 4.0 && z("landmark_gold").1 > 15.0);
    }

    #[test]
    fn ishak_pasha_has_a_mosque_and_a_minaret() {
        let ring = [[-56.0, -30.0], [66.0, -30.0], [66.0, 30.0], [-56.0, 30.0]];
        let holes = [
            vec![[25.0, -20.0], [60.0, -20.0], [60.0, 10.0], [25.0, 10.0]],
            vec![[-10.0, -12.0], [20.0, -12.0], [20.0, 6.0], [-10.0, 6.0]],
        ];
        let b = build(Landmark::IshakPasha, &site(&ring, &holes)).unwrap();
        assert!((top(&b) - 33.1).abs() < 0.1);
        assert!(b.0.iter().any(|(s, _)| s.0 == "landmark_darkstone"));
        assert!(build(Landmark::IshakPasha, &site(&ring, &[])).is_none());
    }

    #[test]
    fn a_famous_building_with_a_few_parts_still_stands() {
        let map = |parts: usize| {
            let (mut xml, mut id) = (String::from("<osm>"), 0);
            let mut square = |x: f64, y: f64, half: f64, tags: &str| {
                let first = id + 1;
                for (a, b) in [(-half, -half), (half, -half), (half, half), (-half, half)] {
                    id += 1;
                    xml += &format!(
                        r#"<node id="{id}" lat="{:.8}" lon="{:.8}"/>"#,
                        31.62 + (y + b) / 111_195.0,
                        74.8765 + (x + a) / 94_690.0
                    );
                }
                let refs: String = (first..=id)
                    .chain([first])
                    .map(|r| format!(r#"<nd ref="{r}"/>"#))
                    .collect();
                xml += &format!(r#"<way id="{}">{refs}{tags}</way>"#, 1000 + id);
            };
            let shrine = r#"<tag k="building" v="gurdwara"/><tag k="wikidata" v="Q180422"/>"#;
            square(0.0, 0.0, 8.0, shrine);
            for k in 0..parts {
                let part = r#"<tag k="building:part" v="yes"/><tag k="height" v="9"/>"#;
                // (they cover the outline, so it is hidden by them)
                square(k as f64 % 2.0 * 6.0 - 3.0, 0.0, 5.0, part);
            }
            xml + "</osm>"
        };
        let drawn = |parts: usize, on: bool| {
            let o = crate::BuildOptions {
                known_landmarks: on,
                ..Default::default()
            };
            let (scene, st) = crate::build_from_osm(&map(parts), &o).unwrap();
            let gold = scene.parts.iter().any(|p| p.name == "landmark_gold");
            assert_eq!(gold, st.features.contains_key(COUNT));
            (gold, st.buildings + st.building_parts)
        };
        assert_eq!(drawn(0, true), (true, 1));
        assert_eq!(drawn(2, true), (true, 1));
        // drawn by its parts, as the map has it
        assert_eq!(drawn(5, true), drawn(5, false));
        assert!(!drawn(2, false).0);
    }
}
