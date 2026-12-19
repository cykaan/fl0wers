//! Ground cover: patches of grass, dry grass and bare rock on the open ground between
//! everything the map draws, so the ground is not one flat colour.
//!
//! Where each patch goes, and what it is, comes from the ground's own shape (the terrain
//! heights, when the level has them):
//! - steep ground (over 28 degrees) is bare rock and gravel;
//! - hollows and valley floors (lower than the ground around them) hold water, so grass;
//! - ridges and spurs (higher than around them) dry out, so dry grass or bare ground, and
//!   rock where they are also steep (over 18 degrees);
//! - on top of that, a slow deterministic noise breaks the patches up naturally.
//!
//! On a level without terrain only the noise decides, and only grass and dry grass grow.
//! Patches keep off roads, buildings, props and every other mapped surface (a 4 m raster of
//! the scene's parts and prop footprints), and are a few cm above the ground, draped on it.

use crate::build::{Part, Scene};
use crate::mesh::Mesh;

type P2 = [f64; 2];

/// One kind of cover: layer name, material name, colour.
pub const KINDS: [(&str, &str, [f32; 3]); 3] = [
    ("ground_grass", "ground_grass", [0.40, 0.50, 0.29]),
    ("ground_dry_grass", "ground_dry_grass", [0.58, 0.55, 0.37]),
    ("ground_rock", "ground_rock", [0.55, 0.52, 0.47]),
];

/// What the ground at one spot is, from its slope (degrees), how much lower it lies than the
/// ground around it (m; positive in a hollow), and a noise value in 0..1. `None` leaves the
/// bare soil.
pub fn kind_at(slope: f64, hollow: f64, noise: f64, terrain: bool) -> Option<usize> {
    if terrain && slope > 28.0 {
        return Some(2);
    }
    // wetness: hollows wetter, ridges drier, the noise in between
    let wet = if terrain {
        0.55 * noise + 0.45 * (0.5 + (hollow / 8.0).clamp(-0.5, 0.5))
    } else {
        noise
    };
    if wet > 0.58 {
        Some(0)
    } else if wet > 0.40 {
        Some(1)
    } else if terrain && slope > 18.0 && wet < 0.3 {
        Some(2)
    } else {
        None
    }
}

/// Smooth value noise in 0..1 with features about `scale` metres across.
fn noise(x: f64, y: f64, scale: f64) -> f64 {
    let (fx, fy) = (x / scale, y / scale);
    let (ix, iy) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - ix, fy - iy);
    let s = |t: f64| t * t * (3.0 - 2.0 * t);
    let h = |a: f64, b: f64| {
        crate::seed::unit(crate::seed::key_xy(a * 997.0, b * 991.0), "ground.noise")
    };
    let (a, b, c, d) = (
        h(ix, iy),
        h(ix + 1.0, iy),
        h(ix, iy + 1.0),
        h(ix + 1.0, iy + 1.0),
    );
    let (u, v) = (s(tx), s(ty));
    a * (1.0 - u) * (1.0 - v) + b * u * (1.0 - v) + c * (1.0 - u) * v + d * u * v
}

/// Which 4 m cells of the area something in the scene already covers.
struct Taken {
    lo: P2,
    nx: usize,
    ny: usize,
    cells: Vec<bool>,
}

const CELL: f64 = 4.0;

