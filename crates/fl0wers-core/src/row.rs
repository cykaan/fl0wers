// SPDX-License-Identifier: MIT OR Apache-2.0
//! Roofs of houses built wall to wall: the ridge runs along the street, from one neighbour to
//! the next, however narrow and deep the house is.
//!
//! OSM's rule for a gabled roof that says nothing of its direction is a ridge along the longer
//! side. In a row that turns the gables of deep houses to the street. Of the 100 roofs in the
//! towns looked at (most of them in Porto) that have both sides joined and their direction in
//! the map (`roof:orientation`), 84 run along the street and only 23 along the longer side;
//! where one side is joined, 65 of 85; both sides and much of the back, 17 of 22.

use crate::mesh::Mesh;
use crate::roof::{self, P2};

pub const COUNT: &str = "roofs in rows with the ridge along the street (--no-row-roofs)";

/// Direction of the ridge, for a house of which one or both sides are joined to neighbours.
/// `joined`: is there another building at this point? None: free-standing, joined all round, or
/// round a corner (an L has a ridge in each wing).
pub fn ridge(outer: &[P2], joined: &dyn Fn(P2) -> bool) -> Option<P2> {
    let n = outer.len();
    let walls: Vec<(P2, P2, f64)> = (0..n)
        .map(|i| {
            let (a, b) = (outer[i], outer[(i + 1) % n]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            (
                a,
                [(b[0] - a[0]) / l.max(1e-9), (b[1] - a[1]) / l.max(1e-9)],
                l,
            )
        })
        .filter(|w| w.2 > 0.3)
        .collect();
    let u = walls.iter().max_by(|a, b| a.2.total_cmp(&b.2))?.1;
    // of the walls along the longest and of those square to it: length, and how much is joined
    let mut sum = [[0.0; 2]; 2];
    // the longest free stretch of each: what looks onto the street or the yard
    let mut front: [Option<(f64, P2)>; 2] = [None; 2];
    for (a, d, l) in &walls {
        let k = usize::from((d[0] * u[0] + d[1] * u[1]).abs() <= 0.7);
        let hit = [0.1, 0.3, 0.5, 0.7, 0.9]
            .iter()
            .filter(|t| {
                let s = *t * l;
                joined([a[0] + d[0] * s + d[1] * 0.4, a[1] + d[1] * s - d[0] * 0.4])
            })
            .count() as f64
            / 5.0;
        sum[k][0] += l;
        sum[k][1] += l * hit;
        let free = l * (1.0 - hit);
        if front[k].is_none_or(|f| free > f.0) {
            front[k] = Some((free, *d));
        }
    }
    let share = |k: usize| sum[k][1] / sum[k][0].max(0.1);
    let k = [(0, 1), (1, 0)]
        .into_iter()
        .find(|&(side, street)| {
            let most = if share(side) > 0.6 { 0.6 } else { 0.2 };
            share(side) > 0.3 && share(street) < most && share(side) - share(street) > 0.15
        })?
        .1;
    let d = front[k]?.1;
    let along: Vec<f64> = outer.iter().map(|p| p[0] * d[0] + p[1] * d[1]).collect();
    let (lo, hi) = along
        .iter()
        .fold((f64::MAX, f64::MIN), |a, v| (a.0.min(*v), a.1.max(*v)));
    let filled = crate::mesh::signed_area(outer).abs() / ((hi - lo) * span(outer, d)).max(1e-9);
    (filled > 0.7).then_some(d)
}

/// How far the outline reaches square to the ridge.
pub fn span(outer: &[P2], ridge: P2) -> f64 {
    let (lo, hi) = reach(outer, ridge);
    hi - lo
}

fn off(p: P2, ridge: P2) -> f64 {
    p[0] * -ridge[1] + p[1] * ridge[0]
}

fn reach(outer: &[P2], ridge: P2) -> (f64, f64) {
    outer
        .iter()
        .map(|p| off(*p, ridge))
        .fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)))
}

/// Height of the ridge over the eaves where the map gives none.
pub fn height(outer: &[P2], ridge: P2) -> f64 {
    (span(outer, ridge) * 0.29).clamp(1.0, 5.5)
}

/// Whether courtyards are small enough to be light wells cut through the two slopes.
pub fn wells(outer: &[P2], holes: &[Vec<P2>]) -> bool {
    let area = |r: &[P2]| crate::mesh::signed_area(r).abs();
    holes.iter().map(|h| area(h)).sum::<f64>() < 0.15 * area(outer)
}

