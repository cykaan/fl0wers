// SPDX-License-Identifier: MIT OR Apache-2.0
//! Rock and water's edge the map draws: cliffs, breakwaters, boulders and reeds. Where they
//! are is in the map; how each stone lies is not, and comes from its place (always the same).

use crate::mesh::Mesh;

type P2 = [f64; 2];

pub const ROCK: [f32; 3] = [0.56, 0.53, 0.48];
pub const REED: [f32; 3] = [0.52, 0.55, 0.30];

fn unit(p: P2, what: &str) -> f64 {
    crate::seed::unit(crate::seed::key_xy(p[0], p[1]), what)
}

/// A stone about `r` across its half, sunk a little into the ground at `z`.
pub fn boulder(m: &mut Mesh, p: P2, z: f64, r: f64) {
    let turn = unit(p, "rock.turn") * std::f64::consts::TAU;
    let n = 6;
    let ring = |k: usize, s: f64, up: f64| -> [f32; 3] {
        let a = turn + k as f64 / n as f64 * std::f64::consts::TAU;
        let w = s * r * (0.75 + 0.5 * unit(p, ["a", "b", "c", "d", "e", "f"][k % n]));
        [
            (p[0] + w * a.cos()) as f32,
            (p[1] + w * a.sin()) as f32,
            (z + up * r) as f32,
        ]
    };
    let top = [
        p[0] as f32,
        p[1] as f32,
        (z + r * (0.75 + 0.3 * unit(p, "rock.top"))) as f32,
    ];
    for k in 0..n {
        let (a, b) = (ring(k, 1.0, -0.15), ring(k + 1, 1.0, -0.15));
        let (c, d) = (ring(k, 0.72, 0.55), ring(k + 1, 0.72, 0.55));
        m.tri(a, b, d);
        m.tri(a, d, c);
        m.tri(c, d, top);
    }
}

/// A clump of reeds: thin blades leaning out from one foot.
pub fn reeds(m: &mut Mesh, p: P2, z: f64) {
    for k in 0..5 {
        let a = (k as f64 + unit(p, "reed.a")) / 5.0 * std::f64::consts::TAU;
        let h = 1.1 + 0.8 * unit(p, ["a", "b", "c", "d", "e"][k]);
        let (c, s) = (a.cos(), a.sin());
        let foot = |w: f64| -> [f32; 3] {
            [
                (p[0] + 0.25 * c - w * s) as f32,
                (p[1] + 0.25 * s + w * c) as f32,
                z as f32,
            ]
        };
        let tip = [
            (p[0] + 0.6 * c) as f32,
            (p[1] + 0.6 * s) as f32,
            (z + h) as f32,
        ];
        // seen from both sides
        m.tri(foot(-0.09), foot(0.09), tip);
        m.tri(foot(0.09), foot(-0.09), tip);
    }
}

/// Points every `step` metres or so along a line, with the way it runs there.
fn walk(line: &[P2], step: f64) -> Vec<(P2, P2)> {
    let mut out = Vec::new();
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l < 1e-6 {
            continue;
        }
        let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let n = (l / step).ceil().max(1.0) as usize;
        for k in 0..n {
            let s = k as f64 / n as f64;
            out.push(([a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s], u));
        }
        out.push((b, u));
    }
    // two legs meet: one point there, running half way between them
    let mut k = 1;
    while k < out.len() {
        let (p, q) = (out[k - 1], out[k]);
        if (p.0[0] - q.0[0]).hypot(p.0[1] - q.0[1]) < 1e-6 {
            let u = [p.1[0] + q.1[0], p.1[1] + q.1[1]];
            let l = u[0].hypot(u[1]);
            if l > 0.2 {
                out[k - 1].1 = [u[0] / l, u[1] / l];
            }
            out.remove(k);
        } else {
            k += 1;
        }
    }
    out
}

/// A surface over a line: at each point a row of (metres to the left, height).
fn sweep(m: &mut Mesh, rows: &[Vec<[f32; 3]>]) {
    for w in rows.windows(2) {
        for k in 1..w[0].len() {
            // rows run from right to left, the line forward: both faces look up and out
            m.tri(w[0][k - 1], w[1][k - 1], w[1][k]);
            m.tri(w[0][k - 1], w[1][k], w[0][k]);
        }
    }
}