impl Taken {
    fn of(scene: &Scene, lo: P2, hi: P2) -> Taken {
        let nx = ((hi[0] - lo[0]) / CELL).ceil().max(1.0) as usize;
        let ny = ((hi[1] - lo[1]) / CELL).ceil().max(1.0) as usize;
        let mut t = Taken {
            lo,
            nx,
            ny,
            cells: vec![false; nx * ny],
        };
        for part in &scene.parts {
            // the ground itself, and trees (grass grows under them), do not take ground
            // what never touches the ground (windows, insides, paint on roads already marked,
            // wires) is skipped: the walls and roads below it mark the same ground. Roofs do
            // take it: seen from above a wall is only a line, so without its roof a building's
            // inside was left open to grass
            const ABOVE: [&str; 9] = [
                "rooftop_",
                "facade_",
                "parapets",
                "interior_",
                "power_wires",
                "overhead_wires",
                "lane_markings",
                "zebra",
                "domes",
            ];
            if part.name == "ground"
                || part.name.starts_with("tree")
                || part.name.starts_with("ground_grass")
                || part.name.starts_with("ground_dry_grass")
                || part.name.starts_with("ground_rock")
                || ABOVE.iter().any(|a| part.name.starts_with(a))
            {
                continue;
            }
            let m = &part.mesh;
            let at = |i: u32| {
                let q = m.positions[i as usize];
                [q[0] as f64, q[1] as f64]
            };
            for k in (0..m.indices.len() / 3).map(|k| 3 * k) {
                let tri = &m.indices[k..k + 3];
                t.mark(&[at(tri[0]), at(tri[1]), at(tri[2])]);
            }
        }
        // props (fountains, statues, kiosks) live in their own sets, placed by instance: mark
        // each one's footprint, turned and moved to where it stands
        for set in &scene.props {
            let Some((plo, phi)) = set.bounds() else {
                continue;
            };
            let corners = [
                [plo[0], plo[1]],
                [phi[0], plo[1]],
                [phi[0], phi[1]],
                [plo[0], phi[1]],
            ];
            for inst in &set.instances {
                let (sn, cs) = inst.yaw.sin_cos();
                let q: Vec<P2> = corners
                    .iter()
                    .map(|c| {
                        let (x, y) = (c[0] as f64, c[1] as f64);
                        [inst.pos[0] + x * cs - y * sn, inst.pos[1] + x * sn + y * cs]
                    })
                    .collect();
                t.mark(&[q[0], q[1], q[2]]);
                t.mark(&[q[0], q[2], q[3]]);
            }
        }
        t
    }

    /// Cells (column, row) whose square the triangle overlaps, however thinly: a 2 m footway
    /// marks every cell it passes through, not only those whose centre it covers.
    fn cells_under(&self, p: &[P2]) -> Vec<(usize, usize)> {
        let (x0, x1) = (
            p[0][0].min(p[1][0]).min(p[2][0]),
            p[0][0].max(p[1][0]).max(p[2][0]),
        );
        let (y0, y1) = (
            p[0][1].min(p[1][1]).min(p[2][1]),
            p[0][1].max(p[1][1]).max(p[2][1]),
        );
        let c0 = (((x0 - self.lo[0]) / CELL).floor() as i64).max(0);
        let c1 = (((x1 - self.lo[0]) / CELL).floor() as i64).min(self.nx as i64 - 1);
        let r0 = (((y0 - self.lo[1]) / CELL).floor() as i64).max(0);
        let r1 = (((y1 - self.lo[1]) / CELL).floor() as i64).min(self.ny as i64 - 1);
        let mut out = Vec::new();
        for r in r0..=r1 {
            // the triangle's x extent within this row's band (it is convex there, and a cell
            // spans the whole band, so a cell meets the triangle iff its columns meet this
            // extent): the corners inside the band, and where the edges cross its two lines
            let (ya, yb) = (
                self.lo[1] + r as f64 * CELL,
                self.lo[1] + (r + 1) as f64 * CELL,
            );
            let (mut lo, mut hi) = (f64::MAX, f64::MIN);
            let mut take = |x: f64| {
                lo = lo.min(x);
                hi = hi.max(x);
            };
            for k in 0..3 {
                let (a, b) = (p[k], p[(k + 1) % 3]);
                if (ya..=yb).contains(&a[1]) {
                    take(a[0]);
                }
                for y in [ya, yb] {
                    if (a[1] - y) * (b[1] - y) < 0.0 {
                        take(a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]));
                    }
                }
            }
            if lo > hi {
                continue;
            }
            let ca = (((lo - self.lo[0]) / CELL).floor() as i64).max(c0);
            let cb = (((hi - self.lo[0]) / CELL).floor() as i64).min(c1);
            for c in ca..=cb {
                out.push((c as usize, r as usize));
            }
        }
        out
    }

    fn mark(&mut self, p: &[P2]) {
        for q in p {
            self.set(*q);
        }
        // a triangle within one cell (most of a scene's): its corners marked it already
        let cell = |v: f64, o: f64| ((v - o) / CELL).floor() as i64;
        let (cx, cy) = (cell(p[0][0], self.lo[0]), cell(p[0][1], self.lo[1]));
        if p[1..]
            .iter()
            .all(|q| cell(q[0], self.lo[0]) == cx && cell(q[1], self.lo[1]) == cy)
        {
            return;
        }
        for (c, r) in self.cells_under(p) {
            self.cells[r * self.nx + c] = true;
        }
    }

    /// True when no cell under the triangle is taken, and it lies inside the area.
    fn clear(&self, p: &[P2]) -> bool {
        p.iter().all(|&q| !self.at(q))
            && self
                .cells_under(p)
                .iter()
                .all(|&(c, r)| !self.cells[r * self.nx + c])
    }

    fn set(&mut self, q: P2) {
        let (c, r) = (
            ((q[0] - self.lo[0]) / CELL).floor(),
            ((q[1] - self.lo[1]) / CELL).floor(),
        );
        if c >= 0.0 && r >= 0.0 && (c as usize) < self.nx && (r as usize) < self.ny {
            self.cells[r as usize * self.nx + c as usize] = true;
        }
    }

    fn at(&self, q: P2) -> bool {
        let (c, r) = (
            ((q[0] - self.lo[0]) / CELL).floor(),
            ((q[1] - self.lo[1]) / CELL).floor(),
        );
        if c < 0.0 || r < 0.0 || (c as usize) >= self.nx || (r as usize) >= self.ny {
            return true; // outside the area: not ours to cover
        }
        self.cells[r as usize * self.nx + c as usize]
    }
}

