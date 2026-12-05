//! Building styles as data, and the decision which style each building gets.
//!
//! A style pack is a small JSON file (see `styles/*.json`): bay rhythm, window shape and
//! size, window rows (for halls without storeys), what the ground floor holds, and the
//! balcony rule. New styles need no code: pass more packs with `--style-pack`.
//!
//! [`detect`] picks a style for one building from what the map says and records how sure
//! it is and why. Below [`MIN_CONFIDENCE`] the building is drawn with the `plain` style:
//! a wrong detail (balconies on a mosque, shop windows on a house) looks worse than a
//! missing one.

use crate::osm::Tags;
use serde_json::Value;
use std::collections::BTreeMap;

/// Below this confidence a building is drawn plain.
pub const MIN_CONFIDENCE: f32 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Rect,
    RoundArch,
    PointedArch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    /// A door with a canopy in the middle bay of the main wall.
    Entrance,
    /// Shop windows across the whole ground floor.
    Shopfront,
    /// An arched portal in a stone frame in the middle bay of the main wall.
    Portal,
    /// Windows like the floors above.
    Windows,
}

/// A row of windows at fixed heights above the wall's foot (halls without storeys).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub z0: f64,
    pub z1: f64,
    /// Window width as a fraction of the bay, kept within `min_width..max_width` metres.
    pub width: f64,
    pub min_width: f64,
    pub max_width: f64,
    /// Only on walls at least this tall.
    pub min_wall: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub id: String,
    pub name: String,
    pub aliases: Vec<String>,
    pub about: String,
    pub bay_min: f64,
    pub bay_max: f64,
    pub margin: f64,
    pub shape: Shape,
    pub win_width: f64,
    pub win_min: f64,
    pub win_max: f64,
    /// Window sill and head above each storey's floor.
    pub sill: f64,
    pub head: f64,
    pub sills: bool,
    /// Empty: a window row on every storey. Otherwise these rows only (a hall).
    pub rows: Vec<Row>,
    pub ground: Ground,
    pub balcony_chance: f64,
    pub balcony_min_storeys: f64,
    pub balcony_depth: f64,
}

fn num(v: &Value, k: &str, d: f64) -> f64 {
    v.get(k).and_then(|x| x.as_f64()).unwrap_or(d)
}

impl Style {
    pub fn parse(v: &Value) -> Result<Style, String> {
        let id = v
            .get("id")
            .and_then(|x| x.as_str())
            .ok_or("style pack needs an \"id\"")?
            .to_string();
        if id.is_empty()
            || !id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            return Err(format!(
                "style id '{id}': use lowercase letters, digits and '_'"
            ));
        }
        let e = |m: &str| format!("style '{id}': {m}");
        let null = Value::Null;
        let bays = v.get("bays").unwrap_or(&null);
        let win = v.get("windows").unwrap_or(&null);
        let bal = v.get("balconies").unwrap_or(&null);
        let shape = match win.get("shape").and_then(|x| x.as_str()).unwrap_or("rect") {
            "rect" => Shape::Rect,
            "round_arch" => Shape::RoundArch,
            "pointed_arch" => Shape::PointedArch,
            s => {
                return Err(e(&format!(
                    "windows.shape '{s}' (rect, round_arch, pointed_arch)"
                )))
            }
        };
        let ground = match v
            .get("ground")
            .and_then(|x| x.as_str())
            .unwrap_or("entrance")
        {
            "entrance" => Ground::Entrance,
            "shopfront" => Ground::Shopfront,
            "portal" => Ground::Portal,
            "windows" => Ground::Windows,
            s => {
                return Err(e(&format!(
                    "ground '{s}' (entrance, shopfront, portal, windows)"
                )))
            }
        };
        let mut rows = Vec::new();
        for r in v
            .get("rows")
            .and_then(|x| x.as_array())
            .into_iter()
            .flatten()
        {
            let row = Row {
                z0: num(r, "z0", 1.0),
                z1: num(r, "z1", 3.0),
                width: num(r, "width", 0.5),
                min_width: num(r, "min_width", 0.6),
                max_width: num(r, "max_width", 1.4),
                min_wall: num(r, "min_wall", 0.0),
            };
            if row.z1 - row.z0 < 0.4 || row.min_width > row.max_width {
                return Err(e(
                    "a window row needs z1 > z0 + 0.4 and min_width <= max_width",
                ));
            }
            rows.push(row);
        }
        let s = Style {
            name: v
                .get("name")
                .and_then(|x| x.as_str())
                .unwrap_or(&id)
                .to_string(),
            aliases: v
                .get("aliases")
                .and_then(|x| x.as_array())
                .into_iter()
                .flatten()
                .filter_map(|a| a.as_str().map(|s| s.to_ascii_lowercase()))
                .collect(),
            about: v
                .get("about")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            bay_min: num(bays, "min", 2.6),
            bay_max: num(bays, "max", 3.5),
            margin: num(bays, "margin", 0.9),
            shape,
            win_width: num(win, "width", 0.6),
            win_min: num(win, "min_width", 0.8),
            win_max: num(win, "max_width", 1.4),
            sill: num(win, "sill", 0.9),
            head: num(win, "head", 2.3),
            sills: win.get("sills").and_then(|x| x.as_bool()).unwrap_or(true),
            rows,
            ground,
            balcony_chance: num(bal, "chance", 0.0).clamp(0.0, 1.0),
            balcony_min_storeys: num(bal, "min_storeys", 2.0),
            balcony_depth: num(bal, "depth", 1.2).clamp(0.4, 2.5),
            id: id.clone(),
        };
        if !(1.2..=12.0).contains(&s.bay_min) || s.bay_max < s.bay_min || s.bay_max > 12.0 {
            return Err(e("bays: need 1.2 <= min <= max <= 12 metres"));
        }
        if s.head <= s.sill + 0.4 || s.win_min > s.win_max {
            return Err(e(
                "windows: need head > sill + 0.4 and min_width <= max_width",
            ));
        }
        Ok(s)
    }
}

