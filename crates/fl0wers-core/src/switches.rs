//! Railway switches (`railway=switch` on a track where it splits in two).
//!
//! From the map: at a plain turnout (three legs at the switch node: the stem, and two
//! branches leaving it within 35° of each other), the switch blades: on each branch, a
//! tapered rail 6 m long lying against the inside of each running rail from the switch on,
//! sharp at the switch; and the frog, where the two branches' inner rails cross (the
//! branches' centre lines a gauge apart).
//!
//! Guessed (counted apart; `--no-guessed-switch-machines` leaves them off): what works the
//! switch, beside the track at it, on the side away from the branch that turns off:
//! a point machine box, or, where the map says the switch is worked by hand on the spot
//! (`railway:local_operated=yes`, `railway:switch:electric=no`), a ground lever. Tram
//! switches (in the street) get no machine.
//!
//! Nothing for switches on bridges, in tunnels or on another layer; a switch that is not a
//! plain turnout (a slip, a three-way) is counted and left as the tracks draw it.

use crate::build::Projection;
use crate::crossings::block;
use crate::mesh::Mesh;
use crate::osm::{OsmData, Tags};
use crate::power::beam;
use std::collections::{BTreeMap, HashMap};

type P2 = [f64; 2];
type P3 = [f64; 3];

const UP: P3 = [0.0, 0.0, 1.0];
/// Rails as features.rs draws them: half the gauge, width, top above the ground.
const HALF: f64 = 0.72;
const RAIL_W: f64 = 0.08;
const BLADE_LEN: f64 = 6.0;

pub const POINTS: &str = "switch points (blades and frog, from the map)";
pub const MACHINES: &str = "switch machines, guessed (--no-guessed-switch-machines)";
pub const LEVERS: &str = "switch levers, guessed (--no-guessed-switch-machines)";
pub const NOT_PLAIN: &str = "switches left as the tracks draw them (not a plain turnout)";

#[derive(Default)]
pub struct Drawn {
    pub blades: Mesh,
    pub frogs: Mesh,
    pub machines: Mesh,
    pub levers: Mesh,
    pub counts: BTreeMap<&'static str, usize>,
}

fn on(t: &Tags, k: &str, v: &[&str]) -> bool {
    t.get(k).is_some_and(|x| v.contains(&x.as_str()))
}

fn track(t: &Tags) -> bool {
    on(
        t,
        "railway",
        &["rail", "tram", "light_rail", "narrow_gauge", "subway"],
    ) && !crate::catenary::off_ground(t)
}

/// The point `s` m along a polyline (its end, past it).
fn along(l: &[P2], s: f64) -> (P2, P2) {
    let mut left = s;
    for w in l.windows(2) {
        let (a, b) = (w[0], w[1]);
        let d = (b[0] - a[0]).hypot(b[1] - a[1]);
        if d < 1e-9 {
            continue;
        }
        let u = [(b[0] - a[0]) / d, (b[1] - a[1]) / d];
        if left <= d {
            return ([a[0] + u[0] * left, a[1] + u[1] * left], u);
        }
        left -= d;
    }
    let n = l.len();
    let (a, b) = (l[n - 2], l[n - 1]);
    let d = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
    (b, [(b[0] - a[0]) / d, (b[1] - a[1]) / d])
}

fn length(l: &[P2]) -> f64 {
    l.windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .sum()
}

