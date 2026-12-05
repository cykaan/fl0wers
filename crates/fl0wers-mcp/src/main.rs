//! `fl0wers-mcp`: an MCP (Model Context Protocol) server over stdio.
//!
//! Lets an AI agent build a game level from a real place in one tool call:
//! `build_level` downloads the OpenStreetMap data around a point (or reads a local
//! `.osm` file), builds the scene, writes `.glb` + preview PNG, and returns the report
//! and the preview image. Levels stay in memory, so `render_level` can look at them
//! again from another side or closer up without rebuilding.

mod osmfetch;

use fl0wers_core::{
    build, build_from_osm, facade, glb, render, terrain, BuildOptions, Scene, Stats,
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
}

fn main() {
    if std::env::args().any(|a| a == "-V" || a == "--version") {
        println!("fl0wers-mcp {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if std::env::args().any(|a| a == "-h" || a == "--help") {
        println!(
            "fl0wers-mcp {} - MCP server (stdio) for Fl0wers\n\nAdd it to an MCP client, e.g. Claude Desktop's config:\n  \"fl0wers\": {{ \"command\": \"/path/to/fl0wers-mcp\" }}\n\nTools: build_level, render_level, list_levels.\nLevels are written to ./fl0wers-out unless a tool call names another folder.",
            env!("CARGO_PKG_VERSION")
        );
        return;
    }
    let mut srv = Server {
        levels: BTreeMap::new(),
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
                    "build_level" => self.build_level(&args),
                    "render_level" => self.render_level(&args),
                    "list_levels" => Ok(self.list_levels()),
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
        let out_dir = PathBuf::from(a["out_dir"].as_str().unwrap_or("fl0wers-out"));
        std::fs::create_dir_all(&out_dir)
            .map_err(|e| format!("cannot create {}: {e}", out_dir.display()))?;

        // 1. map data: a local file, or download around a point
        let (xml, source) = if let Some(p) = a["osm_path"].as_str() {
            (
                std::fs::read_to_string(p).map_err(|e| format!("cannot read {p}: {e}"))?,
                format!("file {p}"),
            )
        } else {
            let lat = a["lat"].as_f64().ok_or("give lat and lon (or osm_path)")?;
            let lon = a["lon"].as_f64().ok_or("give lat and lon (or osm_path)")?;
            if !(-85.0..=85.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
                return Err("lat must be within -85..85 and lon within -180..180".into());
            }
            let r = a["radius_m"].as_f64().unwrap_or(250.0);
            if !(30.0..=1000.0).contains(&r) {
                return Err("radius_m must be between 30 and 1000".into());
            }
            let cache = out_dir.join(format!("{name}.osm"));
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
        let mut o = BuildOptions::default();
        if let Some(v) = a["default_levels"].as_u64() {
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
        if let Some(p) = a["heights_path"].as_str() {
            let text = std::fs::read_to_string(p).map_err(|e| format!("cannot read {p}: {e}"))?;
            o.heights = Some(Arc::new(fl0wers_core::evidence::parse_heights(&text)?));
        }
        if let Some(p) = a["terrain_path"].as_str() {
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
        let (scene, stats) = build_from_osm(&xml, &o).map_err(|e| e.to_string())?;
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        if stats.buildings + stats.roads + stats.trees == 0 {
            return Err(format!("no buildings, roads or trees found ({source}); try a larger radius or another place"));
        }
        let glb_path = out_dir.join(format!("{name}.glb"));
        std::fs::write(&glb_path, glb::write(&scene))
            .map_err(|e| format!("cannot write {}: {e}", glb_path.display()))?;

        let view = parse_view(a["view"].as_str().unwrap_or("iso"))?;
        let size = size_of(a)?;
        let png = render::to_png(&render::render_focus(&scene, view, size, None), size);
        let png_path = out_dir.join(format!("{name}.png"));
        std::fs::write(&png_path, &png)
            .map_err(|e| format!("cannot write {}: {e}", png_path.display()))?;

        let text = format!(
            "Built level '{name}' in {ms:.1} ms from {source}.\n{}\nFiles: {} (glTF binary, Y-up metres), {}\nAttribution (required, keep with the level): {}",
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
            _ => None,
        };
        let png = render::to_png(&render::render_focus(&lv.scene, view, size, focus), size);
        Ok(json!([
            {"type": "text", "text": format!("Level '{name}' ({})", lv.glb.display())},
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
        "{} buildings ({} parts, {} courtyards), {} roads ({:.2} km), {} trees; {} triangles; level size {:.0} x {:.0} x {:.0} m.\nHeights: {} from height tag, {} from building:levels, {} from another dataset, {} default.\nRoofs: {}.",
        st.buildings, st.building_parts, st.courtyards, st.roads, st.road_km, st.trees, st.tris,
        st.size_m[0], st.size_m[1], st.size_m[2], st.heights_from_tag, st.heights_from_levels, st.heights_from_dataset, st.heights_default,
        st.roofs.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ")
    );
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
                    "lat": {"type": "number", "description": "Latitude of the centre (WGS84)."},
                    "lon": {"type": "number", "description": "Longitude of the centre (WGS84)."},
                    "radius_m": {"type": "number", "minimum": 30, "maximum": 1000, "description": "Radius in metres (default 250)."},
                    "osm_path": {"type": "string", "description": "Use this local .osm XML file instead of downloading."},
                    "out_dir": {"type": "string", "description": "Folder for the output files (default ./fl0wers-out)."},
                    "default_levels": {"type": "integer", "minimum": 1, "maximum": 60, "description": "Storeys for buildings without height data (default 3)."},
                    "level_height": {"type": "number", "description": "Metres per storey (default 3.0)."},
                    "facades": {"type": "boolean", "description": "Windows, doors, shop fronts, balconies (default true)."},
                    "facade_detail": {"type": "string", "enum": ["full", "low"], "description": "'low' keeps only panes and balcony slabs (about a third of the triangles)."},
                    "guess_roofs": {"type": "boolean", "description": "Guess roof shapes where the map has none (default true)."},
                    "style_pack_paths": {"type": "array", "items": {"type": "string"}, "description": "Extra building style packs (JSON files like styles/*.json in the repo); they add or replace styles by id."},
                    "heights_path": {"type": "string", "description": "Building heights from another dataset ({\"source\", \"buildings\": {way id: metres}}; see tools/heights/ms_heights.py), used where the map has none."},
                    "terrain_path": {"type": "string", "description": "ESRI ASCII height grid (.asc, lat/lon cells) for real ground; see tools/dem/make_asc.py."},
                    "evidence_path": {"type": "string", "description": "Facade evidence JSON from street photos (tools/mapillary-pilot)."},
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
        assert_eq!(names, ["build_level", "render_level", "list_levels"]);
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
        };
        let call = |name: &str, args: Value| json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": name, "arguments": args}});
        let r = s
            .handle(&call(
                "build_level",
                json!({"name": "t1", "osm_path": osm, "out_dir": dir, "size": 128}),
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
