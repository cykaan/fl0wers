// SPDX-License-Identifier: MIT OR Apache-2.0
//! Stalls on open-air markets (`amenity=marketplace`).
//!
//! The map says where the market is, not where its stalls stand: their places, wares and
//! awnings are a guess (the project owner's choice, an exception to CONTRIBUTING rule 2),
//! counted apart; `--no-guessed-stalls` leaves the square empty. They stand in rows that face
//! each other over an aisle, off every road and path through the market. Market halls and
//! covered bazaars have none: those are buildings.

use crate::mesh::Mesh;
use crate::osm::Tags;
use crate::roof::face;

type P2 = [f64; 2];

pub const COUNT: &str = "market stalls, guessed (--no-guessed-stalls)";

/// A stall: along its front, front to back, and the room around its middle.
const WIDE: f64 = 2.6;
const DEEP: f64 = 1.5;
pub const ROOM: f64 = 1.5;
/// How far its middle keeps from walls: people pass before the shops.
pub const OFF_WALLS: f64 = 3.6;
/// From one stall to the next in a row; the aisle between two fronts and two backs, middle to
/// middle.
const APART: f64 = 3.1;
const FRONTS: f64 = 5.4;
const BACKS: f64 = 3.0;
/// Most stalls on one market.
pub const MOST: usize = 160;

pub const WARES: [(&str, [f32; 3]); 5] = [
    ("goods_red", [0.72, 0.17, 0.12]),
    ("goods_orange", [0.90, 0.52, 0.13]),
    ("goods_green", [0.35, 0.52, 0.18]),
    ("goods_yellow", [0.90, 0.78, 0.30]),
    ("goods_brown", [0.50, 0.35, 0.22]),
];
pub const CLOTH: [(&str, [f32; 3]); 5] = [
    ("stall_cloth_white", [0.90, 0.89, 0.85]),
    ("stall_cloth_red", [0.68, 0.17, 0.15]),
    ("stall_cloth_green", [0.18, 0.42, 0.28]),
    ("stall_cloth_blue", [0.20, 0.36, 0.58]),
    ("stall_cloth_yellow", [0.86, 0.68, 0.26]),
];
pub const WOOD: (&str, [f32; 3]) = ("stall_wood", [0.47, 0.35, 0.24]);

/// A market in the open, at street level.
pub fn open_air(t: &Tags) -> bool {
    let get = |k: &str| t.get(k).map(String::as_str);
    get("amenity") == Some("marketplace")
        && matches!(get("building"), None | Some("no"))
        && !matches!(get("covered"), Some("yes"))
        && !matches!(get("indoor"), Some("yes"))
        && !matches!(get("outdoor"), Some("no"))
        && !matches!(get("location"), Some("underground" | "indoor" | "roof"))
        && !["shop", "historic", "heritage"]
            .iter()
            .any(|k| t.contains_key(*k))
        // (a çarşı is a street or a hall of shops; a market of stalls is a pazar)
        && !get("name").is_some_and(|n| n.to_lowercase().contains("çarşı"))
        && get("level").is_none_or(|l| l.split([';', ',']).any(|v| v.trim() == "0"))
        && get("layer").is_none_or(|l| l.trim() == "0")
}

/// A place for a stall: its middle and the way it faces.
pub type Place = (P2, P2);

/// Places over a drawn market, in pairs of rows along its long side.
pub fn over(ring: &[P2]) -> Vec<Place> {
    let Some((c, u, len, wid)) = crate::features::min_rect(ring) else {
        return Vec::new();
    };
    rows(c, u, len, wid)
        .into_iter()
        .filter(|(p, _)| {
            crate::roof::contains(ring, *p) && crate::roof::dist_to_ring(ring, *p) > 1.3
        })
        .collect()
}

/// Places round a market mapped as a point: two rows of five along `u`.
pub fn round(p: P2, u: P2) -> Vec<Place> {
    rows(p, u, 5.0 * APART + 0.5, FRONTS + 3.0)
}

