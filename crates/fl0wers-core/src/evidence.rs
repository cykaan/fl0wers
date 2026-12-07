// SPDX-License-Identifier: AGPL-3.0-or-later
//! Facade evidence observed in street-level photos (e.g. Mapillary), produced by an
//! external detection step and read here as JSON:
//!
//! ```json
//! { "source": "...",
//!   "facades": [ { "way": "1520153309", "a": [lat, lon], "b": [lat, lon],
//!                  "storeys": [ { "z": 6.7, "u": [0.1, 0.2] } ],
//!                  "win_w": 1.1, "win_h": 1.5, "shopfront": true, "photographer": "name" } ],
//!   "buildings": { "1520153309": { "levels_from_photo": 4 } } }
//! ```
//!
//! `u` are window centres as fractions along the wall from `a` to `b`; `z` is the
//! window centre height in metres above ground.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone)]
pub struct PhotoFacade {
    pub way: i64,
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub storeys: Vec<(f64, Vec<f64>)>,
    pub win_w: f64,
    pub win_h: f64,
    pub shopfront: bool,
    /// Positions are true positions along the wall (wall plane measured from several
    /// photos that agree), not just a count and spacing to centre on the wall.
    pub anchored: bool,
    /// Mapillary image id and photographer, for the credit line.
    pub pano: Option<String>,
    pub photographer: Option<String>,
    pub balconies: Vec<PhotoBalcony>,
    pub relief: Vec<PhotoRelief>,
}

/// A part of the facade standing out from the main wall plane (depth > 0: bay window,
/// projecting entrance block) or set back from it (depth < 0), measured from photo points.
/// `u0..u1` are fractions along the photo wall, `z0..z1` metres above ground.
#[derive(Debug, Clone, PartialEq)]
pub struct PhotoRelief {
    pub u0: f64,
    pub u1: f64,
    pub z0: f64,
    pub z1: f64,
    pub depth: f64,
}

/// A balcony seen in photos: centre `u` (fraction along the photo wall), floor height,
/// width and depth in metres, and whether it is glazed in ("cam balkon").
#[derive(Debug, Clone, PartialEq)]
pub struct PhotoBalcony {
    pub u: f64,
    pub z: f64,
    pub w: f64,
    pub depth: f64,
    pub glazed: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Evidence {
    pub facades: Vec<PhotoFacade>,
    pub levels: BTreeMap<i64, f64>,
    pub source: String,
    pub photographers: BTreeSet<String>,
    /// Walls the photo step itself rated tier C (low confidence): left to the style pack.
    pub low_confidence: usize,
}

fn id_of(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

fn pair(v: &Value) -> Option<[f64; 2]> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
}

/// Parse evidence JSON. Malformed entries are skipped, not fatal.
pub fn parse(text: &str) -> Result<Evidence, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("evidence JSON: {e}"))?;
    let mut ev = Evidence {
        source: v
            .get("source")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_string(),
        ..Default::default()
    };
    for f in v
        .get("facades")
        .and_then(|f| f.as_array())
        .into_iter()
        .flatten()
    {
        // the photo step rates each wall A/B/C; C walls are not trusted over the style pack
        if f.get("tier").and_then(|t| t.as_str()) == Some("C") {
            ev.low_confidence += 1;
            continue;
        }
        let (Some(way), Some(a), Some(b)) = (
            f.get("way").and_then(id_of),
            f.get("a").and_then(pair),
            f.get("b").and_then(pair),
        ) else {
            continue;
        };
        let storeys: Vec<(f64, Vec<f64>)> = f
            .get("storeys")
            .and_then(|s| s.as_array())
            .into_iter()
            .flatten()
            .filter_map(|s| {
                let z = s.get("z")?.as_f64()?;
                let u: Vec<f64> = s
                    .get("u")?
                    .as_array()?
                    .iter()
                    .filter_map(|x| x.as_f64())
                    .filter(|x| (0.0..=1.0).contains(x))
                    .collect();
                Some((z, u))
            })
            .filter(|(_, u)| !u.is_empty())
            .collect();
        let balconies: Vec<PhotoBalcony> = f
            .get("balconies")
            .and_then(|s| s.as_array())
            .into_iter()
            .flatten()
            .filter_map(|b| {
                Some(PhotoBalcony {
                    u: b.get("u")?.as_f64().filter(|u| (0.0..=1.0).contains(u))?,
                    z: b.get("z")?.as_f64().filter(|z| *z >= 1.5)?,
                    w: b.get("w")
                        .and_then(|x| x.as_f64())
                        .unwrap_or(2.4)
                        .clamp(0.8, 8.0),
                    depth: b
                        .get("depth")
                        .and_then(|x| x.as_f64())
                        .unwrap_or(1.2)
                        .clamp(0.4, 2.5),
                    glazed: b.get("glazed").and_then(|x| x.as_bool()).unwrap_or(false),
                })
            })
            .collect();
        let relief: Vec<PhotoRelief> = f
            .get("relief")
            .and_then(|s| s.as_array())
            .into_iter()
            .flatten()
            .filter_map(|r| {
                let g = |k: &str| r.get(k).and_then(|x| x.as_f64());
                let (u0, u1, z0, z1, depth) =
                    (g("u0")?, g("u1")?, g("z0")?.max(0.0), g("z1")?, g("depth")?);
                (u0 >= 0.0
                    && u1 <= 1.0
                    && u1 > u0
                    && z1 > z0 + 0.5
                    && depth.abs() >= 0.2
                    && depth.abs() <= 4.0)
                    .then_some(PhotoRelief {
                        u0,
                        u1,
                        z0,
                        z1,
                        depth,
                    })
            })
            .collect();
        if storeys.is_empty() && balconies.is_empty() && relief.is_empty() {
            continue;
        }
        if let Some(p) = f.get("photographer").and_then(|p| p.as_str()) {
            ev.photographers.insert(p.to_string());
        }
        ev.facades.push(PhotoFacade {
            way,
            a,
            b,
            storeys,
            win_w: f.get("win_w").and_then(|x| x.as_f64()).unwrap_or(1.2),
            win_h: f.get("win_h").and_then(|x| x.as_f64()).unwrap_or(1.5),
            shopfront: f
                .get("shopfront")
                .and_then(|x| x.as_bool())
                .unwrap_or(false),
            anchored: f.get("anchored").and_then(|x| x.as_bool()).unwrap_or(false),
            pano: f.get("pano").and_then(|x| match x {
                Value::String(s) => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            }),
            photographer: f
                .get("photographer")
                .and_then(|x| x.as_str())
                .map(String::from),
            balconies,
            relief,
        });
    }
    if let Some(bm) = v.get("buildings").and_then(|b| b.as_object()) {
        for (k, b) in bm {
            if let (Ok(id), Some(l)) = (
                k.parse::<i64>(),
                b.get("levels_from_photo").and_then(|x| x.as_f64()),
            ) {
                if l >= 1.0 {
                    ev.levels.insert(id, l);
                }
            }
        }
    }
    Ok(ev)
}

