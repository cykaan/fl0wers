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
use crate::contour::{distances, surface, Grid};
use crate::mesh::Mesh;

type P2 = [f64; 2];

/// One kind of cover: layer name, material name, colour.
pub const KINDS: [(&str, &str, [f32; 3]); 3] = [
    ("ground_grass", "ground_grass", [0.40, 0.50, 0.29]),
    ("ground_dry_grass", "ground_dry_grass", [0.58, 0.55, 0.37]),
    ("ground_rock", "ground_rock", [0.55, 0.52, 0.47]),
];

/// The same in a desert (roofland.rs), and the ground between them.
const DESERT: [(&str, [f32; 3]); 2] = [
    ("sand_pale", [0.78, 0.69, 0.51]),
    ("sand_coarse", [0.66, 0.56, 0.41]),
];
pub const DESERT_GROUND: [f32; 3] = [0.72, 0.63, 0.46];

/// What the ground at one spot is, from its slope (degrees), how much lower it lies than the
/// ground around it (m; positive in a hollow), and a noise value in 0..1. Two values: above
/// zero where it is bare rock, and how wet it is (0..1), which says grass, dry grass or soil.
fn nature(slope: f64, hollow: f64, noise: f64, terrain: bool) -> [f64; 2] {
    if !terrain {
        return [-1.0, noise];
    }
    // wetness: hollows wetter, ridges drier, the noise in between
    let wet = 0.55 * noise + 0.45 * (0.5 + (hollow / 8.0).clamp(-0.5, 0.5));
    let rock = (slope - 28.0).max((slope - 18.0).min((0.3 - wet) * 40.0));
    [rock, wet]
}

/// Wetter than this is grass, down to the second dry grass, below it bare soil.
const GRASS: f64 = 0.56;
const DRY: f64 = 0.42;

/// Smooth value noise in 0..1 with features about `scale` metres across, over one area.
pub(crate) struct Noise {
    scale: f64,
    lo: [i64; 2],
    nx: usize,
    v: Vec<f64>,
}

impl Noise {
    pub fn new(scale: f64, lo: P2, hi: P2) -> Noise {
        let a = lo.map(|x| (x / scale).floor() as i64);
        let b = hi.map(|x| (x / scale).floor() as i64 + 2);
        let v = (a[1]..=b[1])
            .flat_map(|y| (a[0]..=b[0]).map(move |x| (x, y)))
            .map(|(x, y)| {
                crate::seed::unit(
                    crate::seed::key_xy(x as f64 * 997.0, y as f64 * 991.0),
                    "ground.noise",
                )
            })
            .collect();
        Noise {
            scale,
            lo: a,
            nx: (b[0] - a[0] + 1) as usize,
            v,
        }
    }

    pub fn at(&self, x: f64, y: f64) -> f64 {
        let (fx, fy) = (x / self.scale, y / self.scale);
        let (tx, ty) = (fx - fx.floor(), fy - fy.floor());
        let s = |t: f64| t * t * (3.0 - 2.0 * t);
        let k = (fy.floor() as i64 - self.lo[1]) as usize * self.nx
            + (fx.floor() as i64 - self.lo[0]) as usize;
        let (a, b) = (self.v[k], self.v[k + 1]);
        let (c, d) = (self.v[k + self.nx], self.v[k + self.nx + 1]);
        let (u, v) = (s(tx), s(ty));
        a * (1.0 - u) * (1.0 - v) + b * u * (1.0 - v) + c * (1.0 - u) * v + d * u * v
    }
}

/// The ground's slope (degrees) and how much lower it lies than what is round it, on an 8 m
/// grid read between its points: heights are asked once per point.
struct Shape {
    lo: P2,
    nx: usize,
    v: Vec<[f64; 2]>,
}

impl Shape {
    const STEP: f64 = 8.0;

