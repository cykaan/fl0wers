//! Substations (`power=substation`) mapped as an area with no building on it: a closed way,
//! or a multipolygon relation (its outer pieces joined into rings; its inner ones holes, kept
//! clear of transformers).
//!
//! The map gives the outline; what stands inside is almost never mapped. So, as a guess
//! (counted apart; `--no-guessed-substations` leaves it off):
//!
//! - a wire fence, 2.4 m high, round the outline, unless a fence or wall is mapped
//!   on it (the outline's own `barrier` tag, or a barrier way along it);
//! - transformers inside: none guessed where the map puts `power=transformer` points in it
//!   (those are drawn where mapped); else one for every 250 m² (1 to 6), in a row down the
//!   middle of the yard's long side, 6 m apart (further rows 5 m to either side when the row
//!   is full), each with its middle 3 m clear of the fence and of any hole (its plinth at
//!   least 1.4 m). A yard under 25 m² gets one, unfenced (a
//!   kiosk), where it fits inside.
//!
//! Nothing for a substation with a building on it (drawn as the building), mapped as a point,
//! indoors or underground.

use crate::build::Projection;
use crate::crossings::block;
use crate::features::{inside, min_rect, seg_d};
use crate::mesh::Mesh;
use crate::osm::{OsmData, Tags};
use crate::power::beam;
use std::collections::{BTreeMap, HashSet};

type P2 = [f64; 2];
type P3 = [f64; 3];

const UP: P3 = [0.0, 0.0, 1.0];
const FENCE_H: f64 = 2.4;

pub const FENCED: &str = "substations fenced, guessed (--no-guessed-substations)";
pub const TRANSFORMERS: &str = "substation transformers, guessed (--no-guessed-substations)";

#[derive(Default)]
pub struct Drawn {
    pub fence: Mesh,
    pub posts: Mesh,
    pub tanks: Mesh,
    pub fins: Mesh,
    pub bushings: Mesh,
    pub counts: BTreeMap<&'static str, usize>,
}

