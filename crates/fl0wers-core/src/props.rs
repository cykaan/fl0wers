// SPDX-License-Identifier: MIT OR Apache-2.0
//! Props: special objects (fountains, statues, monuments, clock towers, sebils, kiosks)
//! modelled with Sculta-TR and placed where the map has them.
//!
//! Fl0wers never links Sculta-TR. It either runs the Sculta-TR command-line program `sculta` as
//! a separate process, or reads `.glb` files made by it beforehand. Without Sculta-TR the
//! ready-made models (built with the default sizes) are used, and a prop with no ready-made
//! model is skipped: the map object is then drawn by the ordinary street-object rules.
//!
//! A library is a folder with `props.toml` (OSM tags -> script, see `props/props.toml`) and
//! the `.sculta` scripts with their ready-made `.glb` beside them. The library in the
//! repository's `props/` folder is built into Fl0wers; `--props-dir` puts another first.
//!
//! Sizes from the map (e.g. `diameter=4`) become scalar lines at the top of the script
//! (`cap = 4.0`); the same script with the same values gives the same cache file, so a model
//! is made once. Each `sculta` run has a time limit; when it fails the ready-made model is
//! used, or the prop is skipped. Nothing here can stop a build.
//!
//! Sculta-TR writes glTF: Y up, metres (`asset.extras.sculta_yup`, `sculta_unit`). Models are
//! turned into Fl0wers' axes (x east, y north, z up, metres) with their lowest point at z = 0;
//! each placed copy is a translation plus a turn about z, so engines get one mesh per model
//! and many instances of it. Lights and cameras in a model are ignored.

