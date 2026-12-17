//! Lane markings: the white lines painted on roads, from what the map says about the road.
//!
//! Drawn where there is reason to think the road is marked:
//! - main roads (motorway, trunk, primary, secondary, tertiary) get lines by default, even with
//!   no `lanes` tag: most maps leave lanes out (Malatya: four main roads in five), yet such
//!   roads are painted in nearly every country. This is a deliberate exception to CONTRIBUTING
//!   rule 2, chosen by the project owner; the build summary says how much paint came from the
//!   map and how much from road class alone, and `--no-lane-markings` turns all of it off;
//! - any other road gets them only when the map gives `lanes` (2 or more) or
//!   `lane_markings=yes`;
//! - `lane_markings=no` always wins.
//!
//! What is painted:
//! - two-way roads: a centre line (dashed; a double solid line on roads of four lanes or more),
//!   and dashed lines between lanes running the same way (`lanes:forward` / `lanes:backward`
//!   when given, else half each way; traffic keeps right);
//! - one-way roads: dashed lines between the lanes;
//! - motorways, trunk and primary roads: a solid edge line on each side.
//!
//! Lines stop short of junctions (where three or more road arms meet) and of zebra
//! crossings, so they never cross another road's carriageway.

use crate::mesh::Mesh;
use std::collections::HashMap;

type P2 = [f64; 2];
type Tags = HashMap<String, String>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Style {
    /// Dashes `on` metres long with `off` metres between.
    Dashed {
        on: f64,
        off: f64,
    },
    Solid,
    /// Two solid lines 0.15 m apart.
    Double,
}

/// One line along the road: its offset from the centre line (metres, positive to the left
/// of the way's direction), its style and its width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub offset: f64,
    pub style: Style,
    pub width: f64,
}

fn num(t: &Tags, k: &str) -> Option<usize> {
    t.get(k)?.trim().parse::<usize>().ok().filter(|n| *n > 0)
}

fn oneway(t: &Tags) -> bool {
    matches!(
        t.get("oneway").map(String::as_str),
        Some("yes" | "1" | "true" | "-1")
    ) || t.get("junction").map(String::as_str) == Some("roundabout")
        || (t.get("highway").map(String::as_str) == Some("motorway")
            && t.get("oneway").map(String::as_str) != Some("no"))
}

/// Whether the map itself says how the road is laned or marked (`lanes` or `lane_markings`),
/// rather than its class alone.
pub fn from_map(t: &Tags) -> bool {
    t.contains_key("lanes") || t.get("lane_markings").map(String::as_str) == Some("yes")
}

