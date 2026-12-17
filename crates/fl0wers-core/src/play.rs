//! Playground equipment: swings, slides, seesaws and climbing frames.
//!
//! Where the map places a piece (`playground=swing|slide|seesaw|climbingframe`) it stands
//! there. A playground area with none mapped inside gets a few pieces anyway, as a
//! playground has them by definition: about one per 60 m², at most six, a mix of kinds by
//! seed, centred at least 3 m in from its edge (a slide's chute, the longest reach,
//! stays inside) and 5.5 m apart. Painted steel in the usual red, yellow and blue.

use crate::mesh::Mesh;
use crate::power::beam;

type P2 = [f64; 2];
type P3 = [f64; 3];

/// The kinds of equipment, in the map's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Swing,
    Slide,
    Seesaw,
    Climbing,
}

impl Kind {
    pub fn from_tag(v: &str) -> Option<Kind> {
        Some(match v {
            "swing" | "basketswing" | "baby_swing" => Kind::Swing,
            "slide" => Kind::Slide,
            "seesaw" => Kind::Seesaw,
            "climbingframe" | "climbing_frame" | "structure" => Kind::Climbing,
            _ => return None,
        })
    }
}

/// The meshes equipment goes into: frames (red), seats and panels (yellow), slides and
/// planks (blue).
#[derive(Default)]
pub struct Play {
    pub frame: Mesh,
    pub panel: Mesh,
    pub slide: Mesh,
}

fn flat_box(m: &mut Mesh, c: P3, size: P3, at: &dyn Fn(P3) -> P3) {
    let (x, y, h) = (size[0] / 2.0, size[1] / 2.0, size[2]);
    let p = |a: f64, b: f64, k: f64| {
        let q = at([c[0] + a, c[1] + b, c[2] + k]);
        [q[0] as f32, q[1] as f32, q[2] as f32]
    };
    m.quad(p(-x, -y, h), p(x, -y, h), p(x, y, h), p(-x, y, h));
    m.quad(p(-x, -y, 0.0), p(x, -y, 0.0), p(x, -y, h), p(-x, -y, h));
    m.quad(p(x, -y, 0.0), p(x, y, 0.0), p(x, y, h), p(x, -y, h));
    m.quad(p(x, y, 0.0), p(-x, y, 0.0), p(-x, y, h), p(x, y, h));
    m.quad(p(-x, y, 0.0), p(-x, -y, 0.0), p(-x, -y, h), p(-x, y, h));
}

/// One piece at `p` on ground `g`, turned by `yaw`.
pub fn piece(out: &mut Play, kind: Kind, p: P2, g: f64, yaw: f64) {
    let (s, c) = yaw.sin_cos();
    let at = |q: P3| {
        [
            p[0] + q[0] * c - q[1] * s,
            p[1] + q[0] * s + q[1] * c,
            g + q[2],
        ]
    };
    let bar = |m: &mut Mesh, a: P3, b: P3, w: f64| beam(m, at(a), at(b), w);
    match kind {
        Kind::Swing => {
            // two A-frames and a top bar, two seats on chains
            for x in [-1.5, 1.5] {
                bar(&mut out.frame, [x, -0.9, 0.0], [x, 0.0, 2.2], 0.08);
                bar(&mut out.frame, [x, 0.9, 0.0], [x, 0.0, 2.2], 0.08);
            }
            bar(&mut out.frame, [-1.55, 0.0, 2.2], [1.55, 0.0, 2.2], 0.09);
            for x in [-0.6, 0.6] {
                for dx in [-0.2, 0.2] {
                    bar(
                        &mut out.frame,
                        [x + dx, 0.0, 2.2],
                        [x + dx, 0.0, 0.45],
                        0.02,
                    );
                }
                flat_box(&mut out.panel, [x, 0.0, 0.43], [0.48, 0.2, 0.04], &at);
            }
        }
        Kind::Slide => {
            // a platform on four legs, a ladder up one side, the slide down the other
            let h = 1.2;
            for (x, y) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                bar(&mut out.frame, [x, y, 0.0], [x, y, h + 0.8], 0.07);
            }
            flat_box(&mut out.panel, [0.0, 0.0, h], [1.0, 1.0, 0.06], &at);
            // side panels round the top
            flat_box(&mut out.panel, [0.0, 0.5, h], [1.0, 0.04, 0.7], &at);
            flat_box(&mut out.panel, [0.0, -0.5, h], [1.0, 0.04, 0.7], &at);
            // ladder on -x
            for y in [-0.25, 0.25] {
                bar(&mut out.frame, [-1.3, y, 0.0], [-0.5, y, h], 0.05);
            }
            for k in 1..5 {
                let t = k as f64 / 5.0;
                let x = -1.3 + 0.8 * t;
                bar(&mut out.frame, [x, -0.25, h * t], [x, 0.25, h * t], 0.03);
            }
            // the chute on +x: a tilted trough down to 0.3 m, 2.4 m out
            let (x0, x1, z0, z1, w) = (0.5, 2.9, h, 0.3, 0.25);
            let v = |x: f64, y: f64, z: f64| {
                let q = at([x, y, z]);
                [q[0] as f32, q[1] as f32, q[2] as f32]
            };
            out.slide
                .quad(v(x0, -w, z0), v(x1, -w, z1), v(x1, w, z1), v(x0, w, z0));
            for y in [-w, w] {
                out.slide.quad(
                    v(x0, y, z0),
                    v(x1, y, z1),
                    v(x1, y, z1 + 0.18),
                    v(x0, y, z0 + 0.18),
                );
                out.slide.quad(
                    v(x1, y, z1),
                    v(x0, y, z0),
                    v(x0, y, z0 + 0.18),
                    v(x1, y, z1 + 0.18),
                );
            }
            bar(
                &mut out.frame,
                [x1 - 0.2, 0.0, 0.0],
                [x1 - 0.2, 0.0, z1 + 0.15],
                0.06,
            );
        }
        Kind::Seesaw => {
            flat_box(&mut out.frame, [0.0, 0.0, 0.0], [0.25, 0.3, 0.45], &at);
            bar(&mut out.slide, [-1.6, 0.0, 0.2], [1.6, 0.0, 0.7], 0.22);
            for x in [-1.4, 1.4] {
                let z = 0.45 + 0.25 * x / 1.6;
                bar(&mut out.frame, [x, -0.18, z], [x, 0.18, z], 0.04);
            }
        }
        Kind::Climbing => {
            // a 2 x 2 x 1.8 m box of bars, with a middle level
            let (a, h) = (1.0, 1.8);
            let corners = [(-a, -a), (a, -a), (a, a), (-a, a)];
            for &(x, y) in &corners {
                bar(&mut out.frame, [x, y, 0.0], [x, y, h], 0.06);
            }
            for z in [0.9, h] {
                for k in 0..4 {
                    let (p0, p1) = (corners[k], corners[(k + 1) % 4]);
                    bar(&mut out.frame, [p0.0, p0.1, z], [p1.0, p1.1, z], 0.05);
                }
            }
            for x in [-0.5, 0.0, 0.5] {
                bar(&mut out.slide, [x, -a, h], [x, a, h], 0.04);
            }
        }
    }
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

