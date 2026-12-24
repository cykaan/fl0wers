//! Airfields: runways, taxiways, aprons and helipads (`aeroway=*`).
//!
//! The surfaces are drawn as the map gives them: runways and taxiways along their line at
//! `width=*` (else 45 m and 15 m), aprons and helipads over their outline (a helipad mapped
//! as a point: a 20 m disc), concrete unless `surface` says asphalt.
//!
//! On top go the standard painted markings, which the map does not give but every paved
//! runway, taxiway and helipad carries by the rules of aviation: on runways a dashed white
//! centre line, white edge lines and threshold stripes at the runway's ends; on taxiways a
//! yellow centre line; on helipads a white H. These are a guess, counted apart in the
//! summary; `--no-guessed-airfield-markings` leaves them off. Runway ends are the ends of
//! the runway's ways that no other runway way continues from.
//!
//! The PIAP export leaves the paint out, as it does road markings.

use crate::build::Projection;
use crate::features::{cover, offset};
use crate::mesh::{self, Mesh};
use crate::osm::{OsmData, Tags};
use std::collections::{BTreeMap, HashMap};

type P2 = [f64; 2];

#[derive(Default)]
pub struct Drawn {
    pub concrete: Mesh,
    pub asphalt: Mesh,
    pub white: Mesh,
    pub yellow: Mesh,
    pub counts: BTreeMap<&'static str, usize>,
}

pub const MARKINGS: &str =
    "airfield markings, guessed (standard paint; --no-guessed-airfield-markings)";

// heights above the ground, so the layers never fight (a service road lies on the apron, under the rest)
const APRON: f64 = 0.04;
const PAD: f64 = 0.115;
const TAXI: f64 = 0.125;
const RUNWAY: f64 = 0.135;
const PAINT: f64 = 0.03;

fn on(t: &Tags, k: &str, v: &[&str]) -> bool {
    t.get(k).is_some_and(|x| v.contains(&x.as_str()))
}

fn width(t: &Tags, default: f64) -> f64 {
    t.get("width")
        .and_then(|v| v.trim().trim_end_matches('m').trim().parse::<f64>().ok())
        .filter(|w| *w > 1.0 && *w < 150.0)
        .unwrap_or(default)
}

fn asphalt(t: &Tags) -> bool {
    on(t, "surface", &["asphalt"])
}

/// The line with a point at least every `step` metres, so a draped ribbon follows the ground.
fn dense(line: &[P2], step: f64) -> Vec<P2> {
    let mut out = Vec::new();
    for s in line.windows(2) {
        let l = (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1]);
        let n = (l / step).ceil().max(1.0) as usize;
        for k in 0..n {
            let t = k as f64 / n as f64;
            out.push([
                s[0][0] + (s[1][0] - s[0][0]) * t,
                s[0][1] + (s[1][1] - s[0][1]) * t,
            ]);
        }
    }
    if let Some(l) = line.last() {
        out.push(*l);
    }
    out
}

/// A flat band along `line`, `w` wide, `lift` above the ground.
fn band(m: &mut Mesh, line: &[P2], w: f64, lift: f64, gz: &dyn Fn(f64, f64) -> f64) {
    let mut r = mesh::ribbon(&dense(line, 15.0), w, lift);
    r.drape(gz);
    m.append(&r);
}

/// The pieces of `line` between distances `a` and `b` along it.
fn cut(line: &[P2], a: f64, b: f64) -> Vec<P2> {
    let mut out = Vec::new();
    let mut s = 0.0;
    for seg in line.windows(2) {
        let l = (seg[1][0] - seg[0][0]).hypot(seg[1][1] - seg[0][1]);
        if l < 1e-9 {
            continue;
        }
        let at = |d: f64| {
            let t = ((d - s) / l).clamp(0.0, 1.0);
            [
                seg[0][0] + (seg[1][0] - seg[0][0]) * t,
                seg[0][1] + (seg[1][1] - seg[0][1]) * t,
            ]
        };
        if s + l > a && s < b {
            if out.is_empty() {
                out.push(at(a.max(s)));
            }
            out.push(at(b.min(s + l)));
        }
        s += l;
    }
    out
}

fn length(line: &[P2]) -> f64 {
    line.windows(2)
        .map(|s| (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1]))
        .sum()
}

