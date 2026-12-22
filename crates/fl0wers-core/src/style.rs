// SPDX-License-Identifier: MIT OR Apache-2.0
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
    /// Big roller doors in every other bay of the main wall (workshops, warehouses).
    Loading,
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
    /// Two narrow panes per bay instead of one.
    pub paired: bool,
    /// Unglazed openings (car park decks): the windows are dark voids, without frames.
    pub open_bays: bool,
    /// Ground-floor windows (sill, head, width) when they differ from the floors above.
    pub ground_windows: Option<(f64, f64, f64)>,
    /// Upper storeys project over the street (cumba / jetty): depth in metres, first storey
    /// that projects, and whether every open wall projects (else the main wall only).
    pub jetty: Option<Jetty>,
    /// Roof shape used when the map has none (None = the general guess), and eaves overhang.
    pub roof: Option<String>,
    pub eaves: f64,
    /// Wall colours to pick from (per building) when the map gives none.
    pub palette: Vec<[f32; 3]>,
    /// Small domes in rows on a flat roof (spacing, radius), as on medreses and hans.
    pub roof_domes: Option<(f64, f64)>,
    /// Arched openings on courtyard walls (an arcade).
    pub courtyard_arcade: bool,
    /// Sawtooth (north-light) roof on large flat roofs: tooth spacing, tooth height, and the
    /// smallest footprint (m²) that gets one.
    pub sawtooth: Option<(f64, f64, f64)>,
    /// Where the style belongs: ISO country codes, empty = anywhere.
    pub regions: Vec<String>,
    /// Storey height (floor to floor) when it differs from the build's default.
    pub storey: Option<f64>,
    /// Storeys to assume when the map gives no height.
    pub default_storeys: Option<f64>,
    /// Per-storey bay patterns ("pencere kapı pencere"), optionally per facade side.
    pub floors: Vec<FloorRule>,
    /// Overrides for the street front, the back and the sides (resolved per building).
    pub side_styles: Vec<(Side, Style)>,
    /// The pack as written (keys translated to English), for per-building resolution.
    pub raw: Value,
    /// The pack has weighted choices or map-tag values to settle per building.
    pub dynamic: bool,
}

/// Which way a wall faces relative to the street.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Front,
    Back,
    Side,
}

/// What goes in one bay of one storey.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bay {
    Window,
    Paired,
    Door,
    Shop,
    Balcony,
    Blank,
}

/// Which storeys a floor rule covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Floors {
    Exactly(usize),
    Range(usize, usize),
    From(usize),
    Last,
    All,
}

impl Floors {
    pub fn covers(self, f: usize, storeys: usize) -> bool {
        match self {
            Floors::Exactly(k) => f == k,
            Floors::Range(a, b) => f >= a && f <= b,
            Floors::From(a) => f >= a,
            Floors::Last => f + 1 == storeys,
            Floors::All => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FloorRule {
    pub floors: Floors,
    /// None: every side.
    pub side: Option<Side>,
    pub pattern: Vec<Bay>,
    /// true: the pattern repeats along the wall; false: it is centred and its end bays
    /// stretch to fill (so "window door window" keeps the door in the middle).
    pub repeat: bool,
}

impl FloorRule {
    /// The bay at position k of n.
    pub fn bay(&self, k: usize, n: usize) -> Bay {
        let p = &self.pattern;
        if p.is_empty() {
            return Bay::Window;
        }
        if self.repeat {
            return p[k % p.len()];
        }
        let m = p.len();
        if n <= m {
            // centred slice of the pattern
            let off = (m - n) / 2;
            return p[off + k];
        }
        // the middle of the pattern stays in the middle; the end tokens fill outward
        let half = m / 2;
        let mid = n / 2;
        let rel = k as i64 - mid as i64 + half as i64;
        if rel < 0 {
            p[0]
        } else if rel as usize >= m {
            p[m - 1]
        } else {
            p[rel as usize]
        }
    }
}

/// Fold Turkish letters to ASCII and lowercase (so keys and words may be written either way).
fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'ı' | 'İ' => 'i',
            'ş' => 's',
            'ğ' => 'g',
            'ü' => 'u',
            'ö' => 'o',
            'ç' => 'c',
            'â' => 'a',
            'î' => 'i',
            'û' => 'u',
            c => c,
        })
        .collect()
}

/// Turkish (and alternative) key names of a style pack, mapped to the English ones.
fn key_en(k: &str) -> String {
    let f = fold(k);
    let e = match f.as_str() {
        "kimlik" | "kod" => "id",
        "ad" | "isim" => "name",
        "takma_adlar" | "diger_adlar" => "aliases",
        "aciklama" => "about",
        "bolgeler" | "ulkeler" => "regions",
        "kat_yuksekligi" => "storey_height",
        "varsayilan_kat" | "kat_sayisi" => "default_storeys",
        "araliklar" | "bolmeler" | "akslar" => "bays",
        "en_az" => "min",
        "en_cok" => "max",
        "kenar" | "kenar_payi" => "margin",
        "pencereler" | "pencere" => "windows",
        "bicim" | "sekil" => "shape",
        "genislik" => "width",
        "en_dar" => "min_width",
        "en_genis" => "max_width",
        "alt" | "denizlik_yuksekligi" => "sill",
        "ust" | "lento" => "head",
        "denizlik" | "denizlikler" => "sills",
        "cift" | "ikili" => "paired",
        "acik" | "camsiz" => "open",
        "zemin_pencereleri" => "ground_windows",
        "siralar" | "pencere_siralari" => "rows",
        "zemin" | "zemin_kat" => "ground",
        "balkonlar" | "balkon" => "balconies",
        "olasilik" | "sans" => "chance",
        "en_az_kat" => "min_storeys",
        "derinlik" => "depth",
        "cumba" | "cikma" => "jetty",
        "kattan" | "hangi_kattan" => "from_storey",
        "duvarlar" => "walls",
        "cati" => "roof",
        "sacak" | "sacak_tasmasi" => "eaves",
        "testere_cati" | "seddeli_cati" => "sawtooth",
        "aralik" => "spacing",
        "yukseklik" => "height",
        "en_az_alan" => "min_area",
        "cati_kubbeleri" | "kubbeler" => "roof_domes",
        "yaricap" => "radius",
        "avlu" => "courtyard",
        "renkler" | "boyalar" => "palette",
        "katlar" => "floors",
        "dizilim" => "pattern",
        "tekrar" => "repeat",
        "cephe" => "side",
        "cepheler" => "sides",
        "on" | "on_cephe" | "sokak" => "front",
        "arka" | "arka_cephe" => "back",
        "yan" | "yanlar" | "yan_cephe" => "side_walls",
        other => return other.to_string(),
    };
    e.to_string()
}

/// Turkish words for the fixed values, mapped to the English ones.
fn word_en(v: &str) -> Option<&'static str> {
    Some(match fold(v).as_str() {
        "dikdortgen" | "kare" => "rect",
        "yuvarlak_kemer" | "kemer" => "round_arch",
        "sivri_kemer" => "pointed_arch",
        "giris" | "kapi" => "entrance",
        "dukkan" | "vitrin" | "dukkanlar" => "shopfront",
        "tackapi" | "anitsal_kapi" | "portal" => "portal",
        "pencereler" | "pencere" => "windows",
        "yukleme" | "kepenk" => "loading",
        "duz" => "flat",
        "besik" | "semer" => "gabled",
        "kirma" => "hipped",
        "piramit" | "kulah" => "pyramidal",
        "tek_egimli" | "tek_egim" => "skillion",
        "kubbe" => "dome",
        "sogan" | "sogan_kubbe" => "onion",
        "ana" | "ana_duvar" => "main",
        "tum_acik" | "butun_acik" => "all_open",
        "revak" | "revakli" => "arcade",
        _ => return None,
    })
}

/// Translate a style pack's keys (and fixed words in known places) to English.
fn translate(v: &Value, key: &str) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, x)| {
                    let ke = key_en(k);
                    let tx = translate(x, &ke);
                    (ke, tx)
                })
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(|x| translate(x, key)).collect()),
        Value::String(s) if matches!(key, "shape" | "ground" | "walls" | "courtyard") => {
            Value::String(
                word_en(s)
                    .map(|w| w.to_string())
                    .unwrap_or_else(|| s.clone()),
            )
        }
        other => other.clone(),
    }
}

fn bay_word(w: &str) -> Option<Bay> {
    Some(match fold(w).trim_matches(|c: char| c == ',' || c == '-') {
        "pencere" | "window" | "w" => Bay::Window,
        "cift_pencere" | "cift" | "paired" | "p" => Bay::Paired,
        "kapi" | "door" | "giris" | "d" => Bay::Door,
        "vitrin" | "dukkan" | "shop" | "s" => Bay::Shop,
        "balkon" | "balcony" | "b" => Bay::Balcony,
        "duvar" | "bos" | "blank" | "wall" | "x" => Bay::Blank,
        _ => return None,
    })
}

fn side_word(w: &str) -> Option<Side> {
    Some(match fold(w).as_str() {
        "front" | "on" | "sokak" => Side::Front,
        "back" | "arka" => Side::Back,
        "side" | "side_walls" | "yan" => Side::Side,
        _ => return None,
    })
}

fn floors_word(w: &str) -> Option<Floors> {
    let f = fold(w);
    let f = f.trim();
    Some(match f {
        "all" | "hepsi" | "tum" | "tumu" => Floors::All,
        "last" | "son" | "en_ust" | "top" => Floors::Last,
        "zemin" | "ground" => Floors::Exactly(0),
        _ => {
            if let Some(a) = f.strip_suffix('+') {
                Floors::From(a.trim().parse().ok()?)
            } else if let Some((a, b)) = f.split_once('-') {
                Floors::Range(a.trim().parse().ok()?, b.trim().parse().ok()?)
            } else {
                Floors::Exactly(f.parse().ok()?)
            }
        }
    })
}

fn parse_floors(v: &Value, e: &dyn Fn(&str) -> String) -> Result<Vec<FloorRule>, String> {
    let mut out = Vec::new();
    for r in v.as_array().into_iter().flatten() {
        let sel = match r.get("floors") {
            Some(Value::String(s)) => floors_word(s)
                .ok_or_else(|| e(&format!("floors '{s}': 0, 1-3, 2+, son/last, hepsi/all")))?,
            Some(Value::Number(n)) => Floors::Exactly(n.as_u64().unwrap_or(0) as usize),
            _ => Floors::All,
        };
        let side = match r.get("side").and_then(|x| x.as_str()) {
            Some(s) => Some(
                side_word(s)
                    .ok_or_else(|| e(&format!("side '{s}': on/front, arka/back, yan/side")))?,
            ),
            None => None,
        };
        let (text, repeat) = match (r.get("pattern"), r.get("repeat")) {
            (Some(Value::String(p)), _) => (p.clone(), false),
            (_, Some(Value::String(p))) => (p.clone(), true),
            _ => {
                return Err(e(
                    "a floor rule needs \"pattern\" (dizilim) or \"repeat\" (tekrar)",
                ))
            }
        };
        let mut pattern = Vec::new();
        for w in text
            .split(|c: char| c.is_whitespace() || c == '-' || c == ',')
            .filter(|w| !w.is_empty())
        {
            pattern.push(bay_word(w).ok_or_else(|| {
                e(&format!(
                    "bay word '{w}': pencere, cift_pencere, kapi, vitrin, balkon, duvar"
                ))
            })?);
        }
        out.push(FloorRule {
            floors: sel,
            side,
            pattern,
            repeat,
        });
    }
    Ok(out)
}

