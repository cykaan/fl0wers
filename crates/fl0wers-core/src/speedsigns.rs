//! Speed limit signs where the limit changes.
//!
//! The map gives a road's limit (`maxspeed`), not where its signs stand, so this is a guess
//! (the project owner's choice, an exception to CONTRIBUTING rule 2): where a road with a
//! signed limit begins and traffic comes onto it from a road with another limit (or none
//! mapped), a sign stands 15 m in, on the right of that traffic: a white disc in a red ring
//! with the limit in black figures. Limits that hold by law without a sign (`maxspeed:type`
//! such as `TR:urban`) get none. Counted apart in the summary;
//! `--no-guessed-speed-signs` leaves them off.

use crate::build::Projection;
use crate::mesh::Mesh;
use crate::osm::{OsmData, Tags, Way};
use crate::power::beam;
use std::collections::{BTreeMap, HashMap};

type P2 = [f64; 2];
type P3 = [f64; 3];

pub const SIGNS: &str =
    "speed limit signs, guessed (where the limit changes; --no-guessed-speed-signs)";

#[derive(Default)]
pub struct Drawn {
    pub poles: Mesh,
    pub red: Mesh,
    pub white: Mesh,
    pub black: Mesh,
    pub counts: BTreeMap<&'static str, usize>,
}

fn on(t: &Tags, k: &str, v: &[&str]) -> bool {
    t.get(k).is_some_and(|x| v.contains(&x.as_str()))
}

const DRIVABLE: [&str; 15] = [
    "motorway",
    "trunk",
    "primary",
    "secondary",
    "tertiary",
    "unclassified",
    "residential",
    "motorway_link",
    "trunk_link",
    "primary_link",
    "secondary_link",
    "tertiary_link",
    "living_street",
    "service",
    "busway",
];

/// The limit a sign would show: a whole number of km/h from `maxspeed`, unless the limit holds
/// by law without a sign (`maxspeed:type` naming a zone, or `maxspeed` itself one).
pub fn signed_limit(t: &Tags) -> Option<u32> {
    let v = t.get("maxspeed")?.trim();
    let implicit = |s: &str| {
        let s = s.to_ascii_lowercase();
        [
            "urban",
            "rural",
            "motorway",
            "trunk",
            "living_street",
            "zone",
            "walk",
            "none",
        ]
        .iter()
        .any(|z| s.ends_with(z))
    };
    if t.get("maxspeed:type")
        .or(t.get("source:maxspeed"))
        .is_some_and(|s| implicit(s))
        || implicit(v)
    {
        return None;
    }
    let n = v.trim_end_matches("km/h").trim().parse::<u32>().ok()?;
    (5..=150).contains(&n).then_some(n)
}

/// The limit traffic has on a road, signed or by law (for telling where it changes).
/// The same limit written two ways ("50", "50 km/h") is one limit: a number when it reads as
/// one, else the text as given (a limit by law such as `TR:urban`).
fn limit(t: &Tags) -> Option<String> {
    let v = t.get("maxspeed")?.trim();
    // miles an hour, in km/h (a road in mph and one in km/h at the same speed are alike)
    if let Some(m) = v
        .strip_suffix("mph")
        .and_then(|m| m.trim().parse::<f64>().ok())
    {
        return Some(((m * 1.609_344).round() as u32).to_string());
    }
    let n = v.trim_end_matches("km/h").trim();
    // Turkey's limits by law, so a road tagged `TR:urban` meets a road tagged 50 as the same
    let by_law = |z: &str| match z {
        "tr:urban" => Some(50),
        "tr:rural" => Some(90),
        "tr:trunk" => Some(110),
        "tr:motorway" => Some(120),
        _ => None,
    };
    let low = v.to_ascii_lowercase();
    Some(match n.parse::<u32>().ok().or_else(|| by_law(&low)) {
        Some(k) => k.to_string(),
        None => low,
    })
}

