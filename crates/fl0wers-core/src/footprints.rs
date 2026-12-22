// SPDX-License-Identifier: MIT OR Apache-2.0
//! Building footprints from outside OpenStreetMap (Microsoft Global ML Building Footprints)
//! for buildings the map lacks: whole villages and new districts are often missing from OSM.
//!
//! A footprint is added only where the map has no building: if its middle, or most of its
//! inner points, fall inside a mapped building, or a mapped building's middle falls inside it,
//! the map's building wins. Added outlines become ordinary `building=yes` ways (negative ids),
//! tagged with their source, so every later step (styles, heights, damage) treats them alike.

use crate::osm::{Node, OsmData, Tags, Way};
use std::collections::HashMap;

/// One outline: (lat, lon) points of the outer ring, and a height if the source has one.
#[derive(Debug, Clone, PartialEq)]
pub struct Footprint {
    pub ring: Vec<[f64; 2]>,
    pub height: Option<f64>,
}

/// What merging did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Merge {
    pub added: usize,
    /// Already on the map (overlapping a mapped building).
    pub on_map: usize,
    /// Too small, too big or broken outlines.
    pub dropped: usize,
    /// Bridges over water, taken for buildings by the source.
    pub bridges: usize,
}

/// Tag value of `fl0wers:footprint` on added ways.
pub const SOURCE_TAG: &str = "fl0wers:footprint";

type P = [f64; 2];

fn inside(p: P, poly: &[P]) -> bool {
    let mut c = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            c = !c;
        }
        j = i;
    }
    c
}

fn area(poly: &[P]) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

fn centroid(poly: &[P]) -> P {
    let n = poly.len() as f64;
    [
        poly.iter().map(|p| p[0]).sum::<f64>() / n,
        poly.iter().map(|p| p[1]).sum::<f64>() / n,
    ]
}

type Boxed = ([f64; 4], Vec<(P, P)>);

/// Pieces of an outline with the box round them.
fn boxed(s: Vec<(P, P)>) -> Boxed {
    let b = s.iter().flat_map(|(a, b)| [a, b]).fold(
        [f64::MAX, f64::MAX, f64::MIN, f64::MIN],
        |b, p| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        },
    );
    (b, s)
}

/// The map's bridges and what they may cross, for outlines a satellite saw on a bridge.
#[derive(Default)]
struct Crossings {
    /// Middle line piece and half width.
    decks: Vec<(P, P, f64)>,
    /// Decks mapped as an outline (`man_made=bridge`).
    slabs: Vec<Vec<P>>,
    /// Water areas: their box and the pieces of their shores, islands' included.
    lakes: Vec<Boxed>,
    /// Rivers and canals as a line, with half their width.
    streams: Vec<(P, P, f64)>,
    coast: Option<crate::sea::Coast>,
    /// The 50 m squares with a bridge in them, for a quick no.
    near: std::collections::HashSet<(i64, i64)>,
}

fn square(p: P) -> (i64, i64) {
    ((p[0] / 50.0).floor() as i64, (p[1] / 50.0).floor() as i64)
}

