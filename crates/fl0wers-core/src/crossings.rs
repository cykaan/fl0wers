//! Railway level crossings and buffer stops.
//!
//! Level crossings (`railway=level_crossing`, a road over the line, and `railway=crossing`,
//! a path over it): what the map says stands at them is drawn on each road approach (one
//! on a one-way road), on
//! the right of the traffic coming up to the line, far enough back to clear every track
//! there:
//! - `crossing:barrier=half|double_half` an arm over the near half of the road,
//!   `full|yes|double` an arm over all of it (red and white, on its housing);
//! - `crossing:light=yes` a pair of red lamps on a pole;
//! - `crossing:saltire=yes` the St Andrew's cross sign.
//!
//! A road crossing of a main line with nothing mapped about barriers (or `barrier=no`) gets
//! the cross sign anyway: in Turkey it marks every crossing without barriers. This is a
//! guess, counted on its own in the summary; `--no-guessed-crossing-signs` leaves it off,
//! and `crossing:saltire=no` always wins. Tram, light-rail and path crossings get only what
//! the map says.
//!
//! Buffer stops (`railway=buffer_stop`) at the end of a track: a concrete block with two
//! red buffers facing the track. Neither is drawn on bridges or underground.

use crate::build::Projection;
use crate::mesh::Mesh;
use crate::osm::{OsmData, Tags};
use crate::power::beam;
use std::collections::{BTreeMap, HashMap};

type P2 = [f64; 2];
type P3 = [f64; 3];

/// What this module drew: meshes by part, and counts by kind.
#[derive(Default)]
pub struct Drawn {
    pub posts: Mesh,
    pub red: Mesh,
    pub white: Mesh,
    pub lamps: Mesh,
    pub concrete: Mesh,
    pub counts: BTreeMap<&'static str, usize>,
}

/// The cross sign drawn from the map, and guessed.
pub const SIGNS_MAPPED: &str = "level crossing signs";
pub const SIGNS_GUESSED: &str =
    "level crossing signs, guessed (crossings with no barriers; --no-guessed-crossing-signs)";

fn on(t: &Tags, k: &str, v: &[&str]) -> bool {
    t.get(k).is_some_and(|x| v.contains(&x.as_str()))
}

fn raised_or_buried(t: &Tags) -> bool {
    on(
        t,
        "bridge",
        &["yes", "viaduct", "aqueduct", "cantilever", "movable"],
    ) || t.get("tunnel").is_some_and(|v| v != "no")
        || t.get("layer")
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(0)
            != 0
        || on(t, "location", &["underground"])
}

fn is_track(t: &Tags) -> bool {
    on(
        t,
        "railway",
        &[
            "rail",
            "light_rail",
            "narrow_gauge",
            "tram",
            "subway",
            "preserved",
            "monorail",
            "funicular",
        ],
    )
}

/// A box: centre `c` (its middle, not its base), half extents along the unit axes `a`, `b`, `n` (any handedness).
pub(crate) fn block(m: &mut Mesh, c: P3, [a, b, n]: [P3; 3], [ha, hb, hn]: [f64; 3]) {
    let cr = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    let hn = if cr[0] * n[0] + cr[1] * n[1] + cr[2] * n[2] < 0.0 {
        -hn
    } else {
        hn
    };
    let v = |sa: f64, sb: f64, sn: f64| -> [f32; 3] {
        let mut q = [0f32; 3];
        for k in 0..3 {
            q[k] = (c[k] + a[k] * ha * sa + b[k] * hb * sb + n[k] * hn * sn) as f32;
        }
        q
    };
    // a right-handed frame now: each face wound outwards
    m.quad(
        v(-1., -1., 1.),
        v(1., -1., 1.),
        v(1., 1., 1.),
        v(-1., 1., 1.),
    );
    m.quad(
        v(-1., 1., -1.),
        v(1., 1., -1.),
        v(1., -1., -1.),
        v(-1., -1., -1.),
    );
    m.quad(
        v(1., -1., -1.),
        v(1., 1., -1.),
        v(1., 1., 1.),
        v(1., -1., 1.),
    );
    m.quad(
        v(-1., -1., 1.),
        v(-1., 1., 1.),
        v(-1., 1., -1.),
        v(-1., -1., -1.),
    );
    m.quad(
        v(-1., 1., -1.),
        v(-1., 1., 1.),
        v(1., 1., 1.),
        v(1., 1., -1.),
    );
    m.quad(
        v(-1., -1., -1.),
        v(1., -1., -1.),
        v(1., -1., 1.),
        v(-1., -1., 1.),
    );
}

