// SPDX-License-Identifier: MIT OR Apache-2.0
//! Enterable ground floors: door openings cut through the outer walls, inner wall linings,
//! floor and ceiling, and rooms split off by partition walls with doorways (a binary space
//! partition, so every room can be reached). Four-sided footprints only for now.

use crate::facade::Rng;
use crate::mesh::{normal, Mesh};
use crate::roof::{offset_ring, P2};

#[derive(Debug, Clone)]
pub struct Room {
    pub poly: Vec<P2>,
    pub kind: String,
    pub floor_z: f64,
    pub way: i64,
}

#[derive(Default)]
pub struct Interior {
    pub walls: Mesh,
    /// Shop fittings: counters, shelves, tables, chairs, ovens...
    pub furniture: Mesh,
    /// Glass in the fittings (display tops, mirrors).
    pub glass: Mesh,
    pub floor: Mesh,
    pub ceiling: Mesh,
    pub rooms: Vec<Room>,
    /// Floors fitted out (1 = ground floor only).
    pub floors: usize,
}

type V3 = [f64; 3];

fn f(p: V3) -> [f32; 3] {
    [p[0] as f32, p[1] as f32, p[2] as f32]
}

fn face(m: &mut Mesh, q: [V3; 4], want: V3) {
    let n = normal(f(q[0]), f(q[1]), f(q[2]));
    if (n[0] as f64) * want[0] + (n[1] as f64) * want[1] + (n[2] as f64) * want[2] >= 0.0 {
        m.quad(f(q[0]), f(q[1]), f(q[2]), f(q[3]));
    } else {
        m.quad(f(q[3]), f(q[2]), f(q[1]), f(q[0]));
    }
}

fn lerp(a: P2, b: P2, t: f64) -> P2 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn dist(a: P2, b: P2) -> f64 {
    ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt()
}

/// A vertical wall face along a→b from z0 to z1, facing `n`, with openings (s0, s1, top)
/// measured along the wall from a.
fn wall_with_openings(
    m: &mut Mesh,
    a: P2,
    b: P2,
    z0: f64,
    z1: f64,
    n: P2,
    open: &[(f64, f64, f64)],
) {
    let l = dist(a, b);
    let mut cuts: Vec<(f64, f64, f64)> = open
        .iter()
        .map(|&(s0, s1, t)| (s0.max(0.0), s1.min(l), t.min(z1)))
        .filter(|o| o.1 > o.0)
        .collect();
    cuts.sort_by(|x, y| x.0.total_cmp(&y.0));
    let p = |s: f64, z: f64| {
        let q = lerp(a, b, s / l.max(1e-9));
        [q[0], q[1], z]
    };
    let want = [n[0], n[1], 0.0];
    let mut s = 0.0;
    for (s0, s1, top) in cuts {
        if s0 > s + 1e-6 {
            face(m, [p(s, z0), p(s0, z0), p(s0, z1), p(s, z1)], want);
        }
        if z1 > top + 1e-6 {
            face(m, [p(s0, top), p(s1, top), p(s1, z1), p(s0, z1)], want);
        }
        s = s1;
    }
    if l > s + 1e-6 {
        face(m, [p(s, z0), p(l, z0), p(l, z1), p(s, z1)], want);
    }
}

/// Replace the outer-wall quads that hold a door with the wall around the opening.
/// `doors`: (x, y, nx, ny, half width, height above z0).
pub fn cut_doors(walls: &Mesh, z0: f64, doors: &[[f64; 6]]) -> Mesh {
    let mut out = Mesh::default();
    let (pos, idx) = (&walls.positions, &walls.indices);
    let mut k = 0;
    while k < idx.len() {
        let b = idx[k];
        let is_quad = k + 6 <= idx.len() && idx[k..k + 6] == [b, b + 1, b + 2, b, b + 2, b + 3];
        if is_quad {
            let q: Vec<V3> = (0..4)
                .map(|i| {
                    let v = pos[(b + i) as usize];
                    [v[0] as f64, v[1] as f64, v[2] as f64]
                })
                .collect();
            // a wall quad from walls(): a@z0, b@z0, b@top, a@top
            let flat_bottom = (q[0][2] - z0).abs() < 0.05 && (q[1][2] - z0).abs() < 0.05;
            let (a2, b2) = ([q[0][0], q[0][1]], [q[1][0], q[1][1]]);
            let l = dist(a2, b2);
            let hits: Vec<(f64, f64, f64)> = if flat_bottom && l > 1.0 {
                doors
                    .iter()
                    .filter_map(|d| {
                        let u = [(b2[0] - a2[0]) / l, (b2[1] - a2[1]) / l];
                        let s = (d[0] - a2[0]) * u[0] + (d[1] - a2[1]) * u[1];
                        let off = ((d[0] - a2[0]) * u[1] - (d[1] - a2[1]) * u[0]).abs();
                        (off < 0.1 && s > d[4] + 0.05 && s < l - d[4] - 0.05).then_some((
                            s - d[4],
                            s + d[4],
                            z0 + d[5],
                        ))
                    })
                    .collect()
            } else {
                Vec::new()
            };
            if hits.is_empty() {
                out.quad(
                    pos[b as usize],
                    pos[b as usize + 1],
                    pos[b as usize + 2],
                    pos[b as usize + 3],
                );
            } else {
                let top = q[2][2].min(q[3][2]);
                let n = [(b2[1] - a2[1]) / l, -(b2[0] - a2[0]) / l];
                wall_with_openings(&mut out, a2, b2, z0, top, n, &hits);
                // a sloping top above `top` (terrain or gable) stays as a sliver
                if (q[2][2] - top).abs() > 1e-3 || (q[3][2] - top).abs() > 1e-3 {
                    out.quad(
                        f([a2[0], a2[1], top]),
                        f([b2[0], b2[1], top]),
                        pos[b as usize + 2],
                        pos[b as usize + 3],
                    );
                }
            }
            k += 6;
        } else {
            out.tri(
                pos[idx[k] as usize],
                pos[idx[k + 1] as usize],
                pos[idx[k + 2] as usize],
            );
            k += 3;
        }
    }
    out
}

/// A thin wall box from a to b with one doorway (0.9 m wide) at a random place.
#[allow(clippy::too_many_arguments)]
fn partition(m: &mut Mesh, a: P2, b: P2, z0: f64, z1: f64, rng: &mut Rng, doors: &mut Vec<P2>) {
    let l = dist(a, b);
    if l < 1.2 {
        return;
    }
    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    let n = [u[1], -u[0]];
    let t = 0.06;
    let door = if l > 2.2 {
        let s = 0.5 + 0.45 + rng.unit() * (l - 1.9);
        vec![(s - 0.45, s + 0.45, z0 + 2.1)]
    } else {
        vec![(0.15, l - 0.15, z0 + 2.1)]
    };
    for &(s0, s1, _) in &door {
        doors.push(lerp(a, b, (s0 + s1) / 2.0 / l));
    }
    let off = |p: P2, d: f64| [p[0] + n[0] * d, p[1] + n[1] * d];
    wall_with_openings(m, off(a, t), off(b, t), z0, z1, n, &door);
    wall_with_openings(m, off(a, -t), off(b, -t), z0, z1, [-n[0], -n[1]], &door);
    for &(s0, s1, top) in &door {
        // the doorway's head and jambs
        let (p0, p1) = (lerp(a, b, s0 / l), lerp(a, b, s1 / l));
        face(
            m,
            [
                [off(p0, t)[0], off(p0, t)[1], top],
                [off(p1, t)[0], off(p1, t)[1], top],
                [off(p1, -t)[0], off(p1, -t)[1], top],
                [off(p0, -t)[0], off(p0, -t)[1], top],
            ],
            [0.0, 0.0, -1.0],
        );
        for (p, dir) in [(p0, 1.0), (p1, -1.0)] {
            face(
                m,
                [
                    [off(p, t)[0], off(p, t)[1], z0],
                    [off(p, -t)[0], off(p, -t)[1], z0],
                    [off(p, -t)[0], off(p, -t)[1], top],
                    [off(p, t)[0], off(p, t)[1], top],
                ],
                [u[0] * dir, u[1] * dir, 0.0],
            );
        }
    }
}

fn quad_area(q: &[P2; 4]) -> f64 {
    0.5 * (0..4)
        .map(|i| q[i][0] * q[(i + 1) % 4][1] - q[(i + 1) % 4][0] * q[i][1])
        .sum::<f64>()
        .abs()
}

#[allow(clippy::too_many_arguments)]
fn split(
    q: [P2; 4],
    z0: f64,
    z1: f64,
    rng: &mut Rng,
    m: &mut Mesh,
    leaves: &mut Vec<[P2; 4]>,
    doors: &mut Vec<P2>,
) {
    let d01 = (dist(q[0], q[1]) + dist(q[3], q[2])) / 2.0;
    let d12 = (dist(q[1], q[2]) + dist(q[0], q[3])) / 2.0;
    let big = d01.max(d12);
    if big < 7.0 || quad_area(&q) < 28.0 || leaves.len() >= 14 {
        leaves.push(q);
        return;
    }
    let t = 0.4 + rng.unit() * 0.2;
    if d01 >= d12 {
        // cut across edge 0-1 (and its opposite 3-2)
        let (a, b) = (lerp(q[0], q[1], t), lerp(q[3], q[2], t));
        partition(m, a, b, z0, z1, rng, doors);
        split([q[0], a, b, q[3]], z0, z1, rng, m, leaves, doors);
        split([a, q[1], q[2], b], z0, z1, rng, m, leaves, doors);
    } else {
        let (a, b) = (lerp(q[1], q[2], t), lerp(q[0], q[3], t));
        partition(m, a, b, z0, z1, rng, doors);
        split([q[0], q[1], a, b], z0, z1, rng, m, leaves, doors);
        split([b, a, q[2], q[3]], z0, z1, rng, m, leaves, doors);
    }
}

/// Names for the rooms of a building in this style, largest room first.
fn room_names(style: &str) -> (&'static str, &'static [&'static str], &'static str) {
    match style {
        "shop_apartment" | "commercial" => ("shop floor", &["storage", "office"], "toilet"),
        "industrial" => ("workshop", &["storage", "office"], "toilet"),
        "office" => ("open office", &["office", "meeting room"], "toilet"),
        "public" | "government" => ("office", &["office", "meeting room", "archive"], "toilet"),
        "school" => ("classroom", &["classroom", "teachers' room"], "toilet"),
        "hospital" => ("ward", &["exam room", "ward"], "toilet"),
        "hotel" => ("guest room", &["guest room"], "bathroom"),
        "mosque" | "church" | "kulliye" => ("prayer hall", &["room"], "room"),
        _ => (
            "living room",
            &["kitchen", "bedroom", "bedroom", "hall"],
            "bathroom",
        ),
    }
}

fn box_faces(m: &mut Mesh, c: [V3; 4], z0: f64, z1: f64) {
    // a block standing on the quad c (corners at height z0), top at z1
    let top = |p: V3| [p[0], p[1], z1];
    let bot = |p: V3| [p[0], p[1], z0];
    face(
        m,
        [top(c[0]), top(c[1]), top(c[2]), top(c[3])],
        [0.0, 0.0, 1.0],
    );
    for i in 0..4 {
        let (a, b) = (c[i], c[(i + 1) % 4]);
        let mid = [
            (a[0] + b[0]) / 2.0 - (c[0][0] + c[2][0]) / 2.0,
            (a[1] + b[1]) / 2.0 - (c[0][1] + c[2][1]) / 2.0,
            0.0,
        ];
        face(m, [bot(a), bot(b), top(b), top(a)], mid);
    }
}

/// What kind of shop a map tag value describes (OSM `shop`, `amenity`, `craft` values),
/// as one of the fitting layouts below. None when it is not a shop.
pub fn shop_kind(v: &str) -> Option<&'static str> {
    Some(match v {
        "supermarket" | "convenience" | "greengrocer" | "general" | "kiosk" | "deli"
        | "grocery" | "variety_store" | "beverages" | "alcohol" | "tobacco" | "spices" | "nuts"
        | "tea" | "coffee" => "grocery",
        "bakery" | "pastry" | "confectionery" | "chocolate" => "bakery",
        "cafe" | "ice_cream" | "internet_cafe" => "cafe",
        "restaurant" | "fast_food" | "food_court" | "pub" | "bar" | "kebab" | "biergarten" => {
            "restaurant"
        }
        "butcher" | "seafood" | "cheese" | "dairy" => "butcher",
        "pharmacy" | "chemist" | "medical_supply" | "optician" | "cosmetics" | "perfumery"
        | "herbalist" => "pharmacy",
        "clothes" | "shoes" | "boutique" | "fashion" | "tailor" | "bag" | "jewelry" | "fabric"
        | "watches" | "leather" | "baby_goods" | "sports" | "toys" | "gift" | "books"
        | "stationery" | "florist" => "clothes",
        "hardware" | "doityourself" | "paint" | "trade" | "tools" | "car_parts"
        | "building_materials" | "electrical" | "plumber" | "locksmith" | "car_repair"
        | "bicycle" | "furniture" | "glaziery" => "hardware",
        "hairdresser" | "beauty" | "barber" | "massage" | "tattoo" | "nail_salon" => "barber",
        "electronics" | "mobile_phone" | "computer" | "hifi" | "appliance"
        | "telecommunication" | "camera" => "electronics",
        "bank" | "travel_agency" | "estate_agent" | "insurance" | "money_lender"
        | "bureau_de_change" | "lottery" | "copyshop" | "post_office" | "dry_cleaning"
        | "laundry" => "office",
        _ => return None,
    })
}