/// What was added, for the report.
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Counts {
    pub grass: usize,
    pub dry_grass: usize,
    pub rock: usize,
}

/// Patches of cover on the open ground of `scene` between `lo` and `hi`, on the ground `gz`.
/// `terrain` says whether `gz` holds real heights. Patches are about every 22 m where the
/// ground is free, each a hard-edged, wobbly blob roughly 6 to 28 m across (the biggest that
/// fits). Patches never overlap one another.
pub fn patches(
    scene: &Scene,
    lo: P2,
    hi: P2,
    gz: &dyn Fn(f64, f64) -> f64,
    terrain: bool,
) -> (Vec<Part>, Counts) {
    // the spot grid (22 m) and the raster (4 m) are anchored to whole multiples of 44 m in the
    // level's frame, not to the scene's edge: removing a building at the edge must not move
    // every patch in the level
    let area_lo = lo;
    let lo = [(lo[0] / 44.0).floor() * 44.0, (lo[1] / 44.0).floor() * 44.0];
    let mut taken = Taken::of(scene, lo, hi);
    // the strip added below the old edge has no ground under it
    for r in 0..taken.ny {
        for c in 0..taken.nx {
            if lo[0] + (c as f64) * CELL < area_lo[0] || lo[1] + (r as f64) * CELL < area_lo[1] {
                taken.cells[r * taken.nx + c] = true;
            }
        }
    }
    let mut meshes: [Mesh; 3] = Default::default();
    let mut counts = Counts::default();
    let spacing = 22.0;
    let nx = ((hi[0] - lo[0]) / spacing).ceil() as i64;
    let ny = ((hi[1] - lo[1]) / spacing).ceil() as i64;
    for j in 0..ny {
        for i in 0..nx {
            // a jittered spot in this 22 m cell
            let base = [lo[0] + i as f64 * spacing, lo[1] + j as f64 * spacing];
            let key = crate::seed::key_xy(base[0], base[1]);
            let c = [
                base[0] + crate::seed::unit(key, "ground.jx") * spacing,
                base[1] + crate::seed::unit(key, "ground.jy") * spacing,
            ];
            if taken.at(c) {
                continue;
            }
            // the ground's shape here
            let h = gz(c[0], c[1]);
            let (dx, dy) = (
                (gz(c[0] + 5.0, c[1]) - gz(c[0] - 5.0, c[1])) / 10.0,
                (gz(c[0], c[1] + 5.0) - gz(c[0], c[1] - 5.0)) / 10.0,
            );
            let slope = (dx * dx + dy * dy).sqrt().atan().to_degrees();
            let around = (0..8)
                .map(|k| {
                    let a = k as f64 * std::f64::consts::FRAC_PI_4;
                    gz(c[0] + 60.0 * a.cos(), c[1] + 60.0 * a.sin())
                })
                .sum::<f64>()
                / 8.0;
            let hollow = around - h;
            let Some(kind) = kind_at(slope, hollow, noise(c[0], c[1], 120.0), terrain) else {
                continue;
            };
            // the biggest blob (about 22, 16, 12 or 8 m across) lying wholly on free ground
            let n = 12;
            let wobble: Vec<f64> = (0..n)
                .map(|k| 0.7 + 0.6 * crate::seed::unit(key, &format!("ground.r{k}")))
                .collect();
            let rim_at = |r: f64| -> Vec<P2> {
                (0..n)
                    .map(|k| {
                        let a = k as f64 / n as f64 * std::f64::consts::TAU;
                        let rr = r * wobble[k];
                        [c[0] + rr * a.cos(), c[1] + rr * a.sin()]
                    })
                    .collect()
            };
            let Some(rim) = [11.0, 8.0, 6.0, 4.0]
                .iter()
                .map(|&r| rim_at(r))
                .find(|rim| (0..n).all(|k| taken.clear(&[c, rim[k], rim[(k + 1) % n]])))
            else {
                continue;
            };
            // a fan from the centre with shared vertices, each on the ground, 4 cm up
            let m = &mut meshes[kind];
            let at = |q: P2| [q[0] as f32, q[1] as f32, (gz(q[0], q[1]) + 0.04) as f32];
            let first = m.positions.len() as u32;
            m.positions.push(at(c));
            m.positions.extend(rim.iter().map(|&q| at(q)));
            m.normals
                .extend(std::iter::repeat_n([0.0, 0.0, 1.0], n + 1));
            for k in 0..n as u32 {
                m.indices
                    .extend([first, first + 1 + k, first + 1 + (k + 1) % n as u32]);
            }
            // the patch now takes its ground, so the next one keeps off it (two at the same
            // height would flicker where they overlap)
            for k in 0..n {
                taken.mark(&[c, rim[k], rim[(k + 1) % n]]);
            }
            match kind {
                0 => counts.grass += 1,
                1 => counts.dry_grass += 1,
                _ => counts.rock += 1,
            }
        }
    }
    let mut parts = Vec::new();
    for (k, m) in meshes.into_iter().enumerate() {
        if m.indices.is_empty() {
            continue;
        }
        let (name, mat, col) = KINDS[k];
        parts.push(Part {
            name: name.into(),
            material: crate::build::material(mat, col, 1.0),
            mesh: m,
        });
    }
    (parts, counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ground_shape_decides_the_cover() {
        // steep ground is rock, a hollow with any noise above the middle is grass, a ridge
        // with low noise is bare
        assert_eq!(kind_at(35.0, 0.0, 0.9, true), Some(2));
        assert_eq!(kind_at(3.0, 6.0, 0.6, true), Some(0));
        assert_eq!(kind_at(3.0, -6.0, 0.3, true), None);
        // the same spot with no terrain: only the noise
        assert_eq!(kind_at(35.0, 0.0, 0.9, false), Some(0));
        assert_eq!(kind_at(0.0, 0.0, 0.5, false), Some(1));
        assert_eq!(kind_at(0.0, 0.0, 0.2, false), None);
    }

    #[test]
    fn a_thin_strip_inside_a_blob_still_takes_its_cells() {
        // a footway 1.4 m wide between y = 2.4 and 3.8: the 4 m cells start at -20, so their
        // centres sit at y = 2 and 6, outside the strip; every cell it passes through must be
        // taken all the same
        let footway = [[0.0, 2.4], [40.0, 2.4], [40.0, 3.8]];
        let mut t = Taken {
            lo: [-20.0, -20.0],
            nx: 20,
            ny: 20,
            cells: vec![false; 400],
        };
        t.mark(&footway);
        t.mark(&[[0.0, 2.4], [40.0, 3.8], [0.0, 3.8]]);
        // a fan triangle reaching over the strip from 10 m away is not clear
        assert!(!t.clear(&[[10.0, -8.0], [16.0, 12.0], [4.0, 12.0]]));
        // one beside it is
        assert!(t.clear(&[[10.0, -8.0], [16.0, -2.0], [4.0, -2.0]]));
    }

    #[test]
    fn noise_is_smooth_and_repeatable() {
        let a = noise(100.0, 200.0, 90.0);
        assert_eq!(a, noise(100.0, 200.0, 90.0));
        assert!((0.0..=1.0).contains(&a));
        assert!((noise(100.0, 200.0, 90.0) - noise(101.0, 200.0, 90.0)).abs() < 0.1);
    }
}

#[cfg(test)]
mod scan_vs_sat {
    use super::*;

    /// The test the scanline replaced: every cell of the triangle's box, less those a
    /// triangle edge separates (a separating-axis test).
    fn sat(t: &Taken, p: &[P2]) -> Vec<(usize, usize)> {
        let (x0, x1) = (
            p[0][0].min(p[1][0]).min(p[2][0]),
            p[0][0].max(p[1][0]).max(p[2][0]),
        );
        let (y0, y1) = (
            p[0][1].min(p[1][1]).min(p[2][1]),
            p[0][1].max(p[1][1]).max(p[2][1]),
        );
        let c0 = (((x0 - t.lo[0]) / CELL).floor() as i64).max(0);
        let c1 = (((x1 - t.lo[0]) / CELL).floor() as i64).min(t.nx as i64 - 1);
        let r0 = (((y0 - t.lo[1]) / CELL).floor() as i64).max(0);
        let r1 = (((y1 - t.lo[1]) / CELL).floor() as i64).min(t.ny as i64 - 1);
        let mut out = Vec::new();
        for r in r0..=r1 {
            for c in c0..=c1 {
                let bx = t.lo[0] + c as f64 * CELL;
                let by = t.lo[1] + r as f64 * CELL;
                let corners = [
                    [bx, by],
                    [bx + CELL, by],
                    [bx, by + CELL],
                    [bx + CELL, by + CELL],
                ];
                let apart = (0..3).any(|k| {
                    let (a, b, o) = (p[k], p[(k + 1) % 3], p[(k + 2) % 3]);
                    let side =
                        |q: P2| (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
                    let so = side(o);
                    so != 0.0 && corners.iter().all(|&q| side(q) * so < 0.0)
                });
                if !apart {
                    out.push((c as usize, r as usize));
                }
            }
        }
        out
    }

    #[test]
    fn the_scanline_marks_what_the_triangle_covers() {
        let t = Taken {
            lo: [0.0, 0.0],
            nx: 50,
            ny: 50,
            cells: vec![false; 2500],
        };
        let mut seed = 12345u64;
        let mut rnd = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) as f64 / (1u64 << 31) as f64) * 180.0 + 10.0
        };
        for i in 0..60000 {
            let mut p = [[rnd(), rnd()], [rnd(), rnd()], [rnd(), rnd()]];
            match i % 3 {
                // an edge on a cell line
                1 => {
                    p[0][1] = (p[0][1] / 4.0).round() * 4.0;
                    p[1][1] = p[0][1];
                }
                // reaching past the grid
                2 => p[0] = [p[0][0] - 60.0, p[0][1] + 70.0],
                _ => {}
            }
            let mut a = sat(&t, &p);
            let mut b = t.cells_under(&p);
            a.sort();
            b.sort();
            assert_eq!(a, b, "{p:?}");
        }
    }

    #[test]
    fn a_roof_takes_the_ground_under_it_and_rooftop_clutter_does_not() {
        // a 20 x 20 m roof at 6 m over (8, 8)-(28, 28), and rooftop clutter over open ground
        let part = |name: &str, x0: f32, x1: f32| {
            let mut m = Mesh::default();
            m.quad([x0, x0, 6.0], [x1, x0, 6.0], [x1, x1, 6.0], [x0, x1, 6.0]);
            Part {
                name: name.into(),
                material: crate::build::material("roof", [0.5, 0.3, 0.2], 0.8),
                mesh: m,
            }
        };
        let scene = Scene {
            parts: vec![
                part("roofs_c45a3a", 8.0, 28.0),
                part("rooftop_heaters", 40.0, 60.0),
            ],
            ..Default::default()
        };
        let t = Taken::of(&scene, [0.0, 0.0], [80.0, 80.0]);
        // the middle of the roof (cell 4, 4: 16-20 m) is taken; under the clutter is not
        assert!(t.cells[4 * t.nx + 4]);
        assert!(!t.cells[12 * t.nx + 12]);
    }

    #[test]
    fn a_wall_seen_from_above_marks_its_line_not_its_box() {
        // a wall from above is a triangle with no area: the old test could not separate any
        // cell from it and took the whole box; the scanline takes the cells along the line
        let t = Taken {
            lo: [0.0, 0.0],
            nx: 50,
            ny: 50,
            cells: vec![false; 2500],
        };
        let (a, b) = ([181.0, 16.0], [19.0, 172.0]);
        let cells = t.cells_under(&[a, b, b]);
        assert!(sat(&t, &[a, b, b]).len() > 1000);
        assert!(cells.len() < 100, "{}", cells.len());
        // every cell the line passes through is there
        for k in 0..=400 {
            let s = k as f64 / 400.0;
            let q = [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s];
            let c = (
                (q[0] / CELL).floor() as usize,
                (q[1] / CELL).floor() as usize,
            );
            assert!(cells.contains(&c), "{c:?}");
        }
    }
}
