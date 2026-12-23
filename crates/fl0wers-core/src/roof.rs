// SPDX-License-Identifier: MIT OR Apache-2.0
//! Building shapes beyond flat boxes: walls with varying tops and the roof shapes of
//! OSM's Simple 3D Buildings scheme (flat, gabled, hipped, pyramidal, skillion,
//! dome, onion, cone; gambrel/mansard/round fall back to the nearest shape).
//!
//! All rings are counter-clockwise outer rings in metres (X east, Y north).

use crate::mesh::{self, Mesh};

pub type P2 = [f64; 2];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RoofShape {
    Flat,
    Gabled,
    Hipped,
    Pyramidal,
    Skillion,
    Dome,
    Onion,
    Cone,
    /// Steep lower slopes (a storey of dormered attic) under a low hipped top.
    Mansard,
}

impl RoofShape {
    /// Map an OSM `roof:shape` value. Returns (shape, was_approximated).
    pub fn from_osm(v: &str) -> Option<(RoofShape, bool)> {
        Some(match v.trim() {
            "flat" => (RoofShape::Flat, false),
            "gabled" => (RoofShape::Gabled, false),
            "hipped" => (RoofShape::Hipped, false),
            "pyramidal" => (RoofShape::Pyramidal, false),
            "skillion" | "lean_to" => (RoofShape::Skillion, false),
            "dome" => (RoofShape::Dome, false),
            "onion" => (RoofShape::Onion, false),
            "cone" | "conical" => (RoofShape::Cone, false),
            "gambrel" | "saltbox" => (RoofShape::Gabled, true),
            "mansard" => (RoofShape::Mansard, false),
            "half-hipped" | "side_hipped" | "half_hipped" => (RoofShape::Hipped, true),
            "round" | "zakomar" => (RoofShape::Dome, true),
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            RoofShape::Flat => "flat",
            RoofShape::Gabled => "gabled",
            RoofShape::Hipped => "hipped",
            RoofShape::Pyramidal => "pyramidal",
            RoofShape::Skillion => "skillion",
            RoofShape::Dome => "dome",
            RoofShape::Onion => "onion",
            RoofShape::Cone => "cone",
            RoofShape::Mansard => "mansard",
        }
    }
    pub fn is_sloped(self) -> bool {
        self != RoofShape::Flat
    }
}

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}
fn len(a: P2) -> f64 {
    (a[0] * a[0] + a[1] * a[1]).sqrt()
}
fn mid(a: P2, b: P2) -> P2 {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}
fn lerp(a: P2, b: P2, t: f64) -> P2 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
fn p3(p: P2, z: f64) -> [f32; 3] {
    [p[0] as f32, p[1] as f32, z as f32]
}

/// Area-weighted centroid of a ring.
pub fn centroid(ring: &[P2]) -> P2 {
    let a = mesh::signed_area(ring);
    if a.abs() < 1e-9 {
        let n = ring.len() as f64;
        return [
            ring.iter().map(|p| p[0]).sum::<f64>() / n,
            ring.iter().map(|p| p[1]).sum::<f64>() / n,
        ];
    }
    let (mut cx, mut cy) = (0.0, 0.0);
    for i in 0..ring.len() {
        let p = ring[i];
        let q = ring[(i + 1) % ring.len()];
        let c = p[0] * q[1] - q[0] * p[1];
        cx += (p[0] + q[0]) * c;
        cy += (p[1] + q[1]) * c;
    }
    [cx / (6.0 * a), cy / (6.0 * a)]
}

