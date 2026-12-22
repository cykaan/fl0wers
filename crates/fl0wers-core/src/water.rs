// SPDX-License-Identifier: MIT OR Apache-2.0
//! Depth and shore for the water of the map: lakes, rivers and the sea get darker away from
//! their banks, and a strip of bare shore round them. The map gives no depths: how dark the
//! water is follows only how far the nearest bank is. The water surfaces themselves stay as
//! they are; everything here lies just above or just below them.

use crate::build::{Part, Scene};
use crate::contour::{distances, surface, Grid};
use crate::mesh::Mesh;

type P2 = [f64; 2];

const MID: [f32; 3] = [0.25, 0.44, 0.62];
const DEEP: [f32; 3] = [0.20, 0.375, 0.56];
const SHORE: [f32; 3] = [0.64, 0.59, 0.48];

/// How far from the bank the water turns darker, and darker still.
const MID_FROM: f32 = 6.0;
const DEEP_FROM: f32 = 20.0;

/// The parts that are open water.
pub fn is_water(name: &str) -> bool {
    name == "ground_water" || name == "ground_sea"
}

/// Marsh, mud, sand and rock lie over the sea where the tide covers them: no open water.
pub fn is_shoal(name: &str) -> bool {
    matches!(
        name,
        "ground_wetland" | "ground_mud" | "ground_sand" | "ground_outcrop"
    )
}

/// The darker water and the shore of `scene`, between `lo` and `hi`, on the ground `gz`.
/// `terrain` is the ground's mesh where it has heights: it is let down under the water, as a
/// height grid's small errors would lift the bed through a level lake.
pub fn depths(
    scene: &Scene,
    lo: P2,
    hi: P2,
    gz: &dyn Fn(f64, f64) -> f64,
    terrain: Option<&mut Mesh>,
    plan: Option<&crate::banks::Plan>,
) -> Vec<Part> {
    let flat = terrain.is_none();
    if let Some(p) = plan {
        return on_plan(p);
    }
    let step = ((hi[0] - lo[0]).max(hi[1] - lo[1]) / 900.0).max(2.0);
    // anchored to whole steps of the level's frame, not to its edge
    let lo = [(lo[0] / step).floor() * step, (lo[1] / step).floor() * step];
    let nx = ((hi[0] - lo[0]) / step).ceil().max(1.0) as usize;
    let ny = ((hi[1] - lo[1]) / step).ceil().max(1.0) as usize;
    // how high the water stands in each cell; NAN on land
    let mut level = vec![f32::NAN; nx * ny];
    let mut any = false;
    let read = |part: &Part, level: &mut [f32]| {
        let m = &part.mesh;
        let mut any = false;
        for t in m.indices.as_chunks::<3>().0 {
            let p = t.map(|i| {
                let q = m.positions[i as usize];
                [
                    (q[0] as f64 - lo[0]) / step - 0.5,
                    (q[1] as f64 - lo[1]) / step - 0.5,
                    q[2] as f64,
                ]
            });
            any |= mark(level, nx, ny, &p);
        }
        any
    };
    for part in scene.parts.iter().filter(|p| is_water(&p.name)) {
        any |= read(part, &mut level);
    }
    if !any {
        return Vec::new();
    }
    let mut shoal = vec![f32::NAN; nx * ny];
    for part in scene.parts.iter().filter(|p| is_shoal(&p.name)) {
        read(part, &mut shoal);
    }
    for (z, s) in level.iter_mut().zip(&shoal) {
        if !s.is_nan() {
            *z = f32::NAN;
        }
    }
    let wet: Vec<bool> = level.iter().map(|z| !z.is_nan()).collect();
    let dry: Vec<bool> = wet.iter().map(|w| !w).collect();
    let (to_dry, to_wet) = (distances(&dry, nx, ny), distances(&wet, nx, ny));
    // metres from the bank, below zero on land; smoothed, as the cells have corners
    let mut d: Vec<f32> = (0..nx * ny)
        .map(|k| {
            let c = if wet[k] {
                to_dry[k] - 0.5
            } else {
                0.5 - to_wet[k]
            };
            (c * step as f32).clamp(-60.0, 60.0)
        })
        .collect();
    for _ in 0..2 {
        d = blur(&d, nx, ny);
    }
    let cell = |x: f64, y: f64| -> Option<usize> {
        let (c, r) = ((x - lo[0]) / step, (y - lo[1]) / step);
        (c >= 0.0 && r >= 0.0 && c < nx as f64 && r < ny as f64)
            .then(|| r as usize * nx + c as usize)
    };
    if let Some(ground) = terrain {
        for q in &mut ground.positions {
            if let Some(k) = cell(q[0] as f64, q[1] as f64).filter(|&k| wet[k]) {
                // a metre or so deep in the middle, shallow at the bank
                q[2] = q[2].min(level[k] - (0.15 + d[k].max(0.0) * 0.1).min(1.5));
            }
        }
    }
    // on the water where there is any, else on the ground
    let top = |x: f64, y: f64| -> f64 {
        cell(x, y)
            .map(|k| level[k])
            .filter(|z| !z.is_nan())
            .map_or_else(|| gz(x, y) + 0.05, |z| z as f64)
    };
    let g = Grid {
        lo: [lo[0] + step / 2.0, lo[1] + step / 2.0],
        nx,
        ny,
        step,
    };
    let run = if flat { usize::MAX } else { 2 };
    let mut out = Vec::new();
    let mut add = |name: &str, mat: &str, col, rough, v: Vec<[f32; 2]>, up: f64| {
        let mesh = surface(&g, &v, run, &|x, y| top(x, y) + up);
        if !mesh.indices.is_empty() {
            out.push(Part {
                name: name.into(),
                material: crate::build::material(mat, col, rough),
                mesh,
            });
        }
    };
    let bed = |k: usize| d[k];
    // under the water's edge (0.05), over grass and woods, under roads and squares
    let shore = (0..nx * ny).map(|k| [bed(k) + 2.6, 1.6 - bed(k)]).collect();
    add("ground_shore", "shore", SHORE, 1.0, shore, -0.015);
    let mid = (0..nx * ny)
        .map(|k| [bed(k) - MID_FROM, DEEP_FROM - bed(k)])
        .collect();
    add("ground_water_mid", "water_mid", MID, 0.1, mid, 0.03);
    let deep = (0..nx * ny).map(|k| [bed(k) - DEEP_FROM, 1.0]).collect();
    add("ground_water_deep", "water_deep", DEEP, 0.1, deep, 0.03);
    out
}

