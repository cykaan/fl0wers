// SPDX-License-Identifier: MIT OR Apache-2.0
//! Aged, abandoned and post-apocalyptic versions of a level: dirt and faded colours, broken
//! windows, ivy on walls, collapsed buildings with rubble, cracked and potholed roads with
//! weeds, abandoned cars and minibuses (dolmuş), burnt wrecks, barricades, litter and
//! overgrowth. All of it is generated from the map, repeatably from a seed.

use crate::build::{Material, Part, Scene};
use crate::facade::Rng;
use crate::mesh::{self, Mesh};
use crate::roof::P2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Preset {
    /// Eskimiş: dirt, cracks, some ivy and broken glass; still lived in.
    Aged,
    /// Terk edilmiş: years empty; ivy, broken windows, rusting cars, litter, weeds.
    Abandoned,
    /// Kıyamet sonrası: collapsed blocks and rubble, wrecks and burnt cars, barricades.
    Apocalyptic,
}

#[derive(Clone, Copy, Debug)]
pub struct Ruin {
    pub preset: Preset,
    /// 0..1, how far gone (scales every effect).
    pub level: f64,
    pub seed: u64,
}

impl Ruin {
    pub fn parse(s: &str) -> Option<Preset> {
        Some(match s.to_lowercase().as_str() {
            "aged" | "old" | "eski" | "eskimis" | "eskimiş" => Preset::Aged,
            "abandoned" | "terk" | "terkedilmis" | "terk edilmiş" => Preset::Abandoned,
            "apocalyptic" | "apocalypse" | "post-apocalyptic" | "kiyamet" | "kıyamet" => {
                Preset::Apocalyptic
            }
            _ => return None,
        })
    }
}

/// What the ruin pass needs from the build.
pub struct Input<'a> {
    /// (way, footprint CCW, ground z, wall top z)
    pub buildings: &'a [(i64, Vec<P2>, f64, f64)],
    /// (centre line, width, height above ground of the road surface)
    pub roads: &'a [(Vec<P2>, f64, f64)],
    pub gz: &'a dyn Fn(f64, f64) -> f64,
}

struct Knobs {
    grime: f64,
    ivy: f64,
    broken: f64,
    collapse: f64,
    cracks: f64,
    cars: f64,
    burnt: f64,
    litter: f64,
    barricades: f64,
    growth: f64,
}

fn knobs(r: &Ruin) -> Knobs {
    let l = r.level.clamp(0.0, 1.0);
    let k = |aged: f64, aband: f64, apoc: f64| {
        l * match r.preset {
            Preset::Aged => aged,
            Preset::Abandoned => aband,
            Preset::Apocalyptic => apoc,
        }
    };
    Knobs {
        grime: k(0.35, 0.6, 0.8),
        ivy: k(0.12, 0.45, 0.6),
        broken: k(0.04, 0.35, 0.7),
        collapse: k(0.0, 0.05, 0.3),
        cracks: k(0.4, 0.7, 1.0),
        cars: k(0.0, 0.6, 1.0),
        burnt: k(0.0, 0.05, 0.35),
        litter: k(0.2, 0.7, 1.0),
        barricades: k(0.0, 0.0, 0.6),
        growth: k(0.2, 0.7, 1.0),
    }
}

/// Counts of what was added, for the report.
#[derive(Default, Debug, Clone)]
pub struct Report {
    pub collapsed: usize,
    pub ivy_walls: usize,
    pub broken_windows: usize,
    pub cracks: usize,
    pub potholes: usize,
    pub cars: usize,
    pub burnt: usize,
    pub minibuses: usize,
    pub barricades: usize,
    pub rubble: usize,
    pub litter: usize,
    pub plants: usize,
    /// Where wrecks and rubble stand (x, y, z, heading degrees, kind) - good cover for gameplay.
    pub cover: Vec<([f64; 3], f64, &'static str)>,
}

fn mix(c: [f32; 3], to: [f32; 3], t: f64) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0) as f32;
    [
        c[0] + (to[0] - c[0]) * t,
        c[1] + (to[1] - c[1]) * t,
        c[2] + (to[2] - c[2]) * t,
    ]
}

fn noise(x: f64, y: f64, seed: u64) -> f64 {
    // smooth-ish value noise from a few sines: enough for jagged tops and patches
    let s = (seed % 1000) as f64 * 0.37;
    ((x * 0.31 + s).sin() * (y * 0.27 - s).cos()
        + (x * 0.11 - y * 0.13 + s * 1.7).sin() * 0.6
        + ((x + y) * 0.57 + s).sin() * 0.25)
        / 1.85
}

