// SPDX-License-Identifier: MIT OR Apache-2.0
//! The plots of small detached houses: lawn round them, a driveway to the street, a hedge or
//! board fence half way to the neighbour.
//!
//! The map has the houses and hardly ever their gardens, so this is a guess (the project
//! owner's choice, an exception to CONTRIBUTING rule 2), counted apart; `--no-guessed-gardens`
//! leaves the ground bare. Only where such houses make up most of what is built and stand well
//! apart, in the lands of front lawns (roofland.rs), and never over anything the map draws.

use crate::groundcover::{around, Taken, CELL};
use crate::mesh::{self, Mesh};
use crate::roof;
use crate::roofland::Garden;
use std::collections::HashMap;

type P2 = [f64; 2];

pub const LAWN: &str =
    "square metres of lawn round detached houses, guessed (--no-guessed-gardens)";
pub const DRIVES: &str = "driveways, guessed (--no-guessed-gardens)";
pub const FENCES: &str = "metres of fence and hedge between plots, guessed (--no-guessed-gardens)";

pub const TREES: &str = "garden trees, guessed (--no-guessed-gardens)";
pub const BUSHES: &str = "bushes along house walls, guessed (--no-guessed-gardens)";

/// A road or path on the ground: a piece of its middle line, half its width, and whether cars
/// use it.
#[derive(Clone, Copy)]
pub struct Way {
    pub a: P2,
    pub b: P2,
    pub half: f64,
    pub cars: bool,
}

pub struct Site<'a> {
    pub outlines: &'a [&'a [P2]],
    /// Which of them are small houses.
    pub house: &'a [bool],
    pub ways: &'a [Way],
    /// Driveways and barriers the map has.
    pub drives: &'a [(P2, P2)],
    pub barriers: &'a [(P2, P2)],
    pub kind: Garden,
    /// What `drives` planned for them.
    pub spots: &'a [Option<Drive>],
    /// The trees that stand already; None: plant none.
    pub trees: Option<&'a [P2]>,
}

/// Where a house's driveway meets its wall, and the garage door, if it has one.
#[derive(Clone, Debug)]
pub struct Drive {
    /// The wall, and how far along it.
    pub edge: usize,
    pub s: f64,
    /// Half the width of the door.
    pub half: f64,
    pub p: P2,
    /// The other end: the street's edge, or the end of a driveway the map has.
    pub q: P2,
}

