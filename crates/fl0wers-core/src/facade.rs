//! Rule-based facades: windows per storey, sills, an entrance door, shop fronts and
//! railed balconies. OSM almost never maps these, so they are generated from the
//! footprint, the storey count and the building type, deterministically per building.
//!
//! Walls that touch a neighbouring building (party walls) are left blind.

use crate::mesh::{self, Mesh};
use crate::roof::P2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FacadeKind {
    /// Plain windows on every storey.
    Generic,
    /// Homes and apartments: windows, a door, balconies when `balconies` is set.
    Residential { balconies: bool },
    /// Ground floor of shop windows, homes or offices above.
    Shopfront,
    /// Mosques and other places of worship: no storeys, balconies or shop fronts. Tall
    /// windows with pointed (Ottoman) arches in a lower row, a smaller arched upper row on
    /// tall walls, and an arched portal on the main wall.
    Worship,
}

/// A window pane with a pointed arch on top: rectangle `z0..z1`, arch rising `rise` above it.
#[allow(clippy::too_many_arguments)]
fn arched_pane(
    m: &mut Mesh,
    base: P2,
    u: P2,
    n: P2,
    s: f64,
    hw: f64,
    z0: f64,
    z1: f64,
    rise: f64,
    off: f64,
) {
    pane(m, base, u, n, s, hw, z0, z1, off);
    // pointed arch: two circular arcs meeting at the apex, as a triangle fan from the springing line
    let want = [n[0], n[1], 0.0];
    let k = 8;
    let apex = at(base, u, n, s, off, z1 + rise);
    let mut prev = at(base, u, n, s - hw, off, z1);
    for j in 1..=k {
        let t = j as f64 / k as f64;
        // left half: from the left springing point up to the apex along a curve bulging outwards
        let ang = t * std::f64::consts::FRAC_PI_2;
        let x = s - hw + hw * (1.0 - ang.cos()).min(1.0);
        let z = z1 + rise * ang.sin();
        let cur = if j == k {
            apex
        } else {
            at(base, u, n, x, off, z)
        };
        tri_facing(m, [at(base, u, n, s, off, z1), prev, cur], want);
        prev = cur;
    }
    let mut prev = apex;
    for j in (0..k).rev() {
        let t = j as f64 / k as f64;
        let ang = t * std::f64::consts::FRAC_PI_2;
        let x = s + hw - hw * (1.0 - ang.cos()).min(1.0);
        let z = z1 + rise * ang.sin();
        let cur = at(base, u, n, x, off, z);
        tri_facing(m, [at(base, u, n, s, off, z1), prev, cur], want);
        prev = cur;
    }
}

fn tri_facing(m: &mut Mesh, t: [V3; 3], want: [f64; 3]) {
    let nn = mesh::normal(t[0], t[1], t[2]);
    if (nn[0] as f64) * want[0] + (nn[1] as f64) * want[1] + (nn[2] as f64) * want[2] >= 0.0 {
        m.tri(t[0], t[1], t[2]);
    } else {
        m.tri(t[2], t[1], t[0]);
    }
}

#[derive(Debug, Default)]
pub struct FacadeMeshes {
    pub glass: Mesh,
    pub frame: Mesh,
    pub slab: Mesh,
    pub door: Mesh,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct FacadeStats {
    pub windows: usize,
    pub balconies: usize,
    pub balconies_from_photo: usize,
    pub doors: usize,
    pub shop_windows: usize,
    pub blind_walls: usize,
    pub walls_from_photo: usize,
    pub windows_from_photo: usize,
}

/// How much facade geometry to emit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    /// Panes, sills, awnings, railed balconies.
    Full,
    /// Panes and balcony slabs only (about a third of the triangles).
    Low,
}

/// Facade observed in a street photo: storeys (window centre height) and window
/// positions as fractions along the wall (0 = wall start, 1 = wall end).
#[derive(Debug, Clone)]
pub struct EdgeEvidence {
    pub storeys: Vec<(f64, Vec<f64>)>,
    pub win_w: f64,
    pub win_h: f64,
    pub shopfront: bool,
    /// Use the positions as they are (true positions) instead of centring the run.
    pub anchored: bool,
    pub balconies: Vec<EdgeBalcony>,
    /// Facade relief on this edge: (u0, u1, z0, z1, depth), u as fractions along the edge.
    pub relief: Vec<(f64, f64, f64, f64, f64)>,
}

