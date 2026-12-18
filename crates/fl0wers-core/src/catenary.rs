//! Overhead lines over electrified track (`electrified=contact_line`).
//!
//! The map says the wire is there; where its masts stand it does not say, so they go at the
//! usual spacing: every 50 m on railways, every 30 m on tram and light-rail lines, 3 m to the
//! side of the track, on whichever side is clear of other track (the outside of a double
//! line); where neither side is clear (yards, between tracks, on a road at a level crossing)
//! the mast is left out. Each mast carries an arm out over the track. The contact wire runs
//! 5.5 m above the rails; on railways a messenger wire hangs above it, 1.2 m higher at the
//! masts and sagging between them. Nothing on bridges, in tunnels or under roofs.

use crate::build::Projection;
use crate::mesh::Mesh;
use crate::osm::{OsmData, Tags};
use crate::power::beam;
use std::collections::{BTreeMap, HashSet};

type P2 = [f64; 2];

#[derive(Default)]
pub struct Drawn {
    pub masts: Mesh,
    pub wires: Mesh,
    pub counts: BTreeMap<&'static str, usize>,
    /// Metres of track under wire.
    pub wired_m: f64,
}

pub const MASTS: &str = "overhead line masts (at the usual spacing)";

fn on(t: &Tags, k: &str, v: &[&str]) -> bool {
    t.get(k).is_some_and(|x| v.contains(&x.as_str()))
}

pub(crate) fn off_ground(t: &Tags) -> bool {
    t.get("bridge").is_some_and(|v| v != "no")
        || t.get("tunnel").is_some_and(|v| v != "no")
        || t.get("covered").is_some_and(|v| v != "no")
        || t.get("layer")
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(0)
            != 0
}

fn seg_d(p: P2, a: P2, b: P2) -> f64 {
    crate::features::seg_d(p, a, b)
}

/// The point `s` metres along `line`, and the line's direction there.
fn along(line: &[P2], s: f64) -> Option<(P2, P2)> {
    let mut acc = 0.0;
    for seg in line.windows(2) {
        let (dx, dy) = (seg[1][0] - seg[0][0], seg[1][1] - seg[0][1]);
        let l = dx.hypot(dy);
        if l < 1e-9 {
            continue;
        }
        if acc + l >= s {
            let t = (s - acc) / l;
            return Some(([seg[0][0] + dx * t, seg[0][1] + dy * t], [dx / l, dy / l]));
        }
        acc += l;
    }
    None
}

/// The line with a point at least every `step` metres (so the wire follows the ground).
fn every(line: &[P2], step: f64) -> Vec<P2> {
    let mut out = Vec::new();
    for s in line.windows(2) {
        let n = ((s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1]) / step)
            .ceil()
            .max(1.0) as usize;
        for k in 0..n {
            let t = k as f64 / n as f64;
            out.push([
                s[0][0] + (s[1][0] - s[0][0]) * t,
                s[0][1] + (s[1][1] - s[0][1]) * t,
            ]);
        }
    }
    out.extend(line.last());
    out
}

fn length(line: &[P2]) -> f64 {
    line.windows(2)
        .map(|s| (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1]))
        .sum()
}