/// Ray-casting point-in-polygon test.
pub fn contains(ring: &[P2], p: P2) -> bool {
    let mut inside = false;
    let n = ring.len();
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (ring[i], ring[j]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Drop near-duplicate and near-collinear vertices (keeps the real shape, removes noise).
pub fn simplify(ring: &[P2]) -> Vec<P2> {
    let mut pts: Vec<P2> = Vec::with_capacity(ring.len());
    for &p in ring {
        if pts.last().map(|q| len(sub(p, *q)) > 0.05).unwrap_or(true) {
            pts.push(p);
        }
    }
    while pts.len() > 3 && len(sub(pts[0], *pts.last().unwrap())) <= 0.05 {
        pts.pop();
    }
    let mut changed = true;
    while changed && pts.len() > 3 {
        changed = false;
        let n = pts.len();
        for i in 0..n {
            let a = pts[(i + n - 1) % n];
            let b = pts[i];
            let c = pts[(i + 1) % n];
            let (u, v) = (sub(b, a), sub(c, b));
            let cross = u[0] * v[1] - u[1] * v[0];
            let sin = cross / (len(u) * len(v)).max(1e-12);
            let dot = u[0] * v[0] + u[1] * v[1];
            if sin.abs() < 0.07 && dot > 0.0 {
                pts.remove(i);
                changed = true;
                break;
            }
        }
    }
    pts
}

pub fn is_convex(ring: &[P2]) -> bool {
    let n = ring.len();
    (0..n).all(|i| {
        let a = ring[i];
        let b = ring[(i + 1) % n];
        let c = ring[(i + 2) % n];
        let (u, v) = (sub(b, a), sub(c, b));
        u[0] * v[1] - u[1] * v[0] > -1e-9
    })
}

/// True when the (simplified) ring is a convex quadrilateral: gabled/hipped apply exactly.
pub fn is_quad(ring: &[P2]) -> bool {
    ring.len() == 4 && is_convex(ring)
}

/// Shorter and longer side lengths of the ring's minimum-area bounding rectangle
/// (checked along every edge direction; exact for convex shapes, fine for others).
pub fn short_long(ring: &[P2]) -> (f64, f64) {
    let mut best = (f64::MAX, 0.0, 0.0);
    for i in 0..ring.len() {
        let e = sub(ring[(i + 1) % ring.len()], ring[i]);
        let l = len(e);
        if l < 1e-6 {
            continue;
        }
        let (ux, uy) = (e[0] / l, e[1] / l);
        let (mut a0, mut a1, mut b0, mut b1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for p in ring {
            let a = p[0] * ux + p[1] * uy;
            let b = -p[0] * uy + p[1] * ux;
            a0 = a0.min(a);
            a1 = a1.max(a);
            b0 = b0.min(b);
            b1 = b1.max(b);
        }
        let area = (a1 - a0) * (b1 - b0);
        if area < best.0 {
            best = (area, a1 - a0, b1 - b0);
        }
    }
    let (w, h) = (best.1, best.2);
    (w.min(h), w.max(h))
}

/// Default height of a hipped roof on a footprint of any shape: a pitch of 30 degrees from the
/// walls to the point deepest in, and never higher than an attic of two storeys.
pub fn hip_height(outer: &[P2], holes: &[Vec<P2>]) -> f64 {
    let deep = deepest_point(outer, holes).map_or(0.0, |d| d.1);
    (deep * 0.58).clamp(1.0, 5.5)
}

/// Whether a hipped roof can be built over this footprint, whatever its shape.
fn hips(outer: &[P2], holes: &[Vec<P2>]) -> bool {
    crate::skeleton::roof(outer, holes, f64::MAX).is_some()
}

/// The hipped roof over any footprint (skeleton.rs), `h` high, with eaves `eaves` wide that
/// start `from` out from the walls. False: none could be built, nothing is drawn.
#[allow(clippy::too_many_arguments)]
fn hipped_any(
    outer: &[P2],
    holes: &[Vec<P2>],
    z: f64,
    h: f64,
    eaves: f64,
    from: f64,
    roof: &mut Mesh,
) -> bool {
    let Some(whole) = crate::skeleton::roof(outer, holes, f64::MAX) else {
        return false;
    };
    // a deep building keeps a fair pitch and gets a flat top instead of a lid
    let (mut pitch, mut most) = (h / whole.depth.max(0.1), f64::MAX);
    if pitch < 0.36 {
        (pitch, most) = (0.5, h / 0.5);
    }
    let wide = (eaves > 0.01)
        .then(|| {
            let ring = offset_ring(outer, eaves);
            let courts: Vec<Vec<P2>> = holes.iter().map(|c| offset_ring(c, eaves)).collect();
            let r = crate::skeleton::roof(&ring, &courts, most + eaves)?;
            Some((r, ring, courts))
        })
        .flatten();
    let (r, down) = match wide {
        Some((r, ring, courts)) => {
            let down = (eaves - from.clamp(0.0, eaves)) * pitch;
            soffit(outer, &ring, z - down, roof);
            for (a, b) in holes.iter().zip(&courts) {
                soffit(a, b, z - down, roof);
            }
            (r, down)
        }
        None if most == f64::MAX => (whole, 0.0),
        None => match crate::skeleton::roof(outer, holes, most) {
            Some(r) => (r, 0.0),
            None => (whole, 0.0),
        },
    };
    let ze = z - down;
    for side in &r.sides {
        let at = |c: &(P2, f64)| p3(c.0, ze + c.1 * pitch);
        for k in 1..side.len() - 1 {
            roof.tri(at(&side[0]), at(&side[k]), at(&side[k + 1]));
        }
    }
    let (tops, courts): (Vec<_>, Vec<_>) =
        r.top.iter().partition(|ring| mesh::signed_area(ring) > 0.0);
    for t in tops {
        let within: Vec<Vec<P2>> = courts
            .iter()
            .filter(|c| contains(t, c[0]))
            .map(|c| c.to_vec())
            .collect();
        flat_top(t, &within, ze + r.depth * pitch, roof);
    }
    true
}

/// Default roof height for a shape on this footprint when OSM gives none.
pub fn default_roof_height(shape: RoofShape, ring: &[P2]) -> f64 {
    let (short, _) = short_long(ring);
    let r = (mesh::signed_area(ring).abs() / std::f64::consts::PI).sqrt();
    match shape {
        RoofShape::Flat => 0.0,
        // ~30 degree pitch
        RoofShape::Gabled | RoofShape::Hipped | RoofShape::Pyramidal => {
            (short * 0.29).clamp(1.0, 8.0)
        }
        RoofShape::Skillion => (short * 0.15).clamp(0.5, 4.0),
        // an attic storey (~3 m) plus a low top
        RoofShape::Mansard => (3.0 + short * 0.1).clamp(3.0, 5.5),
        RoofShape::Dome => r,
        RoofShape::Onion => r * 1.5,
        RoofShape::Cone => (r * 3.0).max(2.0),
    }
}

/// Walls from z0 up to a per-vertex top height. Works for outer (CCW) and
/// inner (CW) rings: faces always point away from the solid.
pub fn walls(ring: &[P2], z0: f64, tops: &[f64], m: &mut Mesh) {
    let n = ring.len();
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, b) = (ring[i], ring[j]);
        if tops[i] - z0 < 1e-6 && tops[j] - z0 < 1e-6 {
            continue;
        }
        m.quad(p3(a, z0), p3(b, z0), p3(b, tops[j]), p3(a, tops[i]));
    }
}

/// Flat top (with optional holes) at height z.
pub fn flat_top(outer: &[P2], holes: &[Vec<P2>], z: f64, m: &mut Mesh) -> bool {
    let mut flat: Vec<f64> = outer.iter().flat_map(|p| [p[0], p[1]]).collect();
    let mut hole_idx = Vec::new();
    let mut all: Vec<P2> = outer.to_vec();
    for h in holes {
        hole_idx.push(all.len());
        all.extend_from_slice(h);
        flat.extend(h.iter().flat_map(|p| [p[0], p[1]]));
    }
    let Ok(tris) = earcutr::earcut(&flat, &hole_idx, 2) else {
        return false;
    };
    if tris.is_empty() {
        return false;
    }
    let base = m.positions.len() as u32;
    for p in &all {
        m.positions.push(p3(*p, z));
        m.normals.push([0.0, 0.0, 1.0]);
    }
    for t in tris.chunks(3) {
        m.indices
            .extend_from_slice(&[base + t[0] as u32, base + t[1] as u32, base + t[2] as u32]);
    }
    true
}

/// The underside of something in the air, at height `z`: faces down.
pub fn flat_under(outer: &[P2], holes: &[Vec<P2>], z: f64, m: &mut Mesh) {
    let (v, i) = (m.positions.len(), m.indices.len());
    if flat_top(outer, holes, z, m) {
        m.normals[v..].fill([0.0, 0.0, -1.0]);
        m.indices[i..].chunks_mut(3).for_each(|t| t.swap(1, 2));
    }
}

/// Rotate a quad so that edge 0 (p0->p1) is a long side (or a short side when `across`).
fn orient_quad(q: &[P2], across: bool) -> [P2; 4] {
    let e0 = len(sub(q[1], q[0])) + len(sub(q[3], q[2]));
    let e1 = len(sub(q[2], q[1])) + len(sub(q[0], q[3]));
    let long_first = e0 >= e1;
    if long_first != across {
        [q[0], q[1], q[2], q[3]]
    } else {
        [q[1], q[2], q[3], q[0]]
    }
}

/// Gabled roof on a convex quad; ridge parallel to edge p0->p1. Also adds the gable walls.
fn gabled(q: [P2; 4], z: f64, h: f64, roof: &mut Mesh, wall: &mut Mesh) {
    let [p0, p1, p2, p3_] = q;
    let r0 = mid(p3_, p0);
    let r1 = mid(p1, p2);
    let zt = z + h;
    roof.quad(p3(p0, z), p3(p1, z), p3(r1, zt), p3(r0, zt));
    roof.quad(p3(p2, z), p3(p3_, z), p3(r0, zt), p3(r1, zt));
    wall.tri(p3(p1, z), p3(p2, z), p3(r1, zt));
    wall.tri(p3(p3_, z), p3(p0, z), p3(r0, zt));
}

/// Hipped roof on a convex quad; ridge parallel to edge p0->p1, shortened at both ends.
fn hipped(q: [P2; 4], z: f64, h: f64, roof: &mut Mesh) {
    let [p0, p1, p2, p3_] = q;
    let r0 = mid(p3_, p0);
    let r1 = mid(p1, p2);
    let ridge = len(sub(r1, r0));
    let short = (len(sub(p2, p1)) + len(sub(p0, p3_))) / 2.0;
    let inset = (short / 2.0 / ridge.max(1e-9)).min(0.5);
    let a = lerp(r0, r1, inset);
    let b = lerp(r1, r0, inset);
    let zt = z + h;
    roof.quad(p3(p0, z), p3(p1, z), p3(b, zt), p3(a, zt));
    roof.quad(p3(p2, z), p3(p3_, z), p3(a, zt), p3(b, zt));
    roof.tri(p3(p1, z), p3(p2, z), p3(b, zt));
    roof.tri(p3(p3_, z), p3(p0, z), p3(a, zt));
}

/// A roof made of rings shrinking toward the centroid along a (scale, height) profile.
/// Covers pyramidal, cone, dome and onion on any star-shaped footprint.
fn profile_roof(ring: &[P2], centre: P2, z: f64, h: f64, profile: &[(f64, f64)], roof: &mut Mesh) {
    let n = ring.len();
    let ring_at = |s: f64| -> Vec<P2> { ring.iter().map(|p| lerp(centre, *p, s)).collect() };
    for w in profile.windows(2) {
        let ((s0, t0), (s1, t1)) = (w[0], w[1]);
        let (lo, hi) = (ring_at(s0), ring_at(s1));
        let (z0, z1) = (z + h * t0, z + h * t1);
        for i in 0..n {
            let j = (i + 1) % n;
            if s1 <= 1e-9 {
                roof.tri(p3(lo[i], z0), p3(lo[j], z0), p3(centre, z1));
            } else {
                roof.quad(p3(lo[i], z0), p3(lo[j], z0), p3(hi[j], z1), p3(hi[i], z1));
            }
        }
    }
}

const PYRAMID: &[(f64, f64)] = &[(1.0, 0.0), (0.0, 1.0)];
const ONION: &[(f64, f64)] = &[
    (1.0, 0.0),
    (1.12, 0.10),
    (1.18, 0.22),
    (1.12, 0.36),
    (0.92, 0.50),
    (0.62, 0.64),
    (0.34, 0.78),
    (0.14, 0.90),
    (0.0, 1.0),
];

fn dome_profile(steps: usize) -> Vec<(f64, f64)> {
    (0..=steps)
        .map(|i| {
            let th = i as f64 / steps as f64 * std::f64::consts::FRAC_PI_2;
            (th.cos(), th.sin())
        })
        .collect()
}

/// A circle ring (CCW) for domes placed on top of other shapes.
pub fn circle(c: P2, r: f64, seg: usize) -> Vec<P2> {
    (0..seg)
        .map(|i| {
            let t = i as f64 / seg as f64 * std::f64::consts::TAU;
            [c[0] + r * t.cos(), c[1] + r * t.sin()]
        })
        .collect()
}

#[derive(Clone, Copy)]
pub struct BuildingShape<'a> {
    pub outer: &'a [P2],
    pub holes: &'a [Vec<P2>],
    pub min_z: f64,
    pub wall_top: f64,
    pub roof: RoofShape,
    pub roof_h: f64,
    pub across: bool,
    /// Downslope compass direction in degrees for skillion roofs.
    pub direction: Option<f64>,
    /// Roof overhang beyond the walls in metres (hipped and pyramidal roofs).
    pub eaves: f64,
    /// How far out from the walls the roof plane meets the wall-top height (a jetty's
    /// depth, so the projecting storeys stay under the roof); 0 = at the walls.
    pub eaves_from: f64,
    /// A lean-to roof with nothing under it (`building:part=roof`, roof from its lower edge to
    /// its top): a sheet of this thickness in metres that follows the slope. 0 = solid.
    pub sheet: f64,
}

