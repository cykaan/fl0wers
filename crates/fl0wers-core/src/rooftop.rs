//! What stands on a Turkish block of flats' flat roof: solar water heaters (a tilted
//! collector facing south with its tank above), black plastic water tanks, TV antennas.
//!
//! None of it is in the map, so this is a guess (the project owner's choice, an exception to
//! CONTRIBUTING rule 2): only on flat-roofed blocks of flats in Turkey, about one heater per
//! flat's worth of roof, kept off the roof's edge and the stairwell head. Placement is
//! seeded by place, so the same map gives the same roofs. `--no-guessed-styles` turns it off
//! along with the other guesses.

use crate::mesh::Mesh;

type P2 = [f64; 2];
type P3 = [f64; 3];

/// The three meshes the roof things go into.
#[derive(Default)]
pub struct Rooftop {
    /// collector glass
    pub glass: Mesh,
    /// frames, heater tanks, antennas
    pub metal: Mesh,
    /// black water tanks
    pub tanks: Mesh,
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Counts {
    pub heaters: usize,
    pub tanks: usize,
    pub antennas: usize,
}

fn seg_dist(a: P2, b: P2, p: P2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = (dx * dx + dy * dy).max(1e-12);
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
    (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dy * t)
}

fn inside(ring: &[P2], p: P2) -> bool {
    let mut c = false;
    let n = ring.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + n - 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            c = !c;
        }
    }
    c
}

/// A box from its centre `c` (x, y), base height `z`, size (along, across, up) turned by `yaw`,
/// tilted about its along-axis by `tilt` radians (the far side up).
fn tilted_box(m: &mut Mesh, c: P3, size: P3, yaw: f64, tilt: f64) {
    let (sy, cy) = yaw.sin_cos();
    let (st, ct) = tilt.sin_cos();
    let at = |a: f64, b: f64, h: f64| {
        // tilt in the (across, up) plane, then turn
        let (b2, h2) = (b * ct - h * st, b * st + h * ct);
        [
            (c[0] + a * cy - b2 * sy) as f32,
            (c[1] + a * sy + b2 * cy) as f32,
            (c[2] + h2) as f32,
        ]
    };
    let (x, y, h) = (size[0] / 2.0, size[1] / 2.0, size[2]);
    let v = |i: usize| {
        let (a, b, k) = [
            (-x, -y, 0.0),
            (x, -y, 0.0),
            (x, y, 0.0),
            (-x, y, 0.0),
            (-x, -y, h),
            (x, -y, h),
            (x, y, h),
            (-x, y, h),
        ][i];
        at(a, b, k)
    };
    // counter-clockwise from outside: top, four sides
    m.quad(v(4), v(5), v(6), v(7));
    m.quad(v(0), v(1), v(5), v(4));
    m.quad(v(1), v(2), v(6), v(5));
    m.quad(v(2), v(3), v(7), v(6));
    m.quad(v(3), v(0), v(4), v(7));
}

