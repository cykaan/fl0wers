// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tables outside: where the map says a cafe or restaurant has seating outdoors
//! (`outdoor_seating=*`), and on the areas it draws for it (`leisure=outdoor_seating`).
//!
//! That there are tables is in the map; how many and just where is not. They stand in rows
//! before the front of the place, off the carriageway and clear of what the map has there.
//! `--no-guessed-tables` leaves one set for each place and the areas empty.

use crate::osm::Tags;

type P2 = [f64; 2];

pub const COUNT: &str =
    "sets of tables outside cafes, their number and places guessed (--no-guessed-tables)";

pub const NONE: &str = "cafes with seating outside and no room for it in the street";

/// From one set to the next, metres, and the room one needs around its middle.
pub const APART: f64 = 2.45;
pub const ROOM: f64 = 1.1;
/// Most sets on one drawn area.
const MOST: usize = 60;

/// Seating on the ground outside a place to eat or drink that is at street level.
pub fn seated(t: &Tags) -> bool {
    let get = |k: &str| t.get(k).map(String::as_str);
    matches!(
        get("amenity"),
        Some("cafe" | "restaurant" | "bar" | "pub" | "fast_food" | "ice_cream" | "biergarten")
    ) && matches!(
        get("outdoor_seating"),
        Some("yes" | "sidewalk" | "pedestrian_zone" | "terrace" | "street" | "parklet" | "patio")
    ) && get("level").is_none_or(|l| l.split([';', ',']).any(|v| v.trim() == "0"))
        && !matches!(get("indoor"), Some("yes" | "room" | "area"))
        && !matches!(get("location"), Some("underground" | "roof" | "rooftop"))
}

/// How many sets a place has: a quarter of its seats where the map counts them, else two to six.
pub fn sets(t: &Tags, seed: u64) -> usize {
    ["outdoor_seating:capacity", "capacity:outdoor_seating"]
        .iter()
        .find_map(|k| t.get(*k)?.trim().parse::<usize>().ok())
        .map_or(2 + (seed >> 17) as usize % 5, |n| {
            n.div_ceil(4).clamp(1, 20)
        })
}

/// Places before a wall, the best first: from `foot` on the wall, `out` from it; near the wall
/// and near the middle, up to three either way, a second row behind the first.
pub fn before(foot: P2, out: P2) -> Vec<P2> {
    let u = [-out[1], out[0]];
    let mut all = Vec::new();
    for row in 0..2 {
        for k in [0, 1, -1, 2, -2, 3, -3] {
            let (s, d) = (k as f64 * APART, 1.9 + row as f64 * APART);
            all.push([
                foot[0] + u[0] * s + out[0] * d,
                foot[1] + u[1] * s + out[1] * d,
            ]);
        }
    }
    all
}

/// Where the street is too narrow for that: close against the wall, the middle and either side.
pub fn close(foot: P2, out: P2) -> Vec<P2> {
    let u = [-out[1], out[0]];
    [0.0, APART, -APART, 2.0 * APART, -2.0 * APART]
        .map(|s| [0, 1].map(|k| foot[k] + u[k] * s + out[k] * 1.25))
        .to_vec()
}

