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
                        let lat = attr(e, "lat").and_then(|v| v.parse().ok());
                        let lon = attr(e, "lon").and_then(|v| v.parse().ok());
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
                            if a < c && b < d {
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
                        if let (Some(k), Some(v)) = (attr(e, "k"), attr(e, "v")) {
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
    Ok(data)
}