use crate::build::Material;
use crate::mesh::Mesh;
use crate::osm::Tags;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The built-in library (the repository's `props/` folder).
const BUILTIN_TOML: &str = include_str!("../../../props/props.toml");
const BUILTIN_FILES: &[(&str, &str, &[u8])] = &[
    (
        "hayvan.sculta",
        include_str!("../../../props/hayvan.sculta"),
        include_bytes!("../../../props/hayvan.glb"),
    ),
    (
        "heykel_selam.sculta",
        include_str!("../../../props/heykel_selam.sculta"),
        include_bytes!("../../../props/heykel_selam.glb"),
    ),
    (
        "heykel_oturan.sculta",
        include_str!("../../../props/heykel_oturan.sculta"),
        include_bytes!("../../../props/heykel_oturan.glb"),
    ),
    (
        "atli_heykel.sculta",
        include_str!("../../../props/atli_heykel.sculta"),
        include_bytes!("../../../props/atli_heykel.glb"),
    ),
    (
        "heykel_grubu.sculta",
        include_str!("../../../props/heykel_grubu.sculta"),
        include_bytes!("../../../props/heykel_grubu.glb"),
    ),
    (
        "atm.sculta",
        include_str!("../../../props/atm.sculta"),
        include_bytes!("../../../props/atm.glb"),
    ),
    (
        "bust.sculta",
        include_str!("../../../props/bust.sculta"),
        include_bytes!("../../../props/bust.glb"),
    ),
    (
        "yontu.sculta",
        include_str!("../../../props/yontu.sculta"),
        include_bytes!("../../../props/yontu.glb"),
    ),
    (
        "kamera.sculta",
        include_str!("../../../props/kamera.sculta"),
        include_bytes!("../../../props/kamera.glb"),
    ),
    (
        "metro_girisi.sculta",
        include_str!("../../../props/metro_girisi.sculta"),
        include_bytes!("../../../props/metro_girisi.glb"),
    ),
    (
        "taksi_duragi.sculta",
        include_str!("../../../props/taksi_duragi.sculta"),
        include_bytes!("../../../props/taksi_duragi.glb"),
    ),
    (
        "asansor.sculta",
        include_str!("../../../props/asansor.sculta"),
        include_bytes!("../../../props/asansor.glb"),
    ),
    (
        "wc.sculta",
        include_str!("../../../props/wc.sculta"),
        include_bytes!("../../../props/wc.glb"),
    ),
    (
        "bisiklet.sculta",
        include_str!("../../../props/bisiklet.sculta"),
        include_bytes!("../../../props/bisiklet.glb"),
    ),
    (
        "sarj.sculta",
        include_str!("../../../props/sarj.sculta"),
        include_bytes!("../../../props/sarj.glb"),
    ),
    (
        "otopark_saati.sculta",
        include_str!("../../../props/otopark_saati.sculta"),
        include_bytes!("../../../props/otopark_saati.glb"),
    ),
    (
        "masa_takimi.sculta",
        include_str!("../../../props/masa_takimi.sculta"),
        include_bytes!("../../../props/masa_takimi.glb"),
    ),
    (
        "cesme.sculta",
        include_str!("../../../props/cesme.sculta"),
        include_bytes!("../../../props/cesme.glb"),
    ),
    (
        "anit.sculta",
        include_str!("../../../props/anit.sculta"),
        include_bytes!("../../../props/anit.glb"),
    ),
    (
        "saat_kulesi.sculta",
        include_str!("../../../props/saat_kulesi.sculta"),
        include_bytes!("../../../props/saat_kulesi.glb"),
    ),
    (
        "sebil.sculta",
        include_str!("../../../props/sebil.sculta"),
        include_bytes!("../../../props/sebil.glb"),
    ),
    (
        "heykel.sculta",
        include_str!("../../../props/heykel.sculta"),
        include_bytes!("../../../props/heykel.glb"),
    ),
    (
        "bufe.sculta",
        include_str!("../../../props/bufe.sculta"),
        include_bytes!("../../../props/bufe.glb"),
    ),
];

/// Bump when the way models are made or cached changes (old cache files are then not used).
const CACHE_FORMAT: &str = "fl0wers-props-1";

/// Values are rounded to this step (metres) so near-equal sizes share one model.
const STEP: f64 = 0.1;

// ---------------------------------------------------------------------------------------
// library

/// One `[[prop]]` rule of a `props.toml`.
#[derive(Debug, Clone)]
pub struct Rule {
    /// Short name of the model (`cesme`); defaults to the script name without `.sculta`.
    pub name: String,
    /// Tags that must all match; a value of `*` matches any value, `~text` any value that
    /// contains `text` (ignoring case), e.g. `name = "~saat kules"`.
    pub matches: Vec<(String, String)>,
    /// Tags that rule the object out (any listed value; `*` any value).
    pub unless: Vec<(String, Vec<String>)>,
    /// Script file name, relative to the library folder.
    pub script: String,
    /// Script variable -> OSM keys tried in order (`_size`, `_diameter` from an area's outline).
    pub params: Vec<(String, Vec<String>)>,
    pub default: BTreeMap<String, f64>,
    pub range: BTreeMap<String, (f64, f64)>,
    /// Script text and ready-made model.
    source: Arc<Source>,
}

#[derive(Debug)]
struct Source {
    text: String,
    ready: Option<Vec<u8>>,
    /// Where it came from, for messages (`built-in:cesme.sculta` or a path).
    label: String,
}

/// Gives a script's text and its ready-made model (if any) by file name.
pub type FileSource<'a> = dyn Fn(&str) -> Option<(String, Option<Vec<u8>>)> + 'a;

/// A set of prop rules: a user's folder first (if given), then the built-in library.
#[derive(Debug, Clone, Default)]
pub struct Library {
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LibraryError(pub String);

impl std::fmt::Display for LibraryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn strings(v: &toml::Value) -> Option<Vec<String>> {
    match v {
        toml::Value::String(s) => Some(vec![s.clone()]),
        toml::Value::Array(a) => a.iter().map(|x| x.as_str().map(String::from)).collect(),
        _ => None,
    }
}

fn number(v: &toml::Value) -> Option<f64> {
    match v {
        toml::Value::Float(f) => Some(*f),
        toml::Value::Integer(i) => Some(*i as f64),
        _ => None,
    }
}

impl Library {
    /// The library that ships with Fl0wers.
    pub fn builtin() -> Library {
        Self::parse(BUILTIN_TOML, "built-in", &|name: &str| {
            BUILTIN_FILES
                .iter()
                .find(|(n, _, _)| *n == name)
                .map(|(_, text, glb)| (text.to_string(), Some(glb.to_vec())))
        })
        .expect("built-in props.toml")
    }

    /// A library folder: `props.toml` plus scripts (and ready-made `.glb` beside them).
    pub fn load_dir(dir: &Path) -> Result<Library, LibraryError> {
        let toml_path = dir.join("props.toml");
        let text = std::fs::read_to_string(&toml_path)
            .map_err(|e| LibraryError(format!("{}: {e}", toml_path.display())))?;
        Self::parse(&text, &dir.display().to_string(), &|name: &str| {
            let script = std::fs::read_to_string(dir.join(name)).ok()?;
            let glb = std::fs::read(dir.join(Path::new(name).with_extension("glb"))).ok();
            Some((script, glb))
        })
    }

    /// Rules from `toml`; `files` gives a script's text and ready-made model by file name.
    pub fn parse(
        toml_text: &str,
        label: &str,
        files: &FileSource<'_>,
    ) -> Result<Library, LibraryError> {
        let table: toml::Table = toml_text
            .parse()
            .map_err(|e| LibraryError(format!("{label}/props.toml: {e}")))?;
        let mut rules = Vec::new();
        let Some(list) = table.get("prop") else {
            return Ok(Library { rules });
        };
        let list = list
            .as_array()
            .ok_or_else(|| LibraryError(format!("{label}/props.toml: [[prop]] expected")))?;
        let mut sources: HashMap<String, Arc<Source>> = HashMap::new();
        for (i, item) in list.iter().enumerate() {
            let err = |m: &str| LibraryError(format!("{label}/props.toml, prop {}: {m}", i + 1));
            let t = item.as_table().ok_or_else(|| err("not a table"))?;
            let script = t
                .get("script")
                .and_then(|v| v.as_str())
                .ok_or_else(|| err("missing script"))?
                .to_string();
            if script.contains("..") || Path::new(&script).is_absolute() {
                return Err(err("script must be a file in the library folder"));
            }
            let mut matches = Vec::new();
            if let Some(m) = t.get("match").and_then(|v| v.as_table()) {
                for (k, v) in m {
                    let v = v.as_str().ok_or_else(|| err("match values are strings"))?;
                    matches.push((k.clone(), v.to_string()));
                }
            }
            if matches.is_empty() {
                return Err(err("match is empty"));
            }
            let mut unless = Vec::new();
            if let Some(m) = t.get("unless").and_then(|v| v.as_table()) {
                for (k, v) in m {
                    unless.push((k.clone(), strings(v).ok_or_else(|| err("bad unless"))?));
                }
            }
            let mut params = Vec::new();
            if let Some(m) = t.get("params").and_then(|v| v.as_table()) {
                for (k, v) in m {
                    params.push((k.clone(), strings(v).ok_or_else(|| err("bad params"))?));
                }
            }
            let mut default = BTreeMap::new();
            if let Some(m) = t.get("default").and_then(|v| v.as_table()) {
                for (k, v) in m {
                    default.insert(k.clone(), number(v).ok_or_else(|| err("bad default"))?);
                }
            }
            for (k, _) in &params {
                if !default.contains_key(k) {
                    return Err(err(&format!("no default for {k}")));
                }
            }
            let mut range = BTreeMap::new();
            if let Some(m) = t.get("range").and_then(|v| v.as_table()) {
                for (k, v) in m {
                    let r: Option<Vec<f64>> = v
                        .as_array()
                        .and_then(|a| a.iter().map(number).collect::<Option<_>>());
                    match r.as_deref() {
                        Some([lo, hi]) if lo <= hi => {
                            range.insert(k.clone(), (*lo, *hi));
                        }
                        _ => return Err(err("range is [low, high]")),
                    }
                }
            }
            let source = match sources.get(&script) {
                Some(s) => s.clone(),
                None => {
                    let (text, ready) =
                        files(&script).ok_or_else(|| err(&format!("{script} not found")))?;
                    let s = Arc::new(Source {
                        text,
                        ready,
                        label: format!("{label}/{script}"),
                    });
                    sources.insert(script.clone(), s.clone());
                    s
                }
            };
            let name = t
                .get("name")
                .and_then(|v| v.as_str())
                .map(String::from)
                .unwrap_or_else(|| script.trim_end_matches(".sculta").to_string());
            rules.push(Rule {
                name,
                matches,
                unless,
                script,
                params,
                default,
                range,
                source,
            });
        }
        Ok(Library { rules })
    }

    /// Rules of `first`, then these.
    pub fn after(mut self, first: Library) -> Library {
        let mut rules = first.rules;
        rules.append(&mut self.rules);
        self.rules = rules;
        self
    }

    /// The first rule that fits these tags.
    pub fn rule_for(&self, t: &Tags) -> Option<&Rule> {
        self.rules.iter().find(|r| r.fits(t))
    }
}

impl Rule {
    pub fn fits(&self, t: &Tags) -> bool {
        self.matches
            .iter()
            .all(|(k, v)| t.get(k).is_some_and(|x| value_fits(v, x)))
            && !self.unless.iter().any(|(k, vs)| {
                t.get(k)
                    .is_some_and(|x| vs.iter().any(|v| value_fits(v, x)))
            })
    }

    /// Script values for one object: from its tags (or its outline's size), else the
    /// default; clamped to the rule's range and rounded to 0.1 m.
    pub fn values(&self, t: &Tags, size: Option<f64>) -> BTreeMap<String, f64> {
        let mut out = self.default.clone();
        for (var, keys) in &self.params {
            let found = keys.iter().find_map(|k| match k.as_str() {
                "_size" => size,
                "_diameter" => size.map(|s| s * 2.0 / std::f64::consts::PI.sqrt()),
                _ => t.get(k).and_then(|v| parse_length(v)),
            });
            if let Some(v) = found.filter(|v| v.is_finite() && *v > 0.0) {
                out.insert(var.clone(), v);
            }
        }
        for (k, v) in out.iter_mut() {
            if let Some((lo, hi)) = self.range.get(k) {
                *v = v.clamp(*lo, *hi);
            }
            *v = (*v / STEP).round() * STEP;
        }
        out
    }

    /// The ready-made model's values (the defaults, rounded like `values`).
    fn default_values(&self) -> BTreeMap<String, f64> {
        self.values(&Tags::new(), None)
    }
}

/// `*` any value, `~text` containing text (ignoring case), else the same value.
fn value_fits(pattern: &str, value: &str) -> bool {
    match pattern.strip_prefix('~') {
        Some(part) => value.to_lowercase().contains(&part.to_lowercase()),
        None => pattern == "*" || pattern == value,
    }
}

/// A length from an OSM value: `3`, `3.5`, `3,5`, `3.5 m`, `350 cm`, `12 ft`.
pub fn parse_length(s: &str) -> Option<f64> {
    let s = s.trim().to_ascii_lowercase().replace(',', ".");
    let (num, factor) = if let Some(n) = s.strip_suffix("cm") {
        (n, 0.01)
    } else if let Some(n) = s.strip_suffix("mm") {
        (n, 0.001)
    } else if let Some(n) = s.strip_suffix("ft").or_else(|| s.strip_suffix('\'')) {
        (n, 0.3048)
    } else if let Some(n) = s.strip_suffix('m') {
        (n, 1.0)
    } else {
        (s.as_str(), 1.0)
    };
    num.trim().parse::<f64>().ok().map(|v| v * factor)
}

/// Compass heading (degrees, clockwise from north) from OSM `direction`: `45`, `NE`, `S`.
pub fn parse_direction(s: &str) -> Option<f64> {
    const NAMES: [&str; 16] = [
        "N", "NNE", "NE", "ENE", "E", "ESE", "SE", "SSE", "S", "SSW", "SW", "WSW", "W", "WNW",
        "NW", "NNW",
    ];
    let s = s.trim();
    if let Some(i) = NAMES.iter().position(|n| n.eq_ignore_ascii_case(s)) {
        return Some(i as f64 * 22.5);
    }
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(|v| v.rem_euclid(360.0))
}

// ---------------------------------------------------------------------------------------
// models

/// One material's worth of a model: Fl0wers axes, metres, lowest point at z = 0.
#[derive(Debug, Clone)]
pub struct PropPart {
    pub material: Material,
    /// The model's own glTF material, written out unchanged.
    pub gltf_material: Value,
    pub mesh: Mesh,
}

/// A placed copy of a model.
#[derive(Debug, Clone)]
pub struct PropInstance {
    /// Base point: x east, y north (metres), z = ground height.
    pub pos: [f64; 3],
    /// Turn about z, radians counter-clockwise seen from above (0: the model's front, its
    /// -y side, faces south).
    pub yaw: f64,
    /// `node/123` or `way/45`; `photo` for street objects seen in photos.
    pub osm: String,
}

/// One model and every place it stands.
#[derive(Debug, Clone)]
pub struct PropSet {
    /// `prop_cesme`, or `prop_cesme_boy25_cap40` (values in decimetres) when made with other
    /// values.
    pub name: String,
    pub rule: String,
    pub parts: Vec<PropPart>,
    pub instances: Vec<PropInstance>,
}

impl PropSet {
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let mut out: Option<([f32; 3], [f32; 3])> = None;
        for p in &self.parts {
            if let Some((lo, hi)) = p.mesh.bounds() {
                out = Some(match out {
                    None => (lo, hi),
                    Some((a, b)) => (
                        [a[0].min(lo[0]), a[1].min(lo[1]), a[2].min(lo[2])],
                        [b[0].max(hi[0]), b[1].max(hi[1]), b[2].max(hi[2])],
                    ),
                });
            }
        }
        out
    }

    /// Each instance as plain world-space parts (for previews and tools without instancing).
    pub fn expanded(&self) -> Vec<(Material, Mesh)> {
        let mut out = Vec::new();
        for part in &self.parts {
            let mut all = Mesh::default();
            for inst in &self.instances {
                all.append(&placed(&part.mesh, inst));
            }
            out.push((part.material.clone(), all));
        }
        out
    }
}

/// A model's mesh moved to an instance's place.
pub fn placed(m: &Mesh, inst: &PropInstance) -> Mesh {
    let (s, c) = inst.yaw.sin_cos();
    let mut out = m.clone();
    for p in &mut out.positions {
        let (x, y) = (p[0] as f64, p[1] as f64);
        p[0] = (x * c - y * s + inst.pos[0]) as f32;
        p[1] = (x * s + y * c + inst.pos[1]) as f32;
        p[2] = (p[2] as f64 + inst.pos[2]) as f32;
    }
    for n in &mut out.normals {
        let (x, y) = (n[0] as f64, n[1] as f64);
        n[0] = (x * c - y * s) as f32;
        n[1] = (x * s + y * c) as f32;
    }
    out
}

fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

type M4 = [f64; 16]; // column-major, like glTF

fn m4_mul(a: &M4, b: &M4) -> M4 {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    o
}

const M4_ID: M4 = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

fn node_matrix(n: &Value) -> M4 {
    if let Some(m) = n["matrix"].as_array() {
        let v: Vec<f64> = m.iter().filter_map(|x| x.as_f64()).collect();
        if v.len() == 16 {
            let mut o = [0.0; 16];
            o.copy_from_slice(&v);
            return o;
        }
    }
    let f = |k: &str, d: &[f64]| -> Vec<f64> {
        n[k].as_array()
            .map(|a| a.iter().filter_map(|x| x.as_f64()).collect())
            .filter(|v: &Vec<f64>| v.len() == d.len())
            .unwrap_or_else(|| d.to_vec())
    };
    let t = f("translation", &[0.0, 0.0, 0.0]);
    let q = f("rotation", &[0.0, 0.0, 0.0, 1.0]);
    let s = f("scale", &[1.0, 1.0, 1.0]);
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let r = [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + z * w),
        2.0 * (x * z - y * w),
        2.0 * (x * y - z * w),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z + x * w),
        2.0 * (x * z + y * w),
        2.0 * (y * z - x * w),
        1.0 - 2.0 * (x * x + y * y),
    ];
    [
        r[0] * s[0],
        r[1] * s[0],
        r[2] * s[0],
        0.0,
        r[3] * s[1],
        r[4] * s[1],
        r[5] * s[1],
        0.0,
        r[6] * s[2],
        r[7] * s[2],
        r[8] * s[2],
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ]
}

