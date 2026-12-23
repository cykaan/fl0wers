// SPDX-License-Identifier: MIT OR Apache-2.0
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
/// War damage the way PIAP's city tool (`Tools/sehir/isle.py`) places it: a base chance
/// (`taban_hasar`), raised near fighting points (`odaklar`: middle, radius, strength) and
/// front lines (`hatlar`). A building is ruined when its roll is under 0.55 × chance,
/// damaged under the chance. Places of worship were rebuilt after the war (intact, shell
/// hits patched with orange bricks) unless chaos rules the city (`kaos`); historic and
/// protected (`korunan`, by name) buildings are at most damaged.
pub struct Damage {
    pub on: bool,
    pub chaos: bool,
    base: f64,
    points: Vec<(P, f64, f64)>,
    lines: Vec<(Vec<P>, f64, f64)>,
    pub protected: Vec<String>,
    pub barricades: Vec<Vec<P>>,
}

impl Damage {
    fn from_settings(s: &Value, ll: &dyn Fn(&Value) -> Option<P>, on: bool) -> Damage {
        let num = |v: &Value, d: f64| v.as_f64().unwrap_or(d);
        let list = |k: &str| s[k].as_array().cloned().unwrap_or_default();
        Damage {
            on: on && !s.is_null(),
            chaos: s["kaos"].as_bool().unwrap_or(false),
            base: num(&s["taban_hasar"], 0.08),
            points: list("odaklar")
                .iter()
                .filter_map(|o| Some((ll(&o["p"])?, num(&o["r"], 300.0), num(&o["s"], 0.5))))
                .collect(),
            lines: list("hatlar")
                .iter()
                .map(|h| {
                    let pts = h["p"]
                        .as_array()
                        .map(|a| a.iter().filter_map(ll).collect())
                        .unwrap_or_default();
                    (pts, num(&h["r"], 150.0), num(&h["s"], 0.5))
                })
                .collect(),
            protected: list("korunan")
                .iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect(),
            barricades: list("barikatlar")
                .iter()
                .map(|b| {
                    b["p"]
                        .as_array()
                        .map(|a| a.iter().filter_map(ll).collect())
                        .unwrap_or_default()
                })
                .collect(),
        }
    }

    /// The chance of damage at `p` (0..1).
    pub fn chance(&self, p: P) -> f64 {
        let mut s = self.base;
        for (c, r, k) in &self.points {
            s = s.max(k * (1.0 - (p[0] - c[0]).hypot(p[1] - c[1]) / r).max(0.0));
        }
        for (l, r, k) in &self.lines {
            let d = l
                .windows(2)
                .map(|w| seg_dist(p, w[0], w[1]))
                .fold(f64::MAX, f64::min);
            if d < f64::MAX {
                s = s.max(k * (1.0 - d / r).max(0.0));
            }
        }
        s.min(1.0)
    }

    /// 0 intact, 1 damaged, 2 ruined, for a building at `p` with the roll `roll` (0..1).
    pub fn state(&self, p: P, roll: f64, worship: bool, kept: bool) -> u8 {
        if !self.on {
            return 0;
        }
        let ph = self.chance(p);
        let st = if roll < ph * 0.55 {
            2
        } else if roll < ph {
            1
        } else {
            0
        };
        if worship && !self.chaos {
            0
        } else if kept && !worship {
            st.min(1)
        } else {
            st
        }
    }
}

/// A box of `size` (length, width, height) metres standing at `p`, turned by `a`.
fn add_box(m: &mut crate::mesh::Mesh, p: P, z: f64, size: [f64; 3], a: f64) {
    let (c, s) = (a.cos(), a.sin());
    let (hx, hy) = (size[0] / 2.0, size[1] / 2.0);
    let corner = |u: f64, v: f64| [p[0] + u * c - v * s, p[1] + u * s + v * c];
    let r = [
        corner(-hx, -hy),
        corner(hx, -hy),
        corner(hx, hy),
        corner(-hx, hy),
    ];
    add_prism(m, &r, z, z + size[2]);
}

