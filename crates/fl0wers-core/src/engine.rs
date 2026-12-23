// SPDX-License-Identifier: MIT OR Apache-2.0
//! Game-engine packages: the level as a GLB plus a manifest of gameplay points already in the
//! engine's own axes and units, plus an editor script that imports both.
//!
//! Scene space is metres, x east, y north, z up; the GLB stores it as glTF (x, z, -y). Each
//! engine's glTF importer then applies its own axis change, and the manifest follows that:
//!
//! * Unreal: the glTF importer turns glTF (x, y, z) into (x, z, y) and metres into centimetres,
//!   so scene (e, n, u) lands at (100 e, -100 n, 100 u): X east, Y south, Z up.
//!   Yaw 0 looks along +X (east) and grows clockwise seen from above.
//! * Godot: glTF axes kept, metres: (e, u, -n). Forward is -Z (north); rotation about +Y.
//! * Unity (glTFast, UnityGLTF): glTF x is negated, metres: (-e, u, -n). Forward is +Z (south).
//!
//! The ground's bounds go into the manifest too, so each script checks after import that the
//! model landed where the markers expect it, and says so if an importer does something else.

use crate::build::Scene;
use crate::gameplay::Marker;
use serde_json::{json, Value};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Unreal,
    Godot,
    Unity,
}

pub const UNREAL_SCRIPT: &str = include_str!("../engines/unreal/fl0wers_unreal_import.py");
pub const UNREAL_MENU: &str = include_str!("../engines/unreal/editor/init_unreal.py");
pub const UNREAL_PANEL: &str = include_str!("../engines/unreal/editor/fl0wers_panel.py");
pub const GODOT_SCRIPT: &str = include_str!("../engines/godot/fl0wers_import.gd");
pub const UNITY_SCRIPT: &str = include_str!("../engines/unity/Fl0wersImporter.cs");
pub const UNITY_MARKER: &str = include_str!("../engines/unity/Fl0wersMarker.cs");

impl Engine {
    pub fn parse(s: &str) -> Option<Engine> {
        match s.to_ascii_lowercase().as_str() {
            "unreal" | "ue" | "ue5" | "unreal5" => Some(Engine::Unreal),
            "godot" => Some(Engine::Godot),
            "unity" => Some(Engine::Unity),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Engine::Unreal => "unreal",
            Engine::Godot => "godot",
            Engine::Unity => "unity",
        }
    }

    /// Scene point (metres, x east, y north, z up) in this engine's axes and units.
    pub fn point(self, p: [f64; 3]) -> [f64; 3] {
        let r = |v: f64| (v * 100.0).round() / 100.0;
        match self {
            Engine::Unreal => [r(p[0] * 100.0), r(-p[1] * 100.0), r(p[2] * 100.0)],
            Engine::Godot => [r(p[0]), r(p[2]), r(-p[1])],
            Engine::Unity => [r(-p[0]), r(p[2]), r(-p[1])],
        }
    }

    /// A model's turn about the vertical, `ccw` radians counter-clockwise seen from above in
    /// Fl0wers, as this engine's rotation of the imported mesh in degrees (Unreal yaw, Godot
    /// rotation about +Y, Unity rotation about +Y): the mesh keeps its own axes as imported.
    pub fn turn(self, ccw: f64) -> f64 {
        let d = ccw.to_degrees();
        let t = match self {
            Engine::Unreal | Engine::Unity => -d,
            Engine::Godot => d,
        };
        (((t + 540.0) % 360.0 - 180.0) * 100.0).round() / 100.0
    }

    /// Compass heading (degrees clockwise from north) as this engine's yaw in degrees.
    pub fn yaw(self, heading: f64) -> f64 {
        let y = match self {
            Engine::Unreal => heading - 90.0,
            Engine::Godot => -heading,
            Engine::Unity => heading + 180.0,
        };
        ((y + 540.0) % 360.0 - 180.0).round()
    }

    fn about(self) -> &'static str {
        match self {
            Engine::Unreal => "Unreal Engine units: centimetres, X east, Y south, Z up (left-handed), as the glTF importer places level.glb. Yaw in degrees: 0 faces east (+X), 90 faces south (+Y).",
            Engine::Godot => "Godot units: metres, X east, Y up, Z south, as Godot imports level.glb. rot_y in degrees about +Y: 0 faces north (-Z), -90 faces east (+X).",
            Engine::Unity => "Unity units: metres, X west, Y up, Z south, as glTFast and UnityGLTF import level.glb (glTF x negated). Yaw in degrees about +Y: 0 faces south (+Z), 180 faces north.",
        }
    }

    /// Files that go next to the level: (path inside the package, contents).
    fn scripts(self) -> Vec<(&'static str, &'static str)> {
        match self {
            Engine::Unreal => vec![
                ("fl0wers_unreal_import.py", UNREAL_SCRIPT),
                // Optional: copy these two (and fl0wers.exe) into <Project>/Content/Python
                // for a Fl0wers menu that fetches any place from inside the editor.
                ("editor_panel/init_unreal.py", UNREAL_MENU),
                ("editor_panel/fl0wers_panel.py", UNREAL_PANEL),
            ],
            Engine::Godot => vec![("fl0wers_import.gd", GODOT_SCRIPT)],
            Engine::Unity => vec![
                ("Editor/Fl0wersImporter.cs", UNITY_SCRIPT),
                ("Fl0wersMarker.cs", UNITY_MARKER),
            ],
        }
    }
}

