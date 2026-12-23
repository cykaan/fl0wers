// SPDX-License-Identifier: MIT OR Apache-2.0
//! Dormers: the windows of the rooms under a pitched roof, each in a little house of its own.
//!
//! The map does not have them, so they are a guess (the project owner's choice, an exception to
//! CONTRIBUTING rule 2), counted apart; `--no-guessed-dormers` leaves them out. What the map
//! does say is that people live under these roofs: of the buildings of three storeys and more
//! with a pitched roof and `roof:levels`, 98 of 100 have an attic storey in Lyon, 95 in Munich,
//! 78 in Lisbon. How many of those have dormers rather than windows in the slope is an estimate
//! by country (roofland.rs); a building with `roof:levels=0` gets none.

use crate::house::roof_at;
use crate::mesh::Mesh;
use crate::roof::{self, P2};

pub const COUNT: &str = "dormers, guessed (--no-guessed-dormers)";

/// Width of a dormer, its walls' height and that of its ridge over the slope at its front.
const WIDE: f64 = 1.3;
const WALLS: f64 = 1.4;
const RIDGE: f64 = 1.85;

#[derive(Default)]
pub struct Dormers {
    pub walls: Mesh,
    pub roofs: Mesh,
    pub glass: Mesh,
    pub count: usize,
}

/// Dormers along the walls that the roof slopes up from. `free`: does the wall look onto
/// open ground here (a point on it, and the direction outwards)? `apart`: from one to the next, about.
pub fn along(
    outer: &[P2],
    roof: &Mesh,
    wall_top: f64,
    apart: f64,
    free: &dyn Fn(P2, P2) -> bool,
) -> Dormers {
    let mut made = Dormers::default();
    let Some(peak) = roof.bounds().map(|b| b.1[2] as f64) else {
        return made;
    };
    let n = outer.len();
    for i in 0..n {
        let (a, b) = (outer[i], outer[(i + 1) % n]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l < 3.5 {
            continue;
        }
        let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let out = [u[1], -u[0]];
        // `s` along the wall, `x` in from it
        let at = |s: f64, x: f64| [a[0] + u[0] * s - out[0] * x, a[1] + u[1] * s - out[1] * x];
        let slope = |s: f64, x: f64| roof_at(roof, at(s, x));
        let bays = ((l - 1.0) / apart).floor().max(1.0);
        for bay in 0..bays as usize {
            let s = l / 2.0 + (bay as f64 - (bays - 1.0) / 2.0) * apart;
            if !free(at(s, 0.0), out) {
                continue;
            }
            let (Some(z1), Some(z2)) = (slope(s, 0.2), slope(s, 0.6)) else {
                continue;
            };
            let pitch = (z2 - z1) / 0.4;
            if pitch < 0.38 || (z1 - 0.2 * pitch - wall_top).abs() > 0.3 {
                continue;
            }
            // in a mansard's steep face just behind the wall, else up the slope a little
            let steep = pitch > 1.2;
            let plane = |s: f64, x: f64| {
                slope(s, x).is_some_and(|z| (z - wall_top - pitch * x).abs() < 0.15)
            };
            // one plane under all of it, and the ridge of the roof over it; a smaller one in
            // the low roof of a narrow wing
            let fit = [1.0, 0.75].into_iter().find(|k| {
                let x0 = if steep { 0.15 } else { 0.9 * k };
                let hw = WIDE / 2.0 * k + 0.2;
                let back = |h: f64| x0 + h * k / pitch;
                pitch * x0 + RIDGE * k + 0.15 < peak - wall_top
                    && [-hw, hw]
                        .iter()
                        .all(|d| plane(s + d, x0) && plane(s + d, back(WALLS)))
                    && plane(s, back(RIDGE))
            });
            let Some(k) = fit else { continue };
            let (hw, walls, rise) = (WIDE / 2.0 * k, WALLS * k, RIDGE * k);
            let x0 = if steep { 0.15 } else { 0.9 * k };
            let z0 = wall_top + pitch * x0;
            let back = |h: f64| x0 + h / pitch;
            let v = |d: f64, x: f64, z: f64| {
                let p = at(s + d, x);
                [p[0], p[1], z]
            };
            let front = [out[0], out[1], 0.0];
            let (eave, ridge) = (z0 + walls, z0 + rise);
            let low = z0 - 0.05;
            let w = &mut made.walls;
            roof::face(
                w,
                &[
                    v(-hw, x0, low),
                    v(hw, x0, low),
                    v(hw, x0, eave),
                    v(-hw, x0, eave),
                ],
                front,
            );
            roof::face(
                w,
                &[v(-hw, x0, eave), v(hw, x0, eave), v(0.0, x0, ridge)],
                front,
            );
            for side in [-1.0, 1.0] {
                let d = side * hw;
                roof::face(
                    w,
                    &[v(d, x0, low), v(d, x0, eave), v(d, back(walls), eave)],
                    [u[0] * side, u[1] * side, 0.0],
                );
                // the roof reaches a little over the front and the sides
                let (e, drop) = (side * (hw + 0.12), 0.12 * (rise - walls) / hw);
                let r = &mut made.roofs;
                roof::face(
                    r,
                    &[
                        v(e, x0 - 0.12, eave - drop + 0.04),
                        v(0.0, x0 - 0.12, ridge + 0.04),
                        v(0.0, back(rise + 0.04), ridge + 0.04),
                        v(e, back(walls - drop + 0.04), eave - drop + 0.04),
                    ],
                    [u[0] * side, u[1] * side, 1.0],
                );
            }
            let (g, x) = (hw - 0.22 * k, x0 - 0.03);
            roof::face(
                &mut made.glass,
                &[
                    v(-g, x, z0 + 0.22 * k),
                    v(g, x, z0 + 0.22 * k),
                    v(g, x, z0 + 1.32 * k),
                    v(-g, x, z0 + 1.32 * k),
                ],
                front,
            );
            made.count += 1;
        }
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dormers_stand_on_both_slopes_and_not_on_the_gables() {
        let outer = [[0.0, 0.0], [15.0, 0.0], [15.0, 12.0], [0.0, 12.0]];
        let run = |h: f64, free: &dyn Fn(P2, P2) -> bool| {
            let (mut w, mut r) = (Mesh::default(), Mesh::default());
            crate::row::saddle(&outer, &[], [1.0, 0.0], 0.0, 9.0, h, &mut w, &mut r);
            along(&outer, &r, 9.0, 3.0, free)
        };
        let all = run(3.5, &|_, _| true);
        assert_eq!(all.count, 8);
        let (lo, hi) = all.walls.bounds().unwrap();
        assert!(lo[0] > 0.5 && hi[0] < 14.5 && lo[1] > 0.5 && hi[1] < 11.5);
        assert!(lo[2] > 9.0 && hi[2] < 12.5);
        // glass looks outwards
        for (p, n) in all.glass.positions.iter().zip(&all.glass.normals) {
            assert!((p[1] - 6.0) * n[1] > 0.0);
        }
        // a neighbour against part of a wall
        assert_eq!(run(3.5, &|p, o| o[1] > 0.0 || p[0] < 8.0).count, 6);
        // smaller ones in a lower roof
        let low = run(2.45, &|_, _| true);
        assert_eq!(low.count, 8);
        assert!(low.walls.bounds().unwrap().1[2] < 11.45);
        // the street side alone; a roof too low for rooms
        assert_eq!(run(3.5, &|_, o| o[1] < 0.0).count, 4);
        assert_eq!(run(1.5, &|_, _| true).count, 0);
    }
}