/// Walls and a flat top over the counter-clockwise ring `r`, from `z0` to `z1`.
fn add_prism(m: &mut crate::mesh::Mesh, r: &[P], z0: f64, z1: f64) {
    let mut quad = |q: [[f64; 3]; 4], n: [f32; 3]| {
        let i0 = m.positions.len() as u32;
        for v in q {
            m.positions.push([v[0] as f32, v[1] as f32, v[2] as f32]);
            m.normals.push(n);
        }
        m.indices.extend([i0, i0 + 1, i0 + 2, i0, i0 + 2, i0 + 3]);
    };
    for k in 0..r.len() {
        let (a, b) = (r[k], r[(k + 1) % r.len()]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l < 0.01 {
            continue;
        }
        let n = [((b[1] - a[1]) / l) as f32, (-(b[0] - a[0]) / l) as f32, 0.0];
        quad(
            [
                [a[0], a[1], z0],
                [b[0], b[1], z0],
                [b[0], b[1], z1],
                [a[0], a[1], z1],
            ],
            n,
        );
    }
    // top: a fan, enough for the small convex pieces used here
    let i0 = m.positions.len() as u32;
    for p in r {
        m.positions.push([p[0] as f32, p[1] as f32, z1 as f32]);
        m.normals.push([0.0, 0.0, 1.0]);
    }
    for k in 1..r.len().saturating_sub(1) as u32 {
        m.indices.extend([i0, i0 + k, i0 + k + 1]);
    }
}

/// A ruined building: its outer walls in 4 m pieces broken off at different heights, some
/// burnt black, and rubble heaped inside.
fn ruined_shell(
    r: &[P],
    z0: f64,
    h: f64,
    key: u64,
    out: &mut BTreeMap<&'static str, crate::mesh::Mesh>,
) {
    let mut piece = 0u64;
    for k in 0..r.len() {
        let (a, b) = (r[k], r[(k + 1) % r.len()]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l < 0.3 {
            continue;
        }
        // inward (the ring runs counter-clockwise): 0.7 m thick
        let (nx, ny) = (-(b[1] - a[1]) / l * 0.7, (b[0] - a[0]) / l * 0.7);
        let n = (l / 4.0).ceil() as usize;
        for i in 0..n {
            let (t0, t1) = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
            let p0 = [a[0] + (b[0] - a[0]) * t0, a[1] + (b[1] - a[1]) * t0];
            let p1 = [a[0] + (b[0] - a[0]) * t1, a[1] + (b[1] - a[1]) * t1];
            piece += 1;
            let z = h * (0.15 + 0.6 * crate::seed::unit(key ^ piece, "piap-ruin"));
            let burnt = crate::seed::unit(key ^ piece, "piap-burnt") < 0.35;
            let m = out
                .entry(if burnt { "yanik" } else { "walls_ruin" })
                .or_default();
            add_prism(
                m,
                &[p0, p1, [p1[0] + nx, p1[1] + ny], [p0[0] + nx, p0[1] + ny]],
                z0,
                z0 + z,
            );
        }
    }
    // rubble: boxes inside the outline
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in r {
        x0 = x0.min(p[0]);
        y0 = y0.min(p[1]);
        x1 = x1.max(p[0]);
        y1 = y1.max(p[1]);
    }
    let area = signed_area(r).abs();
    let n = (area / 40.0).clamp(2.0, 12.0) as u64;
    for i in 0..n * 3 {
        let u = |s: &str| crate::seed::unit(key ^ (i + 1000), s);
        let p = [x0 + (x1 - x0) * u("rx"), y0 + (y1 - y0) * u("ry")];
        if !inside(p, r) {
            continue;
        }
        add_box(
            out.entry("moloz").or_default(),
            p,
            z0,
            [
                0.6 + 1.6 * u("sx"),
                0.6 + 1.6 * u("sy"),
                0.3 + 0.9 * u("sz"),
            ],
            u("a") * 3.1,
        );
    }
}

/// Repair patches on a rebuilt roof at height `z`: 3.5 m cells of site brick, thicker
/// around one to three shell hits.
fn brick_patches(r: &[P], z: f64, key: u64, m: &mut crate::mesh::Mesh) {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in r {
        x0 = x0.min(p[0]);
        y0 = y0.min(p[1]);
        x1 = x1.max(p[0]);
        y1 = y1.max(p[1]);
    }
    let hits: Vec<P> = (0..1 + (crate::seed::unit(key, "piap-hits") * 3.0) as u64)
        .map(|i| {
            let u = |s: &str| crate::seed::unit(key ^ (i + 77), s);
            [x0 + (x1 - x0) * u("hx"), y0 + (y1 - y0) * u("hy")]
        })
        .collect();
    const CELL: f64 = 3.5;
    let mut y = y0;
    let mut i = 0u64;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            i += 1;
            let sq = [[x, y], [x + CELL, y], [x + CELL, y + CELL], [x, y + CELL]];
            let near = hits
                .iter()
                .map(|h| (h[0] - x - CELL / 2.0).hypot(h[1] - y - CELL / 2.0))
                .fold(f64::MAX, f64::min)
                < CELL * 1.5;
            let p = 0.28 * if near { 1.6 } else { 0.5 };
            if sq.iter().all(|c| inside(*c, r)) && crate::seed::unit(key ^ i, "piap-brick") < p {
                add_prism(m, &sq, z, z + 0.06);
            }
            x += CELL;
        }
        y += CELL;
    }
}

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
    // a ruined level ages every material (`paving_aged`): the same section as the fresh one
    match m.strip_suffix("_aged").unwrap_or(m) {
        // road surfaces become sections the game textures (Asfalt for "yol", Beton for
        // stone-paved footways, Toprak for earth tracks, Cakil for gravel); every one of
        // them is flat, so ruins never cut a road
        "asphalt" | "asphalt_bridge" | "parking_asphalt" | "road_marking" | "cobblestone"
        | "wood_deck" | "metal_deck" => "yol".into(),
        "ground" | "dirt" | "sand" | "shore" | "mud" => "zemin".into(),
        "grass" | "scrub" | "shrub_ground" | "meadow" | "marsh" | "reed" | "pitch" | "orchard"
        | "orchard_rows" | "vineyard" | "vine_rows" => "yesil".into(),
        "farmland" | "furrows" | "flower_soil" => "bahce".into(),
        "water" | "pool_water" | "water_mid" | "water_deep" => "su".into(),
        "paving" | "bridge_concrete" | "stairs_concrete" | "concrete" | "kerb" | "pool_coping" => {
            "beton".into()
        }
        "stone_wall" | "fountain_stone" | "grave_stone" | "rock" => "tas".into(),
        "gravel" => "cakil".into(),
        "railing_metal" | "street_metal" | "shelter_metal" | "rail_steel" | "pylon_steel"
        | "wire" | "play_red" => "celik".into(),
        "play_yellow" | "play_blue" => "pano".into(),
        // (each colour a section of its own: signs and awnings are told apart by it)
        p if p != "sign_paint"
            && [
                "shop_paint",
                "shop_lettering",
                "stall_cloth",
                "goods_",
                "sign_",
                "poster_paper",
                "flowers_",
            ]
            .iter()
            .any(|k| p.starts_with(k)) =>
        {
            format!("pano_{p}")
        }
        // (one paint, several colours: red, white and lamps at a level crossing)
        "sign_paint" => {
            let c = colour.map(|v| (v * 255.0).round() as u8);
            format!("pano_{:02x}{:02x}{:02x}", c[0], c[1], c[2])
        }
        "cabinet_metal" => "celik".into(),
        "kiosk_paint" => "pano".into(),
        _ => m.to_string(),
    }
}