/// The ring moved outward by `d` (CCW ring: outside is right of each edge), mitred,
/// with very sharp corners clamped.
pub fn offset_ring(ring: &[P2], d: f64) -> Vec<P2> {
    let n = ring.len();
    (0..n)
        .map(|i| {
            let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            let nrm = |p: P2, q: P2| {
                let e = sub(q, p);
                let l = len(e).max(1e-9);
                [e[1] / l, -e[0] / l]
            };
            let (n1, n2) = (nrm(a, b), nrm(b, c));
            let k = (1.0 + n1[0] * n2[0] + n1[1] * n2[1]).max(0.25);
            [
                b[0] + (n1[0] + n2[0]) * d / k,
                b[1] + (n1[1] + n2[1]) * d / k,
            ]
        })
        .collect()
}

/// A low wall round a flat roof: `h` high and `t` thick, standing on the wall top `z` along
/// the outer ring (counter-clockwise). Outer face, inner face and a cap.
pub fn parapet(ring: &[P2], z: f64, h: f64, t: f64, m: &mut Mesh) {
    if ring.len() < 3 {
        return;
    }
    let (z0, z1) = (z as f32, (z + h) as f32);
    let inner = offset_ring(ring, -t);
    let f = |p: P2, z: f32| [p[0] as f32, p[1] as f32, z];
    let n = ring.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let (c, d) = (inner[i], inner[(i + 1) % n]);
        // the outer face continues the wall; the inner one looks into the roof
        m.quad(f(a, z0), f(b, z0), f(b, z1), f(a, z1));
        m.quad(f(d, z0), f(c, z0), f(c, z1), f(d, z1));
        m.quad(f(a, z1), f(b, z1), f(d, z1), f(c, z1));
    }
}

/// The part of a ring between two lines parallel to a direction: points `p` with
/// `lo <= (p - o) . n <= hi` (Sutherland-Hodgman against the two half-planes).
fn strip_of(ring: &[P2], o: P2, n: P2, lo: f64, hi: f64) -> Vec<P2> {
    let d = |p: P2| (p[0] - o[0]) * n[0] + (p[1] - o[1]) * n[1];
    let clip = |pts: Vec<P2>, keep: &dyn Fn(f64) -> bool, cut: f64| -> Vec<P2> {
        let mut out = Vec::new();
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            let (da, db) = (d(a), d(b));
            if keep(da) {
                out.push(a);
            }
            if keep(da) != keep(db) {
                let t = (cut - da) / (db - da);
                out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
            }
        }
        out
    };
    let a = clip(ring.to_vec(), &|x| x >= lo, lo);
    if a.len() < 3 {
        return a;
    }
    clip(a, &|x| x <= hi, hi)
}

/// Stepped seating on a convex grandstand footprint: rows about 0.85 m deep (2 to 40 of
/// them) whose heights rise evenly from `front` at the wall `edge` (the one facing the pitch)
/// to `top` at the back. Each row is the footprint cut to a strip, raised to its height.
/// Returns the rows built.
pub fn grandstand(ring: &[P2], edge: usize, z0: f64, front: f64, top: f64, m: &mut Mesh) -> usize {
    let n = ring.len();
    let (a, b) = (ring[edge], ring[(edge + 1) % n]);
    let l = len(sub(b, a));
    if l < 2.0 || top <= front + 0.5 {
        return 0;
    }
    // inward normal (the ring is counter-clockwise: outside is right of each edge)
    let inn = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
    let depth = ring
        .iter()
        .map(|p| (p[0] - a[0]) * inn[0] + (p[1] - a[1]) * inn[1])
        .fold(0.0, f64::max);
    if depth < 2.0 {
        return 0;
    }
    let rows = ((depth / 0.85).floor() as usize).clamp(2, 40);
    let step = depth / rows as f64;
    let mut built = 0;
    for k in 0..rows {
        let piece = strip_of(ring, a, inn, k as f64 * step, (k + 1) as f64 * step);
        let h = front + (top - front) * (k + 1) as f64 / rows as f64;
        if piece.len() >= 3 {
            if let Some(b) = mesh::extrude(&piece, z0, z0 + h) {
                m.append(&b);
                built += 1;
            }
        }
    }
    built
}