/// Building heights from another dataset (e.g. satellite-derived), by OSM way id:
/// `{"source": "...", "buildings": {"<way id>": <metres>, ...}}`. Used only where the map
/// itself gives neither `height` nor `building:levels`.
#[derive(Debug, Clone, Default)]
pub struct Heights {
    pub source: String,
    pub by_way: BTreeMap<i64, f64>,
    /// The data licence as the file states it ("licence" field).
    pub licence: String,
}

impl Heights {
    /// The licence forbids commercial use (CC BY-NC and the like): such data must be asked
    /// for explicitly and is marked in the exported level.
    pub fn noncommercial(&self) -> bool {
        let l = self
            .licence
            .to_ascii_lowercase()
            .replace(['-', '_', ' '], "");
        l.contains("bync") || l.contains("noncommercial")
    }
}

impl Evidence {
    /// Credit lines in the form Mapillary asks for, one per photo used.
    pub fn credits(&self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        self.facades
            .iter()
            .filter_map(|f| {
                let id = f.pano.as_ref()?;
                seen.insert(id.clone()).then(|| {
                    let who = f.photographer.as_deref().unwrap_or("unknown");
                    format!(
                        "Street-level image {id} [https://www.mapillary.com/app/?pKey={id}] by {who} [https://www.mapillary.com/app/user/{who}], licensed under CC-BY-SA"
                    )
                })
            })
            .collect()
    }
}

pub fn parse_heights(text: &str) -> Result<Heights, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("heights JSON: {e}"))?;
    let mut h = Heights {
        source: v
            .get("source")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_string(),
        licence: v
            .get("licence")
            .or_else(|| v.get("license"))
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_string(),
        ..Default::default()
    };
    let b = v
        .get("buildings")
        .and_then(|b| b.as_object())
        .ok_or("heights JSON needs a \"buildings\" object")?;
    for (k, x) in b {
        if let (Ok(id), Some(m)) = (k.parse::<i64>(), x.as_f64()) {
            if (2.0..=600.0).contains(&m) {
                h.by_way.insert(id, m);
            }
        }
    }
    Ok(h)
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_minimal_file() {
        let ev = super::parse(
            r#"{"source":"test","facades":[{"way":"7","a":[38.0,38.0],"b":[38.0,38.001],
            "storeys":[{"z":5.0,"u":[0.2,0.5,1.7]}],"shopfront":true,"photographer":"x"}],
            "buildings":{"7":{"levels_from_photo":4}}}"#,
        )
        .unwrap();
        assert_eq!(ev.facades.len(), 1);
        assert_eq!(ev.facades[0].storeys[0].1, vec![0.2, 0.5]); // 1.7 dropped
        assert_eq!(ev.levels.get(&7), Some(&4.0));
        assert!(ev.photographers.contains("x"));
    }

    #[test]
    fn noncommercial_heights_are_recognised() {
        let h = super::parse_heights(
            r#"{"source":"GBA","licence":"CC BY-NC 4.0","buildings":{"5":12.0}}"#,
        )
        .unwrap();
        assert!(h.noncommercial());
        let h =
            super::parse_heights(r#"{"source":"x","licence":"CC BY 4.0","buildings":{}}"#).unwrap();
        assert!(!h.noncommercial());
    }

    #[test]
    fn low_tier_walls_fall_back_to_the_style() {
        let ev = super::parse(
            r#"{"facades":[{"way":7,"a":[38.0,38.0],"b":[38.0,38.001],"tier":"C","confidence":0.1,
            "storeys":[{"z":5.0,"u":[0.2,0.5]}]},{"way":8,"a":[38.0,38.0],"b":[38.0,38.001],"tier":"B",
            "storeys":[{"z":5.0,"u":[0.2,0.5]}]}]}"#,
        )
        .unwrap();
        assert_eq!(ev.facades.len(), 1);
        assert_eq!(ev.facades[0].way, 8);
        assert_eq!(ev.low_confidence, 1);
    }
}