/// Two slopes over an outline of any shape, and the walls under them.
#[allow(clippy::too_many_arguments)]
pub fn saddle(
    outer: &[P2],
    holes: &[Vec<P2>],
    ridge: P2,
    min_z: f64,
    wall_top: f64,
    h: f64,
    wall: &mut Mesh,
    roof: &mut Mesh,
) {
    let (lo, hi) = reach(outer, ridge);
    let (mid, half) = ((lo + hi) / 2.0, ((hi - lo) / 2.0).max(1e-6));
    let s = |p: P2| off(p, ridge) - mid;
    let top = |p: P2| wall_top + h * (1.0 - (s(p).abs() / half).min(1.0));
    // where a line from `a` to `b` passes under the ridge
    let cut = |a: P2, b: P2| {
        let (sa, sb) = (s(a), s(b));
        (sa * sb < 0.0 && sa.abs() > 1e-6 && sb.abs() > 1e-6).then(|| {
            let t = sa / (sa - sb);
            [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
        })
    };
    let (mut all, mut starts) = (outer.to_vec(), Vec::new());
    for h in holes {
        starts.push(all.len());
        all.extend(h);
    }
    for r in std::iter::once(outer).chain(holes.iter().map(Vec::as_slice)) {
        let mut ring: Vec<P2> = Vec::with_capacity(r.len() + 4);
        for (i, a) in r.iter().enumerate() {
            ring.push(*a);
            ring.extend(cut(*a, r[(i + 1) % r.len()]));
        }
        let tops: Vec<f64> = ring.iter().map(|p| top(*p)).collect();
        roof::walls(&ring, min_z, &tops, wall);
    }
    let flat: Vec<f64> = all.iter().flatten().copied().collect();
    let v = |p: P2| [p[0] as f32, p[1] as f32, top(p) as f32];
    for t in earcutr::earcut(&flat, &starts, 2)
        .unwrap_or_default()
        .as_chunks::<3>()
        .0
    {
        let t = t.map(|i| all[i]);
        // each side of the ridge for itself
        for side in [1.0, -1.0] {
            let mut part: Vec<P2> = Vec::with_capacity(4);
            for i in 0..3 {
                let (a, b) = (t[i], t[(i + 1) % 3]);
                if s(a) * side >= -1e-6 {
                    part.push(a);
                }
                part.extend(cut(a, b));
            }
            for k in 1..part.len().saturating_sub(1) {
                let (a, b, c) = (part[0], part[k], part[k + 1]);
                let turn = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
                if turn > 1e-9 {
                    roof.tri(v(a), v(b), v(c));
                } else if turn < -1e-9 {
                    roof.tri(v(a), v(c), v(b));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(m: &Mesh) -> f64 {
        m.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| m.positions[i as usize].map(|v| v as f64));
                ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) / 2.0
            })
            .sum()
    }

    #[test]
    fn the_ridge_of_a_deep_house_in_a_row_runs_along_the_street() {
        let house = [[0.0, 0.0], [6.0, 0.0], [6.0, 15.0], [0.0, 15.0]];
        let along = |r: Option<P2>| r.map(|d| d[0].abs() > 0.99);
        // both sides, one side
        assert_eq!(
            along(ridge(&house, &|p| p[0] < 0.0 || p[0] > 6.0)),
            Some(true)
        );
        assert_eq!(along(ridge(&house, &|p| p[0] < 0.0)), Some(true));
        // free-standing; built in all round; back to back with nothing beside it
        assert_eq!(ridge(&house, &|_| false), None);
        assert_eq!(ridge(&house, &|_| true), None);
        // a corner house with two wings
        let wings = [
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 8.0],
            [8.0, 8.0],
            [8.0, 20.0],
            [0.0, 20.0],
        ];
        assert_eq!(ridge(&wings, &|p| p[0] > 20.0), None);
        assert_eq!(along(ridge(&house, &|p| p[1] > 15.0)), Some(false));
    }

    #[test]
    fn a_saddle_covers_any_outline_and_is_highest_in_the_middle() {
        let ell = [
            [0.0, 0.0],
            [9.0, 0.0],
            [10.0, 12.0],
            [6.0, 12.0],
            [6.0, 7.0],
            [0.0, 7.0],
        ];
        let (mut w, mut r) = (Mesh::default(), Mesh::default());
        saddle(&ell, &[], [1.0, 0.0], 0.0, 9.0, 3.0, &mut w, &mut r);
        let area = crate::mesh::signed_area(&ell).abs();
        assert!((plan(&r) - area).abs() < 1e-3, "{} {area}", plan(&r));
        let (lo, hi) = r.bounds().unwrap();
        assert!((lo[2] - 9.0).abs() < 1e-4 && (hi[2] - 12.0).abs() < 1e-4);
        for p in &r.positions {
            assert!((p[2] - (12.0 - (p[1] - 6.0).abs() / 2.0)).abs() < 1e-3);
        }
        assert!((w.bounds().unwrap().1[2] - 12.0).abs() < 1e-4);
        // a light well is cut through it; a yard with houses round it is no row house
        let well = vec![vec![[6.5, 5.0], [6.5, 6.5], [8.0, 6.5], [8.0, 5.0]]];
        assert!(wells(&ell, &well) && !wells(&ell, &[ell[..3].to_vec()]));
        let (mut w, mut r) = (Mesh::default(), Mesh::default());
        saddle(&ell, &well, [1.0, 0.0], 0.0, 9.0, 3.0, &mut w, &mut r);
        assert!((plan(&r) - area + 2.25).abs() < 1e-3);
    }
}
