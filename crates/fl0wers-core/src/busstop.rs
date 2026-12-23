// SPDX-License-Identifier: MIT OR Apache-2.0
//! Bus stops as the map describes them: with or without a shelter (`shelter`), a bench
//! (`bench`) and a bin (`bin`), under the stop's name. Which way they face, and the way down
//! of a subway entrance.

use crate::mesh::Mesh;
use crate::osm::Tags;
use crate::roof::face;

type P2 = [f64; 2];

pub fn is_stop(t: &Tags) -> bool {
    let has = |k: &str, v: &str| t.get(k).is_some_and(|x| x == v);
    has("highway", "bus_stop") || has("public_transport", "platform") && t.contains_key("bus")
}

/// A shelter people wait in, mapped by itself.
pub fn is_shelter(t: &Tags) -> bool {
    t.get("amenity").is_some_and(|v| v == "shelter")
}

/// What else of a stop is drawn where the map has it more than once.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Again {
    /// The other one says it all.
    Nothing,
    /// Its shelter stands there already: only the sign.
    Sign,
}

/// Stops the map has twice (as `highway=bus_stop` and as the platform beside it, or beside a
/// shelter of its own), by their place in `all`. `apart`: a street runs between two points.
pub fn doubles(all: &[(P2, &Tags)], apart: &dyn Fn(P2, P2) -> bool) -> Vec<Option<Again>> {
    let roofed = |t: &Tags| is_shelter(t) || t.get("shelter").is_some_and(|v| v == "yes");
    // shelters first, then stops with one, then the rest; in each the order given
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by_key(|&i| (!is_shelter(all[i].1), !roofed(all[i].1)));
    let mut out = vec![None; all.len()];
    let mut kept: Vec<usize> = Vec::new();
    for i in order {
        let (p, t) = all[i];
        let mut again = None;
        for &j in &kept {
            let (q, o) = all[j];
            let d = (p[0] - q[0]).hypot(p[1] - q[1]);
            if d > 12.0 || apart(p, q) {
                continue;
            }
            if !is_shelter(t) && !is_shelter(o) && d < 5.0 {
                again = Some(Again::Nothing);
                break;
            }
            if is_shelter(o) && roofed(t) {
                again = Some(if is_shelter(t) {
                    Again::Nothing
                } else {
                    Again::Sign
                });
            }
        }
        out[i] = again;
        if again != Some(Again::Nothing) {
            kept.push(i);
        }
    }
    out
}

/// The way down from a subway entrance, by the ways that meet there: each with its tags and
/// the direction from the entrance along it.
pub fn way_down(ways: &[(&Tags, P2)]) -> Option<P2> {
    let is = |t: &Tags, k: &str, v: &str| t.get(k).is_some_and(|x| x == v);
    let below = |t: &Tags| {
        ["layer", "level"]
            .iter()
            .any(|k| t.get(*k).is_some_and(|v| v.trim_start().starts_with('-')))
            || t.contains_key("tunnel") && !is(t, "tunnel", "no")
            || is(t, "indoor", "yes")
    };
    // down the stairs or into the tunnel; else on from the path that leads to it
    let first = |f: &dyn Fn(&Tags) -> bool| ways.iter().find(|w| f(w.0)).map(|w| w.1);
    first(&|t| is(t, "highway", "steps") && below(t))
        .or_else(|| first(&|t| is(t, "highway", "steps")))
        .or_else(|| first(&below))
        .or_else(|| match ways {
            [(_, d)] => Some([-d[0], -d[1]]),
            _ => None,
        })
}

#[derive(Default)]
pub struct Stop {
    pub metal: Mesh,
    pub glass: Mesh,
    pub wood: Mesh,
    pub sign: Mesh,
    pub white: Mesh,
    pub poster: Mesh,
}