const UP: P3 = [0.0, 0.0, 1.0];

/// The cross sign on its post at `q` (ground `g`), facing traffic moving along `v`.
fn saltire(d: &mut Drawn, q: P2, g: f64, v: P2) {
    beam(&mut d.posts, [q[0], q[1], g], [q[0], q[1], g + 2.95], 0.08);
    let r = [v[1], -v[0], 0.0];
    let face = [-v[0], -v[1], 0.0];
    let c = [q[0] + face[0] * 0.07, q[1] + face[1] * 0.07, g + 2.55];
    let (s, k) = 50f64.to_radians().sin_cos();
    for side in [1.0, -1.0] {
        let a = [r[0] * k * side, r[1] * k * side, s];
        // red, white, red along each 1.2 m arm
        for (i, off) in [-0.4, 0.0, 0.4].into_iter().enumerate() {
            let p = [
                c[0] + a[0] * off,
                c[1] + a[1] * off,
                c[2] + a[2] * off + 0.01 * side,
            ];
            let w = [
                a[1] * face[2] - a[2] * face[1],
                a[2] * face[0] - a[0] * face[2],
                a[0] * face[1] - a[1] * face[0],
            ];
            let m = if i == 1 { &mut d.white } else { &mut d.red };
            block(m, p, [a, w, face], [0.2, 0.1, 0.015]);
        }
    }
}

/// Two red lamps on a black board, on their pole at `q`, facing traffic moving along `v`.
fn lamps(d: &mut Drawn, q: P2, g: f64, v: P2) {
    beam(&mut d.posts, [q[0], q[1], g], [q[0], q[1], g + 2.3], 0.08);
    let r = [v[1], -v[0], 0.0];
    let face = [-v[0], -v[1], 0.0];
    let c = [q[0] + face[0] * 0.08, q[1] + face[1] * 0.08, g + 2.05];
    block(&mut d.posts, c, [r, UP, face], [0.4, 0.14, 0.04]);
    for x in [-0.22, 0.22] {
        let p = [
            c[0] + r[0] * x + face[0] * 0.05,
            c[1] + r[1] * x + face[1] * 0.05,
            c[2],
        ];
        block(&mut d.lamps, p, [r, UP, face], [0.09, 0.09, 0.03]);
    }
}

/// A barrier housing at `q` with its arm reaching `len` metres across the road (towards
/// `-r`), down and closed, striped red and white.
fn barrier(d: &mut Drawn, q: P2, g: f64, v: P2, len: f64) {
    let r = [v[1], -v[0], 0.0];
    let fw = [v[0], v[1], 0.0];
    // standing on the ground, its top a little above the arm
    block(
        &mut d.white,
        [q[0], q[1], g + 0.6],
        [fw, r, UP],
        [0.2, 0.2, 0.6],
    );
    let n = (len / 0.6).ceil() as usize;
    for i in 0..n {
        let (t0, t1) = (i as f64 * 0.6, ((i + 1) as f64 * 0.6).min(len));
        let a = [q[0] - r[0] * t0, q[1] - r[1] * t0, g + 0.95];
        let b = [q[0] - r[0] * t1, q[1] - r[1] * t1, g + 0.95];
        beam(
            if i % 2 == 0 { &mut d.red } else { &mut d.white },
            a,
            b,
            0.1,
        );
    }
}

