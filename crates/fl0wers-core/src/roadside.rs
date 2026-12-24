//! Things the map puts on a road or a tram line that stand beside it:
//!
//! - speed and red-light cameras (`highway=speed_camera`): a pole at the kerb, on the right
//!   of the traffic it watches (`direction=forward|backward`, else the way's one-way
//!   direction, else the way's own direction), with an arm reaching over the road and the
//!   camera at its end facing the oncoming traffic;
//! - tram stops (`railway=tram_stop`): the stop's sign on its pole, on the platform mapped
//!   next to the stop when there is one, else beside the track on the right of the tram's
//!   direction (the side its doors open to);
//! - underground car park entrances (`amenity=parking_entrance` with `parking=underground`,
//!   a level below zero, or a way below ground through it): a concrete portal over the
//!   driveway, its mouth at the entrance node and its dark inside towards the way that
//!   goes down (centred on the node when none is mapped).
//!
//! Nothing on bridges or in tunnels.

use crate::build::Projection;
use crate::crossings::block;
use crate::mesh::Mesh;
use crate::osm::{OsmData, Tags, Way};
use crate::power::beam;
use std::collections::{BTreeMap, HashMap};

type P2 = [f64; 2];
type P3 = [f64; 3];

const UP: P3 = [0.0, 0.0, 1.0];

#[derive(Default)]
pub struct Drawn {
    pub metal: Mesh,
    pub cameras: Mesh,
    pub signs: Mesh,
    pub plates: Mesh,
    pub concrete: Mesh,
    pub dark: Mesh,
    pub counts: BTreeMap<&'static str, usize>,
}

fn on(t: &Tags, k: &str, v: &[&str]) -> bool {
    t.get(k).is_some_and(|x| v.contains(&x.as_str()))
}

fn layer(t: &Tags) -> i32 {
    t.get("layer").and_then(|v| v.parse().ok()).unwrap_or(0)
}

fn below(t: &Tags) -> bool {
    layer(t) < 0
        || t.get("tunnel").is_some_and(|v| v != "no")
        || on(t, "location", &["underground"])
}

fn raised(t: &Tags) -> bool {
    t.get("bridge").is_some_and(|v| v != "no") || layer(t) > 0
}

fn unit(a: P2, b: P2) -> Option<P2> {
    let (x, y) = (b[0] - a[0], b[1] - a[1]);
    let l = x.hypot(y);
    (l > 1e-6).then_some([x / l, y / l])
}

fn nearest_on(p: P2, a: P2, b: P2) -> P2 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 < 1e-12 {
        0.0
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
    };
    [a[0] + dx * t, a[1] + dy * t]
}

/// A camera pole at `q` watching traffic that moves along `v`; the arm reaches `reach`
/// metres over the road (to the left of the pole, as seen by that traffic).
fn camera(d: &mut Drawn, q: P2, g: f64, v: P2, reach: f64) {
    let left = [-v[1], v[0]];
    beam(&mut d.metal, [q[0], q[1], g], [q[0], q[1], g + 6.0], 0.18);
    let end = [q[0] + left[0] * reach, q[1] + left[1] * reach, g + 5.8];
    beam(&mut d.metal, [q[0], q[1], g + 5.8], end, 0.1);
    // the camera hangs under the arm's end, looking back at the traffic coming
    let face = [-v[0], -v[1], 0.0];
    let side = [left[0], left[1], 0.0];
    block(
        &mut d.cameras,
        [end[0], end[1], end[2] - 0.3],
        [face, side, UP],
        [0.3, 0.15, 0.13],
    );
}

/// A tram stop sign: a pole with a blue board and a white plate, facing across `v`.
fn stop_sign(d: &mut Drawn, q: P2, g: f64, v: P2) {
    beam(&mut d.metal, [q[0], q[1], g], [q[0], q[1], g + 2.9], 0.07);
    let n = [v[1], -v[0], 0.0];
    let along = [v[0], v[1], 0.0];
    block(
        &mut d.signs,
        [q[0], q[1], g + 2.55],
        [along, UP, n],
        [0.3, 0.32, 0.025],
    );
    block(
        &mut d.plates,
        [q[0], q[1], g + 2.0],
        [along, UP, n],
        [0.3, 0.15, 0.02],
    );
}