/// Read a binary glTF into model parts (one per material), in Fl0wers axes and metres,
/// lowest point at z = 0. Only triangle meshes are read; lights and cameras are ignored.
pub fn read_glb(bytes: &[u8]) -> Result<Vec<PropPart>, String> {
    let u32_at = |i: usize| -> Option<u32> {
        bytes
            .get(i..i + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    if bytes.get(0..4) != Some(b"glTF") || u32_at(4) != Some(2) {
        return Err("not a glTF 2.0 binary".into());
    }
    let mut doc: Option<Value> = None;
    let mut bin: &[u8] = &[];
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let len = u32_at(at).ok_or("bad chunk")? as usize;
        let kind = &bytes[at + 4..at + 8];
        let data = bytes.get(at + 8..at + 8 + len).ok_or("chunk past end")?;
        match kind {
            b"JSON" => doc = Some(serde_json::from_slice(data).map_err(|e| e.to_string())?),
            b"BIN\0" => bin = data,
            _ => {}
        }
        at += 8 + len;
    }
    let doc = doc.ok_or("no JSON chunk")?;

    // units and axes
    let extras = &doc["asset"]["extras"];
    let unit = match extras["sculta_unit"].as_str().unwrap_or("m") {
        "cm" => 0.01,
        "mm" => 0.001,
        "um" => 1e-6,
        "in" => 0.0254,
        "ft" => 0.3048,
        _ => 1.0,
    };
    // glTF is Y-up; only a file that says otherwise is read as Z-up
    let yup = extras["sculta_yup"].as_bool().unwrap_or(true);

    let accessor = |i: u64, comps: usize| -> Result<Vec<Vec<f64>>, String> {
        let a = &doc["accessors"][i as usize];
        let count = a["count"].as_u64().ok_or("accessor count")? as usize;
        let ct = a["componentType"].as_u64().ok_or("componentType")?;
        let size = match ct {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return Err(format!("component type {ct}")),
        };
        let bv = &doc["bufferViews"]
            [a["bufferView"].as_u64().ok_or("sparse or empty accessor")? as usize];
        if bv["buffer"].as_u64().unwrap_or(0) != 0 {
            return Err("external buffers are not read".into());
        }
        let base = bv["byteOffset"].as_u64().unwrap_or(0) as usize
            + a["byteOffset"].as_u64().unwrap_or(0) as usize;
        let stride = bv["byteStride"]
            .as_u64()
            .map(|s| s as usize)
            .unwrap_or(size * comps);
        let mut out = Vec::with_capacity(count);
        for k in 0..count {
            let mut v = Vec::with_capacity(comps);
            for c in 0..comps {
                let o = base + k * stride + c * size;
                let b = bin.get(o..o + size).ok_or("accessor past buffer end")?;
                v.push(match ct {
                    5126 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
                    5125 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
                    5123 | 5122 => u16::from_le_bytes([b[0], b[1]]) as f64,
                    _ => b[0] as f64,
                });
            }
            out.push(v);
        }
        Ok(out)
    };

    // material index -> part
    let mut by_mat: BTreeMap<i64, PropPart> = BTreeMap::new();
    let scene = doc["scene"].as_u64().unwrap_or(0) as usize;
    let roots: Vec<u64> = doc["scenes"][scene]["nodes"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_u64()).collect())
        .unwrap_or_else(|| (0..doc["nodes"].as_array().map_or(0, |a| a.len() as u64)).collect());
    let mut stack: Vec<(u64, M4, usize)> = roots.into_iter().map(|n| (n, M4_ID, 0)).collect();
    while let Some((ni, parent, depth)) = stack.pop() {
        if depth > 64 {
            return Err("node tree too deep".into());
        }
        let node = &doc["nodes"][ni as usize];
        let m = m4_mul(&parent, &node_matrix(node));
        if let Some(ch) = node["children"].as_array() {
            for c in ch.iter().filter_map(|x| x.as_u64()) {
                stack.push((c, m, depth + 1));
            }
        }
        let Some(mi) = node["mesh"].as_u64() else {
            continue; // lights, cameras, empty groups
        };
        let Some(prims) = doc["meshes"][mi as usize]["primitives"].as_array() else {
            continue;
        };
        for prim in prims {
            if prim["mode"].as_u64().unwrap_or(4) != 4 {
                continue; // only triangles
            }
            let Some(pa) = prim["attributes"]["POSITION"].as_u64() else {
                continue;
            };
            let pos = accessor(pa, 3)?;
            let nor = match prim["attributes"]["NORMAL"].as_u64() {
                Some(na) => Some(accessor(na, 3)?),
                None => None,
            };
            let idx: Vec<u32> = match prim["indices"].as_u64() {
                Some(ia) => accessor(ia, 1)?.iter().map(|v| v[0] as u32).collect(),
                None => (0..pos.len() as u32).collect(),
            };
            if idx.iter().any(|&i| i as usize >= pos.len()) {
                return Err("index past vertex count".into());
            }
            // world point in glTF axes, then to Fl0wers: glTF (x, y, z) -> (x, -z, y)
            let tf = |v: &[f64], w: f64| -> [f32; 3] {
                let g = [
                    m[0] * v[0] + m[4] * v[1] + m[8] * v[2] + m[12] * w,
                    m[1] * v[0] + m[5] * v[1] + m[9] * v[2] + m[13] * w,
                    m[2] * v[0] + m[6] * v[1] + m[10] * v[2] + m[14] * w,
                ];
                let s = if w == 0.0 { 1.0 } else { unit };
                if yup {
                    [(g[0] * s) as f32, (-g[2] * s) as f32, (g[1] * s) as f32]
                } else {
                    [(g[0] * s) as f32, (g[1] * s) as f32, (g[2] * s) as f32]
                }
            };
            let mut mesh = Mesh::default();
            // a mirroring node turns triangles inside out: swap their order back
            let det = m[0] * (m[5] * m[10] - m[9] * m[6]) - m[4] * (m[1] * m[10] - m[9] * m[2])
                + m[8] * (m[1] * m[6] - m[5] * m[2]);
            let flip = det < 0.0;
            for t in idx.as_chunks::<3>().0 {
                let tri = if flip {
                    [t[0], t[2], t[1]]
                } else {
                    [t[0], t[1], t[2]]
                };
                let p = tri.map(|i| tf(&pos[i as usize], 1.0));
                match &nor {
                    Some(n) => {
                        let base = mesh.positions.len() as u32;
                        for (k, i) in tri.iter().enumerate() {
                            let v = tf(&n[*i as usize], 0.0);
                            let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
                            mesh.positions.push(p[k]);
                            mesh.normals.push([v[0] / l, v[1] / l, v[2] / l]);
                        }
                        mesh.indices.extend_from_slice(&[base, base + 1, base + 2]);
                    }
                    None => mesh.tri(p[0], p[1], p[2]),
                }
            }
            let mat_i = prim["material"].as_i64().unwrap_or(-1);
            let entry = by_mat.entry(mat_i).or_insert_with(|| {
                let gm = if mat_i >= 0 {
                    doc["materials"][mat_i as usize].clone()
                } else {
                    serde_json::json!({"name": "prop_default"})
                };
                let f = &gm["pbrMetallicRoughness"]["baseColorFactor"];
                let c = |k: usize| f[k].as_f64().unwrap_or(0.8) as f32;
                PropPart {
                    material: Material {
                        name: gm["name"].as_str().unwrap_or("prop").to_string(),
                        color: [
                            linear_to_srgb(c(0)),
                            linear_to_srgb(c(1)),
                            linear_to_srgb(c(2)),
                        ],
                        roughness: gm["pbrMetallicRoughness"]["roughnessFactor"]
                            .as_f64()
                            .unwrap_or(1.0) as f32,
                    },
                    gltf_material: gm,
                    mesh: Mesh::default(),
                }
            });
            entry.mesh.append(&mesh);
        }
    }
    let mut parts: Vec<PropPart> = by_mat
        .into_values()
        .filter(|p| p.mesh.tri_count() > 0)
        .collect();
    if parts.is_empty() {
        return Err("no triangles".into());
    }
    // lowest point at z = 0
    let zmin = parts
        .iter()
        .filter_map(|p| p.mesh.bounds())
        .map(|(lo, _)| lo[2])
        .fold(f32::MAX, f32::min);
    for p in &mut parts {
        p.mesh.lift(-zmin);
    }
    Ok(parts)
}

