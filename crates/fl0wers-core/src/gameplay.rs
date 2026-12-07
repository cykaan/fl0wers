// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gameplay layer: what a game needs on top of the geometry. A walkability grid (where people
//! can stand, roads, ground too steep), cover points along building walls, loot points at
//! doors (by kind of building), and spawn points spread over the open ground.
//! Deterministic like the rest of the build.

use crate::roof::contains;
use crate::roof::P2;
use serde_json::{json, Value};

/// A building as the gameplay layer sees it.
pub struct GBuilding {
    pub way: i64,
    pub ring: Vec<P2>,
    pub ground_z: f64,
    pub style: String,
}

#[derive(Debug, Clone)]
pub struct Marker {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Compass heading in degrees (0 = north, 90 = east) the marker faces.
    pub heading: f64,
    pub kind: String,
    pub way: i64,
}

#[derive(Debug, Clone, Default)]
pub struct Gameplay {
    pub cell: f64,
    /// Scene x, y of the south-west corner of the grid.
    pub origin: P2,
    pub nx: usize,
    pub ny: usize,
    /// Per cell, rows from south to north: b'#' building, b'.' open ground, b'=' road,
    /// b'^' too steep to walk, b'i' inside an enterable building.
    pub cells: Vec<u8>,
    pub rooms: Vec<crate::interior::Room>,
    /// Extent of the ground mesh (scene metres: x east, y north, z up), so engine importers
    /// can check how the model landed in their own axes.
    pub ground_min: [f64; 3],
    pub ground_max: [f64; 3],
    /// OSM way ids of the buildings fitted out inside (their nodes: interior_<way>_*).
    pub interiors: Vec<i64>,
    pub heights: Vec<f32>,
    /// Share of walkable cells in the largest connected area.
    pub connected: f64,
    pub cover: Vec<Marker>,
    pub loot: Vec<Marker>,
    pub spawns: Vec<Marker>,
}

fn heading(nx: f64, ny: f64) -> f64 {
    (nx.atan2(ny).to_degrees() + 360.0) % 360.0
}

/// What a door of a building of this style leads to, for loot tables.
pub fn loot_kind(style: &str) -> &'static str {
    match style {
        "shop_apartment" | "commercial" => "shop",
        "industrial" => "workshop",
        "office" => "office",
        "public" => "public",
        "mosque" | "church" | "kulliye" => "landmark",
        _ => "home",
    }
}