/// The styles a build can use, by id.
#[derive(Debug, Clone)]
pub struct StyleSet {
    pub styles: BTreeMap<String, Style>,
}

const BUILTIN: [&str; 6] = [
    include_str!("../styles/apartment.json"),
    include_str!("../styles/house.json"),
    include_str!("../styles/shop_apartment.json"),
    include_str!("../styles/generic.json"),
    include_str!("../styles/plain.json"),
    include_str!("../styles/mosque.json"),
];

impl Default for StyleSet {
    fn default() -> Self {
        let mut s = StyleSet {
            styles: BTreeMap::new(),
        };
        for text in BUILTIN {
            s.add_json(text).expect("built-in style packs are valid");
        }
        s
    }
}

impl StyleSet {
    /// Add (or replace, by id) the styles in a pack file: one style object or a list of them.
    pub fn add_json(&mut self, text: &str) -> Result<Vec<String>, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("style pack JSON: {e}"))?;
        let list = match v {
            Value::Array(a) => a,
            o => vec![o],
        };
        let mut ids = Vec::new();
        for item in &list {
            let s = Style::parse(item)?;
            ids.push(s.id.clone());
            self.styles.insert(s.id.clone(), s);
        }
        Ok(ids)
    }

    pub fn get(&self, id: &str) -> &Style {
        self.styles
            .get(id)
            .or_else(|| self.styles.get("plain"))
            .expect("the plain style is always present")
    }

    /// A style named by id or alias (case-insensitive).
    pub fn find(&self, name: &str) -> Option<&Style> {
        let n = name.trim().to_ascii_lowercase();
        self.styles
            .get(&n)
            .or_else(|| self.styles.values().find(|s| s.aliases.contains(&n)))
    }
}

/// What is known about one building when its style is chosen.
pub struct Facts<'a> {
    pub tags: &'a Tags,
    /// A place of worship, or a part inside one.
    pub worship: bool,
    /// Storeys, and whether they come from the map or photos (not the default).
    pub levels: f64,
    pub levels_known: bool,
}

/// The style chosen for one building, how sure, and why.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub style: String,
    pub confidence: f32,
    pub reason: String,
}

fn choice(style: &str, confidence: f32, reason: impl Into<String>) -> Choice {
    Choice {
        style: style.into(),
        confidence,
        reason: reason.into(),
    }
}