fn seg_dist(a: P2, b: P2, p: P2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = (dx * dx + dy * dy).max(1e-12);
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
    (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dy * t)
}

/// Fill a playground area `ring` that has no equipment mapped: about one piece per 60 m² (at
/// most six), centred at least 3 m in from the edge and 5.5 m from each other, kinds and turns by seed; fewer where no more fit. `gz` is the ground. Returns how many were put up.
pub fn fill(ring: &[P2], gz: &dyn Fn(f64, f64) -> f64, out: &mut Play) -> usize {
    let n = ring.len();
    if n < 3 {
        return 0;
    }
    let area = crate::mesh::signed_area(ring).abs();
    let want = ((area / 60.0).floor() as usize).clamp(1, 6);
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in ring {
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    // candidate spots on a 1 m grid, kept when 3 m in from the edge
    let mut spots: Vec<(u64, P2)> = Vec::new();
    let mut y = lo[1] + 1.0;
    while y < hi[1] {
        let mut x = lo[0] + 1.0;
        while x < hi[0] {
            let p = [x, y];
            if inside(ring, p) && (0..n).all(|i| seg_dist(ring[i], ring[(i + 1) % n], p) >= 3.0) {
                spots.push((crate::seed::key_xy(x, y), p));
            }
            x += 1.0;
        }
        y += 1.0;
    }
    spots.sort_by_key(|s| s.0);
    let kinds = [Kind::Swing, Kind::Slide, Kind::Climbing, Kind::Seesaw];
    let mut placed: Vec<P2> = Vec::new();
    for (key, p) in spots {
        if placed.len() >= want {
            break;
        }
        if placed
            .iter()
            .any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 5.5)
        {
            continue;
        }
        let kind = kinds[(key % 4) as usize];
        let yaw = crate::seed::unit(key, "play.yaw") * std::f64::consts::PI;
        piece(out, kind, p, gz(p[0], p[1]), yaw);
        placed.push(p);
    }
    placed.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_playground_is_filled_inside_its_edge() {
        let ring = vec![[0.0, 0.0], [20.0, 0.0], [20.0, 15.0], [0.0, 15.0]];
        let mut out = Play::default();
        let n = fill(&ring, &|_, _| 0.0, &mut out);
        assert!(
            (3..=5).contains(&n),
            "300 m²: up to five pieces, as many as fit: {n}"
        );
        for p in out
            .frame
            .positions
            .iter()
            .chain(&out.panel.positions)
            .chain(&out.slide.positions)
        {
            assert!(
                p[0] > -0.5 && p[0] < 20.5 && p[1] > -0.5 && p[1] < 15.5,
                "{p:?}"
            );
            assert!(p[2] > -0.1 && p[2] < 2.5);
        }
        // same place, same playground
        let mut again = Play::default();
        fill(&ring, &|_, _| 0.0, &mut again);
        assert_eq!(out.frame.positions, again.frame.positions);
    }

    #[test]
    fn map_words_pick_the_kind() {
        assert_eq!(Kind::from_tag("swing"), Some(Kind::Swing));
        assert_eq!(Kind::from_tag("slide"), Some(Kind::Slide));
        assert_eq!(Kind::from_tag("climbingframe"), Some(Kind::Climbing));
        assert_eq!(Kind::from_tag("sandpit"), None);
    }
}