/// The same over water that lies below the ground (banks.rs), from its plan. The shore is
/// left to the banks; past the end of the map data the water itself is added.
fn on_plan(p: &crate::banks::Plan) -> Vec<Part> {
    use crate::features::C_WATER;
    let z = 0.05 - crate::banks::SINK;
    let c = p.clip;
    let past = |k: usize| {
        let q = p.g.at(k % p.g.nx, k / p.g.nx);
        (c[0] - q[0])
            .max(c[1] - q[1])
            .max(q[0] - c[2])
            .max(q[1] - c[3]) as f32
    };
    let band =
        |from: f32, to: f32| -> Vec<[f32; 2]> { p.d.iter().map(|d| [d - from, to - d]).collect() };
    let beyond = (0..p.d.len())
        .map(|k| [p.d[k] + 0.6, past(k) + 0.5])
        .collect();
    [
        // under the bank's line, which the water's own outline meets only roughly
        (
            "ground_water_edge",
            "water",
            C_WATER,
            band(-0.6, 0.8),
            -0.02,
        ),
        ("ground_water_past", "water", C_WATER, beyond, -0.02),
        (
            "ground_water_mid",
            "water_mid",
            MID,
            band(MID_FROM, DEEP_FROM),
            0.03,
        ),
        (
            "ground_water_deep",
            "water_deep",
            DEEP,
            band(DEEP_FROM, 1e9),
            0.03,
        ),
    ]
    .into_iter()
    .filter_map(|(name, mat, col, v, up): (_, _, _, Vec<[f32; 2]>, f64)| {
        let mesh = surface(&p.g, &v, usize::MAX, &|_, _| z + up);
        (!mesh.indices.is_empty()).then(|| Part {
            name: name.into(),
            material: crate::build::material(mat, col, 0.1),
            mesh,
        })
    })
    .collect()
}

