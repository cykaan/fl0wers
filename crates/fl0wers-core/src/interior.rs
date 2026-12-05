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
    pub floor: Mesh,
    pub ceiling: Mesh,
    pub rooms: Vec<Room>,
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
fn partition(m: &mut Mesh, a: P2, b: P2, z0: f64, z1: f64, rng: &mut Rng) {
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

fn split(q: [P2; 4], z0: f64, z1: f64, rng: &mut Rng, m: &mut Mesh, leaves: &mut Vec<[P2; 4]>) {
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
        partition(m, a, b, z0, z1, rng);
        split([q[0], a, b, q[3]], z0, z1, rng, m, leaves);
        split([a, q[1], q[2], b], z0, z1, rng, m, leaves);
    } else {
        let (a, b) = (lerp(q[1], q[2], t), lerp(q[0], q[3], t));
        partition(m, a, b, z0, z1, rng);
        split([q[0], q[1], a, b], z0, z1, rng, m, leaves);
        split([b, a, q[2], q[3]], z0, z1, rng, m, leaves);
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

/// The ground floor of a four-sided building: wall linings with the door openings, floor,
/// ceiling, partitions. `outer` CCW, `doors` as for `cut_doors`.
#[allow(clippy::too_many_arguments)]
pub fn ground_floor(
    outer: &[P2],
    z0: f64,
    storey: f64,
    wall_top: f64,
    doors: &[[f64; 6]],
    style: &str,
    seed: u64,
    way: i64,
) -> Interior {
    let mut it = Interior::default();
    if outer.len() != 4 {
        return it;
    }
    let zc = z0 + storey.min(wall_top - z0) - 0.15;
    let inner = offset_ring(outer, -0.2);
    // linings facing in, with the doors carried through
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
        let open: Vec<(f64, f64, f64)> = doors
            .iter()
            .filter(|d| ((d[0] - oa[0]) * ou[1] - (d[1] - oa[1]) * ou[0]).abs() < 0.1)
            .map(|d| {
                let s = (d[0] - a[0]) * u[0] + (d[1] - a[1]) * u[1];
                (s - d[4], s + d[4], z0 + d[5])
            })
            .collect();
        wall_with_openings(&mut it.walls, a, b, z0, zc, [-u[1], u[0]], &open);
        // reveal: the door's sides and head through the wall's thickness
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
                        [p[0], p[1], z0],
                        [out(p)[0], out(p)[1], z0],
                        [out(p)[0], out(p)[1], top],
                        [p[0], p[1], top],
                    ],
                    [u[0] * dir, u[1] * dir, 0.0],
                );
            }
        }
    }
    let q = [inner[0], inner[1], inner[2], inner[3]];
    let up = |m: &mut Mesh, z: f64, dir: f64| {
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
    };
    up(&mut it.floor, z0 + 0.03, 1.0);
    up(&mut it.ceiling, zc, -1.0);
    let mut rng = Rng::new(seed ^ 0x1D0_0125);
    let mut leaves = Vec::new();
    let single = matches!(style, "mosque" | "church" | "kulliye");
    if single {
        leaves.push(q);
    } else {
        split(q, z0, zc, &mut rng, &mut it.walls, &mut leaves);
    }
    let mut order: Vec<usize> = (0..leaves.len()).collect();
    order.sort_by(|&a, &b| quad_area(&leaves[b]).total_cmp(&quad_area(&leaves[a])));
    let (first, middle, last) = room_names(style);
    for (rank, &k) in order.iter().enumerate() {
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
            floor_z: z0,
            way,
        });
    }
    it
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_house_gets_rooms_and_a_door_hole() {
        let outer = vec![[0.0, 0.0], [14.0, 0.0], [14.0, 10.0], [0.0, 10.0]];
        let door = [7.0, 0.0, 0.0, -1.0, 0.55, 2.1];
        let it = ground_floor(&outer, 0.0, 3.0, 9.0, &[door], "apartment", 42, 1);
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
    }
}