// ---------------------------------------------------------------------------------------
// making models with Sculta-TR

/// How props are made and where they come from.
#[derive(Debug, Clone)]
pub struct Props {
    pub library: Library,
    /// The Sculta-TR `sculta` program, if found.
    pub sculta: Option<PathBuf>,
    /// Where made models are kept.
    pub cache: PathBuf,
    /// Time limit for one `sculta` run.
    pub timeout: Duration,
    /// How statues are drawn: the statue settings file and Wikidata facts.
    pub statues: crate::statue::Settings,
}

impl Props {
    /// The built-in library, `sculta` found as `find_sculta` does, the default cache.
    pub fn new(library: Library, sculta_tr: Option<&Path>) -> Props {
        Props {
            library,
            sculta: find_sculta(sculta_tr),
            cache: std::env::var_os("FL0WERS_PROPS_CACHE")
                .map(PathBuf::from)
                .unwrap_or_else(|| std::env::temp_dir().join("fl0wers-props")),
            timeout: Duration::from_secs(10),
            statues: Default::default(),
        }
    }
}

fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// Sculta-TR's `sculta`: the given path (the program, or a folder holding it or a built
/// Sculta-TR checkout), else `FL0WERS_SCULTA_TR`, else `sculta` on PATH. None if not found
/// or it does not run.
pub fn find_sculta(given: Option<&Path>) -> Option<PathBuf> {
    let env = std::env::var_os("FL0WERS_SCULTA_TR")
        .or_else(|| std::env::var_os("FL0WERS_FORMA_TR")) // the name before Forma-TR became Sculta-TR
        .map(PathBuf::from);
    let candidates: Vec<PathBuf> = match given.map(Path::to_path_buf).or(env) {
        Some(p) if p.is_dir() => vec![
            p.join(exe("sculta")),
            p.join("target").join("release").join(exe("sculta")),
            p.join("bin").join(exe("sculta")),
        ],
        Some(p) => vec![p],
        None => std::env::var_os("PATH")
            .map(|paths| {
                std::env::split_paths(&paths)
                    .map(|d| d.join(exe("sculta")))
                    .collect()
            })
            .unwrap_or_default(),
    };
    candidates.into_iter().find(|p| {
        p.is_file()
            && run_with_limit(Command::new(p).arg("version"), Duration::from_secs(5), None).is_ok()
    })
}

/// Run a command, killing it past `limit`. stdout is dropped; stderr goes to `log` if given.
fn run_with_limit(cmd: &mut Command, limit: Duration, log: Option<&Path>) -> Result<(), String> {
    let err = match log.and_then(|p| std::fs::File::create(p).ok()) {
        Some(f) => Stdio::from(f),
        None => Stdio::null(),
    };
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(err)
        .spawn()
        .map_err(|e| e.to_string())?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) if st.success() => return Ok(()),
            Ok(Some(st)) => return Err(format!("exit {}", st.code().unwrap_or(-1))),
            Ok(None) if start.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("over {} s", limit.as_secs()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// The script with its values written as scalar lines at the top.
pub fn script_with(text: &str, values: &BTreeMap<String, f64>) -> String {
    let mut s = String::from("# values from Fl0wers\n");
    for (k, v) in values {
        s.push_str(&format!("{k} = {v:.2}\n"));
    }
    s.push_str(text);
    s
}

/// Cache key: the script text and its values (FNV-1a, 64 bits, as hex).
pub fn cache_key(text: &str, values: &BTreeMap<String, f64>) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in CACHE_FORMAT
        .bytes()
        .chain(script_with(text, values).bytes())
    {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// Where a model came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The ready-made `.glb` (default values).
    Ready,
    /// Made by `sculta` in this run.
    Made,
    /// Made by `sculta` in an earlier run.
    Cached,
    /// The ready-made model used in place of these values (Sculta-TR missing or failed).
    ReadyInstead,
}

/// What the prop pass did, for the summary line.
#[derive(Debug, Clone, Default)]
pub struct Report {
    /// Placed copies by model name.
    pub placed: BTreeMap<String, usize>,
    pub made: usize,
    pub cached: usize,
    pub ready: usize,
    /// Copies drawn at the ready-made size though the map gave other values.
    pub ready_instead: usize,
    /// Copies moved a little to keep clear of another prop or a building.
    pub moved: usize,
    /// Statues placed: (OSM object, name, how it is drawn).
    pub statues: Vec<(String, String, crate::statue::Statue)>,
    /// Skipped objects by reason (e.g. `sculta-tr not found`).
    pub skipped: BTreeMap<String, usize>,
    /// Problems worth a line (first few).
    pub notes: Vec<String>,
    /// Was Sculta-TR (`sculta`) available.
    pub sculta_tr: bool,
}

impl Props {
    /// A model for a rule and values: the ready-made one for default values, else made with
    /// `sculta` (cached), else the ready-made one at its own size; Err(reason) to skip.
    pub fn model(
        &self,
        rule: &Rule,
        values: &BTreeMap<String, f64>,
    ) -> Result<(Vec<PropPart>, Origin), String> {
        let ready = || -> Option<Vec<PropPart>> {
            rule.source.ready.as_deref().and_then(|b| read_glb(b).ok())
        };
        let defaults = *values == rule.default_values();
        if defaults {
            if let Some(p) = ready() {
                return Ok((p, Origin::Ready));
            }
        }
        let made = match &self.sculta {
            None => Err("sculta-tr not found".to_string()),
            Some(sculta) => self.make(sculta, rule, values),
        };
        match made {
            Ok(r) => Ok(r),
            Err(why) => match ready() {
                Some(p) if defaults => Ok((p, Origin::Ready)),
                Some(p) => Ok((p, Origin::ReadyInstead)),
                None => Err(why),
            },
        }
    }

    fn make(
        &self,
        sculta: &Path,
        rule: &Rule,
        values: &BTreeMap<String, f64>,
    ) -> Result<(Vec<PropPart>, Origin), String> {
        let key = cache_key(&rule.source.text, values);
        let stem = format!("{}_{key}", rule.name);
        let glb = self.cache.join(format!("{stem}.glb"));
        if let Ok(b) = std::fs::read(&glb) {
            if let Ok(p) = read_glb(&b) {
                return Ok((p, Origin::Cached));
            }
        }
        std::fs::create_dir_all(&self.cache).map_err(|e| format!("cache: {e}"))?;
        let script = self.cache.join(format!("{stem}.sculta"));
        std::fs::write(&script, script_with(&rule.source.text, values))
            .map_err(|e| format!("cache: {e}"))?;
        let tmp = self
            .cache
            .join(format!("{stem}.{}.tmp.glb", std::process::id()));
        let log = self.cache.join(format!("{stem}.log"));
        let res = run_with_limit(
            Command::new(sculta)
                .args(["eval", "--strict", "--scene", "--out"])
                .arg(&tmp)
                .arg(&script),
            self.timeout,
            Some(&log),
        );
        if let Err(e) = res {
            let _ = std::fs::remove_file(&tmp);
            let detail = std::fs::read_to_string(&log)
                .ok()
                .and_then(|s| s.lines().find(|l| l.starts_with("ERR")).map(String::from))
                .unwrap_or_default();
            return Err(format!(
                "sculta failed on {} ({e}) {detail}",
                rule.source.label
            ));
        }
        let bytes = std::fs::read(&tmp).map_err(|e| e.to_string())?;
        let parts = read_glb(&bytes).map_err(|e| format!("{}: {e}", rule.source.label))?;
        let _ = std::fs::rename(&tmp, &glb);
        Ok((parts, Origin::Made))
    }
}

/// Make a rule's ready-made model (its default values) with `sculta`, written to `out`.
pub fn make_ready(sculta: &Path, _dir: &Path, rule: &Rule, out: &Path) -> Result<(), String> {
    let tmp = std::env::temp_dir().join(format!(
        "fl0wers-ready-{}-{}.sculta",
        rule.name,
        std::process::id()
    ));
    std::fs::write(&tmp, script_with(&rule.source.text, &rule.default_values()))
        .map_err(|e| e.to_string())?;
    let log = tmp.with_extension("log");
    let res = run_with_limit(
        Command::new(sculta)
            .args(["eval", "--strict", "--scene", "--out"])
            .arg(out)
            .arg(&tmp),
        Duration::from_secs(60),
        Some(&log),
    );
    let _ = std::fs::remove_file(&tmp);
    let detail = std::fs::read_to_string(&log).unwrap_or_default();
    let _ = std::fs::remove_file(&log);
    res.map_err(|e| format!("{}: {e} {}", rule.source.label, detail.trim()))
}

// ---------------------------------------------------------------------------------------
// placing

/// A map object the street-object pass offers to the props.
pub struct Spot<'a> {
    pub p: [f64; 2],
    pub tags: &'a Tags,
    /// Width of an object drawn as an area (square root of its area).
    pub size: Option<f64>,
    /// For street objects moved to the kerb: the way pointing away from the road.
    pub away: Option<[f64; 2]>,
    pub osm: String,
    /// Where there is room: props keep clear of each other and of buildings.
    pub room: Option<&'a Room<'a>>,
}