/// A shop kind chosen for a shop whose trade is not known (deterministic per building).
pub fn any_shop(seed: u64) -> &'static str {
    const POOL: [&str; 17] = [
        "grocery",
        "grocery",
        "grocery",
        "bakery",
        "bakery",
        "cafe",
        "cafe",
        "restaurant",
        "restaurant",
        "barber",
        "barber",
        "clothes",
        "clothes",
        "pharmacy",
        "electronics",
        "hardware",
        "butcher",
    ];
    POOL[(seed % POOL.len() as u64) as usize]
}

/// Loot found in a shop of this kind.
pub fn shop_loot(kind: &str) -> &'static str {
    match kind {
        "grocery" | "bakery" | "cafe" | "restaurant" | "butcher" => "food",
        "pharmacy" => "medicine",
        "clothes" => "clothing",
        "hardware" => "tools",
        "barber" => "toiletries",
        "electronics" => "electronics",
        _ => "valuables",
    }
}

type Put<'a> = dyn FnMut(&mut Mesh, f64, f64, f64, f64, f64, f64) + 'a;

/// Furnish a shop room. `r` is the room quad; `entry` the shop's door point (the edge of the
/// room nearest to it is the front). Fittings are boxes laid out in the room's own frame:
/// s across the front, t from the front to the back.
fn fit_shop(it: &mut Interior, r: [P2; 4], entry: P2, z: f64, kind: &str, rng: &mut Rng) {
    // the front edge: nearest to the entry
    let k = (0..4)
        .min_by(|&i, &j| {
            let m = |e: usize| {
                let c = lerp(r[e], r[(e + 1) % 4], 0.5);
                dist(c, entry)
            };
            m(i).total_cmp(&m(j))
        })
        .unwrap_or(0);
    let q = [r[k], r[(k + 1) % 4], r[(k + 2) % 4], r[(k + 3) % 4]];
    let w = (dist(q[0], q[1]) + dist(q[3], q[2])) / 2.0;
    let d = (dist(q[1], q[2]) + dist(q[0], q[3])) / 2.0;
    if w < 3.0 || d < 3.0 {
        return;
    }
    let at = |s: f64, t: f64| -> V3 {
        let (u, v) = ((s / w).clamp(0.0, 1.0), (t / d).clamp(0.0, 1.0));
        let p = lerp(lerp(q[0], q[1], u), lerp(q[3], q[2], u), v);
        [p[0], p[1], z]
    };
    let mut put = |m: &mut Mesh, s0: f64, s1: f64, t0: f64, t1: f64, h0: f64, h1: f64| {
        let (s0, s1) = (s0.max(0.15), s1.min(w - 0.15));
        let (t0, t1) = (t0.max(0.15), t1.min(d - 0.15));
        if s1 - s0 < 0.05 || t1 - t0 < 0.05 {
            return;
        }
        box_faces(
            m,
            [at(s0, t0), at(s1, t0), at(s1, t1), at(s0, t1)],
            z + h0,
            z + h1,
        );
    };
    // keep the way in clear: the middle of the front, 1.4 m deep
    let (gap0, gap1) = (w / 2.0 - 0.9, w / 2.0 + 0.9);
    let wall_shelves = |m: &mut Mesh, put: &mut Put, h: f64| {
        put(m, 0.0, w, d - 0.5, d, 0.0, h); // back wall
        put(m, 0.0, 0.5, 1.6, d - 0.5, 0.0, h); // side walls
        put(m, w - 0.5, w, 1.6, d - 0.5, 0.0, h);
    };
    let f = &mut it.furniture;
    match kind {
        "grocery" => {
            wall_shelves(f, &mut put, 1.8);
            let mut s = 1.3;
            while s + 0.6 < w - 1.2 {
                put(f, s, s + 0.6, 2.2, d - 1.4, 0.0, 1.5);
                s += 2.1;
            }
            put(f, 0.3, (gap0 - 0.2).max(1.4), 0.6, 1.2, 0.0, 1.0); // till
        }
        "bakery" | "butcher" => {
            let ct = (d * 0.4).clamp(1.8, 3.0);
            put(f, 0.4, w - 1.3, ct, ct + 0.7, 0.0, 1.0); // counter, open at one end
            put(&mut it.glass, 0.4, w - 1.3, ct, ct + 0.7, 1.0, 1.35); // display glass
            if kind == "bakery" {
                let mut s = 0.4;
                while s + 1.4 < w - 0.3 {
                    put(f, s, s + 1.4, d - 1.1, d - 0.1, 0.0, 1.8); // ovens
                    s += 1.8;
                }
            } else {
                put(f, w - 2.3, w - 0.2, d - 2.2, d - 0.1, 0.0, 2.3); // cold room
                put(f, 0.2, w - 2.6, d - 0.6, d - 0.1, 0.0, 0.9); // cutting bench
            }
        }
        "cafe" | "restaurant" => {
            put(f, 0.6, w - 0.6, d - 1.5, d - 0.8, 0.0, 1.05); // counter / kitchen pass
            put(f, 0.6, w - 0.6, d - 0.5, d - 0.1, 0.0, 1.9); // back shelves
            let (tw, td, seats) = if kind == "cafe" {
                (0.7, 0.7, 2)
            } else {
                (1.2, 0.8, 4)
            };
            let mut t = 1.8;
            while t + td < d - 2.2 {
                let mut s = 1.0;
                while s + tw < w - 0.8 {
                    put(f, s, s + tw, t, t + td, 0.0, 0.75); // table
                    let (cs, ct) = (s + tw / 2.0, t + td / 2.0);
                    put(f, cs - 0.22, cs + 0.22, t - 0.55, t - 0.1, 0.0, 0.45); // chairs
                    put(
                        f,
                        cs - 0.22,
                        cs + 0.22,
                        t + td + 0.1,
                        t + td + 0.55,
                        0.0,
                        0.45,
                    );
                    if seats == 4 {
                        put(f, s - 0.55, s - 0.1, ct - 0.22, ct + 0.22, 0.0, 0.45);
                        put(
                            f,
                            s + tw + 0.1,
                            s + tw + 0.55,
                            ct - 0.22,
                            ct + 0.22,
                            0.0,
                            0.45,
                        );
                    }
                    s += tw + 1.6;
                }
                t += td + 1.4;
            }
        }
        "pharmacy" => {
            wall_shelves(f, &mut put, 2.2);
            let ct = (d * 0.55).clamp(2.0, (d - 1.4).max(2.0));
            put(f, 0.6, w - 0.6, ct, ct + 0.6, 0.0, 1.0);
        }
        "clothes" => {
            wall_shelves(f, &mut put, 2.0);
            let mut s = 1.4;
            while s + 0.1 < w - 1.4 {
                put(f, s, s + 0.08, 2.2, (d - 1.6).max(2.6), 1.3, 1.4); // rail
                put(f, s - 0.02, s + 0.1, 2.2, 2.3, 0.0, 1.4); // its posts
                put(
                    f,
                    s - 0.02,
                    s + 0.1,
                    (d - 1.7).max(2.5),
                    (d - 1.6).max(2.6),
                    0.0,
                    1.4,
                );
                s += 1.6;
            }
            put(f, w - 1.6, w - 0.3, d - 1.6, d - 0.3, 0.0, 2.1); // fitting room
            put(f, 0.3, (gap0 - 0.2).max(1.4), 0.6, 1.2, 0.0, 1.0); // till
        }
        "hardware" => {
            wall_shelves(f, &mut put, 2.4);
            let mut s = 1.4;
            while s + 0.8 < w - 1.2 {
                put(f, s, s + 0.8, 2.4, d - 1.4, 0.0, 2.2);
                s += 2.4;
            }
            put(f, gap1 + 0.2, (w - 0.3).max(gap1 + 1.0), 0.6, 1.3, 0.0, 1.0);
        }
        "barber" => {
            put(&mut it.glass, 0.15, 0.22, 1.8, d - 0.8, 1.0, 2.0); // mirror wall
            let mut t = 2.0;
            while t + 0.7 < d - 1.0 {
                put(f, 0.2, 0.6, t, t + 0.7, 0.0, 0.85); // basin shelf
                put(f, 0.9, 1.5, t + 0.05, t + 0.65, 0.0, 1.0); // chair
                t += 1.6;
            }
            put(f, w - 0.7, w - 0.2, 1.8, (d - 1.0).max(2.4), 0.0, 0.45); // waiting bench
            put(f, gap1 + 0.2, (w - 0.3).max(gap1 + 1.0), 0.6, 1.2, 0.0, 1.0); // desk
        }
        "electronics" => {
            wall_shelves(f, &mut put, 2.0);
            let mut t = 2.2;
            while t + 0.8 < d - 1.2 {
                put(f, w / 2.0 - 0.9, w / 2.0 + 0.9, t, t + 0.8, 0.0, 0.9);
                put(
                    &mut it.glass,
                    w / 2.0 - 0.9,
                    w / 2.0 + 0.9,
                    t,
                    t + 0.8,
                    0.9,
                    0.95,
                );
                t += 2.0;
            }
            put(f, 0.4, w - 0.4, d - 1.6, d - 1.0, 0.0, 1.0);
        }
        "office" => {
            let ct = (d * 0.45).clamp(2.0, (d - 2.0).max(2.0));
            put(f, 0.5, w - 0.5, ct, ct + 0.7, 0.0, 1.1); // service counter
            put(&mut it.glass, 0.5, w - 0.5, ct, ct + 0.1, 1.1, 1.9);
            let mut s = 0.8;
            while s + 1.4 < w - 0.5 {
                put(f, s, s + 1.4, ct + 1.4, ct + 2.1, 0.0, 0.75); // desks behind
                s += 2.2;
            }
            put(f, 0.3, 0.8, 1.6, ct - 0.4, 0.0, 0.45); // waiting bench
        }
        _ => {
            wall_shelves(f, &mut put, 1.8);
            put(f, 0.3, (gap0 - 0.2).max(1.4), 0.6, 1.2, 0.0, 1.0);
        }
    }
    let _ = rng;
}

/// A piece of furniture: width along the wall, depth into the room, height, and whether it
/// stands against a wall (else in the middle of the room).
struct Piece {
    w: f64,
    d: f64,
    h: f64,
    wall: bool,
    glass: bool,
}

const fn p(w: f64, d: f64, h: f64, wall: bool) -> Piece {
    Piece {
        w,
        d,
        h,
        wall,
        glass: false,
    }
}

fn pieces_for(kind: &str, area: f64) -> Vec<Piece> {
    let many = |piece: fn() -> Piece, n: usize| (0..n).map(|_| piece()).collect::<Vec<_>>();
    match kind {
        "living room" => vec![
            p(2.0, 0.9, 0.8, true),
            p(1.6, 0.45, 0.6, true),
            p(1.0, 0.4, 1.9, true),
            p(0.9, 0.9, 0.8, true),
            p(1.0, 0.6, 0.45, false),
        ],
        "kitchen" => vec![
            p(2.4, 0.6, 0.9, true),
            p(0.7, 0.7, 1.8, true),
            p(0.6, 0.6, 0.9, true),
            p(1.2, 0.8, 0.75, false),
        ],
        "bedroom" => vec![
            p(1.6, 2.0, 0.5, true),
            p(1.8, 0.6, 2.1, true),
            p(0.45, 0.4, 0.5, true),
            p(1.0, 0.5, 0.75, true),
        ],
        "bathroom" => vec![
            p(1.7, 0.75, 0.55, true),
            p(0.6, 0.45, 0.85, true),
            p(0.4, 0.65, 0.4, true),
        ],
        "toilet" => vec![p(0.4, 0.65, 0.4, true), p(0.5, 0.4, 0.85, true)],
        "storage" => vec![
            p(2.0, 0.5, 2.0, true),
            p(2.0, 0.5, 2.0, true),
            p(1.2, 1.2, 1.0, false),
        ],
        "office" => {
            // desks along the walls, a filing cabinet, a visitor's chair
            let n = ((area / 8.0) as usize).clamp(1, 4);
            let mut v = many(|| p(1.4, 0.7, 0.75, true), n);
            v.push(p(1.0, 0.45, 1.9, true));
            v.push(p(0.5, 0.5, 0.45, true));
            v
        }
        "open office" => {
            let n = ((area / 7.0) as usize).clamp(1, 12);
            let mut v = many(|| p(1.4, 0.7, 0.75, false), n);
            v.push(p(1.0, 0.45, 1.9, true));
            v
        }
        "meeting room" => vec![p(2.4, 1.1, 0.75, false), p(1.2, 0.45, 0.9, true)],
        "classroom" => {
            let n = ((area / 3.5) as usize).clamp(2, 16);
            let mut v = vec![p(1.4, 0.7, 0.75, true)];
            v.extend(many(|| p(1.2, 0.5, 0.75, false), n));
            v
        }
        "ward" => many(
            || p(0.9, 2.0, 0.6, true),
            ((area / 8.0) as usize).clamp(1, 6),
        ),
        "hall" => vec![p(1.0, 0.35, 0.9, true)],
        "workshop" => {
            let mut v = many(|| p(2.0, 0.8, 0.9, true), 3);
            v.extend(many(
                || p(1.2, 1.0, 1.4, false),
                ((area / 30.0) as usize).clamp(1, 6),
            ));
            v
        }
        "lobby" | "reception" => vec![
            p(3.0, 0.8, 1.1, true),
            p(2.0, 0.6, 0.45, false),
            p(2.0, 0.6, 0.45, false),
            p(0.8, 0.8, 1.2, true),
        ],
        "security" => vec![
            p(1.6, 0.8, 1.1, true),
            p(1.0, 0.9, 2.0, false),
            p(0.4, 1.0, 1.0, false),
        ],
        "waiting room" => many(
            || p(2.0, 0.6, 0.45, false),
            ((area / 6.0) as usize).clamp(2, 8),
        ),
        "archive" => {
            let mut v = vec![p(3.0, 0.5, 2.2, true), p(3.0, 0.5, 2.2, true)];
            v.extend(many(
                || p(2.6, 0.6, 2.2, false),
                ((area / 7.0) as usize).clamp(1, 8),
            ));
            v
        }
        "minister's office" | "director's office" => vec![
            p(2.0, 0.45, 2.0, true),
            p(2.0, 0.45, 2.0, true),
            p(2.2, 0.9, 0.8, true),
            p(2.2, 1.0, 0.78, false),
            p(2.6, 1.2, 0.75, false),
        ],
        "secretariat" | "principal's office" => vec![
            p(1.6, 0.8, 0.75, true),
            p(1.6, 0.8, 0.75, true),
            p(1.0, 0.45, 1.9, true),
            p(1.6, 0.6, 0.45, true),
        ],
        "teachers' room" => vec![
            p(2.0, 0.5, 1.9, true),
            p(2.0, 0.5, 1.9, true),
            p(3.0, 1.2, 0.75, false),
        ],
        "exam room" => vec![
            p(0.8, 2.0, 0.7, true),
            p(1.2, 0.6, 0.75, true),
            p(0.8, 0.5, 1.8, true),
            p(0.5, 0.5, 0.45, true),
        ],
        "nurse station" => vec![
            p(3.0, 0.8, 1.1, true),
            p(1.0, 0.45, 1.9, true),
            p(1.6, 0.6, 0.45, false),
        ],
        "guest room" => vec![
            p(1.6, 1.8, 2.3, true),
            p(1.6, 2.0, 0.5, true),
            p(1.0, 0.6, 2.1, true),
            p(1.0, 0.5, 0.75, true),
        ],
        "lounge" => vec![
            p(2.0, 0.9, 0.8, true),
            p(2.0, 0.9, 0.8, true),
            p(0.8, 0.8, 0.45, false),
            p(0.8, 0.8, 0.45, false),
        ],
        "canteen" => {
            let mut v = vec![p(3.0, 0.7, 1.0, true)];
            v.extend(many(
                || p(1.6, 0.8, 0.75, false),
                ((area / 6.0) as usize).clamp(2, 10),
            ));
            v
        }
        _ => Vec::new(),
    }
}