/// The lines to paint on a road `width` metres wide with tags `t`, or None when there is no
/// reason to think it is marked.
pub fn plan(t: &Tags, width: f64) -> Option<Vec<Line>> {
    let hw = t.get("highway")?.as_str();
    let g = |k: &str| t.get(k).map(String::as_str);
    if g("lane_markings") == Some("no") || g("tunnel").is_some_and(|v| v != "no") {
        return None;
    }
    let main = matches!(
        hw,
        "motorway" | "trunk" | "primary" | "secondary" | "tertiary"
    );
    let link = hw.ends_with("_link");
    let tagged = num(t, "lanes");
    let marked = main
        || g("lane_markings") == Some("yes")
        || (tagged.is_some_and(|n| n >= 2)
            && !matches!(
                hw,
                "footway" | "path" | "cycleway" | "steps" | "pedestrian" | "track" | "bridleway"
            ));
    if !marked || width < 5.5 {
        return None;
    }
    let one = oneway(t);
    // lanes at least 2.5 m wide
    let max_n = ((width / 2.5).floor() as usize).max(1);
    let n = tagged
        .unwrap_or(if one {
            ((width / 3.25).floor() as usize).max(1)
        } else {
            (2 * (width / 6.5).floor() as usize).max(2)
        })
        .clamp(1, max_n);
    let fast = matches!(hw, "motorway" | "trunk" | "motorway_link" | "trunk_link");
    let dash = if fast {
        Style::Dashed { on: 6.0, off: 9.0 }
    } else {
        Style::Dashed { on: 3.0, off: 5.0 }
    };
    let lw = if fast { 0.2 } else { 0.15 };
    let lane = width / n as f64;
    let at = |k: usize| -width / 2.0 + k as f64 * lane; // k lanes in from the right edge
    let mut out = Vec::new();
    if one {
        for k in 1..n {
            out.push(Line {
                offset: at(k),
                style: dash,
                width: lw,
            });
        }
    } else if n >= 2 {
        let fwd = num(t, "lanes:forward")
            .or_else(|| num(t, "lanes:backward").map(|b| n.saturating_sub(b)))
            .unwrap_or(n - n / 2)
            .clamp(1, n - 1);
        for k in 1..n {
            let style = if k == fwd {
                if n >= 4 {
                    Style::Double
                } else {
                    dash
                }
            } else {
                dash
            };
            out.push(Line {
                offset: at(k),
                style,
                width: lw,
            });
        }
    }
    if matches!(hw, "motorway" | "trunk" | "primary") || (fast && link) {
        for s in [-1.0, 1.0] {
            out.push(Line {
                offset: s * (width / 2.0 - 0.35),
                style: Style::Solid,
                width: lw,
            });
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Paint `lines` along the road's centre line `line`, leaving out the stretches in `cuts`
/// (distance from the line's start, from-to). `z` gives the paint height. Returns metres of
/// line painted (a double line counts twice).
pub fn paint(
    line: &[P2],
    lines: &[Line],
    cuts: &[(f64, f64)],
    z: &dyn Fn(f64, f64) -> f32,
    m: &mut Mesh,
) -> f64 {
    let mut painted = 0.0;
    let mut s0 = 0.0;
    for seg in line.windows(2) {
        let (a, b) = (seg[0], seg[1]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = (dx * dx + dy * dy).sqrt();
        if l < 1e-6 {
            continue;
        }
        let (ux, uy) = (dx / l, dy / l);
        let (nx, ny) = (-uy, ux); // left
        for ln in lines {
            // stretches of this segment that are painted, in distance along the whole line
            let mut on: Vec<(f64, f64)> = match ln.style {
                Style::Dashed { on, off } => {
                    let period = on + off;
                    let mut v = Vec::new();
                    let mut k = (s0 / period).floor();
                    loop {
                        let (d0, d1) = (k * period, k * period + on);
                        if d0 >= s0 + l {
                            break;
                        }
                        let (c0, c1) = (d0.max(s0), d1.min(s0 + l));
                        if c1 > c0 {
                            v.push((c0, c1));
                        }
                        k += 1.0;
                    }
                    v
                }
                _ => vec![(s0, s0 + l)],
            };
            for &(c0, c1) in cuts {
                on = on
                    .into_iter()
                    .flat_map(|(p0, p1)| {
                        let mut r = Vec::new();
                        if c0 > p0 {
                            r.push((p0, p1.min(c0)));
                        }
                        if c1 < p1 {
                            r.push((p0.max(c1), p1));
                        }
                        r.into_iter().filter(|(x, y)| y - x > 0.05)
                    })
                    .collect();
            }
            let strips: &[f64] = match ln.style {
                Style::Double => &[-0.135, 0.135],
                _ => &[0.0],
            };
            for &(p0, p1) in &on {
                painted += (p1 - p0) * strips.len() as f64;
                // pieces of at most 5 m, so the paint follows the ground
                let steps = ((p1 - p0) / 5.0).ceil().max(1.0) as usize;
                for i in 0..steps {
                    let t0 = p0 + (p1 - p0) * i as f64 / steps as f64 - s0;
                    let t1 = p0 + (p1 - p0) * (i + 1) as f64 / steps as f64 - s0;
                    for &extra in strips {
                        let o = ln.offset + extra;
                        let h = ln.width / 2.0;
                        let pt = |t: f64, side: f64| {
                            let x = a[0] + ux * t + nx * (o + side * h);
                            let y = a[1] + uy * t + ny * (o + side * h);
                            [x as f32, y as f32, z(x, y)]
                        };
                        m.quad(pt(t0, -1.0), pt(t1, -1.0), pt(t1, 1.0), pt(t0, 1.0));
                    }
                }
            }
        }
        s0 += l;
    }
    painted
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(kv: &[(&str, &str)]) -> Tags {
        kv.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn main_roads_are_marked_side_streets_only_when_the_map_says() {
        // a two-lane secondary: one dashed centre line
        let p = plan(&tags(&[("highway", "secondary")]), 9.0).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].offset, 0.0);
        assert!(matches!(p[0].style, Style::Dashed { .. }));
        // a residential street: nothing, unless the map gives lanes
        assert!(plan(&tags(&[("highway", "residential")]), 6.0).is_none());
        assert!(plan(&tags(&[("highway", "residential"), ("lanes", "2")]), 6.0).is_some());
        // lane_markings=no wins
        assert!(plan(
            &tags(&[("highway", "primary"), ("lane_markings", "no")]),
            11.0
        )
        .is_none());
        // too narrow to paint
        assert!(plan(&tags(&[("highway", "tertiary")]), 4.0).is_none());
    }

    #[test]
    fn a_four_lane_primary_has_a_double_centre_and_edges() {
        let p = plan(&tags(&[("highway", "primary"), ("lanes", "4")]), 14.0).unwrap();
        let doubles: Vec<_> = p.iter().filter(|l| l.style == Style::Double).collect();
        assert_eq!(doubles.len(), 1);
        assert!(doubles[0].offset.abs() < 1e-9);
        assert_eq!(p.iter().filter(|l| l.style == Style::Solid).count(), 2);
        // two dashed lane dividers, one each side
        let dashed: Vec<f64> = p
            .iter()
            .filter(|l| matches!(l.style, Style::Dashed { .. }))
            .map(|l| l.offset)
            .collect();
        assert_eq!(dashed, vec![-3.5, 3.5]);
    }

    #[test]
    fn one_way_roads_have_only_dividers() {
        let p = plan(
            &tags(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "3")]),
            10.5,
        )
        .unwrap();
        let dashed = p
            .iter()
            .filter(|l| matches!(l.style, Style::Dashed { .. }))
            .count();
        assert_eq!(dashed, 2);
        assert!(p.iter().all(|l| l.style != Style::Double));
    }

    #[test]
    fn dashes_follow_the_pattern_and_skip_the_cuts() {
        let line = [[0.0, 0.0], [40.0, 0.0]];
        let l = [Line {
            offset: 0.0,
            style: Style::Dashed { on: 3.0, off: 5.0 },
            width: 0.15,
        }];
        let mut m = Mesh::default();
        // 0-3, 8-11, 16-19, 24-27, 32-35: 15 m; cutting 7-20 drops two dashes
        let done = paint(&line, &l, &[(7.0, 20.0)], &|_, _| 0.0, &mut m);
        assert!((done - 9.0).abs() < 1e-9, "{done}");
        assert_eq!(m.indices.len() / 6, 3);
        // nothing inside the cut
        for p in &m.positions {
            assert!(
                !(7.0..20.0).contains(&(p[0] as f64)) || p[0] == 7.0,
                "{p:?}"
            );
        }
    }
}