/// The ground already taken: discs of placed props, and walls that nothing may stand in.
pub struct Room<'a> {
    taken: std::cell::RefCell<Taken>,
    /// True where a disc (middle, radius) would stand in a building.
    solid: &'a dyn Fn([f64; 2], f64) -> bool,
}

const ROOM_CELL: f64 = 8.0;

/// Placed discs (middle, radius) and a grid of them by 8 m cell.
type Taken = (Vec<([f64; 2], f64)>, HashMap<(i64, i64), Vec<usize>>);

impl<'a> Room<'a> {
    pub fn new(solid: &'a dyn Fn([f64; 2], f64) -> bool) -> Self {
        Room {
            taken: Default::default(),
            solid,
        }
    }

    /// A disc of radius `r` at `p` would touch a placed prop (`slack` metres may overlap).
    pub fn crowded(&self, p: [f64; 2], r: f64, slack: f64) -> bool {
        let t = self.taken.borrow();
        let reach = ((r + 12.0) / ROOM_CELL).ceil() as i64;
        let (cx, cy) = (
            (p[0] / ROOM_CELL).floor() as i64,
            (p[1] / ROOM_CELL).floor() as i64,
        );
        for gx in cx - reach..=cx + reach {
            for gy in cy - reach..=cy + reach {
                for &i in t.1.get(&(gx, gy)).map(|v| v.as_slice()).unwrap_or(&[]) {
                    let (q, rq) = t.0[i];
                    if (p[0] - q[0]).hypot(p[1] - q[1]) < r + rq - slack {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Room for a disc: clear of placed props and of buildings.
    pub fn free(&self, p: [f64; 2], r: f64) -> bool {
        !self.crowded(p, r, 0.0) && !(self.solid)(p, r)
    }

    pub fn take(&self, p: [f64; 2], r: f64) {
        let mut t = self.taken.borrow_mut();
        let i = t.0.len();
        t.0.push((p, r.min(12.0)));
        let key = (
            (p[0] / ROOM_CELL).floor() as i64,
            (p[1] / ROOM_CELL).floor() as i64,
        );
        t.1.entry(key).or_default().push(i);
    }

    /// The free spot nearest `p` for a disc of radius `r`: `p` itself, else rings around it
    /// out to about two widths away; None when there is no room.
    pub fn spot_for(&self, p: [f64; 2], r: f64) -> Option<[f64; 2]> {
        if self.free(p, r) {
            return Some(p);
        }
        for k in 1..=6 {
            let d = r * 0.5 * k as f64 + 0.3 * k as f64;
            for a in 0..12 {
                let ang = a as f64 * std::f64::consts::TAU / 12.0;
                let q = [p[0] + d * ang.cos(), p[1] + d * ang.sin()];
                if self.free(q, r) {
                    return Some(q);
                }
            }
        }
        None
    }
}

/// Collects props while the street-object pass runs.
pub struct Placer<'a> {
    props: &'a Props,
    ground: &'a dyn Fn(f64, f64) -> f64,
    sets: Vec<PropSet>,
    /// (rule name, cache key) -> index in `sets`, or the reason it is skipped.
    known: HashMap<(String, String), Result<(usize, Origin), String>>,
    pub report: Report,
}

impl<'a> Placer<'a> {
    pub fn new(props: &'a Props, ground: &'a dyn Fn(f64, f64) -> f64) -> Placer<'a> {
        Placer {
            props,
            ground,
            sets: Vec::new(),
            known: HashMap::new(),
            report: Report {
                sculta_tr: props.sculta.is_some(),
                ..Default::default()
            },
        }
    }

    /// Place a prop for this object if a rule fits and a model is available. True: the
    /// object is taken (the street-object pass does not draw it).
    pub fn place(&mut self, s: Spot) -> bool {
        // a statue: its pose, size and material as extra tags for the library
        let statue = self.props.statues.describe(s.tags, &s.osm);
        let with_statue: Tags;
        let s = match &statue {
            Some(st) if st.pose == crate::statue::Pose::Nothing => return true,
            Some(st) => {
                let mut t = s.tags.clone();
                t.extend(st.tags());
                with_statue = t;
                Spot {
                    tags: &with_statue,
                    ..s
                }
            }
            None => s,
        };
        let Some(rule) = self.props.library.rule_for(s.tags) else {
            return false;
        };
        if let Some(st) = statue {
            let name = s.tags.get("name").cloned().unwrap_or_default();
            self.report.statues.push((s.osm.clone(), name, st));
        }
        let values = rule.values(s.tags, s.size);
        let key = (rule.name.clone(), cache_key(&rule.source.text, &values));
        let entry = match self.known.get(&key) {
            Some(e) => e.clone(),
            None => {
                let e = match self.props.model(rule, &values) {
                    Ok((parts, origin)) => {
                        match origin {
                            Origin::Ready => self.report.ready += 1,
                            Origin::Made => self.report.made += 1,
                            Origin::Cached => self.report.cached += 1,
                            Origin::ReadyInstead => {}
                        }
                        let name = if origin == Origin::Ready || origin == Origin::ReadyInstead {
                            format!("prop_{}", rule.name)
                        } else {
                            // values in decimetres: names stay plain (engines turn "." into "_")
                            let v: Vec<String> = values
                                .iter()
                                .map(|(k, v)| format!("{k}{}", (v * 10.0).round() as i64))
                                .collect();
                            format!("prop_{}_{}", rule.name, v.join("_"))
                        };
                        // the ready-made model can stand in for several value sets: one set
                        let i = match self.sets.iter().position(|x| x.name == name) {
                            Some(i) => i,
                            None => {
                                self.sets.push(PropSet {
                                    name,
                                    rule: rule.name.clone(),
                                    parts,
                                    instances: Vec::new(),
                                });
                                self.sets.len() - 1
                            }
                        };
                        Ok((i, origin))
                    }
                    Err(why) => {
                        if self.report.notes.len() < 5 && why != "sculta-tr not found" {
                            self.report.notes.push(why.clone());
                        }
                        Err(why)
                    }
                };
                self.known.insert(key.clone(), e.clone());
                e
            }
        };
        let (i, origin) = match entry {
            Ok(x) => x,
            Err(why) => {
                *self.report.skipped.entry(why).or_default() += 1;
                return false;
            }
        };
        if origin == Origin::ReadyInstead {
            self.report.ready_instead += 1;
        }
        // turn: OSM direction (the way the object faces), else facing the road, else none
        let yaw = s
            .tags
            .get("direction")
            .and_then(|d| parse_direction(d))
            .map(|h| (180.0 - h).to_radians())
            .or(s.away.map(|n| (-n[0]).atan2(n[1])))
            .unwrap_or(0.0);
        // keep clear of other props and of buildings: move a little, or leave it out
        let set = &self.sets[i];
        let mut at = s.p;
        if let (Some(room), Some((lo, hi))) = (s.room, set.bounds()) {
            let r = [lo[0], lo[1], hi[0], hi[1]]
                .iter()
                .map(|v| v.abs() as f64)
                .fold(0.3, f64::max)
                * 0.85;
            match room.spot_for(s.p, r) {
                Some(q) => {
                    if q != s.p {
                        self.report.moved += 1;
                    }
                    room.take(q, r);
                    at = q;
                }
                None => {
                    *self
                        .report
                        .skipped
                        .entry("no room".to_string())
                        .or_default() += 1;
                    return true;
                }
            }
        }
        let s = Spot { p: at, ..s };
        // base on the lowest ground under the footprint, so it never floats on a slope
        let mut z = (self.ground)(s.p[0], s.p[1]);
        if let Some((lo, hi)) = set.bounds() {
            let probe = PropInstance {
                pos: [s.p[0], s.p[1], 0.0],
                yaw,
                osm: String::new(),
            };
            for c in [
                [lo[0], lo[1]],
                [hi[0], lo[1]],
                [hi[0], hi[1]],
                [lo[0], hi[1]],
            ] {
                let m = Mesh {
                    positions: vec![[c[0], c[1], 0.0]],
                    normals: vec![[0.0, 0.0, 1.0]],
                    indices: vec![],
                };
                let q = placed(&m, &probe).positions[0];
                z = z.min((self.ground)(q[0] as f64, q[1] as f64));
            }
        }
        let i = self.umbrella(i, &s.osm);
        // the dark of the stairs lies over the paving that runs across it
        if rule.name == "metro_girisi" {
            z += 0.08;
        }
        self.sets[i].instances.push(PropInstance {
            pos: [s.p[0], s.p[1], z],
            yaw,
            osm: s.osm,
        });
        *self.report.placed.entry(rule.name.clone()).or_default() += 1;
        true
    }

    /// The tables of one place have umbrellas of one colour, which differs from place to place:
    /// the set of that colour, made from the red one when first asked for.
    fn umbrella(&mut self, i: usize, osm: &str) -> usize {
        const CLOTH: [(&str, [f32; 3]); 3] = [
            ("cream", [0.90, 0.86, 0.75]),
            ("green", [0.16, 0.38, 0.27]),
            ("blue", [0.20, 0.34, 0.52]),
        ];
        let key = osm.bytes().fold(7u64, |h, b| {
            (h ^ b as u64).wrapping_mul(0x100_0000_01b3).rotate_left(5)
        });
        // cream is as common as red
        let pick = [None, None, Some(0), Some(0), Some(1), Some(2)][(key >> 7) as usize % 6];
        let (Some(k), true) = (pick, self.sets[i].rule == "masa_takimi") else {
            return i;
        };
        let (cloth, c) = CLOTH[k];
        let name = format!("{}_{cloth}", self.sets[i].name);
        if let Some(j) = self.sets.iter().position(|s| s.name == name) {
            return j;
        }
        let mut set = self.sets[i].clone();
        set.name = name;
        set.instances.clear();
        for p in &mut set.parts {
            if p.material.name.starts_with("semsiye") {
                p.material.name = format!("semsiye_{cloth}");
                p.material.color = c;
                p.gltf_material["name"] = p.material.name.clone().into();
                p.gltf_material["pbrMetallicRoughness"]["baseColorFactor"] =
                    serde_json::json!([c[0], c[1], c[2], 1.0]);
            }
        }
        self.sets.push(set);
        self.sets.len() - 1
    }

    pub fn finish(self) -> (Vec<PropSet>, Report) {
        let sets = self
            .sets
            .into_iter()
            .filter(|s| !s.instances.is_empty())
            .collect();
        (sets, self.report)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn tags(kv: &[(&str, &str)]) -> Tags {
        kv.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn room_keeps_props_apart_and_out_of_walls() {
        // a wall along x = 5 (everything with x > 5 is a building)
        let wall = |p: [f64; 2], r: f64| p[0] + r > 5.0;
        let room = Room::new(&wall);
        // the first fountain stands where it is mapped
        assert_eq!(room.spot_for([0.0, 0.0], 2.0), Some([0.0, 0.0]));
        room.take([0.0, 0.0], 2.0);
        // a second one mapped on top of it moves just clear of it, not into the wall
        let q = room.spot_for([0.5, 0.0], 1.0).unwrap();
        assert!(q[0].hypot(q[1]) >= 3.0 - 1e-9 && q[0] + 1.0 <= 5.0, "{q:?}");
        room.take(q, 1.0);
        assert!(room.crowded(q, 0.4, 0.0) && !room.crowded([0.0, 20.0], 0.4, 0.0));
        // boxed in: no room at all
        let shut = |_: [f64; 2], _: f64| true;
        assert_eq!(Room::new(&shut).spot_for([0.0, 0.0], 1.0), None);
    }

    #[test]
    fn builtin_library_maps_tags_to_props() {
        let lib = Library::builtin();
        // as the placer does: statues get their pose tags first
        let name = |kv: &[(&str, &str)]| {
            let mut t = tags(kv);
            if let Some(st) = crate::statue::Settings::default().describe(&t, "node/1") {
                t.extend(st.tags());
            }
            lib.rule_for(&t).map(|r| r.name.clone())
        };
        assert_eq!(name(&[("amenity", "fountain")]).as_deref(), Some("cesme"));
        assert_eq!(name(&[("amenity", "atm")]).as_deref(), Some("atm"));
        assert_eq!(
            name(&[("historic", "memorial"), ("memorial", "bust")]).as_deref(),
            Some("bust")
        );
        assert_eq!(
            name(&[("tourism", "artwork"), ("artwork_type", "sculpture")]).as_deref(),
            Some("yontu")
        );
        assert_eq!(
            name(&[("man_made", "surveillance")]).as_deref(),
            Some("kamera")
        );
        // a camera on a wall is not a camera pole
        assert_eq!(
            name(&[("man_made", "surveillance"), ("camera:mount", "wall")]),
            None
        );
        assert_eq!(
            name(&[("railway", "subway_entrance")]).as_deref(),
            Some("metro_girisi")
        );
        assert_eq!(
            name(&[("amenity", "taxi")]).as_deref(),
            Some("taksi_duragi")
        );
        assert_eq!(name(&[("highway", "elevator")]).as_deref(), Some("asansor"));
        assert_eq!(name(&[("amenity", "toilets")]).as_deref(), Some("wc"));
        assert_eq!(
            name(&[("amenity", "bicycle_parking")]).as_deref(),
            Some("bisiklet")
        );
        assert_eq!(
            name(&[("amenity", "charging_station")]).as_deref(),
            Some("sarj")
        );
        assert_eq!(
            name(&[
                ("amenity", "vending_machine"),
                ("vending", "parking_tickets")
            ])
            .as_deref(),
            Some("otopark_saati")
        );
        // tables outside only where the café has outdoor seating
        assert_eq!(
            name(&[("amenity", "cafe"), ("outdoor_seating", "yes")]).as_deref(),
            Some("masa_takimi")
        );
        assert_eq!(name(&[("amenity", "cafe")]), None);
        assert_eq!(name(&[("historic", "monument")]).as_deref(), Some("anit"));
        assert_eq!(name(&[("historic", "memorial")]).as_deref(), Some("anit"));
        assert_eq!(
            name(&[("historic", "memorial"), ("memorial", "statue")]).as_deref(),
            Some("heykel")
        );
        assert_eq!(
            name(&[
                ("historic", "memorial"),
                ("memorial", "statue"),
                ("name", "Atlı Atatürk Anıtı")
            ])
            .as_deref(),
            Some("atli_heykel")
        );
        assert_eq!(
            name(&[("tourism", "artwork"), ("name", "Boğa Heykeli")]).as_deref(),
            Some("hayvan")
        );
        assert_eq!(
            name(&[("tourism", "artwork"), ("artwork_type", "statue")]).as_deref(),
            Some("heykel")
        );
        assert_eq!(
            name(&[("man_made", "tower"), ("tower:type", "clock")]).as_deref(),
            Some("saat_kulesi")
        );
        assert_eq!(
            name(&[("amenity", "drinking_water")]).as_deref(),
            Some("sebil")
        );
        // İzmir's clock tower is mapped as a monument with its name only
        assert_eq!(
            name(&[("historic", "monument"), ("name", "İzmir Saat Kulesi")]).as_deref(),
            Some("saat_kulesi")
        );
        assert_eq!(name(&[("shop", "kiosk")]).as_deref(), Some("bufe"));
        // not props: a plain tower, a painting, a plaque
        assert_eq!(name(&[("man_made", "tower")]), None);
        assert_eq!(
            name(&[("tourism", "artwork"), ("artwork_type", "mural")]),
            None
        );
        assert_eq!(
            name(&[("historic", "memorial"), ("memorial", "plaque")]),
            None
        );
    }

    #[test]
    fn values_come_from_tags_else_defaults_and_stay_in_range() {
        let lib = Library::builtin();
        let r = lib.rule_for(&tags(&[("amenity", "fountain")])).unwrap();
        let v = r.values(
            &tags(&[("amenity", "fountain"), ("diameter", "4,2 m")]),
            None,
        );
        assert_eq!(v["cap"], 4.2);
        assert_eq!(v["boy"], 2.5); // default
        let v = r.values(&tags(&[("diameter", "abc")]), None);
        assert_eq!(v["cap"], 3.0); // not a number: default
        let v = r.values(&tags(&[("diameter", "500")]), None);
        assert_eq!(v["cap"], 30.0); // clamped
                                    // a fountain drawn as an area: the circle with the same area
        let v = r.values(&tags(&[]), Some(10.0));
        assert!((v["cap"] - 11.3).abs() < 1e-9, "{}", v["cap"]);
        assert_eq!(parse_length("350 cm"), Some(3.5));
        assert_eq!(parse_direction("NE"), Some(45.0));
        assert_eq!(parse_direction("-90"), Some(270.0));
    }

    #[test]
    fn user_library_comes_first_and_bad_files_are_errors() {
        let user = Library::parse(
            "[[prop]]\nmatch = { amenity = \"fountain\" }\nscript = \"benim.sculta\"\nparams = { r = \"diameter\" }\ndefault = { r = 2 }\n",
            "test",
            &|n: &str| (n == "benim.sculta").then(|| ("b = box(r, r, r)".to_string(), None)),
        )
        .unwrap();
        let lib = Library::builtin().after(user);
        let r = lib.rule_for(&tags(&[("amenity", "fountain")])).unwrap();
        assert_eq!(r.name, "benim");
        assert_eq!(r.default["r"], 2.0);
        // a script that is not there, a param without default, a path out of the folder
        let none = |_: &str| None;
        assert!(
            Library::parse("[[prop]]\nmatch={a=\"b\"}\nscript=\"x.sculta\"", "t", &none).is_err()
        );
        let any = |_: &str| Some((String::new(), None));
        assert!(Library::parse(
            "[[prop]]\nmatch={a=\"b\"}\nscript=\"x.sculta\"\nparams={r=\"d\"}",
            "t",
            &any
        )
        .is_err());
        assert!(Library::parse(
            "[[prop]]\nmatch={a=\"b\"}\nscript=\"../x.sculta\"",
            "t",
            &any
        )
        .is_err());
    }

    #[test]
    fn ready_models_read_upright_in_metres_on_the_ground() {
        let lib = Library::builtin();
        for rule in &lib.rules {
            let parts = read_glb(rule.source.ready.as_deref().unwrap()).unwrap();
            let set = PropSet {
                name: rule.name.clone(),
                rule: rule.name.clone(),
                parts,
                instances: vec![],
            };
            let (lo, hi) = set.bounds().unwrap();
            let d = rule.default_values();
            assert!(lo[2].abs() < 1e-4, "{}: base at {}", rule.name, lo[2]);
            // height is the script's `boy` (metres, along z): proves Y-up -> Z-up and units
            if let Some(boy) = d.get("boy").map(|b| *b as f32) {
                assert!(
                    (hi[2] - boy).abs() < 0.05 * boy,
                    "{}: {} tall, boy {}",
                    rule.name,
                    hi[2],
                    boy
                );
            }
            // and footprint stays around the origin, within a few metres
            assert!(lo[0] > -20.0 && hi[0] < 20.0 && lo[1] > -20.0 && hi[1] < 20.0);
        }
    }

    #[test]
    fn glb_reader_applies_node_transforms_and_skips_lights() {
        // one triangle, a node moved 5 m along glTF x and turned 90° about glTF y, plus a light
        let pos: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 2.0, 0.0];
        let mut bin: Vec<u8> = pos.iter().flat_map(|v| v.to_le_bytes()).collect();
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let h = std::f64::consts::FRAC_1_SQRT_2;
        let doc = serde_json::json!({
            "asset": {"version": "2.0"},
            "scenes": [{"nodes": [0, 1]}],
            "nodes": [
                {"mesh": 0, "translation": [5.0, 0.0, 0.0], "rotation": [0.0, h, 0.0, h]},
                {"name": "sun", "extensions": {"KHR_lights_punctual": {"light": 0}}}
            ],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}],
            "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}],
            "bufferViews": [{"buffer": 0, "byteLength": 36}],
            "buffers": [{"byteLength": 36}]
        });
        let mut js = serde_json::to_vec(&doc).unwrap();
        while !js.len().is_multiple_of(4) {
            js.push(b' ');
        }
        let mut glb = b"glTF".to_vec();
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&((28 + js.len() + bin.len()) as u32).to_le_bytes());
        glb.extend_from_slice(&(js.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(&js);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"BIN\0");
        glb.extend_from_slice(&bin);
        let parts = read_glb(&glb).unwrap();
        assert_eq!(parts.len(), 1);
        let p = &parts[0].mesh.positions;
        // glTF (1,0,0) turned 90° about +y -> (0,0,-1), + (5,0,0) = (5,0,-1) -> Fl0wers (5, 1, 0)
        // glTF (0,2,0) stays up -> Fl0wers z = 2 (then lifted so the lowest point is 0)
        let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-5);
        assert!(p.iter().any(|v| near(*v, [5.0, 1.0, 0.0])), "{p:?}");
        assert!(p.iter().any(|v| near(*v, [5.0, 0.0, 2.0])), "{p:?}");
    }

    #[test]
    fn placing_sits_on_the_lowest_ground_and_faces_the_direction() {
        let props = Props {
            library: Library::builtin(),
            sculta: None,
            cache: std::env::temp_dir().join("fl0wers-props-test-none"),
            timeout: Duration::from_secs(1),
            statues: Default::default(),
        };
        // ground slopes up to the east: 0.1 m per metre
        let ground = |x: f64, _y: f64| 100.0 + 0.1 * x;
        let mut pl = Placer::new(&props, &ground);
        let t = tags(&[("shop", "kiosk"), ("direction", "E")]);
        assert!(pl.place(Spot {
            p: [10.0, 20.0],
            tags: &t,
            size: None,
            away: None,
            room: None,
            osm: "node/1".into()
        }));
        let t2 = tags(&[("amenity", "bench")]);
        assert!(!pl.place(Spot {
            p: [0.0, 0.0],
            tags: &t2,
            size: None,
            away: None,
            room: None,
            osm: "node/2".into()
        }));
        let (sets, rep) = pl.finish();
        assert_eq!(sets.len(), 1);
        let inst = &sets[0].instances[0];
        assert_eq!(inst.osm, "node/1");
        assert_eq!((inst.pos[0], inst.pos[1]), (10.0, 20.0));
        // lowest corner of a 2.6 m kiosk: about 1.3-1.5 m west of the centre
        assert!(
            inst.pos[2] < 101.0 - 0.1 && inst.pos[2] > 100.7,
            "{}",
            inst.pos[2]
        );
        // facing east: the model's front (-y) turned to +x
        let front = placed(
            &Mesh {
                positions: vec![[0.0, -1.0, 0.0]],
                normals: vec![[0.0, 0.0, 1.0]],
                indices: vec![],
            },
            inst,
        );
        let f = front.positions[0];
        assert!(
            (f[0] - 11.0).abs() < 1e-4 && (f[1] - 20.0).abs() < 1e-4,
            "{f:?}"
        );
        assert_eq!(rep.placed["bufe"], 1);
        assert_eq!(rep.ready, 1);
    }

    #[test]
    fn without_sculta_tr_other_sizes_use_the_ready_model_and_missing_ones_are_skipped() {
        let user = Library::parse(
            "[[prop]]\nmatch = { amenity = \"bench\" }\nscript = \"bank.sculta\"\n",
            "test",
            &|_: &str| Some(("b = box(1, 1, 1)".to_string(), None)),
        )
        .unwrap();
        let props = Props {
            library: Library::builtin().after(user),
            sculta: None,
            cache: std::env::temp_dir().join("fl0wers-props-test-none"),
            timeout: Duration::from_secs(1),
            statues: Default::default(),
        };
        let ground = |_: f64, _: f64| 0.0;
        let mut pl = Placer::new(&props, &ground);
        let big = tags(&[("amenity", "fountain"), ("diameter", "8")]);
        let bench = tags(&[("amenity", "bench")]);
        assert!(pl.place(Spot {
            p: [0.0, 0.0],
            tags: &big,
            size: None,
            away: None,
            room: None,
            osm: "node/1".into()
        }));
        assert!(!pl.place(Spot {
            p: [5.0, 0.0],
            tags: &bench,
            size: None,
            away: None,
            room: None,
            osm: "node/2".into()
        }));
        let (sets, rep) = pl.finish();
        assert_eq!(sets[0].name, "prop_cesme");
        assert_eq!(rep.ready_instead, 1);
        assert_eq!(rep.skipped["sculta-tr not found"], 1);
    }

    const SQUARE: &str = r#"<osm>
<node id="1" lat="39.92000" lon="32.85000"><tag k="amenity" v="fountain"/></node>
<node id="2" lat="39.92010" lon="32.85020"><tag k="tourism" v="artwork"/><tag k="artwork_type" v="statue"/><tag k="direction" v="W"/></node>
<node id="3" lat="39.91990" lon="32.85030"><tag k="shop" v="kiosk"/></node>
<node id="4" lat="39.91985" lon="32.84980"><tag k="amenity" v="bench"/></node>
<node id="10" lat="39.92020" lon="32.84970"/><node id="11" lat="39.92020" lon="32.84975"/>
<node id="12" lat="39.92025" lon="32.84975"/><node id="13" lat="39.92025" lon="32.84970"/>
<way id="100"><nd ref="10"/><nd ref="11"/><nd ref="12"/><nd ref="13"/><nd ref="10"/><tag k="man_made" v="tower"/><tag k="tower:type" v="clock"/><tag k="height" v="20"/></way>
<node id="20" lat="39.91970" lon="32.85050"/><node id="21" lat="39.91970" lon="32.85060"/>
<node id="22" lat="39.91978" lon="32.85060"/><node id="23" lat="39.91978" lon="32.85050"/>
<way id="101"><nd ref="20"/><nd ref="21"/><nd ref="22"/><nd ref="23"/><nd ref="20"/><tag k="building" v="yes"/></way>
<node id="30" lat="39.91960" lon="32.84950"/><node id="31" lat="39.92040" lon="32.85080"/>
<way id="102"><nd ref="30"/><nd ref="31"/><tag k="highway" v="footway"/></way>
</osm>"#;

    pub(crate) fn offline() -> Props {
        Props {
            library: Library::builtin(),
            sculta: None,
            cache: std::env::temp_dir().join("fl0wers-props-test-none"),
            timeout: Duration::from_secs(1),
            statues: Default::default(),
        }
    }

    #[test]
    fn props_do_not_overlap_and_landmarks_modelled_in_parts_are_not_drawn_twice() {
        // two fountains mapped a metre apart, and a clock tower whose outline the map also
        // models as a building part
        let xml = r#"<osm>
<node id="1" lat="39.9200" lon="32.8500"><tag k="amenity" v="fountain"/></node>
<node id="2" lat="39.92001" lon="32.85001"><tag k="amenity" v="fountain"/></node>
<node id="11" lat="39.9210" lon="32.8510"/><node id="12" lat="39.9210" lon="32.85105"/>
<node id="13" lat="39.92104" lon="32.85105"/><node id="14" lat="39.92104" lon="32.8510"/>
<way id="200"><nd ref="11"/><nd ref="12"/><nd ref="13"/><nd ref="14"/><nd ref="11"/><tag k="building:part" v="yes"/><tag k="height" v="18"/></way>
<node id="20" lat="39.92102" lon="32.851025"><tag k="historic" v="monument"/><tag k="name" v="Saat Kulesi"/></node>
<node id="30" lat="39.91960" lon="32.84950"/><node id="31" lat="39.92120" lon="32.85120"/>
<way id="102"><nd ref="30"/><nd ref="31"/><tag k="highway" v="footway"/></way>
</osm>"#;
        let opts = crate::BuildOptions {
            props: Some(Arc::new(offline())),
            ..Default::default()
        };
        let (scene, _) = crate::build_from_osm(xml, &opts).unwrap();
        let set = |n: &str| scene.props.iter().find(|s| s.rule == n);
        let f = &set("cesme").unwrap().instances;
        assert_eq!(f.len(), 2);
        let d = (f[0].pos[0] - f[1].pos[0]).hypot(f[0].pos[1] - f[1].pos[1]);
        assert!(d > 2.5, "fountains {d} m apart");
        // the clock tower is the map's own building part, not a second model on top of it
        assert!(set("saat_kulesi").is_none());
    }

    #[test]
    fn ground_cover_keeps_off_props() {
        // statues spread over open ground, a footway across so the area is drawn
        let mut xml = String::from(
            r#"<osm><node id="1" lat="39.9180" lon="32.8480"/><node id="2" lat="39.9220" lon="32.8530"/>
<way id="5"><nd ref="1"/><nd ref="2"/><tag k="highway" v="footway"/></way>"#,
        );
        for i in 0..6 {
            for j in 0..6 {
                xml += &format!(
                    r#"<node id="{}" lat="{}" lon="{}"><tag k="historic" v="memorial"/><tag k="memorial" v="statue"/></node>"#,
                    100 + i * 6 + j,
                    39.9183 + 0.0006 * i as f64,
                    32.8508 + 0.0007 * j as f64 - 0.0021,
                );
            }
        }
        xml += "</osm>";
        let opts = crate::BuildOptions {
            props: Some(Arc::new(offline())),
            ..Default::default()
        };
        let (scene, _) = crate::build_from_osm(&xml, &opts).unwrap();
        let fans: Vec<&crate::build::Part> = scene
            .parts
            .iter()
            .filter(|p| {
                ["ground_grass", "ground_dry_grass", "ground_rock"].contains(&p.name.as_str())
            })
            .collect();
        assert!(!fans.is_empty());
        let mut checked = 0;
        for set in &scene.props {
            for inst in &set.instances {
                let q = [inst.pos[0] as f32, inst.pos[1] as f32];
                for part in &fans {
                    let m = &part.mesh;
                    for t in m.indices.chunks(3) {
                        let p: Vec<[f32; 3]> = t.iter().map(|&i| m.positions[i as usize]).collect();
                        let side = |a: [f32; 3], b: [f32; 3]| {
                            (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0])
                        };
                        let s = [side(p[0], p[1]), side(p[1], p[2]), side(p[2], p[0])];
                        let inside = s.iter().all(|&v| v > 0.0) || s.iter().all(|&v| v < 0.0);
                        assert!(!inside, "cover under the {} at {q:?}", set.rule);
                    }
                }
                checked += 1;
            }
        }
        assert!(checked >= 20, "{checked} props");
    }