/// Furnish a room: pieces against the walls first (longest wall first), then the rest in the
/// middle, keeping 1 m clear of every doorway and not overlapping each other.
fn fit_room(it: &mut Interior, r: &[P2], kind: &str, z: f64, doorways: &[P2], rng: &mut Rng) {
    if r.len() != 4 {
        return;
    }
    let area = 0.5
        * (0..4)
            .map(|i| r[i][0] * r[(i + 1) % 4][1] - r[(i + 1) % 4][0] * r[i][1])
            .sum::<f64>()
            .abs();
    let pieces = pieces_for(kind, area);
    if pieces.is_empty() {
        return;
    }
    let mut taken: Vec<[P2; 4]> = Vec::new();
    let clear = |c: &[P2; 4], taken: &[[P2; 4]]| -> bool {
        // distance from each doorway to the box itself (not its centre)
        let (w, h) = (dist(c[0], c[1]), dist(c[0], c[3]));
        let (u, v) = (
            [
                (c[1][0] - c[0][0]) / w.max(1e-9),
                (c[1][1] - c[0][1]) / w.max(1e-9),
            ],
            [
                (c[3][0] - c[0][0]) / h.max(1e-9),
                (c[3][1] - c[0][1]) / h.max(1e-9),
            ],
        );
        let gap = |d: &P2| {
            let (x, y) = (
                (d[0] - c[0][0]) * u[0] + (d[1] - c[0][1]) * u[1],
                (d[0] - c[0][0]) * v[0] + (d[1] - c[0][1]) * v[1],
            );
            let (dx, dy) = ((x - w).max(-x).max(0.0), (y - h).max(-y).max(0.0));
            (dx * dx + dy * dy).sqrt()
        };
        doorways.iter().all(|d| gap(d) > 0.9)
            && c.iter().all(|p| crate::roof::contains(r, *p))
            && taken.iter().all(|o| {
                let oc = [(o[0][0] + o[2][0]) / 2.0, (o[0][1] + o[2][1]) / 2.0];
                // separating axes of the two boxes
                let axes = [
                    [c[1][0] - c[0][0], c[1][1] - c[0][1]],
                    [c[3][0] - c[0][0], c[3][1] - c[0][1]],
                    [o[1][0] - o[0][0], o[1][1] - o[0][1]],
                    [o[3][0] - o[0][0], o[3][1] - o[0][1]],
                ];
                let _ = oc;
                axes.iter().any(|ax| {
                    let l = (ax[0] * ax[0] + ax[1] * ax[1]).sqrt().max(1e-9);
                    let pr = |b: &[P2; 4]| {
                        b.iter()
                            .map(|p| (p[0] * ax[0] + p[1] * ax[1]) / l)
                            .fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)))
                    };
                    let (a0, a1) = pr(c);
                    let (b0, b1) = pr(o);
                    a1 + 0.1 < b0 || b1 + 0.1 < a0
                })
            })
    };
    let mut walls: Vec<usize> = (0..4).collect();
    walls.sort_by(|&a, &b| dist(r[b], r[(b + 1) % 4]).total_cmp(&dist(r[a], r[(a + 1) % 4])));
    let mut middle = Vec::new();
    let mut cursor = [0.25f64; 4];
    for pc in pieces {
        if !pc.wall {
            middle.push(pc);
            continue;
        }
        let mut placed = false;
        for &wi in &walls {
            let (a, b) = (r[wi], r[(wi + 1) % 4]);
            let l = dist(a, b);
            let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            let n = [-u[1], u[0]]; // into the room (CCW)
            let mut s = cursor[wi];
            while s + pc.w <= l - 0.25 {
                let at = |s: f64, t: f64| [a[0] + u[0] * s + n[0] * t, a[1] + u[1] * s + n[1] * t];
                let c = [
                    at(s, 0.05),
                    at(s + pc.w, 0.05),
                    at(s + pc.w, 0.05 + pc.d),
                    at(s, 0.05 + pc.d),
                ];
                if clear(&c, &taken) {
                    let m = if pc.glass {
                        &mut it.glass
                    } else {
                        &mut it.furniture
                    };
                    box_faces(m, c.map(|p| [p[0], p[1], z]), z, z + pc.h);
                    taken.push(c);
                    cursor[wi] = s + pc.w + 0.3;
                    placed = true;
                    break;
                }
                s += 0.4;
            }
            if placed {
                break;
            }
        }
    }
    // the rest in rows across the middle of the room
    if !middle.is_empty() {
        let (a, b, d) = (r[walls[0]], r[(walls[0] + 1) % 4], r[(walls[0] + 3) % 4]);
        let (l, depth) = (dist(a, b), dist(a, d));
        let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let n = [-u[1], u[0]];
        let at = |s: f64, t: f64| [a[0] + u[0] * s + n[0] * t, a[1] + u[1] * s + n[1] * t];
        // a single big piece (meeting table, dining table, coffee table) goes in the middle
        let mut middle = middle;
        if let Some(pc) = middle.first() {
            let (w, d) = (pc.w.min(l - 1.2), pc.d.min(depth - 1.2));
            let (s0, t0) = ((l - w) / 2.0, (depth - d) / 2.0);
            let c = [
                at(s0, t0),
                at(s0 + w, t0),
                at(s0 + w, t0 + d),
                at(s0, t0 + d),
            ];
            if w > 0.3 && d > 0.3 && clear(&c, &taken) {
                box_faces(&mut it.furniture, c.map(|p| [p[0], p[1], z]), z, z + pc.h);
                taken.push(c);
                middle.remove(0);
            }
        }
        let mut t = 1.0 + rng.unit() * 0.2;
        let mut queue = middle.into_iter().peekable();
        while let Some(pc) = queue.peek() {
            if t + pc.d > depth - 0.6 {
                break;
            }
            let row_d = pc.d;
            let mut s = 1.0;
            while let Some(pc) = queue.peek() {
                let (w, d, h) = (pc.w, pc.d, pc.h);
                if s + w > l - 0.8 {
                    break;
                }
                let c = [at(s, t), at(s + w, t), at(s + w, t + d), at(s, t + d)];
                if clear(&c, &taken) {
                    box_faces(&mut it.furniture, c.map(|p| [p[0], p[1], z]), z, z + h);
                    taken.push(c);
                    queue.next();
                }
                s += w + 0.9;
            }
            t += row_d + 1.0;
        }
    }
}

fn flat(m: &mut Mesh, q: [P2; 4], z: f64, dir: f64) {
    face(
        m,
        [
            [q[0][0], q[0][1], z],
            [q[1][0], q[1][1], z],
            [q[2][0], q[2][1], z],
            [q[3][0], q[3][1], z],
        ],
        [0.0, 0.0, dir],
    );
}