/// Blocks to add in front of a wall of length `l` for its photo relief, as
/// (s0, s1, z0, z1, depth) in metres. Protrusions are built as they are. A set-back part
/// cannot be carved out of the extruded footprint, so the rest of the wall in the same
/// height band is brought forward instead (same step, the wall face moves by `depth`).
pub fn relief_blocks(ev: &EdgeEvidence, l: f64) -> Vec<(f64, f64, f64, f64, f64)> {
    let mut out = Vec::new();
    for &(u0, u1, z0, z1, d) in &ev.relief {
        if d > 0.0 {
            out.push((u0 * l, u1 * l, z0, z1, d));
        } else {
            let (a, b) = (u0 * l, u1 * l);
            if a > 1.0 {
                out.push((0.0, a, z0, z1, -d));
            }
            if l - b > 1.0 {
                out.push((b, l, z0, z1, -d));
            }
        }
    }
    out
}

/// Add the relief blocks of one wall (edge `i` of `ring`) to `m` (walls material).
pub fn build_relief(
    ring: &[P2],
    i: usize,
    ev: &EdgeEvidence,
    min_z: f64,
    wall_top: f64,
    m: &mut Mesh,
) -> usize {
    let (u, n, l) = outward(ring, i);
    let base = ring[i];
    let mut k = 0;
    for (s0, s1, z0, z1, d) in relief_blocks(ev, l) {
        let (z0, z1) = (z0.max(min_z), z1.min(wall_top));
        if z1 - z0 < 0.5 || s1 - s0 < 0.5 {
            continue;
        }
        let faces = FRONT | TOP | SIDES | if z0 > min_z + 0.05 { BOTTOM } else { 0 };
        wall_box(
            m,
            base,
            u,
            n,
            (s0 + s1) / 2.0,
            (s1 - s0) / 2.0,
            0.0,
            d,
            z0,
            z1,
            faces,
        );
        k += 1;
    }
    k
}

/// Unit direction, outward normal (right of the edge) and length of edge `i`.
fn outward(r: &[P2], i: usize) -> (P2, P2, f64) {
    let (a, b) = (r[i], r[(i + 1) % r.len()]);
    let l = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2))
        .sqrt()
        .max(1e-9);
    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    (u, [u[1], -u[0]], l)
}

fn relief_at(blocks: &[(f64, f64, f64, f64, f64)], s: f64, z: f64) -> f64 {
    blocks
        .iter()
        .filter(|b| s >= b.0 && s <= b.1 && z >= b.2 && z <= b.3)
        .map(|b| b.4)
        .fold(0.0, f64::max)
}

/// Photo balcony on an edge: `u` is the fraction along the edge.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeBalcony {
    pub u: f64,
    pub z: f64,
    pub w: f64,
    pub depth: f64,
    pub glazed: bool,
}

pub struct FacadeInput<'a> {
    /// Outer rings counter-clockwise, courtyard rings clockwise (outside is on the right).
    pub rings: &'a [&'a [P2]],
    pub min_z: f64,
    pub wall_top: f64,
    pub level_height: f64,
    pub kind: FacadeKind,
    pub seed: u64,
    pub detail: Detail,
    /// Photo evidence per outer-ring edge (same indexing as `rings[0]`), if any.
    pub evidence: &'a [Option<EdgeEvidence>],
}

/// Small deterministic generator (SplitMix64).
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed ^ 0x9E37_79B9_7F4A_7C15)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Stable seed from a footprint (does not depend on file order).
pub fn seed_of(ring: &[P2]) -> u64 {
    let c = ring
        .iter()
        .fold([0.0, 0.0], |a, p| [a[0] + p[0], a[1] + p[1]]);
    let x = (c[0] / ring.len() as f64 * 10.0).round() as i64 as u64;
    let y = (c[1] / ring.len() as f64 * 10.0).round() as i64 as u64;
    x.wrapping_mul(0x100_0000_01B3) ^ y.rotate_left(29) ^ (ring.len() as u64).rotate_left(51)
}

type V3 = [f32; 3];

fn at(base: P2, u: P2, n: P2, s: f64, t: f64, z: f64) -> V3 {
    [
        (base[0] + u[0] * s + n[0] * t) as f32,
        (base[1] + u[1] * s + n[1] * t) as f32,
        z as f32,
    ]
}

/// Quad whose normal is flipped, if needed, to face `want`.
fn quad_facing(m: &mut Mesh, q: [V3; 4], want: [f64; 3]) {
    let nn = mesh::normal(q[0], q[1], q[2]);
    if (nn[0] as f64) * want[0] + (nn[1] as f64) * want[1] + (nn[2] as f64) * want[2] >= 0.0 {
        m.quad(q[0], q[1], q[2], q[3]);
    } else {
        m.quad(q[3], q[2], q[1], q[0]);
    }
}

const FRONT: u8 = 1;
const TOP: u8 = 2;
const BOTTOM: u8 = 4;
const SIDES: u8 = 8;