#[allow(clippy::too_many_arguments)]
pub fn compute(
    lo: P2,
    hi: P2,
    buildings: &[GBuilding],
    doors: &[(i64, String, [f64; 5])],
    roads: &[(Vec<P2>, f64)],
    rooms: &[crate::interior::Room],
    gz: &dyn Fn(f64, f64) -> f64,
    spawn_count: usize,
) -> Gameplay {
    let cell = 2.0;
    let nx = (((hi[0] - lo[0]) / cell).ceil() as usize).max(1);
    let ny = (((hi[1] - lo[1]) / cell).ceil() as usize).max(1);
    let centre = |i: usize, j: usize| {
        [
            lo[0] + (i as f64 + 0.5) * cell,
            lo[1] + (j as f64 + 0.5) * cell,
        ]
    };
    let mut cells = vec![b'.'; nx * ny];
    let heights: Vec<f32> = (0..ny)
        .flat_map(|j| (0..nx).map(move |i| (i, j)))
        .map(|(i, j)| {
            let c = centre(i, j);
            gz(c[0], c[1]) as f32
        })
        .collect();
    let idx = |x: f64, y: f64| -> Option<(usize, usize)> {
        let (i, j) = (((x - lo[0]) / cell).floor(), ((y - lo[1]) / cell).floor());
        (i >= 0.0 && j >= 0.0 && (i as usize) < nx && (j as usize) < ny)
            .then_some((i as usize, j as usize))
    };
    // roads
    for (line, w) in roads {
        let r2 = (w / 2.0 + 0.5).powi(2);
        for s in line.windows(2) {
            let (a, b) = (s[0], s[1]);
            let (x0, x1) = (a[0].min(b[0]) - w, a[0].max(b[0]) + w);
            let (y0, y1) = (a[1].min(b[1]) - w, a[1].max(b[1]) + w);
            let (Some((i0, j0)), Some((i1, j1))) = (
                idx(x0.max(lo[0]), y0.max(lo[1])),
                idx(x1.min(hi[0] - 1e-6), y1.min(hi[1] - 1e-6)),
            ) else {
                continue;
            };
            let e = [b[0] - a[0], b[1] - a[1]];
            let ll = (e[0] * e[0] + e[1] * e[1]).max(1e-9);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let p = centre(i, j);
                    let t = (((p[0] - a[0]) * e[0] + (p[1] - a[1]) * e[1]) / ll).clamp(0.0, 1.0);
                    let d2 = (p[0] - a[0] - e[0] * t).powi(2) + (p[1] - a[1] - e[1] * t).powi(2);
                    if d2 <= r2 {
                        cells[j * nx + i] = b'=';
                    }
                }
            }
        }
    }
    // buildings
    for b in buildings {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for p in &b.ring {
            x0 = x0.min(p[0]);
            y0 = y0.min(p[1]);
            x1 = x1.max(p[0]);
            y1 = y1.max(p[1]);
        }
        let (Some((i0, j0)), Some((i1, j1))) = (
            idx(x0.max(lo[0]), y0.max(lo[1])),
            idx(x1.min(hi[0] - 1e-6), y1.min(hi[1] - 1e-6)),
        ) else {
            continue;
        };
        for j in j0..=j1 {
            for i in i0..=i1 {
                if contains(&b.ring, centre(i, j)) {
                    cells[j * nx + i] = b'#';
                }
            }
        }
    }
    // rooms of enterable buildings are walkable
    for r in rooms {
        for j in 0..ny {
            for i in 0..nx {
                if cells[j * nx + i] == b'#' && contains(&r.poly, centre(i, j)) {
                    cells[j * nx + i] = b'i';
                }
            }
        }
    }
    // too steep: more than ~35 degrees to a neighbour (1.4 m over 2 m)
    for j in 0..ny {
        for i in 0..nx {
            let k = j * nx + i;
            if cells[k] != b'.' {
                continue;
            }
            let h = heights[k];
            let steep = [(1i64, 0i64), (0, 1), (-1, 0), (0, -1)]
                .iter()
                .any(|(di, dj)| {
                    let (a, b) = (i as i64 + di, j as i64 + dj);
                    a >= 0
                        && b >= 0
                        && (a as usize) < nx
                        && (b as usize) < ny
                        && (heights[b as usize * nx + a as usize] - h).abs() > 1.4
                });
            if steep {
                cells[k] = b'^';
            }
        }
    }
    let walk = |c: u8| c == b'.' || c == b'=' || c == b'i';
    // largest connected walkable area
    let mut comp = vec![u32::MAX; nx * ny];
    let mut sizes: Vec<usize> = Vec::new();
    for start in 0..nx * ny {
        if !walk(cells[start]) || comp[start] != u32::MAX {
            continue;
        }
        let id = sizes.len() as u32;
        let mut stack = vec![start];
        comp[start] = id;
        let mut n = 0;
        while let Some(k) = stack.pop() {
            n += 1;
            let (i, j) = (k % nx, k / nx);
            for (a, b) in [
                (i.wrapping_sub(1), j),
                (i + 1, j),
                (i, j.wrapping_sub(1)),
                (i, j + 1),
            ] {
                if a < nx && b < ny {
                    let q = b * nx + a;
                    if walk(cells[q]) && comp[q] == u32::MAX {
                        comp[q] = id;
                        stack.push(q);
                    }
                }
            }
        }
        sizes.push(n);
    }
    let main = (0..sizes.len()).max_by_key(|&c| sizes[c]).map(|c| c as u32);
    let total: usize = sizes.iter().sum();
    let connected = main
        .map(|m| sizes[m as usize] as f64 / total.max(1) as f64)
        .unwrap_or(0.0);
    let reachable = |x: f64, y: f64| idx(x, y).is_some_and(|(i, j)| Some(comp[j * nx + i]) == main);
    // distance (in cells) from blocked ground, for spawns
    let mut dist = vec![u32::MAX; nx * ny];
    let mut q = std::collections::VecDeque::new();
    for k in 0..nx * ny {
        if !walk(cells[k]) || cells[k] == b'i' {
            dist[k] = 0;
            q.push_back(k);
        }
    }
    while let Some(k) = q.pop_front() {
        let (i, j) = (k % nx, k / nx);
        for (a, b) in [
            (i.wrapping_sub(1), j),
            (i + 1, j),
            (i, j.wrapping_sub(1)),
            (i, j + 1),
        ] {
            if a < nx && b < ny && dist[b * nx + a] == u32::MAX {
                dist[b * nx + a] = dist[k] + 1;
                q.push_back(b * nx + a);
            }
        }
    }

    // cover: along every building wall, every 4 m, 0.8 m out; corners marked
    let mut cover = Vec::new();
    for b in buildings {
        let n = b.ring.len();
        for e in 0..n {
            let (a, c) = (b.ring[e], b.ring[(e + 1) % n]);
            let l = ((c[0] - a[0]).powi(2) + (c[1] - a[1]).powi(2)).sqrt();
            if l < 2.0 {
                continue;
            }
            let u = [(c[0] - a[0]) / l, (c[1] - a[1]) / l];
            let nrm = [u[1], -u[0]]; // outside of a CCW ring
            let steps = (l / 4.0).floor().max(1.0) as usize;
            for k in 0..=steps {
                let t = (k as f64 * l / steps as f64).clamp(0.8, l - 0.8);
                let p = [
                    a[0] + u[0] * t + nrm[0] * 0.8,
                    a[1] + u[1] * t + nrm[1] * 0.8,
                ];
                if !reachable(p[0], p[1]) {
                    continue;
                }
                cover.push(Marker {
                    x: p[0],
                    y: p[1],
                    z: gz(p[0], p[1]),
                    heading: heading(nrm[0], nrm[1]),
                    kind: if k == 0 || k == steps {
                        "corner".into()
                    } else {
                        "wall".into()
                    },
                    way: b.way,
                });
            }
        }
    }
    // loot: in each room of an enterable building, else just outside each door
    let mut loot = Vec::new();
    for r in rooms {
        let c = r
            .poly
            .iter()
            .fold([0.0, 0.0], |a, p| [a[0] + p[0], a[1] + p[1]]);
        let c = [c[0] / r.poly.len() as f64, c[1] / r.poly.len() as f64];
        loot.push(Marker {
            x: c[0],
            y: c[1],
            z: r.floor_z,
            heading: 0.0,
            kind: r.kind.clone(),
            way: r.way,
        });
    }
    for (way, style, d) in doors {
        if rooms.iter().any(|r| r.way == *way) {
            continue;
        }
        let p = [d[0] + d[2] * 1.0, d[1] + d[3] * 1.0];
        if reachable(p[0], p[1]) {
            loot.push(Marker {
                x: p[0],
                y: p[1],
                z: d[4],
                heading: heading(-d[2], -d[3]),
                kind: loot_kind(style).into(),
                way: *way,
            });
        }
    }
    // spawns: open, reachable cells far from walls, spread out (farthest-point picks)
    // 6-40 m from the nearest building: in the open, but not out at the empty edge of the map
    let mut cand: Vec<(usize, u32)> = (0..nx * ny)
        .filter(|&k| Some(comp[k]) == main && (3..=20).contains(&dist[k]))
        .map(|k| (k, dist[k]))
        .collect();
    if cand.is_empty() {
        cand = (0..nx * ny)
            .filter(|&k| Some(comp[k]) == main)
            .map(|k| (k, dist[k]))
            .collect();
    }
    let mut spawns = Vec::new();
    let mut picked: Vec<P2> = Vec::new();
    // first spawn: the candidate nearest the middle of the buildings, then the farthest ones
    let mid = if buildings.is_empty() {
        [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]
    } else {
        let n = buildings.len() as f64;
        let (sx, sy) = buildings
            .iter()
            .fold((0.0, 0.0), |a, b| (a.0 + b.ring[0][0], a.1 + b.ring[0][1]));
        [sx / n, sy / n]
    };
    let d_mid = |k: usize| {
        let c = centre(k % nx, k / nx);
        (c[0] - mid[0]).powi(2) + (c[1] - mid[1]).powi(2)
    };
    if let Some(&(first, _)) = cand
        .iter()
        .min_by(|a, b| d_mid(a.0).total_cmp(&d_mid(b.0)).then(a.0.cmp(&b.0)))
    {
        let mut next = Some(first);
        while let Some(k) = next {
            let p = centre(k % nx, k / nx);
            picked.push(p);
            spawns.push(Marker {
                x: p[0],
                y: p[1],
                z: heights[k] as f64,
                heading: heading(-p[0], -p[1]), // facing the centre of the level
                kind: format!("spawn_{}", spawns.len()),
                way: 0,
            });
            if spawns.len() >= spawn_count {
                break;
            }
            next = cand
                .iter()
                .map(|&(k, _)| {
                    let c = centre(k % nx, k / nx);
                    let d = picked
                        .iter()
                        .map(|q| (q[0] - c[0]).powi(2) + (q[1] - c[1]).powi(2))
                        .fold(f64::MAX, f64::min);
                    (k, d)
                })
                .filter(|(_, d)| *d > 400.0) // at least 20 m apart
                .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
                .map(|(k, _)| k);
        }
    }
    Gameplay {
        cell,
        origin: lo,
        nx,
        ny,
        cells,
        rooms: rooms.to_vec(),
        heights,
        connected,
        cover,
        loot,
        spawns,
        ground_min: [lo[0], lo[1], 0.0],
        ground_max: [hi[0], hi[1], 0.0],
        interiors: Vec::new(),
    }
}