/// The inside of an amphitheatre: from a walk along the top of its wall the seating steps down
/// to the arena, `depth` in from the outline all round, where a low wall ends it. `z0` is the
/// ground, `top` the wall's height above it.
pub fn arena_seats(ring: &[P2], depth: f64, z0: f64, top: f64, m: &mut Mesh) {
    let c = centroid(ring);
    let n = ring.len();
    let v = |k: usize, inward: f64, z: f64| {
        let (p, r) = (ring[k % n], len(sub(ring[k % n], c)).max(1e-6));
        let s = 1.0 - inward / r;
        [
            (c[0] + (p[0] - c[0]) * s) as f32,
            (c[1] + (p[1] - c[1]) * s) as f32,
            z as f32,
        ]
    };
    let rows = ((depth / 2.2).round() as usize).clamp(4, 24);
    let walk = (depth * 0.1).max(1.2);
    let low = (top * 0.12).clamp(1.5, 4.0);
    // the walk, then the rows; each a flat ring and the riser below its inner edge
    for r in 0..=rows {
        let at = |r: usize| walk + (depth - walk) * r as f64 / rows as f64;
        let (a, b) = (if r == 0 { 0.0 } else { at(r - 1) }, at(r));
        let z = |r: usize| {
            if r == 0 {
                z0 + top
            } else {
                z0 + low + (top * 0.9 - low) * (rows - r) as f64 / (rows - 1) as f64
            }
        };
        let (h, next) = (z(r), if r == rows { z0 } else { z(r + 1) });
        for k in 0..n {
            m.quad(v(k, a, h), v(k + 1, a, h), v(k + 1, b, h), v(k, b, h));
            m.quad(v(k + 1, b, next), v(k, b, next), v(k, b, h), v(k + 1, b, h));
        }
    }
}

/// The canopy of a roofed grandstand whose front is the wall `edge`: a back wall 0.3 m
/// thick from the ground to `top`, and a 0.3 m roof slab over the whole footprint at `top`.
pub fn grandstand_canopy(ring: &[P2], edge: usize, z0: f64, top: f64, m: &mut Mesh) {
    let n = ring.len();
    let (a, b) = (ring[edge], ring[(edge + 1) % n]);
    let l = len(sub(b, a));
    if l < 1e-6 || top <= z0 + 1.0 {
        return;
    }
    let inn = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
    let depth = ring
        .iter()
        .map(|p| (p[0] - a[0]) * inn[0] + (p[1] - a[1]) * inn[1])
        .fold(0.0, f64::max);
    let back = strip_of(ring, a, inn, depth - 0.3, depth + 1.0);
    if back.len() >= 3 {
        if let Some(w) = mesh::extrude(&back, z0, top) {
            m.append(&w);
        }
    }
    if let Some(slab) = mesh::extrude(ring, top, top + 0.3) {
        m.append(&slab);
    }
}

/// The point of the ring deepest inside it (on a coarse grid), with its distance to the
/// edge: where a stairwell head or a tank fits best.
pub fn deepest_point(outer: &[P2], holes: &[Vec<P2>]) -> Option<(P2, f64)> {
    let (x0, y0, x1, y1) = outer
        .iter()
        .fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |a, p| {
            (a.0.min(p[0]), a.1.min(p[1]), a.2.max(p[0]), a.3.max(p[1]))
        });
    let step = ((x1 - x0).max(y1 - y0) / 12.0).max(0.5);
    let mut best: Option<(P2, f64, f64)> = None;
    let mut y = y0 + step / 2.0;
    while y < y1 {
        let mut x = x0 + step / 2.0;
        while x < x1 {
            let p = [x, y];
            if contains(outer, p) && !holes.iter().any(|h| contains(h, p)) {
                let d = holes
                    .iter()
                    .map(|h| dist_to_ring(h, p))
                    .fold(dist_to_ring(outer, p), f64::min);
                // ties (a long plateau) go to the point nearest the middle
                let mid = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
                let score = d - 1e-3 * len(sub(p, mid));
                if best.is_none_or(|b| score > b.2) {
                    best = Some((p, d, score));
                }
            }
            x += step;
        }
        y += step;
    }
    best.map(|b| (b.0, b.1))
}

/// A box `w` x `d` x `h` standing at `p` on height `z`, turned by `a` (radians).
pub fn block(p: P2, z: f64, w: f64, d: f64, h: f64, a: f64, m: &mut Mesh) {
    let (c, s) = (a.cos(), a.sin());
    let corner = |u: f64, v: f64| [p[0] + u * c - v * s, p[1] + u * s + v * c];
    let r = [
        corner(-w / 2.0, -d / 2.0),
        corner(w / 2.0, -d / 2.0),
        corner(w / 2.0, d / 2.0),
        corner(-w / 2.0, d / 2.0),
    ];
    if let Some(b) = crate::mesh::extrude(&r, z, z + h) {
        m.append(&b);
    }
}

/// Distance from a point to the nearest edge of a ring.
pub fn dist_to_ring(ring: &[P2], p: P2) -> f64 {
    let n = ring.len();
    (0..n)
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            let e = sub(b, a);
            let t = (((p[0] - a[0]) * e[0] + (p[1] - a[1]) * e[1])
                / (e[0] * e[0] + e[1] * e[1]).max(1e-12))
            .clamp(0.0, 1.0);
            len(sub(p, [a[0] + e[0] * t, a[1] + e[1] * t]))
        })
        .fold(f64::MAX, f64::min)
}

/// Underside of an overhang: a downward-facing band between the wall ring and the eaves ring.
fn soffit(inner: &[P2], outer: &[P2], z: f64, m: &mut Mesh) {
    let n = inner.len();
    for i in 0..n {
        let j = (i + 1) % n;
        m.quad(
            p3(inner[i], z),
            p3(outer[i], z),
            p3(outer[j], z),
            p3(inner[j], z),
        );
    }
}