/// An oriented box: centred at `s` along the wall, from `t0` to `t1` out from it,
/// from `z0` to `z1`. Draws only the faces in `faces` (never the one against the wall),
/// so hidden faces cost nothing.
#[allow(clippy::too_many_arguments)]
fn wall_box(
    m: &mut Mesh,
    base: P2,
    u: P2,
    n: P2,
    s: f64,
    half_w: f64,
    t0: f64,
    t1: f64,
    z0: f64,
    z1: f64,
    faces: u8,
) {
    let (s0, s1) = (s - half_w, s + half_w);
    let p = |s, t, z| at(base, u, n, s, t, z);
    let nu = [u[0], u[1], 0.0];
    let nn = [n[0], n[1], 0.0];
    if faces & FRONT != 0 {
        quad_facing(
            m,
            [p(s0, t1, z0), p(s1, t1, z0), p(s1, t1, z1), p(s0, t1, z1)],
            nn,
        );
    }
    if faces & TOP != 0 {
        quad_facing(
            m,
            [p(s0, t0, z1), p(s1, t0, z1), p(s1, t1, z1), p(s0, t1, z1)],
            [0.0, 0.0, 1.0],
        );
    }
    if faces & BOTTOM != 0 {
        quad_facing(
            m,
            [p(s0, t0, z0), p(s1, t0, z0), p(s1, t1, z0), p(s0, t1, z0)],
            [0.0, 0.0, -1.0],
        );
    }
    if faces & SIDES != 0 {
        quad_facing(
            m,
            [p(s1, t0, z0), p(s1, t1, z0), p(s1, t1, z1), p(s1, t0, z1)],
            nu,
        );
        quad_facing(
            m,
            [p(s0, t0, z0), p(s0, t1, z0), p(s0, t1, z1), p(s0, t0, z1)],
            [-nu[0], -nu[1], 0.0],
        );
    }
}

/// A flat pane just outside the wall.
#[allow(clippy::too_many_arguments)]
fn pane(m: &mut Mesh, base: P2, u: P2, n: P2, s: f64, half_w: f64, z0: f64, z1: f64, off: f64) {
    let q = [
        at(base, u, n, s - half_w, off, z0),
        at(base, u, n, s + half_w, off, z0),
        at(base, u, n, s + half_w, off, z1),
        at(base, u, n, s - half_w, off, z1),
    ];
    quad_facing(m, q, [n[0], n[1], 0.0]);
}

/// A balcony side railing: one quad on the outer side of the balcony.
#[allow(clippy::too_many_arguments)]
fn side_rail(m: &mut Mesh, base: P2, u: P2, n: P2, s: f64, depth: f64, fz: f64, plus: bool) {
    let q = [
        at(base, u, n, s, 0.0, fz),
        at(base, u, n, s, depth, fz),
        at(base, u, n, s, depth, fz + 1.0),
        at(base, u, n, s, 0.0, fz + 1.0),
    ];
    let w = if plus {
        [u[0], u[1], 0.0]
    } else {
        [-u[0], -u[1], 0.0]
    };
    quad_facing(m, q, w);
}

