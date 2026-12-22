// SPDX-License-Identifier: MIT OR Apache-2.0
//! The great Ottoman mosques, of which the map often has no more than the outline, the court
//! and perhaps the dome: Edirne's Selimiye and Istanbul's Süleymaniye came out as a box with
//! windows all round.
//!
//! They share one plan, and this lays it out between the outline, the court and the dome of the
//! map: a low arcade round the court under a row of small domes, and a prayer hall that climbs
//! in steps to the great dome, a half dome before and behind it, small domes along its sides
//! and weight turrets on its corners. All of it comes back as building parts, so that walls,
//! windows and lead are drawn as for a mosque mapped in detail.
//!
//! A guess (the project owner's choice, an exception to CONTRIBUTING rule 2): only in Turkey,
//! for a mosque of 1500 m² or more with one court, mapped without parts other than domes and
//! minarets. Counted apart; `--no-guessed-mosques` leaves the box.

use crate::mesh;
use crate::osm::Tags;
use crate::roof;

type P2 = [f64; 2];

pub const COUNT: &str = "great mosques laid out, guessed (--no-guessed-mosques)";
pub const MINARETS: &str =
    "minarets given to great mosques the map shows none of, guessed (--no-guessed-minarets)";

const LEAST: f64 = 1500.0;

/// A part to add: outline (counter-clockwise), courts in it (clockwise) and tags.
#[derive(Debug)]
pub struct Piece {
    pub outer: Vec<P2>,
    pub holes: Vec<Vec<P2>>,
    pub tags: Tags,
}

/// The mosque laid out: what to add, and the heights between which its great dome stands.
#[derive(Debug)]
pub struct Plan {
    pub pieces: Vec<Piece>,
    /// Foot of the drum, foot of the dome, top.
    pub dome: [f64; 3],
    /// Where a pair of minarets stands in such a mosque: the hall's corners by the court.
    pub corners: [P2; 2],
}

/// Radius of a minaret's shaft where we add one.
pub const SHAFT: f64 = 1.9;

/// A minaret of height `h` at `p`, for a mosque of which the map shows none.
pub fn minaret(p: P2, h: f64) -> Piece {
    let mut m = part(circle(p, SHAFT, 16), 0.0, h, None);
    m.tags = [
        ("building:part", "yes"),
        ("man_made", "minaret"),
        ("roof:shape", "cone"),
    ]
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .into();
    m.tags.insert("height".into(), format!("{h:.2}"));
    m
}

