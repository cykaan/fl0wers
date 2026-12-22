// SPDX-License-Identifier: MIT OR Apache-2.0
//! A hipped roof on a footprint of any shape, courtyards included: every wall gets a plane of
//! the same pitch, and they meet in hips, valleys and ridges as a roofer would build them.
//!
//! The outline is moved inward at one speed (the straight skeleton's wavefront). An edge that
//! shrinks to nothing is a hip's end; an inward corner that runs into a wall opposite splits
//! the outline in two, or joins a courtyard to it. What each edge sweeps between two such
//! events is a flat piece of its plane. A roof deeper than `most` stops there with a flat top.
//!
//! The pieces must cover the footprint exactly; where rounding makes them not, there is no
//! roof (None) and the caller keeps the flat one.

use crate::mesh;
use std::collections::BTreeMap;

type P2 = [f64; 2];

/// Outlines with more corners than this stay flat (no house has them, and it would be slow).
const MOST_CORNERS: usize = 120;
const EPS: f64 = 1e-7;

/// A piece of roof: corners (counter-clockwise from above) with how far each lies in from the
/// walls: times the pitch, its height.
pub type Piece = Vec<(P2, f64)>;

#[derive(Debug)]
pub struct Roof {
    pub sides: Vec<Piece>,
    /// Outlines of the flat top (outer rings counter-clockwise, holes clockwise), if cut off.
    pub top: Vec<Vec<P2>>,
    /// How deep the roof goes: the largest distance in from the walls.
    pub depth: f64,
}

#[derive(Clone, Copy)]
struct Edge {
    dir: P2,
    n: P2, // inward
    c: f64,
}

#[derive(Clone, Copy)]
struct Corner {
    id: usize,
    p: P2,
    v: P2,
    /// The edge before it and the one it begins.
    before: usize,
    edge: usize,
}

