// SPDX-License-Identifier: MIT OR Apache-2.0
//! Statues drawn like the real ones: pose (standing, raised arm, seated, on horseback, a
//! group, a bust), size, pedestal and material, read from the map's tags and name, from
//! Wikidata, and from a statue settings file (`heykel ayarı`) that can correct any of it.
//!
//! The result goes to the prop library as extra tags (`fl0wers:heykel`, `fl0wers:heykel:boy`,
//! ...); `props/props.toml` picks the script by pose and fills its sizes and colours.
//!
//! A settings file is JSON (Turkish or English keys):
//! ```json
//! {"heykeller": [
//!   {"osm": "node/123", "poz": "atli", "boy": 9.5, "kaide": 4.0, "malzeme": "bronz"},
//!   {"wikidata": "Q6084", "poz": "selam"},
//!   {"ad": "Zafer Anıtı", "poz": "grup", "basamak": true, "kaide_ton": "acik"},
//!   {"osm": "way/77", "poz": "yok"}
//! ]}
//! ```
//! `poz`: ayakta | selam | oturan | atli | grup | bust | yok (draw nothing); `boy`: total height
//! with the pedestal (m); `kaide`: pedestal height (m); `basamak`: steps under the pedestal;
//! `malzeme`: bronz | patina | tas | mermer | beton | altin | celik; `kaide_ton`: koyu | orta |
//! acik | mermer or 0-1; `kaide_en`: pedestal width as a share of the figure's height;
//! `figur`: people in a group (2-5).

use crate::osm::Tags;
use serde_json::Value;

/// The pose a statue is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pose {
    Standing,
    RaisedArm,
    Seated,
    Equestrian,
    Group,
    Bust,
    /// An animal (the Kadıköy bull, a horse without a rider, a lion...).
    Animal,
    /// Not a figure: a mast, a ship's frame, an abstract form.
    Abstract,
    /// Leave it out (the settings say it is not a statue, or the map models it already).
    Nothing,
}

impl Pose {
    pub fn word(self) -> &'static str {
        match self {
            Pose::Standing => "ayakta",
            Pose::RaisedArm => "selam",
            Pose::Seated => "oturan",
            Pose::Equestrian => "atli",
            Pose::Group => "grup",
            Pose::Bust => "bust",
            Pose::Animal => "hayvan",
            Pose::Abstract => "yontu",
            Pose::Nothing => "yok",
        }
    }

    pub fn parse(s: &str) -> Option<Pose> {
        Some(match fold(s).as_str() {
            "ayakta" | "standing" | "statue" => Pose::Standing,
            "selam" | "kolu_kalkik" | "raised_arm" | "pointing" | "saluting" => Pose::RaisedArm,
            "oturan" | "seated" | "sitting" => Pose::Seated,
            "atli" | "equestrian" | "horse" => Pose::Equestrian,
            "grup" | "group" => Pose::Group,
            "bust" | "bust_" | "bust." => Pose::Bust,
            "hayvan" | "animal" => Pose::Animal,
            "yontu" | "soyut" | "abstract" | "sculpture" => Pose::Abstract,
            "yok" | "none" | "no" => Pose::Nothing,
            _ => return None,
        })
    }

    /// Height with the pedestal (m) and the pedestal's share of it, when nothing says.
    fn defaults(self) -> (f64, f64) {
        match self {
            Pose::Standing => (6.0, 0.4),
            Pose::RaisedArm => (7.0, 0.4),
            Pose::Seated => (5.0, 0.35),
            Pose::Equestrian => (8.0, 0.38),
            Pose::Group => (9.0, 0.35),
            Pose::Bust => (2.6, 0.66),
            Pose::Animal => (2.4, 0.2),
            Pose::Abstract => (3.5, 0.08),
            Pose::Nothing => (0.0, 0.0),
        }
    }
}