/// Cover a right-angled footprint (L, T, U, Z shapes) with at most four rectangles, which
/// may overlap; each gets its own roof and the roofs meet like a cross-hipped roof.
/// None when the walls are not all at right angles to each other.
pub fn orthogonal_rects(ring: &[P2]) -> Option<Vec<Vec<P2>>> {
    let n = ring.len();
    if !(5..=20).contains(&n) {
        return None;
    }
    let i = (0..n).max_by(|&a, &b| {
        len(sub(ring[(a + 1) % n], ring[a])).total_cmp(&len(sub(ring[(b + 1) % n], ring[b])))
    })?;
    let e = sub(ring[(i + 1) % n], ring[i]);
    let l = len(e).max(1e-9);
    let u = [e[0] / l, e[1] / l];
    let v = [-u[1], u[0]];
    let ab: Vec<P2> = ring
        .iter()
        .map(|p| [p[0] * u[0] + p[1] * u[1], p[0] * v[0] + p[1] * v[1]])
        .collect();
    // every wall must run along u or v (within ~8 degrees)
    for k in 0..n {
        let d = sub(ab[(k + 1) % n], ab[k]);
        let dl = len(d);
        if dl < 1e-6 {
            continue;
        }
        if (d[0] / dl).abs() < 0.99 && (d[1] / dl).abs() < 0.99 {
            return None;
        }
    }
    let snap = |vals: Vec<f64>| -> Vec<f64> {
        let mut v = vals;
        v.sort_by(|a, b| a.total_cmp(b));
        let mut out: Vec<f64> = Vec::new();
        for x in v {
            match out.last() {
                Some(l) if x - l < 0.4 => {}
                _ => out.push(x),
            }
        }
        out
    };
    let xs = snap(ab.iter().map(|p| p[0]).collect());
    let ys = snap(ab.iter().map(|p| p[1]).collect());
    if xs.len() < 2 || ys.len() < 2 || xs.len() > 10 || ys.len() > 10 {
        return None;
    }
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    let inside: Vec<Vec<bool>> = (0..nx)
        .map(|a| {
            (0..ny)
                .map(|b| contains(&ab, [(xs[a] + xs[a + 1]) / 2.0, (ys[b] + ys[b + 1]) / 2.0]))
                .collect()
        })
        .collect();
    let cell = |a: usize, b: usize| (xs[a + 1] - xs[a]) * (ys[b + 1] - ys[b]);
    let mut covered = vec![vec![false; ny]; nx];
    let mut rects = Vec::new();
    loop {
        let left: f64 = (0..nx)
            .flat_map(|a| (0..ny).map(move |b| (a, b)))
            .filter(|&(a, b)| inside[a][b] && !covered[a][b])
            .map(|(a, b)| cell(a, b))
            .sum();
        if left < 1.0 {
            break;
        }
        if rects.len() == 4 {
            return None;
        }
        // the inside rectangle that covers the most still-uncovered area
        let mut best: Option<(f64, f64, [usize; 4])> = None;
        for a0 in 0..nx {
            for a1 in a0..nx {
                for b0 in 0..ny {
                    for b1 in b0..ny {
                        if !(a0..=a1).all(|a| (b0..=b1).all(|b| inside[a][b])) {
                            continue;
                        }
                        let (mut new, mut all) = (0.0, 0.0);
                        for (a, row) in covered.iter().enumerate().take(a1 + 1).skip(a0) {
                            for (b, done) in row.iter().enumerate().take(b1 + 1).skip(b0) {
                                all += cell(a, b);
                                if !done {
                                    new += cell(a, b);
                                }
                            }
                        }
                        if best.is_none_or(|x| (new, all) > (x.0, x.1)) {
                            best = Some((new, all, [a0, a1, b0, b1]));
                        }
                    }
                }
            }
        }
        let (new, _, [a0, a1, b0, b1]) = best?;
        if new < 1.0 {
            return None;
        }
        for row in covered.iter_mut().take(a1 + 1).skip(a0) {
            for c in row.iter_mut().take(b1 + 1).skip(b0) {
                *c = true;
            }
        }
        let w = |a: f64, b: f64| [u[0] * a + v[0] * b, u[1] * a + v[1] * b];
        let (x0, x1, y0, y1) = (xs[a0], xs[a1 + 1], ys[b0], ys[b1 + 1]);
        rects.push(vec![w(x0, y0), w(x1, y0), w(x1, y1), w(x0, y1)]);
    }
    (rects.len() >= 2).then_some(rects)
}

/// The roof shape that [`build_shape`] will actually build on this footprint for a
/// requested shape: sloped roofs fall back to simpler ones (or flat) where they cannot be
/// built. Gabled and hipped stay so on right-angled L/T/U shapes (a cross roof).
pub fn shape_on(outer: &[P2], holes: &[Vec<P2>], wanted: RoofShape, roof_h: f64) -> RoofShape {
    let has_holes = !holes.is_empty();
    let mut used = wanted;
    // gables and hips on anything but a plain four-sided house
    let ridged = matches!(
        used,
        RoofShape::Gabled | RoofShape::Hipped | RoofShape::Mansard
    );
    if ridged && roof_h > 0.01 && (has_holes || !is_quad(outer)) {
        if used == RoofShape::Gabled && !has_holes && orthogonal_rects(outer).is_some() {
            return used;
        }
        if hips(outer, holes) {
            return RoofShape::Hipped;
        }
    }
    if has_holes && used.is_sloped() {
        used = RoofShape::Flat;
    }
    if used == RoofShape::Mansard && (!is_quad(outer) || short_long(outer).0 < 6.0) {
        // only on simple four-sided footprints wide enough for an attic; else hipped
        used = RoofShape::Hipped;
    }
    if matches!(used, RoofShape::Gabled | RoofShape::Hipped) && !is_quad(outer) {
        if !has_holes && orthogonal_rects(outer).is_some() {
            return used;
        }
        // Non-quad footprints: a hipped roof is approximated by a pyramid only when
        // the shape is convex; otherwise keep it flat rather than invent geometry.
        used = if is_convex(outer) {
            RoofShape::Pyramidal
        } else {
            RoofShape::Flat
        };
    }
    if matches!(
        used,
        RoofShape::Pyramidal | RoofShape::Dome | RoofShape::Onion | RoofShape::Cone
    ) && !contains(outer, centroid(outer))
    {
        used = RoofShape::Flat;
    }
    if used.is_sloped() && roof_h <= 0.01 {
        used = RoofShape::Flat;
    }
    used
}

