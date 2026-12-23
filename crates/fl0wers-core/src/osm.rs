// SPDX-License-Identifier: MIT OR Apache-2.0
//! Minimal OpenStreetMap XML (.osm) reader.
//!
//! Reads nodes, ways and their tags. Only what the level builder needs:
//! buildings (closed ways), roads (`highway=*`) and tree points (`natural=tree`).

use quick_xml::events::Event;
use quick_xml::Reader;
use quick_xml::XmlVersion;
use std::collections::{BTreeMap, HashMap};

pub type Tags = HashMap<String, String>;

#[derive(Debug, Clone)]
pub struct Node {
    pub lat: f64,
    pub lon: f64,
    pub tags: Tags,
}

#[derive(Debug, Clone)]
pub struct Way {
    pub id: i64,
    pub refs: Vec<i64>,
    pub tags: Tags,
}

#[derive(Debug, Clone)]
pub struct Member {
    pub kind: String,
    pub id: i64,
    pub role: String,
}

#[derive(Debug, Clone)]
pub struct Relation {
    pub id: i64,
    pub members: Vec<Member>,
    pub tags: Tags,
}

#[derive(Debug, Default, Clone)]
pub struct OsmData {
    pub nodes: BTreeMap<i64, Node>, // ordered: keeps output deterministic
    pub ways: Vec<Way>,
    pub relations: Vec<Relation>,
    /// The area the file was cut for (`<bounds>`): min lat, min lon, max lat, max lon.
    pub bounds: Option<[f64; 4]>,
    /// Nodes left out for lying far away from the rest of the map (see `drop_far`).
    pub far_dropped: usize,
}

#[derive(Debug)]
pub struct OsmError(pub String);

impl std::fmt::Display for OsmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "OSM: {}", self.0)
    }
}
impl std::error::Error for OsmError {}

fn attr(e: &quick_xml::events::BytesStart, key: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key)
        .and_then(|a| {
            a.normalized_value(XmlVersion::Implicit1_0)
                .ok()
                .map(|v| v.into_owned())
        })
}

/// Whether a number the map gives can be true. A slip of the hand (`layer=99999`, a road a
/// thousand kilometres wide, `direction=nan`) is no fact: the tag is left out, as if it were not
/// there. What is no number at all is left for whoever reads the tag.
fn can_be(k: &str, v: &str) -> bool {
    let most = match k {
        // the highest building stands 828 m, the highest mast 700
        "height" | "min_height" | "roof:height" | "est_height" | "building:height" => 1000.0,
        "building:levels" | "building:min_level" | "roof:levels" => 250.0,
        "layer" | "level" => 200.0,
        "lanes" | "lanes:forward" | "lanes:backward" => 40.0,
        "width" | "est_width" | "sidewalk:width" => 2000.0,
        "direction" | "roof:direction" | "angle" | "roof:angle" => 720.0,
        "capacity" | "step_count" | "rows" | "seats" | "voltage" | "cables" | "tracks" => 1e7,
        "diameter" | "length" | "diameter_crown" | "circumference" => 1e5,
        _ => return true,
    };
    match v
        .trim()
        .trim_end_matches(['m', '\'', '"', ' '])
        .parse::<f64>()
    {
        // (`layer` and `level` go below the ground, the rest of them do not)
        Ok(n) => n.is_finite() && n.abs() <= most,
        Err(_) => true,
    }
}

