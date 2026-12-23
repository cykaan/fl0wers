// SPDX-License-Identifier: MIT OR Apache-2.0
//! Trees in parks (`leisure=park`) the map has few or none of: of 182 parks over 2,000 m² in
//! the towns looked at, 144 had less than one mapped tree on 2,000 m².
//!
//! A guess (the project owner's choice, an exception to CONTRIBUTING rule 2), counted apart;
//! `--no-guessed-park-trees` leaves them out, and with a canopy map there are none: that knows
//! the real ones. As many as in parks whose trees are mapped with care (most have one on 100
//! to 300 m², 5 to 8 m from the next), in groves with open lawn between them, and only where
//! nothing but grass is: no path, building, water, pitch, flower bed or bench. A park with
//! enough trees of its own is left as the map has it.

use crate::groundcover::{Noise, Taken};
use crate::osm::Tags;
use std::collections::HashMap;

type P2 = [f64; 2];

pub const COUNT: &str = "trees in parks without any, guessed (--no-guessed-park-trees)";

/// Grid the trees are tried on, metres; lawn to one tree; and to one mapped tree in a park
/// that has enough of them.
const STEP: f64 = 7.0;
const EACH: f64 = 160.0;
const ENOUGH: f64 = 450.0;
/// Least distance to another tree, and most trees in one park.
const APART: f64 = 4.5;
const MOST: usize = 1500;

/// A park people walk on grass in.
pub fn is_park(t: &Tags) -> bool {
    let is = |k: &str, v: &str| t.get(k).is_some_and(|x| x == v);
    is("leisure", "park") && !t.contains_key("building") && !is("indoor", "yes")
}