/// Choose a style for a building that gets facades.
pub fn detect(set: &StyleSet, f: &Facts) -> Choice {
    let t = f.tags;
    let get = |k: &str| t.get(k).map(|s| s.as_str());
    let b = get("building").or(get("building:part")).unwrap_or("yes");
    // 1. places of worship (before the style tag: an Ottoman mosque is not an Ottoman house)
    if f.worship {
        let what = get("religion")
            .map(|r| format!("place of worship (religion={r})"))
            .unwrap_or_else(|| "place of worship".into());
        return choice("mosque", 0.85, what);
    }
    // 2. said outright in the map
    if let Some(a) = get("building:architecture") {
        if let Some(s) = set.find(a) {
            return choice(&s.id, 0.95, format!("building:architecture={a}"));
        }
    }
    // 3. shops
    let shop = t.contains_key("shop")
        || matches!(b, "retail" | "commercial" | "supermarket")
        || matches!(
            get("amenity"),
            Some("restaurant" | "cafe" | "bank" | "pharmacy" | "fast_food" | "bar" | "pub")
        );
    if shop {
        return choice(
            "shop_apartment",
            0.8,
            "shop or shop-like amenity in the map",
        );
    }
    // 4. historic buildings: no style pack for them yet, so stay plain rather than modern
    let old = get("start_date")
        .and_then(|d| d.trim_start_matches('~').get(..4))
        .and_then(|y| y.parse::<i32>().ok())
        .filter(|y| *y < 1940);
    if t.contains_key("historic") || t.contains_key("heritage") || old.is_some() {
        let why = match old {
            Some(y) => format!("built {y}: historic, drawn plain until its style is known"),
            None => "historic or heritage building: drawn plain until its style is known".into(),
        };
        return choice("plain", 0.6, why);
    }
    // 5. by building type and size
    match b {
        "apartments" | "residential" | "dormitory" if f.levels >= 3.0 => choice(
            "apartment",
            0.85,
            format!("building={b}, {:.0} storeys", f.levels),
        ),
        "house" | "detached" | "semidetached_house" | "terrace" | "bungalow" | "villa" | "farm" => {
            choice("house", 0.8, format!("building={b}"))
        }
        "apartments" | "residential" | "dormitory" => {
            choice("house", 0.6, format!("building={b}, under 3 storeys"))
        }
        "yes" if f.levels_known && f.levels >= 3.0 => choice(
            "apartment",
            0.6,
            format!("type not mapped; {:.0} storeys in the map", f.levels),
        ),
        "yes" => choice(
            "plain",
            0.3,
            if f.levels_known {
                "type not mapped, low building"
            } else {
                "neither type nor height in the map"
            },
        ),
        other => choice(
            "generic",
            0.6,
            format!("building={other}: no style pack for this type yet"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(kv: &[(&str, &str)]) -> Tags {
        kv.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn builtins_parse_and_resolve_aliases() {
        let s = StyleSet::default();
        assert_eq!(s.styles.len(), 6);
        assert_eq!(s.find("Islamic").unwrap().id, "mosque");
        assert_eq!(s.get("nope").id, "plain");
        assert_eq!(s.get("mosque").rows.len(), 2);
    }

    #[test]
    fn detects_with_reasons() {
        let s = StyleSet::default();
        let d = |kv: &[(&str, &str)], worship: bool, levels: f64, known: bool| {
            let t = tags(kv);
            detect(
                &s,
                &Facts {
                    tags: &t,
                    worship,
                    levels,
                    levels_known: known,
                },
            )
        };
        assert_eq!(d(&[("building", "yes")], true, 2.0, false).style, "mosque");
        assert_eq!(
            d(&[("building", "apartments")], false, 6.0, true).style,
            "apartment"
        );
        assert_eq!(
            d(&[("building", "yes"), ("shop", "bakery")], false, 4.0, true).style,
            "shop_apartment"
        );
        let unknown = d(&[("building", "yes")], false, 3.0, false);
        assert_eq!(unknown.style, "plain");
        assert!(unknown.confidence < MIN_CONFIDENCE && !unknown.reason.is_empty());
        assert_eq!(
            d(
                &[("building", "house"), ("historic", "building")],
                false,
                2.0,
                true
            )
            .style,
            "plain"
        );
        assert_eq!(
            d(
                &[("building", "yes"), ("start_date", "1890")],
                false,
                5.0,
                true
            )
            .style,
            "plain"
        );
        assert_eq!(
            d(
                &[("building", "yes"), ("building:architecture", "islamic")],
                false,
                2.0,
                false
            )
            .style,
            "mosque"
        );
    }

    #[test]
    fn packs_can_be_added_and_are_checked() {
        let mut s = StyleSet::default();
        let ids = s
            .add_json(r#"[{"id":"loggia_block","bays":{"min":3,"max":3},"windows":{"shape":"round_arch"},"balconies":{"chance":1}}]"#)
            .unwrap();
        assert_eq!(ids, ["loggia_block"]);
        assert_eq!(s.get("loggia_block").shape, Shape::RoundArch);
        assert!(s.add_json(r#"{"id":"Bad Name"}"#).is_err());
        assert!(s
            .add_json(r#"{"id":"x","windows":{"shape":"star"}}"#)
            .is_err());
        assert!(s
            .add_json(r#"{"id":"y","bays":{"min":5,"max":2}}"#)
            .is_err());
    }
}