/// A driveway for each house that has room for one (`house`: which of `outlines` are).
pub fn drives(
    outlines: &[&[P2]],
    house: &[bool],
    ways: &[Way],
    mapped: &[(P2, P2)],
    kind: Garden,
) -> Vec<Option<Drive>> {
    let walls = Near::new(outlines.iter().map(|r| ring_box(r)));
    let roads = Near::new(ways.iter().map(|w| line_box(w.a, w.b)));
    let have = Near::new(mapped.iter().map(|(a, b)| line_box(*a, *b)));
    let plan = |i: usize| -> Option<Drive> {
        let ring = outlines[i];
        let area = mesh::signed_area(ring).abs();
        if !house[i] || area < 65.0 {
            return None;
        }
        let c = roof::centroid(ring);
        let key = crate::seed::key_xy(c[0], c[1]);
        let double =
            kind == Garden::Boards && area > 130.0 && crate::seed::unit(key, "garage.double") < 0.5;
        let theirs: Vec<usize> = have
            .at(c, 20.0)
            .into_iter()
            .filter(|&k| dist(mapped[k].0, mapped[k].1, c).0 < 20.0)
            .collect();
        let mut best: Option<(f64, Drive)> = None;
        let n = ring.len();
        for edge in 0..n {
            let (a, b) = (ring[edge], ring[(edge + 1) % n]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            if l < 3.4 {
                continue;
            }
            let (u, out) = (
                [(b[0] - a[0]) / l, (b[1] - a[1]) / l],
                [(b[1] - a[1]) / l, (a[0] - b[0]) / l],
            );
            let half = if double && l > 8.5 { 2.4 } else { 1.25 };
            // at one end of the wall, as garages are
            let end = half + 0.55;
            let s = if crate::seed::unit(key, "drive") < 0.5 {
                end
            } else {
                l - end
            };
            let mut offer = |s: f64, q: P2, stop: f64, far: f64, near: f64| {
                let p = [a[0] + u[0] * s, a[1] + u[1] * s];
                let d = (q[0] - p[0]).hypot(q[1] - p[1]);
                let gap = d - stop;
                let turn = (out[0] * (q[0] - p[0]) + out[1] * (q[1] - p[1])) / d.max(1e-9);
                if (near..far).contains(&gap)
                    && turn > 0.85
                    && best.as_ref().is_none_or(|x| gap < x.0)
                {
                    // (a little into the street)
                    let e = (gap + 0.3) / d;
                    let q = [p[0] + (q[0] - p[0]) * e, p[1] + (q[1] - p[1]) * e];
                    let drive = Drive {
                        edge,
                        s,
                        half,
                        p,
                        q,
                    };
                    best = Some((gap, drive));
                }
            };
            if theirs.is_empty() {
                let p = [a[0] + u[0] * s, a[1] + u[1] * s];
                for w in roads.at(p, 24.0).into_iter().map(|w| &ways[w]) {
                    if w.cars {
                        offer(s, dist(w.a, w.b, p).1, w.half, 20.0, 3.0);
                    }
                }
            } else {
                // the map's own driveway: the door is where it ends
                for &k in &theirs {
                    for e in [mapped[k].0, mapped[k].1] {
                        let s = (e[0] - a[0]) * u[0] + (e[1] - a[1]) * u[1];
                        if l > 2.0 * end {
                            offer(s.clamp(end, l - end), e, 0.0, 9.0, 0.05);
                        }
                    }
                }
            }
        }
        let (gap, d) = best?;
        let steps = (gap.ceil() as usize).max(1);
        // nothing else built on it
        let free = (1..steps).all(|k| {
            let t = k as f64 / steps as f64;
            let p = [
                d.p[0] + (d.q[0] - d.p[0]) * t,
                d.p[1] + (d.q[1] - d.p[1]) * t,
            ];
            let room = d.half + 0.35;
            walls.at(p, room).into_iter().all(|j| {
                let r = outlines[j];
                j == i || !roof::contains(r, p) && roof::dist_to_ring(r, p) > room
            })
        });
        free.then_some(d)
    };
    (0..outlines.len()).map(plan).collect()
}

#[derive(Default)]
pub struct Gardens {
    pub lawn: Mesh,
    pub drives: Mesh,
    pub hedges: Mesh,
    pub boards: Mesh,
    pub lawn_m2: usize,
    pub drive_count: usize,
    pub fence_m: f64,
    /// Where, and how high.
    pub trees: Vec<(P2, f64)>,
    pub bushes: Mesh,
    pub bush_count: usize,
    /// Where the lawn is, by the cells of the ground cover's raster.
    pub field: Vec<f32>,
}

fn dist(a: P2, b: P2, p: P2) -> (f64, P2) {
    let e = [b[0] - a[0], b[1] - a[1]];
    let l2 = (e[0] * e[0] + e[1] * e[1]).max(1e-12);
    let t = (((p[0] - a[0]) * e[0] + (p[1] - a[1]) * e[1]) / l2).clamp(0.0, 1.0);
    let q = [a[0] + e[0] * t, a[1] + e[1] * t];
    ((p[0] - q[0]).hypot(p[1] - q[1]), q)
}

/// Things by the 40 m squares they touch.
struct Near(HashMap<(i64, i64), Vec<usize>>);

impl Near {
    const S: f64 = 40.0;

    fn new(boxes: impl Iterator<Item = [f64; 4]>) -> Near {
        let mut m: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        let c = |v: f64| (v / Self::S).floor() as i64;
        for (i, b) in boxes.enumerate() {
            for x in c(b[0])..=c(b[2]) {
                for y in c(b[1])..=c(b[3]) {
                    m.entry((x, y)).or_default().push(i);
                }
            }
        }
        Near(m)
    }

    /// All that may lie within `r` of `p`, each once, in order.
    fn at(&self, p: P2, r: f64) -> Vec<usize> {
        let c = |v: f64| (v / Self::S).floor() as i64;
        let mut v: Vec<usize> = (c(p[0] - r)..=c(p[0] + r))
            .flat_map(|x| (c(p[1] - r)..=c(p[1] + r)).map(move |y| (x, y)))
            .filter_map(|k| self.0.get(&k))
            .flatten()
            .copied()
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }
}

fn ring_box(r: &[P2]) -> [f64; 4] {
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

fn line_box(a: P2, b: P2) -> [f64; 4] {
    ring_box(&[a, b])
}

/// Gardens for the houses of `site` on the raster `off` (cells no lawn may cover: water and
/// beyond the edge; its corner is `lo`). `covers` are cells the map has a surface of its own on.
pub fn plan(
    site: &Site,
    off: &Taken,
    covers: &Taken,
    gz: &dyn Fn(f64, f64) -> f64,
    terrain: bool,
) -> Gardens {
    let mut out = Gardens::default();
    let (nx, ny, lo) = (off.nx, off.ny, off.lo);
    let cell = |p: P2| -> Option<usize> {
        let (c, r) = ((p[0] - lo[0]) / CELL, (p[1] - lo[1]) / CELL);
        (c >= 0.0 && r >= 0.0 && (c as usize) < nx && (r as usize) < ny)
            .then(|| r as usize * nx + c as usize)
    };
    // how much is built round each cell, and how much of it by small houses
    const REACH: usize = 9; // 38 m each way
    let (mut built, mut homes) = (vec![0f32; nx * ny], vec![0f32; nx * ny]);
    let mut by_house = vec![false; nx * ny];
    for (ring, &house) in site.outlines.iter().zip(site.house) {
        let area = mesh::signed_area(ring).abs() as f32 / (CELL * CELL) as f32;
        let b = ring_box(ring);
        // (its area spread over the cells of its box: many houses are smaller than two cells)
        let cells: Vec<usize> = {
            let mut v = Vec::new();
            let mut y = b[1];
            while y < b[3] + CELL {
                let mut x = b[0];
                while x < b[2] + CELL {
                    v.extend(cell([x.min(b[2]), y.min(b[3])]));
                    x += CELL;
                }
                y += CELL;
            }
            v.sort_unstable();
            v.dedup();
            v
        };
        for &k in &cells {
            built[k] += area / cells.len() as f32;
            if house {
                homes[k] += area / cells.len() as f32;
                by_house[k] = true;
            }
        }
    }
    let (all, theirs) = (around(&built, nx, ny, REACH), around(&homes, nx, ny, REACH));
    let side = ((2 * REACH + 1) * (2 * REACH + 1)) as f32;
    let to_house = crate::contour::distances(&by_house, nx, ny);
    let to_off = crate::contour::distances(&off.cells, nx, ny);
    let v: Vec<[f32; 4]> = (0..nx * ny)
        .map(|k| {
            [
                (theirs[k] / all[k].max(1e-6) - 0.62) * 40.0,
                (0.40 - all[k] / side) * 100.0,
                13.0 - to_house[k] * CELL as f32,
                (to_off[k] - 0.7) * CELL as f32,
            ]
        })
        .collect();
    out.field = v
        .iter()
        .map(|a| a.iter().copied().fold(f32::MAX, f32::min))
        .collect();
    let g = crate::contour::Grid {
        lo: [lo[0] + CELL / 2.0, lo[1] + CELL / 2.0],
        nx,
        ny,
        step: CELL,
    };
    let lift = if terrain { 0.03 } else { 0.012 };
    let run = if terrain { 1 } else { usize::MAX };
    out.lawn = crate::contour::surface(&g, &v, run, &|x, y| gz(x, y) + lift);

    let field = &out.field;
    let green = |p: P2| cell(p).is_some_and(|k| field[k] > 0.0 && !covers.cells[k]);
    let walls = Near::new(site.outlines.iter().map(|r| ring_box(r)));
    let roads = Near::new(site.ways.iter().map(|w| line_box(w.a, w.b)));
    let kept = |v: &[(P2, P2)]| Near::new(v.iter().map(|(a, b)| line_box(*a, *b)));
    let barriers = kept(site.barriers);
    // no wall within `d` (other than `but`'s)
    let open = |p: P2, d: f64, but: usize| {
        walls.at(p, d).into_iter().all(|i| {
            let r = site.outlines[i];
            i == but || !roof::contains(r, p) && roof::dist_to_ring(r, p) > d
        })
    };
    // the grass one sees: not what lies under houses, roads or the map's own surfaces
    const EACH: f64 = CELL / 2.0;
    out.lawn_m2 = (0..4 * nx * ny)
        .map(|k| {
            let (c, r) = (k % (2 * nx), k / (2 * nx));
            [
                lo[0] + (c as f64 + 0.5) * EACH,
                lo[1] + (r as f64 + 0.5) * EACH,
            ]
        })
        .filter(|&p| {
            green(p)
                && open(p, 0.0, usize::MAX)
                && roads.at(p, 14.0).into_iter().all(|w| {
                    let w = &site.ways[w];
                    dist(w.a, w.b, p).0 > w.half
                })
        })
        .count()
        * (EACH * EACH) as usize;
    let mids: Vec<P2> = site.outlines.iter().map(|r| roof::centroid(r)).collect();

    let mut paved: Vec<(P2, P2)> = Vec::new();
    // (`green` still reads the field in `out`)
    let mut trees = Gardens::default();
    // driveways: from a wall that faces a street, straight to it
    for (i, d) in site.spots.iter().enumerate() {
        let Some(d) = d.as_ref().filter(|_| site.house[i] && green(mids[i])) else {
            continue;
        };
        let (p, q) = (d.p, d.q);
        let gap = (q[0] - p[0]).hypot(q[1] - p[1]);
        let steps = (gap.ceil() as usize).max(1);
        let bare = (1..steps).all(|k| {
            let t = k as f64 / steps as f64;
            let s = [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
            cell(s).is_some_and(|k| !covers.cells[k])
        });
        if bare && gap > 0.5 {
            let up = if terrain { 0.2 } else { 0.035 };
            let wide = 2.0 * d.half + 0.4;
            let mut m = mesh::ribbon(&mesh::densify_on(&[p, q], 3.0, gz), wide, up);
            m.drape(gz);
            out.drives.append(&m);
            out.drive_count += 1;
            paved.push((p, q));
        }
    }

    let plots = Plots {
        site,
        green: &green,
        open: &open,
        roads: &roads,
        mids: &mids,
        paved: &paved,
    };
    plant(&plots, gz, &mut trees);
    (out.trees, out.bushes, out.bush_count) = (trees.trees, trees.bushes, trees.bush_count);

    // fences: along the line half way between two neighbours, as far as no third is nearer
    let centres = Near::new(mids.iter().map(|m| [m[0], m[1], m[0], m[1]]));
    for i in (0..mids.len()).filter(|&i| site.house[i] && green(mids[i])) {
        let a = mids[i];
        for j in centres.at(a, 45.0) {
            let b = mids[j];
            let d = (b[0] - a[0]).hypot(b[1] - a[1]);
            if j <= i || !site.house[j] || !(6.0..42.0).contains(&d) {
                continue;
            }
            let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            let u = [-(b[1] - a[1]) / d, (b[0] - a[0]) / d];
            let far = (19.0f64.powi(2) - (d / 2.0).powi(2)).max(0.0).sqrt();
            let (mut s0, mut s1) = (-far, far);
            for k in centres.at(m, 50.0) {
                if k == i || k == j || !site.house[k] {
                    continue;
                }
                // nearer to `a` than to `c`: s * 2 u.(c - a) <= |c - m|^2 - |a - m|^2
                let c = mids[k];
                let left = 2.0 * (u[0] * (c[0] - a[0]) + u[1] * (c[1] - a[1]));
                let right = (c[0] - m[0]).powi(2) + (c[1] - m[1]).powi(2) - (d / 2.0).powi(2);
                if left > 1e-6 {
                    s1 = s1.min(right / left);
                } else if left < -1e-6 {
                    s0 = s0.max(right / left);
                } else if right < 0.0 {
                    s1 = s0;
                }
            }
            if s1 - s0 < 3.0 {
                continue;
            }
            let at = |s: f64| [m[0] + u[0] * s, m[1] + u[1] * s];
            let fits = |s: f64| {
                let p = at(s);
                green(p)
                    && open(p, 0.5, usize::MAX)
                    && roads.at(p, 14.0).into_iter().all(|w| {
                        let w = &site.ways[w];
                        dist(w.a, w.b, p).0 > w.half + if w.cars { 5.5 } else { 0.8 }
                    })
                    && barriers.at(p, 2.5).into_iter().all(|k| {
                        let (a, b) = site.barriers[k];
                        dist(a, b, p).0 > 2.5
                    })
            };
            let steps = (s1 - s0).ceil() as usize;
            let mut from: Option<f64> = None;
            for k in 0..=steps + 1 {
                let s = s0 + (s1 - s0) * k as f64 / steps as f64;
                if k <= steps && fits(s) {
                    from = from.or(Some(s));
                    continue;
                }
                let end = s0 + (s1 - s0) * (k as f64 - 1.0) / steps as f64;
                if let Some(f) = from.take().filter(|f| end - f > 3.0) {
                    let line = [at(f), at(end)];
                    let key = crate::seed::key_xy(m[0], m[1]);
                    let boards = match site.kind {
                        Garden::Boards => true,
                        _ => crate::seed::unit(key, "fence") < 0.35,
                    };
                    if boards {
                        let w = crate::features::wall(&line, 0.08, 1.6, gz);
                        out.boards.append(&w);
                    } else {
                        let w = crate::features::wall(&line, 0.7, 1.3, gz);
                        out.hedges.append(&w);
                    }
                    out.fence_m += end - f;
                }
            }
        }
    }
    out
}

/// What a plot's trees and bushes keep off.
struct Plots<'a> {
    site: &'a Site<'a>,
    green: &'a dyn Fn(P2) -> bool,
    open: &'a dyn Fn(P2, f64, usize) -> bool,
    roads: &'a Near,
    mids: &'a [P2],
    /// The driveways guessed here.
    paved: &'a [(P2, P2)],
}

/// One or two small trees a plot, and bushes near the corners of the house.
fn plant(plots: &Plots, gz: &dyn Fn(f64, f64) -> f64, out: &mut Gardens) {
    let Plots {
        site,
        green,
        open,
        roads,
        mids,
        paved,
    } = *plots;
    let kept = |v: &[(P2, P2)]| Near::new(v.iter().map(|(a, b)| line_box(*a, *b)));
    let (paving, mapped, barriers) = (kept(paved), kept(site.drives), kept(site.barriers));
    // off the ways, the driveways and the map's fences by `d`
    let clear = |p: P2, d: f64| {
        let off = |near: &Near, v: &[(P2, P2)], d: f64| {
            near.at(p, d)
                .into_iter()
                .all(|k| dist(v[k].0, v[k].1, p).0 > d)
        };
        off(&paving, paved, 1.45 + d)
            && off(&mapped, site.drives, 1.5 + d)
            && off(&barriers, site.barriers, d)
            && roads.at(p, 14.0).into_iter().all(|w| {
                let w = &site.ways[w];
                // (room for a sidewalk)
                dist(w.a, w.b, p).0 > w.half + d + if w.cars { 2.5 } else { 0.0 }
            })
    };
    let centres = Near::new(mids.iter().map(|m| [m[0], m[1], m[0], m[1]]));
    let mut stand: HashMap<(i64, i64), Vec<P2>> = HashMap::new();
    let cell = |p: P2| ((p[0] / 6.0).floor() as i64, (p[1] / 6.0).floor() as i64);
    for p in site.trees.unwrap_or_default() {
        stand.entry(cell(*p)).or_default().push(*p);
    }
    for i in (0..mids.len()).filter(|&i| site.house[i] && green(mids[i])) {
        let (ring, c) = (site.outlines[i], mids[i]);
        if mesh::signed_area(ring).abs() < 60.0 {
            continue; // a shed
        }
        let key = crate::seed::key_xy(c[0], c[1]);
        let unit = |k: usize, what: &str| crate::seed::unit(key ^ (k as u64 + 1), what);
        let reach = ring
            .iter()
            .map(|p| (p[0] - c[0]).hypot(p[1] - c[1]))
            .fold(0.0, f64::max);
        let want = match unit(0, "garden.trees") {
            _ if site.trees.is_none() => 0,
            u if u < 0.2 => 0,
            u if u < 0.7 => 1,
            _ => 2,
        };
        let mut got = 0;
        for k in 0..12 {
            if got == want {
                break;
            }
            let a = unit(k, "garden.turn") * std::f64::consts::TAU;
            let r = reach + 5.0 * unit(k, "garden.reach");
            let p = [c[0] + r * a.cos(), c[1] + r * a.sin()];
            let (cx, cy) = cell(p);
            // on this plot, not over the neighbour's fence
            let own = centres.at(p, r + 3.0).into_iter().all(|j| {
                j == i || !site.house[j] || (mids[j][0] - p[0]).hypot(mids[j][1] - p[1]) > r + 3.0
            });
            let alone = (cx - 1..=cx + 1)
                .flat_map(|x| (cy - 1..=cy + 1).map(move |y| (x, y)))
                .filter_map(|k| stand.get(&k))
                .flatten()
                .all(|q| (q[0] - p[0]).hypot(q[1] - p[1]) > 6.0);
            if own && alone && green(p) && open(p, 2.8, usize::MAX) && clear(p, 1.0) {
                stand.entry((cx, cy)).or_default().push(p);
                out.trees.push((p, 4.0 + 3.5 * unit(k, "garden.height")));
                got += 1;
            }
        }
        // bushes by the ends of a wall: its middle is where a door may be
        let n = ring.len();
        for k in 0..n {
            let (a, b) = (ring[k], ring[(k + 1) % n]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            if l < 5.0 || unit(k, "garden.bushes") > 0.4 {
                continue;
            }
            let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            let ends = [0.8, 2.1, l - 2.1, l - 0.8];
            for (m, s) in ends.into_iter().enumerate() {
                let r = 0.45 + 0.25 * unit(4 * k + m, "garden.bush");
                let p = [
                    a[0] + u[0] * s + u[1] * (r + 0.15),
                    a[1] + u[1] * s - u[0] * (r + 0.15),
                ];
                if green(p) && open(p, r * 0.9, i) && !roof::contains(ring, p) && clear(p, r) {
                    bush(&mut out.bushes, p, gz(p[0], p[1]), r);
                    out.bush_count += 1;
                }
            }
        }
    }
}

/// A round bush: two rings of six points and a top.
pub fn bush(m: &mut Mesh, p: P2, z: f64, r: f64) {
    let ring = |r: f64, h: f64| -> [[f32; 3]; 6] {
        std::array::from_fn(|k| {
            let a = k as f64 * std::f64::consts::TAU / 6.0;
            [
                (p[0] + r * a.cos()) as f32,
                (p[1] + r * a.sin()) as f32,
                (z + h) as f32,
            ]
        })
    };
    let (low, high) = (ring(r * 0.8, -0.05), ring(r, r * 0.9));
    let top = [p[0] as f32, p[1] as f32, (z + r * 1.7) as f32];
    for k in 0..6 {
        let j = (k + 1) % 6;
        m.quad(low[k], low[j], high[j], high[k]);
        m.tri(high[k], high[j], top);
    }
}

#[cfg(test)]
mod tests {
    /// A street of 12 x 10 m houses 20 m apart on both sides, 8 m back, round (`lat`, `lon`).
    fn street(lat: f64, lon: f64, tag: &str) -> String {
        let (dy, dx) = (
            1.0 / 111_320.0,
            1.0 / (111_320.0 * f64::to_radians(lat).cos()),
        );
        let mut xml = String::from(r#"<osm version="0.6">"#);
        let mut id = 0;
        let mut way = |pts: &[[f64; 2]], tags: &str, close: bool| {
            let first = id + 1;
            for p in pts {
                id += 1;
                xml += &format!(
                    r#"<node id="{id}" lat="{:.8}" lon="{:.8}"/>"#,
                    lat + p[1] * dy,
                    lon + p[0] * dx
                );
            }
            let mut refs: Vec<i64> = (first..=id).collect();
            refs.extend(close.then_some(first));
            let nd: String = refs.iter().map(|r| format!(r#"<nd ref="{r}"/>"#)).collect();
            xml += &format!(r#"<way id="{}">{nd}{tags}</way>"#, 10_000 + id);
        };
        way(
            &[[-90.0, 0.0], [90.0, 0.0]],
            r#"<tag k="highway" v="residential"/>"#,
            false,
        );
        for i in -4..4 {
            let x = i as f64 * 20.0 + 4.0;
            for y in [11.0, -21.0] {
                way(
                    &[[x, y], [x + 12.0, y], [x + 12.0, y + 10.0], [x, y + 10.0]],
                    &format!(r#"<tag k="building" v="{tag}"/>"#),
                    true,
                );
            }
        }
        xml + "</osm>"
    }

    fn counts(lat: f64, lon: f64, tag: &str, on: bool) -> [usize; 3] {
        let o = crate::BuildOptions {
            guess_gardens: on,
            // (its own switch, not the wild cover's)
            ground_cover: false,
            ..Default::default()
        };
        let (_, st) = crate::build_from_osm(&street(lat, lon, tag), &o).unwrap();
        [super::LAWN, super::DRIVES, super::FENCES]
            .map(|k| st.features.get(k).copied().unwrap_or(0))
    }

    #[test]
    fn houses_on_a_street_get_lawn_driveway_and_fences() {
        let [lawn, drives, fences] = counts(41.0, -87.9, "house", true);
        // about 190 x 68 m, less 1,900 m² of houses and the road
        assert!((3000..10_000).contains(&lawn), "{lawn}");
        assert_eq!(drives, 16);
        // one or two trees on most plots, none in the street
        let map = street(41.0, -87.9, "house");
        let (scene, st) = crate::build_from_osm(&map, &Default::default()).unwrap();
        let trees = st.features[super::TREES];
        assert!((8..=32).contains(&trees), "{trees}");
        assert_eq!(st.trees, trees);
        assert!(st.features[super::BUSHES] > 16);
        let trunks = |p: &&crate::build::Part| p.name.starts_with("tree_trunks");
        for p in scene.parts.iter().filter(trunks) {
            assert!(p.mesh.positions.iter().all(|q| q[1].abs() > 5.0));
        }
        // seven gaps on each side of the street
        assert!((14 * 10..14 * 36).contains(&fences), "{fences}");
    }

    #[test]
    fn no_gardens_when_off_for_shops_or_where_lawns_are_not_the_habit() {
        assert_eq!(counts(41.0, -87.9, "house", false), [0; 3]);
        assert_eq!(counts(41.0, -87.9, "retail", true), [0; 3]);
        assert_eq!(counts(38.4, 38.3, "house", true), [0; 3]);
    }

    #[test]
    fn houses_with_no_height_are_not_three_storeys_high() {
        let map = street(41.0, -87.9, "house");
        let run = |o: &crate::BuildOptions| {
            let st = crate::build_from_osm(&map, o).unwrap().1;
            let n = st.features.get(crate::roofland::STOREYS).copied();
            (n.unwrap_or(0), st.heights_default)
        };
        let on = crate::BuildOptions::default();
        assert_eq!(run(&on), (16, 0));
        let off = crate::BuildOptions {
            guess_styles: false,
            ..on.clone()
        };
        assert_eq!(run(&off), (0, 16));
        // the caller's own default wins
        let two = crate::BuildOptions {
            guess_house_storeys: false,
            ..on
        };
        assert_eq!(run(&two), (0, 16));
    }

    #[test]
    fn houses_get_chimneys_and_garage_doors_and_garages_their_doors() {
        use crate::house::{CHIMNEYS, GARAGES};
        let run = |lat: f64, lon: f64, tag: &str, on: bool| {
            let o = crate::BuildOptions {
                guess_house_details: on,
                ..Default::default()
            };
            let (_, st) = crate::build_from_osm(&street(lat, lon, tag), &o).unwrap();
            let n = |k: &str| st.features.get(k).copied().unwrap_or(0);
            (n(CHIMNEYS), n(GARAGES))
        };
        let (chimneys, garages) = run(41.0, -87.9, "house", true);
        assert!((3..=13).contains(&chimneys), "{chimneys}");
        assert!((9..=16).contains(&garages), "{garages}");
        // more chimneys in England; none in Japan, nor where there is no winter
        assert!(run(53.8, -1.6, "house", true).0 > 11);
        assert_eq!(run(35.6, 139.6, "house", true).0, 0);
        assert_eq!(run(10.0, 106.7, "house", true), (0, 0));
        assert_eq!(run(41.0, -87.9, "house", false), (0, 0));
        // no driveway, no garage door on a house
        let o = crate::BuildOptions {
            guess_gardens: false,
            ..Default::default()
        };
        let map = street(41.0, -87.9, "house");
        let st = crate::build_from_osm(&map, &o).unwrap().1;
        assert!(!st.features.contains_key(GARAGES) && st.features.contains_key(CHIMNEYS));
        // a row of garages 12 m long: four doors each, anywhere
        assert_eq!(run(38.4, 38.3, "garages", true), (0, 16 * 4));
    }
}