impl Crossings {
    fn new(osm: &OsmData, ways: &HashMap<i64, &Way>, xy: &dyn Fn([f64; 2]) -> P) -> Crossings {
        let mut c = Crossings::default();
        let line = |refs: &[i64]| -> Vec<P> {
            refs.iter()
                .filter_map(|r| osm.nodes.get(r).map(|n| xy([n.lat, n.lon])))
                .collect()
        };
        let num = |t: &Tags, k: &str| t.get(k).and_then(|v| v.trim().parse::<f64>().ok());
        let pieces = |l: &[P]| l.windows(2).map(|s| (s[0], s[1])).collect::<Vec<_>>();
        let is = |t: &Tags, k: &str, v: &str| t.get(k).is_some_and(|x| x == v);
        let lake = |t: &Tags| {
            is(t, "natural", "water") || is(t, "waterway", "riverbank") || is(t, "waterway", "dock")
        };
        let mut coast = Vec::new();
        for w in &osm.ways {
            let t = &w.tags;
            let on_bridge = t.get("bridge").is_some_and(|v| v != "no")
                && (t.contains_key("highway") || t.contains_key("railway"));
            if is(t, "man_made", "bridge") && w.refs.first() == w.refs.last() {
                c.slabs.push(line(&w.refs));
            } else if on_bridge {
                let lanes = num(t, "lanes").map(|n| n * 3.5);
                let wide = num(t, "width").or(lanes).unwrap_or(8.0).clamp(3.0, 60.0);
                for (a, b) in pieces(&line(&w.refs)) {
                    // (a pavement each side, and the outline is a few metres off at best)
                    c.decks.push((a, b, wide / 2.0 + 4.0));
                }
            } else if lake(t) && w.refs.first() == w.refs.last() {
                c.lakes.push(boxed(pieces(&line(&w.refs))));
            } else if is(t, "natural", "coastline") {
                coast.push(line(&w.refs));
            } else if let Some(d) = match t.get("waterway").map(String::as_str) {
                Some("river") => Some(12.0),
                Some("canal") => Some(6.0),
                Some("stream" | "drain" | "ditch") => Some(2.0),
                _ => None,
            } {
                let half = num(t, "width").unwrap_or(d) / 2.0;
                for (a, b) in pieces(&line(&w.refs)) {
                    c.streams.push((a, b, half));
                }
            }
        }
        if c.decks.is_empty() && c.slabs.is_empty() {
            return Crossings::default();
        }
        for r in osm.relations.iter().filter(|r| lake(&r.tags)) {
            let s: Vec<(P, P)> = r
                .members
                .iter()
                .filter(|m| m.kind == "way")
                .filter_map(|m| ways.get(&m.id))
                .flat_map(|w| pieces(&line(&w.refs)))
                .collect();
            c.lakes.push(boxed(s));
        }
        let boxes = c
            .decks
            .iter()
            .map(|(a, b, half)| (boxed(vec![(*a, *b)]).0, *half))
            .chain(c.slabs.iter().map(|s| (boxed(pieces(s)).0, 0.0)));
        for (b, half) in boxes {
            let (p, q) = (
                square([b[0] - half, b[1] - half]),
                square([b[2] + half, b[3] + half]),
            );
            c.near
                .extend((p.0..=q.0).flat_map(|x| (p.1..=q.1).map(move |y| (x, y))));
        }
        c.coast = (!coast.is_empty()).then(|| crate::sea::Coast::new(coast));
        c
    }

    fn wet(&self, p: P) -> bool {
        self.lakes.iter().any(|(b, s)| {
            p[0] >= b[0]
                && p[0] <= b[2]
                && p[1] >= b[1]
                && p[1] <= b[3]
                && s.iter()
                    .filter(|(a, b)| {
                        (a[1] > p[1]) != (b[1] > p[1])
                            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
                    })
                    .count()
                    % 2
                    == 1
        }) || self
            .streams
            .iter()
            .any(|(a, b, half)| crate::build::seg_dist(*a, *b, p) < *half)
            || self.coast.as_ref().is_some_and(|c| c.signed(p) < 0.0)
    }

    /// Whether the outline `ring` (inner points `probes`) is a bridge over water: most of it
    /// lies on a deck, and some of it over water. A house under a viaduct has no water.
    fn takes(&self, ring: &[P], probes: &[P]) -> bool {
        if !probes.iter().any(|p| self.near.contains(&square(*p))) {
            return false;
        }
        let on = |p: &P| {
            self.decks
                .iter()
                .any(|(a, b, half)| crate::build::seg_dist(*a, *b, *p) < *half)
                || self.slabs.iter().any(|s| s.len() > 2 && inside(*p, s))
        };
        probes.iter().filter(|p| on(p)).count() * 2 > probes.len() && {
            // along the sides too: a long outline has its corners ashore
            let n = ring.len();
            let sides = (0..n).flat_map(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % n]);
                (0..8).map(move |k| {
                    let t = k as f64 / 8.0;
                    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
                })
            });
            probes.iter().copied().chain(sides).any(|p| self.wet(p))
        }
    }
}