/// Parts given no collision by the engine scripts (see the manifest's `no_collision`).
pub fn no_collision(part: &str) -> bool {
    const LYING_ON: [&str; 14] = [
        "lane_markings",
        "zebra_crossings",
        "parking_lines",
        "pitch_lines",
        "airfield_paint",
        "furrows",
        "orchard_rows",
        "vine_rows",
        "ground_grass",
        "ground_dry_grass",
        "ground_gardens",
        "ground_water_",
        "reeds",
        "flower",
    ];
    LYING_ON.iter().any(|p| part.starts_with(p))
        || part == "overhead_wires"
        || part == "power_wires"
        || part.starts_with("trees_")
}

/// The scene's parts that get no collision, by part name (without the `__<cell>` a level split
/// into cells adds), each once.
fn no_collision_parts(scene: &Scene) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for p in &scene.parts {
        let base = p.name.split("__").next().unwrap_or(&p.name);
        if no_collision(base) && !v.iter().any(|x| x == base) {
            v.push(base.to_string());
        }
    }
    v
}

fn bounds(e: Engine, lo: [f64; 3], hi: [f64; 3]) -> Value {
    let (a, b) = (e.point(lo), e.point(hi));
    let mn = [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])];
    let mx = [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])];
    json!({"min": mn, "max": mx})
}