/// Threshold stripes at the end `p` of a runway `w` wide whose line leaves the end along `u`.
fn threshold(m: &mut Mesh, p: P2, u: P2, w: f64, gz: &dyn Fn(f64, f64) -> f64) -> usize {
    let n = ((w / 45.0 * 12.0).round() as usize).clamp(4, 16) & !1;
    let side = [-u[1], u[0]];
    let usable = w - 6.0;
    let pitch = usable / (n as f64 + 1.0);
    for k in 0..n {
        // half on each side of the centre, a wider gap in the middle
        let off = -usable / 2.0 + pitch * (k as f64 + if k >= n / 2 { 1.5 } else { 0.5 });
        let a = [
            p[0] + side[0] * off + u[0] * 6.0,
            p[1] + side[1] * off + u[1] * 6.0,
        ];
        let b = [a[0] + u[0] * 30.0, a[1] + u[1] * 30.0];
        band(m, &[a, b], 1.8_f64.min(pitch * 0.6), RUNWAY + PAINT, gz);
    }
    n
}

/// A white H, `h` metres tall, centred at `c` with its uprights along `u`.
fn letter_h(m: &mut Mesh, c: P2, u: P2, h: f64, gz: &dyn Fn(f64, f64) -> f64) {
    let side = [-u[1], u[0]];
    let (bar, half_w) = (h * 0.15, h * 0.3);
    let at = |s: f64, t: f64| [c[0] + side[0] * s + u[0] * t, c[1] + side[1] * s + u[1] * t];
    for s in [-half_w, half_w] {
        band(m, &[at(s, -h / 2.0), at(s, h / 2.0)], bar, PAD + PAINT, gz);
    }
    band(
        m,
        &[at(-half_w, 0.0), at(half_w, 0.0)],
        bar,
        PAD + PAINT,
        gz,
    );
}

fn unit(a: P2, b: P2) -> Option<P2> {
    let (x, y) = (b[0] - a[0], b[1] - a[1]);
    let l = x.hypot(y);
    (l > 1e-6).then_some([x / l, y / l])
}