/// Build walls and roof. Returns the roof shape actually used (falls back to flat
/// when a sloped roof cannot be built on this footprint).
pub fn build_shape(s: &BuildingShape, wall: &mut Mesh, roof: &mut Mesh) -> RoofShape {
    let outer = s.outer;
    let used = shape_on(outer, s.holes, s.roof, s.roof_h);
    if used == RoofShape::Hipped && (!s.holes.is_empty() || !is_quad(outer)) {
        let z = s.wall_top;
        if hipped_any(outer, s.holes, z, s.roof_h, s.eaves, s.eaves_from, roof) {
            walls(outer, s.min_z, &vec![z; outer.len()], wall);
            for h in s.holes {
                walls(h, s.min_z, &vec![z; h.len()], wall);
            }
            return used;
        }
    }
    if matches!(used, RoofShape::Gabled | RoofShape::Hipped) && !is_quad(outer) {
        // right-angled L/T/U shapes: one roof per covering rectangle, meeting as a cross roof
        if let Some(rects) = orthogonal_rects(outer) {
            let tops = vec![s.wall_top; outer.len()];
            walls(outer, s.min_z, &tops, wall);
            let mut scratch = Mesh::default();
            for r in &rects {
                let part = BuildingShape {
                    outer: r,
                    holes: &[],
                    min_z: s.wall_top,
                    roof_h: default_roof_height(used, r).min(s.roof_h.max(1.0) * 1.5),
                    ..*s
                };
                build_shape(&part, &mut scratch, roof);
            }
            return used;
        }
    }

    let z = s.wall_top;
    let n = outer.len();
    match used {
        RoofShape::Skillion => {
            let deg = s.direction.unwrap_or_else(|| {
                // default: slope falls toward the outside of the longest wall
                let i = (0..n)
                    .max_by(|&a, &b| {
                        len(sub(outer[(a + 1) % n], outer[a]))
                            .total_cmp(&len(sub(outer[(b + 1) % n], outer[b])))
                    })
                    .unwrap_or(0);
                let e = sub(outer[(i + 1) % n], outer[i]);
                let out = [e[1], -e[0]]; // right of a CCW edge = outside
                out[0].atan2(out[1]).to_degrees()
            });
            let d = [deg.to_radians().sin(), deg.to_radians().cos()];
            let proj: Vec<f64> = outer.iter().map(|p| p[0] * d[0] + p[1] * d[1]).collect();
            let (lo, hi) = proj
                .iter()
                .fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
            let span = (hi - lo).max(1e-9);
            let tops: Vec<f64> = proj
                .iter()
                .map(|v| z + s.roof_h * (1.0 - (v - lo) / span))
                .collect();
            let sheet = s.sheet > 0.0;
            // (measured square to the slope, so a steep sheet is not a thin one)
            let thick = s.sheet * (s.roof_h / span).hypot(1.0);
            let lows: Vec<f64> = tops
                .iter()
                .map(|t| {
                    if sheet {
                        (t - thick).max(s.min_z)
                    } else {
                        s.min_z
                    }
                })
                .collect();
            for i in 0..n {
                let j = (i + 1) % n;
                if tops[i] - lows[i] > 1e-6 || tops[j] - lows[j] > 1e-6 {
                    wall.quad(
                        p3(outer[i], lows[i]),
                        p3(outer[j], lows[j]),
                        p3(outer[j], tops[j]),
                        p3(outer[i], tops[i]),
                    );
                }
            }
            // sloped top: earcut in 2D, lift each vertex to its own height
            let flat: Vec<f64> = outer.iter().flat_map(|p| [p[0], p[1]]).collect();
            if let Ok(tris) = earcutr::earcut(&flat, &[], 2) {
                for t in tris.chunks(3) {
                    roof.tri(
                        p3(outer[t[0]], tops[t[0]]),
                        p3(outer[t[1]], tops[t[1]]),
                        p3(outer[t[2]], tops[t[2]]),
                    );
                    if sheet {
                        wall.tri(
                            p3(outer[t[0]], lows[t[0]]),
                            p3(outer[t[2]], lows[t[2]]),
                            p3(outer[t[1]], lows[t[1]]),
                        );
                    }
                }
            }
        }
        _ => {
            walls(outer, s.min_z, &vec![z; n], wall);
            for h in s.holes {
                walls(h, s.min_z, &vec![z; h.len()], wall);
            }
            match used {
                RoofShape::Flat => {
                    flat_top(outer, s.holes, z, roof);
                }
                RoofShape::Gabled => gabled(orient_quad(outer, s.across), z, s.roof_h, roof, wall),
                RoofShape::Hipped | RoofShape::Pyramidal if s.eaves > 0.01 => {
                    // continue the roof planes down past the walls to the eaves line
                    let (short, _) = short_long(outer);
                    let pitch = s.roof_h / (short / 2.0).max(0.5);
                    let from = s.eaves_from.clamp(0.0, s.eaves);
                    let ring = offset_ring(outer, s.eaves);
                    let ze = z - (s.eaves - from) * pitch;
                    let rise = s.roof_h + s.eaves * pitch;
                    if used == RoofShape::Hipped {
                        hipped(orient_quad(&ring, s.across), ze, rise, roof);
                    } else {
                        profile_roof(&ring, centroid(outer), ze, rise, PYRAMID, roof);
                    }
                    soffit(outer, &ring, ze, roof);
                }
                RoofShape::Hipped => hipped(orient_quad(outer, s.across), z, s.roof_h, roof),
                RoofShape::Mansard => {
                    // steep lower band (~70 degrees) holding the attic, then a low hipped top
                    let h1 = (s.roof_h * 0.7).min(3.2);
                    let inset = h1 * 0.36;
                    let inner = offset_ring(outer, -inset);
                    for i in 0..4 {
                        let j = (i + 1) % 4;
                        roof.quad(
                            p3(outer[i], z),
                            p3(outer[j], z),
                            p3(inner[j], z + h1),
                            p3(inner[i], z + h1),
                        );
                    }
                    hipped(orient_quad(&inner, s.across), z + h1, s.roof_h - h1, roof);
                }
                RoofShape::Pyramidal | RoofShape::Cone => {
                    profile_roof(outer, centroid(outer), z, s.roof_h, PYRAMID, roof)
                }
                RoofShape::Dome => {
                    profile_roof(outer, centroid(outer), z, s.roof_h, &dome_profile(6), roof)
                }
                RoofShape::Onion => profile_roof(outer, centroid(outer), z, s.roof_h, ONION, roof),
                RoofShape::Skillion => unreachable!(),
            }
        }
    }
    used
}

pub fn face(m: &mut Mesh, q: &[[f64; 3]], want: [f64; 3]) {
    let v = |p: [f64; 3]| [p[0] as f32, p[1] as f32, p[2] as f32];
    let nn = crate::mesh::normal(v(q[0]), v(q[1]), v(q[2]));
    let ok = (nn[0] as f64) * want[0] + (nn[1] as f64) * want[1] + (nn[2] as f64) * want[2] >= 0.0;
    match (q.len(), ok) {
        (3, true) => m.tri(v(q[0]), v(q[1]), v(q[2])),
        (3, false) => m.tri(v(q[2]), v(q[1]), v(q[0])),
        (_, true) => m.quad(v(q[0]), v(q[1]), v(q[2]), v(q[3])),
        (_, false) => m.quad(v(q[3]), v(q[2]), v(q[1]), v(q[0])),
    }
}

/// Where a line `s = const` (in the frame origin + s*u + t*v) crosses the ring: the longest
/// inside interval of t.
fn cross_section(ring: &[P2], o: P2, u: P2, v: P2, s: f64) -> Option<(f64, f64)> {
    let st = |p: P2| {
        let d = sub(p, o);
        (d[0] * u[0] + d[1] * u[1], d[0] * v[0] + d[1] * v[1])
    };
    let mut ts = Vec::new();
    for i in 0..ring.len() {
        let (a, b) = (st(ring[i]), st(ring[(i + 1) % ring.len()]));
        if (a.0 > s) != (b.0 > s) {
            ts.push(a.1 + (s - a.0) / (b.0 - a.0) * (b.1 - a.1));
        }
    }
    ts.sort_by(|a, b| a.total_cmp(b));
    (0..ts.len() / 2)
        .map(|k| (ts[2 * k], ts[2 * k + 1]))
        .max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
}

/// Sawtooth (north-light) roof on a flat roof at height `z`: rows of teeth across the
/// building, each a slope rising over `spacing` metres to a vertical glazed face `height`
/// tall. Teeth run along the longest wall's direction and are cut to fit inside the outline.
/// Returns the number of teeth.
pub fn sawtooth_on_top(
    outer: &[P2],
    holes: &[Vec<P2>],
    z: f64,
    spacing: f64,
    height: f64,
    roof: &mut Mesh,
    glass: &mut Mesh,
) -> usize {
    let n = outer.len();
    if n < 3 {
        return 0;
    }
    let i = (0..n)
        .max_by(|&a, &b| {
            len(sub(outer[(a + 1) % n], outer[a]))
                .total_cmp(&len(sub(outer[(b + 1) % n], outer[b])))
        })
        .unwrap_or(0);
    let e = sub(outer[(i + 1) % n], outer[i]);
    let l = len(e).max(1e-9);
    // teeth step across the long wall (s along v), each tooth runs the length of it (t along u)
    let u = [e[0] / l, e[1] / l];
    let v = [-u[1], u[0]];
    let o = outer[0];
    let proj = |p: P2| {
        let d = sub(p, o);
        d[0] * v[0] + d[1] * v[1]
    };
    let (smin, smax) = outer
        .iter()
        .map(|p| proj(*p))
        .fold((f64::MAX, f64::MIN), |a, x| (a.0.min(x), a.1.max(x)));
    let count = ((smax - smin - 1.0) / spacing).floor();
    if count < 2.0 {
        return 0;
    }
    let s0 = smin + (smax - smin - count * spacing) / 2.0;
    let p = |s: f64, t: f64, zz: f64| [o[0] + v[0] * s + u[0] * t, o[1] + v[1] * s + u[1] * t, zz];
    let mut teeth = 0;
    for k in 0..count as usize {
        let (sa, sb) = (s0 + k as f64 * spacing, s0 + (k + 1) as f64 * spacing);
        let mut iv = (f64::MIN, f64::MAX);
        for s in [sa + 0.2, (sa + sb) / 2.0, sb - 0.2] {
            match cross_section(outer, o, v, u, s) {
                Some(c) => iv = (iv.0.max(c.0), iv.1.min(c.1)),
                None => iv = (1.0, 0.0),
            }
        }
        let (t0, t1) = (iv.0 + 0.6, iv.1 - 0.6);
        if t1 - t0 < 4.0 {
            continue;
        }
        let corners = [p(sa, t0, z), p(sb, t0, z), p(sb, t1, z), p(sa, t1, z)];
        if holes.iter().any(|h| {
            h.iter().any(|q| {
                let d = sub(*q, o);
                let (s, t) = (d[0] * v[0] + d[1] * v[1], d[0] * u[0] + d[1] * u[1]);
                s > sa - 0.5 && s < sb + 0.5 && t > t0 - 0.5 && t < t1 + 0.5
            })
        }) {
            continue;
        }
        let zt = z + height;
        let up_s = [-v[0] * height, -v[1] * height, spacing]; // slope normal points up and back
        face(
            roof,
            &[corners[0], corners[3], p(sb, t1, zt), p(sb, t0, zt)],
            up_s,
        );
        face(
            glass,
            &[corners[1], corners[2], p(sb, t1, zt), p(sb, t0, zt)],
            [v[0], v[1], 0.0],
        );
        face(
            roof,
            &[corners[0], corners[1], p(sb, t0, zt)],
            [-u[0], -u[1], 0.0],
        );
        face(
            roof,
            &[corners[3], corners[2], p(sb, t1, zt)],
            [u[0], u[1], 0.0],
        );
        teeth += 1;
    }
    teeth
}