/// Which bars of a seven-bar figure are lit: top, top right, bottom right, bottom, bottom
/// left, top left, middle.
fn bars(d: u32) -> [bool; 7] {
    let on = |s: &str| {
        let mut b = [false; 7];
        for c in s.chars() {
            b[(c as u8 - b'a') as usize] = true;
        }
        b
    };
    on(match d {
        0 => "abcdef",
        1 => "bc",
        2 => "abdeg",
        3 => "abcdg",
        4 => "bcfg",
        5 => "acdfg",
        6 => "acdefg",
        7 => "abc",
        8 => "abcdefg",
        _ => "abcdfg",
    })
}

/// A disc standing upright: centre `c`, radius `r`, its face towards `face` (a horizontal
/// unit vector), `t` thick; `front_only` for a face laid on another disc (no back or rim).
fn upright_disc(m: &mut Mesh, c: P3, face: P3, r: f64, t: f64, front_only: bool) {
    let side = [face[1], -face[0], 0.0];
    let up = [0.0, 0.0, 1.0];
    let n = 16;
    let pt = |k: usize, off: f64| -> [f32; 3] {
        let a = k as f64 / n as f64 * std::f64::consts::TAU;
        let (s, co) = a.sin_cos();
        [
            (c[0] + (side[0] * co + up[0] * s) * r + face[0] * off) as f32,
            (c[1] + (side[1] * co + up[1] * s) * r + face[1] * off) as f32,
            (c[2] + (side[2] * co + up[2] * s) * r + face[2] * off) as f32,
        ]
    };
    let centre = |off: f64| -> [f32; 3] {
        [
            (c[0] + face[0] * off) as f32,
            (c[1] + face[1] * off) as f32,
            (c[2] + face[2] * off) as f32,
        ]
    };
    for k in 0..n {
        // front (facing `face`) and back, and the rim
        // each face wound counter-clockwise as seen from where it looks
        m.tri(centre(t / 2.0), pt(k + 1, t / 2.0), pt(k, t / 2.0));
        if front_only {
            continue;
        }
        m.tri(centre(-t / 2.0), pt(k, -t / 2.0), pt(k + 1, -t / 2.0));
        m.quad(
            pt(k, t / 2.0),
            pt(k + 1, t / 2.0),
            pt(k + 1, -t / 2.0),
            pt(k, -t / 2.0),
        );
    }
}

/// A sign at `q` (ground `g`) facing traffic that moves along `v`, showing `limit`.
fn sign(d: &mut Drawn, q: P2, g: f64, v: P2, limit: u32) {
    beam(&mut d.poles, [q[0], q[1], g], [q[0], q[1], g + 2.6], 0.06);
    let face = [-v[0], -v[1], 0.0];
    let c = [q[0] + face[0] * 0.05, q[1] + face[1] * 0.05, g + 2.25];
    upright_disc(&mut d.red, c, face, 0.35, 0.02, false);
    let c2 = [c[0] + face[0] * 0.012, c[1] + face[1] * 0.012, c[2]];
    upright_disc(&mut d.white, c2, face, 0.27, 0.01, true);
    // the figures, side by side, in front of the white
    let digits: Vec<u32> = limit
        .to_string()
        .chars()
        .filter_map(|c| c.to_digit(10))
        .collect();
    let (h, w, t) = (0.24, 0.12, 0.03);
    let pitch = w + 0.04;
    let right = [-face[1], face[0], 0.0];
    let span = pitch * (digits.len() as f64 - 1.0);
    for (k, &dg) in digits.iter().enumerate() {
        let x0 = -span / 2.0 + pitch * k as f64;
        let at = |x: f64, z: f64| -> P3 {
            [
                c2[0] + right[0] * x + face[0] * 0.012,
                c2[1] + right[1] * x + face[1] * 0.012,
                c2[2] + z,
            ]
        };
        let b = bars(dg);
        // (centre x, centre z, half width, half height) of each bar
        let hw = w / 2.0;
        let hh = h / 2.0;
        let segs = [
            (0.0, hh, hw, t / 2.0),
            (hw, hh / 2.0, t / 2.0, hh / 2.0),
            (hw, -hh / 2.0, t / 2.0, hh / 2.0),
            (0.0, -hh, hw, t / 2.0),
            (-hw, -hh / 2.0, t / 2.0, hh / 2.0),
            (-hw, hh / 2.0, t / 2.0, hh / 2.0),
            (0.0, 0.0, hw, t / 2.0),
        ];
        for (i, &(x, z, sx, sz)) in segs.iter().enumerate() {
            if b[i] {
                // a flat bar facing the traffic, a hair in front of the white
                let c = at(x0 + x, z);
                let v = |a: f64, b: f64| -> [f32; 3] {
                    [
                        (c[0] + right[0] * a) as f32,
                        (c[1] + right[1] * a) as f32,
                        (c[2] + b) as f32,
                    ]
                };
                d.black.quad(v(sx, -sz), v(sx, sz), v(-sx, sz), v(-sx, -sz));
            }
        }
    }
}