    fn new(lo: P2, hi: P2, gz: &dyn Fn(f64, f64) -> f64) -> Shape {
        const AROUND: usize = 7; // 56 m
        let s = Self::STEP;
        let nx = ((hi[0] - lo[0]) / s).ceil() as usize + 2;
        let ny = ((hi[1] - lo[1]) / s).ceil() as usize + 2;
        let wide = nx + 2 * AROUND;
        let h: Vec<f64> = (0..ny + 2 * AROUND)
            .flat_map(|j| (0..wide).map(move |i| (i, j)))
            .map(|(i, j)| {
                gz(
                    lo[0] + (i as f64 - AROUND as f64) * s,
                    lo[1] + (j as f64 - AROUND as f64) * s,
                )
            })
            .collect();
        let v = (0..ny)
            .flat_map(|j| (0..nx).map(move |i| (i, j)))
            .map(|(i, j)| {
                let at = |dx: i64, dy: i64| {
                    let (x, y) = ((i + AROUND) as i64 + dx, (j + AROUND) as i64 + dy);
                    h[y as usize * wide + x as usize]
                };
                let slope = ((at(1, 0) - at(-1, 0)) / (2.0 * s))
                    .hypot((at(0, 1) - at(0, -1)) / (2.0 * s))
                    .atan()
                    .to_degrees();
                let around = [
                    (7, 0),
                    (5, 5),
                    (0, 7),
                    (-5, 5),
                    (-7, 0),
                    (-5, -5),
                    (0, -7),
                    (5, -5),
                ]
                .iter()
                .map(|&(x, y)| at(x, y))
                .sum::<f64>()
                    / 8.0;
                [slope, around - at(0, 0)]
            })
            .collect();
        Shape { lo, nx, v }
    }

    fn at(&self, p: P2) -> [f64; 2] {
        let (fx, fy) = (
            (p[0] - self.lo[0]) / Self::STEP,
            (p[1] - self.lo[1]) / Self::STEP,
        );
        let (tx, ty) = (fx - fx.floor(), fy - fy.floor());
        let k = fy as usize * self.nx + fx as usize;
        [0, 1].map(|n| {
            let (a, b) = (self.v[k][n], self.v[k + 1][n]);
            let (c, d) = (self.v[k + self.nx][n], self.v[k + self.nx + 1][n]);
            (a * (1.0 - tx) + b * tx) * (1.0 - ty) + (c * (1.0 - tx) + d * tx) * ty
        })
    }
}

/// Which 4 m cells of the area something in the scene already covers.
pub(crate) struct Taken {
    pub lo: P2,
    pub nx: usize,
    pub ny: usize,
    pub cells: Vec<bool>,
}

pub(crate) const CELL: f64 = 4.0;

impl Taken {
    fn blank(lo: P2, hi: P2) -> Taken {
        let nx = ((hi[0] - lo[0]) / CELL).ceil().max(1.0) as usize;
        let ny = ((hi[1] - lo[1]) / CELL).ceil().max(1.0) as usize;
        Taken {
            lo,
            nx,
            ny,
            cells: vec![false; nx * ny],
        }
    }

    /// The cells open water lies on.
    fn by_water(scene: &Scene, lo: P2, hi: P2) -> Taken {
        let mut t = Taken::blank(lo, hi);
        for part in &scene.parts {
            if part.name.starts_with("ground_water") || part.name.starts_with("ground_sea") {
                t.mark_mesh(&part.mesh);
            }
        }
        t
    }

    fn mark_mesh(&mut self, m: &Mesh) {
        let at = |i: u32| {
            let q = m.positions[i as usize];
            [q[0] as f64, q[1] as f64]
        };
        for tri in m.indices.chunks(3).filter(|t| t.len() == 3) {
            self.mark(&[at(tri[0]), at(tri[1]), at(tri[2])]);
        }
    }

    fn of(scene: &Scene, lo: P2, hi: P2) -> Taken {
        Taken::but(scene, lo, hi, None)
    }

    /// Whether something covers the ground here; so does what lies beyond the edge.
    pub fn at(&self, p: P2) -> bool {
        let c = [0, 1].map(|k| ((p[k] - self.lo[k]) / CELL).floor());
        c[0] < 0.0
            || c[1] < 0.0
            || c[0] >= self.nx as f64
            || c[1] >= self.ny as f64
            || self.cells[c[1] as usize * self.nx + c[0] as usize]
    }

