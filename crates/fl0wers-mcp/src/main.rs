// SPDX-License-Identifier: MIT OR Apache-2.0
//! `fl0wers-mcp`: an MCP (Model Context Protocol) server over stdio.
//!
//! Lets an AI agent build a game level from a real place in one tool call:
//! `build_level` downloads the OpenStreetMap data around a point (or reads a local
//! `.osm` file), builds the scene, writes `.glb` + preview PNG, and returns the report
//! and the preview image. Levels stay in memory, so `render_level` can look at them
//! again from another side or closer up without rebuilding.

#![recursion_limit = "256"]

mod chmfetch;
mod dem;
mod gemfetch;
mod msfetch;
mod osmfetch;
mod wdfetch;
mod wsffetch;

use fl0wers_core::{
    build, build_from_osm, facade, glb, render, style, terrain, BuildOptions, Scene, Stats,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const PROTOCOLS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

struct Level {
    scene: Scene,
    stats: Stats,
    glb: PathBuf,
}

struct Server {
    levels: BTreeMap<String, Level>,
    /// The only folder tool calls may write into (./fl0wers-out, or FL0WERS_OUT when the
    /// server is started with it set). Tool arguments name folders inside it, never outside.
    out_base: PathBuf,
    /// Built-in styles plus those defined in this session with define_style.
    styles: Arc<style::StyleSet>,
}

fn main() {
    if std::env::args().any(|a| a == "-V" || a == "--version") {
        println!("fl0wers-mcp {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if std::env::args().any(|a| a == "-h" || a == "--help") {
        println!(
            "fl0wers-mcp {} - MCP server (stdio) for Fl0wers\n\nAdd it to an MCP client, e.g. Claude Desktop's config:\n  \"fl0wers\": {{ \"command\": \"/path/to/fl0wers-mcp\" }}\n\nTools: build_level, render_level, list_levels.\nLevels are written to ./fl0wers-out (or the folder in FL0WERS_OUT); a tool call may name a\nsubfolder of it, never a folder outside.",
            env!("CARGO_PKG_VERSION")
        );
        return;
    }
    let mut srv = Server {
        levels: BTreeMap::new(),
        out_base: std::env::var_os("FL0WERS_OUT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("fl0wers-out")),
        styles: Default::default(),
    };
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => srv.handle(&msg),
            Err(e) => Some(error(Value::Null, -32700, &format!("parse error: {e}"))),
        };
        if let Some(r) = reply {
            let _ = writeln!(out, "{r}");
            let _ = out.flush();
        }
    }
}

/// A folder inside `base` named by a tool argument (`what` names the argument in errors): a
/// relative path taken inside `base` (a leading copy of `base` itself is allowed, so
/// `fl0wers-out/a` and `a` are the same); empty means `base`. Absolute paths, `..` and links
/// leading out of `base` are refused. The folder is created.
fn dir_inside(base: &std::path::Path, p: &str, what: &str) -> Result<PathBuf, String> {
    use std::path::Component;
    let given = std::path::Path::new(p);
    if !given
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return Err(format!(
            "{what} must be a relative path inside {} (no '..', no absolute path), got '{p}'",
            base.display()
        ));
    }
    let inner = given.strip_prefix(base).unwrap_or(given);
    std::fs::create_dir_all(base).map_err(|e| format!("cannot create {}: {e}", base.display()))?;
    // one folder at a time, refusing links, so nothing is ever created through a link that
    // leads out of the folder
    let mut dir = base.to_path_buf();
    for c in inner.components() {
        let std::path::Component::Normal(part) = c else {
            continue;
        };
        dir.push(part);
        match std::fs::symlink_metadata(&dir) {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(format!(
                    "{what} '{p}' goes through a link; give a plain folder"
                ))
            }
            Ok(m) if !m.is_dir() => {
                return Err(format!("{what} '{p}': {} is a file", dir.display()))
            }
            Ok(_) => {}
            Err(_) => std::fs::create_dir(&dir)
                .map_err(|e| format!("cannot create {}: {e}", dir.display()))?,
        }
    }
    // and the whole of it still lies inside (the base itself may be reached through a link)
    let (real_base, real_dir) = (
        base.canonicalize().map_err(|e| e.to_string())?,
        dir.canonicalize().map_err(|e| e.to_string())?,
    );
    if !real_dir.starts_with(&real_base) {
        return Err(format!("{what} leads out of {}", base.display()));
    }
    Ok(dir)
}

/// Where define_style may write a style: only a .json file, only inside `base` (see
/// dir_inside), and never through a link.
fn style_save_path(base: &std::path::Path, p: &str) -> Result<PathBuf, String> {
    let given = std::path::Path::new(p);
    let json = given
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if !json {
        return Err(format!("save_path must be a .json file, got '{p}'"));
    }
    let (parent, file) = match (given.parent(), given.file_name()) {
        (Some(d), Some(f)) => (d, f),
        _ => return Err(format!("save_path '{p}' names no file")),
    };
    let dir = dir_inside(base, &parent.to_string_lossy(), "save_path")?;
    let path = dir.join(file);
    if std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(format!("save_path '{p}' is a link; give a plain file"));
    }
    Ok(path)
}

fn error(id: Value, code: i64, msg: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": msg}})
}