impl Gameplay {
    pub fn to_json(&self, centre: [f64; 2], with_heights: bool) -> Value {
        let m = |v: &[Marker]| -> Vec<Value> {
            v.iter()
                .map(|k| json!({"x": r2(k.x), "y": r2(k.y), "z": r2(k.z), "heading": k.heading.round(), "kind": k.kind, "way": k.way}))
                .collect()
        };
        let rows: Vec<String> = (0..self.ny)
            .rev()
            .map(|j| {
                String::from_utf8_lossy(&self.cells[j * self.nx..(j + 1) * self.nx]).into_owned()
            })
            .collect();
        let mut v = json!({
            "about": "Fl0wers gameplay layer. Scene metres: x east, y north, z up (glTF: x, z, -y). Grid rows run north to south; '#' building, '.' open ground, '=' road, '^' too steep, 'i' inside an enterable building. Headings: degrees from north, clockwise. Rooms: ground-floor rooms of enterable buildings (polygon, kind, floor height).",
            "centre_latlon": centre,
            "grid": {"cell_m": self.cell, "origin_xy": [r2(self.origin[0]), r2(self.origin[1])], "cols": self.nx, "rows": self.ny, "cells": rows},
            "walkable_connected_share": (self.connected * 1000.0).round() / 1000.0,
            "spawns": m(&self.spawns),
            "cover": m(&self.cover),
            "loot": m(&self.loot),
            "ground_bounds": {"min": self.ground_min.map(r2), "max": self.ground_max.map(r2)},
            "interiors": self.interiors,
            "rooms": self.rooms.iter().map(|r| json!({"way": r.way, "kind": r.kind, "floor_z": r2(r.floor_z), "poly": r.poly.iter().map(|p| [r2(p[0]), r2(p[1])]).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        });
        if with_heights {
            v["grid"]["heights_north_to_south"] = json!((0..self.ny)
                .rev()
                .map(|j| self.heights[j * self.nx..(j + 1) * self.nx]
                    .iter()
                    .map(|h| (h * 10.0).round() / 10.0)
                    .collect::<Vec<f32>>())
                .collect::<Vec<_>>());
        }
        v
    }
}

fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_cover_loot_and_spawns() {
        let b = GBuilding {
            way: 7,
            ring: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 8.0], [0.0, 8.0]],
            ground_z: 0.0,
            style: "shop_apartment".into(),
        };
        let doors = vec![(7, "shop_apartment".to_string(), [5.0, 0.0, 0.0, -1.0, 0.0])];
        let roads = vec![(vec![[-40.0, -10.0], [40.0, -10.0]], 6.0)];
        let g = compute(
            [-40.0, -40.0],
            [40.0, 40.0],
            &[b],
            &doors,
            &roads,
            &[],
            &|_, _| 0.0,
            4,
        );
        assert_eq!((g.nx, g.ny), (40, 40));
        let at = |x: f64, y: f64| {
            g.cells[(((y + 40.0) / 2.0) as usize) * g.nx + ((x + 40.0) / 2.0) as usize]
        };
        assert_eq!(at(5.0, 4.0), b'#');
        assert_eq!(at(0.0, -10.0), b'=');
        assert_eq!(at(20.0, 20.0), b'.');
        assert!(g.cover.len() >= 8 && g.cover.iter().all(|c| c.way == 7));
        assert_eq!(g.loot.len(), 1);
        assert_eq!(g.loot[0].kind, "shop");
        assert!((g.loot[0].heading - 0.0).abs() < 1e-6); // the door faces south, loot faces in (north)
        assert_eq!(g.spawns.len(), 4);
        for (i, a) in g.spawns.iter().enumerate() {
            for b in &g.spawns[i + 1..] {
                assert!((a.x - b.x).hypot(a.y - b.y) > 20.0);
            }
        }
        assert!((g.connected - 1.0).abs() < 1e-9);
        let j = g.to_json([0.0, 0.0], false);
        assert_eq!(j["grid"]["cells"].as_array().unwrap().len(), 40);
    }
}