/// Draw the airfield. `guess` adds the standard markings.
pub fn build(
    osm: &OsmData,
    proj: &Projection,
    gz: &dyn Fn(f64, f64) -> f64,
    in_clip: &dyn Fn(P2) -> bool,
    guess: bool,
) -> Drawn {
    let mut d = Drawn::default();
    let xy = |id: &i64| osm.nodes.get(id).map(|n| proj.xy(n.lat, n.lon));
    let line_of = |refs: &[i64]| refs.iter().map(xy).collect::<Option<Vec<P2>>>();
    // how many runway ways end at each node (an end shared by two is no runway end)
    let mut ends: HashMap<i64, usize> = HashMap::new();
    for w in &osm.ways {
        if on(&w.tags, "aeroway", &["runway"]) {
            if let (Some(a), Some(b)) = (w.refs.first(), w.refs.last()) {
                *ends.entry(*a).or_default() += 1;
                *ends.entry(*b).or_default() += 1;
            }
        }
    }
    let mut marked = 0;
    for w in &osm.ways {
        let t = &w.tags;
        let Some(kind) = t.get("aeroway").map(String::as_str) else {
            continue;
        };
        if t.get("layer")
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(0)
            != 0
        {
            continue;
        }
        let Some(line) = line_of(&w.refs) else {
            continue;
        };
        // repeated nodes dropped; kept when any stretch of it (every 10 m) is in the area,
        // not only one of its few nodes
        let mut line = line;
        line.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6);
        if line.len() < 2 || !dense(&line, 10.0).iter().any(|p| in_clip(*p)) {
            continue;
        }
        let surf = if asphalt(t) {
            &mut d.asphalt
        } else {
            &mut d.concrete
        };
        let closed = w.refs.len() > 3 && w.refs.first() == w.refs.last();
        // the ring without its closing point
        let ring_of = |l: &[P2]| -> Vec<P2> {
            let mut r = l.to_vec();
            if r.len() > 1 && r.first() == r.last() {
                r.pop();
            }
            r
        };
        match kind {
            "runway" | "taxiway" if !closed || on(t, "area", &["no"]) => {
                let runway = kind == "runway";
                let wd = width(t, if runway { 45.0 } else { 15.0 });
                band(surf, &line, wd, if runway { RUNWAY } else { TAXI }, gz);
                *d.counts
                    .entry(if runway { "runways" } else { "taxiways" })
                    .or_default() += 1;
                if !guess {
                    continue;
                }
                if runway {
                    let len = length(&line);
                    let first = ends.get(&w.refs[0]) == Some(&1);
                    let last = ends.get(w.refs.last().unwrap()) == Some(&1);
                    // keep the centre line off the threshold stripes
                    let from = if first { 60.0 } else { 0.0 };
                    let to = len - if last { 60.0 } else { 0.0 };
                    let mut s = from;
                    while s < to {
                        let dash = cut(&line, s, (s + 30.0).min(to));
                        if dash.len() >= 2 {
                            band(&mut d.white, &dash, 0.9, RUNWAY + PAINT, gz);
                        }
                        s += 50.0;
                    }
                    for side in [1.0, -1.0] {
                        let edge = offset(&line, side * (wd / 2.0 - 1.0));
                        band(&mut d.white, &edge, 0.9, RUNWAY + PAINT, gz);
                    }
                    if first {
                        if let Some(u) = unit(line[0], line[1]) {
                            threshold(&mut d.white, line[0], u, wd, gz);
                        }
                    }
                    if last {
                        let n = line.len();
                        if let Some(u) = unit(line[n - 1], line[n - 2]) {
                            threshold(&mut d.white, line[n - 1], u, wd, gz);
                        }
                    }
                } else {
                    band(&mut d.yellow, &line, 0.3, TAXI + PAINT, gz);
                }
                marked += 1;
            }
            "apron" | "runway" | "taxiway" if closed => {
                surf.append(&cover(&ring_of(&line), APRON, gz));
                *d.counts.entry("aprons").or_default() += 1;
            }
            "helipad" if closed => {
                let ring = &ring_of(&line)[..];
                surf.append(&cover(ring, PAD, gz));
                *d.counts.entry("helipads").or_default() += 1;
                if guess {
                    // the H along the pad's longest side, sized to the pad
                    let c = [
                        ring.iter().map(|p| p[0]).sum::<f64>() / ring.len() as f64,
                        ring.iter().map(|p| p[1]).sum::<f64>() / ring.len() as f64,
                    ];
                    let n = ring.len();
                    let (mut best, mut u) = (0.0, [0.0, 1.0]);
                    for i in 0..n {
                        let (a, b) = (ring[i], ring[(i + 1) % n]);
                        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
                        if l > best {
                            best = l;
                            u = unit(a, b).unwrap_or(u);
                        }
                    }
                    // room: the nearest edge to the centre
                    let room = (0..n)
                        .map(|i| crate::features::seg_d(c, ring[i], ring[(i + 1) % n]))
                        .fold(f64::MAX, f64::min);
                    let h = (room * 0.9).clamp(1.5, 9.0);
                    if crate::features::inside(ring, c) && room > 1.0 {
                        letter_h(&mut d.white, c, u, h, gz);
                        marked += 1;
                    }
                }
            }
            _ => {}
        }
    }
    // helipads mapped as points: a 20 m disc
    let mut pads: Vec<(&i64, P2)> = osm
        .nodes
        .iter()
        .filter(|(_, n)| on(&n.tags, "aeroway", &["helipad"]))
        .filter_map(|(id, n)| Some((id, proj.xy(n.lat, n.lon))).filter(|(_, p)| in_clip(*p)))
        .collect();
    pads.sort_by_key(|(id, _)| **id);
    for (id, p) in pads {
        let t = &osm.nodes[id].tags;
        let mut disc = mesh::disc(p, 10.0, 24, PAD);
        disc.drape(gz);
        if asphalt(t) {
            &mut d.asphalt
        } else {
            &mut d.concrete
        }
        .append(&disc);
        *d.counts.entry("helipads").or_default() += 1;
        if guess {
            letter_h(&mut d.white, p, [0.0, 1.0], 6.0, gz);
            marked += 1;
        }
    }
    if marked > 0 {
        d.counts.insert(MARKINGS, marked);
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(body: &str, guess: bool) -> Drawn {
        let osm = crate::osm::parse(&format!("<osm>{body}</osm>")).unwrap();
        build(
            &osm,
            &Projection::new(39.92, 32.85),
            &|_, _| 0.0,
            &|_| true,
            guess,
        )
    }

    // a 1 km runway east-west in two ways, joined at node 2
    const RUNWAY: &str = r#"<node id="1" lat="39.92" lon="32.844"/><node id="2" lat="39.92" lon="32.85"/><node id="3" lat="39.92" lon="32.8557"/>
<way id="10"><nd ref="1"/><nd ref="2"/><tag k="aeroway" v="runway"/><tag k="width" v="30"/></way>
<way id="11"><nd ref="2"/><nd ref="3"/><tag k="aeroway" v="runway"/><tag k="width" v="30"/></way>"#;

    #[test]
    fn a_runway_is_its_width_with_thresholds_only_at_its_real_ends() {
        let d = run(RUNWAY, true);
        assert_eq!(d.counts.get("runways"), Some(&2));
        let ys = d.concrete.positions.iter().map(|p| p[1]);
        let (lo, hi) = ys.fold((f32::MAX, f32::MIN), |a, y| (a.0.min(y), a.1.max(y)));
        assert!(
            (hi - 15.0).abs() < 0.1 && (lo + 15.0).abs() < 0.1,
            "{lo} {hi}"
        );
        // threshold stripes run along the runway, 30 m long, near the two outer ends only;
        // none at the join (x = 0)
        let stripes_near = |x: f32| {
            d.white
                .positions
                .iter()
                .filter(|p| (p[0] - x).abs() < 40.0 && p[1].abs() > 2.0 && p[1].abs() < 13.0)
                .count()
        };
        let x_end = (32.844 - 32.85) * 111_195.0 * 39.92f64.to_radians().cos();
        assert!(stripes_near(x_end as f32) > 0);
        assert!(stripes_near(-x_end as f32 * 0.97) > 0);
        assert_eq!(stripes_near(0.0), 0);
        // markings sit just above the surface
        let top = |m: &Mesh| m.positions.iter().map(|p| p[2]).fold(f32::MIN, f32::max);
        assert!(top(&d.white) > top(&d.concrete));
        assert!(d.counts.contains_key(MARKINGS));
        // no guess: the surface alone
        let d = run(RUNWAY, false);
        assert!(d.white.positions.is_empty() && !d.counts.contains_key(MARKINGS));
    }

    #[test]
    fn a_runway_through_the_area_with_its_ends_outside_is_kept() {
        let osm = crate::osm::parse(&format!("<osm>{RUNWAY}</osm>")).unwrap();
        // a 100 m box round the join's far side: no node of way 11 inside it
        let clip = |p: P2| p[0] > 150.0 && p[0] < 250.0 && p[1].abs() < 50.0;
        let d = build(
            &osm,
            &Projection::new(39.92, 32.85),
            &|_, _| 0.0,
            &clip,
            true,
        );
        assert_eq!(d.counts.get("runways"), Some(&1));
    }

    #[test]
    fn a_repeated_node_makes_no_broken_paint() {
        let twice = r#"<node id="1" lat="39.92" lon="32.844"/><node id="2" lat="39.92" lon="32.8445"/><node id="3" lat="39.92" lon="32.8445"/><node id="4" lat="39.92" lon="32.8557"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><tag k="aeroway" v="runway"/></way>"#;
        let d = run(twice, true);
        for m in [&d.concrete, &d.white] {
            assert!(m.positions.iter().all(|p| p.iter().all(|v| v.is_finite())));
        }
        assert!(!d.white.positions.is_empty());
    }

    #[test]
    fn a_helipad_gets_its_h_inside_it() {
        let pad = r#"<node id="1" lat="39.91995" lon="32.84994"/><node id="2" lat="39.91995" lon="32.85006"/>
<node id="3" lat="39.92005" lon="32.85006"/><node id="4" lat="39.92005" lon="32.84994"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="aeroway" v="helipad"/></way>
<node id="5" lat="39.921" lon="32.85"><tag k="aeroway" v="helipad"/></node>"#;
        let d = run(pad, true);
        assert_eq!(d.counts.get("helipads"), Some(&2));
        // the H of the outlined pad (about 10 x 11 m) stays inside it
        for p in d.white.positions.iter().filter(|p| p[1] < 50.0) {
            assert!(p[0].abs() < 5.2 && p[1].abs() < 5.6, "{p:?}");
        }
        assert_eq!(d.counts.get(MARKINGS), Some(&2));
    }

    #[test]
    fn a_taxiway_has_a_yellow_centre_line() {
        let taxi = r#"<node id="1" lat="39.92" lon="32.849"/><node id="2" lat="39.92" lon="32.851"/>
<way id="10"><nd ref="1"/><nd ref="2"/><tag k="aeroway" v="taxiway"/><tag k="surface" v="asphalt"/></way>"#;
        let d = run(taxi, true);
        assert_eq!(d.counts.get("taxiways"), Some(&1));
        assert!(d.concrete.positions.is_empty() && !d.asphalt.positions.is_empty());
        let w = d
            .yellow
            .positions
            .iter()
            .map(|p| p[1].abs())
            .fold(0f32, f32::max);
        assert!((w - 0.15).abs() < 0.01, "{w}");
    }
}