/// A cylinder of radius `r` from `a` to `b` (6 sides, its far end closed when `cap`).
fn cylinder(m: &mut Mesh, a: P3, b: P3, r: f64, cap: bool) {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if l < 1e-6 {
        return;
    }
    let d = [d[0] / l, d[1] / l, d[2] / l];
    let up = if d[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let cross = |p: P3, q: P3| {
        [
            p[1] * q[2] - p[2] * q[1],
            p[2] * q[0] - p[0] * q[2],
            p[0] * q[1] - p[1] * q[0],
        ]
    };
    let u = cross(d, up);
    let ul = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
    let u = [u[0] / ul, u[1] / ul, u[2] / ul];
    let v = cross(d, u);
    let n = 6;
    let ring = |o: P3, k: usize| {
        let t = k as f64 / n as f64 * std::f64::consts::TAU;
        let (s, c) = t.sin_cos();
        [
            (o[0] + (u[0] * c + v[0] * s) * r) as f32,
            (o[1] + (u[1] * c + v[1] * s) * r) as f32,
            (o[2] + (u[2] * c + v[2] * s) * r) as f32,
        ]
    };
    for k in 0..n {
        m.quad(ring(a, k), ring(a, k + 1), ring(b, k + 1), ring(b, k));
    }
    if cap {
        let c = [b[0] as f32, b[1] as f32, b[2] as f32];
        for k in 0..n {
            m.tri(c, ring(b, k), ring(b, k + 1));
        }
    }
}

/// A solar water heater at `p` on a roof at height `z`, kept light (there are tens of
/// thousands in a city): the collector (2 x 1 m, tilted 40 degrees, facing south) as one
/// face, a back plate under its high edge, and the tank on top as a box.
fn heater(out: &mut Rooftop, p: P2, z: f64) {
    let tilt = 40f64.to_radians();
    let (lo, hi) = (z + 0.3, z + 0.3 + tilt.sin());
    let (s, n) = (p[1] - 0.5 * tilt.cos(), p[1] + 0.5 * tilt.cos());
    let v = |x: f64, y: f64, h: f64| [(p[0] + x) as f32, y as f32, h as f32];
    // the collector, facing up and south
    out.glass
        .quad(v(-1.0, s, lo), v(1.0, s, lo), v(1.0, n, hi), v(-1.0, n, hi));
    // the back plate from the roof to the collector's high edge, facing north
    out.metal
        .quad(v(1.0, n, z), v(-1.0, n, z), v(-1.0, n, hi), v(1.0, n, hi));
    // the tank: a long box on the high edge, its small ends left out
    let (y0, y1, t) = (n - 0.12, n + 0.33, hi + 0.45);
    out.metal.quad(
        v(-1.05, y0, t),
        v(1.05, y0, t),
        v(1.05, y1, t),
        v(-1.05, y1, t),
    );
    out.metal.quad(
        v(-1.05, y0, hi),
        v(1.05, y0, hi),
        v(1.05, y0, t),
        v(-1.05, y0, t),
    );
    out.metal.quad(
        v(1.05, y1, hi),
        v(-1.05, y1, hi),
        v(-1.05, y1, t),
        v(1.05, y1, t),
    );
}

/// Dress a flat roof `ring` (counter-clockwise or not) with courtyard `holes` at height `z`,
/// keeping 1.25 m off every edge (outer and courtyard) and off `avoid` (centre, radius: the
/// stairwell head). `seed` picks what goes
/// where. Returns what was put up.
pub fn dress(
    ring: &[P2],
    holes: &[Vec<P2>],
    z: f64,
    avoid: Option<(P2, f64)>,
    seed: u64,
    out: &mut Rooftop,
) -> Counts {
    let mut counts = Counts::default();
    let n = ring.len();
    if n < 3 {
        return counts;
    }
    let area = crate::mesh::signed_area(ring).abs();
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in ring {
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    let unit = |k: &str| crate::seed::unit(seed, k);
    // about one heater per 70 m² of roof (a flat's worth), at most eight
    let want = ((area / 70.0).round() as usize).clamp(1, 8);
    // spots on a 3 x 2.5 m grid, 1.2 m off the edge and clear of the stairwell head
    let clear_of = |r: &[P2], p: P2, d: f64| {
        (0..r.len()).all(|i| seg_dist(r[i], r[(i + 1) % r.len()], p) >= d)
    };
    let free = |p: P2, r: f64| {
        inside(ring, p)
            && clear_of(ring, p, r)
            && holes.iter().all(|h| !inside(h, p) && clear_of(h, p, r))
            && avoid.is_none_or(|(c, rad)| (p[0] - c[0]).hypot(p[1] - c[1]) >= rad + r)
    };
    let mut spots: Vec<P2> = Vec::new();
    let mut y = lo[1] + 1.5;
    while y < hi[1] - 1.0 {
        let mut x = lo[0] + 1.6;
        while x < hi[0] - 1.0 {
            if free([x, y], 1.25) {
                spots.push([x, y]);
            }
            x += 3.0;
        }
        y += 2.5;
    }
    // a fixed shuffle by the seed, so the same roof always gets the same spots
    let mut order: Vec<(u64, P2)> = spots
        .iter()
        .enumerate()
        .map(|(i, p)| {
            (
                crate::seed::key_xy(p[0], p[1]) ^ seed.rotate_left(i as u32 % 63),
                *p,
            )
        })
        .collect();
    order.sort_by_key(|x| x.0);
    for (i, (_, p)) in order.iter().enumerate() {
        if i < want {
            heater(out, *p, z);
            counts.heaters += 1;
        } else if i < want + 2 && unit(&format!("tank{i}")) < 0.6 {
            // a black water tank or two in the spots left over
            cylinder(
                &mut out.tanks,
                [p[0], p[1], z],
                [p[0], p[1], z + 1.1],
                0.55,
                true,
            );
            counts.tanks += 1;
        }
    }
    // a TV antenna on most roofs, near the stairwell head if there is one
    if unit("antenna") < 0.7 {
        // on top of the stairwell head (its middle), else mid-roof
        let p = avoid
            .map(|(c, _)| c)
            .unwrap_or([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]);
        let base = z + avoid.map_or(0.0, |_| 2.7);
        if inside(ring, p) && holes.iter().all(|h| !inside(h, p)) {
            tilted_box(
                &mut out.metal,
                [p[0], p[1], base],
                [0.05, 0.05, 2.5],
                0.0,
                0.0,
            );
            for (h, w) in [(2.0, 1.2), (2.3, 0.9)] {
                tilted_box(
                    &mut out.metal,
                    [p[0], p[1], base + h],
                    [w, 0.04, 0.04],
                    0.6,
                    0.0,
                );
            }
            counts.antennas += 1;
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_stands_over_a_courtyard() {
        // a 60 x 40 m block round a 20 x 20 m courtyard
        let ring = vec![[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]];
        let hole = vec![[20.0, 10.0], [40.0, 10.0], [40.0, 30.0], [20.0, 30.0]];
        let mut out = Rooftop::default();
        let c = dress(&ring, &[hole], 15.0, None, 7, &mut out);
        assert!(c.heaters > 0);
        for p in out
            .glass
            .positions
            .iter()
            .chain(&out.metal.positions)
            .chain(&out.tanks.positions)
        {
            let (x, y) = (p[0] as f64, p[1] as f64);
            assert!(
                !(x > 20.0 && x < 40.0 && y > 10.0 && y < 30.0),
                "{p:?} over the courtyard"
            );
        }
    }

    #[test]
    fn a_roof_gets_heaters_inside_and_clear_of_the_stair_head() {
        let ring = vec![[0.0, 0.0], [20.0, 0.0], [20.0, 14.0], [0.0, 14.0]];
        let mut out = Rooftop::default();
        let c = dress(&ring, &[], 12.0, Some(([10.0, 7.0], 2.5)), 42, &mut out);
        assert_eq!(c.heaters, 4, "280 m² of roof: four");
        // everything on the roof, inside its edge, nothing in the stair head
        for p in out.glass.positions.iter().chain(&out.tanks.positions) {
            assert!(
                p[0] > 0.0 && p[0] < 20.0 && p[1] > 0.0 && p[1] < 14.0,
                "{p:?}"
            );
            assert!(p[2] >= 12.0);
            let d = (p[0] as f64 - 10.0).hypot(p[1] as f64 - 7.0);
            assert!(d > 2.4, "{p:?} in the stair head");
        }
        // same seed, same roof
        let mut again = Rooftop::default();
        dress(&ring, &[], 12.0, Some(([10.0, 7.0], 2.5)), 42, &mut again);
        assert_eq!(out.glass.positions, again.glass.positions);
    }

    #[test]
    fn collectors_face_south_and_up() {
        let mut out = Rooftop::default();
        heater(&mut out, [0.0, 0.0], 0.0);
        // the collector's top face: normal up and towards the south (-y)
        let n = out.glass.normals[0];
        assert!(n[2] > 0.5 && n[1] < -0.3, "{n:?}");
    }
}