#[allow(clippy::too_many_arguments)]
fn cube(m: &mut Mesh, cx: f64, cy: f64, z0: f64, sx: f64, sy: f64, h: f64, yaw: f64) {
    let (c, s) = (yaw.cos(), yaw.sin());
    let r: Vec<P2> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .iter()
        .map(|(a, b)| {
            let (dx, dy) = (a * sx / 2.0, b * sy / 2.0);
            [cx + dx * c - dy * s, cy + dx * s + dy * c]
        })
        .collect();
    if let Some(x) = mesh::extrude(&r, z0, z0 + h) {
        m.append(&x);
    }
}

/// A tuft: an n-sided pyramid (grass, weeds, bushes).
#[allow(clippy::too_many_arguments)]
fn tuft(m: &mut Mesh, cx: f64, cy: f64, z: f64, r: f64, h: f64, n: usize, twist: f64) {
    let f = |x: f64, y: f64, z: f64| [x as f32, y as f32, z as f32];
    let top = f(cx, cy, z + h);
    for i in 0..n {
        let a0 = twist + i as f64 / n as f64 * std::f64::consts::TAU;
        let a1 = twist + (i + 1) as f64 / n as f64 * std::f64::consts::TAU;
        let p0 = f(cx + r * a0.cos(), cy + r * a0.sin(), z);
        let p1 = f(cx + r * a1.cos(), cy + r * a1.sin(), z);
        m.tri(p0, p1, top);
    }
}

fn point_in(ring: &[P2], p: P2) -> bool {
    crate::roof::contains(ring, p)
}

fn near_ring(ring: &[P2], p: P2, d: f64) -> bool {
    point_in(ring, p) || crate::roof::dist_to_ring(ring, p) < d
}

fn is_building_part(name: &str) -> bool {
    name.starts_with("walls_")
        || name.starts_with("roofs_")
        // solar heaters, tanks and antennas fall with their roof
        || name.starts_with("rooftop_")
        || name.starts_with("facade_")
        || name.starts_with("domes")
        || name.starts_with("minaret")
        || name.starts_with("interior_")
}

/// Clip triangles of `m` lying over `ring` (by centre) at height cut(x, y); keep what is below.
fn clip_over(m: &Mesh, ring: &[P2], cut: &dyn Fn(f64, f64) -> f64) -> (Mesh, bool) {
    let mut out = Mesh::default();
    let mut changed = false;
    let pos = &m.positions;
    for t in m.indices.chunks(3) {
        let v = [pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]];
        let cx = (v[0][0] + v[1][0] + v[2][0]) as f64 / 3.0;
        let cy = (v[0][1] + v[1][1] + v[2][1]) as f64 / 3.0;
        if !near_ring(ring, [cx, cy], 1.6) {
            let n = [
                m.normals[t[0] as usize],
                m.normals[t[1] as usize],
                m.normals[t[2] as usize],
            ];
            let base = out.positions.len() as u32;
            for k in 0..3 {
                out.positions.push(v[k]);
                out.normals.push(n[k]);
            }
            out.indices.extend_from_slice(&[base, base + 1, base + 2]);
            continue;
        }
        let z = cut(cx, cy) as f32;
        let mut poly: Vec<[f32; 3]> = Vec::new();
        for i in 0..3 {
            let (a, b) = (v[i], v[(i + 1) % 3]);
            let (ia, ib) = (a[2] <= z, b[2] <= z);
            if ia {
                poly.push(a);
            }
            if ia != ib {
                let k = (z - a[2]) / (b[2] - a[2]);
                poly.push([a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, z]);
            }
        }
        if poly.len() != 3 || v.iter().any(|p| p[2] > z) {
            changed = true;
        }
        for k in 1..poly.len().saturating_sub(1) {
            out.tri(poly[0], poly[k], poly[k + 1]);
        }
    }
    (out, changed)
}

