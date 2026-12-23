// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shop fronts of the shops, cafes and banks the map has as points: each where it is, in the
//! street wall nearest to it, under a sign as long as its name.
//!
//! Where they are, what they sell and what they are called comes from the map. How a front
//! looks does not: its width, the colour usual for the trade and whether it has an awning are a
//! guess, counted apart; `--no-guessed-shop-fronts` leaves them out.

use crate::facade::{pane, wall_box, BOTTOM, FRONT, SIDES, TOP};
use crate::mesh::Mesh;
use crate::osm::Tags;

type P2 = [f64; 2];

pub const COUNT: &str =
    "shop fronts of mapped shops, their looks guessed (--no-guessed-shop-fronts)";

/// Widest and narrowest front, metres.
const WIDE: f64 = 5.0;
const NARROW: f64 = 2.2;
/// How far in from the street a shop may be: those deeper are inside a mall or a market hall.
const DEEP: f64 = 15.0;
/// Bottom and top of the sign over the floor.
const SIGN: (f64, f64) = (2.3, 2.76);

/// Colours of signs and frames.
pub const PAINTS: [(&str, [f32; 3]); 10] = [
    ("green", [0.13, 0.36, 0.24]),
    ("red", [0.62, 0.16, 0.13]),
    ("navy", [0.14, 0.22, 0.36]),
    ("brown", [0.33, 0.22, 0.15]),
    ("black", [0.15, 0.15, 0.16]),
    ("ochre", [0.76, 0.54, 0.20]),
    ("teal", [0.16, 0.42, 0.44]),
    ("wine", [0.40, 0.13, 0.20]),
    ("orange", [0.78, 0.38, 0.14]),
    ("white", [0.84, 0.83, 0.79]),
];

pub struct Shop {
    pub at: P2,
    /// Lies inside some building's outline: then only that one has it.
    pub inside: bool,
    pub name: String,
    /// Colours usual for the trade.
    paints: &'static [usize],
    /// Of ten, how many have an awning.
    awnings: f64,
}

/// A shop at street level that is open, by its tags.
pub fn shop(t: &Tags, at: P2, inside: bool) -> Option<Shop> {
    let get = |k: &str| t.get(k).map(String::as_str);
    let trade = get("shop").or_else(|| {
        get("amenity").filter(|a| {
            matches!(
                *a,
                "restaurant"
                    | "cafe"
                    | "bank"
                    | "pharmacy"
                    | "fast_food"
                    | "bar"
                    | "pub"
                    | "ice_cream"
                    | "bureau_de_change"
                    | "post_office"
            )
        })
    })?;
    let street = get("level").is_none_or(|l| l.split([';', ',']).any(|v| v.trim() == "0"))
        && !matches!(get("location"), Some("underground" | "roof"))
        && !matches!(get("indoor"), Some("yes" | "room" | "area"));
    if !street || matches!(trade, "vacant" | "no" | "mall") || t.contains_key("building") {
        return None;
    }
    let (paints, awnings): (&[usize], f64) = match trade {
        "pharmacy" | "chemist" | "herbalist" | "organic" => (&[0], 1.0),
        "greengrocer" | "florist" | "garden_centre" | "farm" => (&[0, 0, 5], 9.0),
        "bakery" | "pastry" | "confectionery" | "chocolate" | "coffee" | "tea" => (&[3, 5, 7], 6.0),
        "cafe" | "ice_cream" => (&[3, 0, 6, 9], 7.0),
        "restaurant" => (&[7, 3, 0, 4, 1], 6.0),
        "bar" | "pub" | "wine" | "alcohol" => (&[4, 7, 0, 3], 3.0),
        "fast_food" => (&[1, 8, 5], 4.0),
        "butcher" | "seafood" | "deli" | "cheese" => (&[1, 7, 9], 6.0),
        "supermarket" | "convenience" | "kiosk" | "newsagent" | "tobacco" => (&[1, 8, 2, 0], 4.0),
        "bank" | "insurance" | "bureau_de_change" | "estate_agent" | "travel_agency" => {
            (&[2, 2, 6, 1], 0.0)
        }
        "post_office" => (&[5], 0.0),
        "mobile_phone" | "electronics" | "computer" | "copyshop" => (&[2, 1, 8, 9], 1.0),
        "clothes"
        | "shoes"
        | "bag"
        | "jewelry"
        | "watches"
        | "boutique"
        | "perfumery"
        | "cosmetics"
        | "fashion_accessories"
        | "leather"
        | "optician" => (&[4, 4, 9, 2, 7], 2.0),
        "hairdresser" | "beauty" | "tattoo" | "massage" => (&[4, 9, 6, 7], 1.0),
        "books" | "stationery" | "antiques" | "art" | "music" | "toys" | "gift" => {
            (&[0, 7, 2, 3], 4.0)
        }
        _ => (&[2, 3, 4, 6, 7, 9], 3.0),
    };
    Some(Shop {
        at,
        inside,
        name: get("name").unwrap_or("").to_string(),
        paints,
        awnings,
    })
}