/// Add the footprints the map lacks to `osm`. `label` goes into the source tags
/// (e.g. "microsoft").
pub fn merge(osm: &mut OsmData, extra: &[Footprint], label: &str) -> Merge {
    let mut st = Merge::default();
    if extra.is_empty() {
        return st;
    }
    // local metres around the extras' middle
    let (mut la, mut lo, mut k) = (0.0_f64, 0.0_f64, 0.0_f64);
    for f in extra {
        for p in &f.ring {
            la += p[0];
            lo += p[1];
            k += 1.0;
        }
    }
    let (la0, lo0) = (la / k.max(1.0), lo / k.max(1.0));
    let kx = 111_195.0 * la0.to_radians().cos();
    let xy = |p: [f64; 2]| -> P { [(p[1] - lo0) * kx, (p[0] - la0) * 111_195.0] };

    // mapped buildings in a 50 m grid
    const CELL: f64 = 50.0;
    let key = |p: P| ((p[0] / CELL).floor() as i64, (p[1] / CELL).floor() as i64);
    let mut mapped: Vec<Vec<P>> = Vec::new();
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut add_ring = |ring: Vec<P>, mapped: &mut Vec<Vec<P>>| {
        if ring.len() < 3 {
            return;
        }
        let i = mapped.len();
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for p in &ring {
            x0 = x0.min(p[0]);
            y0 = y0.min(p[1]);
            x1 = x1.max(p[0]);
            y1 = y1.max(p[1]);
        }
        mapped.push(ring);
        let (a, b) = (key([x0, y0]), key([x1, y1]));
        for gx in a.0..=b.0 {
            for gy in a.1..=b.1 {
                grid.entry((gx, gy)).or_default().push(i);
            }
        }
    };
    let ring_of = |refs: &[i64]| -> Option<Vec<P>> {
        let pts: Option<Vec<P>> = refs
            .iter()
            .map(|r| osm.nodes.get(r).map(|n| xy([n.lat, n.lon])))
            .collect();
        pts.filter(|v| v.len() >= 4).map(|mut v| {
            v.pop();
            v
        })
    };
    let ways: HashMap<i64, &Way> = osm.ways.iter().map(|w| (w.id, w)).collect();
    for w in &osm.ways {
        let t = &w.tags;
        if (t.contains_key("building") || t.contains_key("building:part"))
            && w.refs.first() == w.refs.last()
        {
            if let Some(r) = ring_of(&w.refs) {
                add_ring(r, &mut mapped);
            }
        }
    }
    for r in &osm.relations {
        if !r.tags.contains_key("building") {
            continue;
        }
        for m in r
            .members
            .iter()
            .filter(|m| m.kind == "way" && m.role != "inner")
        {
            if let Some(ring) = ways.get(&m.id).and_then(|w| ring_of(&w.refs)) {
                add_ring(ring, &mut mapped);
            }
        }
    }

    let crossings = Crossings::new(osm, &ways, &xy);
    let mut next_node = osm.nodes.keys().next().copied().unwrap_or(0).min(0) - 1_000_000;
    let mut next_way = osm.ways.iter().map(|w| w.id).min().unwrap_or(0).min(0) - 1_000_000;
    for f in extra {
        let mut ring: Vec<P> = f.ring.iter().map(|p| xy(*p)).collect();
        if ring.len() >= 2 && ring.first() == ring.last() {
            ring.pop();
        }
        let a = area(&ring).abs();
        if ring.len() < 3 || !(10.0..=50_000.0).contains(&a) || !a.is_finite() {
            st.dropped += 1;
            continue;
        }
        let c = centroid(&ring);
        // inner probes: the middle and each corner pulled 60 % of the way to the middle
        let probes: Vec<P> = std::iter::once(c)
            .chain(
                ring.iter()
                    .map(|p| [c[0] + (p[0] - c[0]) * 0.4, c[1] + (p[1] - c[1]) * 0.4]),
            )
            .collect();
        let near: Vec<usize> = {
            let (mut v, (cx, cy)) = (Vec::new(), key(c));
            for gx in cx - 1..=cx + 1 {
                for gy in cy - 1..=cy + 1 {
                    if let Some(ids) = grid.get(&(gx, gy)) {
                        v.extend_from_slice(ids);
                    }
                }
            }
            v.sort_unstable();
            v.dedup();
            v
        };
        let taken = near.iter().any(|&i| {
            let m = &mapped[i];
            let hits = probes.iter().filter(|p| inside(**p, m)).count();
            inside(c, m) || hits * 2 > probes.len() || inside(centroid(m), &ring)
        });
        if taken {
            st.on_map += 1;
            continue;
        }
        if crossings.takes(&ring, &probes) {
            st.bridges += 1;
            continue;
        }
        // keep it: as nodes + a closed way
        let mut refs = Vec::with_capacity(f.ring.len() + 1);
        let pts: Vec<[f64; 2]> = {
            let mut v = f.ring.clone();
            if v.len() >= 2 && v.first() == v.last() {
                v.pop();
            }
            v
        };
        for p in &pts {
            next_node -= 1;
            osm.nodes.insert(
                next_node,
                Node {
                    lat: p[0],
                    lon: p[1],
                    tags: Tags::new(),
                },
            );
            refs.push(next_node);
        }
        refs.push(refs[0]);
        let mut tags = Tags::new();
        tags.insert("building".into(), "yes".into());
        tags.insert(SOURCE_TAG.into(), label.into());
        if let Some(h) = f.height.filter(|h| *h > 2.0 && *h < 400.0) {
            tags.insert("height".into(), format!("{h:.1}"));
        }
        next_way -= 1;
        osm.ways.push(Way {
            id: next_way,
            refs,
            tags,
        });
        st.added += 1;
    }
    st
}