/// The family a section's texture is picked by, where many sections share one: their colours
/// tell them apart, so two of one family and one colour are the same section.
fn family(section: &str) -> Option<&'static str> {
    ["cati_", "prop_", "pano_", "duvar_walls"]
        .into_iter()
        .find(|f| section.starts_with(f) && section != "duvar_walls_ruin")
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
/// With `damage` on, war damage follows the settings the way PIAP's own city tool does
/// (see [`Damage`]); off, every building stands intact.
pub fn export(
    scene: &Scene,
    id: &str,
    bbox: [f64; 4],
    settings: &Value,
    damage: bool,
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

    let empty = vec![];
    let buildings = pcg["buildings"].as_array().unwrap_or(&empty);
    let road_lines: Vec<(Vec<P>, bool)> = pcg["roads"]
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .filter_map(|r| {
            let main = matches!(r["class"].as_str(), Some("arterial" | "collector"));
            r["line"].as_array().map(|l| {
                (
                    l.iter()
                        .filter_map(|p| Some(local([p[0].as_f64()?, p[1].as_f64()?])))
                        .collect(),
                    main,
                )
            })
        })
        .collect();
    let roads: Vec<Vec<P>> = road_lines.iter().map(|r| r.0.clone()).collect();

    // ---- war damage: one state per building, decided before the mesh so ruined
    // buildings can lose their whole shape there
    let dmg = Damage::from_settings(settings, &ll, damage);
    let mut states: Vec<u8> = vec![0; buildings.len()];
    let mut ruined: Vec<(Vec<P>, [f64; 4])> = Vec::new();
    // extra shapes: ruined shells, rubble, burnt cars, sand bags, brick patches
    let mut debris: BTreeMap<&'static str, crate::mesh::Mesh> = BTreeMap::new();
    let ring_of = |b: &Value| -> Vec<P> {
        let mut r: Vec<P> = b["footprint"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|p| Some(local([p[0].as_f64()?, p[1].as_f64()?])))
                    .collect()
            })
            .unwrap_or_default();
        if signed_area(&r) < 0.0 {
            r.reverse();
        }
        r
    };
    // ---- wall colours: with the city's palette (settings `renkler.duvar`) each building
    // takes one of its colours, the same in the far mesh and in the game's facade kit
    let palette: Vec<[f64; 3]> = settings["renkler"]["duvar"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|c| {
                    let c = c.as_array()?;
                    Some([
                        c.first()?.as_f64()?,
                        c.get(1)?.as_f64()?,
                        c.get(2)?.as_f64()?,
                    ])
                })
                .collect()
        })
        .unwrap_or_default();
    let mut paint: Vec<Option<usize>> = vec![None; buildings.len()];
    // footprints by 25 m cell, to find whose wall a triangle is
    let mut walls_of: Vec<(Vec<P>, usize)> = Vec::new();
    let mut wgrid: std::collections::HashMap<(i64, i64), Vec<usize>> = Default::default();
    if !palette.is_empty() {
        for (bi, b) in buildings.iter().enumerate() {
            let ring = ring_of(b);
            if ring.len() < 3 {
                continue;
            }
            let n = ring.len() as f64;
            let c = [
                ring.iter().map(|p| p[0]).sum::<f64>() / n,
                ring.iter().map(|p| p[1]).sum::<f64>() / n,
            ];
            let key = crate::seed::key_xy(c[0] + mid[0], c[1] + mid[1]);
            let k = ((crate::seed::unit(key, "piap-renk") * palette.len() as f64) as usize)
                .min(palette.len() - 1);
            paint[bi] = Some(k);
            let (x0, y0, x1, y1) = ring
                .iter()
                .fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |a, p| {
                    (a.0.min(p[0]), a.1.min(p[1]), a.2.max(p[0]), a.3.max(p[1]))
                });
            let i = walls_of.len();
            for gx in (x0 / 25.0).floor() as i64..=(x1 / 25.0).floor() as i64 {
                for gy in (y0 / 25.0).floor() as i64..=(y1 / 25.0).floor() as i64 {
                    wgrid.entry((gx, gy)).or_default().push(i);
                }
            }
            walls_of.push((ring, k));
        }
    }
    let paint_at = |p: P| -> Option<usize> {
        let key = ((p[0] / 25.0).floor() as i64, (p[1] / 25.0).floor() as i64);
        wgrid
            .get(&key)?
            .iter()
            .map(|&i| &walls_of[i])
            .find_map(|(r, k)| {
                (inside(p, r)
                    || (0..r.len()).any(|j| seg_dist(p, r[j], r[(j + 1) % r.len()]) < 0.5))
                .then_some(*k)
            })
    };
    for (bi, b) in buildings.iter().enumerate() {
        if !dmg.on || b["part"].as_bool() == Some(true) && b["min_z"].as_f64().unwrap_or(0.0) > 0.5
        {
            continue;
        }
        let ring = ring_of(b);
        if ring.len() < 3 {
            continue;
        }
        let n = ring.len() as f64;
        let c = [
            ring.iter().map(|p| p[0]).sum::<f64>() / n,
            ring.iter().map(|p| p[1]).sum::<f64>() / n,
        ];
        let worship = b["worship"].as_bool() == Some(true) || b["minaret"].as_bool() == Some(true);
        let kept = b["historic"].as_bool() == Some(true)
            || b["name"]
                .as_str()
                .is_some_and(|nm| !nm.is_empty() && dmg.protected.iter().any(|k| k == nm));
        let key = crate::seed::key_xy(c[0] + mid[0], c[1] + mid[1]);
        let st = dmg.state(c, crate::seed::unit(key, "piap-damage"), worship, kept);
        states[bi] = st;
        let z0 = b["ground_z"].as_f64().unwrap_or(0.0);
        let h = (b["top_z"].as_f64().unwrap_or(6.0) - z0).max(2.5);
        if st == 2 {
            let bb = ring
                .iter()
                .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, p| {
                    [
                        a[0].min(p[0]),
                        a[1].min(p[1]),
                        a[2].max(p[0]),
                        a[3].max(p[1]),
                    ]
                });
            ruined_shell(&ring, z0, h, key, &mut debris);
            ruined.push((ring, bb));
        } else if worship && b["worship"].as_bool() == Some(true) && !dmg.chaos {
            // rebuilt after the war: shell hits patched with orange site bricks
            if crate::seed::unit(key, "piap-patch") < 0.75 {
                brick_patches(&ring, z0 + h, key, debris.entry("tugla").or_default());
            }
        }
    }
    if dmg.on {
        // burnt cars on main roads, more where the fighting was
        for (li, (line, main)) in road_lines.iter().enumerate() {
            if !main {
                continue;
            }
            let mut along = 0.0;
            for (si, s) in line.windows(2).enumerate() {
                let len = (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1]);
                let mut t = (90.0 - along % 60.0) % 60.0;
                while t < len {
                    let p = [
                        s[0][0] + (s[1][0] - s[0][0]) * t / len,
                        s[0][1] + (s[1][1] - s[0][1]) * t / len,
                    ];
                    let key = crate::seed::mix((li as u64) << 32 | (si as u64) << 12 | t as u64);
                    if in_area(p) && crate::seed::unit(key, "piap-car") < dmg.chance(p) * 1.4 {
                        let a = (s[1][1] - s[0][1]).atan2(s[1][0] - s[0][0])
                            + (crate::seed::unit(key, "piap-car-turn") - 0.5);
                        let off = (crate::seed::unit(key, "piap-car-side") - 0.5) * 3.0;
                        let q = [p[0] - a.sin() * off, p[1] + a.cos() * off];
                        add_box(
                            debris.entry("yanik").or_default(),
                            q,
                            0.0,
                            [4.3, 1.8, 1.35],
                            a,
                        );
                    }
                    t += 60.0;
                }
                along += len;
            }
        }
        // sand-bag barricades along the settings' lines
        for line in &dmg.barricades {
            for s in line.windows(2) {
                let len = (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1]);
                let a = (s[1][1] - s[0][1]).atan2(s[1][0] - s[0][0]);
                let mut t = 0.0;
                while t < len {
                    let p = [
                        s[0][0] + (s[1][0] - s[0][0]) * t / len,
                        s[0][1] + (s[1][1] - s[0][1]) * t / len,
                    ];
                    let hgt =
                        1.1 + 0.3 * crate::seed::unit(crate::seed::key_xy(p[0], p[1]), "piap-bag");
                    add_box(debris.entry("kum").or_default(), p, 0.0, [1.2, 0.8, hgt], a);
                    t += 1.25;
                }
            }
        }
    }
    let ruin_hit = |p: P| -> bool {
        ruined.iter().any(|(r, b)| {
            p[0] >= b[0] - 0.4
                && p[0] <= b[2] + 0.4
                && p[1] >= b[1] - 0.4
                && p[1] <= b[3] + 0.4
                && (inside(p, r)
                    || (0..r.len()).any(|k| seg_dist(p, r[k], r[(k + 1) % r.len()]) < 0.35))
        })
    };

    // ---- mesh: sections by colour, tiles of 250 m by triangle middle
    const TILE: f64 = 250.0;
    let mut sections: Vec<(String, [f64; 3])> = Vec::new();
    let mut sec_index: BTreeMap<String, usize> = BTreeMap::new();
    // tile -> section -> (verts cm, normals, indices)
    // verts (cm), normals, indices, and the index of each vertex already written (shared
    // corners are written once: about half the file)
    // a triangle: (position, normal) at each corner
    type Tri = [([f32; 3], [f32; 3]); 3];
    type Sec = (
        Vec<[f32; 3]>,
        Vec<[i8; 3]>,
        Vec<u32>,
        std::collections::HashMap<([i32; 3], [i8; 3]), u32>,
    );
    let mut tiles: BTreeMap<(i32, i32), BTreeMap<usize, Sec>> = BTreeMap::new();
    let mut add_mesh = |material: &str,
                        colour: [f32; 3],
                        m: &crate::mesh::Mesh,
                        sections: &mut Vec<(String, [f64; 3])>| {
        let name = section_for(material, colour);
        let painted_walls =
            name.starts_with("duvar_walls") && name != "duvar_walls_ruin" && !palette.is_empty();
        let flat = matches!(
            name.as_str(),
            "yol"
                | "zemin"
                | "yesil"
                | "bahce"
                | "su"
                | "beton"
                | "kum"
                | "cakil"
                | "tugla"
                | "yanik"
                | "moloz"
                | "duvar_walls_ruin"
        );
        let si = match sec_index.get(&name) {
            Some(&i) => i,
            None => {
                let kind = &name[..4.min(name.len())];
                let turn = sec_index.keys().filter(|n| n.starts_with(kind)).count();
                let c = colour_for(&name, colour, renk, turn);
                // the same colour to the eye: within the steps of an 8-bit one
                let same = |o: &[f64; 3]| (0..3).all(|k| (o[k] - c[k]).abs() < 1.0 / 255.0);
                let i = family(&name)
                    .and_then(|f| {
                        sections
                            .iter()
                            .position(|(n, o)| family(n) == Some(f) && same(o))
                    })
                    .unwrap_or_else(|| {
                        sections.push((name.clone(), c));
                        sections.len() - 1
                    });
                sec_index.insert(name.clone(), i);
                i
            }
        };
        // big triangles (flat ground, squares) are split until they fit a tile cell and can
        // be cut at the area's edge
        let mut stack: Vec<(usize, Tri)> = Vec::new();
        for t in m.indices.as_chunks::<3>().0 {
            let v = [t[0] as usize, t[1] as usize, t[2] as usize];
            if !flat && !ruined.is_empty() {
                let c = local([
                    v.iter().map(|i| m.positions[*i][0] as f64).sum::<f64>() / 3.0,
                    v.iter().map(|i| m.positions[*i][1] as f64).sum::<f64>() / 3.0,
                ]);
                if ruin_hit(c) {
                    continue;
                }
            }
            if painted_walls {
                let c = local([
                    v.iter().map(|i| m.positions[*i][0] as f64).sum::<f64>() / 3.0,
                    v.iter().map(|i| m.positions[*i][1] as f64).sum::<f64>() / 3.0,
                ]);
                if let Some(k) = paint_at(c) {
                    let pname = format!("duvar{k}");
                    let si = *sec_index.entry(pname.clone()).or_insert_with(|| {
                        sections.push((pname, palette[k]));
                        sections.len() - 1
                    });
                    stack.push((
                        si,
                        v.map(|i| {
                            (
                                m.positions[i],
                                m.normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]),
                            )
                        }),
                    ));
                }
            }
            if stack.is_empty() {
                stack.push((
                    si,
                    v.map(|i| {
                        (
                            m.positions[i],
                            m.normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]),
                        )
                    }),
                ));
            }
            while let Some((si, tri)) = stack.pop() {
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
                // a triangle wholly inside the area goes in as it is (its middle picks the
                // tile); one across the area's edge is cut down until it fits; a very big one
                // (flat ground) is cut to tile size so tiles stay even
                let inside_all = tri
                    .iter()
                    .all(|(p, _)| in_area(local([p[0] as f64, p[1] as f64])));
                if (!inside_all && longest > 25.0) || longest > TILE as f32 {
                    let (a, b, c) = (k, (k + 1) % 3, (k + 2) % 3);
                    let mid = |p: [f32; 3], q: [f32; 3]| {
                        [
                            (p[0] + q[0]) / 2.0,
                            (p[1] + q[1]) / 2.0,
                            (p[2] + q[2]) / 2.0,
                        ]
                    };
                    let mp = (mid(tri[a].0, tri[b].0), tri[a].1);
                    stack.push((si, [tri[a], mp, tri[c]]));
                    stack.push((si, [mp, tri[b], tri[c]]));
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
                    let pos = [
                        (base[0] * 100.0) as f32,
                        (-base[1] * 100.0) as f32,
                        q[2] * 100.0,
                    ];
                    let q8 = |x: f32| (x * 127.0).round().clamp(-127.0, 127.0) as i8;
                    let nrm = [q8(n[0]), q8(-n[1]), q8(n[2])];
                    let key = (pos.map(|v| v.round() as i32), nrm);
                    let next = sec.0.len() as u32;
                    let i = *sec.3.entry(key).or_insert(next);
                    if i == next {
                        sec.0.push(pos);
                        sec.1.push(nrm);
                    }
                    sec.2.push(i);
                }
            }
        }
    };
    for part in &scene.parts {
        let n = part.name.as_str();
        // trees are records; the game plants its own models
        // road markings share the road's colour in the game: only weight there
        if n.starts_with("tree")
            || n.starts_with("interior_")
            || n.starts_with("gameplay")
            || part.material.name == "road_marking"
            // flat-roof parapets: a low edge only seen up close, where the game builds
            // its own kit facades; they would add about 40% to the city mesh
            || part.material.name.starts_with("parapets")
            // roof clutter: thousands of small pieces the game's city mesh can do without
            || part.name.starts_with("rooftop_")
            // ground cover patches: tens of thousands over a whole city, too heavy for the
            // game's single city mesh
            || part.material.name.starts_with("ground_grass")
            || part.material.name.starts_with("ground_dry_grass")
            || part.material.name.starts_with("ground_rock")
        {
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
    for (name, m) in debris.iter_mut() {
        let colour: [f32; 3] = match *name {
            "tugla" => [0.81, 0.55, 0.36],
            "kum" => [0.76, 0.68, 0.52],
            "yanik" => [0.17, 0.16, 0.15],
            "moloz" => [0.62, 0.58, 0.53],
            _ => [0.75, 0.72, 0.68],
        };
        // shapes were made in scene-local metres; add_mesh expects level coordinates
        for p in &mut m.positions {
            p[0] += mid[0] as f32;
            p[1] += mid[1] as f32;
        }
        add_mesh(name, colour, m, &mut sections);
    }
    let mut raw = b"PIAPSHR2".to_vec();
    raw.extend((tiles.len() as u32).to_le_bytes());
    for ((tx, ty), secs) in &tiles {
        raw.extend(tx.to_le_bytes());
        raw.extend(ty.to_le_bytes());
        raw.extend((secs.len() as u32).to_le_bytes());
        for (si, (v, n, idx, _)) in secs {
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
    for line in &dmg.barricades {
        for s in line.windows(2) {
            let len = (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1]).max(0.01);
            let (nx, ny) = (
                -(s[1][1] - s[0][1]) / len * 0.5,
                (s[1][0] - s[0][0]) / len * 0.5,
            );
            block(
                &[
                    [s[0][0] + nx, s[0][1] + ny],
                    [s[1][0] + nx, s[1][1] + ny],
                    [s[1][0] - nx, s[1][1] - ny],
                    [s[0][0] - nx, s[0][1] - ny],
                ],
                &mut grid,
            );
        }
    }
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
        let st = states[bi];
        rep.states[st as usize] += 1;
        let h =
            (b["top_z"].as_f64().unwrap_or(6.0) - b["ground_z"].as_f64().unwrap_or(0.0)).max(2.5);
        let name = b["name"].as_str().unwrap_or("").to_string();
        placed.push((c, ring.clone(), h, st, name));
        // worship, minarets, castles, towers and silos keep their own shapes; ruined shells are
        // mesh only
        if b["no_kit"].as_bool() == Some(true)
            || b["worship"].as_bool() == Some(true)
            || b["minaret"].as_bool() == Some(true)
            || st == 2
        {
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
            if let Some(p) = paint[bi] {
                return (palette[p][k] * 255.0).round().clamp(0.0, 255.0) as u8;
            }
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
    // water: from the level's water surfaces, but for the roads and decks that cross it (the
    // game walks on one level, so a bridge is open wherever its road is)
    let cells_of = |m: &crate::mesh::Mesh, mark: &mut dyn FnMut(usize)| {
        for t in m.indices.as_chunks::<3>().0 {
            let tri = t.map(|i| {
                let p = m.positions[i as usize];
                local([p[0] as f64, p[1] as f64])
            });
            let span = |k: usize| {
                tri.iter()
                    .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p[k]), a.1.max(p[k])))
            };
            let ((x0, x1), (y0, y1)) = (span(0), span(1));
            let ci = |x: f64| ((x + w2 - 0.5).floor() as i64).clamp(0, gw as i64 - 1) as usize;
            let cj = |y: f64| ((y + h2 - 0.5).floor() as i64).clamp(0, gh as i64 - 1) as usize;
            for j in cj(y0)..=cj(y1) {
                for i in ci(x0)..=ci(x1) {
                    let p = [-w2 + i as f64 + 0.5, -h2 + j as f64 + 0.5];
                    if inside(p, &tri) {
                        mark(j * gw + i);
                    }
                }
            }
        }
    };
    let mut crossed = vec![false; gw * gh];
    for part in &scene.parts {
        let n = part.name.as_str();
        if ["roads", "bridge_roads", "bridge_walkways", "pier_decks"]
            .iter()
            .any(|p| n.starts_with(p))
        {
            cells_of(&part.mesh, &mut |k| crossed[k] = true);
        }
    }
    for part in &scene.parts {
        if matches!(part.material.name.as_str(), "water" | "pool_water") {
            cells_of(&part.mesh, &mut |k| grid[k] |= !crossed[k]);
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
    fn farmed_land_goes_to_flat_sections_the_game_knows() {
        // the game textures "yesil" and "bahce" as grass (PIAPSehirSahnesi.cpp, Cimen)
        for (m, want) in [
            ("orchard", "yesil"),
            ("orchard_rows", "yesil"),
            ("vineyard", "yesil"),
            ("vine_rows", "yesil"),
            ("farmland", "bahce"),
            ("furrows_aged", "bahce"),
        ] {
            assert_eq!(section_for(m, [0.5, 0.5, 0.5]), want, "{m}");
        }
    }

    #[test]
    fn signs_awnings_and_wares_keep_their_colours() {
        let names: std::collections::BTreeSet<String> = crate::shops::PAINTS
            .iter()
            .map(|(n, c)| (format!("shop_paint_{n}"), *c))
            .chain(
                (crate::market::WARES.iter())
                    .chain(&crate::market::CLOTH)
                    .map(|(n, c)| (n.to_string(), *c)),
            )
            .map(|(n, c)| section_for(&n, c))
            .collect();
        assert_eq!(names.len(), 20);
        assert!(names.iter().all(|n| family(n) == Some("pano_")));
    }

    #[test]
    fn every_road_surface_is_a_flat_section() {
        // flat sections are kept through ruin areas; a road must never lose pieces there
        for m in [
            "asphalt",
            "paving",
            "cobblestone",
            "dirt",
            "gravel",
            "concrete",
            "wood_deck",
            "metal_deck",
        ] {
            // fresh, and aged by the ruin pass
            for name in [m.to_string(), format!("{m}_aged")] {
                let s = section_for(&name, [0.5, 0.5, 0.5]);
                assert!(
                    ["yol", "beton", "zemin", "cakil"].contains(&s.as_str()),
                    "{name} -> {s}"
                );
            }
        }
    }

    #[test]
    fn damage_follows_the_settings() {
        let set = serde_json::json!({
            "taban_hasar": 0.05,
            "odaklar": [{"p": [0.0, 0.0], "r": 100.0, "s": 0.8}],
            "korunan": ["Saat Kulesi"],
            "barikatlar": [{"p": [[0.0, 0.0], [0.001, 0.0]]}],
        });
        // settings points are (lon, lat); here a plain 1:1 map so metres equal degrees
        let ll = |v: &Value| -> Option<P> {
            let a = v.as_array()?;
            Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
        };
        let d = Damage::from_settings(&set, &ll, true);
        assert!((d.chance([0.0, 0.0]) - 0.8).abs() < 1e-9);
        assert!((d.chance([50.0, 0.0]) - 0.4).abs() < 1e-9);
        assert!((d.chance([500.0, 0.0]) - 0.05).abs() < 1e-9);
        // at the middle: roll 0.3 < 0.8 × 0.55 → ruined; 0.6 → damaged; 0.9 → intact
        assert_eq!(d.state([0.0, 0.0], 0.3, false, false), 2);
        assert_eq!(d.state([0.0, 0.0], 0.6, false, false), 1);
        assert_eq!(d.state([0.0, 0.0], 0.9, false, false), 0);
        // places of worship were rebuilt; protected buildings at most damaged
        assert_eq!(d.state([0.0, 0.0], 0.3, true, false), 0);
        assert_eq!(d.state([0.0, 0.0], 0.3, false, true), 1);
        assert_eq!(d.barricades.len(), 1);
        // chaos: worship can fall too; damage off: all intact
        let mut chaos = set.clone();
        chaos["kaos"] = Value::Bool(true);
        assert_eq!(
            Damage::from_settings(&chaos, &ll, true).state([0.0, 0.0], 0.3, true, false),
            2
        );
        assert_eq!(
            Damage::from_settings(&set, &ll, false).state([0.0, 0.0], 0.3, false, false),
            0
        );
    }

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

    /// The set cells of an exported walking grid.
    fn blocked_cells(doc: &Value) -> usize {
        let txt = doc["Izgara"]["Veri"].as_str().unwrap().as_bytes();
        let val = |c: u8| -> u32 {
            match c {
                b'A'..=b'Z' => (c - b'A') as u32,
                b'a'..=b'z' => (c - b'a' + 26) as u32,
                b'0'..=b'9' => (c - b'0' + 52) as u32,
                b'+' => 62,
                _ => 63,
            }
        };
        let mut raw = Vec::new();
        for q in txt.chunks(4) {
            let pad = q.iter().filter(|&&c| c == b'=').count();
            let n = q
                .iter()
                .map(|&c| if c == b'=' { 0 } else { val(c) })
                .fold(0u32, |a, v| (a << 6) | v);
            raw.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8, n as u8][..3 - pad]);
        }
        let bits = miniz_oxide::inflate::decompress_to_vec_zlib(&raw).unwrap();
        bits.iter().map(|b| b.count_ones() as usize).sum()
    }

    #[test]
    fn a_pool_blocks_the_walking_grid() {
        let xml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/ornek_meydan.osm"
        ))
        .unwrap();
        // a 10 x 8 m outdoor pool in the square
        let pool = r#"<node id="990001" lat="39.92005" lon="32.85005"/><node id="990002" lat="39.92005" lon="32.85017"/>
