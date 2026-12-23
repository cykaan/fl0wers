// SPDX-License-Identifier: MIT OR Apache-2.0
//! What makes a small building read as a house: a chimney on its roof, a garage door in its
//! wall.
//!
//! The map has neither, so both are a guess (the project owner's choice, an exception to
//! CONTRIBUTING rule 2), counted apart; `--no-guessed-house-details` leaves them out. How
//! common chimneys are depends on the country (roofland.rs).

use crate::mesh::Mesh;
use crate::roof::{self, P2};

pub const CHIMNEYS: &str = "chimneys on houses, guessed (--no-guessed-house-details)";
pub const GARAGES: &str = "garage doors, guessed (--no-guessed-house-details)";

/// Height of a garage door.
pub const DOOR: f64 = 2.15;

/// The roof's surface over `p`: the highest of its faces there.
pub fn roof_at(roof: &Mesh, p: P2) -> Option<f64> {
    let mut best: Option<f64> = None;
    for t in roof.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| roof.positions[i as usize].map(|v| v as f64));
        let d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
        if d.abs() < 1e-9 {
            continue;
        }
        let u = ((b[1] - c[1]) * (p[0] - c[0]) + (c[0] - b[0]) * (p[1] - c[1])) / d;
        let v = ((c[1] - a[1]) * (p[0] - c[0]) + (a[0] - c[0]) * (p[1] - c[1])) / d;
        let w = 1.0 - u - v;
        if u.min(v).min(w) >= -1e-9 {
            let z = u * a[2] + v * b[2] + w * c[2];
            best = Some(best.map_or(z, |o| o.max(z)));
        }
    }
    best
}

/// A chimney on a sloped roof whose eaves are at `eaves`: high on a slope, over the ridge.
/// `pots`: a wide stack with clay pots, as in Britain. None where the roof has no room.
pub fn chimney(outer: &[P2], roof: &Mesh, eaves: f64, pots: bool, seed: u64) -> Option<Mesh> {
    let ridge = roof.bounds()?.1[2] as f64;
    if ridge - eaves < 0.8 {
        return None;
    }
    let unit = |k: usize, what: &str| crate::seed::unit(seed ^ (k as u64 + 1), what);
    let b = outer
        .iter()
        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        });
    let mut spot: Option<(P2, f64)> = None;
    for k in 0..40 {
        let p = [
            b[0] + (b[2] - b[0]) * unit(k, "chimney.x"),
            b[1] + (b[3] - b[1]) * unit(k, "chimney.y"),
        ];
        if !roof::contains(outer, p) || roof::dist_to_ring(outer, p) < 1.0 {
            continue;
        }
        let Some(z) = roof_at(roof, p) else { continue };
        if spot.is_none_or(|s| z > s.1) {
            spot = Some((p, z));
        }
        if z > eaves + 0.65 * (ridge - eaves) {
            break;
        }
    }
    let (p, z) = spot?;
    // along the longest wall
    let n = outer.len();
    let turn = (0..n)
        .map(|k| {
            let (u, v) = (outer[k], outer[(k + 1) % n]);
            (v[0] - u[0], v[1] - u[1])
        })
        .max_by(|x, y| x.0.hypot(x.1).total_cmp(&y.0.hypot(y.1)))
        .map_or(0.0, |e| e.1.atan2(e.0));
    let (w, d) = if pots { (0.6, 1.1) } else { (0.62, 0.62) };
    let foot = z - 0.6;
    let top = (z + 0.7).max(ridge + 0.55);
    let mut m = Mesh::default();
    roof::block(p, foot, w, d, top - foot, turn, &mut m);
    roof::block(p, top, w + 0.14, d + 0.14, 0.1, turn, &mut m);
    if pots {
        for s in [-0.28, 0.28] {
            let q = [p[0] - s * turn.sin(), p[1] + s * turn.cos()];
            roof::block(q, top + 0.1, 0.24, 0.24, 0.35, turn, &mut m);
        }
    }
    Some(m)
}