fn rows(c: P2, u: P2, len: f64, wid: f64) -> Vec<Place> {
    let v = [-u[1], u[0]];
    // across: front, aisle, front, back to back, front, ...
    let mut across = vec![(0.0, 1.0)];
    loop {
        let (t, way) = across[across.len() - 1];
        let next = t + if way > 0.0 { FRONTS } else { BACKS };
        if next > wid - 2.4 {
            break;
        }
        across.push((next, -way));
    }
    let shift = across[across.len() - 1].0 / 2.0;
    let cols = ((len - 2.6) / APART).floor().max(0.0) as i64 + 1;
    let mut out = Vec::new();
    for (t, way) in across {
        for i in 0..cols {
            // (a way through after every sixth)
            if i % 7 == 6 {
                continue;
            }
            let s = (i as f64 - (cols - 1) as f64 / 2.0) * APART;
            let t = t - shift;
            out.push((
                [c[0] + u[0] * s + v[0] * t, c[1] + u[1] * s + v[1] * t],
                [v[0] * way, v[1] * way],
            ));
        }
    }
    out
}

/// Those with a neighbour beside, behind or before them: no stall stands alone.
pub fn in_company(places: Vec<Place>) -> Vec<Place> {
    let reach = FRONTS + 0.1;
    let cell = |p: P2| ((p[0] / reach).floor() as i64, (p[1] / reach).floor() as i64);
    let mut cells: std::collections::HashMap<(i64, i64), Vec<P2>> = Default::default();
    for (p, _) in &places {
        cells.entry(cell(*p)).or_default().push(*p);
    }
    let near = |p: P2| {
        let (x, y) = cell(p);
        (x - 1..=x + 1)
            .flat_map(|x| (y - 1..=y + 1).map(move |y| (x, y)))
            .filter_map(|k| cells.get(&k))
            .flatten()
            .map(|q| (p[0] - q[0]).hypot(p[1] - q[1]))
            .filter(|d| *d > 0.1 && *d < reach)
            .count()
    };
    places.iter().copied().filter(|p| near(p.0) >= 2).collect()
}

/// Of more places than a market has stalls, those in some patches of it, 18 m wide and spread
/// over the whole: full rows here and open ground there, as on a large square.
pub fn thin(places: Vec<Place>) -> Vec<Place> {
    if places.len() <= MOST {
        return places;
    }
    let cell = |p: P2| ((p[0] / 18.0).floor(), (p[1] / 18.0).floor());
    let mut keyed: Vec<(u64, Place)> = places
        .into_iter()
        .map(|x| {
            let k = cell(x.0);
            (crate::seed::key_xy(k.0 * 18.0, k.1 * 18.0), x)
        })
        .collect();
    keyed.sort_by_key(|k| k.0);
    keyed.into_iter().take(MOST).map(|k| k.1).collect()
}

/// What stalls are made of: wood, then the wares and cloths in the order of the lists above.
#[derive(Default)]
pub struct Stalls {
    pub wood: Mesh,
    pub wares: [Mesh; WARES.len()],
    pub cloth: [Mesh; CLOTH.len()],
}