#[derive(Default)]
pub struct Fronts {
    /// Frames, signs and awnings, by paint.
    pub painted: [Mesh; PAINTS.len()],
    pub glass: Mesh,
    pub door: Mesh,
    /// The letters on the signs and the light stripes of the awnings.
    pub light: Mesh,
    /// The fronts made: which of the shops, in which wall, the middle along it, half the width.
    pub made: Vec<(usize, (usize, f64, f64))>,
}

/// Where along a wall of `length` the fronts go: middle and width of each, in the order of the
/// places `want`ed (sorted). As many as fit; `keep` are stretches (middle, half) to stay out of.
fn places(length: f64, want: &[f64], keep: &[(f64, f64)]) -> Vec<(usize, f64, f64)> {
    // the free stretches
    let mut free: Vec<(f64, f64)> = vec![(0.35, length - 0.35)];
    for (m, h) in keep {
        free = free
            .into_iter()
            .flat_map(|(a, b)| [(a, b.min(m - h)), (a.max(m + h), b)])
            .filter(|(a, b)| b - a >= NARROW)
            .collect();
    }
    let mut out = Vec::new();
    let mut left: Vec<usize> = (0..want.len()).collect();
    for (a, b) in &free {
        // those nearest to this stretch
        let here = |s: f64| (a - s).max(s - b).max(0.0);
        let mut mine: Vec<usize> = left
            .iter()
            .copied()
            .filter(|&k| {
                free.iter()
                    .all(|(c, d)| here(want[k]) <= (c - want[k]).max(want[k] - d).max(0.0) + 1e-9)
            })
            .collect();
        mine.truncate(((b - a) / NARROW) as usize);
        left.retain(|k| !mine.contains(k));
        if mine.is_empty() {
            continue;
        }
        let w = ((b - a) / mine.len() as f64).min(WIDE);
        // each at its own place, pushed on by the one before, then back from the end
        let mut mid: Vec<f64> = Vec::new();
        for &k in &mine {
            let least = mid.last().map_or(a + w / 2.0, |m| m + w);
            mid.push(want[k].max(least));
        }
        let mut most = b - w / 2.0;
        for m in mid.iter_mut().rev() {
            *m = m.min(most);
            most = *m - w;
        }
        out.extend(mine.into_iter().zip(mid).map(|(k, m)| (k, m, w)));
    }
    out
}