/// A dome standing on a flat roof (used for mosques whose OSM data has no parts).
pub fn dome_on_top(centre: P2, r: f64, z: f64, roof: &mut Mesh) {
    let ring = circle(centre, r, 20);
    // short drum, then the dome
    walls(&ring, z, &vec![z + r * 0.25; ring.len()], roof);
    profile_roof(&ring, centre, z + r * 0.25, r, &dome_profile(6), roof);
}

#[cfg(test)]
mod tests {

    #[test]
    fn grandstand_rows_rise_away_from_the_front() {
        // 30 m wide, 10 m deep; front wall along y = 0 (edge 0, pitch to the south)
        let r = vec![[0.0, 0.0], [30.0, 0.0], [30.0, 10.0], [0.0, 10.0]];
        let mut m = Mesh::default();
        let rows = grandstand(&r, 0, 0.0, 0.8, 8.0, &mut m);
        assert_eq!(rows, 11);
        // the top of each row, by its distance from the front
        let mut tops: Vec<(i64, i64)> = m
            .positions
            .iter()
            .filter(|p| p[2] > 0.01)
            .map(|p| ((p[1] * 10.0).round() as i64, (p[2] * 100.0).round() as i64))
            .collect();
        tops.sort();
        let front = tops.iter().filter(|t| t.0 == 0).map(|t| t.1).max().unwrap();
        let back = tops
            .iter()
            .filter(|t| t.0 == 100)
            .map(|t| t.1)
            .max()
            .unwrap();
        assert!(front < 200 && back == 800, "{front} {back}");
        // too shallow or too low: nothing
        assert_eq!(grandstand(&r, 0, 0.0, 0.8, 1.0, &mut Mesh::default()), 0);
    }