/// Apply the ruin to a built scene. `inp` comes from the build; returns what was added.
pub fn apply(scene: &mut Scene, r: &Ruin, inp: &Input) -> Report {
    let k = knobs(r);
    let mut rep = Report::default();
    // every object draws from its own stream (see `seed`): one change does not reshuffle the rest
    let bkey = |way: i64, ring: &[P2]| {
        crate::seed::key_osm(way, ring.first().copied().unwrap_or([0.0, 0.0]))
    };
    let stream = |key: u64, stage: &str| Rng::new(crate::seed::of(key, stage, r.seed));
    let gz = inp.gz;

    // ---- 1. collapse: some buildings lose their upper part along a jagged line ----------
    let mut fallen: Vec<(usize, f64)> = Vec::new(); // (building index, cut height above ground)
    for (i, (way, ring, z0, top)) in inp.buildings.iter().enumerate() {
        let mut rng = stream(bkey(*way, ring), "ruin.collapse");
        if rng.unit() < k.collapse && top - z0 > 4.0 {
            let keep = 0.25 + rng.unit() * 0.45;
            fallen.push((i, (top - z0) * keep));
        }
    }
    if !fallen.is_empty() {
        for (bi, h) in &fallen {
            let (way, ring, z0, _) = &inp.buildings[*bi];
            let seed = r.seed.wrapping_add(*way as u64);
            let cut = |x: f64, y: f64| z0 + h + noise(x, y, seed) * 2.5;
            let interior = format!("interior_{way}_");
            for p in scene.parts.iter_mut() {
                if !is_building_part(&p.name) {
                    continue;
                }
                if p.name.starts_with("interior_") && !p.name.starts_with(&interior) {
                    continue;
                }
                let (m, changed) = clip_over(&p.mesh, ring, &cut);
                if changed {
                    p.mesh = m;
                }
            }
        }
        // rubble heaps round the foot of each collapsed building
        let mut rubble = Mesh::default();
        for (bi, h) in &fallen {
            let (way, ring, z0, top) = &inp.buildings[*bi];
            let mut rng = stream(bkey(*way, ring), "ruin.rubble");
            let lost = (top - z0 - h).max(1.0);
            let c = crate::roof::centroid(ring);
            let n = (lost * 3.0).clamp(8.0, 60.0) as usize;
            for _ in 0..n {
                // slabs and blocks spill outwards from the walls
                let e = rng.next_u64() as usize % ring.len();
                let (a, b) = (ring[e], ring[(e + 1) % ring.len()]);
                let t = rng.unit();
                let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                let out = [p[0] - c[0], p[1] - c[1]];
                let l = (out[0] * out[0] + out[1] * out[1]).sqrt().max(1e-6);
                let d = (rng.unit() - 0.3) * 4.0;
                let q = [p[0] + out[0] / l * d, p[1] + out[1] / l * d];
                let s = 0.4 + rng.unit() * 1.6;
                let g = gz(q[0], q[1]);
                cube(
                    &mut rubble,
                    q[0],
                    q[1],
                    g - 0.2,
                    s,
                    s * (0.4 + rng.unit()),
                    s * 0.5,
                    rng.unit() * std::f64::consts::PI,
                );
                rep.rubble += 1;
                if rng.unit() < 0.15 {
                    rep.cover.push(([q[0], q[1], g], 0.0, "rubble"));
                }
            }
        }
        scene.parts.push(Part {
            name: "ruin_rubble".into(),
            material: Material {
                name: "rubble_concrete".into(),
                color: [0.55, 0.53, 0.5],
                roughness: 1.0,
            },
            mesh: rubble,
        });
        rep.collapsed = fallen.len();
    }

    // ---- 2. dirt and fading on every building, road and the ground ------------------
    let grime = [0.38f32, 0.35, 0.3];
    for p in scene.parts.iter_mut() {
        let t = if is_building_part(&p.name) && !p.name.starts_with("interior_") {
            k.grime * 0.55
        } else if p.name.starts_with("roads")
            || p.name.starts_with("zebra")
            || p.name.starts_with("lane_markings")
            || p.name.starts_with("bridge")
        {
            k.grime * 0.35
        } else if p.name.starts_with("ground") {
            k.grime * 0.4
        } else {
            k.grime * 0.25
        };
        if t > 0.01 && !p.name.starts_with("facade_glass") {
            p.material.color = mix(p.material.color, grime, t);
            if !p.material.name.ends_with("_aged") {
                p.material.name = format!("{}_aged", p.material.name);
            }
            p.material.roughness = (p.material.roughness + 0.1 * t as f32).min(1.0);
        }
    }

    // ---- 3. broken windows: some panes go dark --------------------------------------
    if k.broken > 0.0 {
        if let Some(gi) = scene.parts.iter().position(|p| p.name == "facade_glass") {
            let g = &scene.parts[gi].mesh;
            let (mut keep, mut broken) = (Mesh::default(), Mesh::default());
            let pos = &g.positions;
            // a pane is a triangle plus the next one when they share an edge
            let tris: Vec<&[u32]> = g.indices.chunks(3).filter(|t| t.len() == 3).collect();
            let mut i = 0;
            while i < tris.len() {
                // shared corners by position (panes may not share vertex indices)
                let pair = i + 1 < tris.len()
                    && tris[i]
                        .iter()
                        .filter(|&&v| {
                            tris[i + 1]
                                .iter()
                                .any(|&w| pos[v as usize] == pos[w as usize])
                        })
                        .count()
                        >= 2;
                let p0 = pos[tris[i][0] as usize];
                let pane_key = crate::seed::key_xy(p0[0] as f64, p0[1] as f64)
                    ^ crate::seed::mix((p0[2] * 10.0).round() as i64 as u64);
                let target = if crate::seed::unit(pane_key ^ r.seed, "ruin.pane") < k.broken {
                    &mut broken
                } else {
                    &mut keep
                };
                for t in &tris[i..if pair { i + 2 } else { i + 1 }] {
                    target.tri(pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]);
                }
                i += if pair { 2 } else { 1 };
            }
            rep.broken_windows = broken.tri_count().div_ceil(2);
            scene.parts[gi].mesh = keep;
            scene.parts.push(Part {
                name: "facade_glass_broken".into(),
                material: Material {
                    name: "broken_window".into(),
                    color: [0.05, 0.05, 0.06],
                    roughness: 0.9,
                },
                mesh: broken,
            });
        }
    }

    // ---- 4. ivy climbing the walls --------------------------------------------------
    let mut ivy = Mesh::default();
    for (bi, (way, ring, z0, top)) in inp.buildings.iter().enumerate() {
        let mut rng = stream(bkey(*way, ring), "ruin.ivy");
        if rng.unit() >= k.ivy {
            continue;
        }
        let cut_top = fallen
            .iter()
            .find(|f| f.0 == bi)
            .map(|f| z0 + f.1)
            .unwrap_or(*top);
        let seed = r.seed.wrapping_add(*way as u64 * 31);
        let n = ring.len();
        for e in 0..n {
            if rng.unit() < 0.45 {
                continue;
            }
            let (a, b) = (ring[e], ring[(e + 1) % n]);
            let l = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            if l < 1.0 {
                continue;
            }
            let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            let out = [u[1], -u[0]]; // outward for a CCW ring
            let reach = (cut_top - z0) * (0.35 + rng.unit() * 0.6);
            let (s0, s1) = (rng.unit() * l * 0.4, l * (0.6 + rng.unit() * 0.4));
            let w = 0.6;
            let mut s = s0;
            while s + w <= s1 {
                let hcol = (reach
                    * (0.55 + 0.45 * noise(s * 3.0, *z0, seed).abs())
                    * (1.0 - ((s - (s0 + s1) / 2.0) / (s1 - s0 + 1e-6)).abs()))
                .max(0.3);
                let p0 = [
                    a[0] + u[0] * s + out[0] * 0.07,
                    a[1] + u[1] * s + out[1] * 0.07,
                ];
                let p1 = [p0[0] + u[0] * w, p0[1] + u[1] * w];
                let g0 = gz(p0[0], p0[1]).min(*z0);
                let f = |p: P2, z: f64| [p[0] as f32, p[1] as f32, z as f32];
                // a thin mat of leaves (front and back a few cm apart, never coincident)
                let q0 = [p0[0] - out[0] * 0.04, p0[1] - out[1] * 0.04];
                let q1 = [p1[0] - out[0] * 0.04, p1[1] - out[1] * 0.04];
                let top = z0 + hcol;
                ivy.quad(f(p0, g0), f(p1, g0), f(p1, top), f(p0, top));
                ivy.quad(f(q1, g0), f(q0, g0), f(q0, top), f(q1, top));
                ivy.quad(f(p0, top), f(p1, top), f(q1, top), f(q0, top));
                // a few leaf tufts standing out
                if rng.unit() < 0.3 {
                    let tz = z0 + hcol * rng.unit();
                    let tp = [p0[0] + out[0] * 0.15, p0[1] + out[1] * 0.15];
                    cube(&mut ivy, tp[0], tp[1], tz, 0.5, 0.3, 0.5, u[1].atan2(u[0]));
                }
                s += w;
            }
            rep.ivy_walls += 1;
        }
    }
    if !ivy.indices.is_empty() {
        scene.parts.push(Part {
            name: "ruin_ivy".into(),
            material: Material {
                name: "ivy_leaves".into(),
                color: [0.2, 0.36, 0.14],
                roughness: 0.9,
            },
            mesh: ivy,
        });
    }

    // ---- 5. roads: cracks, potholes, weeds; wrecks, litter, barricades -------------------
    let (mut cracks, mut holes, mut weeds) = (Mesh::default(), Mesh::default(), Mesh::default());
    let (mut carglass, mut wheels, mut burnt) = (Mesh::default(), Mesh::default(), Mesh::default());
    let mut minibus = Mesh::default();
    let (mut litter, mut barricade) = (Mesh::default(), Mesh::default());
    let faded = [
        [0.55f32, 0.15, 0.12],
        [0.2, 0.28, 0.45],
        [0.75, 0.75, 0.72],
        [0.3, 0.3, 0.3],
        [0.62, 0.55, 0.3],
        [0.35, 0.42, 0.3],
    ];
    let mut car_bins: Vec<Mesh> = vec![Mesh::default(); faded.len()];
    for (line, width, lift) in inp.roads {
        if line.len() < 2 {
            continue;
        }
        let (a, b) = (line[0], line[line.len() - 1]);
        let mut rng = stream(
            crate::seed::key_xy(a[0], a[1]) ^ crate::seed::key_xy(b[0], b[1]).rotate_left(17),
            "ruin.road",
        );
        let d = mesh::densify(line, 2.0);
        let total: f64 = d
            .windows(2)
            .map(|s| ((s[1][0] - s[0][0]).powi(2) + (s[1][1] - s[0][1]).powi(2)).sqrt())
            .sum();
        let at = |s: f64| -> (P2, f64) {
            let mut left = s;
            for w in d.windows(2) {
                let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
                let l = (dx * dx + dy * dy).sqrt();
                if l < 1e-9 {
                    continue;
                }
                if left <= l {
                    return (
                        [w[0][0] + dx * left / l, w[0][1] + dy * left / l],
                        dy.atan2(dx),
                    );
                }
                left -= l;
            }
            let n = d.len();
            let (a, b) = (d[n - 2], d[n - 1]);
            (b, (b[1] - a[1]).atan2(b[0] - a[0]))
        };
        let surf = |p: P2| gz(p[0], p[1]) + lift + 0.015;
        let major = *width >= 5.0;
        // cracks: zigzags across the lane
        let mut s = rng.unit() * 6.0;
        while s < total {
            if rng.unit() < k.cracks * 0.6 {
                let (c, yaw) = at(s);
                let (nx, ny) = (-yaw.sin(), yaw.cos());
                let half = width / 2.0 * (0.4 + rng.unit() * 0.55);
                let mut prev: Option<P2> = None;
                let steps = 6;
                for i in 0..=steps {
                    let t = -half + 2.0 * half * i as f64 / steps as f64;
                    let j = (rng.unit() - 0.5) * 0.8;
                    let p = [c[0] + nx * t + yaw.cos() * j, c[1] + ny * t + yaw.sin() * j];
                    if let Some(q) = prev {
                        let mut m = mesh::ribbon(&[q, p], 0.07, 0.0);
                        m.drape(|x, y| surf([x, y]));
                        cracks.append(&m);
                    }
                    prev = Some(p);
                }
                rep.cracks += 1;
                // weeds in the crack
                if rng.unit() < k.growth * 0.5 {
                    let (cx, cy) = (
                        c[0] + nx * (rng.unit() - 0.5) * half,
                        c[1] + ny * (rng.unit() - 0.5) * half,
                    );
                    let g = surf([cx, cy]);
                    tuft(
                        &mut weeds,
                        cx,
                        cy,
                        g - 0.01,
                        0.25,
                        0.3 + rng.unit() * 0.3,
                        5,
                        rng.unit() * 3.0,
                    );
                    rep.plants += 1;
                }
            }
            if rng.unit() < k.cracks * 0.25 {
                // a pothole: an irregular dark patch
                let (c, yaw) = at(s + 3.0);
                let off = (rng.unit() - 0.5) * width * 0.6;
                let cx = c[0] - yaw.sin() * off;
                let cy = c[1] + yaw.cos() * off;
                let rad = 0.4 + rng.unit() * (0.4 + 0.8 * k.cracks);
                let ring: Vec<P2> = (0..9)
                    .map(|i| {
                        let a = i as f64 / 9.0 * std::f64::consts::TAU;
                        let rr = rad * (0.7 + 0.5 * rng.unit());
                        [cx + rr * a.cos(), cy + rr * a.sin()]
                    })
                    .collect();
                if let Some(mut m) = mesh::extrude(&ring, -0.05, 0.0) {
                    m.drape(|x, y| surf([x, y]) + 0.004);
                    holes.append(&m);
                    rep.potholes += 1;
                }
            }
            s += 7.0;
        }
        // weeds along the kerbs
        let mut s = rng.unit() * 4.0;
        while s < total && k.growth > 0.05 {
            if rng.unit() < k.growth * 0.5 {
                let (c, yaw) = at(s);
                let side = if rng.unit() < 0.5 { -1.0 } else { 1.0 };
                let off = width / 2.0 + 0.2 + rng.unit() * 0.6;
                let p = [c[0] - yaw.sin() * off * side, c[1] + yaw.cos() * off * side];
                let g = gz(p[0], p[1]);
                tuft(
                    &mut weeds,
                    p[0],
                    p[1],
                    g - 0.02,
                    0.3 + rng.unit() * 0.4,
                    0.35 + rng.unit() * 0.6 * k.growth,
                    6,
                    rng.unit() * 3.0,
                );
                rep.plants += 1;
            }
            s += 3.0;
        }
        // abandoned vehicles: parked along the side, some left across the lanes
        if k.cars > 0.0 && *width >= 4.0 {
            let mut s = 8.0 + rng.unit() * 20.0;
            while s < total - 4.0 {
                if rng.unit() < k.cars * if major { 0.55 } else { 0.35 } {
                    let (c, yaw) = at(s);
                    let across = rng.unit() < 0.25 * k.cars;
                    let side = if rng.unit() < 0.5 { -1.0 } else { 1.0 };
                    let off = if across {
                        (rng.unit() - 0.5) * width * 0.4
                    } else {
                        side * (width / 2.0 - 1.1).max(0.0)
                    };
                    let p = [c[0] - yaw.sin() * off, c[1] + yaw.cos() * off];
                    let heading = yaw
                        + if across {
                            0.6 + rng.unit() * 1.2
                        } else {
                            (rng.unit() - 0.5) * 0.25
                        };
                    let g = surf(p) - 0.01;
                    let is_bus = major && rng.unit() < 0.25;
                    let is_burnt = rng.unit() < k.burnt;
                    let (len, wid, hb, hc) = if is_bus {
                        (6.4, 2.1, 1.0, 1.4)
                    } else {
                        (4.3, 1.8, 0.75, 0.6)
                    };
                    let body: &mut Mesh = if is_burnt {
                        &mut burnt
                    } else if is_bus {
                        &mut minibus
                    } else {
                        let ci = (rng.next_u64() % faded.len() as u64) as usize;
                        &mut car_bins[ci]
                    };
                    cube(body, p[0], p[1], g + 0.3, len, wid, hb, heading);
                    let (fx, fy) = (heading.cos(), heading.sin());
                    let cab_off = if is_bus { 0.2 } else { -0.2 };
                    let cab_len = if is_bus { len - 0.6 } else { len * 0.5 };
                    let cp = [p[0] + fx * cab_off, p[1] + fy * cab_off];
                    if is_burnt {
                        cube(
                            &mut burnt,
                            cp[0],
                            cp[1],
                            g + 0.3 + hb,
                            cab_len,
                            wid - 0.15,
                            hc * 0.8,
                            heading,
                        );
                    } else {
                        cube(
                            body,
                            cp[0],
                            cp[1],
                            g + 0.3 + hb,
                            cab_len,
                            wid - 0.15,
                            hc * 0.25,
                            heading,
                        );
                        cube(
                            &mut carglass,
                            cp[0],
                            cp[1],
                            g + 0.3 + hb + hc * 0.25,
                            cab_len - 0.1,
                            wid - 0.25,
                            hc * 0.6,
                            heading,
                        );
                        cube(
                            body,
                            cp[0],
                            cp[1],
                            g + 0.3 + hb + hc * 0.85,
                            cab_len,
                            wid - 0.15,
                            hc * 0.15,
                            heading,
                        );
                    }
                    for (dl, dw) in [(0.35, 0.5), (0.35, -0.5), (-0.35, 0.5), (-0.35, -0.5)] {
                        let wx = p[0] + fx * len * dl - fy * wid * dw;
                        let wy = p[1] + fy * len * dl + fx * wid * dw;
                        // a flat tyre now and then: the wheel sits lower
                        let sag = if rng.unit() < 0.3 * k.cars { 0.12 } else { 0.0 };
                        cube(
                            &mut wheels,
                            wx,
                            wy,
                            g - sag,
                            0.62,
                            0.22,
                            0.62 - sag,
                            heading,
                        );
                    }
                    if is_burnt {
                        rep.burnt += 1;
                    } else if is_bus {
                        rep.minibuses += 1;
                    } else {
                        rep.cars += 1;
                    }
                    rep.cover.push((
                        [p[0], p[1], g],
                        (90.0 - heading.to_degrees()).rem_euclid(360.0),
                        if is_burnt { "wreck" } else { "car" },
                    ));
                }
                s += 12.0 + rng.unit() * 25.0;
            }
        }
        // litter: bags, boxes and tyres by the kerb
        let mut s = rng.unit() * 6.0;
        while s < total && k.litter > 0.0 {
            if rng.unit() < k.litter * 0.35 {
                let (c, yaw) = at(s);
                let side = if rng.unit() < 0.5 { -1.0 } else { 1.0 };
                let off = width / 2.0 + rng.unit() * 1.2;
                let p = [c[0] - yaw.sin() * off * side, c[1] + yaw.cos() * off * side];
                let g = gz(p[0], p[1]);
                let sz = 0.3 + rng.unit() * 0.5;
                cube(
                    &mut litter,
                    p[0],
                    p[1],
                    g,
                    sz,
                    sz * 0.8,
                    sz * 0.7,
                    rng.unit() * 3.0,
                );
                rep.litter += 1;
            }
            s += 4.0;
        }
        // barricades across some streets: concrete blocks and sandbags
        if k.barricades > 0.0 && rng.unit() < k.barricades * 0.15 && total > 20.0 {
            let (c, yaw) = at(total * (0.3 + rng.unit() * 0.4));
            let (nx, ny) = (-yaw.sin(), yaw.cos());
            let n = ((width + 2.0) / 1.4).ceil() as i64;
            for i in 0..n {
                if rng.unit() < 0.2 {
                    continue; // a gap to slip through
                }
                let t = -(width + 2.0) / 2.0 + 0.7 + i as f64 * 1.4;
                let p = [c[0] + nx * t, c[1] + ny * t];
                let g = gz(p[0], p[1]);
                cube(
                    &mut barricade,
                    p[0],
                    p[1],
                    g,
                    1.3,
                    0.6,
                    0.9 + rng.unit() * 0.3,
                    yaw + std::f64::consts::FRAC_PI_2 + (rng.unit() - 0.5) * 0.3,
                );
            }
            rep.barricades += 1;
            let g = gz(c[0], c[1]);
            rep.cover.push((
                [c[0], c[1], g],
                (90.0 - yaw.to_degrees()).rem_euclid(360.0),
                "barricade",
            ));
        }
    }

    // ---- 6. overgrowth: bushes over parks, lawns and open ground ----------------------
    let mut bushes = Mesh::default();
    if k.growth > 0.05 {
        let mut spots: Vec<[f32; 3]> = Vec::new();
        for p in scene.parts.iter().filter(|p| {
            p.name.starts_with("ground_green")
                || p.name.starts_with("ground_woods")
                || p.name.starts_with("ground_sport")
                || p.name.starts_with("ground_track")
                // farmed land left to itself runs wild too
                || p.name.starts_with("ground_orchard")
                || p.name.starts_with("ground_vineyard")
                || p.name.starts_with("ground_farmland")
                || p.name.starts_with("ground_cemetery")
        }) {
            for t in p.mesh.indices.chunks(3) {
                let v = [
                    p.mesh.positions[t[0] as usize],
                    p.mesh.positions[t[1] as usize],
                    p.mesh.positions[t[2] as usize],
                ];
                spots.push([
                    (v[0][0] + v[1][0] + v[2][0]) / 3.0,
                    (v[0][1] + v[1][1] + v[2][1]) / 3.0,
                    (v[0][2] + v[1][2] + v[2][2]) / 3.0,
                ]);
            }
        }
        for s in spots {
            let mut rng = stream(crate::seed::key_xy(s[0] as f64, s[1] as f64), "ruin.growth");
            if rng.unit() < k.growth * 0.6 {
                let r0 = 0.5 + rng.unit() * 1.2 * k.growth;
                let h = 0.6 + rng.unit() * 1.4 * k.growth;
                let ring: Vec<P2> = (0..6)
                    .map(|i| {
                        let a = i as f64 / 6.0 * std::f64::consts::TAU;
                        [s[0] as f64 + r0 * a.cos(), s[1] as f64 + r0 * a.sin()]
                    })
                    .collect();
                if let Some(m) = mesh::extrude(&ring, s[2] as f64 - 0.1, s[2] as f64 + h * 0.45) {
                    bushes.append(&m);
                }
                tuft(
                    &mut bushes,
                    s[0] as f64,
                    s[1] as f64,
                    s[2] as f64 + h * 0.45,
                    r0,
                    h * 0.55,
                    6,
                    0.0,
                );
                rep.plants += 1;
            }
        }
    }

    let mut push = |name: &str, mat: &str, color: [f32; 3], rough: f32, mesh: Mesh| {
        if !mesh.indices.is_empty() {
            scene.parts.push(Part {
                name: name.into(),
                material: Material {
                    name: mat.into(),
                    color,
                    roughness: rough,
                },
                mesh,
            });
        }
    };
    push("ruin_cracks", "road_crack", [0.08, 0.08, 0.08], 1.0, cracks);
    push(
        "ruin_potholes",
        "pothole_dirt",
        [0.25, 0.21, 0.17],
        1.0,
        holes,
    );
    push("ruin_weeds", "weeds", [0.32, 0.42, 0.18], 0.9, weeds);
    push("ruin_bushes", "bushes", [0.25, 0.4, 0.18], 0.9, bushes);
    for (i, m) in car_bins.into_iter().enumerate() {
        let c = mix(faded[i], [0.45, 0.3, 0.2], k.grime * 0.6); // faded and rusty
        let name = format!("ruin_cars_{i}");
        let mat = format!("car_paint_{i}");
        push(&name, &mat, c, 0.8, m);
    }
    push(
        "ruin_minibuses",
        "dolmus_paint",
        mix([0.85, 0.75, 0.35], [0.45, 0.35, 0.25], k.grime * 0.5),
        0.8,
        minibus,
    );
    push(
        "ruin_car_glass",
        "car_glass_dirty",
        [0.25, 0.3, 0.3],
        0.4,
        carglass,
    );
    push("ruin_wheels", "tyre", [0.08, 0.08, 0.08], 0.9, wheels);
    push(
        "ruin_burnt_cars",
        "burnt_metal",
        [0.12, 0.1, 0.09],
        1.0,
        burnt,
    );
    push("ruin_litter", "litter", [0.2, 0.2, 0.22], 0.9, litter);
    push(
        "ruin_barricades",
        "barricade_concrete",
        [0.6, 0.58, 0.52],
        1.0,
        barricade,
    );
    rep
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roof_things_belong_to_their_building() {
        for n in ["rooftop_solar", "rooftop_metal", "rooftop_tanks"] {
            assert!(is_building_part(n), "{n}");
        }
    }

    #[test]
    fn presets_get_worse() {
        let xml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/ornek_mahalle.osm"
        ))
        .unwrap();
        let run = |p: Preset| {
            let o = crate::build::BuildOptions {
                ruin: Some(Ruin {
                    preset: p,
                    level: 1.0,
                    seed: 3,
                }),
                gameplay: true,
                ..Default::default()
            };
            let (scene, st) = crate::build_from_osm(&xml, &o).unwrap();
            (scene, st.ruin.unwrap())
        };
        let (_, aged) = run(Preset::Aged);
        let (scene, apoc) = run(Preset::Apocalyptic);
        assert_eq!(aged.collapsed, 0);
        assert!(apoc.collapsed > 0 && apoc.rubble > 0, "{apoc:?}");
        assert!(apoc.broken_windows > aged.broken_windows);
        assert!(apoc.cars + apoc.minibuses + apoc.burnt > 0);
        let names: Vec<&str> = scene.parts.iter().map(|p| p.name.as_str()).collect();
        for n in [
            "ruin_ivy",
            "ruin_cracks",
            "ruin_rubble",
            "facade_glass_broken",
        ] {
            assert!(names.contains(&n), "{n}: {names:?}");
        }
        // wrecks and rubble are cover in the gameplay layer
        let g = scene.gameplay.unwrap();
        assert!(g
            .cover
            .iter()
            .any(|c| c.kind == "car" || c.kind == "wreck" || c.kind == "rubble"));
        // same seed, same ruin
        let (_, again) = run(Preset::Apocalyptic);
        assert_eq!(again.collapsed, apoc.collapsed);
        assert_eq!(again.cars, apoc.cars);
    }

    #[test]
    fn same_draws_whatever_the_centre() {
        // stage seeds are keyed on real positions: moving the scene centre 60 m must not
        // change which buildings collapse, which get ivy, or which tree species grow
        let xml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/ornek_mahalle.osm"
        ))
        .unwrap();
        let run = |origin: Option<([f64; 2], Option<f64>)>| {
            let o = crate::build::BuildOptions {
                ruin: Some(Ruin {
                    preset: Preset::Abandoned,
                    level: 0.8,
                    seed: 11,
                }),
                origin,
                ..Default::default()
            };
            crate::build_from_osm(&xml, &o).unwrap().1
        };
        let a = run(None);
        let c = a.centre;
        let b = run(Some(([c[0] + 0.0004, c[1] - 0.0005], None)));
        let (ra, rb) = (a.ruin.clone().unwrap(), b.ruin.clone().unwrap());
        assert_eq!(
            (ra.collapsed, ra.ivy_walls, ra.rubble),
            (rb.collapsed, rb.ivy_walls, rb.rubble)
        );
        assert_eq!(a.tree_species, b.tree_species);
        let styles = |s: &crate::build::Stats| {
            s.style_choices
                .iter()
                .map(|(w, c)| (*w, c.style.clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(styles(&a), styles(&b));
    }
}
