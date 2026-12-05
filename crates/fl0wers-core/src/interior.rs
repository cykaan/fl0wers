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
        "public" => ("hall", &["classroom", "office", "ward"], "toilet"),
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
            let ct = (d * 0.55).clamp(2.0, d - 1.4);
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
            let ct = (d * 0.45).clamp(2.0, d - 2.0);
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
        "office" | "open office" => {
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
        let ctr = [(c[0][0] + c[2][0]) / 2.0, (c[0][1] + c[2][1]) / 2.0];
        let rad = dist(c[0], c[2]) / 2.0;
        doorways.iter().all(|d| dist(*d, ctr) > rad + 0.9)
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
    let (c0, c1) = (
        (sd - 1.3).clamp(0.0, len_s - 2.6),
        (sd - 1.3).clamp(0.0, len_s - 2.6) + 2.6,
    );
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
        let day_kind: &[&str] = if shop_style && f == 0 {
            &["shop floor"]
        } else {
            &["living room", "kitchen", "toilet"]
        };
        let night_kind: &[&str] = if shop_style && f == 0 {
            &["storage", "office", "toilet"]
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
}