/// Generate facade details for one building. `blocked(p)` tells whether a point just
/// outside a wall lies inside another building (then the wall is a party wall).
pub fn build_facade(
    inp: &FacadeInput,
    blocked: &dyn Fn(P2) -> bool,
    out: &mut FacadeMeshes,
) -> FacadeStats {
    let mut st = FacadeStats::default();
    let lh = inp.level_height.max(2.4);
    let height = inp.wall_top - inp.min_z;
    if height < 2.4 {
        return st;
    }
    let storeys = ((height + 0.3) / lh).floor().max(1.0) as usize;
    let mut rng = Rng::new(inp.seed);

    // Longest street-facing wall of the outer ring gets the entrance and the balconies.
    let outer = inp.rings[0];
    let seg_len = |r: &[P2], i: usize| {
        let (a, b) = (r[i], r[(i + 1) % r.len()]);
        ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt()
    };
    let is_blind = |r: &[P2], i: usize| -> bool {
        let (_, n, l) = outward(r, i);
        let a = r[i];
        let u = outward(r, i).0;
        // probe three points along the wall, 0.6 m outside
        [0.2, 0.5, 0.8]
            .iter()
            .filter(|f| {
                let s = l * **f;
                blocked([a[0] + u[0] * s + n[0] * 0.6, a[1] + u[1] * s + n[1] * 0.6])
            })
            .count()
            >= 2
    };
    let open_walls: Vec<usize> = (0..outer.len()).filter(|&i| !is_blind(outer, i)).collect();
    let main_wall = open_walls
        .iter()
        .copied()
        .max_by(|&a, &b| seg_len(outer, a).total_cmp(&seg_len(outer, b)));
    let balcony_wall_2 = main_wall.and_then(|m| {
        // the open wall facing most opposite to the main one
        let (_, nm, _) = outward(outer, m);
        open_walls
            .iter()
            .copied()
            .filter(|&i| i != m && seg_len(outer, i) > 6.0)
            .min_by(|&a, &b| {
                let (_, na, _) = outward(outer, a);
                let (_, nb, _) = outward(outer, b);
                (na[0] * nm[0] + na[1] * nm[1]).total_cmp(&(nb[0] * nm[0] + nb[1] * nm[1]))
            })
            .filter(|&i| {
                let (_, ni, _) = outward(outer, i);
                ni[0] * nm[0] + ni[1] * nm[1] < -0.5
            })
    });
    let full = inp.detail == Detail::Full;
    let balcony_style = rng.unit(); // per building: every bay vs alternate bays
    let spacing = 2.6 + rng.unit() * 0.9;

    for (ri, ring) in inp.rings.iter().enumerate() {
        for i in 0..ring.len() {
            let (u, n, l) = outward(ring, i);
            if l < 2.2 {
                continue;
            }
            if ri == 0 && is_blind(ring, i) {
                st.blind_walls += 1;
                continue;
            }
            let base = ring[i];
            if ri == 0 {
                if let Some(Some(ev)) = inp.evidence.get(i) {
                    st.walls_from_photo += 1;
                    let blocks = relief_blocks(ev, l);
                    let hw = (ev.win_w / 2.0).clamp(0.3, 1.5);
                    let hh = (ev.win_h / 2.0).clamp(0.4, 1.4);
                    // Unanchored photo positions carry a few metres of GPS error, so keep the
                    // observed count, spacing and sizes but centre the window run on this wall.
                    // Anchored ones were measured on the real wall plane and agree across
                    // photos: they are used where they are.
                    for (zc, us) in &ev.storeys {
                        let (z0, z1) = (
                            (zc - hh).max(inp.min_z + 0.3),
                            (zc + hh).min(inp.wall_top - 0.15),
                        );
                        if z1 - z0 < 0.4 || us.is_empty() {
                            continue;
                        }
                        let raw: Vec<f64> = us.iter().map(|u0| u0 * l).collect();
                        let (lo, hi) = raw
                            .iter()
                            .fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
                        let room = (l - 2.0 * (hw + 0.3)).max(0.0);
                        let squeeze = if hi - lo > room && hi - lo > 1e-9 {
                            room / (hi - lo)
                        } else {
                            1.0
                        };
                        let mid = (lo + hi) / 2.0;
                        for &r in &raw {
                            let s = if ev.anchored {
                                r
                            } else {
                                l / 2.0 + (r - mid) * squeeze
                            };
                            if s - hw < 0.05 || s + hw > l - 0.05 {
                                continue;
                            }
                            // windows on a projecting part sit on its front face
                            let dz = relief_at(&blocks, s, (z0 + z1) / 2.0);
                            pane(&mut out.glass, base, u, n, s, hw, z0, z1, 0.04 + dz);
                            if full {
                                wall_box(
                                    &mut out.frame,
                                    base,
                                    u,
                                    n,
                                    s,
                                    hw + 0.08,
                                    dz,
                                    dz + 0.12,
                                    z0 - 0.08,
                                    z0,
                                    FRONT | TOP,
                                );
                            }
                            st.windows_from_photo += 1;
                        }
                    }
                    for b in &ev.balconies {
                        let (s, bhw, fz) = (
                            b.u * l,
                            (b.w / 2.0).min(l / 2.0 - 0.1),
                            b.z.max(inp.min_z + 1.5),
                        );
                        if fz + 1.0 > inp.wall_top || s - bhw < 0.0 || s + bhw > l {
                            continue;
                        }
                        let dz = relief_at(&blocks, s, fz + 0.5);
                        let d = b.depth;
                        let base = [base[0] + n[0] * dz, base[1] + n[1] * dz];
                        if full {
                            wall_box(
                                &mut out.slab,
                                base,
                                u,
                                n,
                                s,
                                bhw,
                                0.0,
                                d,
                                fz - 0.15,
                                fz,
                                FRONT | TOP | BOTTOM | SIDES,
                            );
                        } else {
                            wall_box(
                                &mut out.slab,
                                base,
                                u,
                                n,
                                s,
                                bhw,
                                0.0,
                                d,
                                fz - 0.15,
                                fz,
                                FRONT | TOP,
                            );
                        }
                        if b.glazed {
                            // glazed-in balcony: parapet plus a glass front up to the slab above
                            let top = (fz + 2.6).min(inp.wall_top - 0.1);
                            if full {
                                wall_box(
                                    &mut out.frame,
                                    base,
                                    u,
                                    n,
                                    s,
                                    bhw,
                                    d - 0.08,
                                    d,
                                    fz,
                                    fz + 0.9,
                                    FRONT | TOP | SIDES,
                                );
                                wall_box(
                                    &mut out.slab,
                                    base,
                                    u,
                                    n,
                                    s,
                                    bhw,
                                    0.0,
                                    d,
                                    top,
                                    top + 0.12,
                                    FRONT | TOP | BOTTOM | SIDES,
                                );
                            }
                            let o = [base[0] + n[0] * (d - 0.04), base[1] + n[1] * (d - 0.04)];
                            pane(
                                &mut out.glass,
                                o,
                                u,
                                n,
                                s,
                                bhw - 0.05,
                                fz + 0.9,
                                top - 0.02,
                                0.0,
                            );
                        } else if full {
                            wall_box(
                                &mut out.frame,
                                base,
                                u,
                                n,
                                s,
                                bhw,
                                d - 0.05,
                                d,
                                fz,
                                fz + 1.0,
                                FRONT | TOP,
                            );
                            side_rail(&mut out.frame, base, u, n, s - bhw, d, fz, false);
                            side_rail(&mut out.frame, base, u, n, s + bhw, d, fz, true);
                        }
                        st.balconies += 1;
                        st.balconies_from_photo += 1;
                    }
                    // ground floor: shop fronts if the photo shows them, else keep the entrance rule
                    if ev.shopfront && inp.min_z < 0.5 {
                        let bays = ((l - 1.0) / 4.0).floor().max(1.0) as usize;
                        let bw = (l - 1.0) / bays as f64;
                        let lowest = ev.storeys.iter().map(|x| x.0).fold(f64::MAX, f64::min);
                        let top = (lowest - hh - 0.4).clamp(2.4, 4.5);
                        for k in 0..bays {
                            let s = 0.5 + (k as f64 + 0.5) * bw;
                            let shw = (bw * 0.42).min(2.2);
                            pane(&mut out.glass, base, u, n, s, shw, 0.35, top - 0.3, 0.04);
                            if full {
                                wall_box(
                                    &mut out.frame,
                                    base,
                                    u,
                                    n,
                                    s,
                                    shw + 0.15,
                                    0.0,
                                    0.35,
                                    top - 0.25,
                                    top - 0.1,
                                    FRONT | TOP | BOTTOM,
                                );
                            }
                            st.shop_windows += 1;
                        }
                    }
                    continue;
                }
            }
            if inp.kind == FacadeKind::Worship {
                // mosque: tall pointed-arch windows, an upper arched row on tall walls, portal on the main wall
                let h = inp.wall_top - inp.min_z;
                let wb = 3.6;
                let margin = 1.0;
                let bays = (((l - 2.0 * margin) / wb).floor() as usize).max(1);
                let bw = (l - 2.0 * margin) / bays as f64;
                let main = ri == 0 && Some(i) == main_wall;
                let portal = bays / 2;
                let low_z0 = inp.min_z + 1.0;
                let low_z1 = (inp.min_z + 3.2).min(inp.wall_top - 1.0);
                for k in 0..bays {
                    let s = margin + (k as f64 + 0.5) * bw;
                    if main && k == portal && inp.min_z < 0.5 && bw >= 2.2 {
                        // arched portal with a stone frame
                        let phw = (bw * 0.4).min(1.3);
                        let ptop = (inp.min_z + 3.0).min(inp.wall_top - 1.2);
                        arched_pane(
                            &mut out.door,
                            base,
                            u,
                            n,
                            s,
                            phw,
                            inp.min_z,
                            ptop,
                            phw * 1.2,
                            0.3,
                        );
                        if full {
                            wall_box(
                                &mut out.slab,
                                base,
                                u,
                                n,
                                s,
                                phw + 0.35,
                                0.0,
                                0.25,
                                inp.min_z,
                                ptop + phw * 1.2 + 0.3,
                                FRONT | TOP | SIDES,
                            );
                        }
                        st.doors += 1;
                        continue;
                    }
                    if low_z1 - low_z0 >= 1.0 {
                        let hw = (bw * 0.2).clamp(0.4, 0.7);
                        arched_pane(
                            &mut out.glass,
                            base,
                            u,
                            n,
                            s,
                            hw,
                            low_z0,
                            low_z1,
                            hw * 1.1,
                            0.04,
                        );
                        if full {
                            wall_box(
                                &mut out.frame,
                                base,
                                u,
                                n,
                                s,
                                hw + 0.1,
                                0.0,
                                0.15,
                                low_z0 - 0.1,
                                low_z0,
                                FRONT | TOP,
                            );
                        }
                        st.windows += 1;
                    }
                    // upper row of smaller arched windows on tall prayer halls
                    if h >= 7.0 {
                        let hw = (bw * 0.14).clamp(0.3, 0.5);
                        let z0 = inp.min_z + 4.6;
                        let z1 = (z0 + 1.4).min(inp.wall_top - hw * 1.1 - 0.5);
                        if z1 - z0 >= 0.6 {
                            arched_pane(&mut out.glass, base, u, n, s, hw, z0, z1, hw * 1.1, 0.04);
                            st.windows += 1;
                        }
                    }
                }
                continue;
            }
            let margin = if l > 5.0 { 0.9 } else { 0.4 };
            let bays = (((l - 2.0 * margin) / spacing).floor() as usize).max(1);
            let bw = (l - 2.0 * margin) / bays as f64;
            let main = ri == 0 && Some(i) == main_wall;
            let balcony_wall = ri == 0 && (main || Some(i) == balcony_wall_2);
            let door_bay = bays / 2;

            for f in 0..storeys {
                let fz = inp.min_z + f as f64 * lh;
                let top = (fz + lh).min(inp.wall_top);
                if top - fz < 2.2 {
                    continue;
                }
                let ground = f == 0 && inp.min_z < 0.5;
                for k in 0..bays {
                    let s = margin + (k as f64 + 0.5) * bw;
                    if ground && inp.kind == FacadeKind::Shopfront && ri == 0 {
                        let hw = (bw * 0.42).min(2.2);
                        pane(
                            &mut out.glass,
                            base,
                            u,
                            n,
                            s,
                            hw,
                            fz + 0.35,
                            (fz + 2.7).min(top - 0.25),
                            0.04,
                        );
                        if full {
                            wall_box(
                                &mut out.frame,
                                base,
                                u,
                                n,
                                s,
                                hw + 0.15,
                                0.0,
                                0.35,
                                (fz + 2.75).min(top - 0.2),
                                (fz + 2.9).min(top - 0.05),
                                FRONT | TOP | BOTTOM,
                            );
                        }
                        st.shop_windows += 1;
                        continue;
                    }
                    if ground && main && k == door_bay {
                        pane(&mut out.door, base, u, n, s, 0.55, fz, fz + 2.2, 0.05);
                        if full {
                            wall_box(
                                &mut out.frame,
                                base,
                                u,
                                n,
                                s,
                                0.9,
                                0.0,
                                0.9,
                                fz + 2.45,
                                fz + 2.6,
                                FRONT | TOP | BOTTOM,
                            ); // canopy
                        }
                        st.doors += 1;
                        continue;
                    }
                    let balcony = !ground
                        && balcony_wall
                        && matches!(inp.kind, FacadeKind::Residential { balconies: true })
                        && bw >= 2.2
                        && (balcony_style > 0.5 || k % 2 == 0);
                    let hw = (bw * 0.3).clamp(0.4, 0.7);
                    if balcony {
                        let bhw = (bw * 0.46).min(1.6);
                        let depth = 1.2;
                        // slab, front railing, side railings
                        if full {
                            wall_box(
                                &mut out.slab,
                                base,
                                u,
                                n,
                                s,
                                bhw,
                                0.0,
                                depth,
                                fz - 0.15,
                                fz,
                                FRONT | TOP | BOTTOM | SIDES,
                            );
                            wall_box(
                                &mut out.frame,
                                base,
                                u,
                                n,
                                s,
                                bhw,
                                depth - 0.05,
                                depth,
                                fz,
                                fz + 1.0,
                                FRONT | TOP,
                            );
                            side_rail(&mut out.frame, base, u, n, s - bhw, depth, fz, false);
                            side_rail(&mut out.frame, base, u, n, s + bhw, depth, fz, true);
                        } else {
                            wall_box(
                                &mut out.slab,
                                base,
                                u,
                                n,
                                s,
                                bhw,
                                0.0,
                                depth,
                                fz - 0.15,
                                fz,
                                FRONT | TOP,
                            );
                        }
                        // balcony door
                        pane(
                            &mut out.glass,
                            base,
                            u,
                            n,
                            s,
                            hw.min(0.55),
                            fz + 0.05,
                            (fz + 2.2).min(top - 0.2),
                            0.04,
                        );
                        st.balconies += 1;
                    } else {
                        let z0 = fz + 0.9;
                        let z1 = (fz + 2.3).min(top - 0.25);
                        if z1 - z0 < 0.6 {
                            continue;
                        }
                        pane(&mut out.glass, base, u, n, s, hw, z0, z1, 0.04);
                        if full {
                            wall_box(
                                &mut out.frame,
                                base,
                                u,
                                n,
                                s,
                                hw + 0.08,
                                0.0,
                                0.12,
                                z0 - 0.08,
                                z0,
                                FRONT | TOP,
                            ); // sill
                        }
                        st.windows += 1;
                    }
                }
            }
        }
    }
    st
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(w: f64, d: f64) -> Vec<P2> {
        vec![[0.0, 0.0], [w, 0.0], [w, d], [0.0, d]]
    }

    #[test]
    fn apartment_gets_windows_door_and_balconies() {
        let r = rect(16.0, 10.0);
        let rings: [&[P2]; 1] = [&r];
        let inp = FacadeInput {
            rings: &rings,
            min_z: 0.0,
            wall_top: 12.0,
            level_height: 3.0,
            kind: FacadeKind::Residential { balconies: true },
            seed: 1,
            detail: Detail::Full,
            evidence: &[],
        };
        let mut out = FacadeMeshes::default();
        let st = build_facade(&inp, &|_| false, &mut out);
        assert_eq!(st.doors, 1);
        assert!(st.balconies >= 3, "{st:?}");
        assert!(st.windows > 10, "{st:?}");
        // glass sits just outside the walls
        let (lo, hi) = out.glass.bounds().unwrap();
        assert!(lo[0] < 0.0 || lo[1] < 0.0 || hi[0] > 16.0 || hi[1] > 10.0);
    }

    #[test]
    fn anchored_photo_positions_and_balconies() {
        let r = rect(20.0, 10.0);
        let rings: [&[P2]; 1] = [&r];
        // windows bunched at the start of the wall: anchored keeps them there
        let us = vec![0.1, 0.2];
        let balconies = vec![
            EdgeBalcony {
                u: 0.75,
                z: 6.0,
                w: 3.0,
                depth: 1.3,
                glazed: true,
            },
            EdgeBalcony {
                u: 0.75,
                z: 9.0,
                w: 3.0,
                depth: 1.3,
                glazed: false,
            },
        ];
        let ev = vec![
            Some(EdgeEvidence {
                storeys: vec![(4.5, us)],
                win_w: 1.2,
                win_h: 1.5,
                shopfront: false,
                anchored: true,
                balconies,
                relief: vec![],
            }),
            None,
            None,
            None,
        ];
        let inp = FacadeInput {
            rings: &rings,
            min_z: 0.0,
            wall_top: 13.0,
            level_height: 3.0,
            kind: FacadeKind::Generic,
            seed: 4,
            detail: Detail::Full,
            evidence: &ev,
        };
        let mut out = FacadeMeshes::default();
        let st = build_facade(&inp, &|_| false, &mut out);
        assert_eq!(st.windows_from_photo, 2);
        assert_eq!(st.balconies_from_photo, 2);
        // south wall (y = 0, outward -y): the two photo windows stay in x < 5
        let south: Vec<_> = out
            .glass
            .positions
            .iter()
            .filter(|p| p[1] < -0.01 && p[1] > -0.1 && p[2] < 6.0)
            .collect();
        assert!(
            !south.is_empty() && south.iter().all(|p| p[0] < 5.0),
            "{south:?}"
        );
        // balcony slabs stick out ~1.3 m at x around 15
        let (lo, _) = out.slab.bounds().unwrap();
        assert!(lo[1] < -1.2);
        // glazed balcony glass sits at the balcony front, not on the wall
        assert!(out
            .glass
            .positions
            .iter()
            .any(|p| p[1] < -1.2 && p[0] > 13.0 && p[0] < 17.0));
    }

    #[test]
    fn relief_builds_blocks_and_moves_windows_forward() {
        let r = rect(20.0, 10.0);
        // projecting entrance block in the middle (8..12 m, ground to 9 m, 1 m out)
        let ev = EdgeEvidence {
            storeys: vec![(4.5, vec![0.5])],
            win_w: 1.2,
            win_h: 1.5,
            shopfront: false,
            anchored: true,
            balconies: vec![],
            relief: vec![(0.4, 0.6, 0.0, 9.0, 1.0)],
        };
        let mut walls = Mesh::default();
        assert_eq!(build_relief(&r, 0, &ev, 0.0, 12.0, &mut walls), 1);
        let (lo, hi) = walls.bounds().unwrap();
        assert!(
            (lo[1] + 1.0).abs() < 1e-4 && lo[0] > 7.9 && hi[0] < 12.1,
            "{lo:?} {hi:?}"
        );
        // a set-back part brings the rest of the band forward instead
        let ev2 = EdgeEvidence {
            relief: vec![(0.0, 0.5, 4.0, 10.0, -0.7)],
            ..ev.clone()
        };
        let b = relief_blocks(&ev2, 20.0);
        assert_eq!(b, vec![(10.0, 20.0, 4.0, 10.0, 0.7)]);
        // the photo window at the middle sits on the block's face
        let rings: [&[P2]; 1] = [&r];
        let evs = vec![Some(ev), None, None, None];
        let inp = FacadeInput {
            rings: &rings,
            min_z: 0.0,
            wall_top: 12.0,
            level_height: 3.0,
            kind: FacadeKind::Generic,
            seed: 5,
            detail: Detail::Full,
            evidence: &evs,
        };
        let mut out = FacadeMeshes::default();
        build_facade(&inp, &|_| false, &mut out);
        assert!(out
            .glass
            .positions
            .iter()
            .any(|p| p[1] < -1.0 && p[0] > 9.0 && p[0] < 11.0));
    }

    #[test]
    fn mosque_gets_arched_windows_and_no_balconies() {
        let r = rect(20.0, 20.0);
        let rings: [&[P2]; 1] = [&r];
        let inp = FacadeInput {
            rings: &rings,
            min_z: 0.0,
            wall_top: 10.0,
            level_height: 3.0,
            kind: FacadeKind::Worship,
            seed: 9,
            detail: Detail::Full,
            evidence: &[],
        };
        let mut out = FacadeMeshes::default();
        let st = build_facade(&inp, &|_| false, &mut out);
        assert_eq!(st.balconies, 0);
        assert_eq!(st.shop_windows, 0);
        assert_eq!(st.doors, 1);
        assert!(st.windows >= 12, "{st:?}");
        // arches: glass reaches above the rectangular part (lower row tops out at 3 m)
        assert!(out.glass.positions.iter().any(|p| p[2] > 3.3 && p[2] < 4.0));
        // the portal sits in front of its stone frame
        let (dlo, dhi) = out.door.bounds().unwrap();
        let (slo, shi) = out.slab.bounds().unwrap();
        assert!(
            dhi[2] > 3.0 && dlo[0] < slo[0] && dhi[0] < shi[0] - 0.2,
            "door {dlo:?} {dhi:?} frame {slo:?} {shi:?}"
        );
    }

    #[test]
    fn party_walls_stay_blind() {
        let r = rect(10.0, 10.0);
        let rings: [&[P2]; 1] = [&r];
        let inp = FacadeInput {
            rings: &rings,
            min_z: 0.0,
            wall_top: 9.0,
            level_height: 3.0,
            kind: FacadeKind::Generic,
            seed: 2,
            detail: Detail::Full,
            evidence: &[],
        };
        let mut out = FacadeMeshes::default();
        // a neighbour on the east side (x > 10)
        let st = build_facade(&inp, &|p| p[0] > 10.0, &mut out);
        assert_eq!(st.blind_walls, 1);
        let hi = out.glass.bounds().unwrap().1;
        assert!(hi[0] < 10.0, "no glass on the east wall");
    }

    #[test]
    fn photo_evidence_replaces_rules_on_that_wall() {
        let r = rect(20.0, 10.0);
        let rings: [&[P2]; 1] = [&r];
        let us: Vec<f64> = (0..8).map(|k| 0.1 + k as f64 * 0.1).collect();
        let ev = vec![
            Some(EdgeEvidence {
                storeys: vec![(5.0, us.clone()), (8.0, us)],
                win_w: 1.2,
                win_h: 1.5,
                shopfront: true,
                anchored: false,
                balconies: vec![],
                relief: vec![],
            }),
            None,
            None,
            None,
        ];
        let inp = FacadeInput {
            rings: &rings,
            min_z: 0.0,
            wall_top: 10.0,
            level_height: 3.0,
            kind: FacadeKind::Generic,
            seed: 3,
            detail: Detail::Full,
            evidence: &ev,
        };
        let mut out = FacadeMeshes::default();
        let st = build_facade(&inp, &|_| false, &mut out);
        assert_eq!(st.walls_from_photo, 1);
        assert_eq!(st.windows_from_photo, 16);
        assert!(st.shop_windows >= 4);
    }

    #[test]
    fn same_seed_same_facade() {
        let r = rect(14.0, 9.0);
        let rings: [&[P2]; 1] = [&r];
        let inp = FacadeInput {
            rings: &rings,
            min_z: 0.0,
            wall_top: 15.0,
            level_height: 3.0,
            kind: FacadeKind::Residential { balconies: true },
            seed: seed_of(&r),
            detail: Detail::Full,
            evidence: &[],
        };
        let (mut a, mut b) = (FacadeMeshes::default(), FacadeMeshes::default());
        build_facade(&inp, &|_| false, &mut a);
        build_facade(&inp, &|_| false, &mut b);
        assert_eq!(a.glass.positions, b.glass.positions);
        assert_eq!(a.frame.positions, b.frame.positions);
    }
}