/// Lowercase ASCII with Turkish letters folded, for matching names and words.
fn fold(s: &str) -> String {
    s.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'ç' => 'c',
            'ğ' => 'g',
            'ı' | 'i' | 'î' => 'i',
            'ö' => 'o',
            'ş' => 's',
            'ü' | 'û' => 'u',
            'â' => 'a',
            ' ' | '-' => '_',
            c => c,
        })
        .collect()
}

/// Figure colour (linear RGB) and metalness for a material word.
pub fn material(word: &str) -> Option<([f64; 3], f64)> {
    let w = fold(word);
    Some(if w.contains("patina") || w.contains("verdigris") {
        ([0.33, 0.45, 0.38], 0.55)
    } else if w.contains("bronz") || w.contains("bronze") || w.contains("tunc") {
        ([0.36, 0.27, 0.17], 0.85)
    } else if w.contains("mermer") || w.contains("marble") {
        ([0.92, 0.91, 0.88], 0.0)
    } else if w.contains("altin") || w.contains("gold") || w.contains("yaldiz") {
        ([0.85, 0.65, 0.25], 0.9)
    } else if w.contains("celik")
        || w.contains("steel")
        || w.contains("metal")
        || w.contains("demir")
    {
        ([0.62, 0.63, 0.65], 0.85)
    } else if w.contains("beton") || w.contains("concrete") {
        ([0.6, 0.6, 0.58], 0.0)
    } else if w.contains("tas")
        || w.contains("stone")
        || w.contains("granit")
        || w.contains("granite")
        || w.contains("limestone")
        || w.contains("kirectasi")
    {
        ([0.68, 0.65, 0.58], 0.0)
    } else {
        return None;
    })
}

/// One statue as it will be drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Statue {
    pub pose: Pose,
    /// Height with the pedestal (m).
    pub height: f64,
    /// Pedestal height (m).
    pub pedestal: f64,
    pub steps: bool,
    /// Pedestal width as a share of the figure's height.
    pub pedestal_width: f64,
    pub colour: [f64; 3],
    pub metal: f64,
    /// Pedestal lightness, 0 dark granite to 1 white marble.
    pub pedestal_tone: f64,
    /// Figures in a group (2-5).
    pub figures: u8,
    /// Where each choice came from, for the report.
    pub why: String,
}

impl Statue {
    /// The extra tags the prop library reads.
    pub fn tags(&self) -> Vec<(String, String)> {
        let k = |s: &str| format!("fl0wers:heykel:{s}");
        let share = if self.height > 0.0 {
            (self.pedestal / self.height).clamp(0.05, 0.75)
        } else {
            0.4
        };
        vec![
            ("fl0wers:heykel".into(), self.pose.word().into()),
            (k("boy"), format!("{:.2}", self.height)),
            (k("kaide"), format!("{share:.3}")),
            (k("basamak"), if self.steps { "1" } else { "0" }.into()),
            (k("kaide_en"), format!("{:.3}", self.pedestal_width)),
            (k("cr"), format!("{:.3}", self.colour[0])),
            (k("cg"), format!("{:.3}", self.colour[1])),
            (k("cb"), format!("{:.3}", self.colour[2])),
            (k("metal"), format!("{:.2}", self.metal)),
            (k("ton"), format!("{:.2}", self.pedestal_tone)),
            (k("figur"), self.figures.to_string()),
        ]
    }
}

/// What Wikidata says about a statue (filled by the caller that can reach the network).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WikidataFacts {
    /// English labels of its "instance of" classes (e.g. "equestrian statue").
    pub kinds: Vec<String>,
    pub height: Option<f64>,
    /// English labels of its materials.
    pub materials: Vec<String>,
}

/// One entry of a statue settings file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    pub osm: Option<String>,
    pub wikidata: Option<String>,
    pub name: Option<String>,
    pub pose: Option<Pose>,
    pub height: Option<f64>,
    pub pedestal: Option<f64>,
    pub steps: Option<bool>,
    pub material: Option<String>,
    pub pedestal_tone: Option<f64>,
    pub pedestal_width: Option<f64>,
    pub figures: Option<u8>,
}

