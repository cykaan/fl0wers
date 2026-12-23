// SPDX-License-Identifier: MIT OR Apache-2.0
//! Facades drawn from a style pack (see `style.rs`): windows per storey or in fixed rows,
//! sills, an entrance, a portal or shop fronts, and railed balconies. OSM almost never maps
//! these, so they follow the building's style, deterministically per building.
//!
//! Walls that touch a neighbouring building (party walls) are left blind.

use crate::mesh::{self, Mesh};
use crate::roof::P2;
use crate::style::{Bay, Ground, Shape, Side, Style};

fn door_s(margin: f64, bw: f64, k: usize) -> f64 {
    margin + (k as f64 + 0.5) * bw
}

/// Height of an arch of the given shape over a window `2 * hw` wide.
pub fn arch_rise(shape: Shape, hw: f64) -> f64 {
    match shape {
        Shape::Rect => 0.0,
        Shape::RoundArch => hw,
        // equilateral pointed arch: two arcs of radius 2*hw, each centred on the other springing point
        Shape::PointedArch => hw * 3f64.sqrt(),
    }
}

/// A window (or door) pane `z0..z1` with the style's arch on top of `z1`.
#[allow(clippy::too_many_arguments)]
fn window(
    m: &mut Mesh,
    base: P2,
    u: P2,
    n: P2,
    s: f64,
    hw: f64,
    z0: f64,
    z1: f64,
    shape: Shape,
    off: f64,
) {
    pane(m, base, u, n, s, hw, z0, z1, off);
    if shape == Shape::Rect {
        return;
    }
    let want = [n[0], n[1], 0.0];
    let k = 10;
    // points along the arch from the left springing point over to the right one
    let mut pts: Vec<(f64, f64)> = Vec::with_capacity(2 * k + 1);
    match shape {
        Shape::RoundArch => {
            for j in 0..=2 * k {
                let th = std::f64::consts::PI * (1.0 - j as f64 / (2 * k) as f64);
                pts.push((s + hw * th.cos(), z1 + hw * th.sin()));
            }
        }
        _ => {
            let r = 2.0 * hw;
            for j in 0..=k {
                // left arc: centre at the right springing point, from 180 to 120 degrees
                let th = std::f64::consts::PI * (1.0 - j as f64 / (3 * k) as f64);
                pts.push((s + hw + r * th.cos(), z1 + r * th.sin()));
            }
            for j in (0..k).rev() {
                let th = std::f64::consts::PI * (j as f64 / (3 * k) as f64);
                pts.push((s - hw + r * th.cos(), z1 + r * th.sin()));
            }
        }
    }
    let c = at(base, u, n, s, off, z1);
    for w in pts.windows(2) {
        tri_facing(
            m,
            [
                c,
                at(base, u, n, w[0].0, off, w[0].1),
                at(base, u, n, w[1].0, off, w[1].1),
            ],
            want,
        );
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
    /// Extra wall volume in the building's own wall material (jetties).
    pub walls: Mesh,
    pub glass: Mesh,
    pub frame: Mesh,
    pub slab: Mesh,
    pub door: Mesh,
    /// Unglazed openings (car park decks), drawn dark.
    pub void: Mesh,
    pub garage: Mesh,
    /// Where the doors are: (x, y, outward normal x, y, half width, height above the
    /// wall's foot), for gameplay markers and door openings.
    pub doors_at: Vec<[f64; 6]>,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct FacadeStats {
    pub windows: usize,
    pub balconies: usize,
    pub balconies_from_photo: usize,
    pub doors: usize,
    pub shop_windows: usize,
    pub blind_walls: usize,
    pub garages: usize,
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
    /// Storeys (from the map, photos or the default).
    pub levels: f64,
    pub style: &'a Style,
    pub seed: u64,
    pub detail: Detail,
    /// Photo evidence per outer-ring edge (same indexing as `rings[0]`), if any.
    pub evidence: &'a [Option<EdgeEvidence>],
    /// Doors stand open (no door leaf; shop fronts keep one bay open), for enterable buildings.
    pub open_doors: bool,
    /// Per outer-ring edge: does it face a street (seen across open ground)? Empty: unknown.
    pub fronts: &'a [bool],
    /// A garage door in the outer ring: the wall, the middle of the door along it, half its
    /// width. Windows and the front door keep clear of it.
    pub garage: Option<(usize, f64, f64)>,
    /// Whether it has a front door of its own, not only those of its shops.
    pub entrance: bool,
    /// Shop fronts put on the outer ring (shops.rs): the wall, the middle along it, half the
    /// width. The ground floor has no windows of its own there.
    pub shops: &'a [(usize, f64, f64)],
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
    // keyed on the outline's real position, so it does not depend on the scene centre
    let c = ring
        .iter()
        .fold([0.0, 0.0], |a, p| [a[0] + p[0], a[1] + p[1]]);
    let n = ring.len().max(1) as f64;
    crate::seed::key_xy(c[0] / n, c[1] / n) ^ (ring.len() as u64).rotate_left(51)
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

pub const FRONT: u8 = 1;
pub const TOP: u8 = 2;
pub const BOTTOM: u8 = 4;
pub const SIDES: u8 = 8;

/// An oriented box: centred at `s` along the wall, from `t0` to `t1` out from it,
/// from `z0` to `z1`. Draws only the faces in `faces` (never the one against the wall),
/// so hidden faces cost nothing.
#[allow(clippy::too_many_arguments)]
pub fn wall_box(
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

/// A garage door of four panels, `s` along the wall at `base` (along `u`, out along `n`).
pub fn garage_door(m: &mut Mesh, (base, u, n): (P2, P2, P2), s: f64, hw: f64, z: f64, top: f64) {
    let h = crate::house::DOOR.min(top - z - 0.15);
    if h < 1.5 {
        return;
    }
    let panel = h / 4.0;
    for k in 0..4 {
        let z0 = z + k as f64 * panel;
        let faces = FRONT | TOP | SIDES;
        wall_box(
            m,
            base,
            u,
            n,
            s,
            hw,
            0.0,
            0.05,
            z0,
            z0 + panel - 0.03,
            faces,
        );
    }
}

/// A flat pane just outside the wall.
#[allow(clippy::too_many_arguments)]
pub fn pane(m: &mut Mesh, base: P2, u: P2, n: P2, s: f64, half_w: f64, z0: f64, z1: f64, off: f64) {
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

/// Generate facade details for one building. A wall with another building just outside it is
/// a party wall and gets none.
///
/// `cover` gives how high what stands at a point reaches (0: nothing there; infinity: a
/// neighbour that hides the whole wall). A wall behind a lower part of its own building has
/// windows from where that part ends: the shaft of a tower over its foot.
pub fn build_facade(
    inp: &FacadeInput,
    cover: &dyn Fn(P2) -> f64,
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
    // where the free part of a wall begins: its foot, or the top of what stands before it
    let free_from = |r: &[P2], i: usize| -> f64 {
        let (_, n, l) = outward(r, i);
        let a = r[i];
        let u = outward(r, i).0;
        // probe three points along the wall, 0.6 m outside
        let mut z = [0.2, 0.5, 0.8].map(|f| {
            let s = l * f;
            cover([a[0] + u[0] * s + n[0] * 0.6, a[1] + u[1] * s + n[1] * 0.6])
        });
        z.sort_by(f64::total_cmp);
        // (two of the three: one alone is a pillar or a corner)
        z[1].max(inp.min_z)
    };
    let is_blind = |r: &[P2], i: usize| free_from(r, i) > inp.wall_top - lh;
    let open_walls: Vec<usize> = (0..outer.len())
        .filter(|&i| free_from(outer, i) <= inp.min_z + 0.1)
        .collect();
    // the main wall: the longest wall facing a street, else the longest open wall
    let faces_street = |i: usize| inp.fronts.get(i).copied().unwrap_or(false);
    let main_wall = open_walls
        .iter()
        .copied()
        .filter(|&i| faces_street(i))
        .max_by(|&a, &b| seg_len(outer, a).total_cmp(&seg_len(outer, b)))
        .or_else(|| {
            open_walls
                .iter()
                .copied()
                .max_by(|&a, &b| seg_len(outer, a).total_cmp(&seg_len(outer, b)))
        });
    // front, back or side, for the style's side rules
    let side_of = |i: usize| -> Side {
        if faces_street(i) || Some(i) == main_wall {
            return Side::Front;
        }
        if let Some(m) = main_wall {
            let (_, nm, _) = outward(outer, m);
            let (_, ni, _) = outward(outer, i);
            if ni[0] * nm[0] + ni[1] * nm[1] < -0.5 {
                return Side::Back;
            }
        }
        Side::Side
    };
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
    let st_ = inp.style;
    let first = rng.unit();
    let balcony_style = first; // per building: every bay vs alternate bays
    let balconies_on = first < st_.balcony_chance && inp.levels >= st_.balcony_min_storeys;
    let spacing = st_.bay_min + rng.unit() * (st_.bay_max - st_.bay_min);

    for (ri, ring) in inp.rings.iter().enumerate() {
        for i in 0..ring.len() {
            // the style for this wall: the side's own rules where the pack has them
            let wall_side = if ri == 0 { Some(side_of(i)) } else { None };
            let st_: &Style = wall_side
                .and_then(|sd| st_.side_styles.iter().find(|x| x.0 == sd).map(|x| &x.1))
                .unwrap_or(st_);
            let rule_for = |f: usize| {
                st_.floors.iter().find(|r| {
                    r.floors.covers(f, storeys) && r.side.is_none_or(|sd| Some(sd) == wall_side)
                })
            };
            let (u, n, l) = outward(ring, i);
            if l < 2.2 {
                continue;
            }
            if ri == 0 && is_blind(ring, i) {
                st.blind_walls += 1;
                continue;
            }
            let from = if ri == 0 {
                free_from(ring, i) - 0.3
            } else {
                0.0
            };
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
                        if z1 - z0 < 0.4 || us.is_empty() || z0 < from {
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
                        if fz + 1.0 > inp.wall_top || s - bhw < 0.0 || s + bhw > l || fz < from {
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
                    if ev.shopfront && inp.min_z < 0.5 && from <= inp.min_z {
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
            let margin = if l > 5.0 { st_.margin } else { 0.4 };
            let bays = (((l - 2.0 * margin) / spacing).floor() as usize).max(1);
            let bw = (l - 2.0 * margin) / bays as f64;
            let main = ri == 0 && Some(i) == main_wall;
            let balcony_wall = ri == 0 && balconies_on && (main || Some(i) == balcony_wall_2);
            // a garage door, unless it leaves the main wall no room for the front door
            let garage = inp
                .garage
                .filter(|g| ri == 0 && g.0 == i && inp.min_z < 0.5 && from <= inp.min_z)
                .map(|g| (g.1, g.2))
                .filter(|g| g.0 - g.1 > 0.2 && g.0 + g.1 < l - 0.2)
                .filter(|g| !main || l - 2.0 * g.1 > 3.2);
            let door_bay = bays / 2;
            let entry = match garage {
                // in the middle of what the garage leaves of the wall, at most 3 m from it
                Some((s, hw)) if s < l / 2.0 => ((s + hw + l) / 2.0).min(s + hw + 3.0),
                Some((s, hw)) => ((s - hw) / 2.0).max(s - hw - 3.0),
                None => door_s(margin, bw, door_bay),
            };
            if let Some((s, hw)) = garage {
                garage_door(
                    &mut out.garage,
                    (base, u, n),
                    s,
                    hw,
                    inp.min_z,
                    inp.wall_top,
                );
                st.garages += 1;
            }
            let shape = st_.shape;

            // entrance or portal in the middle bay of the main wall (unless the style lays
            // out the ground floor bay by bay)
            let mut taken = usize::MAX;
            if main && inp.entrance && inp.min_z < 0.5 && bw >= 1.4 && rule_for(0).is_none() {
                match st_.ground {
                    Ground::Entrance => {
                        let dz1 = (inp.min_z + 2.2).min(inp.wall_top - 0.4);
                        if !inp.open_doors {
                            window(
                                &mut out.door,
                                base,
                                u,
                                n,
                                entry,
                                0.55,
                                inp.min_z,
                                dz1 - arch_rise(shape, 0.55),
                                shape,
                                0.05,
                            );
                        }
                        if full {
                            wall_box(
                                &mut out.frame,
                                base,
                                u,
                                n,
                                entry,
                                0.9,
                                0.0,
                                0.9,
                                dz1 + 0.25,
                                dz1 + 0.4,
                                FRONT | TOP | BOTTOM,
                            ); // canopy
                        }
                        st.doors += 1;
                        let ds = entry;
                        out.doors_at.push([
                            base[0] + u[0] * ds,
                            base[1] + u[1] * ds,
                            n[0],
                            n[1],
                            0.55,
                            dz1 - arch_rise(shape, 0.55) - inp.min_z,
                        ]);
                        if garage.is_none() {
                            taken = door_bay;
                        }
                    }
                    Ground::Portal if bw >= 2.2 => {
                        let phw = (bw * 0.4).min(1.3);
                        let ptop = (inp.min_z + 3.0).min(inp.wall_top - 1.2);
                        let pshape = if shape == Shape::Rect {
                            Shape::RoundArch
                        } else {
                            shape
                        };
                        let ds = door_s(margin, bw, door_bay);
                        if !inp.open_doors {
                            window(
                                &mut out.door,
                                base,
                                u,
                                n,
                                ds,
                                phw,
                                inp.min_z,
                                ptop,
                                pshape,
                                0.3,
                            );
                        }
                        if full {
                            wall_box(
                                &mut out.slab,
                                base,
                                u,
                                n,
                                ds,
                                phw + 0.35,
                                0.0,
                                0.25,
                                inp.min_z,
                                ptop + arch_rise(pshape, phw) + 0.3,
                                FRONT | TOP | SIDES,
                            );
                        }
                        st.doors += 1;
                        out.doors_at.push([
                            base[0] + u[0] * ds,
                            base[1] + u[1] * ds,
                            n[0],
                            n[1],
                            phw,
                            ptop + arch_rise(pshape, phw) - inp.min_z,
                        ]);
                        taken = door_bay;
                    }
                    Ground::Shopfront => {
                        // the shop windows are drawn with the storeys; mark the way in
                        let ds = door_s(margin, bw, door_bay);
                        let hw = (bw * 0.42).min(2.2) * 0.6;
                        out.doors_at.push([
                            base[0] + u[0] * ds,
                            base[1] + u[1] * ds,
                            n[0],
                            n[1],
                            hw,
                            2.5f64.min(inp.wall_top - inp.min_z - 0.3),
                        ]);
                        if inp.open_doors {
                            taken = door_bay;
                        }
                    }
                    Ground::Loading => {
                        // roller doors in every other bay
                        let dhw = (bw * 0.4).min(2.0);
                        let dz1 = (inp.min_z + 4.2).min(inp.wall_top - 0.8);
                        if dz1 - inp.min_z > 2.4 {
                            for k in (0..bays).step_by(2) {
                                if !inp.open_doors {
                                    window(
                                        &mut out.door,
                                        base,
                                        u,
                                        n,
                                        door_s(margin, bw, k),
                                        dhw,
                                        inp.min_z,
                                        dz1,
                                        Shape::Rect,
                                        0.08,
                                    );
                                }
                                st.doors += 1;
                                let ds = door_s(margin, bw, k);
                                out.doors_at.push([
                                    base[0] + u[0] * ds,
                                    base[1] + u[1] * ds,
                                    n[0],
                                    n[1],
                                    dhw,
                                    dz1 - inp.min_z,
                                ]);
                            }
                        }
                    }
                    _ => {}
                }
            }

            // courtyard arcade: arched openings round the courtyard at ground level
            if ri > 0 && st_.courtyard_arcade && inp.min_z < 0.5 {
                for k in 0..bays {
                    let s = margin + (k as f64 + 0.5) * bw;
                    let hw = (bw * 0.38).min(1.6);
                    let z1 = (inp.min_z + 2.4).min(inp.wall_top - hw - 0.3);
                    if z1 - inp.min_z > 1.2 {
                        window(
                            &mut out.door,
                            base,
                            u,
                            n,
                            s,
                            hw,
                            inp.min_z,
                            z1,
                            Shape::RoundArch,
                            0.04,
                        );
                    }
                }
                if !st_.rows.is_empty() {
                    continue;
                }
            }

            if !st_.rows.is_empty() {
                // a hall: fixed window rows, no storeys
                let h = inp.wall_top - inp.min_z;
                for k in (0..bays).filter(|&k| k != taken) {
                    let s = margin + (k as f64 + 0.5) * bw;
                    for row in st_.rows.iter().filter(|r| h >= r.min_wall) {
                        let hw =
                            (bw * row.width / 2.0).clamp(row.min_width / 2.0, row.max_width / 2.0);
                        let z0 = inp.min_z + row.z0;
                        let z1 =
                            (inp.min_z + row.z1).min(inp.wall_top - arch_rise(shape, hw) - 0.3);
                        if z1 - z0 < 0.6 || z0 < from {
                            continue;
                        }
                        window(&mut out.glass, base, u, n, s, hw, z0, z1, shape, 0.04);
                        if full && st_.sills {
                            wall_box(
                                &mut out.frame,
                                base,
                                u,
                                n,
                                s,
                                hw + 0.1,
                                0.0,
                                0.15,
                                z0 - 0.1,
                                z0,
                                FRONT | TOP,
                            );
                        }
                        st.windows += 1;
                    }
                }
                continue;
            }

            // jetty: the upper storeys of this wall project over the street
            let jetty = st_.jetty.as_ref().filter(|j| {
                ri == 0
                    && storeys > j.from_storey
                    && l >= 2.5
                    && (main || (j.all_open_walls && !is_blind(ring, i)))
            });
            if let Some(j) = jetty {
                let zj = inp.min_z + j.from_storey as f64 * lh;
                wall_box(
                    &mut out.walls,
                    base,
                    u,
                    n,
                    l / 2.0,
                    l / 2.0,
                    0.0,
                    j.depth,
                    zj,
                    inp.wall_top,
                    FRONT | TOP | BOTTOM | SIDES,
                );
                if full {
                    for k in 0..=bays {
                        let sk = margin + k as f64 * bw;
                        wall_box(
                            &mut out.frame,
                            base,
                            u,
                            n,
                            sk,
                            0.06,
                            0.0,
                            j.depth,
                            zj - 0.5,
                            zj,
                            FRONT | SIDES | BOTTOM,
                        );
                    }
                }
            }

            for f in 0..storeys {
                let fz = inp.min_z + f as f64 * lh;
                let top = (fz + lh).min(inp.wall_top);
                if top - fz < 2.2 || fz < from {
                    continue;
                }
                let ground = f == 0 && inp.min_z < 0.5;
                let dz = jetty
                    .filter(|j| f >= j.from_storey)
                    .map(|j| j.depth)
                    .unwrap_or(0.0);
                let rule = rule_for(f);
                for k in 0..bays {
                    let s = margin + (k as f64 + 0.5) * bw;
                    if ground && k == taken {
                        continue;
                    }
                    let half = (bw * st_.win_width / 2.0).min(st_.win_max / 2.0);
                    let hits = |at: f64, wide: f64| (s - at).abs() < wide + half + 0.15;
                    if ground
                        && garage.is_some_and(|g| {
                            hits(g.0, g.1) || main && inp.entrance && hits(entry, 0.55)
                        })
                    {
                        continue;
                    }
                    let forced = rule.map(|r| r.bay(k, bays));
                    // a mapped shop has its front here
                    let glazed = forced == Some(Bay::Shop)
                        || forced.is_none() && st_.ground == Ground::Shopfront;
                    let half = if glazed { (bw * 0.42).min(2.2) } else { half };
                    let shop_here =
                        |f: &&(usize, f64, f64)| f.0 == i && (s - f.1).abs() < f.2 + half - 0.05;
                    if ground && ri == 0 && inp.shops.iter().any(|f| shop_here(&f)) {
                        continue;
                    }
                    if forced == Some(Bay::Blank) {
                        continue;
                    }
                    if forced == Some(Bay::Door) {
                        // a door in this bay: a way in on the ground floor, else a tall window
                        let dhw = (bw * 0.3).clamp(0.45, 0.6);
                        let d1 = (fz + 2.2).min(top - 0.2) - arch_rise(shape, dhw);
                        if ground && inp.min_z < 0.5 {
                            if !inp.open_doors {
                                window(&mut out.door, base, u, n, s, dhw, fz, d1, shape, 0.05);
                            }
                            st.doors += 1;
                            out.doors_at.push([
                                base[0] + u[0] * s,
                                base[1] + u[1] * s,
                                n[0],
                                n[1],
                                dhw,
                                d1 - inp.min_z,
                            ]);
                        } else {
                            window(
                                &mut out.glass,
                                base,
                                u,
                                n,
                                s,
                                dhw,
                                fz + 0.05,
                                d1,
                                shape,
                                0.04 + dz,
                            );
                            st.windows += 1;
                        }
                        continue;
                    }
                    let shop_bay = forced == Some(Bay::Shop)
                        || (forced.is_none()
                            && ground
                            && st_.ground == Ground::Shopfront
                            && ri == 0);
                    if shop_bay {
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
                    let balcony = match forced {
                        Some(Bay::Balcony) => !ground && bw >= 1.6,
                        Some(_) => false,
                        None => {
                            !ground
                                && balcony_wall
                                && bw >= 2.2
                                && (balcony_style > 0.5 || k % 2 == 0)
                        }
                    };
                    let hw = (bw * st_.win_width / 2.0).clamp(st_.win_min / 2.0, st_.win_max / 2.0);
                    if balcony {
                        let bhw = (bw * 0.46).min(1.6);
                        let depth = st_.balcony_depth;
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
                        let dhw = hw.min(0.55);
                        let d1 = (fz + 2.2).min(top - 0.2) - arch_rise(shape, dhw);
                        window(
                            &mut out.glass,
                            base,
                            u,
                            n,
                            s,
                            dhw,
                            fz + 0.05,
                            d1,
                            shape,
                            0.04,
                        );
                        st.balconies += 1;
                    } else {
                        let (sill, head, hw) = match st_.ground_windows {
                            Some((gs, gh, gw)) if ground => {
                                (gs, gh, (bw * gw / 2.0).clamp(0.2, 0.6))
                            }
                            _ => (st_.sill, st_.head, hw),
                        };
                        let z0 = fz + sill;
                        let z1 = (fz + head).min(top - 0.25) - arch_rise(shape, hw);
                        if z1 - z0 < 0.5 {
                            continue;
                        }
                        let paired = forced == Some(Bay::Paired)
                            || (st_.paired && forced != Some(Bay::Window));
                        let panes: &[(f64, f64)] = if paired {
                            &[(-0.52, 0.47), (0.52, 0.47)]
                        } else {
                            &[(0.0, 1.0)]
                        };
                        for &(ds, fw) in panes {
                            window(
                                &mut out.glass,
                                base,
                                u,
                                n,
                                s + ds * hw,
                                hw * fw,
                                z0,
                                z1,
                                shape,
                                0.04 + dz,
                            );
                        }
                        if full && st_.sills {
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
    use crate::style::StyleSet;

    /// A built-in style; `balconies` forces balconies on every eligible wall.
    fn sty(id: &str, balconies: bool) -> &'static Style {
        let mut s = StyleSet::default().get(id).clone();
        if balconies {
            s.balcony_chance = 1.0;
            s.balcony_min_storeys = 0.0;
        }
        Box::leak(Box::new(s))
    }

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
            levels: 4.0,
            style: sty("apartment", true),
            seed: 1,
            detail: Detail::Full,
            evidence: &[],
            open_doors: false,
            fronts: &[],
            garage: None,
            entrance: true,
            shops: &[],
        };
        let mut out = FacadeMeshes::default();
        let st = build_facade(&inp, &|_| 0.0, &mut out);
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
            levels: 3.0,
            style: sty("generic", false),
            seed: 4,
            detail: Detail::Full,
            evidence: &ev,
            open_doors: false,
            fronts: &[],
            garage: None,
            entrance: true,
            shops: &[],
        };
        let mut out = FacadeMeshes::default();
        let st = build_facade(&inp, &|_| 0.0, &mut out);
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
            levels: 3.0,
            style: sty("generic", false),
            seed: 5,
            detail: Detail::Full,
            evidence: &evs,
            open_doors: false,
            fronts: &[],
            garage: None,
            entrance: true,
            shops: &[],
        };
        let mut out = FacadeMeshes::default();
        build_facade(&inp, &|_| 0.0, &mut out);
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
            levels: 3.0,
            style: sty("mosque", false),
            seed: 9,
            detail: Detail::Full,
            evidence: &[],
            open_doors: false,
            fronts: &[],
            garage: None,
            entrance: true,
            shops: &[],
        };
        let mut out = FacadeMeshes::default();
        let st = build_facade(&inp, &|_| 0.0, &mut out);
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
    fn ottoman_house_projects_its_upper_storeys() {
        let r = rect(10.0, 8.0);
        let rings: [&[P2]; 1] = [&r];
        let inp = FacadeInput {
            rings: &rings,
            min_z: 0.0,
            wall_top: 9.0,
            level_height: 3.0,
            levels: 3.0,
            style: sty("ottoman_house", false),
            seed: 11,
            detail: Detail::Full,
            evidence: &[],
            open_doors: false,
            fronts: &[],
            garage: None,
            entrance: true,
            shops: &[],
        };
        let mut out = FacadeMeshes::default();
        let st = build_facade(&inp, &|_| 0.0, &mut out);
        assert_eq!(st.balconies, 0);
        // the jetty: wall volume 0.7 m out from one of the two long walls, from 3 m up to the top
        let (lo, hi) = out.walls.bounds().unwrap();
        let south = (lo[1] + 0.7).abs() < 1e-3;
        let north = (hi[1] - 8.7).abs() < 1e-3;
        assert!(
            (south || north) && (lo[2] - 3.0).abs() < 1e-3 && (hi[2] - 9.0).abs() < 1e-3,
            "{lo:?} {hi:?}"
        );
        // upper windows sit on the jetty's face
        let on_jetty = |p: &[f32; 3]| if south { p[1] < -0.7 } else { p[1] > 8.7 };
        assert!(out
            .glass
            .positions
            .iter()
            .any(|p| on_jetty(p) && p[2] > 3.0));
        assert!(!out
            .glass
            .positions
            .iter()
            .any(|p| on_jetty(p) && p[2] < 3.0));
    }

    #[test]
    fn kulliye_courtyard_gets_an_arcade() {
        let outer = rect(20.0, 20.0);
        let hole: Vec<P2> = vec![[6.0, 6.0], [6.0, 14.0], [14.0, 14.0], [14.0, 6.0]]; // clockwise
        let rings: [&[P2]; 2] = [&outer, &hole];
        let inp = FacadeInput {
            rings: &rings,
            min_z: 0.0,
            wall_top: 7.0,
            level_height: 3.0,
            levels: 2.0,
            style: sty("kulliye", false),
            seed: 12,
            detail: Detail::Full,
            evidence: &[],
            open_doors: false,
            fronts: &[],
            garage: None,
            entrance: true,
            shops: &[],
        };
        let mut out = FacadeMeshes::default();
        build_facade(&inp, &|_| 0.0, &mut out);
        // dark arched openings on the courtyard walls (the 6..14 m square), none outside it
        let inside = |p: &[f32; 3]| p[0] > 5.9 && p[0] < 14.1 && p[1] > 5.9 && p[1] < 14.1;
        assert!(out.door.positions.iter().filter(|p| inside(p)).count() >= 4 * 3);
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
            levels: 3.0,
            style: sty("generic", false),
            seed: 2,
            detail: Detail::Full,
            evidence: &[],
            open_doors: false,
            fronts: &[],
            garage: None,
            entrance: true,
            shops: &[],
        };
        let mut out = FacadeMeshes::default();
        // a neighbour on the east side (x > 10)
        let st = build_facade(
            &inp,
            &|p| if p[0] > 10.0 { f64::INFINITY } else { 0.0 },
            &mut out,
        );
        assert_eq!(st.blind_walls, 1);
        let hi = out.glass.bounds().unwrap().1;
        assert!(hi[0] < 10.0, "no glass on the east wall");
    }

    #[test]
    fn a_wall_over_a_lower_part_has_windows_from_there() {
        let r = rect(10.0, 10.0);
        let rings: [&[P2]; 1] = [&r];
        let run = |over: f64| {
            let inp = FacadeInput {
                rings: &rings,
                min_z: 0.0,
                wall_top: 60.0,
                level_height: 3.0,
                levels: 20.0,
                style: sty("generic", false),
                seed: 2,
                detail: Detail::Full,
                evidence: &[],
                open_doors: false,
                fronts: &[],
                garage: None,
                entrance: true,
                shops: &[],
            };
            let mut out = FacadeMeshes::default();
            // a foot of the tower all round it
            let st = build_facade(&inp, &|_| over, &mut out);
            (st, out.glass.bounds().map(|b| b.0[2]))
        };
        let (st, low) = run(21.0);
        assert_eq!((st.blind_walls, st.doors), (0, 0));
        assert!((21.0..24.0).contains(&low.unwrap()), "{low:?}");
        // what stands before it is nearly as high: no windows
        let (st, low) = run(58.5);
        assert_eq!((st.blind_walls, low), (4, None));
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
            levels: 3.0,
            style: sty("generic", false),
            seed: 3,
            detail: Detail::Full,
            evidence: &ev,
            open_doors: false,
            fronts: &[],
            garage: None,
            entrance: true,
            shops: &[],
        };
        let mut out = FacadeMeshes::default();
        let st = build_facade(&inp, &|_| 0.0, &mut out);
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
            levels: 4.0,
            style: sty("apartment", true),
            seed: seed_of(&r),
            detail: Detail::Full,
            evidence: &[],
            open_doors: false,
            fronts: &[],
            garage: None,
            entrance: true,
            shops: &[],
        };
        let (mut a, mut b) = (FacadeMeshes::default(), FacadeMeshes::default());
        build_facade(&inp, &|_| 0.0, &mut a);
        build_facade(&inp, &|_| 0.0, &mut b);
        assert_eq!(a.glass.positions, b.glass.positions);
        assert_eq!(a.frame.positions, b.frame.positions);
    }
}