/// The floors of a four-sided building: wall linings (door openings on the ground floor),
/// floors and ceilings, rooms split by partitions with doorways. Buildings of two or more
/// storeys that are deep enough get a stair hall from the entrance to the back wall, with a
/// straight flight per storey and the rooms on either side; others get the ground floor only.
/// `outer` CCW, `doors` as for `cut_doors`; at most `max_floors` floors are fitted out.
#[allow(clippy::too_many_arguments)]
pub fn floors(
    outer: &[P2],
    z0: f64,
    storey: f64,
    wall_top: f64,
    doors: &[[f64; 6]],
    style: &str,
    seed: u64,
    way: i64,
    max_floors: usize,
    shop: Option<&str>,
) -> Interior {
    let mut it = Interior::default();
    if outer.len() != 4 || doors.is_empty() {
        return it;
    }
    let inner = offset_ring(outer, -0.2);
    // turn the quad so that edge 0 is the wall with the (first) door
    let d0 = doors[0];
    let k0 = (0..4)
        .min_by(|&i, &j| {
            let off = |e: usize| {
                let (a, b) = (outer[e], outer[(e + 1) % 4]);
                let l = dist(a, b).max(1e-9);
                ((d0[0] - a[0]) * (b[1] - a[1]) - (d0[1] - a[1]) * (b[0] - a[0])).abs() / l
            };
            off(i).total_cmp(&off(j))
        })
        .unwrap_or(0);
    let q = [
        inner[k0],
        inner[(k0 + 1) % 4],
        inner[(k0 + 2) % 4],
        inner[(k0 + 3) % 4],
    ];
    let len_s = (dist(q[0], q[1]) + dist(q[3], q[2])) / 2.0;
    let len_t = (dist(q[1], q[2]) + dist(q[0], q[3])) / 2.0;
    // a point by metres along the door wall (s) and in from it (t)
    let at = |s: f64, t: f64| -> P2 {
        let (u, v) = ((s / len_s).clamp(0.0, 1.0), (t / len_t).clamp(0.0, 1.0));
        lerp(lerp(q[0], q[1], u), lerp(q[3], q[2], u), v)
    };
    let quad =
        |s0: f64, s1: f64, t0: f64, t1: f64| [at(s0, t0), at(s1, t0), at(s1, t1), at(s0, t1)];
    let sd = {
        let e = [q[1][0] - q[0][0], q[1][1] - q[0][1]];
        let l = dist(q[0], q[1]).max(1e-9);
        ((d0[0] - q[0][0]) * e[0] + (d0[1] - q[0][1]) * e[1]) / l * len_s / l
    };
    let storeys = (((wall_top - z0 + 0.3) / storey).floor() as usize).max(1);
    let rise = 0.18;
    let run = (storey / rise).ceil() * 0.28;
    let stairs = storeys >= 2 && len_t >= run + 3.2 && len_s >= 6.0 && max_floors >= 2;
    let n_floors = if stairs { storeys.min(max_floors) } else { 1 };
    // the stair hall: a 2.6 m strip behind the entrance, front wall to back wall
    // (a kiosk or a passage may be narrower than that)
    let c0 = (sd - 1.3).clamp(0.0, (len_s - 2.6).max(0.0));
    let c1 = (c0 + 2.6).min(len_s);
    let (ts, te) = (len_t - 1.1 - run, len_t - 1.1); // the flight, rising towards a landing at the back
    let (h0, h1) = (c0, c0 + 1.3); // its width in the strip
    let mut rng = Rng::new(seed ^ 0x1D0_0125);
    let single = matches!(style, "mosque" | "church" | "kulliye");
    for f in 0..n_floors {
        let zf = z0 + f as f64 * storey;
        // doorways on this floor (to keep furniture out of them): the entrance and the stairs
        let mut doorways: Vec<P2> = if f == 0 {
            doors.iter().map(|d| [d[0], d[1]]).collect()
        } else {
            Vec::new()
        };
        if stairs {
            doorways.push(at((c0 + c1) / 2.0, 0.5));
        }
        let top_floor = f + 1 == n_floors;
        let zc = if top_floor {
            (zf + storey).min(wall_top) - 0.15
        } else {
            zf + storey - 0.15
        };
        if zc - zf < 2.2 {
            break;
        }
        // linings, door openings on the ground floor
        for i in 0..4 {
            let (a, b) = (inner[i], inner[(i + 1) % 4]);
            let l = dist(a, b);
            if l < 0.5 {
                continue;
            }
            let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            let (oa, ob) = (outer[i], outer[(i + 1) % 4]);
            let ol = dist(oa, ob).max(1e-9);
            let ou = [(ob[0] - oa[0]) / ol, (ob[1] - oa[1]) / ol];
            let open: Vec<(f64, f64, f64)> = if f == 0 {
                doors
                    .iter()
                    .filter(|d| ((d[0] - oa[0]) * ou[1] - (d[1] - oa[1]) * ou[0]).abs() < 0.1)
                    .map(|d| {
                        let s = (d[0] - a[0]) * u[0] + (d[1] - a[1]) * u[1];
                        (s - d[4], s + d[4], z0 + d[5])
                    })
                    .collect()
            } else {
                Vec::new()
            };
            wall_with_openings(&mut it.walls, a, b, zf, zc, [-u[1], u[0]], &open);
            for &(s0, s1, top) in &open {
                let (p0, p1) = (lerp(a, b, s0 / l), lerp(a, b, s1 / l));
                let n = [u[1], -u[0]];
                let out = |p: P2| [p[0] + n[0] * 0.2, p[1] + n[1] * 0.2];
                face(
                    &mut it.walls,
                    [
                        [p0[0], p0[1], top],
                        [p1[0], p1[1], top],
                        [out(p1)[0], out(p1)[1], top],
                        [out(p0)[0], out(p0)[1], top],
                    ],
                    [0.0, 0.0, -1.0],
                );
                for (p, dir) in [(p0, 1.0), (p1, -1.0)] {
                    face(
                        &mut it.walls,
                        [
                            [p[0], p[1], zf],
                            [out(p)[0], out(p)[1], zf],
                            [out(p)[0], out(p)[1], top],
                            [p[0], p[1], top],
                        ],
                        [u[0] * dir, u[1] * dir, 0.0],
                    );
                }
            }
        }
        // floor (with the hole of the flight below) and ceiling (with the hole of this flight)
        let below = f > 0;
        let here = stairs && !top_floor;
        let pieces = |hole: bool| -> Vec<[P2; 4]> {
            if !hole {
                return vec![quad(0.0, len_s, 0.0, len_t)];
            }
            vec![
                quad(0.0, h0, 0.0, len_t),
                quad(h1, len_s, 0.0, len_t),
                quad(h0, h1, 0.0, ts),
                quad(h0, h1, te, len_t),
            ]
        };
        for pq in pieces(below) {
            flat(&mut it.floor, pq, zf + 0.08, 1.0);
        }
        for pq in pieces(here) {
            flat(&mut it.ceiling, pq, zc, -1.0);
        }
        if here {
            // a slab edge so the hole has a thickness, and the flight itself
            let steps = (storey / rise).ceil() as usize;
            let (tr, rz) = (run / steps as f64, storey / steps as f64);
            for k in 0..steps {
                let t = ts + k as f64 * tr;
                let c = quad(h0 + 0.05, h1 - 0.05, t, t + tr);
                box_faces(
                    &mut it.walls,
                    c.map(|p| [p[0], p[1], zf]),
                    zf,
                    zf + (k + 1) as f64 * rz,
                );
            }
            // a low wall along the open side of the flight
            partition_plain(
                &mut it.walls,
                at(h1, ts),
                at(h1, te),
                zf + storey * 0.2,
                zf + storey + 0.9,
            );
        }
        // rooms
        let first_room = it.rooms.len();
        let mut regions: Vec<([P2; 4], &str)> = Vec::new();
        if single && f == 0 {
            regions.push((quad(0.0, len_s, 0.0, len_t), "hall"));
        } else if stairs {
            if c0 >= 2.5 {
                partition(
                    &mut it.walls,
                    at(c0, 0.0),
                    at(c0, len_t),
                    zf,
                    zc,
                    &mut rng,
                    &mut doorways,
                );
                regions.push((quad(0.0, c0, 0.0, len_t), "side"));
            }
            if len_s - c1 >= 2.5 {
                partition(
                    &mut it.walls,
                    at(c1, len_t),
                    at(c1, 0.0),
                    zf,
                    zc,
                    &mut rng,
                    &mut doorways,
                );
                regions.push((quad(c1, len_s, 0.0, len_t), "side"));
            }
            let (a0, a1) = (
                if c0 >= 2.5 { c0 } else { 0.0 },
                if len_s - c1 >= 2.5 { c1 } else { len_s },
            );
            it.rooms.push(Room {
                poly: quad(a0, a1, 0.0, len_t).to_vec(),
                kind: "stairs".into(),
                floor_z: zf,
                way,
            });
        } else {
            regions.push((quad(0.0, len_s, 0.0, len_t), "side"));
        }
        let floor_style = if f > 0 && style == "shop_apartment" {
            "apartment"
        } else {
            style
        };
        for (r, what) in regions {
            if what == "hall" {
                it.rooms.push(Room {
                    poly: r.to_vec(),
                    kind: room_names(style).0.into(),
                    floor_z: zf,
                    way,
                });
                continue;
            }
            let mut leaves = Vec::new();
            split(
                r,
                zf,
                zc,
                &mut rng,
                &mut it.walls,
                &mut leaves,
                &mut doorways,
            );
            let mut order: Vec<usize> = (0..leaves.len()).collect();
            order.sort_by(|&a, &b| quad_area(&leaves[b]).total_cmp(&quad_area(&leaves[a])));
            let (first, middle, last) = room_names(floor_style);
            for (rank, &k) in order.iter().enumerate() {
                let shop_here = (rank == 0 && first == "shop floor" && f == 0)
                    .then_some(shop)
                    .flatten();
                if let Some(sk) = shop_here {
                    fit_shop(&mut it, leaves[k], [d0[0], d0[1]], zf + 0.08, sk, &mut rng);
                    it.rooms.push(Room {
                        poly: leaves[k].to_vec(),
                        kind: sk.into(),
                        floor_z: zf,
                        way,
                    });
                    continue;
                }
                let kind = if rank == 0 {
                    first
                } else if rank == order.len() - 1 && order.len() > 2 {
                    last
                } else {
                    middle[(rank - 1) % middle.len()]
                };
                it.rooms.push(Room {
                    poly: leaves[k].to_vec(),
                    kind: kind.into(),
                    floor_z: zf,
                    way,
                });
            }
        }
        let shop_rooms: Vec<&str> = [
            "grocery",
            "bakery",
            "cafe",
            "restaurant",
            "butcher",
            "pharmacy",
            "clothes",
            "hardware",
            "barber",
            "electronics",
        ]
        .to_vec();
        let new: Vec<(Vec<P2>, String)> = it.rooms[first_room..]
            .iter()
            .filter(|r| !shop_rooms.contains(&r.kind.as_str()))
            .map(|r| (r.poly.clone(), r.kind.clone()))
            .collect();
        for (poly, kind) in new {
            fit_room(&mut it, &poly, &kind, zf + 0.08, &doorways, &mut rng);
        }
    }
    it.floors = n_floors;
    it
}

/// A solid wall strip (no doorway), both faces.
fn partition_plain(m: &mut Mesh, a: P2, b: P2, z0: f64, z1: f64) {
    let l = dist(a, b);
    if l < 0.1 {
        return;
    }
    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    let n = [u[1], -u[0]];
    let t = 0.05;
    let off = |p: P2, d: f64| [p[0] + n[0] * d, p[1] + n[1] * d];
    wall_with_openings(m, off(a, t), off(b, t), z0, z1, n, &[]);
    wall_with_openings(m, off(a, -t), off(b, -t), z0, z1, [-n[0], -n[1]], &[]);
    face(
        m,
        [
            [off(a, t)[0], off(a, t)[1], z1],
            [off(b, t)[0], off(b, t)[1], z1],
            [off(b, -t)[0], off(b, -t)[1], z1],
            [off(a, -t)[0], off(a, -t)[1], z1],
        ],
        [0.0, 0.0, 1.0],
    );
}

/// An L-shaped footprint split into its corner square and two wings (each four corners,
/// CCW), longer wing first. None unless the outline is six walls at right angles.
pub fn l_cells(ring: &[P2]) -> Option<([P2; 4], [P2; 4], [P2; 4])> {
    if ring.len() != 6 {
        return None;
    }
    // frame along the first wall
    let e = [ring[1][0] - ring[0][0], ring[1][1] - ring[0][1]];
    let l = (e[0] * e[0] + e[1] * e[1]).sqrt().max(1e-9);
    let u = [e[0] / l, e[1] / l];
    let v = [-u[1], u[0]];
    let ab: Vec<P2> = ring
        .iter()
        .map(|p| [p[0] * u[0] + p[1] * u[1], p[0] * v[0] + p[1] * v[1]])
        .collect();
    for k in 0..6 {
        let d = [ab[(k + 1) % 6][0] - ab[k][0], ab[(k + 1) % 6][1] - ab[k][1]];
        let dl = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if dl < 1.0 || ((d[0] / dl).abs() < 0.99 && (d[1] / dl).abs() < 0.99) {
            return None;
        }
    }
    let uniq = |mut v: Vec<f64>| {
        v.sort_by(|a, b| a.total_cmp(b));
        let mut o: Vec<f64> = Vec::new();
        for x in v {
            if o.last().is_none_or(|l| x - l > 0.3) {
                o.push(x);
            }
        }
        o
    };
    let xs = uniq(ab.iter().map(|p| p[0]).collect());
    let ys = uniq(ab.iter().map(|p| p[1]).collect());
    if xs.len() != 3 || ys.len() != 3 {
        return None;
    }
    let inside = |i: usize, j: usize| {
        crate::roof::contains(&ab, [(xs[i] + xs[i + 1]) / 2.0, (ys[j] + ys[j + 1]) / 2.0])
    };
    let cells: Vec<(usize, usize)> = (0..2)
        .flat_map(|i| (0..2).map(move |j| (i, j)))
        .filter(|&(i, j)| inside(i, j))
        .collect();
    if cells.len() != 3 {
        return None;
    }
    // the corner cell touches both others
    let touches = |a: (usize, usize), b: (usize, usize)| (a.0 == b.0) != (a.1 == b.1);
    let corner = *cells
        .iter()
        .find(|&&c| cells.iter().filter(|&&o| o != c && touches(c, o)).count() == 2)?;
    let w = |x0: f64, x1: f64, y0: f64, y1: f64| {
        let p = |a: f64, b: f64| [u[0] * a + v[0] * b, u[1] * a + v[1] * b];
        [p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)]
    };
    let rect = |c: (usize, usize)| w(xs[c.0], xs[c.0 + 1], ys[c.1], ys[c.1 + 1]);
    let mut wings: Vec<[P2; 4]> = cells
        .iter()
        .filter(|&&c| c != corner)
        .map(|&c| rect(c))
        .collect();
    let area = |q: &[P2; 4]| quad_area(q);
    wings.sort_by(|a, b| area(b).total_cmp(&area(a)));
    // every part wide enough to be a room (a notch of a few decimetres is not an L)
    let ok = |q: &[P2; 4]| dist(q[0], q[1]).min(dist(q[1], q[2])) >= 3.0;
    if !(ok(&rect(corner)) && ok(&wings[0]) && ok(&wings[1])) {
        return None;
    }
    Some((rect(corner), wings[0], wings[1]))
}

/// The common wall of two touching rectangles (as a segment), if they share one.
fn shared_wall(a: &[P2; 4], b: &[P2; 4]) -> Option<(P2, P2)> {
    for i in 0..4 {
        let (p, q) = (a[i], a[(i + 1) % 4]);
        let l = dist(p, q);
        let u = [(q[0] - p[0]) / l, (q[1] - p[1]) / l];
        let on = |x: P2| ((x[0] - p[0]) * u[1] - (x[1] - p[1]) * u[0]).abs() < 0.05;
        let s = |x: P2| (x[0] - p[0]) * u[0] + (x[1] - p[1]) * u[1];
        let ins: Vec<f64> = (0..4).map(|j| b[j]).filter(|x| on(*x)).map(s).collect();
        if ins.len() == 2 {
            let (s0, s1) = (ins[0].min(ins[1]).max(0.0), ins[0].max(ins[1]).min(l));
            if s1 - s0 > 1.0 {
                return Some((lerp(p, q, s0 / l), lerp(p, q, s1 / l)));
            }
        }
    }
    None
}