/// A tapered blade along `l` from its start, `side` m off its centre line: nothing wide at
/// the start, a rail's width at `BLADE_LEN`, its top `top` above the ground.
fn blade(m: &mut Mesh, l: &[P2], side: f64, gz: &dyn Fn(f64, f64) -> f64, top: f64) {
    let steps = 6;
    let mut prev: Option<(P3, P3)> = None;
    for i in 0..=steps {
        let s = BLADE_LEN * i as f64 / steps as f64;
        let (p, u) = along(l, s);
        let n = [-u[1], u[0]];
        let w = RAIL_W * (i as f64 / steps as f64).max(0.12);
        // against the inside of the running rail
        let o = side - side.signum() * (RAIL_W / 2.0 + w / 2.0);
        let c = [p[0] + n[0] * o, p[1] + n[1] * o];
        let z = gz(c[0], c[1]) + top;
        let a = [c[0] - n[0] * w / 2.0, c[1] - n[1] * w / 2.0, z];
        let b = [c[0] + n[0] * w / 2.0, c[1] + n[1] * w / 2.0, z];
        if let Some((pa, pb)) = prev {
            let f = |q: P3| [q[0] as f32, q[1] as f32, q[2] as f32];
            m.quad(f(pa), f(pb), f(b), f(a));
            // its sides down to the rail foot
            let lo = |q: P3| [q[0] as f32, q[1] as f32, (q[2] - 0.12) as f32];
            m.quad(f(pa), f(a), lo(a), lo(pa));
            m.quad(f(b), f(pb), lo(pb), lo(b));
        }
        prev = Some((a, b));
    }
}