fn on(t: &Tags, k: &str, v: &[&str]) -> bool {
    t.get(k).is_some_and(|x| v.contains(&x.as_str()))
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

/// A wire fence along the closed ring `r`: a post every 3 m or less, a rail at the foot and
/// the top, seven wires between.
fn fence(d: &mut Drawn, r: &[P2], gz: &dyn Fn(f64, f64) -> f64) {
    let n = r.len();
    for i in 0..n {
        let (a, b) = (r[i], r[(i + 1) % n]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l < 1e-6 {
            continue;
        }
        let k = (l / 3.0).ceil().max(1.0) as usize;
        for j in 0..k {
            let s0 = j as f64 / k as f64;
            let s1 = (j + 1) as f64 / k as f64;
            let p0 = [a[0] + (b[0] - a[0]) * s0, a[1] + (b[1] - a[1]) * s0];
            let p1 = [a[0] + (b[0] - a[0]) * s1, a[1] + (b[1] - a[1]) * s1];
            let (g0, g1) = (gz(p0[0], p0[1]), gz(p1[0], p1[1]));
            beam(
                &mut d.posts,
                [p0[0], p0[1], g0],
                [p0[0], p0[1], g0 + FENCE_H + 0.1],
                0.06,
            );
            // rails at the foot and the top, wires between (see-through, as chain link is
            // from any distance a game is seen at)
            for z in [0.1, FENCE_H] {
                beam(
                    &mut d.posts,
                    [p0[0], p0[1], g0 + z],
                    [p1[0], p1[1], g1 + z],
                    0.05,
                );
            }
            for k in 1..8 {
                let z = 0.1 + (FENCE_H - 0.1) * k as f64 / 8.0;
                beam(
                    &mut d.fence,
                    [p0[0], p0[1], g0 + z],
                    [p1[0], p1[1], g1 + z],
                    0.015,
                );
            }
        }
    }
}

/// A transformer at `c`, its long side along `u`: the tank, cooling fins on its long sides,
/// three bushings on top.
fn transformer(d: &mut Drawn, c: P2, g: f64, u: P2) {
    let v = [-u[1], u[0]];
    let (ua, va) = ([u[0], u[1], 0.0], [v[0], v[1], 0.0]);
    // on a low plinth
    block(
        &mut d.tanks,
        [c[0], c[1], g + 0.15],
        [ua, va, UP],
        [1.6, 1.2, 0.15],
    );
    block(
        &mut d.tanks,
        [c[0], c[1], g + 1.3],
        [ua, va, UP],
        [1.2, 0.8, 1.0],
    );
    for side in [-1.0, 1.0] {
        for k in [-0.8, -0.27, 0.27, 0.8] {
            let q = [
                c[0] + u[0] * k + v[0] * 0.95 * side,
                c[1] + u[1] * k + v[1] * 0.95 * side,
            ];
            block(
                &mut d.fins,
                [q[0], q[1], g + 1.2],
                [ua, va, UP],
                [0.04, 0.15, 0.75],
            );
        }
    }
    for k in [-0.6, 0.0, 0.6] {
        let q = [c[0] + u[0] * k, c[1] + u[1] * k];
        beam(
            &mut d.bushings,
            [q[0], q[1], g + 2.3],
            [q[0], q[1], g + 3.1],
            0.14,
        );
    }
    *d.counts.entry(TRANSFORMERS).or_default() += 1;
}

/// Draw them.
pub fn build(
    osm: &OsmData,
    proj: &Projection,
    gz: &dyn Fn(f64, f64) -> f64,
    in_clip: &dyn Fn(P2) -> bool,
) -> Drawn {
    let mut d = Drawn::default();
    let is_yard = |t: &Tags| {
        on(t, "power", &["substation"])
            && !t.contains_key("building")
            && !t.contains_key("building:part")
            && !on(t, "location", &["indoor", "underground", "roof", "rooftop"])
            && !t
                .get("layer")
                .and_then(|v| v.parse::<i32>().ok())
                .is_some_and(|l| l < 0)
    };
    let is_area_rel = |t: &Tags| on(t, "type", &["multipolygon"]);
    if !osm.ways.iter().any(|w| is_yard(&w.tags))
        && !osm
            .relations
            .iter()
            .any(|r| is_area_rel(&r.tags) && is_yard(&r.tags))
    {
        return d;
    }
    let xy = |id: &i64| osm.nodes.get(id).map(|n| proj.xy(n.lat, n.lon));
    // nodes on a mapped fence or wall: an outline mostly on them is fenced already
    let fenced: HashSet<i64> = osm
        .ways
        .iter()
        .filter(|w| on(&w.tags, "barrier", &["fence", "wall", "retaining_wall"]))
        .flat_map(|w| w.refs.iter().copied())
        .collect();
    let transformers: Vec<P2> = osm
        .nodes
        .values()
        .filter(|n| on(&n.tags, "power", &["transformer"]))
        .map(|n| proj.xy(n.lat, n.lon))
        .collect();
    // the yards: (outline as closed node ids, holes, mapped with a barrier tag): ways, and
    // multipolygon relations (outer pieces joined into rings, inner ones as holes)
    let ways_by_id: std::collections::HashMap<i64, &crate::osm::Way> =
        osm.ways.iter().map(|w| (w.id, w)).collect();
    let mut yards: Vec<(Vec<i64>, Vec<Vec<P2>>, bool)> = Vec::new();
    for w in osm.ways.iter().filter(|w| is_yard(&w.tags)) {
        if w.refs.len() >= 4 && w.refs.first() == w.refs.last() {
            yards.push((w.refs.clone(), Vec::new(), w.tags.contains_key("barrier")));
        }
    }
    for r in osm
        .relations
        .iter()
        .filter(|r| is_area_rel(&r.tags) && is_yard(&r.tags))
    {
        let pieces = |role: &str| -> Vec<Vec<i64>> {
            r.members
                .iter()
                .filter(|m| {
                    m.kind == "way" && (m.role == role || role == "outer" && m.role.is_empty())
                })
                .filter_map(|m| ways_by_id.get(&m.id).map(|w| w.refs.clone()))
                .collect()
        };
        let holes: Vec<Vec<P2>> = crate::build::assemble_rings_pub(pieces("inner"))
            .iter()
            .filter_map(|h| h[..h.len() - 1].iter().map(xy).collect())
            .collect();
        for outer in crate::build::assemble_rings_pub(pieces("outer")) {
            yards.push((outer, holes.clone(), r.tags.contains_key("barrier")));
        }
    }
    for (refs, holes, barrier) in yards {
        let Some(ring) = refs[..refs.len() - 1]
            .iter()
            .map(xy)
            .collect::<Option<Vec<P2>>>()
        else {
            continue;
        };
        let a = area(&ring);
        let Some((c, u, len, wid)) = min_rect(&ring) else {
            continue;
        };
        if a < 4.0 || !in_clip(c) {
            continue;
        }
        let g = ring.iter().map(|p| gz(p[0], p[1])).fold(f64::MAX, f64::min);
        if a < 25.0 {
            // only where its fins (1.1 m out from the middle) and plinth stay inside
            let v = [-u[1], u[0]];
            // (and clear of its holes)
            let corners: Vec<P2> = [(-1.6, -1.2), (1.6, -1.2), (1.6, 1.2), (-1.6, 1.2)]
                .iter()
                .map(|&(s, t)| [c[0] + u[0] * s + v[0] * t, c[1] + u[1] * s + v[1] * t])
                .collect();
            let fits = corners.iter().all(|&q| inside(&ring, q))
                && !holes.iter().any(|h| crate::fuel::overlap(&corners, h));
            if fits && !transformers.iter().any(|&t| inside(&ring, t)) {
                transformer(&mut d, c, g, u);
            }
            continue;
        }
        let on_fence = refs.iter().filter(|r| fenced.contains(r)).count();
        if !barrier && on_fence * 2 < refs.len() {
            fence(&mut d, &ring, gz);
            *d.counts.entry(FENCED).or_default() += 1;
        }
        if transformers.iter().any(|&t| inside(&ring, t)) {
            continue;
        }
        // a grid along the long side, 6 m by 5 m: the middle row first, from its middle out
        let want = ((a / 250.0).floor() as usize).clamp(1, 6);
        let v = [-u[1], u[0]];
        let (ni, nj) = (
            ((len / 6.0).floor() as i32).max(1),
            ((wid / 5.0).floor() as i32).max(1),
        );
        let mut spots: Vec<P2> = Vec::new();
        for i in 0..ni {
            for j in 0..nj {
                let s = (i as f64 - (ni - 1) as f64 / 2.0) * 6.0;
                let t = (j as f64 - (nj - 1) as f64 / 2.0) * 5.0;
                spots.push([c[0] + u[0] * s + v[0] * t, c[1] + u[1] * s + v[1] * t]);
            }
        }
        let across = |p: &P2| ((p[0] - c[0]) * v[0] + (p[1] - c[1]) * v[1]).abs();
        let along = |p: &P2| ((p[0] - c[0]) * u[0] + (p[1] - c[1]) * u[1]).abs();
        spots.sort_by(|p, q| {
            across(p)
                .total_cmp(&across(q))
                .then(along(p).total_cmp(&along(q)))
        });
        let n = ring.len();
        let clear = |q: P2| {
            inside(&ring, q)
                && (0..n).all(|i| seg_d(q, ring[i], ring[(i + 1) % n]) >= 3.0)
                && holes.iter().all(|h| {
                    let m = h.len();
                    !inside(h, q) && (0..m).all(|i| seg_d(q, h[i], h[(i + 1) % m]) >= 3.0)
                })
        };
        for q in spots.into_iter().filter(|&q| clear(q)).take(want) {
            transformer(&mut d, q, gz(q[0], q[1]), u);
        }
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(body: &str) -> Drawn {
        let osm = crate::osm::parse(&format!("<osm>{body}</osm>")).unwrap();
        build(&osm, &Projection::new(39.92, 32.85), &|_, _| 0.0, &|_| true)
    }

    // a 40 x 25 m yard (1000 m²)
    const YARD: &str = r#"<node id="1" lat="39.92000" lon="32.85000"/><node id="2" lat="39.92000" lon="32.85047"/>
<node id="3" lat="39.920225" lon="32.85047"/><node id="4" lat="39.920225" lon="32.85000"/>"#;

    #[test]
    fn a_yard_gets_a_fence_and_transformers_inside_it() {
        let d = run(&format!(
            r#"{YARD}<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="power" v="substation"/></way>"#
        ));
        assert_eq!(d.counts.get(FENCED), Some(&1));
        // 1000 m²: 4, in one row down the middle (along x)
        assert_eq!(d.counts.get(TRANSFORMERS), Some(&4));
        let (lo, hi) = d.tanks.bounds().unwrap();
        assert!(
            lo[0] > 1.5 && hi[0] < 38.5 && lo[1] > 1.5 && hi[1] < 23.5,
            "{lo:?} {hi:?}"
        );
        let (lo, hi) = d.tanks.bounds().unwrap();
        assert!(hi[1] - lo[1] < 3.0, "one row: {lo:?} {hi:?}");
        // the fence stands on the outline, its top rail at 2.4 m
        let (flo, fhi) = d.posts.bounds().unwrap();
        assert!(
            flo[0].abs() < 0.1 && (fhi[2] - 2.5).abs() < 0.05,
            "{flo:?} {fhi:?}"
        );
    }

    #[test]
    fn a_multipolygon_yard_with_a_hole() {
        // the yard as a relation of two outer pieces, a 10 x 10 m hole in its middle
        let d = run(&format!(
            r#"{YARD}<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/></way>
<way id="11"><nd ref="3"/><nd ref="4"/><nd ref="1"/></way>
<node id="31" lat="39.92007" lon="32.85017"/><node id="32" lat="39.92007" lon="32.85029"/>
<node id="33" lat="39.92016" lon="32.85029"/><node id="34" lat="39.92016" lon="32.85017"/>
<way id="12"><nd ref="31"/><nd ref="32"/><nd ref="33"/><nd ref="34"/><nd ref="31"/></way>
<relation id="500"><member type="way" ref="10" role="outer"/><member type="way" ref="11" role="outer"/><member type="way" ref="12" role="inner"/><tag k="type" v="multipolygon"/><tag k="power" v="substation"/></relation>"#
        ));
        assert_eq!(d.counts.get(FENCED), Some(&1));
        // none in the hole (x 14.6 to 24.8, y 7.8 to 17.8): each 3 m clear of it, so even
        // its plinth (1.6 m out) stays out
        let n = *d.counts.get(TRANSFORMERS).unwrap();
        assert!(n >= 2, "{n}");
        for p in &d.tanks.positions {
            let (x, y) = (p[0] as f64, p[1] as f64);
            assert!(
                !(x > 14.6 && x < 24.8 && y > 7.8 && y < 17.8),
                "in the hole: {x} {y}"
            );
        }
    }

    #[test]
    fn a_kiosk_too_small_for_a_transformer_gets_none() {
        // 2 x 2 m
        let d = run(
            r#"<node id="1" lat="39.92000" lon="32.85000"/><node id="2" lat="39.92000" lon="32.850023"/>
<node id="3" lat="39.920018" lon="32.850023"/><node id="4" lat="39.920018" lon="32.85000"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="power" v="substation"/></way>"#,
        );
        assert!(d.counts.is_empty(), "{:?}", d.counts);
    }

    #[test]
    fn the_switch_leaves_yards_bare() {
        let xml = format!(
            r#"<osm>{YARD}<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="power" v="substation"/></way></osm>"#
        );
        let has = |on: bool| {
            let opts = crate::build::BuildOptions {
                guess_substations: on,
                ..Default::default()
            };
            let (sc, st) = crate::build_from_osm(&xml, &opts).unwrap();
            (
                sc.parts.iter().any(|p| p.name.starts_with("transformers")),
                st.features.contains_key(FENCED),
            )
        };
        assert_eq!(has(true), (true, true));
        assert_eq!(has(false), (false, false));
    }

    #[test]
    fn mapped_fences_buildings_and_transformers_are_kept() {
        // its own barrier tag, a mapped transformer inside: nothing guessed
        let d = run(&format!(
            r#"{YARD}<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="power" v="substation"/><tag k="barrier" v="fence"/></way>
<node id="5" lat="39.92010" lon="32.85020"><tag k="power" v="transformer"/></node>"#
        ));
        assert!(d.counts.is_empty(), "{:?}", d.counts);
        // a building on it: nothing at all
        let d = run(&format!(
            r#"{YARD}<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="power" v="substation"/><tag k="building" v="yes"/></way>"#
        ));
        assert!(d.counts.is_empty());
    }
}
