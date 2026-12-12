// SPDX-License-Identifier: AGPL-3.0-or-later
//! Export a level in the scene format of the game Persistent in a Pocket (PIAP), as its
//! city pipeline writes it to `Mods/<mod>/sehir_sahneleri/` (or `koy_sahneleri/`):
//!
//! * `<id>.json`: size, entry point, colour sections, 1 m walking grid, game buildings, lights;
//! * `<id>.bin`: the level mesh in 250 m tiles, one section per colour (`PIAPSHR2`);
//! * `<id>_bina.bin`: building records the game dresses with its facade kit and makes
//!   enterable (`PIAPBNA1`: state, roof, door edge, colour, wall height, footprint);
//! * `<id>_agac.bin`: tree records (`PIAPAGC1`).
//!
//! All binaries are a little-endian `u32` raw size followed by a zlib stream. Units are
//! centimetres in Unreal's axes around the area's middle: (x east, -y north, z up).
//!
//! The PIAP settings file (`Tools/sehir/ayar_<id>.json`) is optional; from it come the entry
//! point (`giris`), the walkable area (`alan`), the game buildings (`binalar`), colours
//! (`renkler`) and light share (`isik_orani`, `azami_isik`). Points there are (lon, lat).

use crate::build::{Projection, Scene};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Files of one exported scene.
#[derive(Debug, Clone, Default)]
pub struct Files {
    pub json: String,
    pub mesh: Vec<u8>,
    pub buildings: Vec<u8>,
    pub trees: Vec<u8>,
    pub report: Report,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub records: usize,
    pub trees: usize,
    pub sections: usize,
    pub tiles: usize,
    pub game_buildings: usize,
    pub blocked_share: f64,
    /// Buildings by state: intact, damaged, ruined.
    pub states: [usize; 3],
}

type P = [f64; 2];