    /// The cells the part called `name` lies on.
    pub fn only(scene: &Scene, lo: P2, hi: P2, name: &str) -> Taken {
        let mut t = Taken::blank(lo, hi);
        for part in scene.parts.iter().filter(|p| p.name == name) {
            t.mark_mesh(&part.mesh);
        }
        t
    }

    /// What covers the ground, but for the part called `free`.
    pub fn but(scene: &Scene, lo: P2, hi: P2, free: Option<&str>) -> Taken {
        let mut t = Taken::blank(lo, hi);
        for part in &scene.parts {
            // the ground itself, and trees (grass grows under them), do not take ground
            // what never touches the ground (windows, insides, paint on roads already marked,
            // wires) is skipped: the walls and roads below it mark the same ground. Roofs do
            // take it: seen from above a wall is only a line, so without its roof a building's
            // inside was left open to grass
            const ABOVE: [&str; 10] = [
                "rooftop_",
                "facade_",
                "parapets",
                "interior_",
                "power_wires",
                "overhead_wires",
                "lane_markings",
                "zebra",
                "domes",
                // (the bed under lowered water spans the whole level, below the ground)
                "water_bed",
            ];
            if part.name == "ground"
                || Some(part.name.as_str()) == free
                || part.name.starts_with("tree")
                || part.name.starts_with("ground_grass")
                || part.name.starts_with("ground_dry_grass")
                || part.name.starts_with("ground_rock")
                || ABOVE.iter().any(|a| part.name.starts_with(a))
            {
                continue;
            }
            t.mark_mesh(&part.mesh);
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

    fn set(&mut self, q: P2) {
        let (c, r) = (
            ((q[0] - self.lo[0]) / CELL).floor(),
            ((q[1] - self.lo[1]) / CELL).floor(),
        );
        if c >= 0.0 && r >= 0.0 && (c as usize) < self.nx && (r as usize) < self.ny {
            self.cells[r as usize * self.nx + c as usize] = true;
        }
    }
}

/// What was added, for the report: square metres of each.
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Counts {
    pub grass: usize,
    pub dry_grass: usize,
    pub rock: usize,
}

/// Cover on the open ground of `scene` between `lo` and `hi`, on the ground `gz`. `terrain`
/// says whether `gz` holds real heights. The kinds meet along smooth lines and never overlap,
/// and keep a couple of metres off everything else.
pub fn patches(
    scene: &Scene,
    lo: P2,
    hi: P2,
    gz: &dyn Fn(f64, f64) -> f64,
    terrain: bool,
    desert: bool,
) -> (Vec<Part>, Counts) {
    // the raster (4 m) is anchored to whole multiples of 44 m in the level's frame, not to the
    // scene's edge: removing a building at the edge must not move the cover in the level
    let (area_lo, area_hi) = (lo, hi);
    let lo = [(lo[0] / 44.0).floor() * 44.0, (lo[1] / 44.0).floor() * 44.0];
    let mut taken = Taken::of(scene, lo, hi);
    let (nx, ny) = (taken.nx, taken.ny);
    // no ground beyond the edges
    for r in 0..ny {
        for c in 0..nx {
            let (x, y) = (lo[0] + c as f64 * CELL, lo[1] + r as f64 * CELL);
            if x < area_lo[0] || y < area_lo[1] || x + CELL > area_hi[0] || y + CELL > area_hi[1] {
                taken.cells[r * nx + c] = true;
            }
        }
    }
    let far = distances(&taken.cells, nx, ny);
    // a town of many kilometres is drawn from every second or third cell
    let every = ((nx.max(ny) as f64 / 700.0).ceil() as usize).clamp(1, 3);
    let g = Grid {
        lo: [lo[0] + CELL / 2.0, lo[1] + CELL / 2.0],
        nx: nx.div_ceil(every),
        ny: ny.div_ceil(every),
        step: CELL * every as f64,
    };
    let shape = terrain.then(|| Shape::new(lo, hi, gz));
    // large patches with a wavy edge
    let (broad, fine) = (Noise::new(95.0, lo, hi), Noise::new(27.0, lo, hi));
    // per point: rock, grass, dry grass (each above zero inside), and room to the nearest thing
    let v: Vec<[f32; 4]> = (0..g.nx * g.ny)
        .map(|k| {
            let (i, j) = (k % g.nx, k / g.nx);
            // (a taken cell reaches 0.71 of a cell from its middle, and half way between two
            // points it may be that much nearer)
            let room = (far[j * every * nx + i * every] - 0.7 - 0.5 * every as f32) * CELL as f32;
            if room < -(g.step as f32) * 1.5 {
                return [-1.0, -1.0, -1.0, room];
            }
            let p = g.at(i, j);
            let n = 0.68 * broad.at(p[0], p[1]) + 0.32 * fine.at(p[0], p[1]);
            let [slope, hollow] = shape.as_ref().map_or([0.0; 2], |s| s.at(p));
            let [rock, wet] = nature(slope, hollow, n, terrain);
            [
                rock as f32,
                ((wet - GRASS) * 50.0) as f32,
                ((wet - DRY) * 50.0) as f32,
                room,
            ]
        })
        .collect();
    let run = if terrain { 1 } else { usize::MAX };
    let z = |x: f64, y: f64| gz(x, y) + 0.04;
    let pick = |f: &dyn Fn(&[f32; 4]) -> [f32; 4]| -> Mesh {
        surface(&g, &v.iter().map(f).collect::<Vec<_>>(), run, &z)
    };
    let meshes = [
        pick(&|a| [a[1], -a[0], a[3], 1.0]),
        pick(&|a| [a[2], -a[1], -a[0], a[3]]),
        pick(&|a| [a[0], a[3], 1.0, 1.0]),
    ];
    let m2 = |k: usize| crate::contour::area(&meshes[k]) as usize;
    let counts = Counts {
        grass: m2(0),
        dry_grass: m2(1),
        rock: m2(2),
    };
    let mut parts = Vec::new();
    for (k, m) in meshes.into_iter().enumerate() {
        if m.indices.is_empty() {
            continue;
        }
        let (name, mut mat, mut col) = KINDS[k];
        // where next to nothing grows, the patches are sand, finer and coarser
        if desert && k < 2 {
            (mat, col) = DESERT[k];
        }
        parts.push(Part {
            name: name.into(),
            material: crate::build::material(mat, col, 1.0),
            mesh: m,
        });
    }
    (parts, counts)
}

pub const YARDS: &str =
    "square metres of paved ground between town buildings, guessed (--no-guessed-paving)";

/// The raster a level's gardens are laid out on: the cells they must keep off (water, beyond the
/// edge), and those the map has a surface of its own on.
pub(crate) fn plots(scene: &Scene, area_lo: P2, area_hi: P2) -> (Taken, Taken) {
    let lo = [
        (area_lo[0] / 44.0).floor() * 44.0,
        (area_lo[1] / 44.0).floor() * 44.0,
    ];
    let mut off = Taken::by_water(scene, lo, area_hi);
    for r in 0..off.ny {
        for c in 0..off.nx {
            let p = [lo[0] + c as f64 * CELL, lo[1] + r as f64 * CELL];
            if (0..2).any(|k| p[k] < area_lo[k] || p[k] + CELL > area_hi[k]) {
                off.cells[r * off.nx + c] = true;
            }
        }
    }
    let mut covers = Taken::blank(lo, area_hi);
    for part in &scene.parts {
        if part.name.starts_with("ground_") {
            covers.mark_mesh(&part.mesh);
        }
    }
    (off, covers)
}

/// The hard ground of a built-up quarter: yards, passages and forecourts, where the map draws
/// nothing between buildings that stand close together. It lies under every other surface, so
/// only what is left bare shows it. A guess: a quarter of the ground within 30 m built on, and
/// four buildings or more within 54 m. Kept off the water. None where nothing is that dense.
pub fn yards(
    scene: &Scene,
    outlines: &[&[P2]],
    gardens: &[f32],
    lo: P2,
    hi: P2,
    gz: &dyn Fn(f64, f64) -> f64,
    terrain: bool,
) -> Option<(Part, usize)> {
    const REACH: usize = 7; // cells: 30 m each way
    const BUILT: f32 = 0.24;
    const WIDER: usize = 13; // for counting them: 54 m
    const SEVERAL: f32 = 3.5;
    let (area_lo, area_hi) = (lo, hi);
    let lo = [(lo[0] / 44.0).floor() * 44.0, (lo[1] / 44.0).floor() * 44.0];
    let water = Taken::by_water(scene, lo, hi);
    let (nx, ny) = (water.nx, water.ny);
    let mut off = water.cells;
    let (mut built, mut count) = (vec![0f32; nx * ny], vec![0f32; nx * ny]);
    let mid = |c: usize, r: usize| {
        [
            lo[0] + (c as f64 + 0.5) * CELL,
            lo[1] + (r as f64 + 0.5) * CELL,
        ]
    };
    for r in 0..ny {
        for c in 0..nx {
            let p = mid(c, r);
            if (0..2).any(|k| p[k] - CELL / 2.0 < area_lo[k] || p[k] + CELL / 2.0 > area_hi[k]) {
                off[r * nx + c] = true;
            }
        }
    }
    for ring in outlines.iter().filter(|r| r.len() > 2) {
        let (mut a, mut b) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in ring.iter() {
            for k in 0..2 {
                a[k] = a[k].min(p[k]);
                b[k] = b[k].max(p[k]);
            }
        }
        let cell = |v: f64, k: usize, n: usize| {
            (((v - lo[k]) / CELL).floor().max(0.0) as usize).min(n.saturating_sub(1))
        };
        if b[0] < lo[0] || b[1] < lo[1] || a[0] > area_hi[0] || a[1] > area_hi[1] {
            continue;
        }
        for r in cell(a[1], 1, ny)..=cell(b[1], 1, ny) {
            for c in cell(a[0], 0, nx)..=cell(b[0], 0, nx) {
                if crate::roof::contains(ring, mid(c, r)) {
                    built[r * nx + c] = 1.0;
                }
            }
        }
        // (sheds and kiosks do not make a town)
        if crate::mesh::signed_area(ring).abs() > 40.0 {
            let (x, y) = ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0);
            count[cell(y, 1, ny) * nx + cell(x, 0, nx)] += 1.0;
        }
    }
    let share = around(&built, nx, ny, REACH);
    let several = around(&count, nx, ny, WIDER);
    let side = (2 * REACH + 1) as f32;
    let far = distances(&off, nx, ny);
    let v: Vec<[f32; 4]> = (0..nx * ny)
        .map(|k| {
            [
                (share[k] / (side * side) - BUILT) * 100.0,
                (several[k] - SEVERAL) * 4.0,
                (far[k] - 0.7) * CELL as f32,
                // (lawns, not yards, round detached houses: gardens.rs)
                gardens.get(k).map_or(1.0, |g| -g),
            ]
        })
        .collect();
    let g = Grid {
        lo: mid(0, 0),
        nx,
        ny,
        step: CELL,
    };
    let lift = if terrain { 0.03 } else { 0.012 };
    let run = if terrain { 1 } else { usize::MAX };
    let mesh = surface(&g, &v, run, &|x, y| gz(x, y) + lift);
    let m2 = crate::contour::area(&mesh) as usize;
    (m2 > 0).then(|| {
        let part = Part {
            name: "ground_yards".into(),
            material: crate::build::material("yard", [0.60, 0.58, 0.53], 1.0),
            mesh,
        };
        (part, m2)
    })
}

/// The sum of `v` over the square of cells `reach` each way round every cell.
pub(crate) fn around(v: &[f32], nx: usize, ny: usize, reach: usize) -> Vec<f32> {
    let pass = |v: &[f32], n: usize, lines: usize, at: &dyn Fn(usize, usize) -> usize| {
        let mut out = vec![0f32; v.len()];
        for l in 0..lines {
            let mut sum: f32 = (0..reach.min(n)).map(|i| v[at(i, l)]).sum();
            for i in 0..n {
                if i + reach < n {
                    sum += v[at(i + reach, l)];
                }
                if i > reach {
                    sum -= v[at(i - reach - 1, l)];
                }
                out[at(i, l)] = sum;
            }
        }
        out
    };
    let h = pass(v, nx, ny, &|i, l| l * nx + i);
    pass(&h, ny, nx, &|i, l| i * nx + l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ground_shape_decides_the_cover() {
        // steep ground is rock, a hollow with any noise above the middle is grass, a ridge
        // with low noise is bare
        assert!(nature(35.0, 0.0, 0.9, true)[0] > 0.0);
        let [rock, wet] = nature(3.0, 6.0, 0.6, true);
        assert!(rock < 0.0 && wet > GRASS);
        assert!(nature(3.0, -6.0, 0.3, true)[1] < DRY);
        // the same spot with no terrain: only the noise
        assert_eq!(nature(35.0, 0.0, 0.9, false), [-1.0, 0.9]);
    }

    #[test]
    fn close_buildings_have_hard_ground_between_them() {
        let scene = Scene::default();
        let block =
            |x: f64, y: f64| vec![[x, y], [x + 16.0, y], [x + 16.0, y + 16.0], [x, y + 16.0]];
        let grid = |apart: f64, n: usize| -> Vec<Vec<P2>> {
            (0..n * n)
                .map(|k| block((k % n) as f64 * apart, (k / n) as f64 * apart))
                .collect()
        };
        let m2 = |b: &[Vec<P2>]| {
            let b: Vec<&[P2]> = b.iter().map(|r| &r[..]).collect();
            yards(&scene, &b, &[], [-60.0; 2], [200.0; 2], &|_, _| 0.0, false).map_or(0, |y| y.1)
        };
        assert!(m2(&grid(24.0, 6)) > 5000, "{}", m2(&grid(24.0, 6)));
        // villas far apart, and one great hall on its own, stand on open ground
        assert_eq!(m2(&grid(50.0, 4)), 0);
        assert_eq!(
            m2(&[vec![[0.0; 2], [90.0, 0.0], [90.0; 2], [0.0, 90.0]]]),
            0
        );
        // the running sum is the plain one
        let v: Vec<f32> = (0..35).map(|k| (k % 4) as f32).collect();
        let s = around(&v, 7, 5, 2);
        let plain: f32 = (0..=3).flat_map(|r| &v[r * 7 + 1..r * 7 + 6]).sum();
        assert_eq!(s[7 + 3], plain);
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
        for c in 5..15 {
            assert!(t.cells[5 * 20 + c], "column {c}");
        }
    }

    #[test]
    fn noise_is_smooth_and_does_not_hang_on_the_area() {
        let a = Noise::new(90.0, [-50.0, -50.0], [300.0, 300.0]);
        let b = Noise::new(90.0, [-1000.0, -400.0], [800.0, 900.0]);
        let v = a.at(100.0, 200.0);
        assert_eq!(v, b.at(100.0, 200.0));
        assert!((0.0..=1.0).contains(&v));
        assert!((v - a.at(101.0, 200.0)).abs() < 0.1);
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

    #[test]
    fn the_bed_under_lowered_water_takes_no_ground() {
        let mut bed = Mesh::default();
        bed.quad(
            [0.0, 0.0, -2.4],
            [40.0, 0.0, -2.4],
            [40.0, 40.0, -2.4],
            [0.0, 40.0, -2.4],
        );
        let part = |name: &str| Scene {
            parts: vec![crate::build::Part {
                name: name.into(),
                material: crate::build::Material {
                    name: "x".into(),
                    color: [0.5; 3],
                    roughness: 1.0,
                },
                mesh: bed.clone(),
            }],
            ..Default::default()
        };
        let (lo, hi) = ([0.0, 0.0], [40.0, 40.0]);
        assert!(!Taken::of(&part("water_bed"), lo, hi).at([20.0, 20.0]));
        assert!(Taken::of(&part("roads"), lo, hi).at([20.0, 20.0]));
        // beyond the edge nothing is free
        assert!(Taken::of(&part("water_bed"), lo, hi).at([-1.0, 20.0]));
    }
}