/// A stop at `p`, its back towards +y turned by `yaw`, on ground at `g`.
pub fn draw(t: &Tags, p: P2, yaw: f64, g: f64, roofed: bool, signed: bool) -> Stop {
    let mut m = Stop::default();
    let (c, s) = (yaw.cos(), yaw.sin());
    let dir = |x: f64, y: f64| [x * c - y * s, x * s + y * c];
    // a box from corner to corner: along the street, back from it, up
    let bx = |m: &mut Mesh, x: [f64; 2], y: [f64; 2], z: [f64; 2]| {
        let at = |i: usize, j: usize, k: usize| {
            let d = dir(x[i], y[j]);
            [p[0] + d[0], p[1] + d[1], g + z[k]]
        };
        let out = |x: f64, y: f64, z: f64| {
            let d = dir(x, y);
            [d[0], d[1], z]
        };
        face(
            m,
            &[at(0, 0, 0), at(1, 0, 0), at(1, 0, 1), at(0, 0, 1)],
            out(0.0, -1.0, 0.0),
        );
        face(
            m,
            &[at(0, 1, 0), at(1, 1, 0), at(1, 1, 1), at(0, 1, 1)],
            out(0.0, 1.0, 0.0),
        );
        face(
            m,
            &[at(0, 0, 0), at(0, 1, 0), at(0, 1, 1), at(0, 0, 1)],
            out(-1.0, 0.0, 0.0),
        );
        face(
            m,
            &[at(1, 0, 0), at(1, 1, 0), at(1, 1, 1), at(1, 0, 1)],
            out(1.0, 0.0, 0.0),
        );
        face(
            m,
            &[at(0, 0, 1), at(1, 0, 1), at(1, 1, 1), at(0, 1, 1)],
            out(0.0, 0.0, 1.0),
        );
        face(
            m,
            &[at(0, 0, 0), at(1, 0, 0), at(1, 1, 0), at(0, 1, 0)],
            out(0.0, 0.0, -1.0),
        );
    };
    let has = |k: &str| t.get(k).is_some_and(|v| v == "yes");
    let no = |k: &str| t.get(k).is_some_and(|v| v == "no");
    let bench = |m: &mut Stop, x: f64, y: f64| {
        bx(
            &mut m.wood,
            [x - 0.9, x + 0.9],
            [y - 0.2, y + 0.2],
            [0.42, 0.48],
        );
        for d in [-0.7, 0.64] {
            bx(
                &mut m.metal,
                [x + d, x + d + 0.06],
                [y - 0.16, y + 0.16],
                [0.0, 0.42],
            );
        }
    };
    if roofed {
        // posts, a roof with a dark edge, glass behind and at one end, a poster at the other
        for x in [-1.75, 1.68] {
            for y in [-0.45, 0.68] {
                bx(&mut m.metal, [x, x + 0.07], [y, y + 0.07], [-0.2, 2.42]);
            }
        }
        bx(&mut m.metal, [-1.95, 1.95], [-0.85, 0.85], [2.42, 2.62]);
        bx(&mut m.glass, [-1.68, 1.68], [0.70, 0.73], [0.18, 2.3]);
        bx(&mut m.glass, [-1.73, -1.70], [-0.38, 0.68], [0.18, 2.3]);
        bx(&mut m.metal, [1.66, 1.80], [-0.42, 0.72], [0.12, 2.3]);
        for x in [1.65, 1.80] {
            bx(&mut m.poster, [x, x + 0.01], [-0.32, 0.62], [0.42, 2.16]);
        }
        if !no("bench") {
            bench(&mut m, -0.3, 0.42);
        }
        // the name along the roof's edge, a stroke for each letter
        let name: Vec<char> = t
            .get("name")
            .map(|n| n.chars().take(24).collect())
            .unwrap_or_default();
        let step = (3.4 / name.len().max(1) as f64).min(0.17);
        for (k, _) in name.iter().enumerate().filter(|(_, c)| c.is_alphanumeric()) {
            let x = (k as f64 + 0.5 - name.len() as f64 / 2.0) * step;
            let (hw, y) = (step * 0.32, -0.86);
            let at = |x: f64, z: f64| {
                let d = dir(x, y);
                [p[0] + d[0], p[1] + d[1], g + z]
            };
            let o = dir(0.0, -1.0);
            face(
                &mut m.white,
                &[
                    at(x - hw, 2.47),
                    at(x + hw, 2.47),
                    at(x + hw, 2.57),
                    at(x - hw, 2.57),
                ],
                [o[0], o[1], 0.0],
            );
        }
    } else if has("bench") {
        bench(&mut m, 1.5, 0.5);
    }
    if has("bin") {
        let x = if roofed { 2.35 } else { -0.9 };
        bx(&mut m.metal, [x - 0.18, x + 0.18], [0.2, 0.52], [0.0, 0.85]);
    }
    if signed {
        // a pole at the kerb end with the stop's sign, seen along the street, and its times
        let x = if roofed { -2.5 } else { 0.0 };
        let y = if roofed { -0.5 } else { 0.0 };
        bx(
            &mut m.metal,
            [x - 0.035, x + 0.035],
            [y - 0.035, y + 0.035],
            [-0.2, 2.95],
        );
        bx(
            &mut m.sign,
            [x - 0.025, x + 0.025],
            [y - 0.55, y - 0.04],
            [2.3, 2.85],
        );
        bx(
            &mut m.white,
            [x - 0.02, x + 0.02],
            [y - 0.55, y - 0.04],
            [2.1, 2.28],
        );
        bx(
            &mut m.white,
            [x - 0.17, x + 0.17],
            [y - 0.06, y - 0.04],
            [1.05, 1.6],
        );
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(v: &[(&str, &str)]) -> Tags {
        v.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn a_stop_mapped_twice_is_drawn_once() {
        let pole = tags(&[("highway", "bus_stop")]);
        let platform = tags(&[
            ("public_transport", "platform"),
            ("bus", "yes"),
            ("shelter", "yes"),
        ]);
        let shelter = tags(&[("amenity", "shelter")]);
        let none = |_: P2, _: P2| false;
        let run = |v: &[(P2, &Tags)]| doubles(v, &none);
        let nothing = Some(Again::Nothing);
        // the one with the shelter stays
        assert_eq!(
            run(&[([0.0, 0.0], &pole), ([3.0, 0.0], &platform)]),
            [nothing, None]
        );
        // a shelter of its own beside a stop that says it has one
        assert_eq!(
            run(&[([0.0, 0.0], &platform), ([6.0, 0.0], &shelter)]),
            [Some(Again::Sign), None]
        );
        assert_eq!(
            run(&[([0.0, 0.0], &pole), ([6.0, 0.0], &shelter)]),
            [None, None]
        );
        // two stops one after the other, each with its shelter
        let two = [([0.0, 0.0], &platform), ([8.0, 0.0], &platform)];
        assert_eq!(run(&two), [None, None]);
        // across the street, or further on, is another stop
        assert_eq!(
            run(&[([0.0, 0.0], &pole), ([30.0, 0.0], &platform)]),
            [None, None]
        );
        let street = |_: P2, _: P2| true;
        let both = [([0.0, 0.0], &pole), ([4.0, 0.0], &platform)];
        assert_eq!(doubles(&both, &street), [None, None]);
    }

    #[test]
    fn a_subway_entrance_leads_down_its_stairs() {
        let steps = tags(&[("highway", "steps"), ("layer", "-1")]);
        let path = tags(&[("highway", "footway")]);
        let (n, e) = ([0.0, 1.0], [1.0, 0.0]);
        assert_eq!(way_down(&[(&path, n), (&steps, e)]), Some(e));
        // only the path that leads to it: straight on
        assert_eq!(way_down(&[(&path, n)]), Some([0.0, -1.0]));
        assert_eq!(way_down(&[(&path, n), (&path, e)]), None);
        assert_eq!(way_down(&[]), None);
    }

    #[test]
    fn a_stop_has_what_the_map_gives_it() {
        let t = tags(&[("name", "Çarşı"), ("bench", "yes"), ("bin", "yes")]);
        let full = draw(&t, [10.0, 20.0], 0.0, 1.0, true, true);
        assert_eq!(full.white.positions.len(), 5 * 4 + 2 * 24);
        // the glass is at the back
        let (lo, hi) = full.glass.bounds().unwrap();
        assert!(hi[1] > 20.7 && lo[2] > 1.1);
        let pole = draw(&tags(&[]), [10.0, 20.0], 0.0, 1.0, false, true);
        assert!(pole.glass.positions.is_empty() && pole.wood.positions.is_empty());
        let none = draw(&tags(&[("bench", "no")]), [0.0, 0.0], 0.0, 0.0, true, false);
        assert!(none.wood.positions.is_empty() && none.sign.positions.is_empty());
    }
}