fn ok(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

impl Server {
    fn handle(&mut self, msg: &Value) -> Option<Value> {
        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
        // notifications (no id) get no reply
        let id = id?;
        Some(match method {
            "initialize" => {
                let asked = msg["params"]["protocolVersion"]
                    .as_str()
                    .unwrap_or(PROTOCOLS[0]);
                let v = if PROTOCOLS.contains(&asked) {
                    asked
                } else {
                    PROTOCOLS[0]
                };
                ok(
                    id,
                    json!({
                        "protocolVersion": v,
                        "capabilities": {"tools": {}},
                        "serverInfo": {"name": "fl0wers", "version": env!("CARGO_PKG_VERSION")},
                        "instructions": "Fl0wers builds game-level geometry (.glb) from real places: buildings at their real footprints and heights with roofs and facades, roads, trees, optional real terrain. Call build_level with a latitude/longitude (or a local .osm file), then render_level to look closer. Map data is OpenStreetMap (ODbL): keep the attribution the tools return."
                    }),
                )
            }
            "ping" => ok(id, json!({})),
            "tools/list" => ok(id, json!({"tools": tools()})),
            "tools/call" => {
                let name = msg["params"]["name"].as_str().unwrap_or("");
                let args = msg["params"].get("arguments").cloned().unwrap_or(json!({}));
                let res = match name {
                    "build_level" => with_recipe(&args).and_then(|a| self.build_level(&a)),
                    "render_level" => self.render_level(&args),
                    "list_levels" => Ok(self.list_levels()),
                    "list_styles" => Ok(self.list_styles()),
                    "define_style" => self.define_style(&args),
                    "preview_style" => self.preview_style(&args),
                    _ => return Some(error(id, -32602, &format!("unknown tool '{name}'"))),
                };
                match res {
                    Ok(content) => ok(id, json!({"content": content, "isError": false})),
                    Err(e) => ok(
                        id,
                        json!({"content": [{"type": "text", "text": e}], "isError": true}),
                    ),
                }
            }
            _ => error(id, -32601, &format!("method not found: {method}")),
        })
    }

    fn build_level(&mut self, a: &Value) -> Result<Value, String> {
        let name = a["name"].as_str().unwrap_or("level").to_string();
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err("name may only use letters, digits, '-' and '_'".into());
        }
        let out_dir = dir_inside(
            &self.out_base,
            a["out_dir"].as_str().unwrap_or(""),
            "out_dir",
        )?;

        let mut clip_req: Option<([f64; 2], f64)> = None;
        let mut street_req: Vec<([f64; 2], fl0wers_core::osm::Tags)> = Vec::new();
        // 1. map data: a local file, or download around a point
        let (xml, source) = if let Some(p) = a["osm_path"].as_str() {
            (
                std::fs::read_to_string(p).map_err(|e| format!("cannot read {p}: {e}"))?,
                format!("file {p}"),
            )
        } else {
            let (lat, lon) = match a["place"].as_str() {
                Some(q) if a["lat"].is_null() => {
                    let (la, lo, _) = osmfetch::geocode(q)?;
                    (la, lo)
                }
                _ => (
                    a["lat"]
                        .as_f64()
                        .ok_or("give lat and lon, a place name, or osm_path")?,
                    a["lon"]
                        .as_f64()
                        .ok_or("give lat and lon, a place name, or osm_path")?,
                ),
            };
            if !(-85.0..=85.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
                return Err("lat must be within -85..85 and lon within -180..180".into());
            }
            let r = a["radius_m"].as_f64().unwrap_or(250.0);
            if !(30.0..=1000.0).contains(&r) {
                return Err("radius_m must be between 30 and 1000".into());
            }
            let cache = out_dir.join(format!("{name}.osm"));
            clip_req = Some(([lat, lon], r));
            if let Some(tok) = osmfetch::mapillary_token() {
                if let Ok(v) = osmfetch::street_objects(lat, lon, r, &tok) {
                    street_req = v
                        .iter()
                        .filter_map(|(ll, val)| {
                            fl0wers_core::features::tags_for_detection(val).map(|t| (*ll, t))
                        })
                        .collect();
                }
            }
            osmfetch::FRESH.store(
                a["fresh"].as_bool().unwrap_or(false),
                std::sync::atomic::Ordering::Relaxed,
            );
            let (xml, from) = osmfetch::fetch(lat, lon, r)?;
            std::fs::write(&cache, &xml)
                .map_err(|e| format!("cannot write {}: {e}", cache.display()))?;
            (
                xml,
                format!(
                    "downloaded from {from} ({:.0} m around {lat:.5}, {lon:.5}), saved as {}",
                    r,
                    cache.display()
                ),
            )
        };

        // 2. options
        let mut o = BuildOptions {
            styles: self.styles.clone(),
            ..Default::default()
        };
        o.clip = clip_req;
        if let Some(v) = a["season"].as_str() {
            o.season = fl0wers_core::trees::Season::parse(v)
                .ok_or(format!("season: summer, autumn or winter, not '{v}'"))?;
        }
        if let Some(kind) = a["ruin"].as_str() {
            let preset = fl0wers_core::ruin::Ruin::parse(kind).ok_or(format!(
                "ruin: aged, abandoned or apocalyptic, not '{kind}'"
            ))?;
            o.ruin = Some(fl0wers_core::ruin::Ruin {
                preset,
                level: a["ruin_level"].as_f64().unwrap_or(1.0).clamp(0.0, 1.0),
                seed: a["ruin_seed"].as_u64().unwrap_or(1),
            });
        }
        o.street_objects = street_req;
        if let Some(v) = a["default_levels"].as_u64() {
            o.guess_house_storeys = false;
            o.default_levels = v.clamp(1, 60) as u32;
        }
        if let Some(v) = a["level_height"].as_f64() {
            o.level_height = v.clamp(2.2, 6.0);
        }
        if let Some(v) = a["facades"].as_bool() {
            o.facades = v;
        }
        if let Some(v) = a["guess_roofs"].as_bool() {
            o.guess_roofs = v;
        }
        match a["facade_detail"].as_str() {
            None | Some("full") => {}
            Some("low") => o.facade_detail = facade::Detail::Low,
            Some(v) => return Err(format!("facade_detail must be full or low, got '{v}'")),
        }
        for p in a["style_pack_paths"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str())
        {
            let text = std::fs::read_to_string(p).map_err(|e| format!("cannot read {p}: {e}"))?;
            Arc::make_mut(&mut o.styles)
                .add_json(&text)
                .map_err(|e| format!("{p}: {e}"))?;
        }
        if a["interiors"].as_bool() == Some(true) {
            o.interiors = true;
        }
        if let Some(n) = a.get("interiors_near").filter(|v| v.is_object()) {
            let (lat, lon) = (
                n["lat"].as_f64().ok_or("interiors_near needs lat")?,
                n["lon"].as_f64().ok_or("interiors_near needs lon")?,
            );
            o.interiors = true;
            o.interiors_near = Some((
                [lat, lon],
                n["radius_m"].as_f64().unwrap_or(100.0).clamp(5.0, 5000.0),
            ));
        }
        if let Some(p) = a["shop_file_path"].as_str() {
            let text = std::fs::read_to_string(p).map_err(|e| format!("cannot read {p}: {e}"))?;
            let v: Value = serde_json::from_str(&text).map_err(|e| format!("{p}: {e}"))?;
            for (w, k) in v.as_object().ok_or(format!("{p}: want an object"))? {
                let w: i64 = w
                    .parse()
                    .map_err(|_| format!("{p}: '{w}' is not a way id"))?;
                o.shop_for.insert(w, k.as_str().unwrap_or("").to_string());
            }
        }
        let engines: Vec<fl0wers_core::engine::Engine> = match &a["engine"] {
            Value::Null => Vec::new(),
            Value::String(s) => vec![s.clone()],
            Value::Array(v) => v
                .iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect(),
            _ => {
                return Err(
                    "engine: give \"unreal\", \"godot\", \"unity\" or a list of them".into(),
                )
            }
        }
        .iter()
        .map(|s| {
            fl0wers_core::engine::Engine::parse(s).ok_or(format!(
                "engine: unknown engine '{s}' (unreal, godot, unity)"
            ))
        })
        .collect::<Result<_, _>>()?;
        // engine packages carry the level as procedural data too (fl0wers_pcg.json)
        o.pcg = !engines.is_empty() || a["pcg"].as_bool() == Some(true);
        if a["gameplay"].as_bool() == Some(true) {
            o.gameplay = true;
            o.gameplay_markers = a["gameplay_markers"]
                .as_bool()
                .unwrap_or(engines.is_empty());
        } else if !engines.is_empty() {
            // The engine places its own markers; the level itself stays clean.
            o.gameplay = true;
            o.gameplay_markers = a["gameplay_markers"].as_bool().unwrap_or(false);
        }
        if let Some(id) = a["style"].as_str() {
            o.style_all = Some(id.to_string());
        }
        if let Some(p) = a["style_file_path"].as_str() {
            let text = std::fs::read_to_string(p).map_err(|e| format!("cannot read {p}: {e}"))?;
            let v: Value = serde_json::from_str(&text).map_err(|e| format!("{p}: {e}"))?;
            for (w, id) in v
                .as_object()
                .ok_or(format!("{p}: want {{\"<way id>\": \"<style id>\"}}"))?
            {
                let w: i64 = w
                    .parse()
                    .map_err(|_| format!("{p}: '{w}' is not a way id"))?;
                o.style_for.insert(w, id.as_str().unwrap_or("").to_string());
            }
        }
        if let Some(m) = a["style_for"].as_object() {
            for (w, id) in m {
                let w: i64 = w
                    .parse()
                    .map_err(|_| format!("style_for: '{w}' is not an OSM way id"))?;
                let id = id.as_str().ok_or("style_for values must be style ids")?;
                o.style_for.insert(w, id.to_string());
            }
        }
        for id in o.style_all.iter().chain(o.style_for.values()) {
            if !o.styles.styles.contains_key(id) {
                return Err(format!(
                    "unknown style '{id}' (see list_styles, or add it with define_style)"
                ));
            }
        }
        if let Some(p) = a["heights_path"].as_str() {
            let text = std::fs::read_to_string(p).map_err(|e| format!("cannot read {p}: {e}"))?;
            let h = fl0wers_core::evidence::parse_heights(&text)?;
            if h.noncommercial() && a["allow_noncommercial"].as_bool() != Some(true) {
                return Err(format!(
                    "the heights file is licensed {} (no commercial use); set allow_noncommercial to use it anyway (the level is then marked non-commercial)",
                    h.licence
                ));
            }
            o.heights = Some(Arc::new(h));
        }
        o.built_by = a["built_by"].as_u64().map(|y| y.clamp(1985, 2015) as u16);
        if a["settled"].as_bool() == Some(true) || o.built_by.is_some() {
            let bbox = match o.clip {
                Some((c, r)) => {
                    let (dla, dlo) = (
                        r * 1.1 / 111_195.0,
                        r * 1.1 / (111_195.0 * c[0].to_radians().cos()),
                    );
                    [c[0] - dla, c[1] - dlo, c[0] + dla, c[1] + dlo]
                }
                None => dem::osm_bbox(&xml).ok_or("settled: the map has no nodes")?,
            };
            if let Ok(g) = wsffetch::settled_for(bbox, &out_dir.join("wsf")) {
                o.settled = Some(Arc::new(g));
            }
        }
        if a["props"].as_bool() != Some(false) {
            let mut lib = fl0wers_core::props::Library::builtin();
            if let Some(d) = a["props_dir"].as_str() {
                lib = lib.after(
                    fl0wers_core::props::Library::load_dir(std::path::Path::new(d))
                        .map_err(|e| e.to_string())?,
                );
            }
            let mut props = fl0wers_core::props::Props::new(
                lib,
                a["sculta_tr"]
                    .as_str()
                    .or(a["forma_tr"].as_str())
                    .map(std::path::Path::new),
            );
            if let Some(f) = a["statues"].as_str() {
                let text = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
                props.statues = fl0wers_core::statue::Settings::parse(&text)?;
            }
            if a["statues_wikidata"].as_bool() == Some(true) {
                let osm = fl0wers_core::osm::parse(&xml).map_err(|e| e.to_string())?;
                let mut ids: Vec<String> = osm
                    .nodes
                    .values()
                    .map(|n| &n.tags)
                    .chain(osm.ways.iter().map(|w| &w.tags))
                    .filter(|t| {
                        t.contains_key("historic")
                            || t.contains_key("memorial")
                            || t.get("tourism").is_some_and(|v| v == "artwork")
                    })
                    .filter_map(|t| t.get("wikidata").cloned())
                    .collect();
                ids.sort();
                ids.dedup();
                if let Ok(f) = wdfetch::facts_for(&ids, &out_dir.join("wikidata")) {
                    props.statues.wikidata = f;
                }
            }
            o.props = Some(Arc::new(props));
        }
        // on unless turned off (as in the CLI)
        if a["height_grid"].as_bool() != Some(false) {
            let bbox = match o.clip {
                Some((c, r)) => {
                    let (dla, dlo) = (
                        r * 1.05 / 111_195.0,
                        r * 1.05 / (111_195.0 * c[0].to_radians().cos()),
                    );
                    Some([c[0] - dla, c[1] - dlo, c[0] + dla, c[1] + dlo])
                }
                None => dem::osm_bbox(&xml),
            };
            // (a map with no nodes has nothing to read heights for)
            if let Some(Ok(g)) = bbox.map(|b| gemfetch::grid_for(b, &out_dir.join("gem"))) {
                o.height_grid = Some(Arc::new(g));
            }
        }
        if a["footprints"].as_bool() == Some(true) {
            let bbox = match o.clip {
                Some((c, r)) => {
                    let (dla, dlo) = (
                        r * 1.05 / 111_195.0,
                        r * 1.05 / (111_195.0 * c[0].to_radians().cos()),
                    );
                    [c[0] - dla, c[1] - dlo, c[0] + dla, c[1] + dlo]
                }
                None => dem::osm_bbox(&xml).ok_or("footprints: the map has no nodes")?,
            };
            if let Ok(list) = msfetch::footprints_for(bbox, &out_dir.join("msb")) {
                o.footprints = Some(Arc::new(fl0wers_core::build::ExtraFootprints {
                    list,
                    label: "microsoft".into(),
                    credit: msfetch::CREDIT.into(),
                }));
            }
        }
        if a["canopy"].as_bool() == Some(true) {
            let bbox = match o.clip {
                Some((c, r)) => {
                    let (dla, dlo) = (
                        r * 1.1 / 111_195.0,
                        r * 1.1 / (111_195.0 * c[0].to_radians().cos()),
                    );
                    [c[0] - dla, c[1] - dlo, c[0] + dla, c[1] + dlo]
                }
                None => dem::osm_bbox(&xml).ok_or("canopy: the map has no nodes")?,
            };
            if let Ok(c) = chmfetch::canopy_for(bbox, 20.0, &out_dir.join("chm")) {
                o.canopy = Some(Arc::new(c));
            }
        }
        if a["terrain"].as_str() == Some("auto") || a["terrain"].as_bool() == Some(true) {
            let bbox = match o.clip {
                Some((c, r)) => osmfetch::bbox(c[0], c[1], r * 1.1),
                None => dem::osm_bbox(&xml).ok_or("terrain: the map has no nodes")?,
            };
            let t = dem::terrain_for(bbox, 150.0, &out_dir.join("dem"))?;
            o.terrain = Some(Arc::new(t));
        } else if let Some(p) = a["terrain_path"].as_str() {
            let text = std::fs::read_to_string(p).map_err(|e| format!("cannot read {p}: {e}"))?;
            let mut t = terrain::Terrain::parse_asc(&text)?;
            t.source = std::fs::read_to_string(Path::new(p).with_extension("source.txt"))
                .unwrap_or_default();
            o.terrain = Some(Arc::new(t));
        }
        if let Some(p) = a["evidence_path"].as_str() {
            let text = std::fs::read_to_string(p).map_err(|e| format!("cannot read {p}: {e}"))?;
            o.evidence = Some(Arc::new(fl0wers_core::evidence::parse(&text)?));
        }

        // 3. build and write
        let t0 = std::time::Instant::now();
        let (mut scene, stats) = build_from_osm(&xml, &o).map_err(|e| e.to_string())?;
        if let Value::Object(m) = &mut scene.extras {
            let mut keep = a.clone();
            if let Value::Object(k) = &mut keep {
                for drop in ["name", "out_dir", "recipe", "preview", "view", "size"] {
                    k.remove(drop);
                }
                // its setting always goes in (see with_recipe)
                k.entry("height_grid").or_insert(Value::Bool(true));
            }
            m.insert(
                "recipe".into(),
                serde_json::json!({"fl0wers": env!("CARGO_PKG_VERSION"), "build_level": keep}),
            );
        }
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        if stats.buildings + stats.roads + stats.trees == 0 {
            return Err(format!("no buildings, roads or trees found ({source}); try a larger radius or another place"));
        }
        if let (true, Some(doc)) = (a["pcg"].as_bool() == Some(true), scene.pcg.as_ref()) {
            std::fs::write(
                out_dir.join(format!("{name}.pcg.json")),
                serde_json::to_string(doc).unwrap_or_default(),
            )
            .map_err(|e| format!("cannot write the pcg data: {e}"))?;
        }
        let glb_path = out_dir.join(format!("{name}.glb"));
        glb::write_file(&glb_path, &scene, glb::PropNodes::Instances, false)
            .map_err(|e| format!("cannot write {}: {e}", glb_path.display()))?;

        let mut gp_text = String::new();
        if o.interiors {
            gp_text.push_str(&format!(
                "\nInteriors: {} enterable buildings, {} floors fitted out (stairs where there are several), {} rooms. Shops fitted out: {} (trade from the map {}, from photos {}, chosen by Fl0wers {}){}.",
                stats.interiors, stats.interior_floors, stats.rooms,
                stats.shops.iter().sum::<usize>(), stats.shops[0], stats.shops[1], stats.shops[2],
                if stats.shop_kinds.is_empty() { String::new() } else {
                    format!(": {}", stats.shop_kinds.iter().map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", "))
                }
            ));
        }
        if let Some(g) = scene.gameplay.as_ref() {
            let p = out_dir.join(format!("{name}.gameplay.json"));
            let v = g.to_json(stats.centre, stats.terrain_base.is_some());
            std::fs::write(&p, serde_json::to_string(&v).unwrap_or_default())
                .map_err(|e| format!("cannot write {}: {e}", p.display()))?;
            gp_text = format!(
                "\nGameplay: {} spawn points, {} cover points, {} loot points ({}), {:.0}% of the open ground connected; grid {}x{} cells of {} m. Written to {}{}.",
                g.spawns.len(),
                g.cover.len(),
                g.loot.len(),
                {
                    let mut k: BTreeMap<&str, usize> = BTreeMap::new();
                    for l in &g.loot {
                        *k.entry(l.kind.as_str()).or_default() += 1;
                    }
                    k.iter().map(|(a, b)| format!("{a} {b}")).collect::<Vec<_>>().join(", ")
                },
                g.connected * 100.0,
                g.nx,
                g.ny,
                g.cell,
                p.display(),
                if o.gameplay_markers { " (shown as posts: green spawns, yellow cover, blue loot)" } else { "" }
            );
        }
        let scene = match a["chunk_m"].as_f64() {
            Some(c) if (25.0..=2000.0).contains(&c) => scene.chunked(c),
            Some(_) => return Err("chunk_m must be between 25 and 2000".into()),
            None => scene,
        };
        for e in &engines {
            let dir = out_dir.join(format!("{name}_{}", e.name()));
            let files = fl0wers_core::engine::write_package(
                *e,
                &scene,
                stats.centre,
                stats.terrain_base,
                &dir,
            )
            .map_err(|err| format!("cannot write the {} package: {err}", e.name()))?;
            gp_text.push_str(&format!(
                "\n{} package in {}: {}. {}",
                e.name(),
                dir.display(),
                files
                    .iter()
                    .filter_map(|f| f.strip_prefix(&dir).ok().map(|r| r.display().to_string()))
                    .collect::<Vec<_>>()
                    .join(", "),
                match e {
                    fl0wers_core::engine::Engine::Unreal => "In the Unreal Editor: Tools > Execute Python Script and pick fl0wers_unreal_import.py (imports the level, PlayerStarts, tagged cover/loot/room TargetPoints, a NavMesh volume).",
                    fl0wers_core::engine::Engine::Godot => "Copy the folder into the Godot project, open fl0wers_import.gd and use File > Run.",
                    fl0wers_core::engine::Engine::Unity => "Copy the folder into Assets/ (needs glTFast or UnityGLTF), then Tools > Fl0wers > Import Level.",
                }
            ));
        }
        let view = parse_view(a["view"].as_str().unwrap_or("iso"))?;
        let size = size_of(a)?;
        let png = render::to_png(
            &render::render_focus(&scene, view, size, None),
            size,
            &scene.attribution,
        );
        let png_path = out_dir.join(format!("{name}.png"));
        std::fs::write(&png_path, &png)
            .map_err(|e| format!("cannot write {}: {e}", png_path.display()))?;

        let text = format!(
            "Built level '{name}' in {ms:.1} ms from {source}.\n{}{gp_text}\nFiles: {} (glTF binary, Y-up metres), {}\nAttribution (required, keep with the level): {}",
            report(&stats),
            glb_path.display(),
            png_path.display(),
            scene.attribution
        );
        self.levels.insert(
            name,
            Level {
                scene,
                stats,
                glb: glb_path,
            },
        );
        Ok(json!([
            {"type": "text", "text": text},
            {"type": "image", "data": base64(&png), "mimeType": "image/png"}
        ]))
    }

    fn render_level(&mut self, a: &Value) -> Result<Value, String> {
        let name = a["name"].as_str().unwrap_or("level");
        let lv = self.levels.get(name).ok_or_else(|| {
            format!(
                "no level named '{name}' (built so far: {})",
                self.levels.keys().cloned().collect::<Vec<_>>().join(", ")
            )
        })?;
        let view = parse_view(a["view"].as_str().unwrap_or("iso"))?;
        let size = size_of(a)?;
        let focus = match a.get("focus") {
            Some(f) if f.is_object() => {
                let (lat, lon) = (
                    f["lat"].as_f64().ok_or("focus needs lat")?,
                    f["lon"].as_f64().ok_or("focus needs lon")?,
                );
                let r = f["radius_m"].as_f64().unwrap_or(40.0).clamp(5.0, 2000.0);
                let xy =
                    build::Projection::new(lv.stats.centre[0], lv.stats.centre[1]).xy(lat, lon);
                Some(([xy[0] as f32, xy[1] as f32], r as f32))
            }
            None => None,
            Some(f) if f.is_null() => None,
            Some(_) => return Err("focus is an object: {\"lat\", \"lon\", \"radius_m\"}".into()),
        };
        let png = render::to_png(
            &render::render_focus(&lv.scene, view, size, focus),
            size,
            &lv.scene.attribution,
        );
        Ok(json!([
            {"type": "text", "text": format!("Level '{name}' ({})", lv.glb.display())},
            {"type": "image", "data": base64(&png), "mimeType": "image/png"}
        ]))
    }

    fn list_styles(&self) -> Value {
        let mut text = String::from("Building styles (id: name - what it draws):\n");
        for s in self.styles.styles.values() {
            text.push_str(&format!("\n{}: {}", s.id, s.name));
            if !s.aliases.is_empty() {
                text.push_str(&format!(" [aliases: {}]", s.aliases.join(", ")));
            }
            if !s.regions.is_empty() {
                text.push_str(&format!(" [regions: {}]", s.regions.join(" ")));
            }
            text.push_str(&format!("\n  {}", s.about));
        }
        text.push_str("\n\nTo add a style, call define_style with a JSON object in this format:\n");
        text.push_str(style::FORMAT_HELP);
        text.push_str("\n\nExample (the built-in Ottoman house):\n");
        text.push_str(
            style::BUILTIN
                .iter()
                .find(|t| t.contains("\"ottoman_house\""))
                .copied()
                .unwrap_or(""),
        );
        json!([{"type": "text", "text": text}])
    }

    fn define_style(&mut self, a: &Value) -> Result<Value, String> {
        let v = a
            .get("style")
            .ok_or("give the style as a JSON object (see list_styles)")?;
        let text = serde_json::to_string(v).map_err(|e| e.to_string())?;
        let mut set = (*self.styles).clone();
        let ids = set.add_json(&text)?;
        let saved = match a["save_path"].as_str() {
            Some(p) => {
                let path = style_save_path(&self.out_base, p)?;
                let pretty = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
                std::fs::write(&path, pretty)
                    .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
                Some(path.display().to_string())
            }
            None => None,
        };
        self.styles = Arc::new(set);
        let summary: Vec<String> = ids
            .iter()
            .map(|id| {
                let s = self.styles.get(id);
                format!(
                    "{id}: storey {} m, {} storeys by default, bays {:.1}-{:.1} m, {:?} windows, ground {:?}, balconies {:.0}%, roof {}{}",
                    s.storey.map(|x| format!("{x:.1}")).unwrap_or("default".into()),
                    s.default_storeys.map(|x| format!("{x:.0}")).unwrap_or("default".into()),
                    s.bay_min, s.bay_max, s.shape, s.ground, s.balcony_chance * 100.0,
                    s.roof.clone().unwrap_or("guessed".into()),
                    if s.jetty.is_some() { ", projecting upper storeys" } else { "" }
                )
            })
            .collect();
        Ok(json!([{"type": "text", "text": format!(
            "Defined {} (for this session{}). Look at it with preview_style, then use it in build_level with style (every building) or style_for (chosen buildings).\n{}",
            ids.join(", "),
            saved.map(|p| format!("; saved to {p}, reusable with style_pack_paths")).unwrap_or_default(),
            summary.join("\n")
        )}]))
    }

    fn preview_style(&mut self, a: &Value) -> Result<Value, String> {
        let id = a["style"]
            .as_str()
            .ok_or("give style: a style id (see list_styles)")?;
        if !self.styles.styles.contains_key(id) {
            return Err(format!("unknown style '{id}' (see list_styles)"));
        }
        let o = BuildOptions {
            styles: self.styles.clone(),
            style_all: Some(id.to_string()),
            ..Default::default()
        };
        let (scene, st) =
            build_from_osm(&sample_street(a["storeys"].as_u64()), &o).map_err(|e| e.to_string())?;
        let view = parse_view(a["view"].as_str().unwrap_or("iso:200"))?;
        let size = size_of(a)?;
        let png = render::to_png(
            &render::render_focus(&scene, view, size, Some(([0.0, 14.0], 46.0))),
            size,
            &scene.attribution,
        );
        Ok(json!([
            {"type": "text", "text": format!(
                "Style '{id}' on a sample street of four buildings (a small house, a row house, a long block, an L-shaped corner block){}: {} windows, {} doors, {} balconies, {} shop windows.",
                a["storeys"].as_u64().map(|n| format!(", {n} storeys")).unwrap_or_default(),
                st.windows, st.doors, st.balconies, st.shop_windows
            )},
            {"type": "image", "data": base64(&png), "mimeType": "image/png"}
        ]))
    }

    fn list_levels(&self) -> Value {
        let text = if self.levels.is_empty() {
            "No levels built yet. Call build_level first.".to_string()
        } else {
            self.levels
                .iter()
                .map(|(k, l)| {
                    format!(
                        "{k}: {} ({} buildings, centre {:.5}, {:.5})",
                        l.glb.display(),
                        l.stats.buildings,
                        l.stats.centre[0],
                        l.stats.centre[1]
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        json!([{"type": "text", "text": text}])
    }
}

/// A small made-up street to show a style on: four buildings of different sizes along a road.
fn sample_street(storeys: Option<u64>) -> String {
    let (lat0, lon0) = (45.0_f64, 10.0_f64);
    let k = 111_195.0_f64;
    let kx = k * lat0.to_radians().cos();
    let mut nodes = String::new();
    let mut ways = String::new();
    let mut nid = 1;
    let lv = storeys
        .map(|n| format!("<tag k=\"building:levels\" v=\"{}\"/>", n.clamp(1, 40)))
        .unwrap_or_default();
    let shapes: [&[(f64, f64)]; 4] = [
        &[(0.0, 0.0), (9.0, 0.0), (9.0, 10.0), (0.0, 10.0)],
        &[(13.0, 0.0), (21.0, 0.0), (21.0, 12.0), (13.0, 12.0)],
        &[(25.0, 0.0), (55.0, 0.0), (55.0, 13.0), (25.0, 13.0)],
        &[
            (59.0, 0.0),
            (81.0, 0.0),
            (81.0, 24.0),
            (69.0, 24.0),
            (69.0, 12.0),
            (59.0, 12.0),
        ],
    ];
    for (w, sh) in shapes.iter().enumerate() {
        let first = nid;
        let mut refs = String::new();
        for (x, y) in sh.iter() {
            let (la, lo) = (lat0 + (y + 6.0) / k, lon0 + (x - 40.0) / kx);
            nodes.push_str(&format!(
                "<node id=\"{nid}\" lat=\"{la:.8}\" lon=\"{lo:.8}\"/>"
            ));
            refs.push_str(&format!("<nd ref=\"{nid}\"/>"));
            nid += 1;
        }
        refs.push_str(&format!("<nd ref=\"{first}\"/>"));
        ways.push_str(&format!(
            "<way id=\"{}\">{refs}<tag k=\"building\" v=\"yes\"/>{lv}</way>",
            w + 1
        ));
    }
    let (a, b) = (nid, nid + 1);
    nodes.push_str(&format!(
        "<node id=\"{a}\" lat=\"{lat0:.8}\" lon=\"{:.8}\"/><node id=\"{b}\" lat=\"{lat0:.8}\" lon=\"{:.8}\"/>",
        lon0 - 50.0 / kx,
        lon0 + 50.0 / kx
    ));
    ways.push_str(&format!(
        "<way id=\"9\"><nd ref=\"{a}\"/><nd ref=\"{b}\"/><tag k=\"highway\" v=\"residential\"/></way>"
    ));
    format!("<?xml version=\"1.0\"?><osm version=\"0.6\">{nodes}{ways}</osm>")
}

fn parse_view(v: &str) -> Result<render::View, String> {
    v.parse::<render::View>()
        .map_err(|_| format!("view must be iso, top or iso:<bearing>, got '{v}'"))
}

fn size_of(a: &Value) -> Result<u32, String> {
    let s = a["size"].as_u64().unwrap_or(768);
    if !(128..=2048).contains(&s) {
        return Err("size must be between 128 and 2048".into());
    }
    Ok(s as u32)
}

fn report(st: &Stats) -> String {
    let mut s = format!(
        "{} buildings ({} parts, {} courtyards), {} roads ({:.2} km), {} trees; {} triangles; level size {:.0} x {:.0} x {:.0} m.\nHeights: {} from height tag, {} from building:levels, {} from another dataset, {} measured from above (height grid), {} guessed by footprint (town blocks), {} default.\nRoofs: {}.",
        st.buildings, st.building_parts, st.courtyards, st.roads, st.road_km, st.trees, st.tris,
        st.size_m[0], st.size_m[1], st.size_m[2], st.heights_from_tag, st.heights_from_levels, st.heights_from_dataset, st.heights_from_grid, st.heights_town_guessed, st.heights_default,
        st.roofs.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ")
    );
    if let Some(r) = &st.ruin {
        s.push_str(&format!(
            "\nRuin: {} buildings collapsed, ivy on {} walls, {} windows broken, {} road cracks, {} potholes, {} abandoned cars, {} minibuses, {} burnt wrecks, {} barricades, {} plants.",
            r.collapsed, r.ivy_walls, r.broken_windows, r.cracks, r.potholes, r.cars, r.minibuses, r.burnt, r.barricades, r.plants
        ));
    }
    if let Some(r) = st
        .props
        .as_ref()
        .filter(|r| !r.placed.is_empty() || !r.skipped.is_empty())
    {
        s.push_str(&format!(
            "\nProps (Sculta-TR models): {} ({} made with Sculta-TR, {} from the cache, {} ready-made{}){}.",
            r.placed.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", "),
            r.made,
            r.cached,
            r.ready,
            if r.ready_instead > 0 { format!("; {} at the ready-made size because Sculta-TR is not installed", r.ready_instead) } else { String::new() },
            r.skipped.iter().map(|(k, v)| format!("; skipped {v}: {k}")).collect::<String>()
        ));
    }
    if !st.features.is_empty() {
        s.push_str(&format!(
            "\nAlso on the map: {}.",
            st.features
                .iter()
                .map(|(k, v)| format!("{k} {v}"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if !st.styles.is_empty() {
        s.push_str(&format!(
            "\nStyles: {}; {} drawn plain because the map says too little.",
            st.styles
                .iter()
                .map(|(k, v)| format!("{k} {v}"))
                .collect::<Vec<_>>()
                .join(", "),
            st.styles_unsure
        ));
    }
    if st.windows + st.shop_windows > 0 {
        s.push_str(&format!(
            "\nFacades: {} windows, {} doors, {} shop windows, {} balconies.",
            st.windows, st.doors, st.shop_windows, st.balconies
        ));
    }
    if st.walls_from_photo > 0 {
        s.push_str(&format!(
            "\nFrom street photos: {} walls ({} at true positions), {} windows, {} balconies.",
            st.walls_from_photo, st.walls_anchored, st.windows_from_photo, st.balconies_from_photo
        ));
    }
    if let Some(b) = st.terrain_base {
        s.push_str(&format!(
            "\nTerrain: {b:.0} m above sea level at the centre, {:.1} m relief.",
            st.terrain_relief
        ));
        if let Some(c) = st.ground_cleaned.filter(|c| c.masked > 0.0) {
            s.push_str(&format!(
                " Roofs/tree tops removed from the height data: ground lowered {:.1} m on average ({:.1} m max).",
                c.mean_drop, c.max_drop
            ));
        }
    }
    s
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// `recipe`: a Fl0wers .glb (or a JSON file) whose stored recipe fills in every option
/// not given in this call, so the same level can be built again.
fn with_recipe(a: &Value) -> Result<Value, String> {
    let Some(path) = a["recipe"].as_str() else {
        return Ok(a.clone());
    };
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let doc: Value = if bytes.starts_with(b"glTF") && bytes.len() > 20 {
        let n = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
        serde_json::from_slice(&bytes[20..(20 + n).min(bytes.len())])
            .map_err(|e| format!("{path}: bad glTF header: {e}"))?
    } else {
        serde_json::from_slice(&bytes).map_err(|e| format!("{path}: not JSON: {e}"))?
    };
    let rec = doc["extras"]["recipe"]["build_level"]
        .as_object()
        .or_else(|| doc["recipe"]["build_level"].as_object())
        .ok_or(format!(
            "{path}: no build_level recipe inside (levels made with the command line keep theirs as command-line options: fl0wers build --recipe)"
        ))?;
    let mut out = Value::Object(rec.clone());
    // made when the height grid was off unless asked for: rebuild it that way
    if !rec.contains_key("height_grid") {
        out["height_grid"] = Value::Bool(false);
    }
    if let Value::Object(given) = a {
        for (k, v) in given {
            if k != "recipe" {
                out[k.as_str()] = v.clone();
            }
        }
    }
    Ok(out)
}

fn tools() -> Value {
    let view = json!({"type": "string", "description": "Preview camera: 'iso' (default), 'top', or 'iso:<bearing>' to look from a compass bearing in degrees (e.g. 'iso:200')."});
    let size = json!({"type": "integer", "minimum": 128, "maximum": 2048, "description": "Preview image size in pixels (default 768)."});
    json!([
        {
            "name": "build_level",
            "title": "Build a level from a real place",
            "description": "Build game-level geometry from a real place: downloads OpenStreetMap data within radius_m of lat/lon (or reads osm_path), builds buildings at their real footprints and heights (roofs, windows, doors, shop fronts, balconies; mosques get arched windows), roads and trees, optional real terrain and street-photo facades. Writes <name>.glb and <name>.png to out_dir and returns a report and the preview image. Typical radius: 150-400 m.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": {"type": "string", "description": "Level name; letters, digits, '-' and '_' (default 'level'). Reusing a name replaces that level."},
                    "place": {"type": "string", "description": "A place name or address to centre on, looked up with OpenStreetMap's search (e.g. \"Kızılay, Ankara\"). Use lat/lon instead when you know them."},
                    "lat": {"type": "number", "description": "Latitude of the centre (WGS84)."},
                    "lon": {"type": "number", "description": "Longitude of the centre (WGS84)."},
                    "radius_m": {"type": "number", "minimum": 30, "maximum": 1000, "description": "Radius in metres (default 250)."},
                    "osm_path": {"type": "string", "description": "Use this local .osm XML file instead of downloading."},
                    "settled": {"type": "boolean", "description": "Use when each spot was first built up (DLR World Settlement Footprint Evolution, 1985-2015) as a style hint for buildings without type or height in the map. Default false."},
                    "built_by": {"type": "integer", "description": "Leave out buildings first built up after this year (1985-2015, same data as settled), e.g. 2004 to show a place as it was then. Turns settled on."},
                    "pcg": {"type": "boolean", "description": "Also write <name>.pcg.json: the level as data for procedural tools (footprints, heights, styles, street fronts, road centre lines, trees). On by default with an engine package."},
                    "height_grid": {"type": "boolean", "description": "Building heights where the map has none from Google's GEM-15 (15 m surface minus terrain, CC BY 4.0, commercial use allowed; cached in out_dir/gem). Default true; with no network the map's heights and guesses are used."},
                    "footprints": {"type": "boolean", "description": "Add the buildings the map lacks from Microsoft's satellite building footprints (ODbL; cached in out_dir/msb). The map's own buildings win where both exist. Default false."},
                    "props": {"type": "boolean", "description": "Place props (fountains, statues, monuments, clock towers, sebils, kiosks) modelled with Sculta-TR where the map has them. Without Sculta-TR the ready-made models are used. Default true."},
                    "props_dir": {"type": "string", "description": "Your own prop library folder (props.toml + .sculta scripts), used before the built-in one."},
                    "statues": {"type": "string", "description": "Statue settings file (JSON, 'heykel ayarı'): pose (ayakta, selam, oturan, atli, grup, bust, yok), height, pedestal, steps and material per statue by OSM id, Wikidata id or name. Wins over the map."},
                    "statues_wikidata": {"type": "boolean", "description": "Also read each statue's kind (equestrian, bust, seated...), height and material from Wikidata (CC0; cached in out_dir/wikidata). Default false."},
                    "sculta_tr": {"type": "string", "description": "Path to Sculta-TR's sculta program (or its folder) to make props in the sizes the map gives. Default: FL0WERS_SCULTA_TR, else sculta on PATH."},
                    "canopy": {"type": "boolean", "description": "Add the trees the map lacks and give every tree its real height, from Meta/WRI's 1 m canopy height map (a few MB per km², cached in out_dir/chm). Default false."},
                    "fresh": {"type": "boolean", "description": "Download the map again even if a copy from the last 7 days is cached (default false)."},
                    "recipe": {"type": "string", "description": "Path of a level (.glb) built before: rebuild it with the same options (its recipe is stored inside). Options given in this call override the recipe, e.g. a new ruin_seed."},
                    "out_dir": {"type": "string", "description": "Subfolder of ./fl0wers-out for the output files (a relative path; default ./fl0wers-out itself). Folders outside it are refused."},
                    "default_levels": {"type": "integer", "minimum": 1, "maximum": 60, "description": "Storeys for buildings without height data (default 3; houses then get 1 or 2 as usual in their country, unless this is given)."},
                    "level_height": {"type": "number", "description": "Metres per storey (default 3.0)."},
                    "facades": {"type": "boolean", "description": "Windows, doors, shop fronts, balconies (default true)."},
                    "facade_detail": {"type": "string", "enum": ["full", "low"], "description": "'low' keeps only panes and balcony slabs (about a third of the triangles)."},
                    "guess_roofs": {"type": "boolean", "description": "Guess roof shapes where the map has none (default true)."},
                    "style_pack_paths": {"type": "array", "items": {"type": "string"}, "description": "Extra building style packs (JSON files like styles/*.json in the repo); they add or replace styles by id."},
                    "allow_noncommercial": {"type": "boolean", "description": "Allow a heights file whose licence forbids commercial use (e.g. GlobalBuildingAtlas, CC BY-NC). The level is then marked non-commercial. Default false."},
                    "heights_path": {"type": "string", "description": "Building heights from another dataset ({\"source\", \"buildings\": {way id: metres}}; see tools/heights/ms_heights.py), used where the map has none."},
                    "terrain": {"type": "string", "enum": ["auto", "flat"], "description": "'auto': real ground from Copernicus GLO-30 (30 m), downloaded and cached in out_dir/dem (a tile is ~25 MB). Default flat."},
                    "terrain_path": {"type": "string", "description": "ESRI ASCII height grid (.asc, lat/lon cells) for real ground; see tools/dem/make_asc.py."},
                    "evidence_path": {"type": "string", "description": "Facade evidence JSON from street photos (tools/mapillary-pilot)."},
                    "gameplay": {"type": "boolean", "description": "Also compute the gameplay layer and write <name>.gameplay.json: a walkable grid (2 m cells: building, open ground, road, too steep), cover points along walls, loot points at doors (by kind: shop, home, workshop, office, public, landmark), and spawn points spread over the open ground."},
                    "engine": {"description": "Also write a ready-to-import package for a game engine, in <out_dir>/<name>_<engine>/: the level GLB, the gameplay points converted to that engine's axes and units, and an editor script that imports both. \"unreal\" (UE5: centimetres, Z up; Python editor script places PlayerStarts, tagged TargetPoints for cover/loot/rooms and a NavMeshBoundsVolume), \"godot\" (Godot 4 EditorScript: collision, navigation region, Marker3D groups) or \"unity\" (C# editor menu; needs glTFast or UnityGLTF). A list writes several. Turns the gameplay layer on.", "oneOf": [{"type": "string", "enum": ["unreal", "godot", "unity"]}, {"type": "array", "items": {"type": "string", "enum": ["unreal", "godot", "unity"]}}]},
                    "season": {"type": "string", "enum": ["summer", "autumn", "winter"], "description": "Season for the trees: summer leaves (default), autumn colours, or winter with broadleaf trees bare. Trees come in species (plane/oak-like broadleaf, pine, stone pine, poplar, cypress, birch, olive, willow, palm) from the map's species/genus/leaf_type tags, else a mix for the climate."},
                    "ruin": {"type": "string", "enum": ["aged", "abandoned", "apocalyptic"], "description": "Age or ruin the place: 'aged' (dirt, cracks, some ivy and broken glass), 'abandoned' (ivy, many broken windows, rusting cars and dolmuş minibuses, litter, weeds, a few collapsed buildings), 'apocalyptic' (collapsed blocks with rubble, burnt wrecks, barricades, heavy overgrowth). Wrecks, rubble and barricades become cover points when gameplay is on."},
                    "ruin_level": {"type": "number", "minimum": 0, "maximum": 1, "description": "How far gone (default 1)."},
                    "ruin_seed": {"type": "integer", "description": "Another variation of the same ruin (default 1)."},
                    "chunk_m": {"type": "number", "minimum": 25, "maximum": 2000, "description": "Split the level into square cells of this size (each part becomes one node per cell, named <part>__c<i>_<j>) so a game engine can stream and cull it cell by cell (Unreal World Partition). 125 is a good size."},
                    "interiors": {"type": "boolean", "description": "Make ground floors enterable: doors stand open, and four-sided buildings get rooms (partition walls with doorways, floor, ceiling) named by building kind (living room, kitchen, shop floor, workshop, office...). With gameplay on, rooms and in-room loot points go into the gameplay file."},
                    "interiors_near": {"type": "object", "properties": {"lat": {"type": "number"}, "lon": {"type": "number"}, "radius_m": {"type": "number", "description": "Default 100."}}, "required": ["lat", "lon"], "description": "Fit out only the buildings within radius_m of this point (e.g. around the player's start), to keep big levels light; turns interiors on. Each fitted building's insides are separate nodes in the .glb (interior_<way id>_walls/_furniture/_floors/_ceilings), so a game can stream them in and out."},
                    "shop_file_path": {"type": "string", "description": "JSON {\"<way id>\": \"<shop>\"} saying what shops sell where the map does not (bakery, pharmacy, cafe, barber...), e.g. read from street photos. Shops still unknown get a trade chosen by Fl0wers."},
                    "gameplay_markers": {"type": "boolean", "description": "Show the gameplay points as coloured posts in the level (default true when gameplay is on)."},
                    "style": {"type": "string", "description": "Draw every building (except places of worship) in this style id (see list_styles / define_style)."},
                    "style_file_path": {"type": "string", "description": "JSON file {\"<way id>\": \"<style id>\"}, e.g. styles read from street photos (tools/style-eval/photo_style.py)."},
                    "style_for": {"type": "object", "additionalProperties": {"type": "string"}, "description": "Style per building: {\"<OSM way id>\": \"<style id>\"}. Wins over style."},
                    "view": view.clone(),
                    "size": size.clone()
                }
            }
        },
        {
            "name": "render_level",
            "title": "Look at a built level",
            "description": "Render a level built earlier in this session from another side or closer up, without rebuilding. Use focus to look at one spot (lat/lon of a building and a radius in metres).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": {"type": "string", "description": "Level name given to build_level (default 'level')."},
                    "view": view,
                    "size": size,
                    "focus": {"type": "object", "properties": {"lat": {"type": "number"}, "lon": {"type": "number"}, "radius_m": {"type": "number", "description": "Default 40."}}, "required": ["lat", "lon"]}
                }
            },
            "annotations": {"readOnlyHint": true}
        },
        {
            "name": "list_styles",
            "title": "List building styles",
            "description": "List the building styles Fl0wers can draw (Ottoman house, mosque, apartment block, workshop hall, TOKİ block, European city block, Soviet panel block, church, ...) with what each looks like, plus the JSON format for writing a new one and an example.",
            "inputSchema": {"type": "object", "properties": {}},
            "annotations": {"readOnlyHint": true}
        },
        {
            "name": "define_style",
            "title": "Define a building style",
            "description": "Add or replace a building style for this session from a JSON description (format: see list_styles): window shape and spacing, storey height, ground floor, balconies, projecting upper storeys, roof, wall colours. Check it with preview_style, then use it in build_level via style or style_for. Give save_path to keep it as a file.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "style": {"type": "object", "description": "The style pack: an object with at least \"id\" (see list_styles for every field)."},
                    "save_path": {"type": "string", "description": "Also write it to this .json file inside ./fl0wers-out (a relative path, e.g. styles/mine.json; reusable with style_pack_paths)."}
                },
                "required": ["style"]
            }
        },
        {
            "name": "preview_style",
            "title": "Preview a building style",
            "description": "Draw a style on a small made-up street (four buildings of different sizes) and return the picture, to check a style before using it on a real place.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "style": {"type": "string", "description": "Style id."},
                    "storeys": {"type": "integer", "minimum": 1, "maximum": 40, "description": "Storeys to draw (default: the style's default)."},
                    "view": {"type": "string", "description": "Camera (default 'iso:200')."},
                    "size": {"type": "integer", "minimum": 128, "maximum": 2048}
                },
                "required": ["style"]
            },
            "annotations": {"readOnlyHint": true}
        },
        {
            "name": "list_levels",
            "title": "List built levels",
            "description": "List the levels built in this session with their files.",
            "inputSchema": {"type": "object", "properties": {}},
            "annotations": {"readOnlyHint": true}
        }
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_build_level_recipe_rebuilds_with_the_height_grid_off() {
        let dir = std::env::temp_dir().join(format!("fl0wers-mcp-recipe-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let old = dir.join("old.json");
        std::fs::write(
            &old,
            r#"{"recipe": {"fl0wers": "0.10.0", "build_level": {"place": "x"}}}"#,
        )
        .unwrap();
        let out = with_recipe(&json!({"recipe": old.to_str().unwrap()})).unwrap();
        assert_eq!(out["height_grid"], json!(false));
        let new = dir.join("new.json");
        std::fs::write(
            &new,
            r#"{"recipe": {"fl0wers": "0.10.0", "build_level": {"place": "x", "height_grid": true}}}"#,
        )
        .unwrap();
        let out = with_recipe(&json!({"recipe": new.to_str().unwrap()})).unwrap();
        assert_eq!(out["height_grid"], json!(true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn handshake_and_tool_list() {
        let mut s = Server {
            levels: BTreeMap::new(),
            out_base: PathBuf::from("fl0wers-out"),
            styles: Default::default(),
        };
        let r = s.handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}})).unwrap();
        assert_eq!(r["result"]["protocolVersion"], "2025-03-26");
        assert!(s
            .handle(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
            .is_none());
        let r = s
            .handle(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}))
            .unwrap();
        let names: Vec<_> = r["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            names,
            [
                "build_level",
                "render_level",
                "list_styles",
                "define_style",
                "preview_style",
                "list_levels"
            ]
        );
    }

    #[test]
    fn an_agent_defines_previews_and_applies_a_style() {
        let mut s = Server {
            levels: BTreeMap::new(),
            out_base: PathBuf::from("fl0wers-out"),
            styles: Default::default(),
        };
        let call = |name: &str, args: Value| json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": name, "arguments": args}});
        let r = s.handle(&call("list_styles", json!({}))).unwrap();
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("ottoman_house") && text.contains("default_storeys"));
        let st = json!({"id": "test_house", "storey_height": 3.2, "default_storeys": 2,
            "windows": {"paired": true}, "jetty": {"depth": 0.5}, "roof": {"shape": "hipped", "eaves": 0.8}});
        let r = s
            .handle(&call("define_style", json!({"style": st})))
            .unwrap();
        assert_eq!(r["result"]["isError"], false, "{r}");
        let r = s
            .handle(&call(
                "preview_style",
                json!({"style": "test_house", "size": 128}),
            ))
            .unwrap();
        assert_eq!(r["result"]["isError"], false, "{r}");
        assert_eq!(r["result"]["content"][1]["type"], "image");
        // a bad style is refused and leaves the set as it was
        let r = s
            .handle(&call(
                "define_style",
                json!({"style": {"id": "x", "bays": {"min": 0.1}}}),
            ))
            .unwrap();
        assert_eq!(r["result"]["isError"], true);
        assert!(!s.styles.styles.contains_key("x"));
        let r = s
            .handle(&call("preview_style", json!({"style": "nope"})))
            .unwrap();
        assert_eq!(r["result"]["isError"], true);
        // used in a build, per building
        let dir = std::env::temp_dir().join(format!("fl0wers-mcp-style-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let osm = dir.join("in.osm");
        std::fs::write(&osm, sample_street(None)).unwrap();
        s.out_base = dir.clone();
        let r = s
            .handle(&call(
                "build_level",
                json!({"name": "st", "osm_path": osm, "size": 128, "style_for": {"2": "test_house"}}),
            ))
            .unwrap();
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("test_house 1"), "{text}");
        let r = s
            .handle(&call(
                "build_level",
                json!({"name": "gp", "osm_path": osm, "size": 128, "gameplay": true}),
            ))
            .unwrap();
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("Gameplay:") && text.contains("spawn points"),
            "{text}"
        );
        let g: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("gp.gameplay.json")).unwrap())
                .unwrap();
        assert!(!g["spawns"].as_array().unwrap().is_empty());
        assert!(!g["cover"].as_array().unwrap().is_empty());
        let r = s
            .handle(&call(
                "build_level",
                json!({"name": "eng", "osm_path": osm, "size": 128, "engine": ["unreal", "godot"]}),
            ))
            .unwrap();
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("unreal package") && text.contains("godot package"),
            "{text}"
        );
        let ue = dir.join("eng_unreal");
        assert!(ue.join("level.glb").exists() && ue.join("fl0wers_unreal_import.py").exists());
        let m: Value =
            serde_json::from_str(&std::fs::read_to_string(ue.join("fl0wers_unreal.json")).unwrap())
                .unwrap();
        assert_eq!(m["engine"], "unreal");
        assert!(!m["spawns"].as_array().unwrap().is_empty());
        assert!(m["nav_bounds"]["max"][2].as_f64().unwrap() > 0.0);
        assert!(dir.join("eng_godot").join("fl0wers_import.gd").exists());
        let r = s
            .handle(&call(
                "build_level",
                json!({"name": "st", "osm_path": osm, "style": "nope"}),
            ))
            .unwrap();
        assert_eq!(r["result"]["isError"], true);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn builds_from_a_file_and_renders_again() {
        let dir = std::env::temp_dir().join(format!("fl0wers-mcp-test-{}", std::process::id()));
        let osm = dir.join("in.osm");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            &osm,
            r#"<osm version="0.6">
  <node id="1" lat="38.3500" lon="38.3100"/><node id="2" lat="38.3500" lon="38.3102"/>
  <node id="3" lat="38.3502" lon="38.3102"/><node id="4" lat="38.3502" lon="38.3100"/>
  <way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/>
    <tag k="building" v="apartments"/><tag k="building:levels" v="5"/></way>
</osm>"#,
        )
        .unwrap();
        let mut s = Server {
            levels: BTreeMap::new(),
            out_base: dir.clone(),
            styles: Default::default(),
        };
        let call = |name: &str, args: Value| json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": name, "arguments": args}});
        let r = s
            .handle(&call(
                "build_level",
                json!({"name": "t1", "osm_path": osm, "size": 128}),
            ))
            .unwrap();
        assert_eq!(r["result"]["isError"], false, "{r}");
        let c = r["result"]["content"].as_array().unwrap();
        assert!(c[0]["text"].as_str().unwrap().contains("1 buildings"));
        assert_eq!(c[1]["mimeType"], "image/png");
        assert!(dir.join("t1.glb").exists() && dir.join("t1.png").exists());
        let r = s.handle(&call("render_level", json!({"name": "t1", "view": "top", "size": 128, "focus": {"lat": 38.3501, "lon": 38.3101}}))).unwrap();
        assert_eq!(r["result"]["isError"], false, "{r}");
        let r = s
            .handle(&call(
                "render_level",
                json!({"name": "t1", "focus": "38.3501,38.3101,40"}),
            ))
            .unwrap();
        assert_eq!(r["result"]["isError"], true, "a focus it cannot read");
        let r = s
            .handle(&call("render_level", json!({"name": "nope"})))
            .unwrap();
        assert_eq!(r["result"]["isError"], true);
        let r = s
            .handle(&call(
                "build_level",
                json!({"name": "../x", "osm_path": osm}),
            ))
            .unwrap();
        assert_eq!(r["result"]["isError"], true);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod save_path_tests {
    use super::*;

    #[test]
    fn styles_are_saved_only_as_json_inside_the_out_folder() {
        let tmp = std::env::temp_dir().join(format!("fl0wers-save-{}", std::process::id()));
        let base = tmp.join("fl0wers-out");
        std::fs::create_dir_all(&base).unwrap();
        let ok = style_save_path(&base, "styles/mine.json").unwrap();
        assert!(ok.starts_with(&base) && ok.ends_with("styles/mine.json"));
        assert!(style_save_path(&base, "mine.JSON").is_ok());
        for bad in [
            "mine.txt",
            "mine",
            "../mine.json",
            "/etc/x.json",
            "a/../../x.json",
        ] {
            assert!(style_save_path(&base, bad).is_err(), "{bad}");
        }
        // a link inside the out folder that leads out of it
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&tmp, base.join("out")).unwrap();
            assert!(style_save_path(&base, "out/x.json").is_err());
        }
        std::fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn levels_are_written_only_inside_the_out_folder() {
        let tmp = std::env::temp_dir().join(format!("fl0wers-outdir-{}", std::process::id()));
        let base = tmp.join("fl0wers-out");
        std::fs::create_dir_all(&base).unwrap();
        assert_eq!(dir_inside(&base, "", "out_dir").unwrap(), base);
        assert_eq!(
            dir_inside(&base, "a/b", "out_dir").unwrap(),
            base.join("a/b")
        );
        for bad in ["/tmp", "..", "a/../../x", "/etc"] {
            assert!(dir_inside(&base, bad, "out_dir").is_err(), "{bad}");
        }
        // a build_level call naming a folder outside is refused before anything is written
        let mut s = Server {
            levels: BTreeMap::new(),
            out_base: base.clone(),
            styles: Default::default(),
        };
        let r = s
            .handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": "build_level", "arguments": {"name": "x", "out_dir": tmp.join("elsewhere"), "osm_path": "none.osm"}}}))
            .unwrap();
        assert_eq!(r["result"]["isError"], true, "{r}");
        assert!(!tmp.join("elsewhere").exists());
        // a link inside the out folder leading out of it: refused, and nothing made there
        #[cfg(unix)]
        {
            let outside = tmp.join("outside");
            std::fs::create_dir_all(&outside).unwrap();
            std::os::unix::fs::symlink(&outside, base.join("ext")).unwrap();
            assert!(dir_inside(&base, "ext/x", "out_dir").is_err());
            assert!(!outside.join("x").exists());
        }
        std::fs::remove_dir_all(&tmp).ok();
    }
}