/// Draw them. `machines` puts up the guessed machines and levers.
pub fn build(
    osm: &OsmData,
    proj: &Projection,
    gz: &dyn Fn(f64, f64) -> f64,
    in_clip: &dyn Fn(P2) -> bool,
    machines: bool,
) -> Drawn {
    let mut d = Drawn::default();
    let switches: Vec<(i64, &Tags)> = osm
        .nodes
        .iter()
        .filter(|(_, n)| on(&n.tags, "railway", &["switch"]))
        .map(|(id, n)| (*id, &n.tags))
        .collect();
    if switches.is_empty() {
        return d;
    }
    let xy = |id: &i64| osm.nodes.get(id).map(|n| proj.xy(n.lat, n.lon));
    // where each switch node sits on a track: (way, index)
    let mut at: HashMap<i64, Vec<(usize, usize)>> = HashMap::new();
    let wanted: std::collections::HashSet<i64> = switches.iter().map(|s| s.0).collect();
    for (wi, w) in osm.ways.iter().enumerate() {
        if !track(&w.tags) {
            continue;
        }
        for (i, r) in w.refs.iter().enumerate() {
            if wanted.contains(r) {
                at.entry(*r).or_default().push((wi, i));
            }
        }
    }
    for (id, tags) in switches {
        let Some(p) = xy(&id) else { continue };
        let Some(seats) = at.get(&id) else { continue };
        if !in_clip(p) {
            continue;
        }
        if tags
            .get("layer")
            .and_then(|v| v.parse::<i32>().ok())
            .is_some_and(|l| l != 0)
        {
            continue;
        }
        // the legs out of the switch, each as a line from it (up to 40 m), and whether a
        // tram's
        let mut legs: Vec<(Vec<P2>, bool)> = Vec::new();
        for &(wi, i) in seats {
            let w = &osm.ways[wi];
            let tram = on(&w.tags, "railway", &["tram"]);
            for dir in [-1i64, 1] {
                let mut line = vec![p];
                let mut k = i as i64 + dir;
                while k >= 0 && (k as usize) < w.refs.len() {
                    let Some(q) = xy(&w.refs[k as usize]) else {
                        break;
                    };
                    line.push(q);
                    if length(&line) > 40.0 {
                        break;
                    }
                    k += dir;
                }
                if line.len() >= 2 && length(&line) > 0.5 {
                    legs.push((line, tram));
                }
            }
        }
        let dir = |l: &[P2]| along(l, 0.5f64.min(length(l))).1;
        // two legs leaving within 35° of each other: the branches; the third the stem
        let plain = legs.len() == 3 && {
            let mut found = None;
            for (a, b, c) in [(0, 1, 2), (0, 2, 1), (1, 2, 0)] {
                let (ua, ub, uc) = (dir(&legs[a].0), dir(&legs[b].0), dir(&legs[c].0));
                let cos = ua[0] * ub[0] + ua[1] * ub[1];
                let back = -(uc[0] * (ua[0] + ub[0]) + uc[1] * (ua[1] + ub[1])) / 2.0;
                if cos > 35f64.to_radians().cos() && back > 0.5 {
                    found = Some((a, b, c));
                }
            }
            if let Some((a, b, c)) = found {
                legs = vec![legs[a].clone(), legs[b].clone(), legs[c].clone()];
            }
            found.is_some()
        };
        if !plain {
            *d.counts.entry(NOT_PLAIN).or_default() += 1;
            continue;
        }
        let (b1, b2, stem) = (&legs[0].0, &legs[1].0, &legs[2].0);
        let tram = legs.iter().any(|l| l.1);
        let top = if tram { 0.04 + 0.15 } else { 0.12 + 0.15 };
        // the blades: both rails of both branches
        for b in [b1, b2] {
            if length(b) < BLADE_LEN {
                continue;
            }
            for side in [-HALF, HALF] {
                blade(&mut d.blades, b, side, gz, top);
            }
        }
        // the frog: the first point the branches' centre lines are a gauge apart
        let reach = length(b1).min(length(b2));
        if let Some(s) = (1..)
            .map(|i| i as f64 * 0.5)
            .take_while(|&s| s <= reach)
            .find(|&s| {
                let (q1, q2) = (along(b1, s).0, along(b2, s).0);
                (q1[0] - q2[0]).hypot(q1[1] - q2[1]) >= 2.0 * HALF
            })
        {
            let (q1, u1) = along(b1, s);
            let (q2, u2) = along(b2, s);
            let c = [(q1[0] + q2[0]) / 2.0, (q1[1] + q2[1]) / 2.0];
            let u = {
                let v = [u1[0] + u2[0], u1[1] + u2[1]];
                let l = v[0].hypot(v[1]).max(1e-9);
                [v[0] / l, v[1] / l]
            };
            let n = [-u[1], u[0]];
            block(
                &mut d.frogs,
                [c[0], c[1], gz(c[0], c[1]) + top - 0.075],
                [[u[0], u[1], 0.0], [n[0], n[1], 0.0], UP],
                [1.2, 0.15, 0.075],
            );
        }
        *d.counts.entry(POINTS).or_default() += 1;
        if !machines || tram {
            continue;
        }
        // which branch turns off: the one further from straight on out of the stem
        let ahead = {
            let s = dir(stem);
            [-s[0], -s[1]]
        };
        let off = |b: &[P2]| {
            let u = dir(b);
            u[0] * ahead[0] + u[1] * ahead[1]
        };
        let turning = if off(b1) < off(b2) { b1 } else { b2 };
        let tu = dir(turning);
        // left of `ahead` positive: the machine goes to the other side from the turn
        let turn_left = ahead[0] * tu[1] - ahead[1] * tu[0] > 0.0;
        let n = [-ahead[1], ahead[0]];
        let side = if turn_left { -1.0 } else { 1.0 };
        // beside the blades' tips, 1 m on into the switch
        let c = [
            p[0] + ahead[0] * 1.0 + n[0] * side * 2.1,
            p[1] + ahead[1] * 1.0 + n[1] * side * 2.1,
        ];
        let g = gz(c[0], c[1]);
        let axes = [[ahead[0], ahead[1], 0.0], [n[0], n[1], 0.0], UP];
        let by_hand = on(tags, "railway:local_operated", &["yes"])
            || on(tags, "railway:switch:electric", &["no"]);
        if by_hand {
            block(
                &mut d.levers,
                [c[0], c[1], g + 0.15],
                axes,
                [0.3, 0.25, 0.15],
            );
            beam(
                &mut d.levers,
                [c[0], c[1], g + 0.3],
                [c[0] + ahead[0] * 0.4, c[1] + ahead[1] * 0.4, g + 1.0],
                0.05,
            );
            *d.counts.entry(LEVERS).or_default() += 1;
        } else {
            block(
                &mut d.machines,
                [c[0], c[1], g + 0.25],
                axes,
                [0.6, 0.3, 0.25],
            );
            // its rod in to the blades
            beam(
                &mut d.machines,
                [c[0] - n[0] * side * 0.3, c[1] - n[1] * side * 0.3, g + 0.12],
                [c[0] - n[0] * side * 1.4, c[1] - n[1] * side * 1.4, g + 0.12],
                0.04,
            );
            *d.counts.entry(MACHINES).or_default() += 1;
        }
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(body: &str, machines: bool) -> Drawn {
        let osm = crate::osm::parse(&format!("<osm>{body}</osm>")).unwrap();
        build(
            &osm,
            &Projection::new(39.92, 32.85),
            &|_, _| 0.0,
            &|_| true,
            machines,
        )
    }

    // a track east through a switch at the origin, a branch turning off north-east (left)
    const TURNOUT: &str = r#"<node id="1" lat="39.92000" lon="32.84960"/>
<node id="2" lat="39.92000" lon="32.85000"/><node id="3" lat="39.92000" lon="32.85040"/>
<node id="4" lat="39.92010" lon="32.85035"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><tag k="railway" v="rail"/></way>
<way id="11"><nd ref="2"/><nd ref="4"/><tag k="railway" v="rail"/></way>"#;

    #[test]
    fn a_turnout_gets_blades_a_frog_and_a_machine_away_from_the_turn() {
        let d = run(
            &format!(r#"{TURNOUT}<node id="2" lat="39.92000" lon="32.85000"><tag k="railway" v="switch"/></node>"#)
                .replace(r#"<node id="2" lat="39.92000" lon="32.85000"/>"#, ""),
            true,
        );
        assert_eq!(d.counts.get(POINTS), Some(&1));
        assert_eq!(d.counts.get(MACHINES), Some(&1));
        assert!(!d.blades.indices.is_empty() && !d.frogs.indices.is_empty());
        // the branch turns left (north): the machine stands south of the track
        let (lo, hi) = d.machines.bounds().unwrap();
        assert!(hi[1] < -0.5, "{lo:?} {hi:?}");
        // the frog is ahead of the switch, between the branches
        // (a 20° branch: the centre lines a gauge apart about 4 m on)
        let (flo, fhi) = d.frogs.bounds().unwrap();
        assert!(
            flo[0] > 1.5 && fhi[0] < 7.0 && flo[1] > 0.0,
            "{flo:?} {fhi:?}"
        );
    }

    #[test]
    fn by_hand_gets_a_lever_and_the_switch_leaves_it_off() {
        let sw = format!(
            r#"{TURNOUT}<node id="2" lat="39.92000" lon="32.85000"><tag k="railway" v="switch"/><tag k="railway:local_operated" v="yes"/></node>"#
        )
        .replace(r#"<node id="2" lat="39.92000" lon="32.85000"/>"#, "");
        let d = run(&sw, true);
        assert_eq!(d.counts.get(LEVERS), Some(&1));
        assert_eq!(d.counts.get(MACHINES), None);
        let d = run(&sw, false);
        assert_eq!(d.counts.get(LEVERS), None);
        assert_eq!(d.counts.get(POINTS), Some(&1));
    }

    #[test]
    fn a_four_legged_switch_is_left_alone() {
        let body = format!(
            r#"{TURNOUT}<node id="5" lat="39.91990" lon="32.85035"/>
<way id="12"><nd ref="2"/><nd ref="5"/><tag k="railway" v="rail"/></way>
<node id="2" lat="39.92000" lon="32.85000"><tag k="railway" v="switch"/></node>"#
        )
        .replace(r#"<node id="2" lat="39.92000" lon="32.85000"/>"#, "");
        let d = run(&body, true);
        assert_eq!(d.counts.get(NOT_PLAIN), Some(&1));
        assert!(d.blades.indices.is_empty());
    }
}