/// Places over a drawn area, in rows along its long side.
pub fn over(ring: &[P2]) -> Vec<P2> {
    let Some((c, u, len, wid)) = crate::features::min_rect(ring) else {
        return Vec::new();
    };
    let v = [-u[1], u[0]];
    // (a strip along a wall narrower than a set with its chairs still has a row)
    let n = |l: f64| ((l - 0.3) / APART).floor().max(1.0) as i64;
    let (cols, rows) = (n(len), n(wid));
    let mut out = Vec::new();
    for j in 0..rows {
        for i in 0..cols {
            let s = (i as f64 - (cols - 1) as f64 / 2.0) * APART;
            let t = (j as f64 - (rows - 1) as f64 / 2.0) * APART;
            let p = [c[0] + u[0] * s + v[0] * t, c[1] + u[1] * s + v[1] * t];
            if crate::roof::contains(ring, p) {
                out.push(p);
            }
        }
    }
    // a great square keeps its middle for walking: every so many
    let step = out.len().div_ceil(MOST).max(1);
    out.into_iter().step_by(step).collect()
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
    fn only_where_the_map_says_so() {
        let cafe = |v: &str| seated(&tags(&[("amenity", "cafe"), ("outdoor_seating", v)]));
        assert!(cafe("yes") && cafe("sidewalk") && !cafe("no") && !cafe("roof"));
        assert!(!seated(&tags(&[("amenity", "cafe")])));
        assert!(!seated(&tags(&[
            ("amenity", "bar"),
            ("outdoor_seating", "yes"),
            ("level", "5")
        ])));
        let n = tags(&[("outdoor_seating:capacity", "30")]);
        assert_eq!(sets(&n, 0), 8);
        assert!((0..99u64).all(|k| (2..=6).contains(&sets(&tags(&[]), k << 17))));
    }

    #[test]
    fn rows_before_a_wall_and_over_an_area() {
        let p = before([5.0, 0.0], [0.0, -1.0]);
        assert_eq!(p[0], [5.0, -1.9]);
        assert!(p.iter().all(|q| q[1] < -1.8));
        let apart = |p: &[P2]| {
            (0..p.len()).all(|i| {
                (0..i).all(|j| (p[i][0] - p[j][0]).hypot(p[i][1] - p[j][1]) > APART - 1e-6)
            })
        };
        assert!(apart(&p));
        let a = over(&[[0.0, 0.0], [10.2, 0.0], [10.2, 5.4], [0.0, 5.4]]);
        assert!(a.len() == 8 && apart(&a), "{a:?}");
        assert_eq!(
            over(&[[0.0, 0.0], [8.0, 0.0], [8.0, 1.6], [0.0, 1.6]]).len(),
            3
        );
        let big = over(&[[0.0, 0.0], [90.0, 0.0], [90.0, 60.0], [0.0, 60.0]]);
        assert!(big.len() <= MOST && big.len() > MOST / 2);
    }

    #[test]
    fn tables_stand_before_the_cafe_off_the_road() {
        // a cafe in a house 60 m long, the street 9 m or 4 m before it
        let run_at = |at: P2, street: f64, on: bool| {
            let mut map = String::from("<osm version=\"0.6\">");
            let mut node = |id: usize, x: f64, y: f64, tags: &str| {
                map += &format!(
                    "<node id=\"{id}\" lat=\"{:.8}\" lon=\"{:.8}\">{tags}</node>",
                    48.1 + y / 111_320.0,
                    11.5 + x / 74_343.0
                );
            };
            for (k, p) in [[0.0, 0.0], [60.0, 0.0], [60.0, 10.0], [0.0, 10.0]]
                .iter()
                .enumerate()
            {
                node(k + 1, p[0], p[1], "");
            }
            node(11, -20.0, -street, "");
            node(12, 80.0, -street, "");
            node(
                21,
                at[0],
                at[1],
                "<tag k=\"amenity\" v=\"cafe\"/><tag k=\"outdoor_seating\" v=\"yes\"/>\
                 <tag k=\"outdoor_seating:capacity\" v=\"20\"/>",
            );
            map += "<way id=\"1\">";
            for k in [1, 2, 3, 4, 1] {
                map += &format!("<nd ref=\"{k}\"/>");
            }
            map += "<tag k=\"building\" v=\"yes\"/></way><way id=\"2\"><nd ref=\"11\"/>\
                    <nd ref=\"12\"/><tag k=\"highway\" v=\"residential\"/>\
                    <tag k=\"width\" v=\"6\"/></way></osm>";
            let o = crate::BuildOptions {
                guess_tables: on,
                props: Some(std::sync::Arc::new(crate::props::tests::offline())),
                ..Default::default()
            };
            let (scene, _) = crate::build_from_osm(&map, &o).unwrap();
            let sets: Vec<_> = scene
                .props
                .iter()
                .filter(|s| s.rule == "masa_takimi")
                .collect();
            // one colour of umbrella for one place
            assert!(sets.len() <= 1);
            sets.iter()
                .flat_map(|s| s.instances.iter().map(|i| i.pos))
                .collect::<Vec<_>>()
        };
        let run = |street: f64, on: bool| run_at([30.0, 4.0], street, on);
        let wide = run(9.0, true);
        assert_eq!(wide.len(), 5);
        // in one row along the wall
        assert!(wide.iter().all(|p| (p[1] - wide[0][1]).abs() < 0.05));
        assert_eq!(run(9.0, false).len(), 1);
        // mapped just outside the wall, wherever along it: before the wall all the same
        for x in 0..12 {
            let n = run_at([4.0 + 4.6 * x as f64, -0.7], 9.0, true).len();
            assert!(n >= 3, "{x}: {n}");
        }
        // the road runs along the wall: nowhere to sit
        assert_eq!(run(3.2, true).len(), 0);
    }
}