fn unit(a: P2, b: P2) -> Option<P2> {
    let (x, y) = (b[0] - a[0], b[1] - a[1]);
    let l = x.hypot(y);
    (l > 1e-6).then_some([x / l, y / l])
}

/// The point `s` metres along `line` from its start, and the direction there.
fn along(line: &[P2], s: f64) -> Option<(P2, P2)> {
    let mut acc = 0.0;
    for seg in line.windows(2) {
        let l = (seg[1][0] - seg[0][0]).hypot(seg[1][1] - seg[0][1]);
        if l < 1e-9 {
            continue;
        }
        if acc + l >= s {
            let t = (s - acc) / l;
            return Some((
                [
                    seg[0][0] + (seg[1][0] - seg[0][0]) * t,
                    seg[0][1] + (seg[1][1] - seg[0][1]) * t,
                ],
                unit(seg[0], seg[1])?,
            ));
        }
        acc += l;
    }
    None
}

/// Draw the signs. `road_width` gives a road's width.
pub fn build(
    osm: &OsmData,
    proj: &Projection,
    gz: &dyn Fn(f64, f64) -> f64,
    in_clip: &dyn Fn(P2) -> bool,
    road_width: &dyn Fn(&Tags) -> f64,
) -> Drawn {
    let mut d = Drawn::default();
    let xy = |id: &i64| osm.nodes.get(id).map(|n| proj.xy(n.lat, n.lon));
    let roads: Vec<&Way> = osm
        .ways
        .iter()
        .filter(|w| on(&w.tags, "highway", &DRIVABLE) && w.refs.len() >= 2)
        .collect();
    // the roads at each end node
    let mut at_node: HashMap<i64, Vec<usize>> = HashMap::new();
    for (k, w) in roads.iter().enumerate() {
        for id in [w.refs[0], *w.refs.last().unwrap()] {
            at_node.entry(id).or_default().push(k);
        }
    }
    // roads passing through a node in their middle meet there too
    for (k, w) in roads.iter().enumerate() {
        for id in &w.refs[1..w.refs.len() - 1] {
            if let Some(v) = at_node.get_mut(id) {
                v.push(k);
            }
        }
    }
    let mut placed: Vec<(P2, u32)> = Vec::new();
    for (k, w) in roads.iter().enumerate() {
        let t = &w.tags;
        let Some(lim) = signed_limit(t) else { continue };
        if t.get("bridge").is_some_and(|v| v != "no") || t.get("tunnel").is_some_and(|v| v != "no")
        {
            continue;
        }
        let Some(line) = w.refs.iter().map(xy).collect::<Option<Vec<P2>>>() else {
            continue;
        };
        let oneway = on(t, "oneway", &["yes", "true", "1"])
            || on(t, "junction", &["roundabout", "circular"])
            || on(t, "highway", &["motorway"]);
        let backward = on(t, "oneway", &["-1", "reverse"]);
        // traffic comes on at the start (driving forward) and at the end (driving back)
        for (end, entering_forward) in [(w.refs[0], true), (*w.refs.last().unwrap(), false)] {
            if (entering_forward && backward) || (!entering_forward && oneway) {
                continue;
            }
            // a sign where traffic comes from a road with another limit
            // (only roads that bring traffic to this node: a one-way road leaving it does not)
            let feeds = |o: &Way| {
                let fwd = on(&o.tags, "oneway", &["yes", "true", "1"])
                    || on(&o.tags, "junction", &["roundabout", "circular"])
                    || on(&o.tags, "highway", &["motorway"]);
                let back = on(&o.tags, "oneway", &["-1", "reverse"]);
                !(fwd && o.refs[0] == end || back && *o.refs.last().unwrap() == end)
            };
            let others: Vec<&Way> = at_node
                .get(&end)
                .map(|v| {
                    v.iter()
                        .filter(|&&j| j != k)
                        .map(|&j| roads[j])
                        .filter(|o| feeds(o))
                        .collect()
                })
                .unwrap_or_default();
            if others.is_empty() || others.iter().all(|o| limit(&o.tags) == limit(t)) {
                continue;
            }
            // 15 m in from that end, travelling in
            let path: Vec<P2> = if entering_forward {
                line.clone()
            } else {
                line.iter().rev().copied().collect()
            };
            // 15 m in, or half way along a shorter road
            let len: f64 = path
                .windows(2)
                .map(|s| (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1]))
                .sum();
            let Some((p, v)) = along(&path, (len / 2.0).min(15.0)) else {
                continue;
            };
            if !in_clip(p) {
                continue;
            }
            let lateral = road_width(t) / 2.0 + 0.6;
            let q = [p[0] + v[1] * lateral, p[1] - v[0] * lateral];
            if placed
                .iter()
                .any(|(o, l)| *l == lim && (o[0] - q[0]).hypot(o[1] - q[1]) < 12.0)
            {
                continue;
            }
            placed.push((q, lim));
            sign(&mut d, q, gz(q[0], q[1]), v, lim);
            *d.counts.entry(SIGNS).or_default() += 1;
        }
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

    // a road running north: 0-1 km at 50 (way 10), 1-2 km at `lim` (way 11)
    fn two(lim: &str, extra: &str) -> String {
        format!(
            r#"<node id="1" lat="39.91" lon="32.85"/><node id="2" lat="39.92" lon="32.85"/><node id="3" lat="39.93" lon="32.85"/>
<way id="10"><nd ref="1"/><nd ref="2"/><tag k="highway" v="primary"/><tag k="maxspeed" v="50"/></way>
<way id="11"><nd ref="2"/><nd ref="3"/><tag k="highway" v="primary"/><tag k="maxspeed" v="{lim}"/>{extra}</way>"#
        )
    }

    #[test]
    fn a_sign_stands_where_the_limit_changes_on_the_right_of_traffic() {
        let d = run(&two("82", ""));
        // at node 2: northbound onto the 82 (east side, north of the node), southbound onto
        // the 50 (west side, south of it)
        assert_eq!(d.counts.get(SIGNS), Some(&2));
        let poles: Vec<[f32; 3]> = d
            .poles
            .positions
            .iter()
            .filter(|p| p[2] < 0.1)
            .copied()
            .collect();
        assert!(
            poles
                .iter()
                .any(|p| p[0] > 4.0 && p[1] > 10.0 && p[1] < 20.0),
            "{poles:?}"
        );
        assert!(
            poles
                .iter()
                .any(|p| p[0] < -4.0 && p[1] < -10.0 && p[1] > -20.0),
            "{poles:?}"
        );
        // the figures 8 and 2: 7 + 5 bars for one sign, 5 + 6 ("50") for the other
        assert_eq!(d.black.positions.len(), (7 + 5 + 5 + 6) * 4);
        // everything on a sign looks outwards: figures and white face at the traffic (north
        // of the node the sign is for northbound cars, so it looks south), the red disc's
        // faces and rim away from its middle. Engines hide faces seen from behind.
        let ctr_of = |p: [f32; 3]| {
            [
                if p[1] > 0.0 { 4.6f32 } else { -4.6 },
                // 5 cm in front of its pole, towards the traffic
                p[1].signum() * (15.0 - 0.05),
                2.25,
            ]
        };
        for m in [&d.black, &d.white] {
            for (p, n) in m.positions.iter().zip(&m.normals) {
                assert!(n[0].abs() < 1e-3 && n[1].abs() > 0.999);
                assert_eq!(p[1] > 0.0, n[1] < 0.0, "{p:?} {n:?}");
            }
        }
        for t in d.red.indices.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| d.red.positions[i as usize]);
            let n = d.red.normals[t[0] as usize];
            let ctr = ctr_of(a);
            let out: Vec<f32> = (0..3)
                .map(|k| (a[k] + b[k] + c[k]) / 3.0 - ctr[k])
                .collect();
            assert!(
                out[0] * n[0] + out[1] * n[1] + out[2] * n[2] > 0.0,
                "{out:?} {n:?}"
            );
        }
        // the same limit both sides: no sign
        assert!(run(&two("50", "")).counts.is_empty());
    }

    #[test]
    fn limits_by_law_and_one_way_roads() {
        // the same limit written two ways is no change: no sign
        assert!(run(&two("50 km/h", "")).counts.is_empty());
        // a limit in mph gets no sign (the figures are km/h), but its road still differs from
        // the 50 by its real speed: 30 mph is 48 km/h, so the 50 gets its sign
        let d = run(&two("30 mph", ""));
        assert_eq!(d.counts.get(SIGNS), Some(&1));
        let d = run(&two("31 mph", ""));
        assert!(d.counts.is_empty(), "31 mph is 50 km/h: {:?}", d.counts);
        // a road shorter than 15 m gets its sign half way along
        let short = two("70", "").replace(
            r#"lat="39.93" lon="32.85""#,
            r#"lat="39.92009" lon="32.85""#,
        );
        let d = run(&short);
        let north: Vec<f32> = d
            .poles
            .positions
            .iter()
            .filter(|p| p[1] > 0.0 && p[2] < 0.1)
            .map(|p| p[1])
            .collect();
        assert!(
            !north.is_empty() && north.iter().all(|y| *y > 3.0 && *y < 7.0),
            "{north:?}"
        );
        // nor is Turkey's urban limit by law written by its name next to a 50
        assert!(run(&two("TR:urban", "")).counts.is_empty());
        // a limit by law (the urban 50) has no sign of its own, though traffic comes onto it
        // from the 70: only the sign for the 70 going north
        let d = run(&two("70", "").replace(
            r#"v="50"/></way>"#,
            r#"v="50"/><tag k="maxspeed:type" v="TR:urban"/></way>"#,
        ));
        assert_eq!(d.counts.get(SIGNS), Some(&1));
        let p = d.poles.positions[0];
        assert!(p[1] > 10.0, "{p:?}");
        let d = run(&two("70", r#"<tag k="maxspeed:type" v="TR:rural"/>"#));
        // way 11 is by law: only the southbound sign onto way 10's 50
        assert_eq!(d.counts.get(SIGNS), Some(&1));
        // way 11 one way north: the sign at its start; none southbound onto the 50, as no
        // traffic comes south off way 11
        let d = run(&two("70", r#"<tag k="oneway" v="yes"/>"#));
        assert_eq!(d.counts.get(SIGNS), Some(&1));
        // way 11 one way south: traffic enters it only at its north end (no road there), and
        // comes off it onto the 50
        let d = run(&two("70", r#"<tag k="oneway" v="-1"/>"#));
        assert_eq!(d.counts.get(SIGNS), Some(&1));
        let p = d.poles.positions[0];
        assert!(p[0] < -4.0 && p[1] < -10.0, "{p:?}");
    }

    #[test]
    fn figures_are_lit_as_on_a_clock() {
        assert_eq!(bars(8), [true; 7]);
        assert_eq!(bars(1).iter().filter(|b| **b).count(), 2);
        assert_eq!(
            signed_limit(&[("maxspeed".into(), "82".into())].into_iter().collect()),
            Some(82)
        );
        assert_eq!(
            signed_limit(
                &[("maxspeed".into(), "TR:urban".into())]
                    .into_iter()
                    .collect()
            ),
            None
        );
        assert_eq!(
            signed_limit(
                &[("maxspeed".into(), "50 km/h".into())]
                    .into_iter()
                    .collect()
            ),
            Some(50)
        );
    }
}