<node id="990003" lat="39.92012" lon="32.85017"/><node id="990004" lat="39.92012" lon="32.85005"/>
<way id="990000"><nd ref="990001"/><nd ref="990002"/><nd ref="990003"/><nd ref="990004"/><nd ref="990001"/><tag k="leisure" v="swimming_pool"/></way>
</osm>"#;
        let bbox = [39.9196, 32.8495, 39.9207, 32.8507];
        let run = |xml: &str| {
            let osm = crate::osm::parse(xml).unwrap();
            let opts = crate::BuildOptions {
                pcg: true,
                facades: false,
                origin: Some(([(bbox[0] + bbox[2]) / 2.0, (bbox[1] + bbox[3]) / 2.0], None)),
                ..Default::default()
            };
            let (scene, _) = crate::build::build(&osm, &opts);
            assert!(
                !xml.contains("990000")
                    || scene.parts.iter().any(|p| p.material.name == "pool_water")
            );
            let f = export(&scene, "deneme", bbox, &json!({}), false).unwrap();
            blocked_cells(&serde_json::from_str(&f.json).unwrap())
        };
        let (without, with) = (run(&xml), run(&xml.replace("</osm>", pool)));
        // the pool's water (about 9 x 7 m inside its rim) is not walked on
        assert!(with >= without + 40, "{without} -> {with}");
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
        let f = export(&scene, "deneme", bbox, &settings, true).unwrap();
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

    /// A way: its nodes and tags.
    type Line<'a> = (&'a [i64], &'a [(&'a str, &'a str)]);

    /// Nodes (id, metres east and north of 43 N, 41 E) and ways as a map file.
    fn town(nodes: &[(i64, f64, f64)], ways: &[Line]) -> crate::osm::OsmData {
        let mut xml = String::from("<osm>");
        for (id, x, y) in nodes {
            let (lat, lon) = (
                43.0 + y / 111_195.0,
                41.0 + x / (111_195.0 * 43f64.to_radians().cos()),
            );
            xml += &format!(r#"<node id="{id}" lat="{lat:.7}" lon="{lon:.7}"/>"#);
        }
        for (i, (refs, tags)) in ways.iter().enumerate() {
            xml += &format!(r#"<way id="{}">"#, 100 + i);
            for r in *refs {
                xml += &format!(r#"<nd ref="{r}"/>"#);
            }
            for (k, v) in *tags {
                xml += &format!(r#"<tag k="{k}" v="{v}"/>"#);
            }
            xml += "</way>";
        }
        crate::osm::parse(&(xml + "</osm>")).unwrap()
    }

    /// The box 100 m each way round 43 N, 41 E.
    const BOX: [f64; 4] = [42.9991007, 40.9987703, 43.0008993, 41.0012297];

    fn scene_of(osm: &crate::osm::OsmData, low: bool) -> Scene {
        let opts = crate::BuildOptions {
            pcg: true,
            facades: false,
            low_bridges: low,
            cover: Some(BOX),
            origin: Some(([43.0, 41.0], None)),
            ..Default::default()
        };
        crate::build::build(osm, &opts).0
    }

    #[test]
    fn a_bridge_is_open_over_the_water_and_can_lie_at_street_level() {
        // a river 40 m wide running north, a street over it
        let nodes = [
            (1, -20.0, -95.0),
            (2, 20.0, -95.0),
            (3, 20.0, 95.0),
            (4, -20.0, 95.0),
            (5, -90.0, 0.0),
            (6, -30.0, 0.0),
            (7, 30.0, 0.0),
            (8, 90.0, 0.0),
        ];
        let street = ("highway", "residential");
        let river: Line = (&[1, 2, 3, 4, 1], &[("natural", "water")]);
        let ashore: Line = (&[5, 6], &[street]);
        let over: Line = (&[6, 7], &[street, ("bridge", "yes")]);
        let beyond: Line = (&[7, 8], &[street]);
        let bare = town(&nodes, &[river, ashore, beyond]);
        let with = town(&nodes, &[river, ashore, over, beyond]);
        let blocked = |osm: &crate::osm::OsmData, low: bool| {
            let f = export(&scene_of(osm, low), "k", BOX, &json!({}), false).unwrap();
            let doc: Value = serde_json::from_str(&f.json).unwrap();
            let names: Vec<String> = doc["Renkler"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["Ad"].as_str().unwrap().to_string())
                .collect();
            assert!(!names.iter().any(|n| n.starts_with("asphalt")), "{names:?}");
            blocked_cells(&doc)
        };
        let river_cells = blocked(&bare, false);
        assert!(river_cells > 6000, "{river_cells}");
        for low in [false, true] {
            let open = river_cells - blocked(&with, low);
            // 40 m of a street some 6 m wide
            assert!((160..400).contains(&open), "{open}");
        }
        let top = |low: bool| {
            let s = scene_of(&with, low);
            let deck = s.parts.iter().find(|p| p.name == "bridge_roads").unwrap();
            deck.mesh.bounds().unwrap().1[2]
        };
        assert!(top(false) > 6.0);
        assert!(top(true) < 0.2, "{}", top(true));
    }

    #[test]
    fn castles_and_silos_are_no_building_records() {
        let sq = |i: i64, x: f64| {
            [
                (i, x, 0.0),
                (i + 1, x + 14.0, 0.0),
                (i + 2, x + 14.0, 14.0),
                (i + 3, x, 14.0),
            ]
        };
        let nodes: Vec<(i64, f64, f64)> = (0..5)
            .flat_map(|k| sq(1 + 4 * k, -80.0 + 30.0 * k as f64))
            .collect();
        let ring = |k: i64| [1 + 4 * k, 2 + 4 * k, 3 + 4 * k, 4 + 4 * k, 1 + 4 * k];
        let rings: Vec<[i64; 5]> = (0..5).map(ring).collect();
        let osm = town(
            &nodes,
            &[
                (&rings[0], &[("building", "house")]),
                (&rings[1], &[("building", "yes"), ("historic", "castle")]),
                (&rings[2], &[("building", "silo")]),
                (&rings[3], &[("building", "yes"), ("man_made", "tower")]),
                (
                    &rings[4],
                    &[
                        ("building", "yes"),
                        ("historic", "castle"),
                        ("castle_type", "palace"),
                    ],
                ),
            ],
        );
        let f = export(&scene_of(&osm, false), "k", BOX, &json!({}), false).unwrap();
        // the house and the palace
        assert_eq!(f.report.records, 2);
        // the others still stand in the way
        let cells = blocked_cells(&serde_json::from_str(&f.json).unwrap());
        assert!(cells > 5 * 170, "{cells}");
    }

    #[test]
    fn the_sea_reaches_the_edge_of_the_box() {
        // the coast runs west to east, the land on its left (north); nothing south of it
        let osm = town(
            &[
                (1, -300.0, 20.0),
                (2, 300.0, 20.0),
                (3, -50.0, 60.0),
                (4, 50.0, 60.0),
            ],
            &[
                (&[1, 2], &[("natural", "coastline")]),
                (&[3, 4], &[("highway", "residential")]),
            ],
        );
        let f = export(&scene_of(&osm, false), "k", BOX, &json!({}), false).unwrap();
        let cells = blocked_cells(&serde_json::from_str(&f.json).unwrap());
        // 200 m by 120 m
        assert!((23_000..25_000).contains(&cells), "{cells}");
    }

    #[test]
    fn sections_of_one_kind_and_colour_are_one() {
        let osm = town(
            &[(1, -50.0, 0.0), (2, 50.0, 0.0)],
            &[(&[1, 2], &[("highway", "residential")])],
        );
        let mut scene = scene_of(&osm, false);
        let road = scene
            .parts
            .iter()
            .find(|p| p.name == "roads")
            .unwrap()
            .clone();
        for (name, colour) in [
            ("roofs_a", [0.3, 0.3, 0.3]),
            ("roofs_b", [0.3, 0.3, 0.3]),
            ("roofs_c", [0.6, 0.6, 0.6]),
        ] {
            let mut part = road.clone();
            part.name = name.into();
            part.material.name = name.into();
            part.material.color = colour;
            scene.parts.push(part);
        }
        let roofs = |settings: &Value| {
            let f = export(&scene, "k", BOX, settings, false).unwrap();
            let doc: Value = serde_json::from_str(&f.json).unwrap();
            let names = doc["Renkler"].as_array().unwrap().clone();
            names
                .iter()
                .filter(|r| r["Ad"].as_str().unwrap().starts_with("cati"))
                .count()
        };
        assert_eq!(roofs(&json!({})), 2);
        // the settings' one roof colour makes them all the same
        assert_eq!(roofs(&json!({"renkler": {"cati": [[0.2, 0.2, 0.2]]}})), 1);
    }
}