/// Floors of an L-shaped building, laid out the way such plans usually are: the corner
/// square is the hub (entrance hall, and the stairs on blocks of several storeys), the
/// longer wing holds the day rooms (living room, kitchen; the shop floor on a shop) and the
/// shorter wing the private ones (bedrooms, bathroom; storage behind a shop). Each wing opens
/// onto the hub through a doorway.
#[allow(clippy::too_many_arguments)]
pub fn l_floors(
    outer: &[P2],
    z0: f64,
    storey: f64,
    wall_top: f64,
    doors: &[[f64; 6]],
    style: &str,
    seed: u64,
    way: i64,
    max_floors: usize,
    shop: Option<&str>,
) -> Interior {
    let mut it = Interior::default();
    let inner = offset_ring(outer, -0.2);
    let Some((hub, day, night)) = l_cells(&inner) else {
        return it;
    };
    let (hw, hd) = (dist(hub[0], hub[1]), dist(hub[1], hub[2]));
    let storeys = (((wall_top - z0 + 0.3) / storey).floor() as usize).max(1);
    let rise = 0.18;
    let run = (storey / rise).ceil() * 0.28;
    // the flight runs along the hub's longer side, against its outer edge
    let (a0, a1, a3, along) = if hw >= hd {
        (hub[0], hub[1], hub[3], hw)
    } else {
        (hub[1], hub[2], hub[0], hd)
    };
    let across = dist(a0, a3);
    let stairs = storeys >= 2 && along >= run + 2.2 && across >= 2.6 && max_floors >= 2;
    let n_floors = if stairs { storeys.min(max_floors) } else { 1 };
    let su = [(a1[0] - a0[0]) / along, (a1[1] - a0[1]) / along];
    let sv = [(a3[0] - a0[0]) / across, (a3[1] - a0[1]) / across];
    let hp = |s: f64, t: f64| [a0[0] + su[0] * s + sv[0] * t, a0[1] + su[1] * s + sv[1] * t];
    let (ts, te) = ((along - run) / 2.0, (along + run) / 2.0); // flight centred along the hub
    let hole = [hp(ts, 0.0), hp(te, 0.0), hp(te, 1.2), hp(ts, 1.2)];
    let mut rng = Rng::new(seed ^ 0x1D0_0125);
    let shop_style = matches!(style, "shop_apartment" | "commercial");
    for f in 0..n_floors {
        let zf = z0 + f as f64 * storey;
        let top_floor = f + 1 == n_floors;
        let zc = if top_floor {
            (zf + storey).min(wall_top) - 0.15
        } else {
            zf + storey - 0.15
        };
        if zc - zf < 2.2 {
            break;
        }
        let mut doorways: Vec<P2> = if f == 0 {
            doors.iter().map(|d| [d[0], d[1]]).collect()
        } else {
            Vec::new()
        };
        // linings round the whole L, door openings on the ground floor
        let n = inner.len();
        for i in 0..n {
            let (a, b) = (inner[i], inner[(i + 1) % n]);
            let l = dist(a, b);
            if l < 0.5 {
                continue;
            }
            let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            let (oa, ob) = (outer[i], outer[(i + 1) % n]);
            let ol = dist(oa, ob).max(1e-9);
            let ou = [(ob[0] - oa[0]) / ol, (ob[1] - oa[1]) / ol];
            let open: Vec<(f64, f64, f64)> = if f == 0 {
                doors
                    .iter()
                    .filter(|d| {
                        let s = (d[0] - oa[0]) * ou[0] + (d[1] - oa[1]) * ou[1];
                        ((d[0] - oa[0]) * ou[1] - (d[1] - oa[1]) * ou[0]).abs() < 0.1
                            && s > 0.0
                            && s < ol
                    })
                    .map(|d| {
                        let s = (d[0] - a[0]) * u[0] + (d[1] - a[1]) * u[1];
                        (s - d[4], s + d[4], z0 + d[5])
                    })
                    .collect()
            } else {
                Vec::new()
            };
            wall_with_openings(&mut it.walls, a, b, zf, zc, [-u[1], u[0]], &open);
        }
        // floors and ceilings: wings whole, the hub with the stair hole
        let below = f > 0 && stairs;
        let here = stairs && !top_floor;
        let hub_pieces = |hole_on: bool| -> Vec<[P2; 4]> {
            if !hole_on {
                return vec![hub];
            }
            vec![
                [hp(0.0, 0.0), hp(ts, 0.0), hp(ts, across), hp(0.0, across)],
                [
                    hp(te, 0.0),
                    hp(along, 0.0),
                    hp(along, across),
                    hp(te, across),
                ],
                [hp(ts, 1.2), hp(te, 1.2), hp(te, across), hp(ts, across)],
            ]
        };
        for q in [day, night].into_iter().chain(hub_pieces(below)) {
            flat(&mut it.floor, q, zf + 0.08, 1.0);
        }
        for q in [day, night].into_iter().chain(hub_pieces(here)) {
            flat(&mut it.ceiling, q, zc, -1.0);
        }
        if here {
            let steps = (storey / rise).ceil() as usize;
            let (tr, rz) = (run / steps as f64, storey / steps as f64);
            for k in 0..steps {
                let s = ts + k as f64 * tr;
                let c = [hp(s, 0.05), hp(s + tr, 0.05), hp(s + tr, 1.15), hp(s, 1.15)];
                box_faces(
                    &mut it.walls,
                    c.map(|p| [p[0], p[1], zf]),
                    zf,
                    zf + (k + 1) as f64 * rz,
                );
            }
            partition_plain(
                &mut it.walls,
                hp(ts, 1.2),
                hp(te, 1.2),
                zf + storey * 0.2,
                zf + storey + 0.9,
            );
        }
        let _ = hole;
        // the wings open onto the hub
        for wing in [&day, &night] {
            if let Some((a, b)) = shared_wall(&hub, wing) {
                partition(&mut it.walls, a, b, zf, zc, &mut rng, &mut doorways);
            }
        }
        if stairs {
            doorways.push(hp(ts - 0.6, 0.6));
            doorways.push(hp(te + 0.6, 0.6));
        }
        let first_room = it.rooms.len();
        // a large corner keeps only a hall strip (with the stairs) and gives the rest to rooms
        let big_hub = across >= 6.5 && along * across > 50.0;
        let hall_poly: Vec<P2> = if big_hub {
            partition(
                &mut it.walls,
                hp(0.0, 3.0),
                hp(along, 3.0),
                zf,
                zc,
                &mut rng,
                &mut doorways,
            );
            vec![hp(0.0, 0.0), hp(along, 0.0), hp(along, 3.0), hp(0.0, 3.0)]
        } else {
            hub.to_vec()
        };
        it.rooms.push(Room {
            poly: hall_poly,
            kind: if stairs {
                "stairs".into()
            } else {
                "hall".into()
            },
            floor_z: zf,
            way,
        });
        // day wing
        let program = program_rooms(style);
        let is_program = matches!(
            style,
            "government" | "office" | "school" | "hospital" | "hotel" | "public"
        );
        let day_kind: &[&str] = if shop_style && f == 0 {
            &["shop floor"]
        } else if is_program {
            if f == 0 {
                program.2
            } else {
                program.3
            }
        } else {
            &["living room", "kitchen", "toilet"]
        };
        let night_kind: &[&str] = if shop_style && f == 0 {
            &["storage", "office", "toilet"]
        } else if is_program {
            &[program.4, "office", "toilet"]
        } else {
            &["bedroom", "bathroom"]
        };
        let hub_rest = [
            hp(0.0, 3.0),
            hp(along, 3.0),
            hp(along, across),
            hp(0.0, across),
        ];
        let mut parts = vec![(day, day_kind), (night, night_kind)];
        if big_hub {
            let names: &[&str] = if shop_style && f == 0 {
                &["storage", "office", "toilet"]
            } else {
                day_kind
            };
            parts.push((
                hub_rest,
                if names.len() == 1 {
                    &["living room", "kitchen", "toilet"]
                } else {
                    names
                },
            ));
        }
        for (wing, names) in parts {
            let mut leaves = Vec::new();
            if names.len() == 1 {
                leaves.push(wing);
            } else {
                split(
                    wing,
                    zf,
                    zc,
                    &mut rng,
                    &mut it.walls,
                    &mut leaves,
                    &mut doorways,
                );
            }
            let mut order: Vec<usize> = (0..leaves.len()).collect();
            order.sort_by(|&a, &b| quad_area(&leaves[b]).total_cmp(&quad_area(&leaves[a])));
            for (rank, &k) in order.iter().enumerate() {
                // big wings hold several flats: day rooms alternate living room / kitchen,
                // night rooms are bedrooms; small rooms and the smallest are wet rooms
                let small =
                    quad_area(&leaves[k]) < 7.0 || (rank + 1 == order.len() && order.len() > 2);
                let kind = if names.len() == 1 {
                    names[0]
                } else if small {
                    names[names.len() - 1]
                } else {
                    names[rank % (names.len() - 1)]
                };
                if kind == "shop floor" {
                    let sk = shop.unwrap_or("grocery");
                    let entry = doors.first().map(|d| [d[0], d[1]]).unwrap_or(hub[0]);
                    fit_shop(&mut it, leaves[k], entry, zf + 0.08, sk, &mut rng);
                    it.rooms.push(Room {
                        poly: leaves[k].to_vec(),
                        kind: sk.into(),
                        floor_z: zf,
                        way,
                    });
                } else {
                    it.rooms.push(Room {
                        poly: leaves[k].to_vec(),
                        kind: kind.into(),
                        floor_z: zf,
                        way,
                    });
                }
            }
        }
        let shop_rooms = [
            "grocery",
            "bakery",
            "cafe",
            "restaurant",
            "butcher",
            "pharmacy",
            "clothes",
            "hardware",
            "barber",
            "electronics",
            "office",
        ];
        let new: Vec<(Vec<P2>, String)> = it.rooms[first_room..]
            .iter()
            .filter(|r| {
                !(shop.is_some()
                    && shop_rooms.contains(&r.kind.as_str())
                    && f == 0
                    && r.kind == shop.unwrap_or(""))
            })
            .map(|r| (r.poly.clone(), r.kind.clone()))
            .collect();
        for (poly, kind) in new {
            fit_room(&mut it, &poly, &kind, zf + 0.08, &doorways, &mut rng);
        }
    }
    it.floors = n_floors;
    it
}

/// What a building of this program holds, for rooms off a corridor: (target room width
/// along the corridor, name of the room at the entrance, ground-floor rooms, upper-floor
/// rooms, the one big room of each floor, the top-floor head office).
fn program_rooms(
    program: &str,
) -> (
    f64,
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
    &'static str,
    Option<&'static str>,
) {
    match program {
        "government" => (
            4.0,
            "lobby",
            &["security", "waiting room", "archive", "office", "office"],
            &["office"],
            "meeting room",
            Some("minister's office"),
        ),
        "office" => (
            6.5,
            "reception",
            &["meeting room", "open office"],
            &["open office"],
            "meeting room",
            Some("director's office"),
        ),
        "school" => (
            7.5,
            "hall",
            &[
                "principal's office",
                "teachers' room",
                "classroom",
                "canteen",
            ],
            &["classroom"],
            "classroom",
            None,
        ),
        "hospital" => (
            4.5,
            "reception",
            &["waiting room", "exam room", "exam room", "storage"],
            &["ward"],
            "nurse station",
            None,
        ),
        "hotel" => (
            3.8,
            "reception",
            &["lounge", "canteen", "storage"],
            &["guest room"],
            "storage",
            None,
        ),
        _ => (
            4.0,
            "lobby",
            &["waiting room", "office", "archive"],
            &["office"],
            "meeting room",
            Some("director's office"),
        ),
    }
}

type CellTest<'a> = dyn Fn(&(usize, f64, f64)) -> bool + 'a;

/// A full-height wall with both faces and door openings `open` = (s0, s1) along it.
fn wall_both(m: &mut Mesh, a: P2, b: P2, z0: f64, z1: f64, open: &[(f64, f64)]) {
    let l = dist(a, b);
    if l < 0.1 {
        return;
    }
    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    let n = [u[1], -u[0]];
    let t = 0.06;
    let o: Vec<(f64, f64, f64)> = open.iter().map(|&(s0, s1)| (s0, s1, z0 + 2.1)).collect();
    let off = |p: P2, d: f64| [p[0] + n[0] * d, p[1] + n[1] * d];
    wall_with_openings(m, off(a, t), off(b, t), z0, z1, n, &o);
    wall_with_openings(m, off(a, -t), off(b, -t), z0, z1, [-n[0], -n[1]], &o);
    for &(s0, s1, top) in &o {
        let (p0, p1) = (lerp(a, b, s0 / l), lerp(a, b, s1 / l));
        face(
            m,
            [
                [off(p0, t)[0], off(p0, t)[1], top],
                [off(p1, t)[0], off(p1, t)[1], top],
                [off(p1, -t)[0], off(p1, -t)[1], top],
                [off(p0, -t)[0], off(p0, -t)[1], top],
            ],
            [0.0, 0.0, -1.0],
        );
        for (pp, dir) in [(p0, 1.0), (p1, -1.0)] {
            face(
                m,
                [
                    [off(pp, t)[0], off(pp, t)[1], z0],
                    [off(pp, -t)[0], off(pp, -t)[1], z0],
                    [off(pp, -t)[0], off(pp, -t)[1], top],
                    [off(pp, t)[0], off(pp, t)[1], top],
                ],
                [u[0] * dir, u[1] * dir, 0.0],
            );
        }
    }
}