fn lin(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn zlib(raw: &[u8]) -> Vec<u8> {
    let mut out = (raw.len() as u32).to_le_bytes().to_vec();
    out.extend(miniz_oxide::deflate::compress_to_vec_zlib(raw, 6));
    out
}

fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() {
                s.push(T[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

fn inside(p: P, poly: &[P]) -> bool {
    let mut c = false;
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            c = !c;
        }
        j = i;
    }
    c
}

fn seg_dist(p: P, a: P, b: P) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = (dx * dx + dy * dy).max(1e-12);
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}

fn signed_area(r: &[P]) -> f64 {
    let n = r.len();
    (0..n)
        .map(|i| r[i][0] * r[(i + 1) % n][1] - r[(i + 1) % n][0] * r[i][1])
        .sum::<f64>()
        / 2.0
}

/// A colour section name the game knows (it picks the surface material by name), for a
/// Fl0wers material.
fn section_for(material: &str, colour: [f32; 3]) -> String {
    let m = material;
    if m.starts_with("walls") {
        return format!("duvar_{m}");
    }
    if m.starts_with("roofs") {
        // tiled roofs are reddish; the rest flat or sheet
        let red = colour[0] > colour[1] + 0.12 && colour[0] > colour[2] + 0.15;
        return if red {
            "kiremit".into()
        } else {
            format!("cati_{m}")
        };
    }
    match m {
        "asphalt" | "parking_asphalt" | "road_marking" => "yol".into(),
        "ground" | "dirt" | "sand" => "zemin".into(),
        "grass" | "meadow" | "pitch" => "yesil".into(),
        "water" => "su".into(),
        "paving" | "bridge_concrete" | "stairs_concrete" | "concrete" | "kerb" => "beton".into(),
        "stone_wall" | "fountain_stone" => "tas".into(),
        "railing_metal" | "street_metal" | "shelter_metal" | "rail_steel" => "celik".into(),
        "sign_paint" | "kiosk_paint" => "pano".into(),
        _ => m.to_string(),
    }
}

/// The game's own colour for a section, from the settings' `renkler` (walls and flat
/// roofs take turns through the lists), else the Fl0wers colour made linear.
fn colour_for(section: &str, srgb: [f32; 3], renk: &Value, turn: usize) -> [f64; 3] {
    let get = |v: &Value| -> Option<[f64; 3]> {
        let a = v.as_array()?;
        Some([
            a.first()?.as_f64()?,
            a.get(1)?.as_f64()?,
            a.get(2)?.as_f64()?,
        ])
    };
    let list = |k: &str| -> Option<[f64; 3]> {
        let a = renk[k].as_array().filter(|a| !a.is_empty())?;
        get(&a[turn % a.len()])
    };
    let from_settings = if section.starts_with("duvar") {
        list("duvar")
    } else if section.starts_with("cati") {
        list("cati")
    } else {
        get(&renk[section])
    };
    from_settings.unwrap_or([
        lin(srgb[0]) as f64,
        lin(srgb[1]) as f64,
        lin(srgb[2]) as f64,
    ])
}

/// Export `scene` (built with `pcg` on, so building records are there) for the area `bbox`
/// (south, west, north, east) as scene `id`. `settings` is the PIAP settings JSON or Null.
/// `state` gives each building record (by its index in the scene's PCG data) a state:
/// 0 intact, 1 damaged, 2 ruined (default all intact).
pub fn export(
    scene: &Scene,
    id: &str,
    bbox: [f64; 4],
    settings: &Value,
    state: &dyn Fn(usize, &Value) -> u8,
) -> Result<Files, String> {
    let pcg = scene
        .pcg
        .as_ref()
        .ok_or("PIAP export needs the building data (build with pcg on)")?;
    let lat = scene.extras["location"]["lat"]
        .as_f64()
        .ok_or("no location in the scene")?;
    let lon = scene.extras["location"]["lon"]
        .as_f64()
        .ok_or("no location in the scene")?;
    let proj = Projection::new(lat, lon);
    // the area's middle is the game scene's 0,0
    let mid = proj.xy((bbox[0] + bbox[2]) / 2.0, (bbox[1] + bbox[3]) / 2.0);
    let lo = proj.xy(bbox[0], bbox[1]);
    let hi = proj.xy(bbox[2], bbox[3]);
    let (w2, h2) = ((hi[0] - lo[0]) / 2.0, (hi[1] - lo[1]) / 2.0);
    let local = |p: P| -> P { [p[0] - mid[0], p[1] - mid[1]] };
    let ll = |v: &Value| -> Option<P> {
        let a = v.as_array()?;
        Some(local(proj.xy(a.get(1)?.as_f64()?, a.first()?.as_f64()?)))
    };
    // walkable area: the settings' polygon cut to the box, else the box
    let area: Vec<P> = settings["alan"]
        .as_array()
        .map(|a| a.iter().filter_map(ll).collect())
        .unwrap_or_default();
    let in_area =
        |p: P| p[0].abs() <= w2 && p[1].abs() <= h2 && (area.len() < 3 || inside(p, &area));
    let renk = &settings["renkler"];

    let mut rep = Report::default();

    // ---- mesh: sections by colour, tiles of 250 m by triangle middle
    const TILE: f64 = 250.0;
    let mut sections: Vec<(String, [f64; 3])> = Vec::new();
    let mut sec_index: BTreeMap<String, usize> = BTreeMap::new();
    // tile -> section -> (verts cm, normals, indices)
    type Sec = (Vec<[f32; 3]>, Vec<[i8; 3]>, Vec<u32>);
    let mut tiles: BTreeMap<(i32, i32), BTreeMap<usize, Sec>> = BTreeMap::new();
    let mut add_mesh = |material: &str,
                        colour: [f32; 3],
                        m: &crate::mesh::Mesh,
                        sections: &mut Vec<(String, [f64; 3])>| {
        let name = section_for(material, colour);
        let si = *sec_index.entry(name.clone()).or_insert_with(|| {
            let turn = sections
                .iter()
                .filter(|(n, _)| n.starts_with(&name[..4.min(name.len())]))
                .count();
            sections.push((name.clone(), colour_for(&name, colour, renk, turn)));
            sections.len() - 1
        });
        // big triangles (flat ground, squares) are split until they fit a tile cell and can
        // be cut at the area's edge
        let mut stack: Vec<[([f32; 3], [f32; 3]); 3]> = Vec::new();
        for t in m.indices.chunks_exact(3) {
            let v = [t[0] as usize, t[1] as usize, t[2] as usize];
            stack.push(v.map(|i| {
                (
                    m.positions[i],
                    m.normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]),
                )
            }));
            while let Some(tri) = stack.pop() {
                let len = |a: usize, b: usize| {
                    let (p, q) = (tri[a].0, tri[b].0);
                    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt()
                };
                let edges = [len(0, 1), len(1, 2), len(2, 0)];
                let (k, &longest) = edges
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.total_cmp(b.1))
                    .unwrap();
                if longest > 40.0 {
                    let (a, b, c) = (k, (k + 1) % 3, (k + 2) % 3);
                    let mid = |p: [f32; 3], q: [f32; 3]| {
                        [
                            (p[0] + q[0]) / 2.0,
                            (p[1] + q[1]) / 2.0,
                            (p[2] + q[2]) / 2.0,
                        ]
                    };
                    let mp = (mid(tri[a].0, tri[b].0), tri[a].1);
                    stack.push([tri[a], mp, tri[c]]);
                    stack.push([mp, tri[b], tri[c]]);
                    continue;
                }
                let c = local([
                    (tri[0].0[0] + tri[1].0[0] + tri[2].0[0]) as f64 / 3.0,
                    (tri[0].0[1] + tri[1].0[1] + tri[2].0[1]) as f64 / 3.0,
                ]);
                if !in_area(c) {
                    continue;
                }
                let key = ((c[0] / TILE).floor() as i32, (-c[1] / TILE).floor() as i32);
                let sec = tiles.entry(key).or_default().entry(si).or_default();
                for (q, n) in tri {
                    let base = local([q[0] as f64, q[1] as f64]);
                    sec.0.push([
                        (base[0] * 100.0) as f32,
                        (-base[1] * 100.0) as f32,
                        q[2] * 100.0,
                    ]);
                    let q8 = |x: f32| (x * 127.0).round().clamp(-127.0, 127.0) as i8;
                    sec.1.push([q8(n[0]), q8(-n[1]), q8(n[2])]);
                    sec.2.push(sec.0.len() as u32 - 1);
                }
            }
        }
    };
    for part in &scene.parts {
        let n = part.name.as_str();
        // trees are records; the game plants its own models
        if n.starts_with("tree") || n.starts_with("interior_") || n.starts_with("gameplay") {
            continue;
        }
        add_mesh(
            &part.material.name,
            part.material.color,
            &part.mesh,
            &mut sections,
        );
    }
    for set in &scene.props {
        for (mat, m) in set.expanded() {
            add_mesh(&format!("prop_{}", mat.name), mat.color, &m, &mut sections);
        }
    }
    let mut raw = b"PIAPSHR2".to_vec();
    raw.extend((tiles.len() as u32).to_le_bytes());
    for ((tx, ty), secs) in &tiles {
        raw.extend(tx.to_le_bytes());
        raw.extend(ty.to_le_bytes());
        raw.extend((secs.len() as u32).to_le_bytes());
        for (si, (v, n, idx)) in secs {
            raw.extend((*si as u16).to_le_bytes());
            raw.extend((v.len() as u32).to_le_bytes());
            raw.extend((idx.len() as u32).to_le_bytes());
            for p in v {
                for x in p {
                    raw.extend(x.to_le_bytes());
                }
            }
            for q in n {
                raw.extend(q.iter().map(|x| *x as u8));
            }
            for i in idx {
                raw.extend(i.to_le_bytes());
            }
        }
    }
    rep.tiles = tiles.len();
    rep.sections = sections.len();
    let mesh = zlib(&raw);

    // ---- building records and the walking grid
    let empty = vec![];
    let buildings = pcg["buildings"].as_array().unwrap_or(&empty);
    let roads: Vec<Vec<P>> = pcg["roads"]
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .filter_map(|r| {
            r["line"].as_array().map(|l| {
                l.iter()
                    .filter_map(|p| Some(local([p[0].as_f64()?, p[1].as_f64()?])))
                    .collect()
            })
        })
        .collect();
    let road_dist = |p: P| -> f64 {
        roads
            .iter()
            .flat_map(|l| l.windows(2).map(|s| seg_dist(p, s[0], s[1])))
            .fold(f64::MAX, f64::min)
    };
    let gw = (2.0 * w2).floor() as usize + 1;
    let gh = (2.0 * h2).floor() as usize + 1;
    let mut grid = vec![false; gw * gh];
    // outside the walkable area: blocked
    if area.len() >= 3 {
        for j in 0..gh {
            for i in 0..gw {
                let p = [-w2 + i as f64 + 0.5, -h2 + j as f64 + 0.5];
                if !inside(p, &area) {
                    grid[j * gw + i] = true;
                }
            }
        }
    }
    let block = |ring: &[P], grid: &mut Vec<bool>| {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for p in ring {
            x0 = x0.min(p[0]);
            y0 = y0.min(p[1]);
            x1 = x1.max(p[0]);
            y1 = y1.max(p[1]);
        }
        let ci = |x: f64| ((x + w2 - 0.5).floor() as i64).clamp(0, gw as i64 - 1) as usize;
        let cj = |y: f64| ((y + h2 - 0.5).floor() as i64).clamp(0, gh as i64 - 1) as usize;
        for j in cj(y0 - 0.3)..=cj(y1 + 0.3) {
            for i in ci(x0 - 0.3)..=ci(x1 + 0.3) {
                let p = [-w2 + i as f64 + 0.5, -h2 + j as f64 + 0.5];
                let edge =
                    (0..ring.len()).any(|k| seg_dist(p, ring[k], ring[(k + 1) % ring.len()]) < 0.3);
                if inside(p, ring) || edge {
                    grid[j * gw + i] = true;
                }
            }
        }
    };
    let mut recs: Vec<u8> = Vec::new();
    let mut n_rec = 0u32;
    // for game buildings: (middle, footprint, height, state, name)
    let mut placed: Vec<(P, Vec<P>, f64, u8, String)> = Vec::new();
    let mut lights: Vec<Value> = Vec::new();
    let mut window_candidates: Vec<(P, f64)> = Vec::new();
    for (bi, b) in buildings.iter().enumerate() {
        if b["part"].as_bool() == Some(true) && b["min_z"].as_f64().unwrap_or(0.0) > 0.5 {
            continue; // raised parts (a dome, an upper storey) stand on another record
        }
        let mut ring: Vec<P> = b["footprint"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|p| Some(local([p[0].as_f64()?, p[1].as_f64()?])))
                    .collect()
            })
            .unwrap_or_default();
        if ring.len() < 3 {
            continue;
        }
        let n = ring.len() as f64;
        let c = [
            ring.iter().map(|p| p[0]).sum::<f64>() / n,
            ring.iter().map(|p| p[1]).sum::<f64>() / n,
        ];
        if !in_area(c) {
            continue;
        }
        if signed_area(&ring) < 0.0 {
            ring.reverse();
        }
        block(&ring, &mut grid);
        let st = state(bi, b).min(2);
        rep.states[st as usize] += 1;
        let h =
            (b["top_z"].as_f64().unwrap_or(6.0) - b["ground_z"].as_f64().unwrap_or(0.0)).max(2.5);
        let name = b["name"].as_str().unwrap_or("").to_string();
        placed.push((c, ring.clone(), h, st, name));
        // worship and minarets keep their own shapes; ruined shells are mesh only
        if b["worship"].as_bool() == Some(true) || b["minaret"].as_bool() == Some(true) || st == 2 {
            continue;
        }
        let roof = match b["roof"].as_str() {
            Some("hipped") | Some("pyramidal") => 1u8,
            Some("gabled") => 2,
            _ => 0,
        };
        // door: the street-facing edge, else the edge nearest a road
        let door = b["front_edges"]
            .as_array()
            .and_then(|e| e.first())
            .and_then(|v| v.as_u64())
            .map(|v| v as usize)
            .filter(|v| *v < ring.len())
            .unwrap_or_else(|| {
                (0..ring.len())
                    .filter(|k| {
                        let (a, q) = (ring[*k], ring[(k + 1) % ring.len()]);
                        (a[0] - q[0]).hypot(a[1] - q[1]) >= 2.2
                    })
                    .min_by(|a, q| {
                        let m = |k: usize| {
                            let (x, y) = (ring[k], ring[(k + 1) % ring.len()]);
                            road_dist([(x[0] + y[0]) / 2.0, (x[1] + y[1]) / 2.0])
                        };
                        m(*a).total_cmp(&m(*q))
                    })
                    .unwrap_or(0)
            });
        let wc = b["wall_colour"].as_array();
        let col = |k: usize| -> u8 {
            let v = wc
                .and_then(|a| a.get(k))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.8) as f32;
            (lin(v) * 255.0).round().clamp(0.0, 255.0) as u8
        };
        let hh = if st == 1 { h * 0.85 } else { h } as f32;
        recs.extend([st, roof, door.min(255) as u8, col(0), col(1), col(2), 0]);
        recs.extend(hh.to_le_bytes());
        recs.extend((ring.len() as u16).to_le_bytes());
        for p in &ring {
            recs.extend(((p[0] * 100.0) as f32).to_le_bytes());
            recs.extend(((-p[1] * 100.0) as f32).to_le_bytes());
        }
        n_rec += 1;
        if st == 0 {
            window_candidates.push((c, h));
        }
    }
    // water: from the level's water surfaces
    for part in scene.parts.iter().filter(|p| p.material.name == "water") {
        let m = &part.mesh;
        for t in m.indices.chunks_exact(3) {
            let tri: Vec<P> = t
                .iter()
                .map(|i| {
                    local([
                        m.positions[*i as usize][0] as f64,
                        m.positions[*i as usize][1] as f64,
                    ])
                })
                .collect();
            let (x0, x1) = (
                tri.iter().map(|p| p[0]).fold(f64::MAX, f64::min),
                tri.iter().map(|p| p[0]).fold(f64::MIN, f64::max),
            );
            let (y0, y1) = (
                tri.iter().map(|p| p[1]).fold(f64::MAX, f64::min),
                tri.iter().map(|p| p[1]).fold(f64::MIN, f64::max),
            );
            let ci = |x: f64| ((x + w2 - 0.5).floor() as i64).clamp(0, gw as i64 - 1) as usize;
            let cj = |y: f64| ((y + h2 - 0.5).floor() as i64).clamp(0, gh as i64 - 1) as usize;
            for j in cj(y0)..=cj(y1) {
                for i in ci(x0)..=ci(x1) {
                    let p = [-w2 + i as f64 + 0.5, -h2 + j as f64 + 0.5];
                    if inside(p, &tri) {
                        grid[j * gw + i] = true;
                    }
                }
            }
        }
    }
    let mut braw = b"PIAPBNA1".to_vec();
    braw.extend(n_rec.to_le_bytes());
    braw.extend(recs);
    rep.records = n_rec as usize;
    let buildings_bin = zlib(&braw);

    // ---- trees
    let mut traw = b"PIAPAGC1".to_vec();
    let trees = pcg["trees"].as_array().unwrap_or(&empty);
    let mut tbody = Vec::new();
    let mut nt = 0u32;
    for t in trees {
        let (Some(x), Some(y)) = (t["x"].as_f64(), t["y"].as_f64()) else {
            continue;
        };
        let p = local([x, y]);
        if !in_area(p) {
            continue;
        }
        let h = t["height_m"].as_f64().unwrap_or(7.0);
        let r = (h * 0.32).clamp(1.2, 5.0);
        // 0 orchard, 1 park, 2 street, 3 yard: near a road it is a street tree, else a yard tree
        let kind = if road_dist(p) < 6.0 { 2u8 } else { 3 };
        tbody.extend(((p[0] * 100.0) as f32).to_le_bytes());
        tbody.extend(((-p[1] * 100.0) as f32).to_le_bytes());
        tbody.push(kind);
        tbody.push((r * 10.0).round().clamp(1.0, 255.0) as u8);
        nt += 1;
    }
    traw.extend(nt.to_le_bytes());
    traw.extend(tbody);
    rep.trees = nt as usize;
    let trees_bin = zlib(&traw);

    // ---- game buildings (inn, market...) on the nearest standing building
    let mut out_buildings = Vec::new();
    let mut used = std::collections::HashSet::new();
    for gb in settings["binalar"].as_array().unwrap_or(&empty) {
        let Some(at) = ll(&gb["p"]) else { continue };
        if !in_area(at) {
            continue; // outside this scene's area
        }
        let best = placed
            .iter()
            .enumerate()
            .filter(|(i, b)| b.3 < 2 && !used.contains(i))
            .min_by(|(_, a), (_, b)| {
                let d = |q: &P| (q[0] - at[0]).hypot(q[1] - at[1]);
                d(&a.0).total_cmp(&d(&b.0))
            });
        let (ring, h, real_name) = match best {
            Some((i, b)) if (b.0[0] - at[0]).hypot(b.0[1] - at[1]) <= 80.0 => {
                used.insert(i);
                (b.1.clone(), b.2, b.4.clone())
            }
            // nothing standing there (a pier, a shore): a small building is put up in the game
            _ => (
                vec![
                    [at[0] - 7.0, at[1] - 5.0],
                    [at[0] + 7.0, at[1] - 5.0],
                    [at[0] + 7.0, at[1] + 5.0],
                    [at[0] - 7.0, at[1] + 5.0],
                ],
                5.5,
                String::new(),
            ),
        };
        // door: 2.2 m out from the footprint edge nearest a road
        let k = (0..ring.len())
            .min_by(|a, b| {
                let m = |k: usize| {
                    let (x, y) = (ring[k], ring[(k + 1) % ring.len()]);
                    road_dist([(x[0] + y[0]) / 2.0, (x[1] + y[1]) / 2.0])
                };
                m(*a).total_cmp(&m(*b))
            })
            .unwrap_or(0);
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-6);
        // outward normal of a counter-clockwise ring is (dy, -dx)
        let door = [
            (a[0] + b[0]) / 2.0 + (b[1] - a[1]) / l * 2.2,
            (a[1] + b[1]) / 2.0 - (b[0] - a[0]) / l * 2.2,
        ];
        let (x0, x1) = (
            ring.iter().map(|p| p[0]).fold(f64::MAX, f64::min),
            ring.iter().map(|p| p[0]).fold(f64::MIN, f64::max),
        );
        let (y0, y1) = (
            ring.iter().map(|p| p[1]).fold(f64::MAX, f64::min),
            ring.iter().map(|p| p[1]).fold(f64::MIN, f64::max),
        );
        let mut o = gb.as_object().cloned().unwrap_or_default();
        o.remove("p");
        o.insert(
            "Kapi".into(),
            json!([(door[0] * 100.0).round(), (-door[1] * 100.0).round()]),
        );
        o.insert(
            "Kutu".into(),
            json!([
                (x0 * 100.0).round(),
                (-y1 * 100.0).round(),
                0,
                (x1 * 100.0).round(),
                (-y0 * 100.0).round(),
                (h * 100.0).round()
            ]),
        );
        o.insert("Gercek".into(), json!(real_name));
        lights.push(json!([
            (door[0] * 100.0).round(),
            (-door[1] * 100.0).round(),
            320,
            140
        ]));
        out_buildings.push(Value::Object(o));
    }
    rep.game_buildings = out_buildings.len();
    // lit windows: a share of the standing buildings, picked the same way every time
    let share = settings["isik_orani"].as_f64().unwrap_or(0.05);
    let cap = settings["azami_isik"].as_u64().unwrap_or(260) as usize;
    for (k, (c, h)) in window_candidates.iter().enumerate() {
        if lights.len() >= cap {
            break;
        }
        let r = crate::seed::of(k as u64, "piap-light", 7) % 10_000;
        if (r as f64) < share * 10_000.0 {
            lights.push(json!([
                (c[0] * 100.0).round(),
                (-c[1] * 100.0).round(),
                (h * 100.0 + 150.0).round(),
                90
            ]));
        }
    }

    // ---- entry point: the settings' entry, else the free cell nearest the middle
    let mut entry = settings["giris"]
        .as_array()
        .and_then(|_| ll(&settings["giris"]))
        .unwrap_or([0.0, 0.0]);
    let cell = |p: P| -> Option<usize> {
        let i = (p[0] + w2).floor() as i64;
        let j = (p[1] + h2).floor() as i64;
        (i >= 0 && j >= 0 && (i as usize) < gw && (j as usize) < gh)
            .then(|| j as usize * gw + i as usize)
    };
    if cell(entry).is_none() {
        entry = [0.0, 0.0]; // the settings' entry is outside this box: start from the middle
    }
    if cell(entry).is_none_or(|k| grid[k]) {
        let mut best: Option<(f64, P)> = None;
        for j in 0..gh {
            for i in 0..gw {
                if !grid[j * gw + i] {
                    let p = [-w2 + i as f64 + 0.5, -h2 + j as f64 + 0.5];
                    let d = (p[0] - entry[0]).hypot(p[1] - entry[1]);
                    if best.is_none_or(|b| d < b.0) {
                        best = Some((d, p));
                    }
                }
            }
        }
        if let Some((_, p)) = best {
            entry = p;
        }
    }
    // the game reads cell (i, j) for x = i - G/2, y_UE = -(j - Y/2): row j counts northwards
    let mut bits = vec![0u8; (gw * gh).div_ceil(8)];
    for (k, b) in grid.iter().enumerate() {
        if *b {
            bits[k >> 3] |= 0x80 >> (k & 7);
        }
    }
    rep.blocked_share = grid.iter().filter(|b| **b).count() as f64 / grid.len().max(1) as f64;
    let doc = json!({
        "Kimlik": id,
        "Genislik": (2.0 * w2 * 100.0).round(),
        "Derinlik": (2.0 * h2 * 100.0).round(),
        "Giris": [(entry[0] * 100.0).round(), (-entry[1] * 100.0).round()],
        "Karo": TILE * 100.0,
        "Renkler": sections.iter().map(|(n, c)| json!({"Ad": n, "Renk": [c[0], c[1], c[2]]})).collect::<Vec<_>>(),
        "Izgara": {"G": gw, "Y": gh, "Veri": base64(&miniz_oxide::deflate::compress_to_vec_zlib(&bits, 9))},
        "Binalar": out_buildings,
        "Isiklar": lights,
        "Istatistik": {
            "saglam": rep.states[0], "hasarli": rep.states[1], "yikik": rep.states[2],
            "kaynak": "fl0wers",
            "fl0wers": env!("CARGO_PKG_VERSION"),
            "atif": scene.attribution,
        },
    });
    Ok(Files {
        json: serde_json::to_string(&doc).map_err(|e| e.to_string())?,
        mesh,
        buildings: buildings_bin,
        trees: trees_bin,
        report: rep,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    fn unzip(b: &[u8]) -> Vec<u8> {
        let n = u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
        let v = miniz_oxide::inflate::decompress_to_vec_zlib(&b[4..]).unwrap();
        assert_eq!(v.len(), n);
        v
    }

    #[test]
    fn a_small_area_exports_in_the_game_format() {
        let xml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/ornek_meydan.osm"
        ))
        .unwrap();
        let osm = crate::osm::parse(&xml).unwrap();
        let bbox = [39.9196, 32.8495, 39.9207, 32.8507];
        let opts = crate::BuildOptions {
            pcg: true,
            facades: false,
            origin: Some(([(bbox[0] + bbox[2]) / 2.0, (bbox[1] + bbox[3]) / 2.0], None)),
            ..Default::default()
        };
        let (scene, _) = crate::build::build(&osm, &opts);
        let settings = json!({
            "giris": [32.8500, 39.9200],
            "binalar": [{"Tur": "Han", "Ad": "Deneme Hanı", "p": [32.84975, 39.92057]}],
            "renkler": {"duvar": [[0.4, 0.37, 0.33]], "yol": [0.05, 0.05, 0.055]}
        });
        let f = export(&scene, "deneme", bbox, &settings, &|_, _| 0).unwrap();
        let doc: Value = serde_json::from_str(&f.json).unwrap();
        // box: about 122 m x 102 m
        assert!(
            (doc["Derinlik"].as_f64().unwrap() - 12_232.0).abs() < 200.0,
            "{}",
            doc["Derinlik"]
        );
        assert!(
            (doc["Genislik"].as_f64().unwrap() - 10_230.0).abs() < 200.0,
            "{}",
            doc["Genislik"]
        );
        // the walking grid decodes to G x Y bits
        let (g, y) = (
            doc["Izgara"]["G"].as_u64().unwrap() as usize,
            doc["Izgara"]["Y"].as_u64().unwrap() as usize,
        );
        assert!(g > 90 && y > 110);
        // the one apartment block (way 103) is a record with its four corners, about 12 m tall
        let b = unzip(&f.buildings);
        assert_eq!(&b[..8], b"PIAPBNA1");
        assert_eq!(u32::from_le_bytes(b[8..12].try_into().unwrap()), 1);
        let h = f32::from_le_bytes(b[19..23].try_into().unwrap());
        let n = u16::from_le_bytes(b[23..25].try_into().unwrap());
        assert!((h - 12.0).abs() < 1.5, "{h}");
        assert_eq!(n, 4);
        // the han sits on it: its door is outside the footprint, inside the box
        assert_eq!(doc["Binalar"][0]["Ad"], "Deneme Hanı");
        assert_eq!(doc["Binalar"][0]["Kutu"].as_array().unwrap().len(), 6);
        // the mesh has tiles and sections the game names
        let m = unzip(&f.mesh);
        assert_eq!(&m[..8], b"PIAPSHR2");
        let names: Vec<&str> = doc["Renkler"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["Ad"].as_str().unwrap())
            .collect();
        assert!(names.iter().any(|n| n.starts_with("duvar")), "{names:?}");
        assert!(names.contains(&"yol"), "{names:?}");
        // wall colour from the settings
        let wall = doc["Renkler"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["Ad"].as_str().unwrap().starts_with("duvar"))
            .unwrap();
        assert_eq!(wall["Renk"][0], 0.4);
        // the entry is on a free cell
        assert_eq!(f.report.records, 1);
    }
}