/// A portal over a driveway `w` metres wide: its mouth at `p`, running `len` metres along
/// `u` (into the ground), `h` metres clear.
fn portal(d: &mut Drawn, p: P2, g: f64, u: P2, w: f64, h: f64, len: f64) {
    let side = [-u[1], u[0], 0.0];
    let along = [u[0], u[1], 0.0];
    let mid = [p[0] + u[0] * len / 2.0, p[1] + u[1] * len / 2.0];
    for s in [-1.0, 1.0] {
        let o = w / 2.0 + 0.15;
        block(
            &mut d.concrete,
            [
                mid[0] + side[0] * o * s,
                mid[1] + side[1] * o * s,
                g + (h + 0.4) / 2.0,
            ],
            [along, side, UP],
            [len / 2.0, 0.15, (h + 0.4) / 2.0],
        );
    }
    block(
        &mut d.concrete,
        [mid[0], mid[1], g + h + 0.2],
        [along, side, UP],
        [len / 2.0, w / 2.0 + 0.3, 0.2],
    );
    // the dark inside: a wall of shadow at the back, a little in from the end
    let back = [p[0] + u[0] * (len - 0.1), p[1] + u[1] * (len - 0.1)];
    block(
        &mut d.dark,
        [back[0], back[1], g + h / 2.0],
        [along, side, UP],
        [0.05, w / 2.0, h / 2.0],
    );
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
    let xy = |id: &i64| osm.nodes.get(id).map(|n| proj.xy(n.lat, n.lon));
    let is_camera = |t: &Tags| on(t, "highway", &["speed_camera"]);
    let is_stop = |t: &Tags| on(t, "railway", &["tram_stop"]);
    let is_garage = |t: &Tags| on(t, "amenity", &["parking_entrance"]);
    let mut want: HashMap<i64, Vec<usize>> = HashMap::new();
    for (id, n) in &osm.nodes {
        if is_camera(&n.tags) || is_stop(&n.tags) || is_garage(&n.tags) {
            want.insert(*id, Vec::new());
        }
    }
    if want.is_empty() {
        return d;
    }
    let mut platforms: Vec<Vec<P2>> = Vec::new();
    for (wi, w) in osm.ways.iter().enumerate() {
        for r in &w.refs {
            if let Some(v) = want.get_mut(r) {
                if v.last() != Some(&wi) {
                    v.push(wi);
                }
            }
        }
        if (on(&w.tags, "railway", &["platform"]) || on(&w.tags, "public_transport", &["platform"]))
            && !below(&w.tags)
        {
            if let Some(l) = w.refs.iter().map(xy).collect::<Option<Vec<P2>>>() {
                platforms.push(l);
            }
        }
    }
    // the nearest way passing the test within `r` metres of `p`, for nodes mapped beside
    // their road or track rather than on it: (the way, the nearest point on it, its
    // direction there)
    let nearest_way = |p: P2, r: f64, test: &dyn Fn(&Tags) -> bool| -> Option<(&Way, P2, P2)> {
        let mut best: Option<(f64, &Way, P2, P2)> = None;
        for w in osm.ways.iter().filter(|w| test(&w.tags)) {
            let pts: Vec<P2> = w.refs.iter().filter_map(xy).collect();
            for sg in pts.windows(2) {
                let q = nearest_on(p, sg[0], sg[1]);
                let dd = (q[0] - p[0]).hypot(q[1] - p[1]);
                if dd < r && best.as_ref().is_none_or(|b| dd < b.0) {
                    if let Some(u) = unit(sg[0], sg[1]) {
                        best = Some((dd, w, q, u));
                    }
                }
            }
        }
        best.map(|(_, w, q, u)| (w, q, u))
    };
    let mut ids: Vec<&i64> = want.keys().collect();
    ids.sort();
    let level_of = |t: &Tags| -> f64 {
        t.get("level")
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    // entrance nodes at the surface, for their lower ends to defer to
    let surface_entrances: Vec<P2> = ids
        .iter()
        .filter(|id| {
            let t = &osm.nodes[**id].tags;
            is_garage(t) && level_of(t) >= 0.0 && !on(t, "parking", &["surface", "multi-storey"])
        })
        .filter_map(|id| xy(id))
        .collect();
    // and their lower ends (level below zero), which make a surface node beside them an
    // underground entrance too
    let lower_ends: Vec<P2> = ids
        .iter()
        .filter(|id| {
            let t = &osm.nodes[**id].tags;
            is_garage(t) && level_of(t) < 0.0
        })
        .filter_map(|id| xy(id))
        .collect();
    let near = |l: &[P2], p: P2| l.iter().any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 15.0);
    for id in ids {
        let node = &osm.nodes[id];
        let t = &node.tags;
        let Some(p) = xy(id) else { continue };
        if !in_clip(p) {
            continue;
        }
        let ways: Vec<&Way> = want[id].iter().map(|&i| &osm.ways[i]).collect();
        // the direction a way runs through the node
        let dir_at = |w: &Way| -> Option<P2> {
            let i = w.refs.iter().position(|r| r == id)?;
            let a = if i > 0 { xy(&w.refs[i - 1])? } else { p };
            let b = if i + 1 < w.refs.len() {
                xy(&w.refs[i + 1])?
            } else {
                p
            };
            unit(a, b)
        };
        let backward = |w: &Way| on(&w.tags, "oneway", &["-1", "reverse"]);
        if is_camera(t) {
            let roadish = |t: &Tags| {
                t.contains_key("highway")
                    && !on(
                        t,
                        "highway",
                        &["footway", "path", "steps", "cycleway", "pedestrian"],
                    )
            };
            let on_way = ways
                .iter()
                .filter(|w| roadish(&w.tags))
                .max_by(|a, b| road_width(&a.tags).total_cmp(&road_width(&b.tags)))
                .and_then(|w| Some((*w, p, dir_at(w)?)));
            // a camera mapped beside its road: the road within 10 m
            let Some((road, p, u)) = on_way.or_else(|| nearest_way(p, 10.0, &roadish)) else {
                continue;
            };
            if raised(&road.tags) || below(&road.tags) {
                continue;
            }
            let s = match t.get("direction").map(String::as_str) {
                Some("backward") => -1.0,
                Some("forward") => 1.0,
                _ if backward(road) => -1.0,
                _ => 1.0,
            };
            let v = [u[0] * s, u[1] * s];
            let w = road_width(&road.tags);
            let right = [v[1], -v[0]];
            let q = [
                p[0] + right[0] * (w / 2.0 + 0.6),
                p[1] + right[1] * (w / 2.0 + 0.6),
            ];
            camera(&mut d, q, gz(q[0], q[1]), v, (w / 2.0).min(4.0) + 0.6);
            *d.counts.entry("speed cameras").or_default() += 1;
        } else if is_stop(t) {
            let tramish = |t: &Tags| on(t, "railway", &["tram", "light_rail"]);
            let on_way = ways
                .iter()
                .find(|w| tramish(&w.tags))
                .and_then(|w| Some((*w, p, dir_at(w)?)));
            // a stop mapped beside its track: the track within 6 m
            let Some((track, p, u)) = on_way.or_else(|| nearest_way(p, 6.0, &tramish)) else {
                continue;
            };
            if raised(&track.tags) || below(&track.tags) {
                continue;
            }
            let v = if backward(track) { [-u[0], -u[1]] } else { u };
            // the nearest platform within 15 m, else the right of the tram (2 m off the track)
            let mut best: Option<(f64, P2)> = None;
            for l in &platforms {
                for s in l.windows(2) {
                    let q = nearest_on(p, s[0], s[1]);
                    let dd = (q[0] - p[0]).hypot(q[1] - p[1]);
                    if dd < 15.0 && best.is_none_or(|b| dd < b.0) {
                        best = Some((dd, q));
                    }
                }
            }
            let q = match best {
                Some((_, q)) => q,
                None => [p[0] + v[1] * 2.0, p[1] - v[0] * 2.0],
            };
            stop_sign(&mut d, q, gz(q[0], q[1]), v);
            let k = if best.is_some() {
                "tram stop signs (on their platform)"
            } else {
                "tram stop signs (beside the track, door side)"
            };
            *d.counts.entry(k).or_default() += 1;
        } else {
            let down = ways
                .iter()
                .find(|w| w.tags.contains_key("highway") && below(&w.tags));
            let underground = on(t, "parking", &["underground"])
                || t.get("level")
                    .and_then(|v| v.parse::<f64>().ok())
                    .is_some_and(|l| l < 0.0)
                || down.is_some()
                || (level_of(t) >= 0.0
                    && !on(t, "parking", &["surface", "multi-storey"])
                    && near(&lower_ends, p));
            // a level -1 node next to a surface entrance node (within 15 m) is the same
            // entrance's lower end: one portal, at the top
            if !underground
                || (level_of(t) < 0.0
                    && surface_entrances
                        .iter()
                        .any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 15.0))
            {
                continue;
            }
            let Some(road) = ways
                .iter()
                .copied()
                .find(|w| w.tags.contains_key("highway") && !below(&w.tags))
                .or(down.copied())
                // an entrance mapped on its own: the driveway within 10 m
                .or_else(|| {
                    nearest_way(p, 10.0, &|t: &Tags| t.contains_key("highway") && !below(t))
                        .map(|(w, _, _)| w)
                })
            else {
                continue;
            };
            if raised(&road.tags) {
                continue;
            }
            // into the ground: along the way that goes down, away from the node. Only when
            // the entrance is an end of that way: in its middle, which side goes down is not
            // said, and the portal is centred on the node.
            let (u, len, centred) = match down.and_then(|w| {
                let i = w.refs.iter().position(|r| r == id)?;
                let next = if i == 0 {
                    w.refs.get(1)?
                } else if i + 1 == w.refs.len() {
                    &w.refs[i - 1]
                } else {
                    return None;
                };
                unit(p, xy(next)?)
            }) {
                Some(u) => (u, 5.0, false),
                None => (
                    dir_at(road)
                        .or_else(|| {
                            nearest_way(p, 10.0, &|t: &Tags| std::ptr::eq(t, &road.tags))
                                .map(|(_, _, u)| u)
                        })
                        .unwrap_or([1.0, 0.0]),
                    5.0,
                    true,
                ),
            };
            let start = if centred {
                [p[0] - u[0] * len / 2.0, p[1] - u[1] * len / 2.0]
            } else {
                p
            };
            let w = road_width(&road.tags).clamp(3.0, 7.0);
            let h = t
                .get("maxheight")
                .and_then(|v| v.trim().trim_end_matches('m').trim().parse::<f64>().ok())
                .filter(|h| (1.8..=4.5).contains(h))
                .unwrap_or(2.3);
            portal(&mut d, start, gz(p[0], p[1]), u, w, h, len);
            *d.counts
                .entry("underground car park entrances")
                .or_default() += 1;
        }
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_xml(body: &str) -> Drawn {
        let osm = crate::osm::parse(&format!("<osm>{body}</osm>")).unwrap();
        build(
            &osm,
            &Projection::new(39.92, 32.85),
            &|_, _| 0.0,
            &|_| true,
            &|_| 8.0,
        )
    }

    const ROAD: &str =
        r#"<node id="1" lat="39.9190" lon="32.8500"/><node id="3" lat="39.9210" lon="32.8500"/>"#;

    #[test]
    fn a_camera_stands_right_of_its_traffic_and_reaches_over_the_road() {
        // a one-way road north: the pole east of it, the arm reaching west over the road
        let d = build_xml(&format!(
            r#"{ROAD}<node id="2" lat="39.9200" lon="32.8500"><tag k="highway" v="speed_camera"/></node>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><tag k="highway" v="primary"/><tag k="oneway" v="yes"/></way>"#
        ));
        assert_eq!(d.counts.get("speed cameras"), Some(&1));
        let xs: Vec<f32> = d.metal.positions.iter().map(|p| p[0]).collect();
        let (lo, hi) = xs
            .iter()
            .fold((f32::MAX, f32::MIN), |a, &x| (a.0.min(x), a.1.max(x)));
        assert!(hi > 4.4 && hi < 4.8, "pole at the kerb: {hi}");
        assert!(lo < 1.0 && lo > -1.0, "arm over the road: {lo}");
        // the camera faces south, towards the cars coming
        let cy: f32 = d.cameras.positions.iter().map(|p| p[1]).sum::<f32>()
            / d.cameras.positions.len() as f32;
        assert!(cy.abs() < 0.5);
        // direction=backward turns it round: pole on the west side
        let d = build_xml(&format!(
            r#"{ROAD}<node id="2" lat="39.9200" lon="32.8500"><tag k="highway" v="speed_camera"/><tag k="direction" v="backward"/></node>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><tag k="highway" v="primary"/></way>"#
        ));
        let lo = d
            .metal
            .positions
            .iter()
            .map(|p| p[0])
            .fold(f32::MAX, f32::min);
        assert!(lo < -4.4, "{lo}");
    }

    #[test]
    fn a_camera_mapped_beside_its_road_is_drawn() {
        // 2 m east of a one-way road north, not on it
        let d = build_xml(&format!(
            r#"{ROAD}<node id="2" lat="39.9200" lon="32.8500"/><node id="7" lat="39.9200" lon="32.850023"><tag k="highway" v="speed_camera"/></node>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><tag k="highway" v="primary"/><tag k="oneway" v="yes"/></way>"#
        ));
        assert_eq!(d.counts.get("speed cameras"), Some(&1));
        let hi = d
            .metal
            .positions
            .iter()
            .map(|p| p[0])
            .fold(f32::MIN, f32::max);
        assert!(hi > 4.4 && hi < 4.8, "{hi}");
        // 30 m away: not its road
        let d = build_xml(&format!(
            r#"{ROAD}<node id="2" lat="39.9200" lon="32.8500"/><node id="7" lat="39.9200" lon="32.85035"><tag k="highway" v="speed_camera"/></node>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><tag k="highway" v="primary"/></way>"#
        ));
        assert!(d.counts.is_empty());
    }

    #[test]
    fn a_tram_stop_sign_goes_on_its_platform() {
        let track = r#"<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><tag k="railway" v="tram"/></way>"#;
        let stop =
            r#"<node id="2" lat="39.9200" lon="32.8500"><tag k="railway" v="tram_stop"/></node>"#;
        // no platform: 2 m right of the tram (east, going north)
        let d = build_xml(&format!("{ROAD}{stop}{track}"));
        assert_eq!(
            d.counts
                .get("tram stop signs (beside the track, door side)"),
            Some(&1)
        );
        let x = d.metal.positions[0][0];
        assert!((x - 2.0).abs() < 0.2, "{x}");
        // a platform 4 m west: the sign stands on it
        let plat = r#"<node id="20" lat="39.9195" lon="32.849953"/><node id="21" lat="39.9205" lon="32.849953"/>
<way id="11"><nd ref="20"/><nd ref="21"/><tag k="railway" v="platform"/></way>"#;
        let d = build_xml(&format!("{ROAD}{stop}{track}{plat}"));
        assert_eq!(
            d.counts.get("tram stop signs (on their platform)"),
            Some(&1)
        );
        let x = d.metal.positions[0][0];
        assert!((x + 4.0).abs() < 0.3, "{x}");
    }

    #[test]
    fn an_underground_entrance_opens_towards_the_way_down() {
        // the driveway goes down (layer -1) to the north of the entrance
        let d = build_xml(&format!(
            r#"{ROAD}<node id="2" lat="39.9200" lon="32.8500"><tag k="amenity" v="parking_entrance"/></node>
<way id="10"><nd ref="1"/><nd ref="2"/><tag k="highway" v="service"/></way>
<way id="11"><nd ref="2"/><nd ref="3"/><tag k="highway" v="service"/><tag k="layer" v="-1"/></way>"#
        ));
        assert_eq!(d.counts.get("underground car park entrances"), Some(&1));
        let ys: Vec<f32> = d.concrete.positions.iter().map(|p| p[1]).collect();
        let (lo, hi) = ys
            .iter()
            .fold((f32::MAX, f32::MIN), |a, &y| (a.0.min(y), a.1.max(y)));
        assert!(lo > -0.05 && hi > 4.9 && hi < 5.1, "{lo} {hi}");
        let low = d
            .concrete
            .positions
            .iter()
            .map(|p| p[2])
            .fold(f32::MAX, f32::min);
        assert!(low > -0.01, "{low}");
        // a level -1 entrance mapped alone: its portal is drawn
        let d = build_xml(&format!(
            r#"{ROAD}<node id="2" lat="39.9200" lon="32.8500"><tag k="amenity" v="parking_entrance"/><tag k="level" v="-1"/></node>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><tag k="highway" v="service"/></way>"#
        ));
        assert_eq!(d.counts.get("underground car park entrances"), Some(&1));
        // beside its surface node: one portal for the two
        let d = build_xml(&format!(
            r#"{ROAD}<node id="2" lat="39.9200" lon="32.8500"><tag k="amenity" v="parking_entrance"/><tag k="level" v="-1"/></node>
<node id="4" lat="39.92003" lon="32.8500"><tag k="amenity" v="parking_entrance"/><tag k="parking" v="underground"/></node>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="4"/><nd ref="3"/><tag k="highway" v="service"/></way>"#
        ));
        assert_eq!(d.counts.get("underground car park entrances"), Some(&1));
        // the surface node untagged: it takes the portal from its lower end
        let d = build_xml(&format!(
            r#"{ROAD}<node id="2" lat="39.9200" lon="32.8500"><tag k="amenity" v="parking_entrance"/><tag k="level" v="-1"/></node>
<node id="4" lat="39.92001" lon="32.8500"><tag k="amenity" v="parking_entrance"/></node>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="4"/><nd ref="3"/><tag k="highway" v="service"/></way>"#
        ));
        assert_eq!(d.counts.get("underground car park entrances"), Some(&1));
        // a surface car park's gate beside it does not take it over
        let d = build_xml(&format!(
            r#"{ROAD}<node id="2" lat="39.9200" lon="32.8500"><tag k="amenity" v="parking_entrance"/><tag k="level" v="-1"/></node>
<node id="4" lat="39.92001" lon="32.8500"><tag k="amenity" v="parking_entrance"/><tag k="parking" v="surface"/></node>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="4"/><nd ref="3"/><tag k="highway" v="service"/></way>"#
        ));
        assert_eq!(d.counts.get("underground car park entrances"), Some(&1));
        // maxheight with its unit: the opening is that high (roof underside at 2.1 m)
        let d = build_xml(&format!(
            r#"{ROAD}<node id="2" lat="39.9200" lon="32.8500"><tag k="amenity" v="parking_entrance"/><tag k="parking" v="underground"/><tag k="maxheight" v="2.1 m"/></node>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><tag k="highway" v="service"/></way>"#
        ));
        let top = d
            .dark
            .positions
            .iter()
            .map(|p| p[2])
            .fold(f32::MIN, f32::max);
        assert!((top - 2.1).abs() < 0.01, "{top}");
        // in the middle of the way below ground: centred on the node
        let d = build_xml(&format!(
            r#"{ROAD}<node id="2" lat="39.9200" lon="32.8500"><tag k="amenity" v="parking_entrance"/></node>
<way id="11"><nd ref="1"/><nd ref="2"/><nd ref="3"/><tag k="highway" v="service"/><tag k="layer" v="-1"/></way>"#
        ));
        let (lo, hi) = d
            .concrete
            .positions
            .iter()
            .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[1]), a.1.max(p[1])));
        assert!(
            (lo + 2.5).abs() < 0.1 && (hi - 2.5).abs() < 0.1,
            "{lo} {hi}"
        );
        // a surface car park's entrance: nothing
        let d = build_xml(&format!(
            r#"{ROAD}<node id="2" lat="39.9200" lon="32.8500"><tag k="amenity" v="parking_entrance"/></node>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><tag k="highway" v="service"/></way>"#
        ));
        assert!(d.counts.is_empty());
    }
}