/// Floors of a four-sided public or office building laid out round a double-loaded corridor,
/// as ministries, offices, schools, hospitals and hotels usually are: a corridor down the
/// long middle, rooms on both sides each with its door on the corridor, the entrance room
/// (lobby, reception) opening wide onto it, and a stair room behind the lobby. Rooms are
/// named and furnished by the building's program; the top floor of a ministry or office
/// block gets the head office. None when the building is too narrow for a corridor plan.
#[allow(clippy::too_many_arguments)]
pub fn corridor_floors(
    outer: &[P2],
    z0: f64,
    storey: f64,
    wall_top: f64,
    doors: &[[f64; 6]],
    program: &str,
    seed: u64,
    way: i64,
    max_floors: usize,
) -> Option<Interior> {
    if outer.len() != 4 || doors.is_empty() {
        return None;
    }
    let inner = offset_ring(outer, -0.2);
    let el = |k: usize| {
        (dist(inner[k], inner[(k + 1) % 4]) + dist(inner[(k + 2) % 4], inner[(k + 3) % 4])) / 2.0
    };
    let kl = if el(0) >= el(1) { 0 } else { 1 };
    let q = [
        inner[kl],
        inner[(kl + 1) % 4],
        inner[(kl + 2) % 4],
        inner[(kl + 3) % 4],
    ];
    let (len_s, len_t) = (el(kl), el((kl + 1) % 4));
    if len_t < 9.0 || len_s < 12.0 {
        return None;
    }
    let at = |s: f64, t: f64| -> P2 {
        let (u, v) = ((s / len_s).clamp(0.0, 1.0), (t / len_t).clamp(0.0, 1.0));
        lerp(lerp(q[0], q[1], u), lerp(q[3], q[2], u), v)
    };
    let quad =
        |s0: f64, s1: f64, t0: f64, t1: f64| [at(s0, t0), at(s1, t0), at(s1, t1), at(s0, t1)];
    // where the entrance is: which side and how far along
    let d0 = doors[0];
    let side = (0..4)
        .min_by(|&i, &j| {
            let off = |e: usize| {
                let (a, b) = (q[e], q[(e + 1) % 4]);
                let l = dist(a, b).max(1e-9);
                ((d0[0] - a[0]) * (b[1] - a[1]) - (d0[1] - a[1]) * (b[0] - a[0])).abs() / l
            };
            off(i).total_cmp(&off(j))
        })
        .unwrap_or(0);
    let along = |a: P2, b: P2| {
        let l = dist(a, b).max(1e-9);
        (((d0[0] - a[0]) * (b[0] - a[0]) + (d0[1] - a[1]) * (b[1] - a[1])) / l / l).clamp(0.0, 1.0)
    };
    let s_door = match side {
        0 => along(q[0], q[1]) * len_s,
        2 => (1.0 - along(q[2], q[3])) * len_s,
        1 => len_s,
        _ => 0.0,
    };
    let (ca, cb) = (len_t / 2.0 - 1.1, len_t / 2.0 + 1.1);
    let (target, entry_name, ground, upper, big, head) = program_rooms(program);
    let n_cells = ((len_s / target).round() as usize).max(2);
    let cw = len_s / n_cells as f64;
    let storeys = (((wall_top - z0 + 0.3) / storey).floor() as usize).max(1);
    let rise = 0.18;
    let run = (storey / rise).ceil() * 0.28;
    // the stair room: back band, behind the entrance, wide enough for a flight
    let entry_band = if side == 2 { 1 } else { 0 };
    let stair_band = 1 - entry_band;
    let k_door = ((s_door / cw).floor() as usize).min(n_cells - 1);
    let need = ((run + 1.6) / cw).ceil() as usize;
    let k0 = k_door
        .saturating_sub(need / 2)
        .min(n_cells.saturating_sub(need));
    let stairs = storeys >= 2 && max_floors >= 2 && need <= n_cells;
    let n_floors = if stairs { storeys.min(max_floors) } else { 1 };
    let (ss0, ss1) = (k0 as f64 * cw, (k0 + need) as f64 * cw);
    let band_t = |b: usize| if b == 0 { (0.0, ca) } else { (cb, len_t) };
    // the flight along the outer wall of the stair room
    let (hs0, hs1) = (ss0 + 0.6, ss0 + 0.6 + run);
    let (ht0, ht1) = if stair_band == 1 {
        (len_t - 1.3, len_t - 0.1)
    } else {
        (0.1, 1.3)
    };
    let mut it = Interior::default();
    let mut rng = Rng::new(seed ^ 0xC0_771D0);
    for f in 0..n_floors {
        let zf = z0 + f as f64 * storey;
        let top_floor = f + 1 == n_floors;
        let zc = if top_floor {
            (zf + storey).min(wall_top) - 0.15
        } else {
            zf + storey - 0.15
        };
        if zc - zf < 2.2 {
            break;
        }
        // outer linings, the entrance opening on the ground floor
        for i in 0..4 {
            let (a, b) = (inner[i], inner[(i + 1) % 4]);
            let l = dist(a, b);
            let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            let (oa, ob) = (outer[i], outer[(i + 1) % 4]);
            let ol = dist(oa, ob).max(1e-9);
            let ou = [(ob[0] - oa[0]) / ol, (ob[1] - oa[1]) / ol];
            let open: Vec<(f64, f64, f64)> = if f == 0 {
                doors
                    .iter()
                    .filter(|d| ((d[0] - oa[0]) * ou[1] - (d[1] - oa[1]) * ou[0]).abs() < 0.1)
                    .map(|d| {
                        let s = (d[0] - a[0]) * u[0] + (d[1] - a[1]) * u[1];
                        (s - d[4], s + d[4], z0 + d[5])
                    })
                    .collect()
            } else {
                Vec::new()
            };
            wall_with_openings(&mut it.walls, a, b, zf, zc, [-u[1], u[0]], &open);
        }
        // floor and ceiling, with the stair hole
        let pieces = |hole: bool| -> Vec<[P2; 4]> {
            if !hole {
                return vec![quad(0.0, len_s, 0.0, len_t)];
            }
            let (lo_t, hi_t) = (ht0.min(ht1), ht0.max(ht1));
            vec![
                quad(0.0, len_s, 0.0, lo_t),
                quad(0.0, len_s, hi_t, len_t),
                quad(0.0, hs0, lo_t, hi_t),
                quad(hs1, len_s, lo_t, hi_t),
            ]
        };
        for pq in pieces(f > 0 && stairs) {
            flat(&mut it.floor, pq, zf + 0.08, 1.0);
        }
        for pq in pieces(stairs && !top_floor) {
            flat(&mut it.ceiling, pq, zc, -1.0);
        }
        if stairs && !top_floor {
            let steps = (storey / rise).ceil() as usize;
            let (tr, rz) = (run / steps as f64, storey / steps as f64);
            for k in 0..steps {
                let s = hs0 + k as f64 * tr;
                let c = quad(s, s + tr, ht0.min(ht1) + 0.05, ht0.max(ht1) - 0.05);
                box_faces(
                    &mut it.walls,
                    c.map(|p| [p[0], p[1], zf]),
                    zf,
                    zf + (k + 1) as f64 * rz,
                );
            }
            let tw = if stair_band == 1 { ht0 } else { ht1 };
            partition_plain(
                &mut it.walls,
                at(hs0, tw),
                at(hs1, tw),
                zf + storey * 0.2,
                zf + storey + 0.9,
            );
        }
        // rooms: cells along each band; the stair cells merge into one room
        let mut doorways: Vec<P2> = if f == 0 {
            doors.iter().map(|d| [d[0], d[1]]).collect()
        } else {
            Vec::new()
        };
        let mut rooms: Vec<(usize, f64, f64)> = Vec::new(); // (band, s0, s1)
        for band in 0..2 {
            let mut k = 0;
            while k < n_cells {
                if stairs && band == stair_band && k == k0 {
                    rooms.push((band, ss0, ss1));
                    k += need;
                } else {
                    rooms.push((band, k as f64 * cw, (k + 1) as f64 * cw));
                    k += 1;
                }
            }
        }
        // corridor walls with a door per room (the entrance room opens wide), cross walls
        for band in 0..2 {
            let t = if band == 0 { ca } else { cb };
            let mut open = Vec::new();
            for &(b, s0, s1) in rooms.iter().filter(|r| r.0 == band) {
                let entry =
                    f == 0 && b == entry_band && side % 2 == 0 && s_door >= s0 && s_door <= s1;
                let stair_room = stairs && b == stair_band && (s0 - ss0).abs() < 1e-6;
                let (o0, o1) = if entry || stair_room {
                    (s0 + 0.3, s1 - 0.3)
                } else {
                    let m = (s0 + s1) / 2.0;
                    (m - 0.5, m + 0.5)
                };
                open.push((o0, o1));
                doorways.push(at((o0 + o1) / 2.0, t));
            }
            wall_both(&mut it.walls, at(0.0, t), at(len_s, t), zf, zc, &open);
            let (t0, t1) = band_t(band);
            for &(b, s0, _) in rooms.iter().filter(|r| r.0 == band) {
                if s0 > 0.01 && b == band {
                    wall_both(&mut it.walls, at(s0, t0), at(s0, t1), zf, zc, &[]);
                }
            }
        }
        // names
        let first = it.rooms.len();
        it.rooms.push(Room {
            poly: quad(0.0, len_s, ca, cb).to_vec(),
            kind: "corridor".into(),
            floor_z: zf,
            way,
        });
        let mut free: Vec<usize> = (0..rooms.len()).collect();
        let mut named: Vec<(usize, &str)> = Vec::new();
        let take =
            |pred: &dyn Fn(&(usize, f64, f64)) -> bool, free: &mut Vec<usize>| -> Option<usize> {
                let pos = free.iter().position(|&i| pred(&rooms[i]))?;
                Some(free.remove(pos))
            };
        if stairs {
            if let Some(i) = take(
                &|r| r.0 == stair_band && (r.1 - ss0).abs() < 1e-6,
                &mut free,
            ) {
                named.push((i, "stairs"));
            }
        }
        if f == 0 {
            if let Some(i) = take(
                &|r| r.0 == entry_band && s_door >= r.1 && s_door <= r.2 && side % 2 == 0,
                &mut free,
            ) {
                named.push((i, entry_name));
            } else if let Some(i) = take(
                &|r| {
                    r.0 == 0
                        && (if side == 1 {
                            r.2 > len_s - 0.01
                        } else {
                            r.1 < 0.01
                        })
                },
                &mut free,
            ) {
                named.push((i, entry_name));
            }
        }
        // a toilet at the far end of the stair band
        if let Some(i) = take(
            &|r| r.0 == stair_band && (r.1 < 0.01 || r.2 > len_s - 0.01),
            &mut free,
        ) {
            named.push((i, "toilet"));
        }
        if top_floor && n_floors > 1 {
            if let Some(h) = head {
                // the head office at an end of the building, its secretariat next door
                let ends: [&CellTest<'_>; 4] = [
                    &|r| r.0 == 0 && r.2 > len_s - 0.01,
                    &|r| r.0 == 1 && r.2 > len_s - 0.01,
                    &|r| r.0 == 0 && r.1 < 0.01,
                    &|r| r.0 == 1 && r.1 < 0.01,
                ];
                for e in ends {
                    if let Some(i) = take(e, &mut free) {
                        named.push((i, h));
                        let (b, s0, s1) = rooms[i];
                        let next = move |r: &(usize, f64, f64)| {
                            r.0 == b && ((r.2 - s0).abs() < 0.01 || (r.1 - s1).abs() < 0.01)
                        };
                        if let Some(j) = take(&next, &mut free) {
                            named.push((j, "secretariat"));
                        }
                        break;
                    }
                }
            }
        }
        if let Some(i) = free.get(free.len() / 2).copied() {
            free.retain(|&x| x != i);
            named.push((i, big));
        }
        let list: &[&str] = if f == 0 { ground } else { upper };
        for (n, i) in free.into_iter().enumerate() {
            let name = if f == 0 && n < list.len() {
                list[n]
            } else {
                list[list.len() - 1]
            };
            named.push((i, name));
        }
        for (i, name) in named {
            let (b, s0, s1) = rooms[i];
            let (t0, t1) = band_t(b);
            it.rooms.push(Room {
                poly: quad(s0, s1, t0, t1).to_vec(),
                kind: name.into(),
                floor_z: zf,
                way,
            });
        }
        let new: Vec<(Vec<P2>, String)> = it.rooms[first..]
            .iter()
            .map(|r| (r.poly.clone(), r.kind.clone()))
            .collect();
        for (poly, kind) in new {
            fit_room(&mut it, &poly, &kind, zf + 0.08, &doorways, &mut rng);
        }
    }
    it.floors = n_floors;
    Some(it)
}

// ---- big and odd-shaped buildings: rooms round the outside, a corridor ring, a core ----

/// Inset a CCW ring by `d` metres, or None if the inset folds over itself (too thin, or a
/// notch narrower than 2 d).
pub fn inset(ring: &[P2], d: f64) -> Option<Vec<P2>> {
    let n = ring.len();
    if n < 3 {
        return None;
    }
    let o = offset_ring(ring, -d);
    // every edge keeps its direction and most of its length
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let (p, q) = (o[i], o[(i + 1) % n]);
        let dot = (b[0] - a[0]) * (q[0] - p[0]) + (b[1] - a[1]) * (q[1] - p[1]);
        if dot <= 0.0 {
            return None;
        }
    }
    // no two edges cross
    let cross = |a: P2, b: P2, c: P2| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    for i in 0..n {
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (a, b, c, e) = (o[i], o[(i + 1) % n], o[j], o[(j + 1) % n]);
            if cross(a, b, c) * cross(a, b, e) < 0.0 && cross(c, e, a) * cross(c, e, b) < 0.0 {
                return None;
            }
        }
    }
    // each new corner lies inside, about d from the old outline
    for p in &o {
        if !crate::roof::contains(ring, *p) || crate::roof::dist_to_ring(ring, *p) < 0.8 * d {
            return None;
        }
    }
    let area = crate::mesh::signed_area(&o);
    (area > 4.0).then_some(o)
}

/// Depth of the room band and corridor width for a building program.
fn ring_dims(program: &str) -> (f64, f64) {
    match program {
        "mall" => (8.0, 4.0),
        "hotel" => (5.0, 2.0),
        "school" => (7.0, 3.0),
        "hospital" => (6.0, 2.6),
        _ => (6.0, 2.2),
    }
}