impl Stalls {
    /// A stall at `p` facing `out`, on ground at `z`.
    pub fn add(&mut self, (p, out): Place, z: f64) {
        let seed = crate::seed::key_xy(p[0], p[1]);
        let pick = |k: u64, n: usize| (seed >> (k * 7) & 0x7f) as usize % n;
        let u = [-out[1], out[0]];
        let at = |s: f64, t: f64, h: f64| {
            [
                p[0] + u[0] * s + out[0] * t,
                p[1] + u[1] * s + out[1] * t,
                z + h,
            ]
        };
        let side = |k: f64| [u[0] * k, u[1] * k, 0.0];
        let ahead = |k: f64| [out[0] * k, out[1] * k, 0.0];
        let bx = |m: &mut Mesh, s: [f64; 2], t: [f64; 2], h: [f64; 2]| {
            face(
                m,
                &[
                    at(s[0], t[1], h[0]),
                    at(s[1], t[1], h[0]),
                    at(s[1], t[1], h[1]),
                    at(s[0], t[1], h[1]),
                ],
                ahead(1.0),
            );
            face(
                m,
                &[
                    at(s[0], t[0], h[0]),
                    at(s[1], t[0], h[0]),
                    at(s[1], t[0], h[1]),
                    at(s[0], t[0], h[1]),
                ],
                ahead(-1.0),
            );
            for (x, k) in [(s[0], -1.0), (s[1], 1.0)] {
                face(
                    m,
                    &[
                        at(x, t[0], h[0]),
                        at(x, t[1], h[0]),
                        at(x, t[1], h[1]),
                        at(x, t[0], h[1]),
                    ],
                    side(k),
                );
            }
            face(
                m,
                &[
                    at(s[0], t[0], h[1]),
                    at(s[1], t[0], h[1]),
                    at(s[1], t[1], h[1]),
                    at(s[0], t[1], h[1]),
                ],
                [0.0, 0.0, 1.0],
            );
        };
        let (hw, hd) = (WIDE / 2.0, DEEP / 2.0);
        // the counter (down a little into a slope) and four posts
        bx(
            &mut self.wood,
            [-hw + 0.1, hw - 0.1],
            [-0.05, hd - 0.05],
            [-0.3, 0.82],
        );
        for s in [-hw, hw - 0.07] {
            for (t, h) in [(-hd, 2.05), (hd - 0.07, 2.35)] {
                bx(&mut self.wood, [s, s + 0.07], [t, t + 0.07], [-0.3, h]);
            }
        }
        // four heaps of wares, no two neighbours alike
        let mut last = WARES.len();
        for k in 0..4 {
            let mut w = pick(k, WARES.len());
            if w == last {
                w = (w + 1) % WARES.len();
            }
            last = w;
            let s = -hw + 0.18 + k as f64 * (WIDE - 0.36) / 4.0;
            let high = 0.95 + 0.04 * pick(k + 4, 4) as f64;
            bx(
                &mut self.wares[w],
                [s + 0.04, s + (WIDE - 0.36) / 4.0 - 0.04],
                [0.02, hd - 0.12],
                [0.82, high],
            );
        }
        // the awning, rising to the front, with a hem; seen from both sides
        let c = &mut self.cloth[pick(8, CLOTH.len())];
        let (s, back, front) = (hw + 0.1, -hd - 0.1, hd + 0.35);
        let (lo, hi) = (2.05, 2.42);
        for k in [1.0, -1.0] {
            face(
                c,
                &[
                    at(-s, back, lo),
                    at(s, back, lo),
                    at(s, front, hi),
                    at(-s, front, hi),
                ],
                [0.0, 0.0, k],
            );
            face(
                c,
                &[
                    at(-s, front, hi - 0.2),
                    at(s, front, hi - 0.2),
                    at(s, front, hi),
                    at(-s, front, hi),
                ],
                ahead(k),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is(v: &[(&str, &str)]) -> bool {
        let mut t: Tags = v
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        t.insert("amenity".into(), "marketplace".into());
        open_air(&t)
    }

    #[test]
    fn halls_and_bazaars_are_no_open_air_markets() {
        assert!(is(&[]) && is(&[("landuse", "retail")]) && is(&[("covered", "no")]));
        assert!(!is(&[("building", "yes")]) && !is(&[("historic", "district")]));
        assert!(is(&[("name", "Salı Pazarı")]) && !is(&[("name", "Arasta Çarşısı")]));
        assert!(!is(&[("location", "underground")]) && !is(&[("level", "-4")]));
    }

    #[test]
    fn rows_face_each_other_and_keep_an_aisle() {
        let ring = [[0.0, 0.0], [40.0, 0.0], [40.0, 24.0], [0.0, 24.0]];
        let p = over(&ring);
        assert!((40..=80).contains(&p.len()), "{}", p.len());
        for (i, (a, out)) in p.iter().enumerate() {
            for (b, _) in &p[..i] {
                assert!((a[0] - b[0]).hypot(a[1] - b[1]) > BACKS - 0.01);
            }
            // nobody stands in front of the counter
            let q = [a[0] + out[0] * 2.5, a[1] + out[1] * 2.5];
            assert!(p
                .iter()
                .all(|(b, _)| (q[0] - b[0]).hypot(q[1] - b[1]) > 2.0));
        }
        assert_eq!(round([5.0, 5.0], [1.0, 0.0]).len(), 10);
        let ten = round([5.0, 5.0], [1.0, 0.0]);
        assert_eq!(in_company(ten.clone()).len(), 10);
        assert!(in_company(ten[..2].to_vec()).is_empty());
        let big = over(&[[0.0, 0.0], [160.0, 0.0], [160.0, 130.0], [0.0, 130.0]]);
        assert!(big.len() > MOST);
        let kept = thin(big);
        assert_eq!(kept.len(), MOST);
        // nearly all of them still in company
        assert!(in_company(kept).len() > MOST * 9 / 10);
        // a square kilometre takes no time
        let vast = over(&[[0.0, 0.0], [1e3, 0.0], [1e3, 1e3], [0.0, 1e3]]);
        assert_eq!(in_company(vast.clone()).len(), vast.len());
    }

    #[test]
    fn a_stall_stands_on_the_ground_under_its_awning() {
        let mut s = Stalls::default();
        s.add(([10.0, 5.0], [0.0, 1.0]), 2.0);
        let cloth = s.cloth.iter().find_map(|m| m.bounds()).unwrap();
        assert!((cloth.1[2] - 4.42).abs() < 1e-4);
        for m in s.wares.iter().filter_map(|m| m.bounds()) {
            assert!(m.0[2] >= 2.81 && m.1[1] < 5.75 && m.0[1] > 5.0);
        }
        assert!(s.wood.bounds().unwrap().0[2] < 2.0);
    }

    #[test]
    fn a_drawn_market_is_filled_but_for_the_way_through() {
        let run = |tags: &str, on: bool| {
            let mut map = String::from("<osm version=\"0.6\">");
            let at = [
                [0.0, 0.0],
                [50.0, 0.0],
                [50.0, 30.0],
                [0.0, 30.0],
                [25.0, -10.0],
                [25.0, 40.0],
            ];
            for (k, p) in at.iter().enumerate() {
                map += &format!(
                    "<node id=\"{}\" lat=\"{:.8}\" lon=\"{:.8}\"/>",
                    k + 1,
                    48.1 + p[1] / 111_320.0,
                    11.5 + p[0] / 74_343.0
                );
            }
            map += "<way id=\"1\">";
            for k in [1, 2, 3, 4, 1] {
                map += &format!("<nd ref=\"{k}\"/>");
            }
            map += &format!(
                "<tag k=\"amenity\" v=\"marketplace\"/>{tags}</way><way id=\"2\"><nd ref=\"5\"/>\
                 <nd ref=\"6\"/><tag k=\"highway\" v=\"footway\"/></way></osm>"
            );
            let o = crate::BuildOptions {
                guess_stalls: on,
                ..Default::default()
            };
            let (scene, st) = crate::build_from_osm(&map, &o).unwrap();
            // the wood of every stall keeps off the footway, which runs through the middle
            let mut clear = f32::MAX;
            for p in scene.parts.iter().filter(|p| p.material.name == WOOD.0) {
                let (lo, hi) = p.mesh.bounds().unwrap();
                let mid = (lo[0] + hi[0]) / 2.0;
                for v in &p.mesh.positions {
                    clear = clear.min((v[0] - mid).abs());
                }
            }
            (st.features.get(COUNT).copied().unwrap_or(0), clear)
        };
        let (n, clear) = run("", true);
        assert!((40..=110).contains(&n), "{n}");
        assert!(clear > 0.9, "{clear}");
        assert_eq!(run("", false).0, 0);
        assert_eq!(run("<tag k=\"building\" v=\"yes\"/>", true).0, 0);
    }
}