/// What stands on the ground within `outer`, cut off along a line: the side where `side` is
/// positive.
fn cut(outer: &[P2], side: &dyn Fn(P2) -> f64) -> Vec<P2> {
    let mut out = Vec::new();
    for i in 0..outer.len() {
        let (a, b) = (outer[i], outer[(i + 1) % outer.len()]);
        let (x, y) = (side(a), side(b));
        if x >= 0.0 {
            out.push(a);
        }
        if (x >= 0.0) != (y >= 0.0) {
            let t = x / (x - y);
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out
}

fn circle(c: P2, r: f64, n: usize) -> Vec<P2> {
    (0..n)
        .map(|k| {
            let (s, co) = (k as f64 / n as f64 * std::f64::consts::TAU).sin_cos();
            [c[0] + r * co, c[1] + r * s]
        })
        .collect()
}

fn part(outer: Vec<P2>, from: f64, to: f64, dome: Option<f64>) -> Piece {
    let mut tags = Tags::new();
    let mut set = |k: &str, v: String| {
        tags.insert(k.into(), v);
    };
    set("building:part", "yes".into());
    set("height", format!("{to:.2}"));
    if from > 0.0 {
        set("min_height", format!("{from:.2}"));
    }
    set("roof:colour", "#858c94".into());
    match dome {
        Some(rise) => {
            set("roof:shape", "dome".into());
            set("roof:height", format!("{rise:.2}"));
        }
        None => set("roof:shape", "flat".into()),
    }
    Piece {
        outer,
        holes: Vec::new(),
        tags,
    }
}

/// Two pieces of one court as one: their hull, where they fill it.
pub fn joined(a: &[P2], b: &[P2]) -> Option<Vec<P2>> {
    let mut p: Vec<P2> = a.iter().chain(b).copied().collect();
    p.sort_by(|x, y| x[0].total_cmp(&y[0]).then(x[1].total_cmp(&y[1])));
    let turn = |o: P2, a: P2, b: P2| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let half = |p: &mut dyn Iterator<Item = P2>| {
        let mut h: Vec<P2> = Vec::new();
        for q in p {
            while h.len() > 1 && turn(h[h.len() - 2], h[h.len() - 1], q) <= 0.0 {
                h.pop();
            }
            h.push(q);
        }
        h.pop();
        h
    };
    let mut hull = half(&mut p.iter().copied());
    hull.extend(half(&mut p.iter().rev().copied()));
    let area = |r: &[P2]| mesh::signed_area(r).abs();
    (hull.len() > 2 && area(a) + area(b) > 0.88 * area(&hull)).then(|| {
        hull.reverse();
        hull
    })
}

/// Lay the mosque `outer` with its one `court` out. `dome` is the map's great dome (middle and
/// radius), `top` its height, where given. None where the shape is not that of such a mosque.
/// `open` are the court's pieces as mapped, `loose` a dome mapped as something we do not draw.
pub fn plan(
    outer: &[P2],
    court: &[P2],
    open: &[Vec<P2>],
    dome: Option<(P2, f64)>,
    loose: Option<(P2, f64)>,
    top: Option<f64>,
) -> Option<Plan> {
    let area = mesh::signed_area(outer).abs() - mesh::signed_area(court).abs();
    if area < LEAST || mesh::signed_area(court).abs() < 0.06 * area {
        return None;
    }
    // the court's own directions; `u` turned to point from the court to the hall
    let (a, b) = (0..court.len())
        .map(|i| (court[i], court[(i + 1) % court.len()]))
        .max_by(|x, y| {
            let l = |s: &(P2, P2)| (s.1[0] - s.0[0]).hypot(s.1[1] - s.0[1]);
            l(x).total_cmp(&l(y))
        })?;
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    let e = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    let mid = roof::centroid(court);
    let span = |ring: &[P2], d: P2| {
        ring.iter()
            .map(|p| (p[0] - mid[0]) * d[0] + (p[1] - mid[1]) * d[1])
            .fold((f64::MAX, f64::MIN), |(x, y), v| (x.min(v), y.max(v)))
    };
    let u = [e, [-e[1], e[0]], [-e[0], -e[1]], [e[1], -e[0]]]
        .into_iter()
        .max_by(|x, y| {
            let room = |d: &P2| span(outer, *d).1 - span(court, *d).1;
            room(x).total_cmp(&room(y))
        })?;
    let v = [-u[1], u[0]];
    let at = |s: f64, t: f64| [mid[0] + u[0] * s + v[0] * t, mid[1] + u[1] * s + v[1] * t];
    let along = |p: P2| (p[0] - mid[0]) * u[0] + (p[1] - mid[1]) * u[1];
    let across = |p: P2| (p[0] - mid[0]) * v[0] + (p[1] - mid[1]) * v[1];
    let ((cs0, cs1), (ct0, ct1)) = (span(court, u), span(court, v));
    let ((os0, os1), (ot0, ot1)) = (span(outer, u), span(outer, v));
    // the arcade is as deep before the hall as on the court's other sides
    let deep = ((ct0 - ot0).min(ot1 - ct1)).min(cs0 - os0).clamp(3.5, 9.0);
    let s0 = cs1 + deep;
    let long = os1 - s0;
    if long < 20.0 {
        return None;
    }
    // how wide the hall is in its middle: Beyazıt's has a wing on either side before that
    let far = s0 + 0.65 * long;
    let (mut ot0, mut ot1) = (ot0, ot1);
    for i in 0..outer.len() {
        let (a, b) = (outer[i], outer[(i + 1) % outer.len()]);
        let (x, y) = (along(a) - far, along(b) - far);
        if (x < 0.0) != (y < 0.0) {
            let t = across(a) + (across(b) - across(a)) * x / (x - y);
            if t < 0.0 {
                ot0 = ot0.max(t);
            } else {
                ot1 = ot1.min(t);
            }
        }
    }
    let wide = ot1 - ot0;
    if long < 0.5 * wide || wide < 20.0 {
        return None;
    }
    let (c, r) = dome.or(loose).unwrap_or((
        at(s0 + long / 2.0, (ot0 + ot1) / 2.0),
        0.24 * long.min(wide),
    ));
    let (cs, ct) = (along(c), across(c));
    // the dome stands in the hall, with room for what carries it
    let room = (cs - s0).min(os1 - cs).min(ct - ot0).min(ot1 - ct);
    if r < 5.0 || room < 1.1 * r {
        return None;
    }
    let top = top
        .filter(|h| (2.2 * r..8.0 * r).contains(h))
        .unwrap_or(2.0 * r * 1.45);
    let hall = 0.30 * top;
    let (step, block) = (0.46 * top, 0.64 * top);
    let springs = top - r.min(0.30 * top);

    let mut out = Vec::new();
    // the court's arcade and the row of domes on it
    let arcade = (0.19 * top).clamp(6.0, 11.0);
    let mut low = part(cut(outer, &|p| s0 - along(p)), 0.0, arcade, None);
    low.holes.extend(open.iter().cloned());
    out.push(low);
    let mut row = |from: P2, to: P2, deep: f64, z: f64, ends: bool| {
        let l = (to[0] - from[0]).hypot(to[1] - from[1]);
        let n = (l / (1.02 * deep)).floor() as usize;
        if n == 0 {
            return;
        }
        let r = 0.42 * deep;
        for k in 0..=n {
            if !ends && (k == 0 || k == n) {
                continue;
            }
            let f = k as f64 / n as f64;
            let p = [
                from[0] + (to[0] - from[0]) * f,
                from[1] + (to[1] - from[1]) * f,
            ];
            let clear = |ring: &[P2]| roof::dist_to_ring(ring, p) >= 0.95 * r;
            if roof::contains(outer, p) && !roof::contains(court, p) && clear(outer) && clear(court)
            {
                out.push(part(
                    circle(p, r, 12),
                    z,
                    z + 0.4 + 0.75 * r,
                    Some(0.75 * r),
                ));
            }
        }
    };
    let h = deep / 2.0;
    let (sa, sb, ta, tb) = (cs0 - h, cs1 + h, ct0 - h, ct1 + h);
    row(at(sa, ta), at(sa, tb), deep, arcade, true);
    row(at(sb, ta), at(sb, tb), deep, arcade, true);
    row(at(sa, ta), at(sb, ta), deep, arcade, false);
    row(at(sa, tb), at(sb, tb), deep, arcade, false);

    // the hall: its full width, then a step in, then the block under the dome
    let rect =
        |s: (f64, f64), t: (f64, f64)| vec![at(s.0, t.0), at(s.1, t.0), at(s.1, t.1), at(s.0, t.1)];
    out.push(part(cut(outer, &|p| along(p) - s0), 0.0, hall, None));
    let reach = |r: f64| {
        (
            r.min(cs - s0 - 0.8).min(os1 - cs - 0.8),
            r.min(ct - ot0 - 0.8).min(ot1 - ct - 0.8),
        )
    };
    // (the step runs further along the hall than across it: room for the half domes)
    let (ss, st) = (reach(1.75 * r).0, reach(1.12 * r).1);
    out.push(part(
        rect((cs - ss, cs + ss), (ct - st, ct + st)),
        hall,
        step,
        None,
    ));
    let q = 1.04 * r;
    out.push(part(
        rect((cs - q, cs + q), (ct - q, ct + q)),
        step,
        block,
        None,
    ));
    // half domes before and behind: whole ones, their inner halves within the block
    let half = (ss - 0.25 * r - 0.5).min(0.9 * r).min(st - 0.5);
    if half > 0.55 * r {
        for way in [-1.0, 1.0] {
            let p = at(cs + way * (ss - half - 0.4), ct);
            let rise = (block - step - 0.8).min(half);
            out.push(part(
                circle(p, half, 20),
                step,
                step + 0.4 + rise,
                Some(rise),
            ));
        }
    }
    // weight turrets on the block's corners, over the step
    let w = 0.12 * r;
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let p = at(cs + x * (q - 0.2 * w), ct + y * (q - 0.2 * w));
        out.push(part(
            circle(p, w, 8),
            step,
            springs + 1.3 * w,
            Some(1.3 * w),
        ));
        // and a dome in each corner of the hall
        let (ds, dt) = (
            if x < 0.0 { cs - s0 } else { os1 - cs },
            if y < 0.0 { ct - ot0 } else { ot1 - ct },
        );
        let aisle = dt - st;
        let k = (0.42 * aisle).min(0.4 * r);
        if k > 1.5 {
            for f in [0.2, 0.55, 0.9] {
                let p = at(cs + x * f * (ds - aisle / 2.0), ct + y * (st + aisle / 2.0));
                if roof::contains(outer, p) && roof::dist_to_ring(outer, p) > k {
                    out.push(part(
                        circle(p, k, 14),
                        hall,
                        hall + 0.6 + 0.8 * k,
                        Some(0.8 * k),
                    ));
                }
            }
        }
    }
    if dome.is_none() {
        let mut d = part(circle(c, r, 28), block, top, Some(top - springs));
        d.tags.insert("building:part".into(), "dome".into());
        out.push(d);
    }
    for p in &mut out {
        if mesh::signed_area(&p.outer) < 0.0 {
            p.outer.reverse();
        }
    }
    out.retain(|p| p.outer.len() > 2 && mesh::signed_area(&p.outer) > 1.0);
    Some(Plan {
        pieces: out,
        dome: [block, springs, top],
        corners: [ot0 + SHAFT + 0.3, ot1 - SHAFT - 0.3].map(|t| at(s0 + SHAFT + 0.3, t)),
    })
}

pub const MANY: &str = "domes in rows on old great mosques, guessed (--no-guessed-mosques)";

/// No dome in Turkey is wider than some 32 m (Selimiye's is 31): the most a guessed one gets.
pub const WIDEST: f64 = 16.0;

/// Whether the map says this is a great mosque of the first Ottoman century, before one dome
/// could span the hall: by its date, or by the names such mosques go by. The kind stands in the
/// lands the Ottomans held then, west of 33 degrees; the older great mosques further east
/// (Erzurum, Sivas) have flat roofs.
pub fn early(t: &Tags, lon: f64) -> bool {
    if lon > 33.0 {
        return false;
    }
    let year = t
        .get("start_date")
        .and_then(|d| d.get(..4)?.parse::<i32>().ok());
    if let Some(y) = year {
        return (1300..1500).contains(&y);
    }
    let name = t.get("name").map(|n| n.to_lowercase()).unwrap_or_default();
    [
        "ulu cami",
        "ulucami",
        "eski cami",
        "cami-i kebir",
        "camii kebir",
    ]
    .iter()
    .any(|k| name.starts_with(k) || name.contains(&format!(" {k}")))
}

/// Equal domes in rows over the plain block `outer`, one to each bay of some 15 m: middle and
/// radius. Bursa's Ulu Cami has five by four. Empty where the block is too small or no
/// rectangle.
pub fn many(outer: &[P2]) -> Vec<(P2, f64)> {
    const BAY: f64 = 15.0;
    let area = mesh::signed_area(outer).abs();
    let Some((a, b)) = (0..outer.len())
        .map(|i| (outer[i], outer[(i + 1) % outer.len()]))
        .max_by(|x, y| {
            let l = |s: &(P2, P2)| (s.1[0] - s.0[0]).hypot(s.1[1] - s.0[1]);
            l(x).total_cmp(&l(y))
        })
    else {
        return Vec::new();
    };
    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in outer {
        let d = [p[0] - a[0], p[1] - a[1]];
        let q = [d[0] * u[0] + d[1] * u[1], d[1] * u[0] - d[0] * u[1]];
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    let size = [hi[0] - lo[0], hi[1] - lo[1]];
    let n = size.map(|s| (s / BAY).round() as usize);
    if area < LEAST || area < 0.88 * size[0] * size[1] || n[0] < 2 || n[1] < 2 {
        return Vec::new();
    }
    let bay = [size[0] / n[0] as f64, size[1] / n[1] as f64];
    let r = 0.40 * bay[0].min(bay[1]);
    (0..n[0] * n[1])
        .map(|k| {
            let s = lo[0] + ((k % n[0]) as f64 + 0.5) * bay[0];
            let t = lo[1] + ((k / n[0]) as f64 + 0.5) * bay[1];
            [a[0] + u[0] * s - u[1] * t, a[1] + u[1] * s + u[0] * t]
        })
        .filter(|p| roof::contains(outer, *p) && roof::dist_to_ring(outer, *p) > r)
        .map(|p| (p, r))
        .collect()
}

/// The corners of a mosque's entrance front, for a pair of minarets: the two farthest from
/// Mecca, as the prayer wall is on that side.
pub fn front(outer: &[P2], lat: f64, lon: f64) -> Option<[P2; 2]> {
    let (dy, dx) = (
        21.4225 - lat,
        (39.8262 - lon) * ((lat + 21.4225) / 2.0).to_radians().cos(),
    );
    let mut v = outer.to_vec();
    v.sort_by(|p, q| (p[0] * dx + p[1] * dy).total_cmp(&(q[0] * dx + q[1] * dy)));
    let a = *v.first()?;
    // (a corner of its own, not a second node at the first)
    let b = v[1..]
        .iter()
        .find(|p| (p[0] - a[0]).hypot(p[1] - a[1]) > 15.0)?;
    let c = roof::centroid(outer);
    Some([a, *b].map(|p| {
        let l = (c[0] - p[0]).hypot(c[1] - p[1]).max(1e-9);
        let k = 1.5 * SHAFT / l;
        [p[0] + (c[0] - p[0]) * k, p[1] + (c[1] - p[1]) * k]
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    }

    #[test]
    fn a_great_mosque_climbs_from_its_court_to_its_dome() {
        // the court to the west, the hall of 60 x 60 m to the east
        let outer = rect(0.0, 0.0, 110.0, 60.0);
        let mut court = rect(8.0, 10.0, 42.0, 50.0);
        court.reverse();
        let p = plan(
            &outer,
            &court,
            std::slice::from_ref(&court),
            Some(([80.0, 30.0], 14.0)),
            None,
            Some(50.0),
        )
        .unwrap();
        let top = |q: P2| {
            p.pieces
                .iter()
                .filter(|k| {
                    roof::contains(&k.outer, q) && !k.holes.iter().any(|h| roof::contains(h, q))
                })
                .map(|k| k.tags["height"].parse::<f64>().unwrap())
                .fold(0.0, f64::max)
        };
        // the open court, its arcade, the hall's edge, the block under the dome
        assert_eq!(top([25.0, 30.0]), 0.0);
        let (arcade, edge, block) = (top([1.0, 1.0]), top([108.0, 1.0]), top([80.0, 30.0]));
        assert!(0.0 < arcade && arcade < edge && edge < block && block < 50.0);
        assert!((p.dome[0] - block).abs() < 0.02 && p.dome[2] == 50.0);
        let domes = |z: f64| {
            p.pieces
                .iter()
                .filter(|k| k.tags["roof:shape"] == "dome")
                .filter(|k| (k.tags["min_height"].parse::<f64>().unwrap() - z).abs() < 0.02)
                .count()
        };
        assert!(domes(arcade) > 12, "{}", domes(arcade));
        assert!(domes(edge) >= 8);
        // nothing sticks out of the walls
        for q in p.pieces.iter().flat_map(|k| &k.outer) {
            let out = (q[0].clamp(0.0, 110.0) - q[0]).hypot(q[1].clamp(0.0, 60.0) - q[1]);
            assert!(out < 1e-6, "{q:?}");
        }
        // with no dome in the map one is added, over the hall's middle
        let own = plan(
            &outer,
            &court,
            std::slice::from_ref(&court),
            None,
            None,
            None,
        )
        .unwrap();
        assert!(own.pieces.iter().any(|k| k.tags["building:part"] == "dome"));
    }

    #[test]
    fn other_shapes_are_left_alone() {
        let outer = rect(0.0, 0.0, 60.0, 60.0);
        // a court in the middle of four equal wings is no such plan; nor is a small mosque
        assert!(plan(&outer, &rect(15.0, 15.0, 45.0, 45.0), &[], None, None, None).is_none());
        assert!(plan(
            &rect(0.0, 0.0, 40.0, 25.0),
            &rect(4.0, 4.0, 14.0, 21.0),
            &[],
            None,
            None,
            None
        )
        .is_none());
    }

    #[test]
    fn an_early_great_mosque_has_its_domes_in_rows() {
        // Bursa's outline, 70 x 61 m
        let d = many(&rect(0.0, 0.0, 70.0, 61.0));
        assert_eq!(d.len(), 20);
        for (i, (p, r)) in d.iter().enumerate() {
            assert!(p[0] - r > 0.0 && p[0] + r < 70.0 && p[1] - r > 0.0 && p[1] + r < 61.0);
            assert!(d[..i]
                .iter()
                .all(|(q, _)| (p[0] - q[0]).hypot(p[1] - q[1]) > 2.0 * r));
        }
        // its minarets on the north side, away from Mecca
        let f = front(&rect(0.0, 0.0, 70.0, 61.0), 40.18, 29.06).unwrap();
        assert!(f.iter().all(|p| p[1] > 55.0) && (f[0][0] - f[1][0]).abs() > 55.0);
        // a hall one dome spans, and a block that is no rectangle
        assert!(many(&rect(0.0, 0.0, 30.0, 30.0)).is_empty());
        let l = [
            [0.0, 0.0],
            [80.0, 0.0],
            [80.0, 30.0],
            [40.0, 30.0],
            [40.0, 80.0],
            [0.0, 80.0],
        ];
        assert!(many(&l).is_empty());
        let t = |v: &[(&str, &str)]| -> Tags {
            v.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        assert!(early(&t(&[("name", "Ulu Cami")]), 29.06));
        assert!(!early(&t(&[("name", "Ulu Cami")]), 41.28));
        assert!(!early(
            &t(&[("name", "Ulu Cami"), ("start_date", "1987")]),
            29.0
        ));
        assert!(!early(&t(&[("name", "Mevlana Camii")]), 29.0));
    }

    #[test]
    fn a_court_in_two_pieces_is_one() {
        let j = joined(&rect(0.0, 0.0, 10.0, 20.0), &rect(10.5, 0.0, 20.0, 20.0)).unwrap();
        assert!((mesh::signed_area(&j) + 400.0).abs() < 1e-6);
        assert!(joined(&rect(0.0, 0.0, 10.0, 20.0), &rect(40.0, 0.0, 50.0, 20.0)).is_none());
    }
}