/// Douglas-Peucker on a closed ring: drop corners that stray less than `tol` from the line.
fn simplify_ring(ring: &[P2], tol: f64) -> Vec<P2> {
    fn dp(pts: &[P2], tol: f64, out: &mut Vec<P2>) {
        let (a, b) = (pts[0], pts[pts.len() - 1]);
        let l = dist(a, b).max(1e-9);
        let (mut far, mut k) = (0.0, 0);
        for (i, p) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
            let d = ((p[0] - a[0]) * (b[1] - a[1]) - (p[1] - a[1]) * (b[0] - a[0])).abs() / l;
            if d > far {
                far = d;
                k = i;
            }
        }
        if far > tol && k > 0 {
            dp(&pts[..=k], tol, out);
            out.pop();
            dp(&pts[k..], tol, out);
        } else {
            out.push(a);
            out.push(b);
        }
    }
    let n = ring.len();
    if n < 5 || tol <= 0.0 {
        return ring.to_vec();
    }
    let far = (1..n)
        .max_by(|&i, &j| dist(ring[0], ring[i]).total_cmp(&dist(ring[0], ring[j])))
        .unwrap_or(n / 2);
    let a: Vec<P2> = ring[..=far].to_vec();
    let mut b: Vec<P2> = ring[far..].to_vec();
    b.push(ring[0]);
    let (mut oa, mut ob) = (Vec::new(), Vec::new());
    dp(&a, tol, &mut oa);
    dp(&b, tol, &mut ob);
    oa.pop();
    ob.pop();
    oa.extend(ob);
    if oa.len() < 3 {
        ring.to_vec()
    } else {
        oa
    }
}

/// The outline the ring plan works from: the inner wall line, straightened where it curves or
/// steps (and pulled in by as much, so rooms stay inside), plus the room band's inner edge.
fn ring_plan(outer: &[P2], program: &str) -> Option<(Vec<P2>, Vec<P2>, f64)> {
    let (depth, corridor) = ring_dims(program);
    let inner = offset_ring(outer, -0.2);
    for tol in [0.0, 1.0, 2.5, 4.0, 6.0, 8.0] {
        let base = if tol > 0.0 {
            match inset(&simplify_ring(&inner, tol), tol) {
                Some(b) => b,
                None => continue,
            }
        } else {
            inner.clone()
        };
        if let Some(r1) = inset(&base, depth) {
            if crate::mesh::signed_area(&r1) > corridor * corridor * 4.0 {
                return Some((base, r1, tol));
            }
        }
    }
    None
}

/// Whether a big or odd-shaped outline can take the ring plan.
pub fn ring_plan_ok(outer: &[P2], program: &str) -> bool {
    ring_plan(outer, program).is_some()
}

/// A flat polygon (CCW) with an optional rectangular hole, facing up (dir 1) or down (-1).
fn flat_poly(m: &mut Mesh, ring: &[P2], hole: Option<[P2; 4]>, z: f64, dir: f64) {
    let mut pts: Vec<P2> = ring.to_vec();
    let mut holes = Vec::new();
    if let Some(h) = hole {
        holes.push(pts.len());
        let mut h = h.to_vec();
        if crate::mesh::signed_area(&h) > 0.0 {
            h.reverse();
        }
        pts.extend(h);
    }
    let flatv: Vec<f64> = pts.iter().flat_map(|p| [p[0], p[1]]).collect();
    let Ok(tris) = earcutr::earcut(&flatv, &holes, 2) else {
        return;
    };
    let v = |i: usize| [pts[i][0] as f32, pts[i][1] as f32, z as f32];
    for t in tris.chunks(3) {
        let (a, b, c) = (v(t[0]), v(t[1]), v(t[2]));
        let n = normal(a, b, c);
        if (n[2] as f64) * dir >= 0.0 {
            m.tri(a, b, c);
        } else {
            m.tri(c, b, a);
        }
    }
}