    #[test]
    fn a_square_gets_its_props_instead_of_the_simple_shapes() {
        let opts = crate::BuildOptions {
            props: Some(Arc::new(offline())),
            ..Default::default()
        };
        let (scene, st) = crate::build_from_osm(SQUARE, &opts).unwrap();
        let names: Vec<&str> = scene.props.iter().map(|s| s.rule.as_str()).collect();
        for want in ["cesme", "heykel", "bufe", "saat_kulesi"] {
            assert!(names.contains(&want), "{want}: {names:?}");
        }
        // the street-object pass no longer draws them, the bench is still its own
        assert!(!st.features.contains_key("fountains"), "{:?}", st.features);
        assert!(!st.features.contains_key("kiosks"), "{:?}", st.features);
        let rep = st.props.as_ref().unwrap();
        assert_eq!(rep.placed.values().sum::<usize>(), 4);
        // the fountain stands on its node: the scene centre is the mean of all nodes, so
        // compare with the projection the build used (node 1 relative to node 3)
        let at = |rule: &str| {
            scene
                .props
                .iter()
                .find(|s| s.rule == rule)
                .unwrap()
                .instances[0]
                .clone()
        };
        let (f, k) = (at("cesme"), at("bufe"));
        let dx = (32.85000 - 32.85030) * 111_195.0 * 39.92f64.to_radians().cos();
        let dy = (39.92000 - 39.91990) * 111_195.0;
        assert!(
            ((f.pos[0] - k.pos[0]) - dx).abs() < 0.5,
            "{} vs {dx}",
            f.pos[0] - k.pos[0]
        );
        assert!(
            ((f.pos[1] - k.pos[1]) - dy).abs() < 0.5,
            "{} vs {dy}",
            f.pos[1] - k.pos[1]
        );
        assert_eq!(f.osm, "node/1");
        assert_eq!(at("saat_kulesi").osm, "way/100");
        // flat ground: every base at z = 0
        assert!(scene
            .props
            .iter()
            .flat_map(|s| &s.instances)
            .all(|i| i.pos[2].abs() < 1e-9));
        // the statue faces west (direction=W): its front (-y) turned to -x
        assert!((at("heykel").yaw - (180.0f64 - 270.0).to_radians()).abs() < 1e-9);
        // without props the fountain is drawn the old way
        let (_, st2) = crate::build_from_osm(SQUARE, &Default::default()).unwrap();
        assert!(st2.features.contains_key("fountains"));
        assert!(st2.props.is_none());
    }