struct Open {
    a: P2,
    b: P2,
    va: P2,
    vb: P2,
    t: f64,
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn ahead(p: P2, v: P2, dt: f64) -> P2 {
    [p[0] + v[0] * dt, p[1] + v[1] * dt]
}

/// How a corner between two edges moves while both move inward by one metre a step.
fn speed(a: &Edge, b: &Edge) -> P2 {
    let k = cross(a.n, b.n);
    if k.abs() < 1e-6 {
        return a.n; // one wall in two pieces
    }
    [(b.n[1] - a.n[1]) / k, (a.n[0] - b.n[0]) / k]
}

enum Event {
    /// The edge from this corner to the next is gone.
    Gone(usize, usize),
    /// The corner (loop, index) runs into the edge (loop, index).
    Hits((usize, usize), (usize, usize)),
}

/// The roof over `outer` (counter-clockwise) with `holes` (clockwise), at most `most` deep.
pub fn roof(outer: &[P2], holes: &[Vec<P2>], most: f64) -> Option<Roof> {
    let rings: Vec<&[P2]> = std::iter::once(outer)
        .chain(holes.iter().map(|h| &h[..]))
        .collect();
    let total: usize = rings.iter().map(|r| r.len()).sum();
    if outer.len() < 3 || total > MOST_CORNERS {
        return None;
    }
    let mut edges: Vec<Edge> = Vec::new();
    let mut loops: Vec<Vec<Corner>> = Vec::new();
    let mut next_id = 0;
    for ring in &rings {
        let (n, first) = (ring.len(), edges.len());
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            if l < 1e-4 {
                return None;
            }
            let dir = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            let nrm = [-dir[1], dir[0]];
            edges.push(Edge {
                dir,
                n: nrm,
                c: dot(nrm, a),
            });
        }
        loops.push(
            (0..n)
                .map(|i| {
                    let (before, edge) = (first + (i + n - 1) % n, first + i);
                    next_id += 1;
                    Corner {
                        id: next_id,
                        p: ring[i],
                        v: speed(&edges[before], &edges[edge]),
                        before,
                        edge,
                    }
                })
                .collect(),
        );
    }
    let mut out = Roof {
        sides: Vec::new(),
        top: Vec::new(),
        depth: 0.0,
    };
    let mut open: BTreeMap<(usize, usize, usize), Open> = BTreeMap::new();
    let mut t = 0.0;
    let shut = |o: &Open, now: f64, sides: &mut Vec<Piece>| {
        let dt = now - o.t;
        if dt <= EPS {
            return;
        }
        let (c, d) = (ahead(o.b, o.vb, dt), ahead(o.a, o.va, dt));
        let near = |p: P2, q: P2| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-5;
        let mut piece = vec![(o.a, o.t), (o.b, o.t)];
        piece.push((c, now));
        if !near(c, d) {
            piece.push((d, now));
        }
        if near(o.a, o.b) {
            piece.remove(1);
        }
        if piece.len() > 2 {
            sides.push(piece);
        }
    };
    for _ in 0..(6 * total + 20) {
        // the pieces being swept: begin the new ones, finish those whose ends changed
        let mut now = BTreeMap::new();
        for l in &loops {
            for (i, a) in l.iter().enumerate() {
                let b = &l[(i + 1) % l.len()];
                now.insert((a.edge, a.id, b.id), (a.p, b.p, a.v, b.v));
            }
        }
        open.retain(|k, o| {
            let stays = now.contains_key(k);
            if !stays {
                shut(o, t, &mut out.sides);
            }
            stays
        });
        for (k, (a, b, va, vb)) in now {
            open.entry(k).or_insert(Open { a, b, va, vb, t });
        }
        if loops.is_empty() {
            break;
        }

        // the next event
        let mut first: Option<(f64, Event)> = None;
        let mut offer = |dt: f64, e: Event| {
            if first.as_ref().is_none_or(|f| dt < f.0) {
                first = Some((dt, e));
            }
        };
        for (li, l) in loops.iter().enumerate() {
            let n = l.len();
            for i in 0..n {
                let (a, b) = (&l[i], &l[(i + 1) % n]);
                let d = edges[a.edge].dir;
                let len = dot([b.p[0] - a.p[0], b.p[1] - a.p[1]], d);
                let rate = dot([b.v[0] - a.v[0], b.v[1] - a.v[1]], d);
                if len < 1e-6 {
                    offer(0.0, Event::Gone(li, i));
                } else if rate < -1e-9 {
                    offer(len / -rate, Event::Gone(li, i));
                }
                // an inward corner against every wall
                if cross(edges[a.before].dir, edges[a.edge].dir) > -1e-6 {
                    continue;
                }
                for (lj, m) in loops.iter().enumerate() {
                    for (j, w) in m.iter().enumerate() {
                        if w.edge == a.edge || w.edge == a.before {
                            continue;
                        }
                        let e = &edges[w.edge];
                        let far = dot(e.n, a.p) - e.c - t;
                        let close = 1.0 - dot(e.n, a.v);
                        if close <= 1e-9 || far < -1e-6 {
                            continue;
                        }
                        let dt = (far / close).max(0.0);
                        let hit = ahead(a.p, a.v, dt);
                        let x = &m[(j + 1) % m.len()];
                        let (p, q) = (ahead(w.p, w.v, dt), ahead(x.p, x.v, dt));
                        let s = dot([hit[0] - p[0], hit[1] - p[1]], e.dir);
                        let len = dot([q[0] - p[0], q[1] - p[1]], e.dir);
                        if s >= -1e-6 && s <= len + 1e-6 {
                            offer(dt, Event::Hits((li, i), (lj, j)));
                        }
                    }
                }
            }
        }
        let (dt, event) = first?;
        if t + dt >= most {
            let dt = most - t;
            t = most;
            for l in &mut loops {
                l.iter_mut().for_each(|c| c.p = ahead(c.p, c.v, dt));
                out.top.push(l.iter().map(|c| c.p).collect());
            }
            for o in open.values() {
                shut(o, t, &mut out.sides);
            }
            open.clear();
            loops.clear();
            break;
        }
        t += dt;
        for l in &mut loops {
            l.iter_mut().for_each(|c| c.p = ahead(c.p, c.v, dt));
        }
        let mut corner = |p: P2, before: usize, edge: usize| {
            next_id += 1;
            Corner {
                id: next_id,
                p,
                v: speed(&edges[before], &edges[edge]),
                before,
                edge,
            }
        };
        match event {
            Event::Gone(li, i) => {
                let l = &mut loops[li];
                let n = l.len();
                let (a, b) = (l[i], l[(i + 1) % n]);
                l[(i + 1) % n] = corner(b.p, a.before, b.edge);
                l.remove(i);
            }
            Event::Hits((li, i), (lj, j)) => {
                let l = loops[li].clone();
                let n = l.len();
                let a = l[i];
                if li == lj {
                    // the outline falls in two
                    let mut one = vec![corner(a.p, l[j].edge, a.edge)];
                    let mut k = (i + 1) % n;
                    while k != (j + 1) % n {
                        one.push(l[k]);
                        k = (k + 1) % n;
                    }
                    let mut two = vec![corner(a.p, a.before, l[j].edge)];
                    while k != i {
                        two.push(l[k]);
                        k = (k + 1) % n;
                    }
                    loops[li] = one;
                    loops.push(two);
                } else {
                    // a courtyard's edge has reached another wall: one outline from here
                    let m = loops[lj].clone();
                    let mut one = vec![corner(a.p, m[j].edge, a.edge)];
                    one.extend((1..n).map(|k| l[(i + k) % n]));
                    one.push(corner(a.p, a.before, m[j].edge));
                    one.extend((1..=m.len()).map(|k| m[(j + k) % m.len()]));
                    loops[li] = one;
                    loops.remove(lj);
                }
            }
        }
        loops.retain(|l| {
            l.len() > 2 && {
                let r: Vec<P2> = l.iter().map(|c| c.p).collect();
                mesh::signed_area(&r).abs() > 1e-6
            }
        });
    }
    if !loops.is_empty() || !open.is_empty() {
        return None;
    }
    out.depth = t;
    // everything covered once
    let flat = |p: &Piece| mesh::signed_area(&p.iter().map(|c| c.0).collect::<Vec<_>>());
    let want: f64 = rings.iter().map(|r| mesh::signed_area(r)).sum();
    let top: f64 = out.top.iter().map(|r| mesh::signed_area(r)).sum();
    let sides: f64 = out.sides.iter().map(|p| flat(p).abs()).sum();
    let bad = out
        .sides
        .iter()
        .any(|p| flat(p) < -1e-4 || p.iter().any(|c| !(c.0[0] + c.0[1] + c.1).is_finite()));
    (!bad && (sides + top - want).abs() < 0.004 * want.abs() + 0.01).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    }

    #[test]
    fn a_rectangle_gets_the_plain_hipped_roof() {
        let r = roof(&rect(0.0, 0.0, 20.0, 10.0), &[], 99.0).unwrap();
        assert!((r.depth - 5.0).abs() < 1e-6 && r.top.is_empty());
        // the ridge runs from 5 to 15 along the middle
        for want in [[5.0, 5.0], [15.0, 5.0]] {
            let hit = |c: &(P2, f64)| {
                (c.0[0] - want[0]).hypot(c.0[1] - want[1]) < 1e-6 && (c.1 - 5.0).abs() < 1e-6
            };
            assert!(r.sides.iter().flatten().any(hit), "{want:?}");
        }
        assert_eq!(r.sides.len(), 4);
    }

    #[test]
    fn houses_with_wings_and_courts_are_covered() {
        let l = vec![
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 8.0],
            [9.0, 8.0],
            [9.0, 22.0],
            [0.0, 22.0],
        ];
        let r = roof(&l, &[], 99.0).unwrap();
        assert!((3.9..6.0).contains(&r.depth), "{}", r.depth);
        // an H: two inward corners a side meet across the middle
        let h = vec![
            [0.0, 0.0],
            [8.0, 0.0],
            [8.0, 9.0],
            [16.0, 9.0],
            [16.0, 0.0],
            [24.0, 0.0],
            [24.0, 24.0],
            [16.0, 24.0],
            [16.0, 15.0],
            [8.0, 15.0],
            [8.0, 24.0],
            [0.0, 24.0],
        ];
        assert!(roof(&h, &[], 99.0).is_some());
        // round a court, the four wings meet in a ring of ridges
        let mut court = rect(8.0, 9.0, 22.0, 21.0);
        court.reverse();
        let r = roof(&rect(0.0, 0.0, 30.0, 30.0), &[court], 99.0).unwrap();
        assert!((4.0..=6.5).contains(&r.depth), "{}", r.depth);
        // too deep: cut off flat
        let r = roof(&rect(0.0, 0.0, 40.0, 40.0), &[], 6.0).unwrap();
        assert!((mesh::signed_area(&r.top[0]) - 28.0 * 28.0).abs() < 1e-6 && r.depth == 6.0);
    }

    #[test]
    fn crooked_outlines_come_out_whole_or_not_at_all() {
        // stars and teeth of every kind: the cover is checked inside, and most must work
        let mut fine = 0;
        for k in 0..300u64 {
            let n = 5 + (k % 14) as usize;
            let ring: Vec<P2> = (0..n)
                .map(|i| {
                    let a = (i as f64
                        + 0.6 * crate::seed::unit(crate::seed::key_xy(k as f64, i as f64), "a"))
                        / n as f64
                        * std::f64::consts::TAU;
                    let d =
                        6.0 + 9.0 * crate::seed::unit(crate::seed::key_xy(k as f64, i as f64), "r");
                    [d * a.cos(), d * a.sin()]
                })
                .collect();
            fine += roof(&ring, &[], 99.0).is_some() as usize;
        }
        assert!(fine >= 285, "{fine} of 300");
    }
}