/// The statue settings (`heykel ayarı`) plus what Wikidata said, by Wikidata id.
#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub entries: Vec<Entry>,
    pub wikidata: std::collections::HashMap<String, WikidataFacts>,
}

fn tone_of(v: &Value) -> Option<f64> {
    if let Some(x) = v.as_f64() {
        return Some(x.clamp(0.0, 1.0));
    }
    Some(match fold(v.as_str()?).as_str() {
        "koyu" | "dark" | "granit" | "granite" => 0.1,
        "orta" | "medium" | "tas" | "stone" => 0.35,
        "acik" | "light" => 0.7,
        "mermer" | "marble" | "beyaz" | "white" => 0.95,
        _ => return None,
    })
}

impl Settings {
    /// Read a settings file (Turkish or English keys).
    pub fn parse(text: &str) -> Result<Settings, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("heykel ayarı: {e}"))?;
        let list = v
            .get("heykeller")
            .or_else(|| v.get("statues"))
            .and_then(|l| l.as_array())
            .ok_or("heykel ayarı: \"heykeller\" listesi yok / no \"statues\" list")?;
        let mut entries = Vec::new();
        for (i, e) in list.iter().enumerate() {
            let get = |a: &str, b: &str| e.get(a).or_else(|| e.get(b));
            let s = |a: &str, b: &str| get(a, b).and_then(|x| x.as_str()).map(String::from);
            let n = |a: &str, b: &str| get(a, b).and_then(|x| x.as_f64());
            let pose = match s("poz", "pose") {
                Some(p) => Some(Pose::parse(&p).ok_or_else(|| {
                    format!("heykel ayarı, {}. kayıt: bilinmeyen poz '{p}'", i + 1)
                })?),
                None => None,
            };
            let en = Entry {
                osm: s("osm", "osm"),
                wikidata: s("wikidata", "wikidata"),
                name: s("ad", "name"),
                pose,
                height: n("boy", "height"),
                pedestal: n("kaide", "pedestal"),
                steps: get("basamak", "steps").and_then(|x| x.as_bool()),
                material: s("malzeme", "material"),
                pedestal_tone: get("kaide_ton", "pedestal_tone").and_then(tone_of),
                pedestal_width: n("kaide_en", "pedestal_width"),
                figures: n("figur", "figures").map(|f| f.round().clamp(2.0, 5.0) as u8),
            };
            if en.osm.is_none() && en.wikidata.is_none() && en.name.is_none() {
                return Err(format!(
                    "heykel ayarı, {}. kayıt: osm, wikidata ya da ad gerekli",
                    i + 1
                ));
            }
            if let Some(m) = &en.material {
                if material(m).is_none() {
                    return Err(format!(
                        "heykel ayarı, {}. kayıt: bilinmeyen malzeme '{m}'",
                        i + 1
                    ));
                }
            }
            entries.push(en);
        }
        Ok(Settings {
            entries,
            wikidata: Default::default(),
        })
    }

    /// The settings entry for an object: by OSM id, else Wikidata id, else name.
    fn entry(&self, t: &Tags, osm: &str) -> Option<&Entry> {
        let wd = t.get("wikidata");
        let name = t.get("name").map(|n| fold(n));
        self.entries
            .iter()
            .find(|e| e.osm.as_deref() == Some(osm))
            .or_else(|| {
                self.entries
                    .iter()
                    .find(|e| e.wikidata.is_some() && e.wikidata.as_ref() == wd)
            })
            .or_else(|| {
                self.entries
                    .iter()
                    .find(|e| e.name.as_ref().map(|n| fold(n)) == name && name.is_some())
            })
    }

    /// How to draw a map object as a statue, or None when it is not one.
    pub fn describe(&self, t: &Tags, osm: &str) -> Option<Statue> {
        let entry = self.entry(t, osm);
        let facts = t.get("wikidata").and_then(|q| self.wikidata.get(q));
        let get = |k: &str| t.get(k).map(|s| s.as_str());
        let name = fold(get("name").unwrap_or(""));
        let has = |w: &[&str]| w.iter().any(|x| name.contains(x));
        // whole words of the name, for words that hide inside others (at, kus, fil)
        let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).collect();
        let word = |w: &[&str]| words.iter().any(|x| w.contains(x));
        let kinds: Vec<String> = facts
            .map(|f| f.kinds.iter().map(|k| fold(k)).collect())
            .unwrap_or_default();
        let kind = |w: &str| kinds.iter().any(|k| k.contains(w));
        let statue_tag = matches!(get("memorial"), Some("statue" | "bust"))
            || matches!(get("artwork_type"), Some("statue" | "bust"))
            || get("statue").is_some();
        // a work of art or a memorial at all (a metro entrance called "Heykel" is not)
        let art = matches!(get("historic"), Some("memorial" | "monument"))
            || get("memorial").is_some()
            || get("tourism") == Some("artwork")
            || get("artwork_type").is_some();
        let statue_name = art && (has(&["heykel", "statue", "bust"]) || has(&["ataturk"]));
        let statue_kind = art && (kind("statue") || kind("bust") || kind("sculpture group"));
        if entry.is_none() && !statue_tag && !statue_name && !statue_kind {
            return None;
        }
        // pose: settings, then Wikidata, then tags, then the name
        let mut why = Vec::new();
        let pose = if let Some(p) = entry.and_then(|e| e.pose) {
            why.push("poz: heykel ayarı".to_string());
            p
        } else if kind("equestrian") {
            why.push("poz: Wikidata (equestrian)".into());
            Pose::Equestrian
        } else if kind("bust") {
            why.push("poz: Wikidata (bust)".into());
            Pose::Bust
        } else if kind("seated") || kind("sitting") {
            why.push("poz: Wikidata (seated)".into());
            Pose::Seated
        } else if kind("group") {
            why.push("poz: Wikidata (group)".into());
            Pose::Group
        } else if matches!(get("memorial"), Some("bust")) || get("artwork_type") == Some("bust") {
            why.push("poz: bust etiketi".into());
            Pose::Bust
        } else if matches!(get("statue"), Some("equestrian"))
            || has(&["atli", "equestrian", "at_ustunde"])
        {
            why.push("poz: ad (atlı)".into());
            Pose::Equestrian
        } else if has(&["bust", "bust_"]) || name.contains("büst") {
            why.push("poz: ad (büst)".into());
            Pose::Bust
        } else if word(&[
            "boga",
            "bull",
            "kedi",
            "cat",
            "kopek",
            "dog",
            "aslan",
            "lion",
            "kaplan",
            "tiger",
            "kartal",
            "eagle",
            "geyik",
            "deer",
            "fil",
            "elephant",
            "ayi",
            "bear",
            "kurt",
            "wolf",
            "timsah",
            "crocodile",
            "kaplumbaga",
            "turtle",
            "marti",
            "kus",
            "bird",
            "balik",
            "fish",
            "inek",
            "cow",
            "koc",
            "ram",
            "keci",
            "goat",
            "deve",
            "camel",
            "at",
            "horse",
            "hayvan",
        ]) {
            why.push("poz: ad (hayvan)".into());
            Pose::Animal
        } else if word(&[
            "iskelet", "iskeleti", "direk", "diregi", "yelken", "kure", "kalp", "soyut",
            "abstract", "gemi", "ship", "mast", "sphere", "heart", "spiral", "halka", "ring",
        ]) {
            why.push("poz: ad (figür değil)".into());
            Pose::Abstract
        } else if has(&["oturan", "seated", "sitting"]) {
            why.push("poz: ad (oturan)".into());
            Pose::Seated
        } else if word(&["ve", "and"])
            || has(&[
                "grubu",
                "group",
                "zafer",
                "cumhuriyet_anit",
                "guven_anit",
                "kurtulus",
                "istiklal",
                "sehitler",
                "milli_mucadele",
            ])
        {
            why.push("poz: ad (çok figürlü anıt)".into());
            Pose::Group
        } else if has(&["selam", "gosteren", "isaret", "pointing", "salut"]) {
            why.push("poz: ad (kolu kalkık)".into());
            Pose::RaisedArm
        } else {
            why.push("poz: varsayılan (ayakta)".into());
            Pose::Standing
        };
        let (d_h, d_share) = pose.defaults();
        let num = |k: &str| crate::props::parse_length(get(k)?);
        let height = entry
            .and_then(|e| e.height)
            .inspect(|_| why.push("boy: heykel ayarı".into()))
            .or_else(|| num("height").inspect(|_| why.push("boy: harita".into())))
            .or_else(|| {
                facts
                    .and_then(|f| f.height)
                    .inspect(|_| why.push("boy: Wikidata".into()))
            })
            .unwrap_or(d_h)
            .clamp(1.2, 60.0);
        let pedestal = entry
            .and_then(|e| e.pedestal)
            .unwrap_or(height * d_share)
            .clamp(0.1, height * 0.8);
        let mat_word = entry
            .and_then(|e| e.material.clone())
            .or_else(|| get("material").map(String::from))
            .or_else(|| get("artwork:material").map(String::from))
            .or_else(|| facts.and_then(|f| f.materials.first().cloned()));
        let (colour, metal) = match mat_word.as_deref().and_then(material) {
            Some(m) => {
                why.push(format!("malzeme: {}", mat_word.unwrap_or_default()));
                m
            }
            None => material("bronz").unwrap(),
        };
        let steps = entry
            .and_then(|e| e.steps)
            .unwrap_or(matches!(pose, Pose::Group | Pose::Equestrian) || height >= 8.0);
        Some(Statue {
            pose,
            height,
            pedestal,
            steps,
            pedestal_width: entry
                .and_then(|e| e.pedestal_width)
                .unwrap_or(0.45)
                .clamp(0.2, 2.0),
            colour,
            metal,
            pedestal_tone: entry.and_then(|e| e.pedestal_tone).unwrap_or(0.3),
            figures: entry
                .and_then(|e| e.figures)
                .unwrap_or(if word(&["ve", "and"]) { 2 } else { 3 }),
            why: why.join("; "),
        })
    }

    /// A settings file listing `found` statues as they are drawn now, for people to correct.
    pub fn template(found: &[(String, String, Statue)]) -> String {
        let list: Vec<Value> = found
            .iter()
            .map(|(osm, name, s)| {
                serde_json::json!({
                    "osm": osm,
                    "ad": name,
                    "poz": s.pose.word(),
                    "boy": (s.height * 10.0).round() / 10.0,
                    "kaide": (s.pedestal * 10.0).round() / 10.0,
                    "basamak": s.steps,
                    "figur": s.figures,
                    "neden": s.why,
                })
            })
            .collect();
        serde_json::to_string_pretty(&serde_json::json!({ "heykeller": list })).unwrap_or_default()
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
    fn poses_from_tags_and_names() {
        let s = Settings::default();
        let pose = |kv: &[(&str, &str)]| s.describe(&tags(kv), "node/1").map(|x| x.pose);
        assert_eq!(
            pose(&[("historic", "memorial"), ("memorial", "statue")]),
            Some(Pose::Standing)
        );
        assert_eq!(
            pose(&[
                ("historic", "memorial"),
                ("memorial", "statue"),
                ("name", "Atlı Atatürk Heykeli")
            ]),
            Some(Pose::Equestrian)
        );
        assert_eq!(
            pose(&[
                ("historic", "monument"),
                ("name", "Zafer Anıtı ve Atatürk Heykeli")
            ]),
            Some(Pose::Group)
        );
        assert_eq!(
            pose(&[("historic", "memorial"), ("memorial", "bust")]),
            Some(Pose::Bust)
        );
        assert_eq!(
            pose(&[
                ("tourism", "artwork"),
                ("artwork_type", "statue"),
                ("name", "Oturan Atatürk")
            ]),
            Some(Pose::Seated)
        );
        assert_eq!(
            pose(&[("tourism", "artwork"), ("name", "Kadıköy Boğa Heykeli")]),
            Some(Pose::Animal)
        );
        assert_eq!(
            pose(&[("tourism", "artwork"), ("name", "Gemi İskeleti Heykeli")]),
            Some(Pose::Abstract)
        );
        assert_eq!(
            pose(&[
                ("tourism", "artwork"),
                ("name", "Atatürk ve İsmet İnönü Heykeli")
            ]),
            Some(Pose::Group)
        );
        // a person's name is not an animal ("Yunus", "Atilla")
        assert_eq!(
            pose(&[
                ("historic", "memorial"),
                ("memorial", "bust"),
                ("name", "Yunus Nadi")
            ]),
            Some(Pose::Bust)
        );
        // not a statue at all
        assert_eq!(
            pose(&[("railway", "subway_entrance"), ("name", "Heykel Girişi")]),
            None
        );
        assert_eq!(pose(&[("amenity", "fountain")]), None);
        // a museum house named after him is not a statue
        assert_eq!(
            pose(&[
                ("historic", "house"),
                ("tourism", "museum"),
                ("name", "Atatürk Evi")
            ]),
            None
        );
        assert_eq!(
            pose(&[("historic", "monument"), ("name", "Kadın Anıtı")]),
            None
        );
    }

    #[test]
    fn settings_and_wikidata_win() {
        let mut s = Settings::parse(
            r#"{"heykeller": [
                {"osm": "node/5", "poz": "selam", "boy": 11, "kaide": 5, "malzeme": "mermer", "kaide_ton": "koyu"},
                {"ad": "Güvenpark Anıtı", "poz": "grup"},
                {"osm": "way/9", "poz": "yok"}
            ]}"#,
        )
        .unwrap();
        let t = tags(&[
            ("historic", "memorial"),
            ("memorial", "statue"),
            ("height", "4"),
        ]);
        let a = s.describe(&t, "node/5").unwrap();
        assert_eq!((a.pose, a.height, a.pedestal), (Pose::RaisedArm, 11.0, 5.0));
        assert_eq!(a.colour, material("mermer").unwrap().0);
        assert!(a.pedestal_tone < 0.2);
        // the map's height when the settings give none
        assert_eq!(s.describe(&t, "node/6").unwrap().height, 4.0);
        // by name, with Turkish letters either way
        let g = tags(&[("historic", "monument"), ("name", "GUVENPARK ANITI")]);
        assert_eq!(s.describe(&g, "way/1").unwrap().pose, Pose::Group);
        assert_eq!(s.describe(&t, "way/9").unwrap().pose, Pose::Nothing);
        // Wikidata: an equestrian statue 5 m tall (the figure), made of bronze
        s.wikidata.insert(
            "Q1".into(),
            WikidataFacts {
                kinds: vec!["equestrian statue".into()],
                height: Some(5.0),
                materials: vec!["bronze".into()],
            },
        );
        let w = tags(&[("historic", "memorial"), ("wikidata", "Q1")]);
        let d = s.describe(&w, "node/7").unwrap();
        assert_eq!(d.pose, Pose::Equestrian);
        assert_eq!(d.height, 5.0);
        // the tags the prop library reads
        let k: Vec<String> = d.tags().into_iter().map(|(k, _)| k).collect();
        assert!(
            k.contains(&"fl0wers:heykel".to_string())
                && k.contains(&"fl0wers:heykel:cr".to_string())
        );
        // a bad pose is an error that says which entry
        assert!(
            Settings::parse(r#"{"heykeller": [{"osm": "node/1", "poz": "uçan"}]}"#)
                .unwrap_err()
                .contains("1. kayıt")
        );
    }
}