    #[test]
    fn glb_writes_one_mesh_per_model_and_one_node_per_copy() {
        let opts = crate::BuildOptions {
            props: Some(Arc::new(offline())),
            ..Default::default()
        };
        let (mut scene, _) = crate::build_from_osm(SQUARE, &opts).unwrap();
        // a second fountain with the same size: same model, another instance
        let mut extra = scene
            .props
            .iter()
            .find(|s| s.rule == "cesme")
            .unwrap()
            .instances[0]
            .clone();
        extra.pos[0] += 12.0;
        extra.yaw = 0.7;
        extra.osm = "node/99".into();
        scene
            .props
            .iter_mut()
            .find(|s| s.rule == "cesme")
            .unwrap()
            .instances
            .push(extra);
        let bytes = crate::glb::write(&scene);
        let n = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
        let doc: Value = serde_json::from_slice(&bytes[20..20 + n]).unwrap();
        let mesh_of = |name: &str| {
            doc["meshes"]
                .as_array()
                .unwrap()
                .iter()
                .position(|m| m["name"] == name)
                .unwrap()
        };
        let m = mesh_of("prop_cesme");
        let users: Vec<&Value> = doc["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|nd| nd["mesh"].as_u64() == Some(m as u64))
            .collect();
        assert_eq!(users.len(), 2, "one mesh, two instances");
        assert_eq!(
            doc["meshes"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|x| x["name"] == "prop_cesme")
                .count(),
            1
        );
        // the model's own materials come through (its marble/stone/water names)
        assert!(doc["materials"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["name"] == "prop_su"));
        // read back with node transforms applied: same places as the instances
        let only_props = crate::build::Scene {
            props: scene.props.clone(),
            ..Default::default()
        };
        let back = read_glb(&crate::glb::write(&only_props)).unwrap();
        let mut got: Vec<[f32; 3]> = back.iter().flat_map(|p| p.mesh.positions.clone()).collect();
        let mut want: Vec<[f32; 3]> = only_props
            .props
            .iter()
            .flat_map(|s| s.expanded())
            .flat_map(|(_, m)| m.positions)
            .collect();
        let key = |v: &[f32; 3]| {
            (
                ((v[0] * 100.0).round() as i64),
                ((v[1] * 100.0).round() as i64),
                ((v[2] * 100.0).round() as i64),
            )
        };
        got.sort_by_key(key);
        want.sort_by_key(key);
        assert_eq!(got.len(), want.len());
        for (a, b) in got.iter().zip(&want) {
            assert!((0..3).all(|k| (a[k] - b[k]).abs() < 2e-3), "{a:?} vs {b:?}");
        }
    }

    /// Runs only where Sculta-TR is installed (FL0WERS_SCULTA_TR or `sculta` on PATH).
    #[test]
    fn with_sculta_tr_models_are_made_once_and_cached() {
        let Some(sculta) = find_sculta(None) else {
            eprintln!("skipped: sculta-tr (sculta) not found");
            return;
        };
        let cache = std::env::temp_dir().join(format!("fl0wers-props-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&cache);
        let props = Props {
            library: Library::builtin(),
            sculta: Some(sculta),
            cache: cache.clone(),
            timeout: Duration::from_secs(20),
            statues: Default::default(),
        };
        let rule = props
            .library
            .rule_for(&tags(&[("amenity", "fountain")]))
            .unwrap();
        let v = rule.values(&tags(&[("diameter", "6")]), None);
        let (parts, origin) = props.model(rule, &v).unwrap();
        assert_eq!(origin, Origin::Made);
        let (_, hi) = PropSet {
            name: String::new(),
            rule: String::new(),
            parts,
            instances: vec![],
        }
        .bounds()
        .unwrap();
        assert!(
            (hi[0] - 3.0).abs() < 0.05,
            "6 m wide basin, got half-width {}",
            hi[0]
        );
        let file = cache.join(format!("cesme_{}.glb", cache_key(&rule.source.text, &v)));
        assert!(file.is_file());
        let (_, origin) = props.model(rule, &v).unwrap();
        assert_eq!(origin, Origin::Cached);
        let _ = std::fs::remove_dir_all(&cache);
    }
}