    #[test]
    fn shape_on_matches_what_gets_built() {
        // a chevron (not convex, not right-angled), a convex pentagon, an L, a rectangle
        let chevron = vec![
            [0.0, 0.0],
            [10.0, 4.0],
            [20.0, 0.0],
            [20.0, 8.0],
            [10.0, 12.0],
            [0.0, 8.0],
        ];
        let penta = vec![
            [0.0, 0.0],
            [12.0, 0.0],
            [15.0, 8.0],
            [6.0, 14.0],
            [-3.0, 8.0],
        ];
        let ell = vec![
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 8.0],
            [8.0, 8.0],
            [8.0, 20.0],
            [0.0, 20.0],
        ];
        let rect = vec![[0.0, 0.0], [20.0, 0.0], [20.0, 10.0], [0.0, 10.0]];
        let g = RoofShape::Gabled;
        // hips on every outline, a court in it or not; gables where all walls are square
        let court = [vec![[8.0, 4.0], [8.0, 6.0], [12.0, 6.0], [12.0, 4.0]]];
        assert_eq!(shape_on(&chevron, &[], g, 4.0), RoofShape::Hipped);
        assert_eq!(shape_on(&penta, &[], g, 4.0), RoofShape::Hipped);
        assert_eq!(
            shape_on(&penta, &[], RoofShape::Mansard, 4.0),
            RoofShape::Hipped
        );
        assert_eq!(shape_on(&ell, &[], g, 4.0), RoofShape::Gabled);
        assert_eq!(shape_on(&rect, &[], g, 4.0), RoofShape::Gabled);
        assert_eq!(shape_on(&rect, &court, g, 4.0), RoofShape::Hipped);
        assert_eq!(shape_on(&rect, &[], g, 0.0), RoofShape::Flat);
        // and build_shape reports the same
        for (ring, want) in [(&chevron, RoofShape::Hipped), (&penta, RoofShape::Hipped)] {
            let s = BuildingShape {
                outer: ring,
                holes: &[],
                min_z: 0.0,
                wall_top: 9.0,
                roof: g,
                roof_h: 4.0,
                across: false,
                direction: None,
                eaves: 0.0,
                eaves_from: 0.0,
                sheet: 0.0,
            };
            let (mut w, mut r) = (Mesh::default(), Mesh::default());
            assert_eq!(build_shape(&s, &mut w, &mut r), want);
        }
    }

    #[test]
    fn parapet_rises_above_the_roof_and_stays_inside() {
        let sq = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 8.0], [0.0, 8.0]];
        let mut m = Mesh::default();
        parapet(&sq, 9.0, 0.8, 0.22, &mut m);
        assert_eq!(m.indices.len(), 4 * 3 * 6);
        for p in &m.positions {
            assert!((9.0..=9.8001).contains(&(p[2] as f64)));
            assert!(p[0] >= -1e-4 && p[0] <= 10.0001 && p[1] >= -1e-4 && p[1] <= 8.0001);
        }
        let (c, d) = deepest_point(&sq, &[]).unwrap();
        assert!(
            (c[0] - 5.0).abs() < 1.0 && (c[1] - 4.0).abs() < 1.0 && d > 3.0,
            "{c:?} {d}"
        );
        assert!((c[0] - 5.0).abs() < 1.0 && (c[1] - 4.0).abs() < 1.0 && d > 3.0);
    }

    use super::*;

    #[test]
    fn mansard_has_a_steep_band_and_a_low_top() {
        let (used, _, roof) = run(RoofShape::Mansard, &rect(16.0, 12.0));
        assert_eq!(used, RoofShape::Mansard);
        let top = roof.bounds().unwrap().1[2];
        assert!(top > 6.0 + 3.0 && top < 6.0 + 5.6, "{top}");
        // every roof face looks up and out
        for n in roof.normals.iter() {
            assert!(n[2] > 0.0, "{n:?}");
        }
        // too narrow or not four-sided: hipped instead
        assert_eq!(
            run(RoofShape::Mansard, &rect(8.0, 5.0)).0,
            RoofShape::Hipped
        );
    }

    #[test]
    fn l_shapes_get_a_cross_roof() {
        let l = vec![
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 8.0],
            [8.0, 8.0],
            [8.0, 18.0],
            [0.0, 18.0],
        ];
        let rects = orthogonal_rects(&l).unwrap();
        assert_eq!(rects.len(), 2);
        let area: f64 = rects.iter().map(|r| mesh::signed_area(r)).sum();
        assert!(area > 20.0 * 8.0 + 8.0 * 10.0 - 1.0); // covers the L (overlap allowed)
        let (used, wall, roof) = run(RoofShape::Hipped, &l);
        assert_eq!(used, RoofShape::Hipped);
        let rb = roof.bounds().unwrap();
        assert!(rb.1[2] > 7.0); // ridge above the walls
        assert!(wall.bounds().unwrap().1[2] <= 6.0 + 1e-3);
        // not right-angled: no rectangles
        assert!(
            orthogonal_rects(&[[0.0, 0.0], [10.0, 0.0], [13.0, 9.0], [5.0, 4.0], [0.0, 8.0]])
                .is_none()
        );
    }

    fn rect(w: f64, d: f64) -> Vec<P2> {
        vec![[0.0, 0.0], [w, 0.0], [w, d], [0.0, d]]
    }

    fn run(shape: RoofShape, ring: &[P2]) -> (RoofShape, Mesh, Mesh) {
        let (mut wall, mut roof) = (Mesh::default(), Mesh::default());
        let s = BuildingShape {
            eaves: 0.0,
            eaves_from: 0.0,
            sheet: 0.0,
            outer: ring,
            holes: &[],
            min_z: 0.0,
            wall_top: 6.0,
            roof: shape,
            roof_h: default_roof_height(shape, ring),
            across: false,
            direction: None,
        };
        let used = build_shape(&s, &mut wall, &mut roof);
        (used, wall, roof)
    }

    #[test]
    fn gabled_ridge_runs_along_long_side() {
        let (used, _, roof) = run(RoofShape::Gabled, &rect(12.0, 8.0));
        assert_eq!(used, RoofShape::Gabled);
        let (lo, hi) = roof.bounds().unwrap();
        // roof height ~ 8 * 0.29 = 2.32 above 6 m
        assert!((hi[2] - (6.0 + 2.32)).abs() < 0.01, "{}", hi[2]);
        // ridge points lie on y = 4 (middle of the short side)
        let ridge: Vec<_> = roof
            .positions
            .iter()
            .filter(|p| (p[2] - hi[2]).abs() < 1e-4)
            .collect();
        assert!(ridge.iter().all(|p| (p[1] - 4.0).abs() < 1e-4));
        assert_eq!(lo[2], 6.0);
    }

    #[test]
    fn hipped_ridge_is_shortened() {
        let (used, _, roof) = run(RoofShape::Hipped, &rect(12.0, 8.0));
        assert_eq!(used, RoofShape::Hipped);
        let top = roof.bounds().unwrap().1[2];
        let xs: Vec<f32> = roof
            .positions
            .iter()
            .filter(|p| (p[2] - top).abs() < 1e-4)
            .map(|p| p[0])
            .collect();
        let (mn, mx) = xs
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        assert!(
            (mn - 4.0).abs() < 1e-3 && (mx - 8.0).abs() < 1e-3,
            "{mn} {mx}"
        );
    }

    #[test]
    fn a_crooked_house_gets_a_hipped_roof_of_the_height_asked_for() {
        let l = vec![
            [0.0, 0.0],
            [12.0, 0.0],
            [12.0, 8.0],
            [6.0, 5.0],
            [3.0, 14.0],
            [0.0, 14.0],
        ];
        let (used, _, roof) = run(RoofShape::Hipped, &l);
        assert_eq!(used, RoofShape::Hipped);
        assert!(
            roof.normals.iter().all(|n| n[2] > 0.1),
            "all of it faces up"
        );
        // it covers the house, and no more
        let flat = crate::contour::area(&roof);
        assert!((flat - mesh::signed_area(&l)).abs() < 0.05, "{flat}");
    }

    #[test]
    fn dome_and_cone_on_round_footprint() {
        let c = circle([0.0, 0.0], 5.0, 24);
        assert_eq!(run(RoofShape::Dome, &c).0, RoofShape::Dome);
        let (_, _, cone) = run(RoofShape::Cone, &c);
        assert!(cone.bounds().unwrap().1[2] > 6.0 + 10.0);
    }

    #[test]
    fn simplify_removes_collinear_points() {
        let r = vec![[0.0, 0.0], [5.0, 0.0], [10.0, 0.0], [10.0, 8.0], [0.0, 8.0]];
        assert_eq!(simplify(&r).len(), 4);
    }

    #[test]
    fn sawtooth_fits_a_shed() {
        let (mut r, mut g) = (Mesh::default(), Mesh::default());
        let teeth = sawtooth_on_top(&rect(40.0, 24.0), &[], 6.0, 6.0, 1.8, &mut r, &mut g);
        assert_eq!(teeth, 3); // across the 24 m side: 3 teeth of 6 m
        let rb = r.bounds().unwrap();
        assert!((rb.1[2] - 7.8).abs() < 1e-3 && rb.0[2] >= 6.0 - 1e-3);
        assert!(
            rb.0[0] >= -1e-3
                && rb.1[0] <= 40.0 + 1e-3
                && rb.0[1] >= -1e-3
                && rb.1[1] <= 24.0 + 1e-3
        );
        assert_eq!(g.tri_count(), 6);
        assert_eq!(
            sawtooth_on_top(&rect(8.0, 6.0), &[], 6.0, 6.0, 1.8, &mut r, &mut g),
            0
        );
    }

    #[test]
    fn skillion_has_sloped_walls() {
        let (used, wall, roof) = run(RoofShape::Skillion, &rect(10.0, 6.0));
        assert_eq!(used, RoofShape::Skillion);
        let rb = roof.bounds().unwrap();
        assert!(rb.1[2] > rb.0[2] + 0.5);
        assert!(wall.bounds().unwrap().1[2] > 6.0);
    }

    #[test]
    fn a_sheet_is_open_below() {
        let r = rect(10.0, 6.0);
        let shape = |sheet| BuildingShape {
            outer: &r,
            holes: &[],
            min_z: 4.0,
            wall_top: 4.05,
            roof: RoofShape::Skillion,
            roof_h: 20.0,
            across: false,
            direction: Some(90.0),
            eaves: 0.0,
            eaves_from: 0.0,
            sheet,
        };
        let (mut w, mut top) = (Mesh::default(), Mesh::default());
        build_shape(&shape(0.5), &mut w, &mut top);
        // at the high edge the lowest point of the sheet is far above its lower edge
        let hi = top.bounds().unwrap().1;
        assert!((hi[2] - 24.05).abs() < 1e-3);
        let west: Vec<f32> = w
            .positions
            .iter()
            .filter(|p| (p[0] - top.bounds().unwrap().0[0]).abs() < 1e-3)
            .map(|p| p[2])
            .collect();
        assert!(west.iter().all(|z| *z > 22.0), "{west:?}");
        // solid: that wall goes down to the lower edge
        let (mut w, mut top) = (Mesh::default(), Mesh::default());
        build_shape(&shape(0.0), &mut w, &mut top);
        assert!((w.bounds().unwrap().0[2] - 4.0).abs() < 1e-3);
        assert_eq!(w.tri_count(), 8);
    }

    #[test]
    fn an_underside_faces_down() {
        let mut m = Mesh::default();
        flat_under(&rect(4.0, 3.0), &[], 5.0, &mut m);
        assert_eq!(m.tri_count(), 2);
        assert!(m.normals.iter().all(|n| n[2] == -1.0));
        let p = |k: usize| m.positions[m.indices[k] as usize];
        let (a, b, c) = (p(0), p(1), p(2));
        let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        assert!(cross < 0.0);
    }
}