/// The wall of a garage building that its doors are in, and how many doors: the one that looks
/// at a road (`gap`: how far from a point, in a direction), a short one for a single garage.
pub fn doors_of_garage(
    outer: &[P2],
    gap: &dyn Fn(P2, P2) -> Option<f64>,
    taken: &dyn Fn(P2) -> bool,
) -> Option<(usize, usize)> {
    let n = outer.len();
    let wall = |k: usize| {
        let (a, b) = (outer[k], outer[(k + 1) % n]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        (a, b, l)
    };
    let short = (0..n)
        .map(|k| wall(k).2)
        .filter(|l| *l >= 2.5)
        .fold(f64::MAX, f64::min);
    let single = crate::mesh::signed_area(outer).abs() < 40.0;
    (0..n)
        .filter_map(|k| {
            let (a, b, l) = wall(k);
            if l < 2.5 {
                return None;
            }
            let normal = [(b[1] - a[1]) / l, (a[0] - b[0]) / l];
            let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            if taken([m[0] + normal[0] * 1.5, m[1] + normal[1] * 1.5]) {
                return None;
            }
            let side = if single && l > short + 1.0 { 12.0 } else { 0.0 };
            Some((k, gap(m, normal).unwrap_or(30.0) + side, l))
        })
        .min_by(|x, y| x.1.total_cmp(&y.1))
        .map(|(k, _, l)| {
            let doors = if single {
                1
            } else {
                ((l - 0.2) / 2.9).floor().max(1.0) as usize
            };
            (k, doors)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chimney_stands_on_the_roof_and_over_the_ridge() {
        let outer = vec![[0.0, 0.0], [12.0, 0.0], [12.0, 9.0], [0.0, 9.0]];
        let shape = roof::BuildingShape {
            outer: &outer,
            holes: &[],
            min_z: 0.0,
            wall_top: 6.0,
            roof: roof::RoofShape::Hipped,
            roof_h: 3.0,
            across: false,
            direction: None,
            eaves: 0.0,
            eaves_from: 0.0,
            sheet: 0.0,
        };
        let (mut w, mut r) = (Mesh::default(), Mesh::default());
        roof::build_shape(&shape, &mut w, &mut r);
        for seed in 0..50 {
            let m = chimney(&outer, &r, 6.0, seed % 2 == 0, seed).unwrap();
            let (lo, hi) = m.bounds().unwrap();
            assert!(hi[2] > 9.4 && lo[2] > 5.4, "{lo:?} {hi:?}");
            assert!(lo[0] > 0.0 && lo[1] > 0.0 && hi[0] < 12.0 && hi[1] < 9.0);
            // its foot is in the roof, not over it
            let z = roof_at(
                &r,
                [
                    ((lo[0] + hi[0]) / 2.0) as f64,
                    ((lo[1] + hi[1]) / 2.0) as f64,
                ],
            );
            assert!((lo[2] as f64) < z.unwrap());
        }
        // a flat roof has none
        let mut flat = Mesh::default();
        roof::flat_top(&outer, &[], 6.0, &mut flat);
        assert!(chimney(&outer, &flat, 6.0, false, 1).is_none());
    }

    #[test]
    fn a_row_of_garages_opens_to_the_road() {
        let row = [[0.0, 0.0], [15.0, 0.0], [15.0, 5.5], [0.0, 5.5]];
        // the road is north of it
        let road = |p: P2, n: P2| (n[1] > 0.7).then_some(20.0 - p[1]);
        let none = |_: P2| false;
        assert_eq!(doors_of_garage(&row, &road, &none), Some((2, 5)));
        // a single one opens at its short end even so
        let one = [[0.0, 0.0], [6.0, 0.0], [6.0, 3.0], [0.0, 3.0]];
        assert_eq!(doors_of_garage(&one, &|_, _| None, &none).unwrap().1, 1);
        let end = doors_of_garage(&one, &|_, _| None, &none).unwrap().0;
        assert!(end == 1 || end == 3);
        assert_eq!(doors_of_garage(&one, &road, &|_| true), None);
    }
}