/// Set the cells whose middle lies in the triangle (in cells, middles on whole numbers) to its
/// height there; the higher one where two meet.
fn mark(cells: &mut [f32], nx: usize, ny: usize, p: &[[f64; 3]; 3]) -> bool {
    let (y0, y1) = p
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q[1]), b.max(q[1])));
    // the plane through it
    let (u, v) = (
        [0, 1, 2].map(|k| p[1][k] - p[0][k]),
        [0, 1, 2].map(|k| p[2][k] - p[0][k]),
    );
    let det = u[0] * v[1] - u[1] * v[0];
    if det.abs() < 1e-9 {
        return false;
    }
    let sx = (u[2] * v[1] - v[2] * u[1]) / det;
    let sy = (v[2] * u[0] - u[2] * v[0]) / det;
    let mut any = false;
    let (r0, r1) = (y0.ceil().max(0.0), y1.floor().min(ny as f64 - 1.0));
    let mut y = r0;
    while y <= r1 {
        let (mut a, mut b) = (f64::MAX, f64::MIN);
        for k in 0..3 {
            let (u, v) = (p[k], p[(k + 1) % 3]);
            if (u[1] <= y) != (v[1] <= y) {
                let x = u[0] + (v[0] - u[0]) * (y - u[1]) / (v[1] - u[1]);
                a = a.min(x);
                b = b.max(x);
            }
        }
        let (c0, c1) = (a.ceil().max(0.0), b.floor().min(nx as f64 - 1.0));
        if c0 <= c1 {
            let row = y as usize * nx;
            for c in c0 as usize..=c1 as usize {
                let z = (p[0][2] + sx * (c as f64 - p[0][0]) + sy * (y - p[0][1])) as f32;
                let at = &mut cells[row + c];
                *at = at.max(z); // (NAN gives way)
            }
            any = true;
        }
        y += 1.0;
    }
    any
}

/// The mean of each value and the eight round it.
fn blur(v: &[f32], nx: usize, ny: usize) -> Vec<f32> {
    let line = |v: &[f32], stride: usize, n: usize, k: usize, i: usize| {
        let a = if i > 0 { v[k - stride] } else { v[k] };
        let b = if i + 1 < n { v[k + stride] } else { v[k] };
        (a + v[k] + b) / 3.0
    };
    let h: Vec<f32> = (0..nx * ny).map(|k| line(v, 1, nx, k, k % nx)).collect();
    (0..nx * ny).map(|k| line(&h, nx, ny, k, k / nx)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lake_darkens_away_from_its_banks() {
        let mut m = Mesh::default();
        m.quad(
            [-60.0, -40.0, 0.05],
            [60.0, -40.0, 0.05],
            [60.0, 40.0, 0.05],
            [-60.0, 40.0, 0.05],
        );
        let scene = Scene {
            parts: vec![Part {
                name: "ground_water".into(),
                material: crate::build::material("water", [0.3, 0.5, 0.7], 0.1),
                mesh: m,
            }],
            ..Default::default()
        };
        let parts = depths(
            &scene,
            [-100.0, -100.0],
            [100.0, 100.0],
            &|_, _| 0.0,
            None,
            None,
        );
        let size = |n: &str| {
            let p = parts.iter().find(|p| p.name == n).unwrap();
            let (lo, hi) = p.mesh.bounds().unwrap();
            (hi[0] - lo[0], hi[1] - lo[1])
        };
        let near =
            |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 2.5 && (a.1 - b.1).abs() < 2.5;
        assert!(near(size("ground_water_mid"), (108.0, 68.0)));
        assert!(near(size("ground_water_deep"), (80.0, 40.0)));
        assert!(near(size("ground_shore"), (125.0, 85.0)));
        // a bed that reaches through the water is let down under it, and only there
        let mut bed = crate::mesh::ground_grid([-90.0; 2], [90.0; 2], 10.0, |_, _| 0.3);
        depths(
            &scene,
            [-100.0; 2],
            [100.0; 2],
            &|_, _| 0.3,
            Some(&mut bed),
            None,
        );
        for q in &bed.positions {
            let inside = q[0].abs() < 58.0 && q[1].abs() < 38.0;
            let outside = q[0].abs() > 62.0 || q[1].abs() > 42.0;
            assert!(!inside || q[2] < 0.0, "{q:?}");
            assert!(!outside || q[2] == 0.3, "{q:?}");
        }
        // no water, nothing
        assert!(depths(
            &Scene::default(),
            [0.0; 2],
            [50.0; 2],
            &|_, _| 0.0,
            None,
            None
        )
        .is_empty());
    }
}