/// Does a pack value hold anything to settle per building (choices or map tags)?
fn has_dynamic(v: &Value) -> bool {
    match v {
        Value::String(s) => is_choice(s) || is_tag_expr(s),
        Value::Array(a) => a.iter().any(has_dynamic),
        Value::Object(m) => m.iter().any(|(k, x)| k != "palette" && has_dynamic(x)),
        _ => false,
    }
}

fn is_tag_expr(s: &str) -> bool {
    let f = fold(s);
    f.trim_start().starts_with("etiket(") || f.trim_start().starts_with("attr(")
}

fn is_choice(s: &str) -> bool {
    s.contains('|') && !is_tag_expr(s)
}

/// Settle one value: `etiket(roof:shape) | kirma` reads the map tag with a fallback;
/// `kirma:3 | besik:1` picks one by weight.
fn settle(v: &Value, tags: &Tags, rng: &mut crate::facade::Rng, key: &str) -> Value {
    match v {
        Value::String(s) if is_tag_expr(s) => {
            let (expr, fallback) = s.split_once('|').unwrap_or((s, ""));
            let inner = expr
                .split_once('(')
                .and_then(|(_, r)| r.rsplit_once(')'))
                .map(|(k, _)| k.trim())
                .unwrap_or("");
            let got = match tags.get(inner) {
                Some(x) => x.trim().to_string(),
                // the fallback may itself be a weighted choice: "etiket(k) | kirma:2 | duz:1"
                None => match settle(&Value::String(fallback.trim().to_string()), tags, rng, key) {
                    Value::String(x) => x,
                    other => return other,
                },
            };
            if let Ok(n) = got.trim_end_matches('m').trim().parse::<f64>() {
                if !matches!(key, "id" | "name" | "shape" | "ground") {
                    return serde_json::json!(n);
                }
            }
            Value::String(word_en(&got).map(|w| w.to_string()).unwrap_or(got))
        }
        Value::String(s) if is_choice(s) => {
            let opts: Vec<(String, f64)> = s
                .split('|')
                .map(|o| {
                    let o = o.trim();
                    match o.rsplit_once(':') {
                        Some((a, w))
                            if w.trim().parse::<f64>().is_ok() && !a.starts_with('#')
                                || o.starts_with('#')
                                    && o.matches(':').count() == 1
                                    && o.rsplit_once(':')
                                        .is_some_and(|(_, w)| w.trim().parse::<f64>().is_ok()) =>
                        {
                            let (a, w) = o.rsplit_once(':').unwrap();
                            (
                                a.trim().to_string(),
                                w.trim().parse::<f64>().unwrap_or(1.0).max(0.0),
                            )
                        }
                        _ => (o.to_string(), 1.0),
                    }
                })
                .collect();
            let total: f64 = opts.iter().map(|o| o.1).sum::<f64>().max(1e-9);
            let mut r = rng.unit() * total;
            let mut pick = opts[0].0.clone();
            for (o, w) in &opts {
                if r < *w {
                    pick = o.clone();
                    break;
                }
                r -= w;
            }
            if let Ok(n) = pick.parse::<f64>() {
                return serde_json::json!(n);
            }
            Value::String(word_en(&pick).map(|w| w.to_string()).unwrap_or(pick))
        }
        Value::Array(a) => Value::Array(a.iter().map(|x| settle(x, tags, rng, key)).collect()),
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, x)| {
                    let keep = k == "palette";
                    (
                        k.clone(),
                        if keep {
                            x.clone()
                        } else {
                            settle(x, tags, rng, k)
                        },
                    )
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Jetty {
    pub depth: f64,
    pub from_storey: usize,
    pub all_open_walls: bool,
}

fn num(v: &Value, k: &str, d: f64) -> f64 {
    v.get(k).and_then(|x| x.as_f64()).unwrap_or(d)
}

impl Style {
    /// Settle a style for one building: weighted choices are drawn (repeatably, from `seed`)
    /// and `etiket(...)` values read from the building's map tags; facade-side overrides are
    /// laid over the result.
    pub fn resolve(&self, seed: u64, tags: &Tags) -> Style {
        if !self.dynamic {
            return self.clone();
        }
        let mut rng = crate::facade::Rng::new(seed ^ 0x57_11E);
        let v = settle(&self.raw, tags, &mut rng, "");
        Style::parse(&v).unwrap_or_else(|_| self.clone())
    }

    pub fn parse(v0: &Value) -> Result<Style, String> {
        let translated = translate(v0, "");
        if has_dynamic(&translated) {
            // check the pack with one draw (no map tags), keep it to draw per building
            let mut rng = crate::facade::Rng::new(0);
            let probe = settle(&translated, &Tags::new(), &mut rng, "");
            let mut s = Style::parse_static(&probe)?;
            s.raw = translated;
            s.dynamic = true;
            return Ok(s);
        }
        Style::parse_static(&translated)
    }

    fn parse_static(v: &Value) -> Result<Style, String> {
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
            "loading" => Ground::Loading,
            s => {
                return Err(e(&format!(
                    "ground '{s}' (entrance, shopfront, portal, windows, loading)"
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
        let gw = v.get("ground_windows");
        let jt = v.get("jetty");
        let roof = v.get("roof").unwrap_or(&null);
        let domes = v.get("roof_domes");
        let mut palette = Vec::new();
        for c in v
            .get("palette")
            .and_then(|x| x.as_array())
            .into_iter()
            .flatten()
        {
            // "#rrggbb" or "#rrggbb:3" (weight: drawn three times as often)
            let h0 = c.as_str().unwrap_or("");
            let (h, w) = match h0.rsplit_once(':') {
                Some((a, w)) => (a, w.trim().parse::<usize>().unwrap_or(1).clamp(1, 20)),
                None => (h0, 1),
            };
            let col =
                crate::build::parse_colour(h).ok_or_else(|| e(&format!("palette colour '{h}'")))?;
            for _ in 0..w {
                palette.push(col);
            }
        }
        let floors = parse_floors(v.get("floors").unwrap_or(&null), &e)?;
        // side overrides: each one is the pack with those fields replaced
        let mut side_styles = Vec::new();
        if let Some(Value::Object(sides)) = v.get("sides") {
            for (k, ov) in sides {
                let side = side_word(k)
                    .ok_or_else(|| e(&format!("sides '{k}': on/front, arka/back, yan/side")))?;
                let mut merged = v.clone();
                if let (Value::Object(m), Value::Object(o)) = (&mut merged, ov) {
                    m.remove("sides");
                    for (kk, vv) in o {
                        m.insert(kk.clone(), vv.clone());
                    }
                }
                side_styles.push((side, Style::parse_static(&merged)?));
            }
        }
        let dynamic = false;
        let s = Style {
            floors,
            side_styles,
            raw: v.clone(),
            dynamic,
            paired: win.get("paired").and_then(|x| x.as_bool()).unwrap_or(false),
            open_bays: win.get("open").and_then(|x| x.as_bool()).unwrap_or(false),
            ground_windows: gw.map(|g| {
                (
                    num(g, "sill", 1.2),
                    num(g, "head", 2.2),
                    num(g, "width", 0.6),
                )
            }),
            jetty: jt.map(|j| Jetty {
                depth: num(j, "depth", 0.6).clamp(0.2, 1.5),
                from_storey: num(j, "from_storey", 1.0).max(1.0) as usize,
                all_open_walls: j.get("walls").and_then(|x| x.as_str()) == Some("all_open"),
            }),
            roof: roof
                .get("shape")
                .and_then(|x| x.as_str())
                .map(|x| x.to_string()),
            eaves: num(roof, "eaves", 0.0).clamp(0.0, 2.0),
            palette,
            roof_domes: domes.map(|d| {
                (
                    num(d, "spacing", 5.5).max(2.0),
                    num(d, "radius", 2.0).max(0.5),
                )
            }),
            storey: v
                .get("storey_height")
                .and_then(|x| x.as_f64())
                .map(|x| x.clamp(2.4, 12.0)),
            default_storeys: v
                .get("default_storeys")
                .and_then(|x| x.as_f64())
                .map(|x| x.clamp(1.0, 60.0)),
            sawtooth: v.get("sawtooth").map(|x| {
                (
                    num(x, "spacing", 6.0).clamp(3.0, 15.0),
                    num(x, "height", 1.8).clamp(0.5, 4.0),
                    num(x, "min_area", 1000.0).max(50.0),
                )
            }),
            courtyard_arcade: v.get("courtyard").and_then(|x| x.as_str()) == Some("arcade"),
            regions: v
                .get("regions")
                .and_then(|x| x.as_array())
                .into_iter()
                .flatten()
                .filter_map(|r| r.as_str().map(|s| s.to_ascii_uppercase()))
                .collect(),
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

/// How a style pack file is written (for people and agents writing new styles).
pub const FORMAT_HELP: &str = r##"A style pack is a JSON object (or a list of them). Every field but "id" is optional.
  id              unique name, letters/digits/_ (a pack with an existing id replaces that style)
  name, about     human name and a one-paragraph description of what the style draws
  aliases         other names; building:architecture=<alias> in the map picks this style
  regions         ISO country codes where it belongs (informational)
  storey_height   metres floor to floor (default: the build's, 3.0)
  default_storeys storeys when the map gives no height
  bays            {"min", "max", "margin"}: window spacing along a wall, metres (1.2-12)
  windows         {"shape": "rect"|"round_arch"|"pointed_arch", "width": fraction of a bay,
                   "min_width", "max_width" (m), "sill", "head" (m above each floor),
                   "sills": bool, "paired": bool (two narrow panes per bay),
                   "open": bool (unglazed dark openings, no frames: car park decks)}
  ground_windows  {"sill", "head", "width"}: ground-floor windows when they differ
  rows            [{"z0", "z1", "width", "min_width", "max_width", "min_wall"}]: fixed window
                   rows instead of storeys (halls: mosques, churches, workshops)
  ground          "entrance" | "shopfront" | "portal" | "windows" | "loading"
  balconies       {"chance": 0-1 per wall, "min_storeys", "depth" (m)}
  jetty           {"depth" (m), "from_storey", "walls": "main"|"all_open"}: upper storeys
                   projecting over the street (cumba)
  roof            {"shape": "flat"|"gabled"|"hipped"|"pyramidal"|"skillion"|"dome",
                   "eaves" (m overhang)}
  sawtooth        {"spacing", "height", "min_area"}: north-light teeth on large flat roofs
  roof_domes      {"spacing", "radius"}: rows of small domes on a flat roof
  courtyard       "arcade": arched openings round courtyards
  palette         ["#rrggbb", "#rrggbb:3", ...]: wall colours, one picked per building
                   (":3" = drawn three times as often)
  floors          [{"floors": "0" | "1-3" | "2+" | "last" | "all", "side": "front"|"back"|"side",
                    "pattern": "window door window"   (centred; the end bays stretch)
                    or "repeat": "window balcony"}]  (repeats along the wall)
                   bay words: window, paired, door, shop, balcony, blank
  sides           {"front": {...}, "back": {...}, "side": {...}}: any fields above, replaced on
                   walls facing the street, the opposite walls, and the rest
  Any value can be drawn per building: "hipped:3 | gabled:1" (weights), or read from the
  building's map tags with a fallback: "attr(roof:shape) | flat" (fallback may be weighted).

Turkish keys and words work too (ASCII or with Turkish letters), e.g.:
  kimlik, ad, aciklama, takma_adlar, kat_yuksekligi, varsayilan_kat, akslar {en_az, en_cok,
  kenar}, pencereler {bicim, genislik, en_dar, en_genis, alt, ust, denizlik, cift, açık},
  zemin (giris | dukkan | tackapi | pencereler | yukleme), balkonlar {olasilik, en_az_kat,
  derinlik}, cumba {derinlik, kattan, duvarlar: ana | tum_acik}, cati {bicim: duz | besik |
  kirma | piramit | tek_egimli | kubbe, sacak}, renkler, katlar [{katlar: 0 | 1+ | son |
  hepsi, cephe: on | arka | yan, dizilim | tekrar: "pencere kapı pencere"}], cepheler {on,
  arka, yan}, etiket(roof:shape) | kirma. Bay words: pencere, cift_pencere, kapı, vitrin,
  balkon, duvar. See styles/apartment.json, ottoman_house.json, mosque.json."##;

/// The built-in style packs as JSON text (examples for anyone writing a new one).
pub const BUILTIN: [&str; 32] = [
    include_str!("../styles/stone_tower.json"),
    include_str!("../styles/amphitheatre.json"),
    include_str!("../styles/arab_block.json"),
    include_str!("../styles/arab_house.json"),
    include_str!("../styles/lebanese_house.json"),
    include_str!("../styles/polykatoikia.json"),
    include_str!("../styles/iran_brick.json"),
    include_str!("../styles/caucasus_house.json"),
    include_str!("../styles/armenian_tuff.json"),
    include_str!("../styles/church.json"),
    include_str!("../styles/european_block.json"),
    include_str!("../styles/soviet_panel.json"),
    include_str!("../styles/mediterranean_house.json"),
    include_str!("../styles/timber_house.json"),
    include_str!("../styles/gecekondu.json"),
    include_str!("../styles/toki_block.json"),
    include_str!("../styles/industrial.json"),
    include_str!("../styles/commercial.json"),
    include_str!("../styles/office.json"),
    include_str!("../styles/public.json"),
    include_str!("../styles/palace.json"),
    include_str!("../styles/ottoman_house.json"),
    include_str!("../styles/kulliye.json"),
    include_str!("../styles/apartment.json"),
    include_str!("../styles/town_block.json"),
    include_str!("../styles/house.json"),
    include_str!("../styles/shop_apartment.json"),
    include_str!("../styles/parking_garage.json"),
    include_str!("../styles/hotel.json"),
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
    /// The land-use area the building stands in: "industrial", "commercial", "retail",
    /// "residential", "park", "palace", or "grounds" (a school, hospital or university site).
    pub zone: Option<&'a str>,
    /// Buildings within 60 m and the median of their footprint areas (m²).
    pub neighbours: usize,
    pub neighbour_area: f64,
    /// The level lies in Turkey.
    pub turkey: bool,
    /// The country the level lies in (ISO code), for the lands around Turkey (see
    /// [`country`]); None outside them.
    pub country: Option<&'static str>,
    /// Landmarks of a historic quarter within 200 m (see [`is_landmark`]).
    pub landmarks: usize,
    /// Footprint area in square metres.
    pub area: f64,
    pub is_part: bool,
    /// For a part: the tags of the building outline it stands in (see [`says_kind`]).
    pub outline: Option<&'a Tags>,
    /// The year the spot was first built up (World Settlement Footprint, 1985 = 1985 or
    /// earlier), when known.
    pub settled: Option<u16>,
    /// Storeys measured from above (GEM-15 height grid) where the map gives no height.
    pub grid_levels: Option<f64>,
    /// The median of `grid_levels` over the buildings within 100 m that have one, this one
    /// among them.
    pub grid_levels_near: Option<f64>,
    /// Guess a style from footprint and neighbours where the map says nothing (see the
    /// "guessed" rule; on by default, `--no-guessed-styles` turns it off).
    pub guess: bool,
    /// Shops, cafes, banks and the like mapped as points inside the outline (or on its wall).
    pub shops_in: usize,
}

/// Landmarks within 200 m that make a place a historic quarter.
pub const HISTORIC_QUARTER: usize = 4;

/// Storeys on the height grid from which a building in a historic quarter, among others as
/// tall, is no old house.
const QUARTER_TALL: f64 = 4.5;

const MONUMENT_WORDS: [&str; 14] = [
    "medrese",
    "hamam",
    "türbe",
    "turbe",
    "kervansaray",
    "bedesten",
    "arasta",
    "imaret",
    "külliye",
    "kulliye",
    "darüşşifa",
    "sebil",
    " hanı",
    "kümbet",
];

fn monument_name(t: &Tags) -> bool {
    let n = t.get("name").map(|s| s.to_lowercase()).unwrap_or_default();
    !n.is_empty()
        && MONUMENT_WORDS
            .iter()
            .any(|w| n.contains(w) || n.starts_with(w.trim_start()))
}

/// An object that marks a historic quarter: an Ottoman monument by name, anything tagged
/// historic or heritage, a place of worship or building with a Wikidata entry, a museum.
pub fn is_landmark(t: &Tags) -> bool {
    if t.is_empty() {
        return false;
    }
    let get = |k: &str| t.get(k).map(|s| s.as_str());
    monument_name(t)
        || (t.contains_key("historic")
            && !matches!(
                get("historic"),
                Some("memorial" | "milestone" | "boundary_stone")
            ))
        || t.contains_key("heritage")
        || matches!(get("tourism"), Some("museum" | "attraction"))
        || (t.contains_key("wikidata")
            && (t.contains_key("building") || get("amenity") == Some("place_of_worship")))
}

/// A rough outline of Turkey (lat, lon): enough to tell which regional styles apply.
const TURKEY: [(f64, f64); 22] = [
    (40.1, 25.9),
    (41.7, 26.4),
    (42.1, 27.5),
    (41.9, 28.1),
    (41.25, 29.1),
    (41.4, 31.5),
    (42.05, 33.5),
    (41.7, 36.0),
    (41.6, 41.6),
    (41.2, 43.6),
    (39.7, 44.8),
    (37.1, 44.4),
    (37.1, 42.3),
    (36.6, 39.0),
    (36.2, 36.6),
    (35.8, 36.2),
    (36.6, 35.5),
    (36.0, 32.6),
    (36.2, 30.4),
    (36.7, 27.4),
    (38.2, 26.3),
    (39.5, 26.1),
];

/// Rough country outlines for 10-50°N, 15-63°E (the Balkans, Turkey, the Caucasus, Iran,
/// the Levant, Iraq, Arabia, Egypt): Natural Earth 1:50m, public domain, simplified.
type Outline = (&'static str, Vec<(f64, f64)>);
static COUNTRIES: std::sync::OnceLock<Vec<Outline>> = std::sync::OnceLock::new();

/// The country (ISO code) at a point in the lands around Turkey, or None.
pub fn country(lat: f64, lon: f64) -> Option<&'static str> {
    let all = COUNTRIES.get_or_init(|| {
        include_str!("ulkeler.txt")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .filter_map(|l| {
                let mut it = l.split(' ');
                let iso = it.next()?;
                let ring = it
                    .filter_map(|p| {
                        let (a, b) = p.split_once(',')?;
                        Some((a.parse().ok()?, b.parse().ok()?))
                    })
                    .collect();
                Some((iso, ring))
            })
            .collect()
    });
    let hit = |ring: &[(f64, f64)]| {
        let mut inside = false;
        let n = ring.len();
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + n - 1) % n]);
            if (a.0 > lat) != (b.0 > lat) && lon < a.1 + (lat - a.0) / (b.0 - a.0) * (b.1 - a.1) {
                inside = !inside;
            }
        }
        inside
    };
    if let Some((iso, _)) = all.iter().find(|(_, r)| hit(r)) {
        return Some(iso);
    }
    // the coarse outline can miss a cape, a harbour or a small island: the nearest coast
    // within about 15 km
    let k = lat.to_radians().cos();
    all.iter()
        .map(|(iso, r)| {
            // distance to the outline's edges, in degrees of latitude
            let d = (0..r.len())
                .map(|i| {
                    let (a, b) = (r[i], r[(i + 1) % r.len()]);
                    let (ax, ay, bx, by) = ((a.1 - lon) * k, a.0 - lat, (b.1 - lon) * k, b.0 - lat);
                    let (dx, dy) = (bx - ax, by - ay);
                    let l2 = dx * dx + dy * dy;
                    let t = if l2 > 0.0 {
                        (-(ax * dx + ay * dy) / l2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    (ax + t * dx).hypot(ay + t * dy)
                })
                .fold(f64::MAX, f64::min);
            (d, *iso)
        })
        .filter(|(d, _)| *d < 0.15)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, iso)| iso)
}

/// The regional style for a building outside Turkey, by country: `home` for a house (one or
/// two storeys), else a block of flats of `storeys`.
fn regional(country: &str, home: bool, storeys: f64) -> Option<&'static str> {
    Some(match country {
        "GR" | "CY" => {
            if home {
                "mediterranean_house"
            } else {
                "polykatoikia"
            }
        }
        "LB" if home => "lebanese_house",
        "SY" | "IQ" | "JO" | "LB" | "IL" | "PS" | "SA" | "KW" | "AE" | "QA" | "BH" | "OM"
        | "YE" | "EG" => {
            if home {
                "arab_house"
            } else {
                "arab_block"
            }
        }
        "IR" => "iran_brick",
        "AM" if home || storeys < 5.0 => "armenian_tuff",
        "GE" | "AM" | "AZ" | "RU" | "BG" | "UA" | "RO" | "MD" => {
            if !home && storeys >= 4.0 {
                "soviet_panel"
            } else if home && country != "BG" && country != "RO" {
                "caucasus_house"
            } else {
                return None;
            }
        }
        _ => return None,
    })
}

pub fn in_turkey(lat: f64, lon: f64) -> bool {
    let n = TURKEY.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (TURKEY[i], TURKEY[(i + 1) % n]);
        if (a.0 > lat) != (b.0 > lat) && lon < a.1 + (lat - a.0) / (b.0 - a.0) * (b.1 - a.1) {
            inside = !inside;
        }
    }
    inside
}

/// The style chosen for one building, how sure, and why.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub style: String,
    pub confidence: f32,
    pub reason: String,
}

pub fn choice(style: &str, confidence: f32, reason: impl Into<String>) -> Choice {
    Choice {
        style: style.into(),
        confidence,
        reason: reason.into(),
    }
}

/// Signs that a small building is modern, so it is not drawn as an old Ottoman house even in
/// a historic quarter: a hotel or office use, a modern-architecture tag, more than three
/// storeys, or ground first built on after 1950 (WSF settlement age).
fn looks_modern(t: &Tags, f: &Facts) -> bool {
    let get = |k: &str| t.get(k).map(String::as_str);
    matches!(
        get("tourism"),
        Some("hotel" | "hostel" | "guest_house" | "motel")
    ) || t.contains_key("office")
        || get("building:architecture") == Some("modern")
        || (f.levels_known && f.levels > 3.0)
        || f.settled.is_some_and(|y| y >= 1950)
}

enum Faith {
    Muslim,
    Christian,
    Other,
}

/// Whose place of worship the tags say it is, and why: the religion first (Hagia Sophia is
/// building=church, religion=muslim), then the kind of building.
fn faith(t: &Tags) -> Option<(Faith, String)> {
    if let Some(r) = t.get("religion") {
        let who = match r.as_str() {
            "muslim" => Faith::Muslim,
            "christian" => Faith::Christian,
            _ => Faith::Other,
        };
        return Some((who, format!("place of worship (religion={r})")));
    }
    let b = t.get("building")?;
    let who = match b.as_str() {
        "mosque" => Faith::Muslim,
        "church" | "cathedral" | "basilica" | "chapel" => Faith::Christian,
        "synagogue" | "temple" => Faith::Other,
        _ => return None,
    };
    Some((who, format!("building={b}")))
}

/// Whether an outline's tags say what kind of building it is (more than building=yes).
pub fn says_kind(o: &Tags) -> bool {
    o.get("building").is_some_and(|b| b != "yes")
        || ["historic", "heritage", "office", "building:architecture"]
            .iter()
            .any(|k| o.contains_key(*k))
        || o.get("tourism").is_some_and(|v| v == "attraction")
        || public_use(o).is_some()
        || monument_name(o)
}

/// Whether an outline is a tomb or a monument with no known style: its parts are columns,
/// slabs and walls, drawn without windows.
pub fn windowless_monument(o: &Tags) -> bool {
    let get = |k: &str| o.get(k).map(String::as_str);
    (matches!(get("historic"), Some("tomb" | "monument" | "memorial"))
        || matches!(get("building"), Some("mausoleum" | "tomb" | "monument")))
        && !monument_name(o)
        && !o.contains_key("building:architecture")
}

/// Whether these tags are a Roman amphitheatre.
pub fn is_arena(t: &Tags) -> bool {
    ["building", "archaeological_site", "historic"]
        .iter()
        .any(|k| t.get(*k).map(String::as_str) == Some("amphitheatre"))
}

/// Whether these tags are an old tower of stone or brick: to watch, defend or ring bells from.
pub fn old_tower(t: &Tags) -> bool {
    let get = |k: &str| t.get(k).map(String::as_str);
    let tower = get("man_made") == Some("tower")
        || get("building") == Some("tower")
        || get("historic") == Some("tower");
    let stone = ["building:material", "material"].iter().any(|k| {
        matches!(
            get(k),
            Some("stone" | "brick" | "sandstone" | "limestone" | "marble" | "granite" | "masonry")
        )
    });
    tower && (stone || get("historic") == Some("tower")) && get("tower:type") != Some("cooling")
}

/// Whether the map says there are no windows, or it is an arch to walk through.
pub fn no_windows(t: &Tags) -> bool {
    let get = |k: &str| t.get(k).map(String::as_str);
    get("windows") == Some("no")
        || get("building:windows") == Some("no")
        || matches!(get("building"), Some("triumphal_arch" | "arch"))
}

/// Whether a building is a palace by its own tags, how surely, and why.
fn palace(t: &Tags) -> Option<(f32, &'static str)> {
    let get = |k: &str| t.get(k).map(String::as_str);
    let historic = get("historic");
    if get("building") == Some("palace") {
        return Some((0.85, "building=palace"));
    }
    if historic == Some("palace") || get("castle_type") == Some("palace") {
        return Some((0.8, "a palace by its historic tags"));
    }
    // by name, where it is a sight too: a courthouse is an "Adalet Sarayı", a hall for
    // weddings a "Düğün Sarayı"
    let sight = historic.is_some() || matches!(get("tourism"), Some("museum" | "attraction"));
    let name = get("name").unwrap_or_default().to_lowercase();
    let named = [
        "sarayı",
        "sarayi", // (from capitals: I is lowered to i)
        "kasri",
        "kasrı",
        "palacio real",
        "palazzo reale",
        "royal palace",
    ]
    .iter()
    .any(|w| name.contains(w));
    (sight && named && matches!(get("building"), Some("yes" | "museum")))
        .then_some((0.75, "a palace by its name, and a sight"))
}

/// The style of a building part from the outline it stands in, where that says what the
/// building is; None leaves the part to its own rules.
fn by_outline(set: &StyleSet, f: &Facts, o: &Tags) -> Option<Choice> {
    let get = |k: &str| o.get(k).map(String::as_str);
    let kind = get("building").unwrap_or("yes");
    let named = get("building:architecture").is_some_and(|a| set.find(a).is_some());
    // the ring walls of the Colosseum are parts of an amphitheatre before they are a monument
    if is_arena(o) && set.styles.contains_key("amphitheatre") {
        return Some(choice("amphitheatre", 0.8, "part of a Roman amphitheatre"));
    }
    if !named && !monument_name(o) && palace(o).is_none() {
        // a tomb, a monument, a museum: its own look, which no style here knows
        let own_look = o.contains_key("historic")
            || o.contains_key("heritage")
            || matches!(get("tourism"), Some("museum" | "attraction"))
            || matches!(kind, "mausoleum" | "tomb" | "monument" | "museum");
        if let (true, Some(n)) = (own_look, high_rise(o)) {
            if set.styles.contains_key("office") {
                return Some(choice(
                    "office",
                    0.7,
                    format!("part of a high-rise: {n} storeys in the map"),
                ));
            }
        }
        if own_look {
            return Some(choice(
                "plain",
                0.7,
                "part of a monument or museum: drawn plain",
            ));
        }
        if !says_kind(o) {
            return None;
        }
    }
    let c = detect(
        set,
        &Facts {
            tags: o,
            is_part: false,
            outline: None,
            guess: false,
            ..*f
        },
    );
    (c.confidence >= 0.6).then(|| Choice {
        reason: format!("part of a building: {}", c.reason),
        ..c
    })
}

/// The storeys of a high-rise, where the map gives them: people live or work in it, sight or
/// not (the Empire State Building is an attraction, a landmark and 102 storeys of offices).
/// Not a tower to look from or a church, whose storeys are mapped now and then as well.
fn high_rise(t: &Tags) -> Option<u32> {
    let kind = t.get("building").map(String::as_str);
    let other = matches!(
        kind,
        Some("tower" | "church" | "cathedral" | "mausoleum" | "tomb" | "monument" | "castle")
    ) || matches!(
        t.get("historic").map(String::as_str),
        Some("tomb" | "monument" | "memorial" | "castle")
    ) || t.contains_key("man_made");
    let n = t.get("building:levels")?.trim().parse::<f32>().ok()?;
    (!other && n >= 10.0).then_some(n as u32)
}

/// Whether the map says the walls are glass.
fn glass_walls(t: &Tags) -> bool {
    ["building:material", "building:facade:material"]
        .iter()
        .any(|k| t.get(*k).map(String::as_str) == Some("glass"))
}

/// A public institution said by a tag other than building=*: the use of a building=yes.
fn public_use(t: &Tags) -> Option<String> {
    let get = |k: &str| t.get(k).map(String::as_str);
    if let Some(
        a @ ("townhall" | "courthouse" | "library" | "theatre" | "arts_centre" | "police"
        | "fire_station" | "school" | "kindergarten" | "college" | "university" | "hospital"),
    ) = get("amenity")
    {
        return Some(format!("amenity={a}"));
    }
    match (get("tourism"), get("office")) {
        (Some("museum"), _) => Some("tourism=museum".into()),
        (_, Some("government")) => Some("office=government".into()),
        _ => None,
    }
}

/// Choose a style for a building that gets facades.
pub fn detect(set: &StyleSet, f: &Facts) -> Choice {
    let t = f.tags;
    let get = |k: &str| t.get(k).map(|s| s.as_str());
    let b = get("building").or(get("building:part")).unwrap_or("yes");
    // 1. places of worship (before the style tag: an Ottoman mosque is not an Ottoman house)
    if f.worship {
        return match faith(t).or_else(|| f.outline.and_then(faith)) {
            Some((Faith::Christian, why)) if set.styles.contains_key("church") => {
                choice("church", 0.85, why)
            }
            Some((Faith::Muslim, why)) => choice("mosque", 0.85, why),
            // a synagogue or a temple is no mosque: plain until it has a style
            Some((_, why)) => choice("plain", 0.7, format!("{why}: no style for it yet")),
            None if f.turkey => choice("mosque", 0.7, "place of worship in Turkey"),
            None => choice("plain", 0.6, "place of worship of unknown religion"),
        };
    }
    // 2. said outright in the map
    if let Some(a) = get("building:architecture") {
        if let Some(s) = set.find(a) {
            return choice(&s.id, 0.95, format!("building:architecture={a}"));
        }
    }
    // 2-. walls of glass, several storeys high: ribbon windows from floor to floor
    let glass = glass_walls(t) || f.is_part && f.outline.is_some_and(glass_walls);
    if glass && b == "yes" && f.levels_known && f.levels >= 4.0 && set.styles.contains_key("office")
    {
        return choice("office", 0.8, "glass walls in the map");
    }
    // 2'. a part that says nothing about itself is of its building's kind: the columns of a
    // mausoleum are not blocks of flats
    if let (true, "yes", Some(o)) = (f.is_part, b, f.outline) {
        if let Some(c) = by_outline(set, f, o) {
            return c;
        }
    }
    // 2''. a sight drawn as one outline that is a high-rise
    let sight = get("tourism") == Some("attraction") || t.contains_key("heritage");
    if let (true, "yes", false, Some(n)) = (sight, b, f.is_part, high_rise(t)) {
        if set.styles.contains_key("office") {
            return choice(
                "office",
                0.7,
                format!("a sight and a high-rise: {n} storeys in the map"),
            );
        }
    }
    // 2a. the map says the building is used as offices: building:office=yes, or an office=*
    // tag on the building outline itself (a government office is left to the public rules)
    if set.styles.contains_key("office") && b == "yes" && !f.is_part {
        if get("building:office") == Some("yes") {
            return choice("office", 0.9, "building:office=yes");
        }
        if let Some(kind) = get("office").filter(|k| *k != "government") {
            return choice("office", 0.8, format!("office={kind} on the building"));
        }
    }
    // 2b. a multi-storey car park: building=parking, or a building tagged as one
    let car_park = b == "parking"
        || (get("amenity") == Some("parking")
            && matches!(get("parking"), Some("multi-storey") | Some("multi_storey")));
    if car_park && !f.is_part && set.styles.contains_key("parking_garage") {
        let why = if b == "parking" {
            "building=parking".to_string()
        } else {
            "amenity=parking, parking=multi-storey".to_string()
        };
        return choice("parking_garage", 0.85, why);
    }
    // 3. Ottoman monuments: medreses, hans, hamams, tombs
    let tomb = matches!(b, "mausoleum" | "tomb")
        || matches!(get("historic"), Some("tomb"))
        || get("amenity") == Some("public_bath");
    if (monument_name(t) || tomb) && set.styles.contains_key("kulliye") {
        let why = match get("name") {
            Some(n) if monument_name(t) => format!("Ottoman monument by name ({n})"),
            _ => "tomb or bath house".to_string(),
        };
        return choice("kulliye", 0.8, why);
    }
    if is_arena(t) && !f.is_part && set.styles.contains_key("amphitheatre") {
        return choice("amphitheatre", 0.9, "a Roman amphitheatre");
    }
    // 3'+. an old stone tower: Galata has a few slits, not nine storeys of flats
    if old_tower(t) && set.styles.contains_key("stone_tower") {
        return choice("stone_tower", 0.8, "a stone tower by its tags");
    }
    // 3''. a palace: by its own tags, or a building of no stated type in a palace's grounds
    // (Istanbul's Topkapı is one area with some forty buildings, each only `building=yes`)
    let palace = palace(t).or_else(|| {
        (f.zone == Some("palace") && b == "yes" && !f.is_part && f.area >= 60.0)
            .then_some((0.7, "a building in a palace's grounds"))
    });
    if let Some((sure, why)) = palace.filter(|_| set.styles.contains_key("palace")) {
        return choice("palace", sure, why.to_string());
    }
    // 3'. a hotel mapped on a plain building outline (tourism=hotel or motel), after the
    // monuments: a restored medrese run as a hotel stays a medrese
    if let (Some(kind @ ("hotel" | "motel")), true, false) = (get("tourism"), b == "yes", f.is_part)
    {
        if set.styles.contains_key("hotel") {
            return choice("hotel", 0.7, format!("tourism={kind} on the building"));
        }
    }
    // 3a'. Turkey's own modern housing: a dense patch of very small houses (gecekondu), and
    // tall compact apartment blocks (TOKİ mass housing)
    let low2 = !f.levels_known || f.levels <= 2.0;
    let homes_zone = matches!(f.zone, None | Some("residential"));
    if f.turkey
        && homes_zone
        && !f.is_part
        && matches!(b, "yes" | "house" | "detached" | "residential")
        && f.area < 110.0
        && low2
        && f.neighbours >= 6
        && f.neighbour_area < 130.0
        && f.landmarks < HISTORIC_QUARTER
        && set.styles.contains_key("gecekondu")
    {
        return choice(
            "gecekondu",
            0.65,
            format!(
                "small house among {} small neighbours (median {:.0} m²)",
                f.neighbours, f.neighbour_area
            ),
        );
    }
    if f.turkey
        && homes_zone
        && !f.is_part
        && matches!(b, "yes" | "apartments" | "residential")
        && f.levels_known
        && f.levels >= 8.0
        && f.area <= 900.0
        && !t.contains_key("shop")
        && set.styles.contains_key("toki_block")
    {
        return choice(
            "toki_block",
            0.7,
            format!("compact block of {:.0} storeys in Turkey", f.levels),
        );
    }
    // 3a. building types that have their own style now
    let big_low = f.area >= 1500.0 && (!f.levels_known || f.levels <= 3.0);
    match b {
        "industrial" | "warehouse" | "manufacture" | "factory" => {
            return choice("industrial", 0.85, format!("building={b}"))
        }
        "amphitheatre" if set.styles.contains_key("amphitheatre") => {
            return choice("amphitheatre", 0.9, "building=amphitheatre".to_string())
        }
        "office" => return choice("office", 0.85, "building=office".to_string()),
        "school" | "hospital" | "university" | "college" | "kindergarten" | "government"
        | "public" | "civic" | "courthouse" | "townhall" => {
            return choice("public", 0.8, format!("building={b}"))
        }
        // other public institutions: the same tall windows and portal, less certain
        "official" | "administrative" | "library" | "museum" | "theatre" | "fire_station"
        | "train_station" | "police" => {
            return choice("public", 0.7, format!("building={b}, a public institution"))
        }
        "hotel" if set.styles.contains_key("hotel") => {
            return choice("hotel", 0.8, "building=hotel".to_string())
        }
        // small service buildings: plain walls with a door and a window or two
        "kiosk" | "security_booth" | "guardhouse" | "gatehouse" | "toilets" | "hut" | "cabin"
        | "outbuilding" | "shed" => {
            return choice(
                "plain",
                0.6,
                format!("building={b}, a small service building"),
            )
        }
        "retail" | "commercial" | "supermarket" if big_low || f.levels_known && f.levels <= 2.0 => {
            return choice("commercial", 0.8, format!("building={b}, a store or mall"))
        }
        _ => {}
    }
    // 3b. shops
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
    // a shop or cafe mapped as a point inside (OpenStreetMap's usual way for the shops on
    // a block's ground floor), on a building of no other kind
    // (not in historic quarters, where a cafe in an old house keeps the house's own look)
    if f.shops_in > 0
        && !f.is_part
        && f.landmarks < HISTORIC_QUARTER
        && matches!(b, "yes" | "apartments" | "residential" | "house")
    {
        return choice(
            "shop_apartment",
            0.75,
            format!(
                "{} shop{} mapped inside",
                f.shops_in,
                if f.shops_in == 1 { "" } else { "s" }
            ),
        );
    }
    // 3c. outside Turkey: the country's everyday houses and blocks of flats, for buildings
    // the map calls homes or gives no type
    if let Some(c) = f.country.filter(|_| !f.turkey) {
        let homes = matches!(
            b,
            "yes"
                | "house"
                | "detached"
                | "semidetached_house"
                | "terrace"
                | "residential"
                | "apartments"
                | "bungalow"
                | "villa"
                | "farm"
        );
        let quiet_zone = matches!(f.zone, None | Some("residential" | "commercial" | "retail"));
        if homes && quiet_zone && !f.is_part && !t.contains_key("historic") {
            let storeys = if f.levels_known {
                f.levels
            } else if matches!(
                b,
                "house" | "detached" | "semidetached_house" | "bungalow" | "villa" | "farm"
            ) || f.area < 150.0
            {
                2.0
            } else {
                4.0
            };
            let home = storeys <= 2.0 && !matches!(b, "apartments");
            if let Some(id) = regional(c, home, storeys).filter(|id| set.styles.contains_key(*id)) {
                return choice(
                    id,
                    if f.levels_known || b != "yes" {
                        0.6
                    } else {
                        0.5
                    },
                    format!(
                        "{} in {c}: the country's usual {}",
                        if b == "yes" {
                            "building of unknown type".to_string()
                        } else {
                            format!("building={b}")
                        },
                        if home { "house" } else { "block of flats" }
                    ),
                );
            }
        }
    }
    // 4. historic buildings
    let old = get("start_date")
        .and_then(|d| d.trim_start_matches('~').get(..4))
        .and_then(|y| y.parse::<i32>().ok())
        .filter(|y| *y < 1940);
    let low = !f.levels_known || f.levels <= 3.0;
    let house_type = matches!(
        b,
        "yes" | "house" | "detached" | "residential" | "terrace" | "semidetached_house"
    );
    let ottoman = f.turkey && set.styles.contains_key("ottoman_house");
    if ottoman && house_type && low && f.area < 700.0 && !f.is_part && !looks_modern(t, f) {
        if get("building:material") == Some("wood") {
            return choice(
                "ottoman_house",
                0.75,
                "timber building, up to 3 storeys, in Turkey",
            );
        }
        if t.contains_key("historic") || t.contains_key("heritage") || old.is_some_and(|y| y < 1923)
        {
            return choice(
                "ottoman_house",
                0.7,
                "historic house in Turkey (historic/heritage tag or built before 1923)",
            );
        }
    }
    if t.contains_key("historic") || t.contains_key("heritage") || old.is_some() {
        let why = match old {
            Some(y) => format!("built {y}: historic, drawn plain until its style is known"),
            None => "historic or heritage building: drawn plain until its style is known".into(),
        };
        return choice("plain", 0.6, why);
    }
    // 4'. a public institution by its use (a town hall, a ministry, a museum), where the
    // building itself has no type; a small one in a historic quarter is an old house put to
    // that use, and is left to the rules below
    if let (Some(why), "yes", false) = (public_use(t), b, f.is_part) {
        let old_house = f.landmarks >= HISTORIC_QUARTER && low && f.area < 700.0;
        if !old_house {
            return choice("public", 0.7, format!("{why} on the building"));
        }
    }
    // 4a. the kind of place it stands in, for buildings whose type the map does not give
    let typeless = b == "yes" && !f.is_part;
    match f.zone {
        // the galleries round a memorial's court, a park's pavilions: no blocks of flats
        Some("park") if typeless => {
            return choice("plain", 0.6, "of unknown type, inside a park: drawn plain")
        }
        Some("grounds") if typeless => {
            return choice(
                "public",
                0.7,
                "inside a school, hospital or university site",
            )
        }
        Some("industrial") if typeless && f.area >= 60.0 => {
            return choice("industrial", 0.75, "inside an industrial area")
        }
        Some("commercial" | "retail") if typeless => {
            let z = f.zone.unwrap_or("");
            // A dense cluster of big footprints: an office district, not a shopping street.
            let office_cluster = f.neighbours >= 4 && f.neighbour_area > 400.0;
            if f.levels_known && f.levels >= 8.0 {
                let conf = if office_cluster { 0.7 } else { 0.6 };
                return choice("office", conf, format!("{z} area, {:.0} storeys", f.levels));
            }
            // Mid-rise (5-7 storeys) is an office only with a big footprint among other big
            // buildings; otherwise it is the usual shops-below, flats-above block.
            if f.levels_known && f.levels >= 5.0 && f.area >= 500.0 && office_cluster {
                return choice(
                    "office",
                    0.6,
                    format!(
                        "{z} area, {:.0} storeys, large footprint in an office cluster",
                        f.levels
                    ),
                );
            }
            if big_low {
                return choice("commercial", 0.6, format!("{z} area, large low building"));
            }
            if f.levels_known && f.levels >= 3.0 {
                return choice(
                    "shop_apartment",
                    0.6,
                    format!(
                        "{z} area, {:.0} storeys: shops below, floors above",
                        f.levels
                    ),
                );
            }
            // No height data: a very big footprint in an office cluster is most likely a tower.
            if f.area >= 600.0 && office_cluster {
                return choice(
                    "office",
                    0.5,
                    format!("{z} area, large building in dense cluster"),
                );
            }
            // A mid-size building among others in a commercial area is not an old house, even
            // near landmarks: draw it plain rather than letting the historic-quarter rule take it.
            if f.area >= 300.0 && f.neighbours >= 2 && f.neighbour_area > 200.0 {
                return choice(
                    "plain",
                    0.5,
                    format!("{z} area, building among others: not enough to tell"),
                );
            }
        }
        Some("residential")
            if typeless && f.area < 150.0 && (!f.levels_known || f.levels <= 2.0) =>
        {
            return choice("house", 0.6, "small building in a residential area")
        }
        _ => {}
    }
    // 4b. a historic quarter in Turkey: small houses of unknown style are most likely old houses
    // (not when the building looks modern)
    if ottoman
        && house_type
        && low
        && f.area < 700.0
        && !f.is_part
        && f.landmarks >= HISTORIC_QUARTER
        && !looks_modern(t, f)
    {
        // Many a historic quarter was rebuilt in concrete (Kadıköy, Trabzon). One height from
        // above can be wrong over an old timber house, so the buildings around must be
        // measured tall too (tools/style-eval/quarter_heights.md).
        let tall = |g: Option<f64>| g.is_some_and(|g| g >= QUARTER_TALL);
        if f.guess && !f.levels_known && tall(f.grid_levels) && tall(f.grid_levels_near) {
            return choice(
                if f.shops_in > 0 {
                    "shop_apartment"
                } else {
                    "apartment"
                },
                0.55,
                format!(
                    "guessed: in a historic quarter, but measured about {:.0} storeys from above, and {:.0} around it",
                    f.grid_levels.unwrap_or(0.0),
                    f.grid_levels_near.unwrap_or(0.0)
                ),
            );
        }
        return choice(
            "ottoman_house",
            if b == "yes" { 0.5 } else { 0.6 },
            format!(
                "historic quarter ({} landmarks within 200 m); small building of unknown style",
                f.landmarks
            ),
        );
    }
    let when = |y: u16| {
        if y > 2015 {
            "after 2015".to_string()
        } else {
            y.to_string()
        }
    };
    // 4c. neither type nor height in the map: the age of the built-up area. Only new
    // districts say something (1985 means 'by 1985', which covers every old town).
    if b == "yes" && !f.is_part && !f.levels_known {
        if let Some(y) = f.settled.filter(|y| *y >= 1995) {
            if y >= 2003
                && f.turkey
                && set.styles.contains_key("toki_block")
                && (250.0..=2500.0).contains(&f.area)
                && f.neighbours >= 1
                && f.neighbour_area >= 200.0
            {
                return choice(
                    "toki_block",
                    0.55,
                    format!(
                        "district first built up in {} (WSF), a block among similar blocks",
                        when(y)
                    ),
                );
            }
            if (120.0..=900.0).contains(&f.area) && f.neighbours >= 1 {
                return choice(
                    "apartment",
                    0.5,
                    format!(
                        "district first built up in {y} (WSF): a mid-size block in a new district"
                    ),
                );
            }
        }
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
        // A height measured from above (GEM-15) says "a block of flats" well in Turkey's
        // towns: on Malatya's mapped buildings, 94% of those it put at 4+ storeys had 4+
        // (tools/style-eval/gem_levels.md). Not in historic quarters, where an older
        // satellite dataset put wooden houses at 20-35 m.
        "yes"
            if f.turkey
                && f.landmarks < HISTORIC_QUARTER
                && (100.0..=1200.0).contains(&f.area)
                && f.grid_levels.is_some_and(|l| l >= 3.5) =>
        {
            choice(
                "apartment",
                0.55,
                format!(
                    "type not mapped; about {:.0} storeys measured from above (GEM-15)",
                    f.grid_levels.unwrap_or(0.0)
                ),
            )
        }
        // Guessed (the project owner's choice, an exception to CONTRIBUTING rule 2): in a
        // Turkish town, a sizeable footprint among many others is nearly always a block of
        // flats. On Malatya's unmapped buildings, GEM-15 puts 76% of those 250-1200 m² with 8
        // or more buildings within 60 m at 3 storeys or more (50% at 100 m², 13% under
        // 100 m²). Only where no grid height speaks; the height stays the default.
        "yes"
            if f.guess
                && f.turkey
                && !f.is_part
                && !f.levels_known
                && f.grid_levels.is_none()
                && f.landmarks < HISTORIC_QUARTER
                && matches!(f.zone, None | Some("residential"))
                && (250.0..=1200.0).contains(&f.area)
                && f.neighbours >= 8 =>
        {
            choice(
                "town_block",
                0.5,
                format!(
                    "guessed: type and height not mapped; a {:.0} m² footprint among {} buildings in a Turkish town is usually a block of flats",
                    f.area, f.neighbours
                ),
            )
        }
        // Guessed (the project owner's choice, 2026-12-19, an exception to CONTRIBUTING rule
        // 2): a building the map gives no type or height but the height grid measures low
        // (under 3.5 storeys) is, in a Turkish town, a house when small and a warehouse or
        // workshop when big. The grid's yes/no on 3+ storeys is right 93% of the time on
        // Malatya's mapped buildings (tools/style-eval/gem_levels.md); the type is the guess.
        // Not in historic quarters (old houses, see 4b), not under 50 m² (sheds, kiosks), and
        // only where the land use is residential or not mapped, as for town_block (a low
        // building in a shopping or office area is no house; an industrial area's are drawn
        // industrial by its land use, 4a, which is no guess).
        "yes"
            if f.guess
                && f.turkey
                && !f.is_part
                && !f.levels_known
                && f.landmarks < HISTORIC_QUARTER
                && matches!(f.zone, None | Some("residential"))
                && f.area >= 50.0
                && f.grid_levels.is_some_and(|l| l < 3.5) =>
        {
            let l = f.grid_levels.unwrap_or(0.0);
            if f.area < 250.0 {
                choice(
                    "house",
                    0.5,
                    format!(
                        "guessed: type not mapped; measured low from above (about {l:.0} storeys, GEM-15) and {:.0} m²: a house",
                        f.area
                    ),
                )
            } else {
                choice(
                    "industrial",
                    0.5,
                    format!(
                        "guessed: type not mapped; measured low from above (about {l:.0} storeys, GEM-15) and {:.0} m²: a warehouse or workshop",
                        f.area
                    ),
                )
            }
        }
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

    #[test]
    fn grid_height_marks_blocks_of_flats_in_turkey_only() {
        let s = StyleSet::default();
        let t = tags(&[("building", "yes")]);
        let f = |turkey: bool, landmarks: usize, grid: Option<f64>| {
            detect(
                &s,
                &Facts {
                    tags: &t,
                    worship: false,
                    levels: 3.0,
                    levels_known: false,
                    zone: None,
                    neighbours: 2,
                    neighbour_area: 300.0,
                    turkey,
                    country: None,
                    landmarks,
                    area: 400.0,
                    is_part: false,
                    settled: None,
                    grid_levels: grid,
                    grid_levels_near: None,
                    guess: false,
                    shops_in: 0,
                    outline: None,
                },
            )
            .style
        };
        assert_eq!(f(true, 0, Some(5.0)), "apartment");
        assert_eq!(f(true, 0, Some(2.0)), "plain");
        assert_ne!(f(true, HISTORIC_QUARTER, Some(5.0)), "apartment");
        assert_eq!(f(false, 0, Some(5.0)), "plain");
        assert_eq!(f(true, 0, None), "plain");
    }
    use super::*;

    #[test]
    fn a_shop_mapped_inside_gives_a_shop_front() {
        let set = StyleSet::default();
        let tags: Tags = [("building".to_string(), "yes".to_string())]
            .into_iter()
            .collect();
        let f = |shops_in: usize, landmarks: usize| {
            detect(
                &set,
                &Facts {
                    tags: &tags,
                    worship: false,
                    levels: 4.0,
                    levels_known: true,
                    zone: None,
                    neighbours: 10,
                    neighbour_area: 200.0,
                    turkey: true,
                    country: Some("TR"),
                    landmarks,
                    area: 200.0,
                    is_part: false,
                    settled: None,
                    grid_levels: None,
                    grid_levels_near: None,
                    guess: true,
                    shops_in,
                    outline: None,
                },
            )
        };
        let c = f(2, 0);
        assert_eq!(c.style, "shop_apartment");
        assert_eq!(c.reason, "2 shops mapped inside");
        assert_eq!(f(0, 0).style, "apartment");
        assert_ne!(f(2, HISTORIC_QUARTER).style, "shop_apartment");
    }

    #[test]
    fn town_blocks_are_guessed_only_where_footprint_and_neighbours_say_so() {
        let set = StyleSet::default();
        let tags: Tags = [("building".to_string(), "yes".to_string())]
            .into_iter()
            .collect();
        let f = |area: f64, neighbours: usize, guess: bool, grid: Option<f64>| {
            detect(
                &set,
                &Facts {
                    tags: &tags,
                    worship: false,
                    levels: 3.0,
                    levels_known: false,
                    zone: None,
                    neighbours,
                    neighbour_area: 300.0,
                    turkey: true,
                    country: Some("TR"),
                    landmarks: 0,
                    area,
                    is_part: false,
                    settled: None,
                    grid_levels: grid,
                    grid_levels_near: None,
                    guess,
                    shops_in: 0,
                    outline: None,
                },
            )
        };
        let c = f(400.0, 12, true, None);
        assert_eq!(c.style, "town_block");
        assert!(c.reason.starts_with("guessed"), "{}", c.reason);
        // small, alone, switched off, or a grid height that speaks: not guessed
        assert_ne!(f(150.0, 12, true, None).style, "town_block");
        assert_ne!(f(400.0, 3, true, None).style, "town_block");
        assert_ne!(f(400.0, 12, false, None).style, "town_block");
        assert_ne!(f(400.0, 12, true, Some(2.0)).style, "town_block");
    }

    #[test]
    fn buildings_measured_low_are_guessed_houses_or_warehouses() {
        let set = StyleSet::default();
        let tags: Tags = [("building".to_string(), "yes".to_string())]
            .into_iter()
            .collect();
        let fz = |area: f64,
                  grid: Option<f64>,
                  guess: bool,
                  landmarks: usize,
                  zone: Option<&'static str>| {
            detect(
                &set,
                &Facts {
                    tags: &tags,
                    worship: false,
                    levels: 3.0,
                    levels_known: false,
                    zone,
                    neighbours: 10,
                    neighbour_area: 300.0,
                    turkey: true,
                    country: Some("TR"),
                    landmarks,
                    area,
                    is_part: false,
                    settled: None,
                    grid_levels: grid,
                    grid_levels_near: None,
                    guess,
                    shops_in: 0,
                    outline: None,
                },
            )
        };
        let f = |area: f64, grid: Option<f64>, guess: bool, landmarks: usize| {
            fz(area, grid, guess, landmarks, None)
        };
        let c = f(150.0, Some(2.0), true, 0);
        assert_eq!(c.style, "house");
        assert!(c.reason.starts_with("guessed"), "{}", c.reason);
        assert_eq!(f(600.0, Some(1.0), true, 0).style, "industrial");
        // measured tall: a block of flats, not this guess
        assert_eq!(f(150.0, Some(4.0), true, 0).style, "apartment");
        // a shed, switched off, no grid height, a historic quarter: not guessed
        assert_eq!(f(30.0, Some(1.0), true, 0).style, "plain");
        assert_eq!(f(150.0, Some(2.0), false, 0).style, "plain");
        assert_eq!(f(150.0, None, true, 0).style, "plain");
        assert_ne!(f(150.0, Some(2.0), true, HISTORIC_QUARTER).style, "house");
        // in a residential area too; in a shopping or office area, not a house
        let r = fz(150.0, Some(2.0), true, 0, Some("residential"));
        assert!(
            r.style == "house" && r.reason.starts_with("guessed"),
            "{r:?}"
        );
        for z in ["retail", "commercial"] {
            assert!(!fz(60.0, Some(1.0), true, 0, Some(z))
                .reason
                .starts_with("guessed"));
        }
        // an industrial area's buildings are drawn by its land use (no guess), a small one
        // there is no house
        let i = fz(600.0, Some(1.0), true, 0, Some("industrial"));
        assert!(
            i.style == "industrial" && !i.reason.starts_with("guessed"),
            "{i:?}"
        );
        let small = fz(120.0, Some(2.0), true, 0, Some("industrial"));
        assert!(
            small.style != "house" && !small.reason.starts_with("guessed"),
            "{small:?}"
        );
    }

    fn tags(kv: &[(&str, &str)]) -> Tags {
        kv.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn land_use_and_types_pick_modern_styles() {
        let s = StyleSet::default();
        let d = |kv: &[(&str, &str)], zone: Option<&'static str>, area: f64| {
            let t = tags(kv);
            detect(
                &s,
                &Facts {
                    tags: &t,
                    worship: false,
                    levels: 3.0,
                    levels_known: false,
                    zone,
                    neighbours: 0,
                    neighbour_area: 0.0,
                    turkey: true,
                    country: Some("TR"),
                    landmarks: 0,
                    area,
                    is_part: false,
                    grid_levels: None,
                    grid_levels_near: None,
                    guess: false,
                    shops_in: 0,
                    outline: None,
                    settled: None,
                },
            )
            .style
        };
        assert_eq!(
            d(&[("building", "yes")], Some("industrial"), 400.0),
            "industrial"
        );
        assert_eq!(d(&[("building", "yes")], Some("grounds"), 900.0), "public");
        assert_eq!(d(&[("building", "yes")], Some("palace"), 900.0), "palace");
        assert_eq!(d(&[("building", "palace")], None, 900.0), "palace");
        let named = |n, k, v| d(&[("building", "yes"), ("name", n), (k, v)], None, 900.0);
        assert_eq!(named("Beylerbeyi Sarayı", "tourism", "museum"), "palace");
        assert_eq!(named("TOPKAPI SARAYI", "historic", "yes"), "palace");
        assert_ne!(named("Düğün Sarayı", "amenity", "events_venue"), "palace");
        // a kiosk in the gardens, and what says what it is, are not palaces
        assert_ne!(d(&[("building", "yes")], Some("palace"), 12.0), "palace");
        assert_ne!(
            d(&[("building", "church")], Some("palace"), 900.0),
            "palace"
        );
        assert_eq!(
            d(&[("building", "yes")], Some("retail"), 3000.0),
            "commercial"
        );
        assert_eq!(
            d(&[("building", "yes")], Some("residential"), 70.0),
            "house"
        );
        assert_eq!(d(&[("building", "warehouse")], None, 400.0), "industrial");
        // settlement age: a new district makes an untyped block a TOKİ-style block
        let t = tags(&[("building", "yes")]);
        let mut f = Facts {
            tags: &t,
            worship: false,
            levels: 3.0,
            levels_known: false,
            zone: None,
            neighbours: 4,
            neighbour_area: 600.0,
            turkey: true,
            country: Some("TR"),
            landmarks: 0,
            area: 700.0,
            is_part: false,
            settled: Some(2010),
            grid_levels: None,
            grid_levels_near: None,
            guess: false,
            shops_in: 0,
            outline: None,
        };
        assert_eq!(detect(&s, &f).style, "toki_block");
        f.settled = Some(1985); // an old town says nothing
        assert_eq!(detect(&s, &f).style, "plain");
        assert_eq!(d(&[("building", "office")], None, 400.0), "office");
        assert_eq!(d(&[("building", "school")], None, 400.0), "public");
        // a typed building keeps its type whatever area it stands in
        assert_eq!(
            d(&[("building", "house")], Some("industrial"), 90.0),
            "house"
        );
        let st = s.get("industrial");
        assert_eq!(
            (st.storey, st.default_storeys, st.ground),
            (Some(6.0), Some(1.0), Ground::Loading)
        );
    }

    #[test]
    fn builtins_parse_and_resolve_aliases() {
        let s = StyleSet::default();
        assert_eq!(s.styles.len(), 32);
        assert_eq!(s.find("greek_apartment").unwrap().id, "polykatoikia");
        assert_eq!(s.find("tbilisi_house").unwrap().id, "caucasus_house");
        assert_eq!(s.find("Islamic").unwrap().id, "mosque");
        assert_eq!(s.get("nope").id, "plain");
        assert_eq!(s.get("mosque").rows.len(), 5);
    }

    #[test]
    fn places_of_worship_follow_their_religion() {
        let set = StyleSet::default();
        let tags = |kv: &[(&str, &str)]| -> Tags {
            kv.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        let d = |t: &Tags, outline: Option<&Tags>, turkey: bool| {
            detect(
                &set,
                &Facts {
                    tags: t,
                    worship: true,
                    levels: 3.0,
                    levels_known: false,
                    zone: None,
                    neighbours: 0,
                    neighbour_area: 0.0,
                    turkey,
                    country: None,
                    landmarks: 0,
                    area: 400.0,
                    is_part: t.contains_key("building:part"),
                    outline,
                    settled: None,
                    grid_levels: None,
                    grid_levels_near: None,
                    guess: true,
                    shops_in: 0,
                },
            )
            .style
        };
        let part = tags(&[("building:part", "yes")]);
        let duomo = tags(&[("building", "cathedral")]);
        let mosque = tags(&[("building", "mosque")]);
        // the parts of Messina's cathedral are a church's, not a mosque's
        assert_eq!(d(&part, Some(&duomo), false), "church");
        assert_eq!(d(&part, Some(&mosque), true), "mosque");
        let sophia = tags(&[("building", "church"), ("religion", "muslim")]);
        assert_eq!(d(&sophia, None, true), "mosque");
        assert_eq!(d(&tags(&[("building", "synagogue")]), None, true), "plain");
        let jewish = tags(&[("building", "yes"), ("religion", "jewish")]);
        assert_eq!(d(&jewish, None, true), "plain");
        // nothing said: a mosque in Turkey, no guess elsewhere
        let bare = tags(&[("building", "yes"), ("amenity", "place_of_worship")]);
        assert_eq!(d(&bare, None, true), "mosque");
        assert_eq!(d(&bare, None, false), "plain");
    }

    #[test]
    fn old_towers_arches_and_arenas_by_their_tags() {
        let t = |v: &[(&str, &str)]| -> Tags {
            v.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        // Galata; a tower of concrete to send from; a stone house
        let galata = [
            ("building", "yes"),
            ("man_made", "tower"),
            ("material", "stone"),
        ];
        assert!(old_tower(&t(&galata)));
        assert!(!old_tower(&t(&[
            ("man_made", "tower"),
            ("material", "concrete")
        ])));
        assert!(!old_tower(&t(&[
            ("building", "yes"),
            ("material", "stone")
        ])));
        assert!(no_windows(&t(&[("building", "triumphal_arch")])));
        assert!(no_windows(&t(&[
            ("building:part", "yes"),
            ("windows", "no")
        ])));
        assert!(!no_windows(&t(&[("building", "yes")])));
        assert!(StyleSet::default().styles.contains_key("stone_tower"));
    }

    #[test]
    fn a_high_rise_has_windows_though_it_is_a_sight() {
        let t = |v: &[(&str, &str)]| -> Tags {
            v.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        // the Empire State Building
        let sight = [("building", "yes"), ("tourism", "attraction")];
        let with = |k: &str, v: &str| t(&[&sight[..], &[(k, v)]].concat());
        assert_eq!(high_rise(&with("building:levels", "102")), Some(102));
        // a low sight, one with no storeys in the map, a tower to look from, a church
        assert_eq!(high_rise(&with("building:levels", "4")), None);
        assert_eq!(high_rise(&t(&sight)), None);
        for kind in ["tower", "church", "mausoleum"] {
            let o = t(&[("building", kind), ("building:levels", "30")]);
            assert_eq!(high_rise(&o), None, "{kind}");
        }
        let radio = t(&[
            ("building", "yes"),
            ("building:levels", "12"),
            ("man_made", "tower"),
        ]);
        assert_eq!(high_rise(&radio), None);
        // the style it gets, drawn as one outline and as a part of it
        let set = StyleSet::default();
        let d = |tags: &Tags, outline: Option<&Tags>, levels: f64| {
            detect(
                &set,
                &Facts {
                    tags,
                    worship: false,
                    levels,
                    levels_known: true,
                    zone: None,
                    neighbours: 0,
                    neighbour_area: 0.0,
                    turkey: false,
                    country: None,
                    landmarks: 0,
                    area: 2000.0,
                    is_part: outline.is_some(),
                    outline,
                    settled: None,
                    grid_levels: None,
                    grid_levels_near: None,
                    guess: true,
                    shops_in: 0,
                },
            )
            .style
        };
        let empire = with("building:levels", "102");
        let part = t(&[("building:part", "yes"), ("height", "320")]);
        assert_eq!(d(&empire, None, 102.0), "office");
        assert_eq!(d(&part, Some(&empire), 90.0), "office");
        assert_eq!(d(&part, Some(&t(&sight)), 90.0), "plain");
        let glass = with("building:material", "glass");
        assert_eq!(d(&part, Some(&glass), 90.0), "office");
        assert!(glass_walls(&glass));
        assert!(!glass_walls(&with("building:material", "stone")));
    }

    #[test]
    fn a_tall_building_in_a_tall_quarter_is_no_old_house() {
        let set = StyleSet::default();
        let d = |own: Option<f64>, near: Option<f64>, guess: bool, shops_in: usize, wood: bool| {
            let mut t: Tags = [("building".to_string(), "yes".to_string())].into();
            if wood {
                t.insert("building:material".into(), "wood".into());
            }
            detect(
                &set,
                &Facts {
                    tags: &t,
                    worship: false,
                    levels: 3.0,
                    levels_known: false,
                    zone: None,
                    neighbours: 20,
                    neighbour_area: 150.0,
                    turkey: true,
                    country: Some("TR"),
                    landmarks: 9,
                    area: 180.0,
                    is_part: false,
                    outline: None,
                    settled: None,
                    grid_levels: own,
                    grid_levels_near: near,
                    guess,
                    shops_in,
                },
            )
            .style
        };
        assert_eq!(d(Some(6.0), Some(5.5), true, 0, false), "apartment");
        assert_eq!(d(Some(6.0), Some(5.5), true, 2, false), "shop_apartment");
        // one tall reading among low ones, a low one among tall ones, no reading
        assert_eq!(d(Some(6.0), Some(3.0), true, 0, false), "ottoman_house");
        assert_eq!(d(Some(3.0), Some(5.5), true, 0, false), "ottoman_house");
        assert_eq!(d(None, None, true, 0, false), "ottoman_house");
        // switched off; and a timber house by the map stays one (the rule for timber comes
        // first: this holds the order of the two)
        assert_eq!(d(Some(6.0), Some(5.5), false, 0, false), "ottoman_house");
        assert_eq!(d(Some(6.0), Some(5.5), true, 0, true), "ottoman_house");
    }

    #[test]
    fn an_unknown_building_in_a_park_is_drawn_plain() {
        let set = StyleSet::default();
        let d = |kv: &[(&str, &str)], zone: Option<&str>| {
            let t: Tags = kv
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            detect(
                &set,
                &Facts {
                    tags: &t,
                    worship: false,
                    levels: 3.0,
                    levels_known: true,
                    zone,
                    neighbours: 2,
                    neighbour_area: 800.0,
                    turkey: true,
                    country: Some("TR"),
                    landmarks: 1,
                    area: 1500.0,
                    is_part: false,
                    outline: None,
                    settled: None,
                    grid_levels: None,
                    grid_levels_near: None,
                    guess: true,
                    shops_in: 0,
                },
            )
            .style
        };
        let yes = [("building", "yes"), ("height", "9.5")];
        // the galleries round Anıtkabir's court
        assert_eq!(d(&yes, Some("park")), "plain");
        assert_eq!(d(&yes, None), "apartment");
        // what the map says still counts
        assert_eq!(d(&[("building", "apartments")], Some("park")), "apartment");
        assert_eq!(
            d(&[("building", "yes"), ("tourism", "museum")], Some("park")),
            "public"
        );
    }

    #[test]
    fn parts_follow_their_outline_and_public_uses_are_public() {
        let set = StyleSet::default();
        let tags = |kv: &[(&str, &str)]| -> Tags {
            kv.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        let d = |t: &Tags, outline: Option<&Tags>, area: f64, landmarks: usize| {
            detect(
                &set,
                &Facts {
                    tags: t,
                    worship: false,
                    levels: 7.0,
                    levels_known: true,
                    zone: None,
                    neighbours: 3,
                    neighbour_area: 300.0,
                    turkey: true,
                    country: Some("TR"),
                    landmarks,
                    area,
                    is_part: t.contains_key("building:part"),
                    outline,
                    settled: None,
                    grid_levels: None,
                    grid_levels_near: None,
                    guess: true,
                    shops_in: 0,
                },
            )
            .style
        };
        let part = tags(&[("building:part", "yes"), ("height", "22")]);
        // Anıtkabir: columns of a tomb, not blocks of flats
        let tomb = tags(&[("building", "yes"), ("historic", "tomb")]);
        assert!(windowless_monument(&tomb));
        let turbe = tags(&[
            ("building", "yes"),
            ("historic", "tomb"),
            ("name", "Yeşil Türbe"),
        ]);
        assert!(!windowless_monument(&turbe));
        assert_eq!(d(&part, Some(&tomb), 6.0, 0), "plain");
        // a part of an office block or a hospital is one too; of an unknown one, as before
        let office = tags(&[("building", "office")]);
        assert_eq!(d(&part, Some(&office), 300.0, 0), "office");
        let hospital = tags(&[("building", "yes"), ("amenity", "hospital")]);
        assert_eq!(d(&part, Some(&hospital), 300.0, 0), "public");
        let yes = tags(&[("building", "yes")]);
        assert_eq!(d(&part, Some(&yes), 300.0, 0), d(&part, None, 300.0, 0));
        // what the part says itself wins
        let own = tags(&[("building:part", "industrial")]);
        assert_ne!(d(&own, Some(&tomb), 300.0, 0), "plain");
        // a museum or a town hall on a building of no type is no block of flats
        for (k, v) in [
            ("tourism", "museum"),
            ("amenity", "townhall"),
            ("office", "government"),
        ] {
            let t = tags(&[("building", "yes"), (k, v)]);
            assert_eq!(d(&t, None, 900.0, 0), "public", "{k}={v}");
        }
    }

    #[test]
    fn countries_around_turkey() {
        // the game's cities outside Turkey, and a few beyond the map
        for (lat, lon, iso) in [
            (33.5138, 36.2765, "SY"), // Şam
            (36.2021, 37.1343, "SY"), // Halep
            (33.3152, 44.3661, "IQ"), // Bağdat
            (36.3456, 43.1575, "IQ"), // Musul
            (33.8938, 35.5018, "LB"), // Beyrut
            (32.5568, 35.8469, "JO"), // İrbid
            (32.7940, 34.9896, "IL"), // Hayfa
            (38.0800, 46.2919, "IR"), // Tebriz
            (40.1792, 44.4991, "AM"), // Erivan
            (41.7151, 44.8271, "GE"), // Tiflis
            (41.6168, 41.6367, "GE"), // Batum
            (40.6828, 46.3606, "AZ"), // Gence
            (39.2089, 45.4122, "AZ"), // Nahçıvan
            (43.2141, 27.9147, "BG"), // Varna
            (35.1856, 33.3823, "CY"), // Lefkoşa
            (34.9182, 33.6233, "CY"), // Larnaka
            (36.4341, 28.2176, "GR"), // Rodos
            (39.1101, 26.5547, "GR"), // Midilli
            (37.9838, 23.7275, "GR"), // Atina
            (24.7136, 46.6753, "SA"), // Riyad
            (43.0367, 44.6678, "RU"), // Vladikavkaz
            (41.0082, 28.9784, "TR"), // İstanbul
        ] {
            assert_eq!(country(lat, lon), Some(iso), "{lat},{lon}");
        }
        assert_eq!(country(48.8566, 2.3522), None); // Paris: outside the table
    }

    #[test]
    fn regional_styles_outside_turkey() {
        let s = StyleSet::default();
        let d = |kv: &[(&str, &str)], c: &'static str, levels: Option<f64>, area: f64| {
            let t = tags(kv);
            detect(
                &s,
                &Facts {
                    tags: &t,
                    worship: false,
                    levels: levels.unwrap_or(3.0),
                    levels_known: levels.is_some(),
                    zone: None,
                    neighbours: 0,
                    neighbour_area: 0.0,
                    turkey: false,
                    country: Some(c),
                    landmarks: 0,
                    area,
                    is_part: false,
                    grid_levels: None,
                    grid_levels_near: None,
                    guess: false,
                    shops_in: 0,
                    outline: None,
                    settled: None,
                },
            )
            .style
        };
        let b = |v| [("building", v)];
        assert_eq!(d(&b("apartments"), "GR", Some(5.0), 400.0), "polykatoikia");
        assert_eq!(d(&b("house"), "CY", None, 120.0), "mediterranean_house");
        assert_eq!(d(&b("yes"), "SY", Some(6.0), 350.0), "arab_block");
        assert_eq!(d(&b("yes"), "IQ", None, 90.0), "arab_house");
        assert_eq!(d(&b("house"), "LB", None, 140.0), "lebanese_house");
        assert_eq!(d(&b("yes"), "IR", None, 300.0), "iran_brick");
        assert_eq!(d(&b("apartments"), "GE", Some(9.0), 600.0), "soviet_panel");
        assert_eq!(d(&b("house"), "GE", None, 120.0), "caucasus_house");
        assert_eq!(d(&b("apartments"), "AM", Some(4.0), 500.0), "armenian_tuff");
        // types with their own style keep it; Turkey keeps its rules
        assert_eq!(d(&b("industrial"), "SY", None, 900.0), "industrial");
        assert_eq!(d(&b("apartments"), "TR", Some(5.0), 400.0), "apartment");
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
                    zone: None,
                    neighbours: 0,
                    neighbour_area: 0.0,
                    turkey: true,
                    country: Some("TR"),
                    landmarks: 0,
                    area: 150.0,
                    is_part: false,
                    grid_levels: None,
                    grid_levels_near: None,
                    guess: false,
                    shops_in: 0,
                    outline: None,
                    settled: None,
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
        // hotels, public institutions and small service buildings
        assert_eq!(d(&[("building", "hotel")], false, 6.0, true).style, "hotel");
        assert_eq!(
            d(
                &[("building", "yes"), ("tourism", "hotel")],
                false,
                5.0,
                true
            )
            .style,
            "hotel"
        );
        assert_eq!(
            d(&[("building", "library")], false, 2.0, true).style,
            "public"
        );
        // a medrese run as a hotel is still a medrese
        let medrese = [
            ("building", "yes"),
            ("name", "Cedid Mehmet Efendi Medresesi"),
            ("tourism", "hotel"),
        ];
        assert_eq!(d(&medrese, false, 2.0, true).style, "kulliye");
        let booth = d(&[("building", "security_booth")], false, 1.0, true);
        assert_eq!(booth.style, "plain");
        assert!(booth.confidence >= MIN_CONFIDENCE);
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
            "ottoman_house"
        );
        assert_eq!(
            d(
                &[
                    ("building", "yes"),
                    ("name", "Cedid Mehmet Efendi Medresesi")
                ],
                false,
                2.0,
                false
            )
            .style,
            "kulliye"
        );
        assert_eq!(
            d(
                &[("building", "yes"), ("building:material", "wood")],
                false,
                2.0,
                true
            )
            .style,
            "ottoman_house"
        );
        assert!(
            in_turkey(41.0054, 28.9768) && in_turkey(38.35, 38.32) && in_turkey(39.765, 30.522)
        );
        assert!(!in_turkey(45.46, 9.19) && !in_turkey(37.98, 23.73));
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

#[cfg(test)]
mod language_tests {
    use super::*;

    #[test]
    fn offices_need_a_tag_or_a_real_office_district() {
        let s = StyleSet::default();
        let d = |kv: &[(&str, &str)],
                 zone: Option<&'static str>,
                 levels: Option<f64>,
                 area: f64,
                 nb: (usize, f64)| {
            let t: Tags = kv
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            detect(
                &s,
                &Facts {
                    tags: &t,
                    worship: false,
                    levels: levels.unwrap_or(3.0),
                    levels_known: levels.is_some(),
                    zone,
                    neighbours: nb.0,
                    neighbour_area: nb.1,
                    turkey: true,
                    landmarks: 0,
                    area,
                    is_part: false,
                    grid_levels: None,
                    grid_levels_near: None,
                    guess: false,
                    shops_in: 0,
                    outline: None,
                    settled: None,
                    country: Some("TR"),
                },
            )
            .style
        };
        let yes = [("building", "yes")];
        // an office tag on the outline wins anywhere, a government office does not
        assert_eq!(
            d(
                &[("building", "yes"), ("office", "company")],
                None,
                None,
                300.0,
                (0, 0.0)
            ),
            "office"
        );
        assert_eq!(
            d(
                &[("building", "yes"), ("building:office", "yes")],
                None,
                None,
                300.0,
                (0, 0.0)
            ),
            "office"
        );
        assert_ne!(
            d(
                &[("building", "yes"), ("office", "government")],
                None,
                None,
                300.0,
                (0, 0.0)
            ),
            "office"
        );
        // a 6-storey block on a shopping street stays shops-below, flats-above
        assert_eq!(
            d(&yes, Some("commercial"), Some(6.0), 300.0, (5, 250.0)),
            "shop_apartment"
        );
        // the same height with a big footprint among big neighbours is an office
        assert_eq!(
            d(&yes, Some("commercial"), Some(6.0), 900.0, (5, 800.0)),
            "office"
        );
        // towers are offices
        assert_eq!(
            d(&yes, Some("commercial"), Some(12.0), 300.0, (0, 0.0)),
            "office"
        );
        // an untyped building with neighbours outside any zone is not called commercial
        assert_ne!(d(&yes, None, None, 200.0, (3, 400.0)), "commercial");
    }

    #[test]
    fn modern_buildings_are_not_ottoman_houses() {
        let s = StyleSet::default();
        let d = |kv: &[(&str, &str)], levels: Option<f64>, settled: Option<u16>| {
            let t: Tags = kv
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            detect(
                &s,
                &Facts {
                    tags: &t,
                    worship: false,
                    levels: levels.unwrap_or(2.0),
                    levels_known: levels.is_some(),
                    zone: None,
                    neighbours: 0,
                    neighbour_area: 0.0,
                    turkey: true,
                    landmarks: 0,
                    area: 150.0,
                    is_part: false,
                    grid_levels: None,
                    grid_levels_near: None,
                    guess: false,
                    shops_in: 0,
                    outline: None,
                    settled,
                    country: Some("TR"),
                },
            )
            .style
        };
        let old = [("building", "yes"), ("historic", "yes")];
        assert_eq!(d(&old, Some(2.0), None), "ottoman_house");
        assert_ne!(
            d(
                &[
                    ("building", "yes"),
                    ("historic", "yes"),
                    ("tourism", "hotel")
                ],
                None,
                None
            ),
            "ottoman_house"
        );
        assert_ne!(d(&old, Some(5.0), None), "ottoman_house");
        assert_ne!(d(&old, None, Some(1990)), "ottoman_house");
    }

    #[test]
    fn turkish_pack_with_floors_sides_and_draws() {
        let pack = r##"{
            "kimlik": "deneme",
            "ad": "Deneme evi",
            "akslar": {"en_az": 2.5, "en_cok": 3.0},
            "pencereler": {"bicim": "yuvarlak_kemer", "açık": true},
            "zemin": "dükkan",
            "katlar": [
                {"katlar": "0", "cephe": "ön", "dizilim": "pencere kapı pencere"},
                {"katlar": "1+", "tekrar": "pencere balkon"}
            ],
            "cepheler": {"arka": {"zemin": "pencereler"}},
            "cati": {"bicim": "etiket(roof:shape) | kırma:1 | düz:1"},
            "renkler": ["#ffffff:3", "#000000"]
        }"##;
        let mut set = StyleSet::default();
        set.add_json(pack).unwrap();
        let s = set.get("deneme");
        assert_eq!(s.shape, Shape::RoundArch);
        assert!(s.open_bays, "açık = open");
        assert_eq!(s.ground, Ground::Shopfront);
        assert_eq!(s.palette.len(), 4);
        assert_eq!(s.floors.len(), 2);
        assert!(s.dynamic);
        let back = &s.side_styles.iter().find(|x| x.0 == Side::Back).unwrap().1;
        assert_eq!(back.ground, Ground::Windows);
        // centred pattern: the door stays in the middle of 7 bays
        let r = &s.floors[0];
        let bays: Vec<Bay> = (0..7).map(|k| r.bay(k, 7)).collect();
        assert_eq!(bays[3], Bay::Door);
        assert!(bays.iter().filter(|b| **b == Bay::Door).count() == 1);
        assert_eq!(s.floors[1].bay(3, 6), Bay::Balcony);
        // the map tag wins; else a weighted draw that stays the same for the same building
        let tags: Tags = [("roof:shape".to_string(), "gabled".to_string())]
            .into_iter()
            .collect();
        assert_eq!(s.resolve(5, &tags).roof.as_deref(), Some("gabled"));
        let a = s.resolve(9, &Tags::new()).roof;
        assert_eq!(a, s.resolve(9, &Tags::new()).roof);
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..40 {
            seen.insert(s.resolve(seed, &Tags::new()).roof.unwrap_or_default());
        }
        assert!(seen.contains("hipped") && seen.contains("flat"), "{seen:?}");
    }
}