/// Trees for `parks`. `taken`: what else lies on the ground; `green`: where its grass is;
/// `standing`: trees there already.
pub(crate) fn trees(parks: &[Vec<P2>], taken: &Taken, green: &Taken, standing: &[P2]) -> Vec<P2> {
    let cell = |p: P2| ((p[0] / 8.0).floor() as i64, (p[1] / 8.0).floor() as i64);
    let mut stand: HashMap<(i64, i64), Vec<P2>> = HashMap::new();
    for p in standing {
        stand.entry(cell(*p)).or_default().push(*p);
    }
    let mut out = Vec::new();
    for ring in parks {
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in ring {
            lo = [lo[0].min(p[0]), lo[1].min(p[1])];
            hi = [hi[0].max(p[0]), hi[1].max(p[1])];
        }
        // the part of it that is in the level
        for k in 0..2 {
            lo[k] = lo[k].max(taken.lo[k]);
            hi[k] =
                hi[k].min(taken.lo[k] + [taken.nx, taken.ny][k] as f64 * crate::groundcover::CELL);
        }
        if lo[0] >= hi[0] || lo[1] >= hi[1] {
            continue;
        }
        let noise = Noise::new(26.0, lo, hi);
        // places on open grass, those in the groves first
        let mut free: Vec<(f64, P2)> = Vec::new();
        for j in (lo[1] / STEP).floor() as i64..=(hi[1] / STEP).ceil() as i64 {
            for i in (lo[0] / STEP).floor() as i64..=(hi[0] / STEP).ceil() as i64 {
                let at = [i as f64 * STEP, j as f64 * STEP];
                let key = crate::seed::key_xy(at[0], at[1]);
                let u = |what: &str| crate::seed::unit(key, what) - 0.5;
                let p = [at[0] + u("park.x") * 4.0, at[1] + u("park.y") * 4.0];
                let inside = (lo[0]..hi[0]).contains(&p[0])
                    && (lo[1]..hi[1]).contains(&p[1])
                    && crate::roof::contains(ring, p);
                let open = |d: P2| {
                    let q = [p[0] + d[0], p[1] + d[1]];
                    green.at(q) && !taken.at(q)
                };
                if inside
                    && [[0.0, 0.0], [1.3, 0.0], [-1.3, 0.0], [0.0, 1.3], [0.0, -1.3]]
                        .into_iter()
                        .all(open)
                {
                    free.push((noise.at(p[0], p[1]) + 0.35 * u("park.tree"), p));
                }
            }
        }
        let lawn = free.len() as f64 * STEP * STEP;
        if lawn < 400.0 {
            continue; // a green corner, not a park to walk in
        }
        let has = (cell(lo).0..=cell(hi).0)
            .flat_map(|x| (cell(lo).1..=cell(hi).1).map(move |y| (x, y)))
            .filter_map(|k| stand.get(&k))
            .flatten()
            .filter(|p| crate::roof::contains(ring, **p))
            .count();
        if has as f64 * ENOUGH >= lawn {
            continue;
        }
        let want = ((lawn / EACH).round() as usize)
            .min(MOST)
            .saturating_sub(has);
        free.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut n = 0;
        for (_, p) in free {
            if n == want {
                break;
            }
            let (cx, cy) = cell(p);
            let alone = (cx - 1..=cx + 1)
                .flat_map(|x| (cy - 1..=cy + 1).map(move |y| (x, y)))
                .filter_map(|k| stand.get(&k))
                .flatten()
                .all(|q| (q[0] - p[0]).hypot(q[1] - p[1]) >= APART);
            if alone {
                stand.entry((cx, cy)).or_default().push(p);
                out.push(p);
                n += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    /// A park of 120 x 90 m with a path across it and a pond, and `extra` nodes in it.
    fn park(extra: &str, tags: &str) -> String {
        let mut x = String::from("<osm version=\"0.6\">");
        let at = [
            [0.0, 0.0],
            [120.0, 0.0],
            [120.0, 90.0],
            [0.0, 90.0],
            [60.0, -30.0],
            [60.0, 120.0],
            [80.0, 30.0],
            [110.0, 30.0],
            [110.0, 60.0],
            [80.0, 60.0],
            // a street along the park's side: the level reaches as far as its ways
            [-20.0, -30.0],
            [140.0, -30.0],
        ];
        for (k, p) in at.iter().enumerate() {
            x += &node(k as i64 + 1, *p, "");
        }
        x += extra;
        let way = |id: usize, refs: &[i64], tags: &str| {
            let r: String = refs.iter().map(|r| format!("<nd ref=\"{r}\"/>")).collect();
            format!("<way id=\"{id}\">{r}{tags}</way>")
        };
        x += &way(1, &[1, 2, 3, 4, 1], tags);
        x += &way(2, &[5, 6], "<tag k=\"highway\" v=\"footway\"/>");
        x += &way(3, &[7, 8, 9, 10, 7], "<tag k=\"natural\" v=\"water\"/>");
        x += &way(4, &[11, 5, 12], "<tag k=\"highway\" v=\"residential\"/>");
        x + "</osm>"
    }

    fn node(id: i64, p: [f64; 2], tags: &str) -> String {
        format!(
            "<node id=\"{id}\" lat=\"{:.8}\" lon=\"{:.8}\">{tags}</node>",
            48.1 + p[1] / 111_320.0,
            11.5 + p[0] / 74_343.0
        )
    }

    fn grown(map: &str, on: bool) -> (usize, Vec<[f64; 2]>) {
        let o = crate::BuildOptions {
            pcg: true,
            guess_park_trees: on,
            ..Default::default()
        };
        let (scene, st) = crate::build_from_osm(map, &o).unwrap();
        // the pond's middle is 35 m east of the path and level with the park's middle
        let pond = scene
            .parts
            .iter()
            .find(|p| p.name.starts_with("ground_water"));
        let (lo, hi) = pond.unwrap().mesh.bounds().unwrap();
        let c = [0, 1].map(|k| ((lo[k] + hi[k]) / 2.0) as f64);
        let trees = scene.pcg.unwrap()["trees"].as_array().unwrap().clone();
        let at = |t: &serde_json::Value| {
            [
                t["x"].as_f64().unwrap() - c[0] + 95.0,
                t["y"].as_f64().unwrap() - c[1] + 45.0,
            ]
        };
        let n = st.features.get(super::COUNT).copied().unwrap_or(0);
        (n, trees.iter().map(at).collect())
    }

    const PARK: &str = "<tag k=\"leisure\" v=\"park\"/>";

    #[test]
    fn a_bare_park_gets_trees_off_its_path_and_pond() {
        let (n, trees) = grown(&park("", PARK), true);
        assert!((25..=70).contains(&n), "{n}");
        assert_eq!(trees.len(), n);
        for p in &trees {
            assert!((0.0..120.0).contains(&p[0]) && (0.0..90.0).contains(&p[1]));
            assert!((p[0] - 60.0).abs() > 1.8, "on the path {p:?}");
            let pond = (79.0..111.0).contains(&p[0]) && (29.0..61.0).contains(&p[1]);
            assert!(!pond, "in the pond {p:?}");
        }
        for (i, a) in trees.iter().enumerate() {
            for b in &trees[..i] {
                assert!((a[0] - b[0]).hypot(a[1] - b[1]) > 4.4);
            }
        }
        assert_eq!(grown(&park("", PARK), false).0, 0);
        let meadow = "<tag k=\"landuse\" v=\"meadow\"/>";
        assert_eq!(grown(&park("", meadow), true).0, 0);
    }

    #[test]
    fn a_park_with_its_trees_mapped_is_left_alone() {
        let some = |n: i64| -> String {
            (0..n)
                .map(|k| {
                    let p = [5.0 + 7.0 * (k % 7) as f64, 8.0 + 14.0 * (k / 7) as f64];
                    node(100 + k, p, "<tag k=\"natural\" v=\"tree\"/>")
                })
                .collect()
        };
        assert_eq!(grown(&park(&some(35), PARK), true).0, 0);
        assert!(grown(&park(&some(3), PARK), true).0 > 20);
    }
}
