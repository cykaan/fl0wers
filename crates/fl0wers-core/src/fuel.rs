//! Fuel stations (`amenity=fuel`, a point or an area).
//!
//! The map almost never draws the pumps, and mostly gives a station as a single point. So
//! the pumps are guessed: a pump island at the foot of each column of the station's canopy
//! (where features.rs stands them: down its middle, every 8 m).
//!
//! - Under a mapped canopy (`building=roof`, or `man_made=canopy`, inside the station's area
//!   or, for a point, holding it, or within 30 m of it, 30 to 2500 m² in area and not given
//!   another use by the map: a bus stop's, a car park's).
//! - With none: a canopy is guessed too, 16 by 9 m, its long side along the nearest road
//!   (within 40 m), kept clear of every building and 3 m clear of the road (room for a
//!   sidewalk). For a point: in the forecourt between the road and the point (which often
//!   marks the shop), else further back, made smaller to fit down to two thirds. For an
//!   area: at its middle, made smaller to fit down to half. A station with no room for one,
//!   or a point with no road within 40 m, is left out and counted.
//!
//! Everything here is a guess, counted apart; `--no-guessed-fuel-stations` leaves it off.
//! Nothing for stations on a roof, on a bridge or underground.

use crate::build::Projection;
use crate::crossings::block;
use crate::features::{canopy_columns, inside, min_rect, seg_d};
use crate::mesh::Mesh;
use crate::osm::{OsmData, Tags};
use crate::power::beam;
use std::collections::BTreeMap;

type P2 = [f64; 2];
type P3 = [f64; 3];

const UP: P3 = [0.0, 0.0, 1.0];
/// A guessed canopy: length along the road, depth across it, clear height.
const CANOPY: (f64, f64, f64) = (16.0, 9.0, 5.0);

pub const PUMPS: &str = "fuel pumps, guessed (--no-guessed-fuel-stations)";
pub const CANOPIES: &str = "fuel station canopies, guessed (--no-guessed-fuel-stations)";
pub const NO_ROOM: &str = "fuel stations left out (no room beside the road for a canopy)";
pub const NO_ROAD: &str = "fuel stations left out (no road within 40 m to set a canopy by)";

#[derive(Default)]
pub struct Drawn {
    pub islands: Mesh,
    pub pumps: Mesh,
    pub faces: Mesh,
    pub canopy: Mesh,
    pub fascia: Mesh,
    pub columns: Mesh,
    pub counts: BTreeMap<&'static str, usize>,
}

fn on(t: &Tags, k: &str, v: &[&str]) -> bool {
    t.get(k).is_some_and(|x| v.contains(&x.as_str()))
}

fn off_ground(t: &Tags) -> bool {
    t.get("bridge").is_some_and(|v| v != "no")
        || t.get("tunnel").is_some_and(|v| v != "no")
        || on(t, "location", &["underground", "roof", "rooftop"])
        || t.get("layer")
            .and_then(|v| v.parse::<i32>().ok())
            .is_some_and(|l| l != 0)
        || t.get("level")
            .and_then(|v| v.split(';').next()?.trim().parse::<f64>().ok())
            .is_some_and(|l| l != 0.0)
}