/// The fronts of `shops` in the street walls of a building with its floor at `z`. `doors`: open
/// ways in (x, y, half width) that stay free. `plain`: no letters, no awnings.
pub fn fronts(
    outer: &[P2],
    street: &[bool],
    z: f64,
    shops: &[&Shop],
    doors: &[[f64; 3]],
    plain: bool,
    out: &mut Fronts,
) {
    let n = outer.len();
    let wall = |i: usize| {
        let (a, b) = (outer[i], outer[(i + 1) % n]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
        (a, [(b[0] - a[0]) / l, (b[1] - a[1]) / l], l)
    };
    // along a wall and in from it
    let on = |i: usize, p: P2| {
        let (a, u, l) = wall(i);
        let d = [p[0] - a[0], p[1] - a[1]];
        let s = d[0] * u[0] + d[1] * u[1];
        let t = d[1] * u[0] - d[0] * u[1];
        (s, t.hypot((-s).max(s - l).max(0.0)))
    };
    let mut at: Vec<Vec<(f64, usize)>> = vec![Vec::new(); n];
    for (k, shop) in shops.iter().enumerate() {
        let best = (0..n)
            .filter(|&i| street.get(i) == Some(&true) && wall(i).2 >= NARROW + 0.7)
            .map(|i| (on(i, shop.at), i))
            .min_by(|a, b| a.0 .1.total_cmp(&b.0 .1));
        if let Some(((s, d), i)) = best {
            if d <= DEEP {
                at[i].push((s, k));
            }
        }
    }
    for (i, mut here) in at.into_iter().enumerate() {
        if here.is_empty() {
            continue;
        }
        here.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let (a, u, l) = wall(i);
        let keep: Vec<(f64, f64)> = doors
            .iter()
            .map(|d| (on(i, [d[0], d[1]]), d[2]))
            .filter(|((_, t), _)| *t < 0.5)
            .map(|((s, _), hw)| (s, hw + 0.25))
            .collect();
        let want: Vec<f64> = here.iter().map(|h| h.0).collect();
        for (k, s, w) in places(l, &want, &keep) {
            out.made.push((here[k].1, (i, s, w / 2.0)));
            front((a, u, [u[1], -u[0]]), s, w, z, shops[here[k].1], plain, out);
        }
    }
}

/// One front `w` wide with its middle `s` along the wall at `a` (along `u`, out along `n`).
fn front(
    (a, u, n): (P2, P2, P2),
    s: f64,
    w: f64,
    z: f64,
    shop: &Shop,
    plain: bool,
    out: &mut Fronts,
) {
    let seed = crate::seed::key_xy(shop.at[0], shop.at[1]);
    let paint = shop.paints[(seed >> 9) as usize % shop.paints.len()];
    let hw = w / 2.0 - 0.06;
    let (post, door) = (0.14, 0.95);
    let bx = |m: &mut Mesh, s0: f64, s1: f64, t0: f64, t1: f64, z0: f64, z1: f64, faces: u8| {
        let (mid, half) = ((s0 + s1) / 2.0, (s1 - s0) / 2.0);
        wall_box(m, a, u, n, mid, half, t0, t1, z + z0, z + z1, faces);
    };
    let body = &mut out.painted[paint];
    // the door at one end, the window on a low wall beside it
    let side = if seed & 1 == 0 { 1.0 } else { -1.0 };
    let span =
        |x0: f64, x1: f64| (s + side * x0).min(s + side * x1)..(s + side * x0).max(s + side * x1);
    for x in [-hw, hw - post - door - post, hw - post] {
        let r = span(x, x + post);
        bx(body, r.start, r.end, 0.0, 0.22, 0.0, SIGN.0, FRONT | SIDES);
    }
    let window = span(-hw + post, hw - 2.0 * post - door);
    bx(
        body,
        window.start,
        window.end,
        0.0,
        0.2,
        0.0,
        0.42,
        FRONT | TOP,
    );
    bx(
        body,
        s - hw,
        s + hw,
        0.0,
        0.28,
        SIGN.0,
        SIGN.1,
        FRONT | TOP | BOTTOM | SIDES,
    );
    let (m, h) = (
        (window.start + window.end) / 2.0,
        (window.end - window.start) / 2.0,
    );
    pane(&mut out.glass, a, u, n, m, h, z + 0.42, z + SIGN.0, 0.15);
    let way = span(hw - post - door, hw - post);
    pane(
        &mut out.door,
        a,
        u,
        n,
        (way.start + way.end) / 2.0,
        door / 2.0,
        z,
        z + SIGN.0,
        0.14,
    );
    if plain {
        return;
    }
    // letters: one stroke for each of the name's, tall for capitals and the like
    let letters: Vec<char> = shop.name.chars().take(18).collect();
    let step = ((2.0 * hw - 0.5) / letters.len().max(1) as f64).min(0.24);
    let ink = if PAINTS[paint].0 == "white" {
        &mut out.painted[4]
    } else {
        &mut out.light
    };
    for (k, c) in letters
        .iter()
        .enumerate()
        .filter(|(_, c)| c.is_alphanumeric())
    {
        let x = s + (k as f64 + 0.5 - letters.len() as f64 / 2.0) * step;
        let tall = c.is_uppercase() || c.is_numeric() || "bdfhklt".contains(*c);
        let foot = z + SIGN.0 + 0.11;
        let top = foot + if tall { 0.25 } else { 0.17 };
        pane(ink, a, u, n, x, step * 0.34, foot, top, 0.295);
    }
    if crate::seed::unit(seed, "awning") * 10.0 >= shop.awnings {
        return;
    }
    // an awning under the sign, plain or striped
    let (hi, lo, reach) = (z + SIGN.0 - 0.02, z + 1.98, 1.15);
    let cloth = if paint == 9 { 1 } else { paint };
    let strips = if crate::seed::unit(seed, "striped") < 0.5 {
        ((2.0 * hw / 0.45) as usize) | 1
    } else {
        1
    };
    let at = |s: f64, t: f64, z: f64| {
        [
            (a[0] + u[0] * s + n[0] * t) as f32,
            (a[1] + u[1] * s + n[1] * t) as f32,
            z as f32,
        ]
    };
    for k in 0..strips {
        let m = if k % 2 == 0 {
            &mut out.painted[cloth]
        } else {
            &mut out.light
        };
        let edge = |k: usize| s - hw + 2.0 * hw * k as f64 / strips as f64;
        let (s0, s1) = (edge(k), edge(k + 1));
        let sheet = [
            at(s0, 0.24, hi),
            at(s0, reach, lo),
            at(s1, reach, lo),
            at(s1, 0.24, hi),
        ];
        let hem = [
            at(s0, reach, lo - 0.16),
            at(s1, reach, lo - 0.16),
            at(s1, reach, lo),
            at(s0, reach, lo),
        ];
        for q in [sheet, hem] {
            m.quad(q[0], q[1], q[2], q[3]);
            m.quad(q[3], q[2], q[1], q[0]);
        }
    }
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
    fn fronts_keep_their_order_and_do_not_overlap() {
        // two close together and one far off, on a wall of 14 m
        let p = places(14.0, &[3.0, 3.5, 12.9], &[]);
        assert_eq!(p.iter().map(|x| x.0).collect::<Vec<_>>(), [0, 1, 2]);
        for x in p.windows(2) {
            assert!(x[1].1 - x[0].1 >= x[0].2 - 1e-9);
        }
        assert!(p[0].1 - p[0].2 / 2.0 >= 0.35 - 1e-9 && p[2].1 + p[2].2 / 2.0 <= 13.65 + 1e-9);
        // more than fit; none beside an open door that leaves no room
        assert_eq!(places(6.0, &[1.0, 2.0, 3.0, 4.0], &[]).len(), 2);
        assert!(places(4.0, &[2.0], &[(2.0, 0.8)]).is_empty());
        let p = places(9.0, &[4.4], &[(4.5, 0.8)]);
        assert!(p.len() == 1 && (p[0].1 - 4.5).abs() - p[0].2 / 2.0 >= 0.8 - 1e-9);
    }

    #[test]
    fn a_shop_is_drawn_in_the_street_wall_it_is_nearest_to() {
        let house = [[0.0, 0.0], [12.0, 0.0], [12.0, 10.0], [0.0, 10.0]];
        let cafe = tags(&[("amenity", "cafe"), ("name", "Al Volo")]);
        let run = |at: P2, street: [bool; 4], plain: bool| {
            let mut f = Fronts::default();
            let s = shop(&cafe, at, true).unwrap();
            fronts(&house, &street, 0.0, &[&s], &[], plain, &mut f);
            f
        };
        let f = run([3.0, 4.0], [true, false, true, false], false);
        assert_eq!(f.made.len(), 1);
        let (lo, hi) = f.glass.bounds().unwrap();
        assert!(lo[1] < 0.0 && hi[1] < 0.0 && lo[0] > 0.3 && hi[0] < 6.0);
        for n in &f.glass.normals {
            assert!(n[1] < -0.99);
        }
        // the back is no street; a blind house has none
        assert!(
            run([3.0, 9.0], [true, false, false, false], false)
                .glass
                .bounds()
                .unwrap()
                .1[1]
                < 0.0
        );
        assert_eq!(run([3.0, 9.0], [false; 4], false).made.len(), 0);
        assert!(run([3.0, 4.0], [true; 4], true).light.positions.is_empty());
    }

    #[test]
    fn only_open_shops_at_street_level() {
        let is = |v: &[(&str, &str)]| shop(&tags(v), [0.0, 0.0], true).is_some();
        assert!(is(&[("shop", "bakery")]) && is(&[("shop", "bakery"), ("level", "0;1")]));
        assert!(!is(&[("shop", "bakery"), ("level", "1")]) && !is(&[("shop", "vacant")]));
        assert!(!is(&[("amenity", "bench")]) && !is(&[("shop", "yes"), ("indoor", "yes")]));
    }

    #[test]
    fn a_shop_between_two_houses_goes_to_the_one_on_the_street() {
        // a cafe in the yard wall of the house behind, 1 m from the back of the one in front,
        // which alone looks onto the street; a bakery in the front house
        let mut map = String::from("<osm version=\"0.6\">");
        let mut node = |id: usize, x: f64, y: f64, tags: &str| {
            map += &format!(
                "<node id=\"{id}\" lat=\"{:.7}\" lon=\"{:.7}\">{tags}</node>",
                48.1 + y / 111_320.0,
                11.5 + x / 74_343.0
            );
        };
        let ring = [[0.0, 0.0], [12.0, 0.0], [12.0, 10.0], [0.0, 10.0]];
        for (k, p) in ring.iter().enumerate() {
            node(k + 1, p[0], p[1] + 12.0, "");
            node(k + 11, p[0], p[1], "");
        }
        node(21, -30.0, -6.0, "");
        node(22, 40.0, -6.0, "");
        node(31, 6.0, 11.0, "<tag k=\"amenity\" v=\"cafe\"/>");
        node(32, 3.0, 4.0, "<tag k=\"shop\" v=\"bakery\"/>");
        for (id, first) in [(100, 1), (101, 11)] {
            map += &format!("<way id=\"{id}\">");
            for k in [0, 1, 2, 3, 0] {
                map += &format!("<nd ref=\"{}\"/>", first + k);
            }
            map += "<tag k=\"building\" v=\"retail\"/><tag k=\"building:levels\" v=\"3\"/></way>";
        }
        map += "<way id=\"102\"><nd ref=\"21\"/><nd ref=\"22\"/><tag k=\"highway\" v=\"residential\"/></way></osm>";
        let run = |on: bool| {
            let o = crate::BuildOptions {
                guess_shop_fronts: on,
                ..Default::default()
            };
            let st = crate::build_from_osm(&map, &o).unwrap().1;
            (
                st.features.get(COUNT).copied().unwrap_or(0),
                st.shop_windows,
            )
        };
        let ((n, own), (none, all)) = (run(true), run(false));
        assert_eq!((n, none), (2, 0));
        // the building's own shop windows make room
        assert!(own < all, "{own} {all}");
    }
}