/// Draw the overhead lines. `skip` holds the ways features.rs left off the ground.
pub fn build(
    osm: &OsmData,
    proj: &Projection,
    gz: &dyn Fn(f64, f64) -> f64,
    in_clip: &dyn Fn(P2) -> bool,
    skip: &HashSet<i64>,
    road_width: &dyn Fn(&Tags) -> Option<f64>,
) -> Drawn {
    let mut d = Drawn::default();
    let xy = |id: &i64| osm.nodes.get(id).map(|n| proj.xy(n.lat, n.lon));
    // roads on the ground, with the half width a mast keeps clear of (on a road at a level
    // crossing a mast would stand in the traffic)
    let mut roads: Vec<(P2, P2, f64)> = Vec::new();
    for w in &osm.ways {
        if !w.tags.contains_key("highway") || w.tags.contains_key("area") || off_ground(&w.tags) {
            continue;
        }
        let Some(rw) = road_width(&w.tags) else {
            continue;
        };
        // all its nodes or none (a gap would join points that are not neighbours)
        let Some(pts) = w.refs.iter().map(xy).collect::<Option<Vec<P2>>>() else {
            continue;
        };
        roads.extend(pts.windows(2).map(|s| (s[0], s[1], rw / 2.0 + 0.5)));
    }
    let kinds = ["rail", "light_rail", "tram", "narrow_gauge"];
    // every track on the ground, wired or not, for the masts to keep clear of (a line in a
    // tunnel or up on a viaduct takes no room where a mast stands)
    let mut tracks: Vec<(P2, P2)> = Vec::new();
    let mut wired: Vec<(&Tags, Vec<P2>)> = Vec::new();
    for w in &osm.ways {
        if !on(&w.tags, "railway", &kinds) && !on(&w.tags, "railway", &["subway", "monorail"]) {
            continue;
        }
        if off_ground(&w.tags) {
            continue;
        }
        let Some(mut line) = w.refs.iter().map(xy).collect::<Option<Vec<P2>>>() else {
            continue;
        };
        line.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6);
        tracks.extend(line.windows(2).map(|s| (s[0], s[1])));
        if on(&w.tags, "railway", &kinds)
            && on(&w.tags, "electrified", &["contact_line"])
            && !skip.contains(&w.id)
            && line.len() >= 2
        {
            wired.push((&w.tags, line));
        }
    }
    wired.sort_by(|a, b| {
        a.1[0][0]
            .total_cmp(&b.1[0][0])
            .then(a.1[0][1].total_cmp(&b.1[0][1]))
    });
    for (t, line) in wired {
        let light = on(t, "railway", &["tram", "light_rail"]);
        // the rail head (as features.rs draws it): trams 0.19 m up, railways 0.27 m
        let rail = if on(t, "railway", &["tram"]) {
            0.19
        } else {
            0.27
        };
        let contact = rail + 5.5;
        let spacing = if light { 30.0 } else { 50.0 };
        let len = length(&line);
        if len < 1.0 {
            continue;
        }
        // only the stretches in the area
        let dense = every(&line, 10.0);
        if !dense.iter().any(|p| in_clip(*p)) {
            continue;
        }
        // the contact wire along the track
        for s in dense.windows(2) {
            if !in_clip(s[0]) && !in_clip(s[1]) {
                continue;
            }
            let a = [s[0][0], s[0][1], gz(s[0][0], s[0][1]) + contact];
            let b = [s[1][0], s[1][1], gz(s[1][0], s[1][1]) + contact];
            beam(&mut d.wires, a, b, 0.03);
            d.wired_m += (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1]);
        }
        // masts every `spacing`, half a span in from the way's start
        let mut supports: Vec<(f64, P2)> = Vec::new();
        let mut s = spacing / 2.0;
        while s < len {
            let Some((p, u)) = along(&line, s) else { break };
            s += spacing;
            if !in_clip(p) {
                continue;
            }
            let left = [-u[1], u[0]];
            let clear = |q: P2| {
                tracks.iter().all(|&(a, b)| seg_d(q, a, b) >= 2.4)
                    && roads.iter().all(|&(a, b, r)| seg_d(q, a, b) >= r)
            };
            let Some(q) = [1.0, -1.0].iter().find_map(|&sd| {
                let q = [p[0] + left[0] * 3.0 * sd, p[1] + left[1] * 3.0 * sd];
                clear(q).then_some(q)
            }) else {
                continue;
            };
            let g = gz(q[0], q[1]);
            let gt = gz(p[0], p[1]);
            let top = gt + contact + if light { 0.6 } else { 1.8 };
            beam(
                &mut d.masts,
                [q[0], q[1], g],
                [q[0], q[1], top],
                if light { 0.2 } else { 0.28 },
            );
            // the arm out over the track, and a brace down to the contact wire's height
            let arm_z = gt + contact + if light { 0.4 } else { 1.2 };
            beam(&mut d.masts, [q[0], q[1], arm_z], [p[0], p[1], arm_z], 0.08);
            beam(
                &mut d.masts,
                [q[0], q[1], gt + contact - 0.2],
                [p[0], p[1], gt + contact + 0.05],
                0.06,
            );
            supports.push((s - spacing, p));
            *d.counts.entry(MASTS).or_default() += 1;
        }
        // the messenger wire on railways: from mast to mast, sagging 0.8 m mid-span
        if !light {
            for pair in supports.windows(2) {
                let ((s0, p0), (s1, _)) = (pair[0], pair[1]);
                if s1 - s0 > spacing * 1.5 {
                    continue;
                }
                let n = 6;
                let pt = |k: usize| {
                    let f = k as f64 / n as f64;
                    let (p, _) = along(&line, s0 + (s1 - s0) * f).unwrap_or((p0, [1.0, 0.0]));
                    let sag = 0.8 * 4.0 * f * (1.0 - f);
                    [p[0], p[1], gz(p[0], p[1]) + contact + 1.2 - sag]
                };
                for k in 0..n {
                    beam(&mut d.wires, pt(k), pt(k + 1), 0.025);
                }
            }
        }
    }
    if d.wired_m > 0.0 {
        // in metres: a short tram stretch must not read as 0 km
        d.counts
            .insert("metres of overhead line", d.wired_m.round() as usize);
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
            &HashSet::new(),
            &|_| Some(8.0),
        )
    }

    // two parallel tracks 4 m apart, 500 m long, running east
    fn double(kind: &str, wire: &str) -> String {
        let dlat = 4.0 / 111_195.0;
        format!(
            r#"<node id="1" lat="39.92" lon="32.847"/><node id="2" lat="39.92" lon="32.85285"/>
<node id="3" lat="{}" lon="32.847"/><node id="4" lat="{}" lon="32.85285"/>
<way id="10"><nd ref="1"/><nd ref="2"/><tag k="railway" v="{kind}"/><tag k="electrified" v="{wire}"/></way>
<way id="11"><nd ref="3"/><nd ref="4"/><tag k="railway" v="{kind}"/><tag k="electrified" v="{wire}"/></way>"#,
            39.92 + dlat,
            39.92 + dlat
        )
    }

    #[test]
    fn masts_stand_outside_a_double_line_at_their_spacing() {
        let d = run(&double("rail", "contact_line"));
        // 500 m: masts at 25, 75, ... 475 on each track
        assert_eq!(d.counts.get(MASTS), Some(&20));
        // none stands between the tracks (y from 0 to 4) or on one
        for p in &d.masts.positions {
            if p[2] < 1.0 {
                assert!(p[1] < -2.5 || p[1] > 6.5, "{p:?}");
            }
        }
        // the contact wire 5.77 m up, the messenger above it, nothing above 8 m
        let zs: Vec<f32> = d.wires.positions.iter().map(|p| p[2]).collect();
        assert!(zs.iter().any(|z| (z - 5.77).abs() < 0.05));
        assert!(zs.iter().any(|z| *z > 6.8));
        assert!(zs.iter().all(|z| *z > 5.7 && *z < 7.1), "{zs:?}");
        // two 500 m tracks
        let m = *d.counts.get("metres of overhead line").unwrap();
        assert!((995..=1005).contains(&m), "{m}");
    }

    #[test]
    fn a_line_underground_does_not_push_masts_away() {
        // a single tram line, and a subway 3 m to its side in a tunnel: masts on both sides
        // as if the subway were not there (the first side tried, left of the tram, is free)
        let dlat = 3.0 / 111_195.0;
        let body = |tunnel: &str| {
            format!(
                r#"<node id="1" lat="39.92" lon="32.847"/><node id="2" lat="39.92" lon="32.85285"/>
<node id="3" lat="{}" lon="32.847"/><node id="4" lat="{}" lon="32.85285"/>
<way id="10"><nd ref="1"/><nd ref="2"/><tag k="railway" v="tram"/><tag k="electrified" v="contact_line"/></way>
<way id="11"><nd ref="3"/><nd ref="4"/><tag k="railway" v="subway"/>{tunnel}</way>"#,
                39.92 + dlat,
                39.92 + dlat
            )
        };
        let mast_ys = |d: &Drawn| -> Vec<f32> {
            d.masts
                .positions
                .iter()
                .filter(|p| p[2] < 0.5)
                .map(|p| p[1])
                .collect()
        };
        // underground: masts on the left (north), where the subway runs below
        let d = run(&body(r#"<tag k="tunnel" v="yes"/><tag k="layer" v="-1"/>"#));
        assert!(mast_ys(&d).iter().all(|y| *y > 2.0), "{:?}", mast_ys(&d));
        // on the ground: pushed to the south side
        let d = run(&body(""));
        assert!(mast_ys(&d).iter().all(|y| *y < -2.0), "{:?}", mast_ys(&d));
    }

    #[test]
    fn no_mast_stands_on_a_road() {
        // a single railway east, a road crossing it going north at 25 m (where the first mast
        // would stand): that mast is left out, none stands within the road
        let body = r#"<node id="1" lat="39.92" lon="32.847"/><node id="2" lat="39.92" lon="32.85285"/>
<way id="10"><nd ref="1"/><nd ref="2"/><tag k="railway" v="rail"/><tag k="electrified" v="contact_line"/></way>
<node id="3" lat="39.9195" lon="32.84729"/><node id="4" lat="39.9205" lon="32.84729"/>
<way id="11"><nd ref="3"/><nd ref="4"/><tag k="highway" v="primary"/></way>"#;
        let with_road = run(body);
        let without = run(&body.replace(r#"<tag k="highway" v="primary"/>"#, ""));
        assert_eq!(without.counts.get(MASTS), Some(&10));
        assert_eq!(with_road.counts.get(MASTS), Some(&9));
        let x_road = Projection::new(39.92, 32.85).xy(39.92, 32.84729)[0];
        let near_road = |d: &Drawn| {
            d.masts
                .positions
                .iter()
                .any(|p| p[2] < 0.5 && (p[0] as f64 - x_road).abs() < 4.5)
        };
        // without the road a mast stands there; with it, none does
        assert!(near_road(&without));
        assert!(!near_road(&with_road));
    }

    #[test]
    fn trams_are_wired_closer_and_simpler() {
        let d = run(&double("tram", "contact_line"));
        assert_eq!(d.counts.get(MASTS), Some(&34));
        // no messenger wire
        let top = d
            .wires
            .positions
            .iter()
            .map(|p| p[2])
            .fold(f32::MIN, f32::max);
        assert!(top < 5.75, "{top}");
    }

    #[test]
    fn only_overhead_lines_on_the_ground_are_drawn() {
        assert!(run(&double("rail", "rail")).counts.is_empty());
        assert!(run(&double("rail", "no")).counts.is_empty());
        let bridge = double("rail", "contact_line").replace(
            r#"<tag k="electrified""#,
            r#"<tag k="bridge" v="yes"/><tag k="electrified""#,
        );
        assert!(run(&bridge).counts.is_empty());
    }
}