fn area(r: &[P2]) -> f64 {
    let n = r.len();
    (0..n)
        .map(|i| {
            let (a, b) = (r[i], r[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        .abs()
        / 2.0
}

fn centroid(r: &[P2]) -> P2 {
    let n = r.len() as f64;
    let s = r.iter().fold([0.0, 0.0], |s, p| [s[0] + p[0], s[1] + p[1]]);
    [s[0] / n, s[1] / n]
}

/// The direction of a ring's longest side.
fn long_side(r: &[P2]) -> P2 {
    let n = r.len();
    let mut best = (0.0, [1.0, 0.0]);
    for i in 0..n {
        let (a, b) = (r[i], r[(i + 1) % n]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l > best.0 {
            best = (l, [(b[0] - a[0]) / l, (b[1] - a[1]) / l]);
        }
    }
    best.1
}

/// The corners of a `len` by `depth` box at `c`, long side along `u`.
fn rect(c: P2, u: P2, len: f64, depth: f64) -> [P2; 4] {
    let v = [-u[1], u[0]];
    let (a, b) = (len / 2.0, depth / 2.0);
    let at = |s: f64, t: f64| [c[0] + u[0] * s + v[0] * t, c[1] + u[1] * s + v[1] * t];
    [at(-a, -b), at(a, -b), at(a, b), at(-a, b)]
}

/// A ring's box: west, south, east, north.
fn bbox(r: &[P2]) -> [f64; 4] {
    r.iter()
        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        })
}

fn boxes_meet(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

/// Whether two rings overlap: a corner of one inside the other, or two sides crossing.
pub(crate) fn overlap(a: &[P2], b: &[P2]) -> bool {
    let cross = |o: P2, p: P2, q: P2| (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0]);
    let meets = |p1: P2, p2: P2, q1: P2, q2: P2| {
        (cross(p1, p2, q1) > 0.0) != (cross(p1, p2, q2) > 0.0)
            && (cross(q1, q2, p1) > 0.0) != (cross(q1, q2, p2) > 0.0)
    };
    if a.iter().any(|&p| inside(b, p)) || b.iter().any(|&p| inside(a, p)) {
        return true;
    }
    (0..a.len()).any(|i| {
        (0..b.len()).any(|j| meets(a[i], a[(i + 1) % a.len()], b[j], b[(j + 1) % b.len()]))
    })
}

/// A pump island at `q` along `u`: the pump a metre past `q`, and at `q`, with `column`,
/// a column of a guessed canopy up to that height (a mapped canopy brings its own).
fn island(d: &mut Drawn, q: P2, g: f64, u: P2, column: Option<f64>) {
    let v = [-u[1], u[0]];
    let (ua, va) = ([u[0], u[1], 0.0], [v[0], v[1], 0.0]);
    block(
        &mut d.islands,
        [q[0] + u[0] * 0.5, q[1] + u[1] * 0.5, g + 0.1],
        [ua, va, UP],
        [2.0, 0.6, 0.1],
    );
    // the pump, and its two faces (to the lanes on either side)
    let p = [q[0] + u[0] * 1.1, q[1] + u[1] * 1.1];
    block(
        &mut d.pumps,
        [p[0], p[1], g + 0.2 + 0.8],
        [ua, va, UP],
        [0.4, 0.25, 0.8],
    );
    for side in [-1.0, 1.0] {
        block(
            &mut d.faces,
            [
                p[0] + v[0] * 0.26 * side,
                p[1] + v[1] * 0.26 * side,
                g + 1.35,
            ],
            [ua, va, UP],
            [0.3, 0.01, 0.3],
        );
    }
    if let Some(h) = column {
        beam(
            &mut d.columns,
            [q[0], q[1], g + 0.2],
            [q[0], q[1], g + h],
            0.35,
        );
    }
    *d.counts.entry(PUMPS).or_default() += 1;
}

/// A guessed canopy `len` by `depth` at `c`, long side along `u`, `h` m clear, with pump
/// islands under it where its columns stand.
fn guessed(d: &mut Drawn, c: P2, g: f64, u: P2, [len, depth, h]: [f64; 3]) {
    let v = [-u[1], u[0]];
    let (ua, va) = ([u[0], u[1], 0.0], [v[0], v[1], 0.0]);
    for q in canopy_columns(c, u, len, depth) {
        island(d, q, g, u, Some(h));
    }
    block(
        &mut d.canopy,
        [c[0], c[1], g + h + 0.3],
        [ua, va, UP],
        [len / 2.0, depth / 2.0, 0.3],
    );
    // a coloured band round its edge
    for o in [depth / 2.0, -depth / 2.0] {
        block(
            &mut d.fascia,
            [c[0] + v[0] * o, c[1] + v[1] * o, g + h + 0.35],
            [ua, va, UP],
            [len / 2.0 + 0.02, 0.03, 0.4],
        );
    }
    for o in [len / 2.0, -len / 2.0] {
        block(
            &mut d.fascia,
            [c[0] + u[0] * o, c[1] + u[1] * o, g + h + 0.35],
            [ua, va, UP],
            [0.03, depth / 2.0 + 0.02, 0.4],
        );
    }
    *d.counts.entry(CANOPIES).or_default() += 1;
}

/// Draw them. `road_width` gives a road's width.
pub fn build(
    osm: &OsmData,
    proj: &Projection,
    gz: &dyn Fn(f64, f64) -> f64,
    in_clip: &dyn Fn(P2) -> bool,
    road_width: &dyn Fn(&Tags) -> f64,
) -> Drawn {
    let mut d = Drawn::default();
    let is_fuel = |t: &Tags| on(t, "amenity", &["fuel"]);
    if !osm.nodes.values().any(|n| is_fuel(&n.tags)) && !osm.ways.iter().any(|w| is_fuel(&w.tags)) {
        return d;
    }
    let xy = |id: &i64| osm.nodes.get(id).map(|n| proj.xy(n.lat, n.lon));
    let ring_of = |refs: &[i64]| -> Option<Vec<P2>> {
        if refs.len() < 4 || refs.first() != refs.last() {
            return None;
        }
        refs[..refs.len() - 1].iter().map(xy).collect()
    };
    // buildings (to keep a guessed canopy off), and the canopies among them
    let mut buildings: Vec<Vec<P2>> = Vec::new();
    // (with whether it may be taken for a station's when merely near it: not one the map
    // gives another use, a bus stop's, a car park's)
    let mut canopies: Vec<(Vec<P2>, bool)> = Vec::new();
    // roads on the ground (not service ways: a station's own driveways run under its
    // canopy), for a station's direction and to keep its canopy off: (a, b, half width)
    let mut roads: Vec<(P2, P2, f64)> = Vec::new();
    let mut stations: Vec<(i64, Option<Vec<P2>>, P2)> = Vec::new();
    for w in &osm.ways {
        let t = &w.tags;
        if t.contains_key("building") || on(t, "man_made", &["canopy"]) {
            if let Some(r) = ring_of(&w.refs) {
                if on(t, "building", &["roof"]) || on(t, "man_made", &["canopy"]) {
                    let other_use = [
                        "public_transport",
                        "shelter",
                        "shelter_type",
                        "parking",
                        "railway",
                        "highway",
                        "bus",
                    ]
                    .iter()
                    .any(|k| t.contains_key(*k))
                        || t.get("amenity").is_some_and(|a| a != "fuel");
                    canopies.push((r.clone(), !other_use || is_fuel(t)));
                }
                buildings.push(r);
            }
        }
        if t.contains_key("highway")
            && !t.contains_key("area")
            && !on(
                t,
                "highway",
                &[
                    "footway",
                    "path",
                    "steps",
                    "cycleway",
                    "pedestrian",
                    "bridleway",
                    "corridor",
                    // a station's own driveways run under its canopy
                    "service",
                    "track",
                ],
            )
            && !crate::catenary::off_ground(t)
        {
            if let Some(l) = w.refs.iter().map(xy).collect::<Option<Vec<P2>>>() {
                let half = road_width(t) / 2.0;
                roads.extend(l.windows(2).map(|s| (s[0], s[1], half)));
            }
        }
        if is_fuel(t) && !off_ground(t) {
            if let Some(r) = ring_of(&w.refs) {
                let c = centroid(&r);
                stations.push((w.id, Some(r), c));
            }
        }
    }
    // their boxes, to skip the far ones quickly
    let building_boxes: Vec<[f64; 4]> = buildings.iter().map(|b| bbox(b)).collect();
    let mut nodes: Vec<(&i64, &crate::osm::Node)> = osm
        .nodes
        .iter()
        .filter(|(_, n)| is_fuel(&n.tags) && !off_ground(&n.tags))
        .collect();
    nodes.sort_by_key(|(id, _)| **id);
    for (id, n) in nodes {
        let p = proj.xy(n.lat, n.lon);
        // a point inside a station drawn as an area is the same station
        if stations
            .iter()
            .any(|(_, r, _)| r.as_ref().is_some_and(|r| inside(r, p)))
        {
            continue;
        }
        stations.push((*id, None, p));
    }
    let mut used: Vec<usize> = Vec::new();
    for (_, ring, p) in stations {
        if !in_clip(p) {
            continue;
        }
        // its canopy: inside the area, or holding the point (any size features.rs draws, 4 m²
        // and up), or near it: within 30 m and of a fuel canopy's size (30 to 2500 m²; not a
        // neighbour's carport)
        let canopy = canopies
            .iter()
            .enumerate()
            .filter(|(i, (c, near_ok))| {
                let a = area(c);
                !used.contains(i)
                    && a >= 4.0
                    && match &ring {
                        Some(r) => inside(r, centroid(c)),
                        None => {
                            inside(c, p) || {
                                let m = centroid(c);
                                *near_ok
                                    && (m[0] - p[0]).hypot(m[1] - p[1]) < 30.0
                                    && (30.0..=2500.0).contains(&a)
                            }
                        }
                    }
            })
            .map(|(i, (c, _))| (i, c))
            .min_by(|a, b| {
                let (ma, mb) = (centroid(a.1), centroid(b.1));
                (ma[0] - p[0])
                    .hypot(ma[1] - p[1])
                    .total_cmp(&(mb[0] - p[0]).hypot(mb[1] - p[1]))
            });
        if let Some((i, c)) = canopy {
            used.push(i);
            // an island at the foot of each of its columns (where features.rs puts them)
            if let Some((mid, u, len, wid)) = min_rect(c) {
                let g = c.iter().map(|q| gz(q[0], q[1])).fold(f64::MAX, f64::min);
                for q in canopy_columns(mid, u, len, wid) {
                    if inside(c, q) {
                        island(&mut d, q, g, u, None);
                    }
                }
            }
            *d.counts
                .entry("fuel stations (pumps under their mapped canopy)")
                .or_default() += 1;
            continue;
        }
        // the nearest road within 40 m: its direction, and which side the station is on
        let mut near: Option<(f64, P2, P2, f64)> = None;
        for &(a, b, half) in &roads {
            let dd = seg_d(p, a, b);
            if dd < 40.0 && near.is_none_or(|n| dd < n.0) {
                let l = (b[0] - a[0]).hypot(b[1] - a[1]);
                if l > 1e-6 {
                    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
                    let t = ((p[0] - a[0]) * u[0] + (p[1] - a[1]) * u[1]).clamp(0.0, l);
                    near = Some((dd, [a[0] + u[0] * t, a[1] + u[1] * t], u, half));
                }
            }
        }
        let (len, depth, h) = CANOPY;
        let clear = |r: &[P2]| {
            let d2 = (r[0][0] - r[3][0]).hypot(r[0][1] - r[3][1]) / 2.0;
            let rb = bbox(r);
            !buildings
                .iter()
                .zip(&building_boxes)
                .any(|(b, bb)| boxes_meet(&rb, bb) && overlap(r, b))
                && roads.iter().all(|&(a, b, half)| {
                    r.iter().all(|&q| seg_d(q, a, b) >= half + 3.0)
                        && seg_d(centroid(r), a, b) >= half + d2 + 3.0
                })
        };
        let placed = match (&ring, near) {
            (Some(r), _) => {
                let u = near.map(|n| n.2).unwrap_or_else(|| long_side(r));
                let c = centroid(r);
                [1.0, 0.8, 0.65, 0.5].into_iter().find_map(|k| {
                    let b = rect(c, u, len * k, depth * k);
                    (b.iter().all(|&q| inside(r, q)) && clear(&b)).then_some((c, u, k))
                })
            }
            (None, Some((_, q, u, half))) => {
                // away from the road, through the point (or, for a point on the road, to its
                // left)
                let mut n = [p[0] - q[0], p[1] - q[1]];
                let l = n[0].hypot(n[1]);
                n = if l > 0.5 {
                    [n[0] / l, n[1] / l]
                } else {
                    [-u[1], u[0]]
                };
                // the forecourt between the road and the point (where the point marks the
                // shop), then on past it, a metre and a half at a time; made smaller to fit,
                // down to two thirds
                [1.0, 0.8, 0.65].into_iter().find_map(|k| {
                    let base = half + depth * k / 2.0 + 3.0;
                    let far = l.max(base) + 12.0;
                    (0..)
                        .map(|i| base + 1.5 * i as f64)
                        .take_while(|&o| o <= far)
                        .find_map(|o| {
                            let c = [q[0] + n[0] * o, q[1] + n[1] * o];
                            clear(&rect(c, u, len * k, depth * k)).then_some((c, u, k))
                        })
                })
            }
            (None, None) => {
                *d.counts.entry(NO_ROAD).or_default() += 1;
                continue;
            }
        };
        let Some((c, u, k)) = placed else {
            *d.counts.entry(NO_ROOM).or_default() += 1;
            continue;
        };
        guessed(&mut d, c, gz(c[0], c[1]), u, [len * k, depth * k, h]);
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(body: &str) -> Drawn {
        let osm = crate::osm::parse(&format!("<osm>{body}</osm>")).unwrap();
        build(
            &osm,
            &Projection::new(39.92, 32.85),
            &|_, _| 0.0,
            &|_| true,
            &|_| 8.0,
        )
    }

    const ROAD: &str = r#"<node id="1" lat="39.9200" lon="32.8490"/><node id="2" lat="39.9200" lon="32.8510"/>
<way id="10"><nd ref="1"/><nd ref="2"/><tag k="highway" v="primary"/></way>"#;

    #[test]
    fn a_station_point_gets_a_canopy_beside_the_road() {
        // a point 15 m north of an east-west road
        let d = run(&format!(
            r#"{ROAD}<node id="5" lat="39.92013" lon="32.8500"><tag k="amenity" v="fuel"/></node>"#
        ));
        assert_eq!(d.counts.get(CANOPIES), Some(&1));
        assert_eq!(d.counts.get(PUMPS), Some(&2));
        // the canopy runs along the road, north of it, clear of its 4 m half width
        let ys: Vec<f32> = d.canopy.positions.iter().map(|p| p[1]).collect();
        let xs: Vec<f32> = d.canopy.positions.iter().map(|p| p[0]).collect();
        let span = |v: &[f32]| {
            v.iter().cloned().fold(f32::MIN, f32::max) - v.iter().cloned().fold(f32::MAX, f32::min)
        };
        assert!((span(&xs) - 16.0).abs() < 0.1, "{}", span(&xs));
        assert!(ys.iter().all(|&y| y > 5.0), "{ys:?}");
    }

    #[test]
    fn a_mapped_canopy_gets_pumps_and_no_second_roof() {
        // a station point under a 20 x 10 m building=roof, the road far away
        let d = run(
            r#"<node id="1" lat="39.92000" lon="32.85000"/><node id="2" lat="39.92000" lon="32.85023"/>
<node id="3" lat="39.92012" lon="32.85023"/><node id="4" lat="39.92012" lon="32.85000"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="building" v="roof"/></way>
<node id="5" lat="39.92006" lon="32.85011"><tag k="amenity" v="fuel"/></node>"#,
        );
        assert!(d.canopy.indices.is_empty());
        assert_eq!(d.counts.get(CANOPIES), None);
        // 19.6 by 13.3 m: an island at each column, as features.rs stands them (two rows of
        // three over 10 m wide)
        let ring: Vec<P2> = [
            (39.92, 32.85),
            (39.92, 32.85023),
            (39.92012, 32.85023),
            (39.92012, 32.85),
        ]
        .iter()
        .map(|&(a, b)| Projection::new(39.92, 32.85).xy(a, b))
        .collect();
        let (c, u, len, wid) = min_rect(&ring).unwrap();
        assert!(wid > 12.0);
        assert_eq!(
            d.counts.get(PUMPS),
            Some(&canopy_columns(c, u, len, wid).len())
        );
        assert_eq!(canopy_columns(c, u, len, wid).len(), 6);
        assert_eq!(
            d.counts
                .get("fuel stations (pumps under their mapped canopy)"),
            Some(&1)
        );
    }

    #[test]
    fn a_small_canopy_over_the_point_is_claimed() {
        // a 6 x 4 m building=roof holding the point (24 m²), a road close by: no second roof
        let d = run(&format!(
            r#"{ROAD}<node id="11" lat="39.92020" lon="32.84997"/><node id="12" lat="39.92020" lon="32.85004"/>
<node id="13" lat="39.92024" lon="32.85004"/><node id="14" lat="39.92024" lon="32.84997"/>
<way id="20"><nd ref="11"/><nd ref="12"/><nd ref="13"/><nd ref="14"/><nd ref="11"/><tag k="building" v="roof"/></way>
<node id="5" lat="39.92022" lon="32.85000"><tag k="amenity" v="fuel"/></node>"#
        ));
        assert_eq!(d.counts.get(CANOPIES), None);
        assert_eq!(d.counts.get(PUMPS), Some(&1));
    }

    #[test]
    fn a_bus_shelter_nearby_is_not_the_station_canopy() {
        // a 6 x 5 m bus stop canopy 20 m east of the point: the station gets its own
        let d = run(&format!(
            r#"{ROAD}<node id="11" lat="39.92011" lon="32.85020"/><node id="12" lat="39.92011" lon="32.85027"/>
<node id="13" lat="39.92016" lon="32.85027"/><node id="14" lat="39.92016" lon="32.85020"/>
<way id="20"><nd ref="11"/><nd ref="12"/><nd ref="13"/><nd ref="14"/><nd ref="11"/><tag k="man_made" v="canopy"/><tag k="public_transport" v="platform"/></way>
<node id="5" lat="39.92013" lon="32.85000"><tag k="amenity" v="fuel"/></node>
<node id="6" lat="39.92100" lon="32.86000"><tag k="amenity" v="fuel"/></node>"#
        ));
        assert_eq!(
            d.counts
                .get("fuel stations (pumps under their mapped canopy)"),
            None
        );
        assert_eq!(d.counts.get(CANOPIES), Some(&1));
        // the second point has no road within 40 m
        assert_eq!(d.counts.get(NO_ROAD), Some(&1));
    }

    #[test]
    fn no_canopy_over_a_building_or_off_the_ground() {
        // the whole strip beside the road is a building: nowhere to put the canopy
        let d = run(&format!(
            r#"{ROAD}<node id="21" lat="39.92004" lon="32.8490"/><node id="22" lat="39.92004" lon="32.8510"/>
<node id="23" lat="39.92040" lon="32.8510"/><node id="24" lat="39.92040" lon="32.8490"/>
<way id="20"><nd ref="21"/><nd ref="22"/><nd ref="23"/><nd ref="24"/><nd ref="21"/><tag k="building" v="retail"/></way>
<node id="5" lat="39.92013" lon="32.8500"><tag k="amenity" v="fuel"/></node>
<node id="6" lat="39.91980" lon="32.8500"><tag k="amenity" v="fuel"/><tag k="level" v="-1"/></node>"#
        ));
        assert!(d.canopy.indices.is_empty());
        assert_eq!(d.counts.get(NO_ROOM), Some(&1));
    }
}