/// Floors of a big or odd-shaped building (a mall, a ministry block, an office tower):
/// rooms in a band round the outside walls, a corridor ring inside them with a door into
/// every room, and a core in the middle holding the stairs. Rooms are named and furnished by
/// the building's program; a mall's rooms are shops of mixed trades.
#[allow(clippy::too_many_arguments)]
pub fn ring_floors(
    outer: &[P2],
    z0: f64,
    storey: f64,
    wall_top: f64,
    doors: &[[f64; 6]],
    program: &str,
    seed: u64,
    way: i64,
    max_floors: usize,
) -> Option<Interior> {
    let (_, cw_) = ring_dims(program);
    let wall_line = offset_ring(outer, -0.2);
    let (inner, r1, pull) = ring_plan(outer, program)?;
    let r2 = [0.0, 1.5, 3.0, 5.0, 8.0]
        .iter()
        .find_map(|&t| inset(&simplify_ring(&r1, t), cw_ + t));
    let n = inner.len();
    let mall = program == "mall";
    let (target, entry_name, ground, upper, big, head) = if mall {
        (
            6.0,
            "mall entrance",
            &["shop"][..],
            &["shop"][..],
            "shop",
            None,
        )
    } else {
        program_rooms(program)
    };
    let storeys = (((wall_top - z0 + 0.3) / storey).floor() as usize).max(1);
    // stairs along the core's longest edge, if the core is there and big enough
    let rise = 0.18;
    let run = (storey / rise).ceil() * 0.28;
    let flight: Option<([P2; 4], P2, P2, P2)> = r2.as_ref().and_then(|c| {
        let m = c.len();
        let k = (0..m)
            .max_by(|&i, &j| dist(c[i], c[(i + 1) % m]).total_cmp(&dist(c[j], c[(j + 1) % m])))?;
        let (a, b) = (c[k], c[(k + 1) % m]);
        let l = dist(a, b);
        if l < run + 1.6 {
            return None;
        }
        let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let v = [-u[1], u[0]]; // inward for a CCW ring
        let at = |s: f64, t: f64| [a[0] + u[0] * s + v[0] * t, a[1] + u[1] * s + v[1] * t];
        let s0 = (l - run) / 2.0;
        let r = [
            at(s0, 0.2),
            at(s0 + run, 0.2),
            at(s0 + run, 1.4),
            at(s0, 1.4),
        ];
        r.iter()
            .all(|p| crate::roof::contains(c, *p))
            .then_some((r, u, v, at(s0 - 0.6, 0.0)))
    });
    let stairs = storeys >= 2 && max_floors >= 2 && flight.is_some();
    let n_floors = if stairs { storeys.min(max_floors) } else { 1 };

    // cells of the room band: per edge of the outline, split to about `target` wide
    struct Cell {
        poly: [P2; 4],
        edge: usize,
        s0: f64,
        s1: f64,
    }
    let mut cells: Vec<Cell> = Vec::new();
    let mut bounds: Vec<(P2, P2)> = Vec::new(); // partition walls inner -> ring 1
    for i in 0..n {
        let j = (i + 1) % n;
        let l1 = dist(r1[i], r1[j]);
        let k = ((l1 / target).round() as usize).max(1);
        for c in 0..k {
            let (t0, t1) = (c as f64 / k as f64, (c + 1) as f64 / k as f64);
            cells.push(Cell {
                poly: [
                    lerp(inner[i], inner[j], t0),
                    lerp(inner[i], inner[j], t1),
                    lerp(r1[i], r1[j], t1),
                    lerp(r1[i], r1[j], t0),
                ],
                edge: i,
                s0: t0 * l1,
                s1: t1 * l1,
            });
            // partitions reach the outside wall even where the plan was pulled in
            let a = lerp(inner[i], inner[j], t0);
            let l = dist(inner[i], inner[j]).max(1e-9);
            let out = [
                (inner[j][1] - inner[i][1]) / l,
                -(inner[j][0] - inner[i][0]) / l,
            ];
            let mut a_out = [a[0] + out[0] * pull, a[1] + out[1] * pull];
            if !crate::roof::contains(&wall_line, a_out) {
                a_out = a;
            }
            bounds.push((a_out, lerp(r1[i], r1[j], t0)));
        }
    }
    let area = |p: &[P2; 4]| crate::mesh::signed_area(p).abs();
    // the entrance cell: nearest the first facade door
    let entry = doors.first().and_then(|d| {
        (0..cells.len()).min_by(|&a, &b| {
            let m = |c: &Cell| {
                let q = lerp(c.poly[0], c.poly[1], 0.5);
                dist(q, [d[0], d[1]])
            };
            m(&cells[a]).total_cmp(&m(&cells[b]))
        })
    });
    let mut by_size: Vec<usize> = (0..cells.len()).collect();
    by_size.sort_by(|&a, &b| area(&cells[b].poly).total_cmp(&area(&cells[a].poly)));

    let mut it = Interior::default();
    let mut rng = Rng::new(seed ^ 0x51A6_0A11);
    for f in 0..n_floors {
        let zf = z0 + f as f64 * storey;
        let top_floor = f + 1 == n_floors;
        let zc = if top_floor {
            (zf + storey).min(wall_top) - 0.15
        } else {
            zf + storey - 0.15
        };
        if zc - zf < 2.2 {
            break;
        }
        // outer linings with the doors open on the ground floor
        let nw = wall_line.len();
        for i in 0..nw {
            let (a, b) = (wall_line[i], wall_line[(i + 1) % nw]);
            let l = dist(a, b).max(1e-9);
            let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            let (oa, ob) = (outer[i], outer[(i + 1) % nw]);
            let ol = dist(oa, ob).max(1e-9);
            let ou = [(ob[0] - oa[0]) / ol, (ob[1] - oa[1]) / ol];
            let open: Vec<(f64, f64, f64)> = if f == 0 {
                doors
                    .iter()
                    .filter(|d| ((d[0] - oa[0]) * ou[1] - (d[1] - oa[1]) * ou[0]).abs() < 0.1)
                    .map(|d| {
                        let s = (d[0] - a[0]) * u[0] + (d[1] - a[1]) * u[1];
                        (s - d[4], s + d[4], z0 + d[5])
                    })
                    .collect()
            } else {
                Vec::new()
            };
            wall_with_openings(&mut it.walls, a, b, zf, zc, [-u[1], u[0]], &open);
        }
        // floor and ceiling (the stair hole above the ground floor)
        let hole = flight.map(|x| x.0);
        flat_poly(
            &mut it.floor,
            &wall_line,
            if f > 0 && stairs { hole } else { None },
            zf + 0.08,
            1.0,
        );
        flat_poly(
            &mut it.ceiling,
            &wall_line,
            if stairs && !top_floor { hole } else { None },
            zc,
            -1.0,
        );
        // partitions between cells
        for &(a, b) in &bounds {
            wall_both(&mut it.walls, a, b, zf, zc, &[]);
        }
        // corridor walls: one door per cell (wide for the entrance)
        let mut doorways: Vec<P2> = if f == 0 {
            doors.iter().map(|d| [d[0], d[1]]).collect()
        } else {
            Vec::new()
        };
        for i in 0..n {
            let (a, b) = (r1[i], r1[(i + 1) % n]);
            let mut open = Vec::new();
            for (ci, c) in cells.iter().enumerate().filter(|(_, c)| c.edge == i) {
                let wide = f == 0 && Some(ci) == entry || mall;
                let (o0, o1) = if wide && c.s1 - c.s0 > 2.0 {
                    (c.s0 + 0.4, c.s1 - 0.4)
                } else {
                    let m = (c.s0 + c.s1) / 2.0;
                    (m - 0.5, m + 0.5)
                };
                open.push((o0, o1));
                doorways.push(lerp(a, b, ((o0 + o1) / 2.0) / dist(a, b).max(1e-9)));
            }
            wall_both(&mut it.walls, a, b, zf, zc, &open);
        }
        // the core: walls with a way in at the foot of the stairs
        if let Some(core) = &r2 {
            let m = core.len();
            for i in 0..m {
                let (a, b) = (core[i], core[(i + 1) % m]);
                let l = dist(a, b);
                let open: Vec<(f64, f64)> = match flight {
                    Some((_, _, _, foot)) => {
                        let s = ((foot[0] - a[0]) * (b[0] - a[0])
                            + (foot[1] - a[1]) * (b[1] - a[1]))
                            / l.max(1e-9);
                        let off = ((foot[0] - a[0]) * (b[1] - a[1])
                            - (foot[1] - a[1]) * (b[0] - a[0]))
                            .abs()
                            / l.max(1e-9);
                        if off < 0.3 && s > 0.0 && s < l {
                            vec![((s - 1.4).max(0.1), (s + 0.4).min(l - 0.1))]
                        } else if i == 0 {
                            vec![(l / 2.0 - 0.5, l / 2.0 + 0.5)]
                        } else {
                            vec![]
                        }
                    }
                    None => {
                        if l > 2.0 {
                            vec![(l / 2.0 - 0.5, l / 2.0 + 0.5)]
                        } else {
                            vec![]
                        }
                    }
                };
                wall_both(&mut it.walls, a, b, zf, zc, &open);
            }
            it.rooms.push(Room {
                poly: core.clone(),
                kind: if mall {
                    "atrium".into()
                } else if stairs {
                    "stairs".into()
                } else {
                    "storage".into()
                },
                floor_z: zf,
                way,
            });
        }
        if let (true, false, Some((r, u, v, _))) = (stairs, top_floor, flight) {
            let steps = (storey / rise).ceil() as usize;
            let (tr, rz) = (run / steps as f64, storey / steps as f64);
            for k in 0..steps {
                let s = k as f64 * tr;
                let p0 = [r[0][0] + u[0] * s, r[0][1] + u[1] * s];
                let p1 = [p0[0] + u[0] * tr, p0[1] + u[1] * tr];
                let w = 1.15;
                let q = [
                    p0,
                    p1,
                    [p1[0] + v[0] * w, p1[1] + v[1] * w],
                    [p0[0] + v[0] * w, p0[1] + v[1] * w],
                ];
                box_faces(
                    &mut it.walls,
                    q.map(|p| [p[0], p[1], zf]),
                    zf,
                    zf + (k + 1) as f64 * rz,
                );
            }
            partition_plain(
                &mut it.walls,
                r[3],
                r[2],
                zf + storey * 0.2,
                zf + storey + 0.9,
            );
        }
        it.rooms.push(Room {
            poly: r1.clone(),
            kind: "corridor".into(),
            floor_z: zf,
            way,
        });
        // names: entrance, toilets (the smallest cells), a big room, the head's office on top
        let mut kinds: Vec<&str> = vec![""; cells.len()];
        if f == 0 {
            if let Some(e) = entry {
                kinds[e] = entry_name;
            }
        }
        if !mall {
            let mut small: Vec<usize> = by_size
                .iter()
                .rev()
                .copied()
                .filter(|&i| kinds[i].is_empty())
                .collect();
            small.truncate(if cells.len() > 12 { 2 } else { 1 });
            for i in small {
                kinds[i] = "toilet";
            }
            let largest: Vec<usize> = by_size
                .iter()
                .copied()
                .filter(|&i| kinds[i].is_empty())
                .collect();
            let mut li = largest.into_iter();
            if let (true, Some(h)) = (top_floor && n_floors > 1, head) {
                if let Some(i) = li.next() {
                    kinds[i] = h;
                }
            }
            if let Some(i) = li.next() {
                kinds[i] = big;
            }
        }
        let list: &[&str] = if f == 0 { ground } else { upper };
        let mut k = 0usize;
        for kind in kinds.iter_mut() {
            if kind.is_empty() {
                *kind = list[k % list.len()];
                k += 1;
            }
        }
        for (ci, c) in cells.iter().enumerate() {
            let kind = kinds[ci];
            let deep = dist(
                lerp(c.poly[0], c.poly[1], 0.5),
                lerp(c.poly[2], c.poly[3], 0.5),
            );
            let wide = dist(c.poly[0], c.poly[1]).min(dist(c.poly[3], c.poly[2]));
            if mall && kind == "shop" && deep >= 4.5 && wide >= 3.0 {
                let trade = any_shop(seed.wrapping_add((f * 131 + ci) as u64 * 7919));
                let front = lerp(c.poly[2], c.poly[3], 0.5);
                fit_shop(&mut it, c.poly, front, zf + 0.08, trade, &mut rng);
                it.rooms.push(Room {
                    poly: c.poly.to_vec(),
                    kind: format!("shop ({trade})"),
                    floor_z: zf,
                    way,
                });
            } else {
                fit_room(&mut it, &c.poly, kind, zf + 0.08, &doorways, &mut rng);
                it.rooms.push(Room {
                    poly: c.poly.to_vec(),
                    kind: kind.to_string(),
                    floor_z: zf,
                    way,
                });
            }
        }
        it.floors += 1;
    }
    Some(it)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_shaped_blocks_have_a_hub_and_two_wings() {
        // an L: long wing along x (20 x 9), short wing up the left side (9 x 11 more)
        let l = vec![
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 9.0],
            [9.0, 9.0],
            [9.0, 20.0],
            [0.0, 20.0],
        ];
        let (hub, day, night) = l_cells(&l).unwrap();
        assert!((quad_area(&hub) - 81.0).abs() < 0.1);
        assert!((quad_area(&day) - 99.0).abs() < 0.1 && (quad_area(&night) - 99.0).abs() < 0.1);
        let door = [14.0, 0.0, 0.0, -1.0, 0.55, 2.1];
        let it = l_floors(&l, 0.0, 3.0, 12.0, &[door], "apartment", 5, 9, 8, None);
        assert_eq!(it.floors, 4);
        for f in 0..4 {
            let z = f as f64 * 3.0;
            let on: Vec<&Room> = it
                .rooms
                .iter()
                .filter(|r| (r.floor_z - z).abs() < 1e-9)
                .collect();
            assert!(on.iter().any(|r| r.kind == "stairs"));
            assert!(on.iter().any(|r| r.kind == "living room"));
            assert!(on.iter().any(|r| r.kind == "bedroom"));
        }
        assert!(it.furniture.tri_count() > 0);
        // everything inside the L
        let grown = offset_ring(&l, 0.05);
        for p in it
            .furniture
            .positions
            .iter()
            .chain(it.walls.positions.iter())
        {
            assert!(
                crate::roof::contains(&grown, [p[0] as f64, p[1] as f64]),
                "{p:?}"
            );
        }
        assert!(l_cells(&[[0.0, 0.0], [10.0, 0.0], [10.0, 8.0], [0.0, 8.0]]).is_none());
    }

    #[test]
    fn a_ministry_has_a_corridor_plan() {
        let outer = vec![[0.0, 0.0], [30.0, 0.0], [30.0, 14.0], [0.0, 14.0]];
        let d = [15.0, 0.0, 0.0, -1.0, 0.8, 2.5];
        let it = corridor_floors(&outer, 0.0, 3.8, 11.4, &[d], "government", 3, 1, 8).unwrap();
        assert_eq!(it.floors, 3);
        let on = |f: usize| -> Vec<&str> {
            it.rooms
                .iter()
                .filter(|r| (r.floor_z - f as f64 * 3.8).abs() < 1e-6)
                .map(|r| r.kind.as_str())
                .collect()
        };
        for k in [
            "lobby",
            "security",
            "waiting room",
            "archive",
            "corridor",
            "stairs",
            "office",
        ] {
            assert!(on(0).contains(&k), "ground floor lacks {k}: {:?}", on(0));
        }
        assert!(on(1).contains(&"meeting room") && on(1).contains(&"office"));
        assert!(on(2).contains(&"minister's office") && on(2).contains(&"secretariat"));
        assert!(it.furniture.tri_count() > 0);
        // too narrow for a corridor: no corridor plan
        let thin = vec![[0.0, 0.0], [30.0, 0.0], [30.0, 7.0], [0.0, 7.0]];
        assert!(corridor_floors(&thin, 0.0, 3.8, 11.4, &[d], "government", 3, 1, 8).is_none());
        // a hotel's upper floors are guest rooms
        let it = corridor_floors(&outer, 0.0, 3.2, 9.6, &[d], "hotel", 3, 1, 8).unwrap();
        assert!(it.rooms.iter().filter(|r| r.kind == "guest room").count() >= 8);
    }

    #[test]
    fn shops_are_fitted_by_trade() {
        assert_eq!(shop_kind("convenience"), Some("grocery"));
        assert_eq!(shop_kind("hairdresser"), Some("barber"));
        assert_eq!(shop_kind("place_of_worship"), None);
        let outer = vec![[0.0, 0.0], [12.0, 0.0], [12.0, 9.0], [0.0, 9.0]];
        let door = [6.0, 0.0, 0.0, -1.0, 1.0, 2.5];
        let mut counts = Vec::new();
        for k in [
            "grocery",
            "bakery",
            "cafe",
            "restaurant",
            "butcher",
            "pharmacy",
            "clothes",
            "hardware",
            "barber",
            "electronics",
            "office",
        ] {
            let it = floors(
                &outer,
                0.0,
                4.0,
                4.0,
                &[door],
                "shop_apartment",
                3,
                1,
                8,
                Some(k),
            );
            assert!(it.rooms.iter().any(|r| r.kind == k), "{k}");
            assert!(it.furniture.tri_count() > 0, "{k}");
            // nothing stands outside the building
            for p in &it.furniture.positions {
                assert!(
                    p[0] > -0.01 && p[0] < 12.01 && p[1] > -0.01 && p[1] < 9.01,
                    "{k} {p:?}"
                );
            }
            let sig: f32 = it
                .furniture
                .positions
                .iter()
                .map(|p| p[0] * 3.0 + p[1] * 7.0 + p[2] * 11.0)
                .sum();
            counts.push((it.furniture.tri_count(), (sig * 10.0).round() as i64));
        }
        // the layouts differ
        counts.sort();
        counts.dedup();
        assert_eq!(counts.len(), 11);
        // a home is furnished too, inside its walls and clear of the entrance
        let it = floors(&outer, 0.0, 4.0, 4.0, &[door], "apartment", 3, 1, 8, None);
        assert!(it.furniture.tri_count() > 0);
        for p in &it.furniture.positions {
            assert!(
                p[0] > -0.01 && p[0] < 12.01 && p[1] > -0.01 && p[1] < 9.01,
                "{p:?}"
            );
            assert!(((p[0] - 6.0).powi(2) + p[1].powi(2)).sqrt() > 0.9, "{p:?}");
        }
    }

    #[test]
    fn a_shop_narrower_than_a_stair_hall() {
        for w in [1.5, 2.4, 2.8] {
            let q = [[0.0, 0.0], [w, 0.0], [w, 9.0], [0.0, 9.0]];
            let doors = [[w / 2.0, 0.0, 0.0, -1.0, 0.45, 2.1]];
            let it = floors(
                &q,
                0.0,
                3.0,
                9.0,
                &doors,
                "shop_apartment",
                1,
                7,
                3,
                Some("tobacco"),
            );
            assert!(it.walls.tri_count() > 0, "{w} m");
        }
    }

    #[test]
    fn a_house_gets_rooms_and_a_door_hole() {
        let outer = vec![[0.0, 0.0], [14.0, 0.0], [14.0, 10.0], [0.0, 10.0]];
        let door = [7.0, 0.0, 0.0, -1.0, 0.55, 2.1];
        let it = floors(&outer, 0.0, 3.0, 3.0, &[door], "apartment", 42, 1, 8, None);
        assert!(it.rooms.len() >= 2, "{}", it.rooms.len());
        assert_eq!(
            it.rooms.iter().filter(|r| r.kind == "living room").count(),
            1
        );
        let total: f64 = it
            .rooms
            .iter()
            .map(|r| quad_area(&[r.poly[0], r.poly[1], r.poly[2], r.poly[3]]))
            .sum();
        assert!((total - 13.6 * 9.6).abs() < 0.5, "{total}");
        // the outer wall with the door: no face covers the doorway at knee height
        let mut w = Mesh::default();
        crate::roof::walls(&outer, 0.0, &[9.0; 4], &mut w);
        let cut = cut_doors(&w, 0.0, &[door]);
        assert!(cut.tri_count() > w.tri_count());
        let blocks = cut.positions.chunks(4).any(|q| {
            let (xs, zs): (Vec<f32>, Vec<f32>) = q.iter().map(|p| (p[0], p[2])).unzip();
            q.iter().all(|p| p[1].abs() < 1e-3)
                && xs.iter().cloned().fold(f32::MAX, f32::min) < 6.9
                && xs.iter().cloned().fold(f32::MIN, f32::max) > 7.1
                && zs.iter().cloned().fold(f32::MAX, f32::min) < 0.5
        });
        assert!(!blocks);
        // a deeper five-storey block gets a stair hall and every floor
        let deep = vec![[0.0, 0.0], [16.0, 0.0], [16.0, 12.0], [0.0, 12.0]];
        let d = [8.0, 0.0, 0.0, -1.0, 0.55, 2.1];
        let it = floors(&deep, 0.0, 3.0, 15.0, &[d], "apartment", 7, 1, 8, None);
        assert_eq!(it.floors, 5);
        for f in 0..5 {
            let z = f as f64 * 3.0;
            assert!(it
                .rooms
                .iter()
                .any(|r| r.kind == "stairs" && (r.floor_z - z).abs() < 1e-9));
            assert!(
                it.rooms
                    .iter()
                    .filter(|r| (r.floor_z - z).abs() < 1e-9)
                    .count()
                    >= 3
            );
        }
        // steps reach the next floor
        let top = it
            .walls
            .positions
            .iter()
            .map(|p| p[2])
            .fold(f32::MIN, f32::max);
        assert!(top >= 12.0, "{top}");
        // capped
        assert_eq!(
            floors(&deep, 0.0, 3.0, 15.0, &[d], "apartment", 7, 1, 2, None).floors,
            2
        );
    }

    #[test]
    fn ring_plan_for_a_big_odd_building() {
        // a 60 x 45 m pentagon with a 7 m deep notch in the front (like a mall)
        let outer = vec![
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 7.0],
            [30.0, 7.0],
            [30.0, 0.0],
            [60.0, 0.0],
            [60.0, 45.0],
            [25.0, 55.0],
            [0.0, 45.0],
        ];
        assert!(ring_plan_ok(&outer, "mall"));
        let d = [10.0, 0.0, 0.0, -1.0, 1.2, 2.4];
        let it = ring_floors(&outer, 0.0, 4.0, 16.0, &[d], "mall", 3, 9, 8).unwrap();
        assert!(it.floors >= 2, "floors {}", it.floors);
        let shops = it
            .rooms
            .iter()
            .filter(|r| r.kind.starts_with("shop"))
            .count();
        assert!(shops >= 10, "{shops}");
        assert!(it.rooms.iter().any(|r| r.kind == "mall entrance"));
        assert!(it.rooms.iter().any(|r| r.kind == "atrium"));
        let gov = ring_floors(&outer, 0.0, 3.5, 21.0, &[d], "government", 3, 9, 8).unwrap();
        assert!(gov.rooms.iter().any(|r| r.kind == "minister's office"));
        assert!(gov.rooms.iter().any(|r| r.kind == "toilet"));
        // too thin for a ring: no plan
        assert!(!ring_plan_ok(
            &[[0.0, 0.0], [80.0, 0.0], [80.0, 9.0], [0.0, 9.0]],
            "office"
        ));
    }
}