fn unit(a: P2, b: P2) -> Option<P2> {
    let (x, y) = (b[0] - a[0], b[1] - a[1]);
    let l = x.hypot(y);
    (l > 1e-6).then_some([x / l, y / l])
}

fn seg_d(p: P2, a: P2, b: P2) -> f64 {
    crate::features::seg_d(p, a, b)
}

/// Draw the crossings and buffer stops in `osm`. `road_width` gives a road's width,
/// `guess` puts the cross sign on crossings with no barriers mapped.
pub fn build(
    osm: &OsmData,
    proj: &Projection,
    gz: &dyn Fn(f64, f64) -> f64,
    in_clip: &dyn Fn(P2) -> bool,
    road_width: &dyn Fn(&Tags) -> f64,
    guess: bool,
) -> Drawn {
    let mut d = Drawn::default();
    let xy = |id: &i64| osm.nodes.get(id).map(|n| proj.xy(n.lat, n.lon));
    // the nodes we care about, and the ways through each
    let mut want: HashMap<i64, Vec<usize>> = HashMap::new();
    for (id, n) in &osm.nodes {
        if on(
            &n.tags,
            "railway",
            &["level_crossing", "crossing", "buffer_stop"],
        ) {
            want.insert(*id, Vec::new());
        }
    }
    if want.is_empty() {
        return d;
    }
    let mut tracks: Vec<(P2, P2)> = Vec::new();
    for (wi, w) in osm.ways.iter().enumerate() {
        for r in &w.refs {
            if let Some(v) = want.get_mut(r) {
                if v.last() != Some(&wi) {
                    v.push(wi);
                }
            }
        }
        if is_track(&w.tags) {
            let pts: Vec<P2> = w.refs.iter().filter_map(xy).collect();
            tracks.extend(pts.windows(2).map(|s| (s[0], s[1])));
        }
    }
    let mut ids: Vec<&i64> = want.keys().collect();
    ids.sort();
    // posts already standing, so two crossing nodes of one double track share their signs
    let mut posts: Vec<P2> = Vec::new();
    for id in ids {
        let node = &osm.nodes[id];
        let Some(p) = xy(id) else { continue };
        if !in_clip(p) {
            continue;
        }
        let ways: Vec<&crate::osm::Way> = want[id].iter().map(|&i| &osm.ways[i]).collect();
        if ways.iter().any(|w| raised_or_buried(&w.tags)) {
            continue;
        }
        let t = &node.tags;
        let rails: Vec<_> = ways.iter().filter(|w| is_track(&w.tags)).collect();
        if rails.is_empty() {
            continue;
        }
        // the direction a way runs through the node (its neighbours either side)
        let dir_at = |w: &crate::osm::Way| -> Option<P2> {
            let i = w.refs.iter().position(|r| r == id)?;
            let a = if i > 0 { xy(&w.refs[i - 1])? } else { p };
            let b = if i + 1 < w.refs.len() {
                xy(&w.refs[i + 1])?
            } else {
                p
            };
            unit(a, b)
        };
        if on(t, "railway", &["buffer_stop"]) {
            // outwards: from the track's last point before the stop to the stop
            let Some(out) = rails.iter().find_map(|w| {
                let i = w.refs.iter().position(|r| r == id)?;
                let prev = if i + 1 == w.refs.len() {
                    w.refs.get(i.checked_sub(1)?)?
                } else if i == 0 {
                    w.refs.get(1)?
                } else {
                    return None;
                };
                unit(xy(prev)?, p)
            }) else {
                continue;
            };
            let g = gz(p[0], p[1]);
            let side = [-out[1], out[0], 0.0];
            let o3 = [out[0], out[1], 0.0];
            block(
                &mut d.concrete,
                [p[0] + out[0] * 0.6, p[1] + out[1] * 0.6, g + 0.6],
                [o3, side, UP],
                [0.5, 1.1, 0.6],
            );
            for s in [-0.875, 0.875] {
                let base = [p[0] + side[0] * s, p[1] + side[1] * s];
                let a = [base[0] + out[0] * 0.1, base[1] + out[1] * 0.1, g + 1.05];
                let b = [base[0] - out[0] * 0.4, base[1] - out[1] * 0.4, g + 1.05];
                beam(&mut d.red, a, b, 0.34);
            }
            *d.counts.entry("buffer stops").or_default() += 1;
            continue;
        }
        let Some(rail) = dir_at(rails[0]) else {
            continue;
        };
        // the guess is for main lines only (`railway=rail`), never trams or light rail
        let main_line = rails.iter().any(|w| on(&w.tags, "railway", &["rail"]));
        let road_crossing = on(t, "railway", &["level_crossing"]);
        let Some(road) = ways
            .iter()
            .filter(|w| w.tags.contains_key("highway"))
            .max_by(|a, b| road_width(&a.tags).total_cmp(&road_width(&b.tags)))
        else {
            continue;
        };
        let Some(u) = dir_at(road) else { continue };
        let w = road_width(&road.tags);
        let barrier_kind = t.get("crossing:barrier").map(String::as_str);
        let has_barrier = barrier_kind.is_some_and(|b| b != "no");
        let light = on(t, "crossing:light", &["yes"]);
        let sign = match t.get("crossing:saltire").map(String::as_str) {
            Some("yes") => Some(SIGNS_MAPPED),
            Some(_) => None,
            None if guess && road_crossing && main_line && !has_barrier => Some(SIGNS_GUESSED),
            None => None,
        };
        if !has_barrier && !light && sign.is_none() {
            continue;
        }
        let sin = (u[0] * rail[1] - u[1] * rail[0]).abs().max(0.35);
        // each approach: traffic moving along v towards the line, coming from side s
        // a one-way road is only approached from one side (`u` runs with the way)
        let sides: &[f64] = match road.tags.get("oneway").map(String::as_str) {
            Some("yes" | "true" | "1") => &[-1.0],
            Some("-1" | "reverse") => &[1.0],
            _ if on(&road.tags, "junction", &["roundabout", "circular"])
                || on(&road.tags, "highway", &["motorway"]) =>
            {
                &[-1.0]
            }
            _ => &[1.0, -1.0],
        };
        for &s in sides {
            let v = [-u[0] * s, -u[1] * s];
            let right = [v[1], -v[0]];
            let lateral = w / 2.0 + 0.8;
            // back from the line until 3.5 m clear of every track
            let mut back = 4.0 / sin;
            let at = |back: f64| {
                [
                    p[0] + u[0] * s * back + right[0] * lateral,
                    p[1] + u[1] * s * back + right[1] * lateral,
                ]
            };
            while back < 25.0 && tracks.iter().any(|&(a, b)| seg_d(at(back), a, b) < 3.5) {
                back += 0.5;
            }
            let q = at(back);
            if posts.iter().any(|o| (o[0] - q[0]).hypot(o[1] - q[1]) < 4.0) {
                continue;
            }
            posts.push(q);
            let g = gz(q[0], q[1]);
            // side by side along the road: barrier nearest the line, then lamps, then sign
            let step = [u[0] * s * 0.9, u[1] * s * 0.9];
            let mut k = 0.0;
            if has_barrier {
                let len = match barrier_kind {
                    Some("half" | "double_half") => w / 2.0 + 0.8,
                    _ => w + 0.8,
                };
                barrier(&mut d, q, g, v, len);
                *d.counts.entry("level crossing barriers").or_default() += 1;
                k += 1.0;
            }
            if light {
                let l = [q[0] + step[0] * k, q[1] + step[1] * k];
                lamps(&mut d, l, gz(l[0], l[1]), v);
                *d.counts.entry("level crossing lights").or_default() += 1;
                k += 1.0;
            }
            if let Some(label) = sign {
                let l = [q[0] + step[0] * k, q[1] + step[1] * k];
                saltire(&mut d, l, gz(l[0], l[1]), v);
                *d.counts.entry(label).or_default() += 1;
            }
        }
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(extra: &str, guess: bool) -> Drawn {
        let plain = if extra.is_empty() {
            r#"<node id="2" lat="39.9200" lon="32.8500"/>"#
        } else {
            ""
        };
        // a road running north over a main line running east
        let xml = format!(
            r#"<osm>
<node id="1" lat="39.9190" lon="32.8500"/>{plain}
<node id="3" lat="39.9210" lon="32.8500"/>
<node id="4" lat="39.9200" lon="32.8490"/><node id="5" lat="39.9200" lon="32.8510"/>
<node id="6" lat="39.9200" lon="32.8520"><tag k="railway" v="buffer_stop"/></node>
{extra}
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><tag k="highway" v="tertiary"/></way>
<way id="11"><nd ref="4"/><nd ref="2"/><nd ref="5"/><nd ref="6"/><tag k="railway" v="rail"/></way>
</osm>"#
        );
        let osm = crate::osm::parse(&xml).unwrap();
        let proj = Projection::new(39.92, 32.85);
        build(&osm, &proj, &|_, _| 0.0, &|_| true, &|_| 7.5, guess)
    }

    #[test]
    fn mapped_barriers_and_lights_stand_clear_of_the_track() {
        let d = run(
            r#"<node id="2" lat="39.9200" lon="32.8500"><tag k="railway" v="level_crossing"/><tag k="crossing:barrier" v="half"/><tag k="crossing:light" v="yes"/></node>"#,
            true,
        );
        assert_eq!(d.counts.get("level crossing barriers"), Some(&2));
        assert_eq!(d.counts.get("level crossing lights"), Some(&2));
        // barriers: no guessed sign
        assert!(!d.counts.contains_key(SIGNS_GUESSED));
        // nothing within 3 m of the track (y = 0), except the buffer stop at its end
        for p in d.posts.positions.iter().chain(&d.red.positions) {
            if p[0] < 100.0 {
                assert!(p[1].abs() > 3.0, "{p:?}");
            }
        }
        // a half barrier reaches the road's middle, not past it
        let xs: Vec<f32> = d
            .red
            .positions
            .iter()
            .filter(|p| p[0] < 50.0)
            .map(|p| p[0])
            .collect();
        let (lo, hi) = xs
            .iter()
            .fold((f32::MAX, f32::MIN), |a, &x| (a.0.min(x), a.1.max(x)));
        assert!(lo > -4.6 && hi < 4.6 && lo < -0.1 && hi > 0.1, "{lo} {hi}");
        // everything stands on the ground (z = 0), none of it buried
        for m in [&d.posts, &d.red, &d.white, &d.lamps, &d.concrete] {
            let low = m.positions.iter().map(|p| p[2]).fold(f32::MAX, f32::min);
            assert!(low > -0.01, "{low}");
        }
        let housing_top = d
            .white
            .positions
            .iter()
            .filter(|p| p[2] > 1.0)
            .map(|p| p[2])
            .fold(f32::MIN, f32::max);
        assert!(housing_top > 1.1 && housing_top < 1.3, "{housing_top}");
        assert_eq!(d.counts.get("buffer stops"), Some(&1));
    }

    #[test]
    fn a_bare_crossing_gets_a_guessed_sign_only_when_asked() {
        let bare = r#"<node id="2" lat="39.9200" lon="32.8500"><tag k="railway" v="level_crossing"/></node>"#;
        assert_eq!(run(bare, true).counts.get(SIGNS_GUESSED), Some(&2));
        assert!(!run(bare, false).counts.contains_key(SIGNS_GUESSED));
        let no = r#"<node id="2" lat="39.9200" lon="32.8500"><tag k="railway" v="level_crossing"/><tag k="crossing:saltire" v="no"/></node>"#;
        let d = run(no, true);
        assert!(
            d.counts.keys().all(|k| !k.starts_with("level crossing")),
            "{:?}",
            d.counts
        );
        let yes = r#"<node id="2" lat="39.9200" lon="32.8500"><tag k="railway" v="level_crossing"/><tag k="crossing:saltire" v="yes"/></node>"#;
        assert_eq!(run(yes, false).counts.get(SIGNS_MAPPED), Some(&2));
        // light rail is not a main line: no guess
        let light = bare;
        let xml = format!(
            r#"<osm><node id="1" lat="39.9190" lon="32.8500"/>{light}<node id="3" lat="39.9210" lon="32.8500"/>
<node id="4" lat="39.9200" lon="32.8490"/><node id="5" lat="39.9200" lon="32.8510"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><tag k="highway" v="tertiary"/></way>
<way id="11"><nd ref="4"/><nd ref="2"/><nd ref="5"/><tag k="railway" v="light_rail"/></way></osm>"#
        );
        let osm = crate::osm::parse(&xml).unwrap();
        let d = build(
            &osm,
            &Projection::new(39.92, 32.85),
            &|_, _| 0.0,
            &|_| true,
            &|_| 7.5,
            true,
        );
        assert!(d.counts.is_empty(), "{:?}", d.counts);
    }

    #[test]
    fn a_one_way_road_is_signed_for_its_traffic_only() {
        let bare = r#"<node id="2" lat="39.9200" lon="32.8500"><tag k="railway" v="level_crossing"/></node>"#;
        let mut d = run(bare, true);
        assert_eq!(d.counts.get(SIGNS_GUESSED), Some(&2));
        // the same road, one way north: one sign, south of the line on the east side
        let xml_one = |o: &str| {
            format!(
                r#"<osm><node id="1" lat="39.9190" lon="32.8500"/>{bare}<node id="3" lat="39.9210" lon="32.8500"/>
<node id="4" lat="39.9200" lon="32.8490"/><node id="5" lat="39.9200" lon="32.8510"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><tag k="highway" v="tertiary"/><tag k="oneway" v="{o}"/></way>
<way id="11"><nd ref="4"/><nd ref="2"/><nd ref="5"/><tag k="railway" v="rail"/></way></osm>"#
            )
        };
        let proj = Projection::new(39.92, 32.85);
        for (o, south) in [("yes", true), ("-1", false)] {
            let osm = crate::osm::parse(&xml_one(o)).unwrap();
            d = build(&osm, &proj, &|_, _| 0.0, &|_| true, &|_| 7.5, true);
            assert_eq!(d.counts.get(SIGNS_GUESSED), Some(&1), "{o}");
            let p = d.posts.positions[0];
            assert_eq!(p[1] < 0.0, south, "{o}: {p:?}");
            // on the right of the traffic: east going north, west going south
            assert_eq!(p[0] > 0.0, south, "{o}: {p:?}");
        }
    }

    #[test]
    fn a_buffer_stop_faces_back_down_the_track() {
        let d = run("", true);
        // the block sits past the stop (x > its node), the buffers reach back towards the track
        let stop_x = (32.8520 - 32.85) * 111_195.0 * 39.92f64.to_radians().cos();
        let (lo, hi) = d
            .concrete
            .positions
            .iter()
            .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
        assert!(
            lo as f64 > stop_x && (hi as f64) < stop_x + 1.3,
            "{lo} {hi} {stop_x}"
        );
        let rlo = d
            .red
            .positions
            .iter()
            .map(|p| p[0])
            .fold(f32::MAX, f32::min);
        assert!((rlo as f64) < stop_x - 0.3);
        let (zlo, zhi) = d
            .concrete
            .positions
            .iter()
            .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[2]), a.1.max(p[2])));
        assert!(zlo.abs() < 0.01 && zhi > 1.1 && zhi < 1.3, "{zlo} {zhi}");
    }
}