/// The manifest for one engine. `centre` is the level's centre (lat, lon).
pub fn manifest(
    e: Engine,
    scene: &Scene,
    centre: [f64; 2],
    ground_base: Option<f64>,
    glb_name: &str,
) -> Value {
    let marks = |v: &[Marker]| -> Vec<Value> {
        v.iter()
            .map(|m| json!({"pos": e.point([m.x, m.y, m.z]), "yaw": e.yaw(m.heading), "kind": m.kind, "way": m.way}))
            .collect()
    };
    let (slo, shi) = scene
        .bounds()
        .map(|(a, b)| (a.map(|v| v as f64), b.map(|v| v as f64)))
        .unwrap_or(([0.0; 3], [0.0; 3]));
    let mut v = json!({
        "fl0wers": env!("CARGO_PKG_VERSION"),
        "engine": e.name(),
        "about": e.about(),
        "glb": glb_name,
        "centre_latlon": centre,
        "origin_height_m": ground_base,
        "attribution": scene.attribution,
        "scene_bounds": bounds(e, slo, shi),
        "nodes": scene.parts.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
        // Parts nobody stands on or walks into: paint and patches lying on a walkable surface
        // (as walkable faces they would overlap it), wires overhead, tree crowns (the trunks
        // keep theirs). The import scripts give these no collision.
        // Named by the part, without the `__<cell>` a level split into cells adds.
        "no_collision": no_collision_parts(scene),
        // Props: one mesh each (the glTF mesh named `mesh`, vertices relative to its base),
        // placed at every instance: `position`, then the mesh turned by `turn` degrees about
        // the vertical. `yaw` is the way the model's front faces, as for markers.
        "props": scene.props.iter().map(|s| json!({
            "mesh": s.name,
            "prop": s.rule,
            "instances": s.instances.iter().map(|i| json!({
                "osm": i.osm,
                "position": e.point(i.pos),
                "yaw": e.yaw(180.0 - i.yaw.to_degrees()),
                "turn": e.turn(i.yaw),
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    });
    if let Some(g) = scene.gameplay.as_ref() {
        // Navigation covers the walkable grid, from just under the lowest ground to the
        // highest floor anyone can reach (roofs are left out by capping at the scene top).
        let nlo = [g.origin[0], g.origin[1], g.ground_min[2] - 2.0];
        let nhi = [
            g.origin[0] + g.cell * g.nx as f64,
            g.origin[1] + g.cell * g.ny as f64,
            shi[2].min(g.ground_max[2] + 40.0),
        ];
        let rooms: Vec<Value> = g
            .rooms
            .iter()
            .map(|r| {
                let n = r.poly.len().max(1) as f64;
                let cx = r.poly.iter().map(|p| p[0]).sum::<f64>() / n;
                let cy = r.poly.iter().map(|p| p[1]).sum::<f64>() / n;
                json!({
                    "way": r.way,
                    "kind": r.kind,
                    "centre": e.point([cx, cy, r.floor_z]),
                    "poly": r.poly.iter().map(|p| e.point([p[0], p[1], r.floor_z])).collect::<Vec<_>>(),
                })
            })
            .collect();
        v["ground_bounds"] = bounds(e, g.ground_min, g.ground_max);
        v["nav_bounds"] = bounds(e, nlo, nhi);
        v["spawns"] = json!(marks(&g.spawns));
        v["cover"] = json!(marks(&g.cover));
        v["loot"] = json!(marks(&g.loot));
        v["rooms"] = json!(rooms);
        v["interiors"] = json!(g
            .interiors
            .iter()
            .map(|w| {
                let nodes: Vec<String> = ["walls", "furniture", "floors", "ceilings"]
                    .iter()
                    .map(|k| format!("interior_{w}_{k}"))
                    .collect();
                json!({"way": w, "nodes": nodes})
            })
            .collect::<Vec<_>>());
    }
    v
}

/// Write the package into `dir`: `level.glb`, `fl0wers_<engine>.json` and the import script.
/// Returns the paths written.
pub fn write_package(
    e: Engine,
    scene: &Scene,
    centre: [f64; 2],
    ground_base: Option<f64>,
    dir: &Path,
) -> std::io::Result<Vec<std::path::PathBuf>> {
    std::fs::create_dir_all(dir)?;
    let glb = dir.join("level.glb");
    // Unreal's glTF import bakes each node into its own mesh asset: give it each prop model
    // once, and the import script instances it from the manifest.
    let props = match e {
        Engine::Unreal => crate::glb::PropNodes::Models,
        _ => crate::glb::PropNodes::Instances,
    };
    crate::glb::write_file(&glb, scene, props, false)?;
    let man = dir.join(format!("fl0wers_{}.json", e.name()));
    let text = serde_json::to_string_pretty(&manifest(e, scene, centre, ground_base, "level.glb"))
        .unwrap_or_default();
    std::fs::write(&man, text)?;
    let mut out = vec![glb, man];
    if let Some(pcg) = scene.pcg.as_ref() {
        let p = dir.join("fl0wers_pcg.json");
        std::fs::write(&p, serde_json::to_string(pcg).unwrap_or_default())?;
        out.push(p);
    }
    for (rel, body) in e.scripts() {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&p, body)?;
        out.push(p);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paint_wires_and_crowns_get_no_collision() {
        for n in [
            "lane_markings",
            "zebra_crossings",
            "ground_grass",
            "overhead_wires",
            "trees_olive",
        ] {
            assert!(no_collision(n), "{n}");
        }
        for n in [
            "ground",
            "roads",
            "walls",
            "tree_trunks",
            "facade_glass",
            "stairs",
            "ground_green",
            "ground_flowers",
            "shrubs",
        ] {
            assert!(!no_collision(n), "{n}");
        }
    }

    #[test]
    fn axes_and_yaw() {
        // A point 10 m east, 5 m north, 2 m up.
        assert_eq!(
            Engine::Unreal.point([10.0, 5.0, 2.0]),
            [1000.0, -500.0, 200.0]
        );
        assert_eq!(Engine::Godot.point([10.0, 5.0, 2.0]), [10.0, 2.0, -5.0]);
        assert_eq!(Engine::Unity.point([10.0, 5.0, 2.0]), [-10.0, 2.0, -5.0]);
        // Facing east.
        assert_eq!(Engine::Unreal.yaw(90.0), 0.0);
        assert_eq!(Engine::Godot.yaw(90.0), -90.0);
        assert_eq!(Engine::Unity.yaw(90.0), -90.0);
        // Facing north.
        assert_eq!(Engine::Unreal.yaw(0.0), -90.0);
        assert_eq!(Engine::Unity.yaw(0.0), -180.0);
        assert_eq!(Engine::parse("UE5"), Some(Engine::Unreal));
    }

    /// The Unreal mapping must agree with the GLB writer plus the importer's (x, z, y) swap.
    #[test]
    fn unreal_matches_gltf_import() {
        let p = [12.5, -7.0, 3.0];
        let gltf = [p[0], p[2], -p[1]];
        let ue = [gltf[0] * 100.0, gltf[2] * 100.0, gltf[1] * 100.0];
        assert_eq!(Engine::Unreal.point(p), ue);
        // Unity: glTF x negated; Godot: glTF as is.
        assert_eq!(Engine::Unity.point(p), [-gltf[0], gltf[1], gltf[2]]);
        assert_eq!(Engine::Godot.point(p), gltf);
    }
}