/// A cliff along `line`, high on its left as the map means it. The face stands as high as the
/// ground differs across it, and `height` or a few metres of bare rock more: height grids
/// smooth a cliff into a slope.
pub fn cliff(m: &mut Mesh, line: &[P2], height: Option<f64>, gz: &dyn Fn(f64, f64) -> f64) {
    let at = |p: P2, u: P2, left: f64| [p[0] - u[1] * left, p[1] + u[0] * left];
    let z = |p: P2| gz(p[0], p[1]);
    let pts = walk(line, 4.0);
    let n = pts.len();
    let rows: Vec<Vec<[f32; 3]>> = pts
        .iter()
        .enumerate()
        .map(|(i, &(p, u))| {
            let rise = z(at(p, u, 25.0)) - z(at(p, u, -25.0));
            let extra = height
                .map(|h| (h - rise.max(0.0) * 0.3).max(1.5))
                .unwrap_or((0.35 * rise).clamp(2.5, 9.0));
            // it runs out at both ends
            let end = (i.min(n - 1 - i) as f64 / 3.0).min(1.0) * 0.85 + 0.15;
            let e = extra * end * (0.75 + 0.5 * unit(p, "cliff.h"));
            let j = |s: &str| (unit(p, s) - 0.5) * 1.4;
            let (foot, back) = (at(p, u, -2.0 + j("f")), at(p, u, 3.0 + e * 0.9 + j("k")));
            let (ledge, top) = (at(p, u, -0.9 + j("l")), at(p, u, 0.9 + j("t")));
            let up = |q: P2, h: f64| [q[0] as f32, q[1] as f32, h as f32];
            vec![
                up(foot, z(foot) - 0.2),
                up(ledge, z(ledge) + e * 0.55),
                up(top, z(top) + e),
                up(back, z(back) - 0.2),
            ]
        })
        .collect();
    sweep(m, &rows);
}

/// A mound of stones along `line`, `width` across: a breakwater or a groyne.
pub fn mound(m: &mut Mesh, line: &[P2], width: f64, high: f64, gz: &dyn Fn(f64, f64) -> f64) {
    let half = width / 2.0;
    for (p, u) in walk(line, 1.6) {
        let mut s = -half;
        while s <= half {
            let q = [p[0] - u[1] * s, p[1] + u[0] * s];
            let q = [
                q[0] + (unit(q, "m.x") - 0.5) * 0.7,
                q[1] + (unit(q, "m.y") - 0.5) * 0.7,
            ];
            // highest in the middle
            let up = high * (1.0 - (s / (half + 0.8)).powi(2)) - 0.6;
            boulder(m, q, gz(q[0], q[1]) + up, 1.15);
            s += 1.7;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cliff_is_high_on_its_left_and_faces_up() {
        // runs east; ground 10 m higher in the north (left)
        let gz = |_: f64, y: f64| 5.0 + (y / 5.0).clamp(-5.0, 5.0);
        let mut m = Mesh::default();
        cliff(&mut m, &[[0.0, 0.0], [60.0, 0.0]], None, &gz);
        let top = m
            .positions
            .iter()
            .max_by(|a, b| a[2].total_cmp(&b[2]))
            .unwrap();
        assert!(top[1] > 0.0 && top[2] > 7.0, "{top:?}");
        assert!(m.normals.iter().all(|n| n[2] > -0.35), "faces look down");
    }

    #[test]
    fn stones_stand_on_the_ground_and_come_out_the_same() {
        let make = || {
            let mut m = Mesh::default();
            boulder(&mut m, [3.0, 4.0], 10.0, 1.0);
            reeds(&mut m, [8.0, 4.0], 10.0);
            m
        };
        let m = make();
        let (lo, hi) = m.bounds().unwrap();
        assert!(lo[2] > 9.7 && hi[2] < 12.1);
        assert_eq!(m.positions, make().positions);
    }
}