/// (lat, lon) of the first coordinate pair after `"coordinates"`, read without parsing JSON.
fn first_point(line: &str) -> Option<[f64; 2]> {
    let i = line.find("\"coordinates\"")?;
    let rest = &line[i + 13..];
    let start = rest.find(|c: char| c == '-' || c.is_ascii_digit())?;
    let rest = &rest[start..];
    let mut it = rest.split([',', ']']);
    let lon: f64 = it.next()?.trim().parse().ok()?;
    let lat: f64 = it.next()?.trim().parse().ok()?;
    Some([lat, lon])
}

/// Footprints from Microsoft's GeoJSON-lines files (one feature per line, as in their
/// `*.csv.gz` downloads, already unzipped), keeping those whose middle is in `bbox`
/// (south, west, north, east).
pub fn parse_geojsonl(text: &str, bbox: [f64; 4]) -> Vec<Footprint> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // quick look at the first point before reading the whole line (files hold a whole
        // 78 km tile; most lines are far away)
        if let Some(p) = first_point(line) {
            let m = 0.01;
            if p[0] < bbox[0] - m || p[0] > bbox[2] + m || p[1] < bbox[1] - m || p[1] > bbox[3] + m
            {
                continue;
            }
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let g = &v["geometry"];
        let ring = match g["type"].as_str() {
            Some("Polygon") => &g["coordinates"][0],
            Some("MultiPolygon") => &g["coordinates"][0][0],
            _ => continue,
        };
        let Some(pts) = ring.as_array().map(|a| {
            a.iter()
                .filter_map(|p| Some([p[1].as_f64()?, p[0].as_f64()?]))
                .collect::<Vec<[f64; 2]>>()
        }) else {
            continue;
        };
        if pts.len() < 4 {
            continue;
        }
        let n = pts.len() as f64;
        let (la, lo) = (
            pts.iter().map(|p| p[0]).sum::<f64>() / n,
            pts.iter().map(|p| p[1]).sum::<f64>() / n,
        );
        if la < bbox[0] || la > bbox[2] || lo < bbox[1] || lo > bbox[3] {
            continue;
        }
        let height = v["properties"]["height"].as_f64().filter(|h| *h > 0.0);
        out.push(Footprint { ring: pts, height });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn osm_with_building() -> OsmData {
        // a 20 m x 20 m building at about (39.92, 32.85)
        let xml = r#"<osm>
<node id="1" lat="39.92000" lon="32.85000"/><node id="2" lat="39.92000" lon="32.85023"/>
<node id="3" lat="39.92018" lon="32.85023"/><node id="4" lat="39.92018" lon="32.85000"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="building" v="house"/></way>
</osm>"#;
        crate::osm::parse(xml).unwrap()
    }

    #[test]
    fn a_bridge_over_water_is_no_building() {
        // a road bridge running east over a river, and the same road's viaduct on dry land
        let mut osm = crate::osm::parse(
            r#"<osm>
<node id="1" lat="39.9200" lon="32.8500"/><node id="2" lat="39.9200" lon="32.8512"/>
<node id="3" lat="39.9200" lon="32.8530"/><node id="4" lat="39.9200" lon="32.8542"/>
<node id="5" lat="39.9150" lon="32.8506"/><node id="6" lat="39.9250" lon="32.8506"/>
<way id="10"><nd ref="1"/><nd ref="2"/><tag k="highway" v="secondary"/><tag k="bridge" v="yes"/></way>
<way id="11"><nd ref="3"/><nd ref="4"/><tag k="highway" v="secondary"/><tag k="bridge" v="viaduct"/></way>
<way id="12"><nd ref="5"/><nd ref="6"/><tag k="waterway" v="river"/></way>
</osm>"#,
        )
        .unwrap();
        let extra = [
            outline(39.91996, 32.8506, 9.0), // on the bridge, over the river
            outline(39.91996, 32.8536, 9.0), // on the viaduct, no water
            outline(39.92060, 32.8506, 9.0), // by the river, no bridge
        ];
        let st = merge(&mut osm, &extra, "microsoft");
        assert_eq!((st.added, st.bridges), (2, 1));
    }

    fn outline(lat: f64, lon: f64, m: f64) -> Footprint {
        let dla = m / 111_195.0;
        let dlo = m / (111_195.0 * lat.to_radians().cos());
        Footprint {
            ring: vec![
                [lat, lon],
                [lat, lon + dlo],
                [lat + dla, lon + dlo],
                [lat + dla, lon],
                [lat, lon],
            ],
            height: None,
        }
    }

    #[test]
    fn adds_only_what_the_map_lacks() {
        let mut osm = osm_with_building();
        let extra = vec![
            // the same building, slightly shifted (as a satellite outline would be)
            outline(39.92002, 32.85002, 19.0),
            // a building 100 m east that the map lacks
            outline(39.92000, 32.85120, 12.0),
            // a sliver
            outline(39.92050, 32.85050, 2.0),
        ];
        let st = merge(&mut osm, &extra, "microsoft");
        assert_eq!(
            st,
            Merge {
                added: 1,
                on_map: 1,
                dropped: 1,
                bridges: 0
            }
        );
        let added: Vec<&Way> = osm
            .ways
            .iter()
            .filter(|w| w.tags.contains_key(SOURCE_TAG))
            .collect();
        assert_eq!(added.len(), 1);
        assert_eq!(added[0].tags["building"], "yes");
        assert_eq!(added[0].refs.first(), added[0].refs.last());
        assert!(
            added[0].id < 0
                && added[0]
                    .refs
                    .iter()
                    .all(|r| *r < 0 && osm.nodes.contains_key(r))
        );
        // and the whole thing builds, with the extra building in it
        let (_, st) = crate::build::build(&osm, &Default::default());
        assert_eq!(st.buildings, 2);
    }

    #[test]
    fn small_mapped_building_inside_a_big_outline_also_counts_as_mapped() {
        let mut osm = osm_with_building();
        let st = merge(&mut osm, &[outline(39.91990, 32.84990, 45.0)], "microsoft");
        assert_eq!(st.on_map, 1);
    }

    #[test]
    fn reads_microsoft_lines() {
        let text = concat!(
            r#"{"type": "Feature", "properties": { "height": -1.0, "confidence": -1.0},"geometry": {"type": "Polygon","coordinates": [[[38.30, 38.35], [38.3001, 38.35], [38.3001, 38.3501], [38.30, 38.3501], [38.30, 38.35]]]}}"#,
            "\n",
            r#"{"type": "Feature", "properties": { "height": 7.5},"geometry": {"type": "Polygon","coordinates": [[[39.0, 38.35], [39.0001, 38.35], [39.0001, 38.3501], [39.0, 38.3501], [39.0, 38.35]]]}}"#,
            "\nnot json\n"
        );
        let all = parse_geojsonl(text, [38.0, 38.0, 39.0, 40.0]);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].ring[0], [38.35, 38.30]); // (lat, lon)
        assert_eq!(all[0].height, None);
        assert_eq!(all[1].height, Some(7.5));
        assert_eq!(parse_geojsonl(text, [38.0, 38.0, 39.0, 38.5]).len(), 1);
    }
}