/// Parse an .osm XML document.
pub fn parse(xml: &str) -> Result<OsmData, OsmError> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut data = OsmData::default();
    // What we are currently inside of: a node (id) or a way.
    let mut cur_node: Option<(i64, Node)> = None;
    let mut cur_way: Option<Way> = None;
    let mut cur_rel: Option<Relation> = None;

    loop {
        let ev = reader.read_event().map_err(|e| {
            OsmError(format!(
                "XML error at byte {}: {e}",
                reader.buffer_position()
            ))
        })?;
        match ev {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let is_empty = matches!(ev, Event::Empty(_));
                match e.name().as_ref() {
                    "node" => {
                        let id = attr(e, "id").and_then(|v| v.parse().ok());
                        // a coordinate that is no place on Earth (nan, 1e308) drops the node
                        let lat = attr(e, "lat")
                            .and_then(|v| v.parse().ok())
                            .filter(|v: &f64| v.abs() <= 90.0);
                        let lon = attr(e, "lon")
                            .and_then(|v| v.parse().ok())
                            .filter(|v: &f64| v.abs() <= 180.0);
                        if let (Some(id), Some(lat), Some(lon)) = (id, lat, lon) {
                            let n = Node {
                                lat,
                                lon,
                                tags: Tags::new(),
                            };
                            if is_empty {
                                data.nodes.insert(id, n);
                            } else {
                                cur_node = Some((id, n));
                            }
                        }
                    }
                    "bounds" => {
                        let g = |k: &str| attr(e, k).and_then(|v| v.parse::<f64>().ok());
                        if let (Some(a), Some(b), Some(c), Some(d)) =
                            (g("minlat"), g("minlon"), g("maxlat"), g("maxlon"))
                        {
                            let on_earth = [a, c].iter().all(|v| v.abs() <= 90.0)
                                && [b, d].iter().all(|v| v.abs() <= 180.0);
                            if on_earth && a < c && b < d {
                                data.bounds = Some([a, b, c, d]);
                            }
                        }
                    }
                    "way" => {
                        let id = attr(e, "id").and_then(|v| v.parse().ok()).unwrap_or(0);
                        let w = Way {
                            id,
                            refs: Vec::new(),
                            tags: Tags::new(),
                        };
                        if is_empty {
                            data.ways.push(w);
                        } else {
                            cur_way = Some(w);
                        }
                    }
                    "relation" => {
                        let id = attr(e, "id").and_then(|v| v.parse().ok()).unwrap_or(0);
                        let r = Relation {
                            id,
                            members: Vec::new(),
                            tags: Tags::new(),
                        };
                        if is_empty {
                            data.relations.push(r);
                        } else {
                            cur_rel = Some(r);
                        }
                    }
                    "member" => {
                        if let Some(r) = cur_rel.as_mut() {
                            if let (Some(kind), Some(id)) =
                                (attr(e, "type"), attr(e, "ref").and_then(|v| v.parse().ok()))
                            {
                                r.members.push(Member {
                                    kind,
                                    id,
                                    role: attr(e, "role").unwrap_or_default(),
                                });
                            }
                        }
                    }
                    "nd" => {
                        if let (Some(w), Some(r)) = (
                            cur_way.as_mut(),
                            attr(e, "ref").and_then(|v| v.parse().ok()),
                        ) {
                            w.refs.push(r);
                        }
                    }
                    "tag" => {
                        let tag = attr(e, "k").zip(attr(e, "v"));
                        if let Some((k, v)) = tag.filter(|(k, v)| can_be(k, v)) {
                            if let Some(r) = cur_rel.as_mut() {
                                r.tags.insert(k, v);
                            } else if let Some(w) = cur_way.as_mut() {
                                w.tags.insert(k, v);
                            } else if let Some((_, n)) = cur_node.as_mut() {
                                n.tags.insert(k, v);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::End(ref e) => match e.name().as_ref() {
                "node" => {
                    if let Some((id, n)) = cur_node.take() {
                        data.nodes.insert(id, n);
                    }
                }
                "way" => {
                    if let Some(w) = cur_way.take() {
                        data.ways.push(w);
                    }
                }
                "relation" => {
                    if let Some(r) = cur_rel.take() {
                        data.relations.push(r);
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    if data.nodes.is_empty() {
        return Err(OsmError(
            "no nodes found (is this an .osm XML file?)".into(),
        ));
    }
    data.far_dropped = drop_far(&mut data.nodes);
    Ok(data)
}

/// Leave out nodes far away from the rest of the map: one stray point 20 degrees off would
/// stretch the level's area over half a continent and stall the build. Far means more than
/// three times the distance from the map's middle (its median point) that 95 in 100 nodes
/// stay within, and at least half a degree (about 50 km): a few stray points go, a whole
/// province's villages stay. This holds with `--whole-file` too: keeping such a point is
/// what stalls the build. Returns how many were left out.
pub fn drop_far(nodes: &mut BTreeMap<i64, Node>) -> usize {
    if nodes.len() < 3 {
        return 0;
    }
    let median = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let lat0 = median(nodes.values().map(|n| n.lat).collect());
    let lon0 = median(nodes.values().map(|n| n.lon).collect());
    let k = lat0.to_radians().cos().max(0.01);
    let dist = |n: &Node| {
        // the shorter way round in longitude
        let mut dl = (n.lon - lon0).abs();
        if dl > 180.0 {
            dl = 360.0 - dl;
        }
        (n.lat - lat0).hypot(dl * k)
    };
    let mut ds: Vec<f64> = nodes.values().map(dist).collect();
    ds.sort_by(f64::total_cmp);
    let p95 = ds[(ds.len() - 1) * 95 / 100];
    let limit = (p95 * 3.0).max(0.5);
    let before = nodes.len();
    nodes.retain(|_, n| dist(n) <= limit);
    before - nodes.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK: &str = r#"<node id="1" lat="38.35" lon="38.31"/><node id="2" lat="38.3502" lon="38.31"/>
<node id="3" lat="38.3502" lon="38.3102"/><node id="4" lat="38.35" lon="38.3102"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="building" v="yes"/></way>"#;

    #[test]
    fn numbers_that_cannot_be_are_left_out() {
        for (k, v) in [
            ("layer", "99999"),
            ("width", "1e9"),
            ("direction", "nan"),
            ("height", "inf"),
            ("height", "99999 m"),
            ("lanes", "1e9"),
        ] {
            assert!(!can_be(k, v), "{k}={v}");
        }
        for (k, v) in [
            ("layer", "-2"),
            ("width", "3.5 m"),
            ("direction", "NE"),
            ("height", "828"),
            ("height", "12'6\""),
            ("name", "99999999"),
            ("addr:housenumber", "nan"),
        ] {
            assert!(can_be(k, v), "{k}={v}");
        }
    }

    #[test]
    fn coordinates_off_the_earth_drop_their_node() {
        for bad in ["nan", "NaN", "inf", "-inf", "1e308", "91", "-90.5"] {
            let xml = format!(
                r#"<osm>{BLOCK}<node id="9" lat="{bad}" lon="38.31"/><node id="8" lat="38.35" lon="{bad}"/></osm>"#
            );
            let d = parse(&xml).unwrap();
            assert!(!d.nodes.contains_key(&9), "{bad}");
            // a bad lon: 91 and -90.5 are fine longitudes
            assert!(!d.nodes.contains_key(&8), "{bad}");
            // 91 and -90.5 are real longitudes, only far from this map: node 8 goes as a stray
            // point (counted, warned about), the rest as no place on Earth (not counted)
            let far = usize::from(bad == "91" || bad == "-90.5");
            assert_eq!(d.far_dropped, far, "{bad}");
        }
        // bounds that are no place on Earth are ignored, not trusted
        let xml = format!(
            r#"<osm><bounds minlat="nan" minlon="38" maxlat="39" maxlon="39"/><bounds minlat="38" minlon="38" maxlat="1e308" maxlon="39"/>{BLOCK}</osm>"#
        );
        assert!(parse(&xml).unwrap().bounds.is_none());
        // and the build of such a file runs to the end
        let xml = format!(r#"<osm>{BLOCK}<node id="9" lat="nan" lon="1e308"/></osm>"#);
        let (_, st) = crate::build_from_osm(&xml, &Default::default()).unwrap();
        assert_eq!(st.buildings, 1);
    }

    #[test]
    fn a_node_far_from_the_map_is_left_out_with_a_warning() {
        for far in [("58.35", "38.31"), ("38.35", "78.31"), ("-80", "-170")] {
            let xml = format!(
                r#"<osm>{BLOCK}<node id="9" lat="{}" lon="{}"><tag k="amenity" v="bench"/></node></osm>"#,
                far.0, far.1
            );
            let d = parse(&xml).unwrap();
            assert_eq!(d.far_dropped, 1, "{far:?}");
            assert!(!d.nodes.contains_key(&9));
            let t = std::time::Instant::now();
            let (_, st) = crate::build_from_osm(&xml, &Default::default()).unwrap();
            assert!(t.elapsed().as_secs() < 5, "{far:?}: {:?}", t.elapsed());
            assert_eq!(st.far_nodes_dropped, 1);
            assert_eq!(st.buildings, 1);
        }
        // a big map keeps its far corners: two towns 1.5 degrees apart (the smaller with
        // fewer points)
        let xml = format!(
            r#"<osm>{BLOCK}<node id="11" lat="39.85" lon="38.31"/><node id="12" lat="39.8502" lon="38.31"/><node id="13" lat="39.8502" lon="38.3102"/></osm>"#
        );
        assert_eq!(parse(&xml).unwrap().far_dropped, 0);
    }
}
