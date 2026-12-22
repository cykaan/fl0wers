// SPDX-License-Identifier: MIT OR Apache-2.0
//! Suspension and cable-stayed bridges: the cables, and a main span without pillars.
//!
//! The map gives the deck (`bridge:structure=suspension` or `cable-stayed` on the road or the
//! rails) and the towers (areas with a height, `bridge:support=pylon` or a tall slim building
//! part, on the line of the deck). The cables run between the two, so their course follows:
//! a suspension bridge's main cable hangs from tower top to tower top, down to just over the
//! deck in the middle, and goes down to the deck behind the towers; hangers drop from it.
//! Stays go straight from the tower to the deck. How many there are is not in the map.

use crate::build::Projection;
use crate::mesh::{self, Mesh};
use crate::osm::{OsmData, Tags};
use crate::power::beam;

type P2 = [f64; 2];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Suspension,
    Stayed,
}

pub fn kind(t: &Tags) -> Option<Kind> {
    // (`bridge=suspension` is the older way to say it)
    let old = t.get("bridge").filter(|v| v.starts_with(['s', 'c']));
    match t.get("bridge:structure").or(old).map(String::as_str)? {
        "suspension" => Some(Kind::Suspension),
        "cable-stayed" | "cable_stayed" => Some(Kind::Stayed),
        _ => None,
    }
}

/// One place where towers stand: how far along the bridge, how far to either side, how high.
#[derive(Clone, Copy, Debug)]
pub struct Tower {
    pub s: f64,
    pub left: f64,
    pub right: f64,
    pub top: f64,
}

/// A bridge hung from towers. `o` is the start of its axis and `d` its direction.
#[derive(Debug)]
pub struct Hung {
    pub kind: Kind,
    o: P2,
    d: P2,
    /// The ends of the deck along the axis.
    from: f64,
    to: f64,
    pub towers: Vec<Tower>,
    /// Where along it a piece of the deck opens (Tower Bridge): nothing hangs over that.
    opens: Vec<f64>,
}

/// Towers this near to each other along the deck are the legs of one.
const ONE: f64 = 40.0;
/// Nothing lower than this holds up a deck by cables.
const LOWEST: f64 = 25.0;

impl Hung {
    /// Along the axis, and to its left.
    fn place(&self, p: P2) -> (f64, f64) {
        let v = [p[0] - self.o[0], p[1] - self.o[1]];
        (
            v[0] * self.d[0] + v[1] * self.d[1],
            v[1] * self.d[0] - v[0] * self.d[1],
        )
    }
    fn at(&self, s: f64, side: f64) -> P2 {
        [
            self.o[0] + self.d[0] * s - self.d[1] * side,
            self.o[1] + self.d[1] * s + self.d[0] * side,
        ]
    }

    /// Whether the deck hangs at `p`: no pillar stands there.
    pub fn hangs(&self, p: P2) -> bool {
        let (s, side) = self.place(p);
        let (Some(a), Some(b)) = (self.towers.first(), self.towers.last()) else {
            return false;
        };
        let out = match self.kind {
            Kind::Suspension => 0.0,
            Kind::Stayed => self.reach(0),
        };
        side.abs() < 40.0 && s > a.s - out && s < b.s + out
    }

    /// Whether an outline reaches from one leg of a tower to the other, over the deck.
    pub fn across(&self, ring: &[P2]) -> bool {
        let side: Vec<f64> = ring.iter().map(|p| self.place(*p).1).collect();
        let (lo, hi) = side
            .iter()
            .fold((f64::MAX, f64::MIN), |(a, b), s| (a.min(*s), b.max(*s)));
        let (s, mid) = self.place(crate::roof::centroid(ring));
        hi - lo > 15.0
            && self
                .towers
                .iter()
                .any(|t| (t.s - s).abs() < ONE && ((t.left + t.right) / 2.0 - mid).abs() < 5.0)
    }

    /// Whether what stands at `p`, `high` metres tall, is one of its towers: no windows.
    pub fn is_tower(&self, p: P2, high: f64) -> bool {
        let (s, side) = self.place(p);
        high >= LOWEST
            && self
                .towers
                .iter()
                .any(|t| (t.s - s).abs() < ONE && side > t.right - 1.0 && side < t.left + 1.0)
    }

    /// How far the stays of a tower go: half way to the next, or half its height again.
    fn reach(&self, i: usize) -> f64 {
        let s = self.towers[i].s;
        self.towers
            .iter()
            .map(|t| (t.s - s).abs() / 2.0)
            .filter(|d| *d > 1.0)
            .fold(f64::MAX, f64::min)
            .min(self.towers[i].top * 2.2)
    }
}

/// The hung bridges of the map. `height` reads a height tag in metres.
pub fn find(osm: &OsmData, proj: &Projection, height: &dyn Fn(&Tags) -> Option<f64>) -> Vec<Hung> {
    let line = |refs: &[i64]| -> Option<Vec<P2>> {
        refs.iter()
            .map(|r| osm.nodes.get(r).map(|n| proj.xy(n.lat, n.lon)))
            .collect()
    };
    // the outline of the bridge may say it for the roads on it (Brooklyn)
    let outlines: Vec<(Kind, Vec<P2>)> = osm
        .ways
        .iter()
        .filter(|w| w.tags.get("man_made").map(String::as_str) == Some("bridge"))
        .filter(|w| w.refs.len() >= 4 && w.refs.first() == w.refs.last())
        .filter_map(|w| Some((kind(&w.tags)?, line(&w.refs[1..])?)))
        .collect();
    let mut decks: Vec<(Kind, Vec<P2>)> = osm
        .ways
        .iter()
        .filter(|w| w.tags.contains_key("highway") || w.tags.contains_key("railway"))
        .filter(|w| w.tags.get("bridge").is_some_and(|b| b != "no"))
        .filter_map(|w| {
            let l = line(&w.refs)?;
            let k = kind(&w.tags).or_else(|| {
                let (a, b) = (l.first()?, l.last()?);
                let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                let on = |r: &[P2]| crate::roof::contains(r, mid);
                outlines.iter().find(|(_, r)| on(r)).map(|(k, _)| *k)
            })?;
            Some((k, l))
        })
        .filter(|(_, l)| l.len() >= 2)
        .collect();
    let long = |l: &[P2]| (l[l.len() - 1][0] - l[0][0]).hypot(l[l.len() - 1][1] - l[0][1]);
    decks.sort_by(|a, b| long(&b.1).total_cmp(&long(&a.1)));
    let mut out: Vec<Hung> = Vec::new();
    for (kind, l) in decks {
        // the other carriageway, or the next piece of it, of a bridge already begun
        if let Some(h) = out.iter_mut().find(|h| {
            h.kind == kind
                && l.iter().all(|p| {
                    let (s, side) = h.place(*p);
                    side.abs() < 40.0 && s > h.from - 100.0 && s < h.to + 100.0
                })
        }) {
            for p in &l {
                let s = h.place(*p).0;
                h.from = h.from.min(s);
                h.to = h.to.max(s);
            }
            continue;
        }
        let n = long(&l);
        if n < 60.0 {
            continue;
        }
        let (a, b) = (l[0], l[l.len() - 1]);
        out.push(Hung {
            kind,
            o: a,
            d: [(b[0] - a[0]) / n, (b[1] - a[1]) / n],
            from: 0.0,
            to: n,
            towers: Vec::new(),
            opens: Vec::new(),
        });
    }
    if out.is_empty() {
        return out;
    }
    for w in &osm.ways {
        let t = &w.tags;
        let says = t.contains_key("bridge:support")
            || matches!(t.get("man_made").map(String::as_str), Some("pylon"));
        let slim = t.contains_key("building:part")
            || matches!(t.get("man_made").map(String::as_str), Some("tower"))
            || matches!(
                t.get("building").map(String::as_str),
                Some("tower" | "support_tower" | "pylon" | "bridge")
            );
        if !(says || slim) || w.refs.len() < 4 || w.refs.first() != w.refs.last() {
            continue;
        }
        let Some(top) = height(t).filter(|h| *h >= LOWEST) else {
            continue;
        };
        let Some(ring) = line(&w.refs[..w.refs.len() - 1]) else {
            continue;
        };
        // (the stone towers of Brooklyn stand on 800 m²)
        if mesh::signed_area(&ring).abs() > if says { 1500.0 } else { 600.0 } {
            continue;
        }
        for h in &mut out {
            let at: Vec<(f64, f64)> = ring.iter().map(|p| h.place(*p)).collect();
            let s = at.iter().map(|a| a.0).sum::<f64>() / at.len() as f64;
            let left = at.iter().map(|a| a.1).fold(f64::MIN, f64::max);
            let right = at.iter().map(|a| a.1).fold(f64::MAX, f64::min);
            if s < h.from - 20.0 || s > h.to + 20.0 || left.abs().max(right.abs()) > 60.0 {
                continue;
            }
            match h.towers.iter_mut().find(|t| (t.s - s).abs() < ONE) {
                Some(t) => {
                    t.left = t.left.max(left);
                    t.right = t.right.min(right);
                    t.top = t.top.max(top);
                }
                None => h.towers.push(Tower {
                    s,
                    left,
                    right,
                    top,
                }),
            }
        }
    }
    for w in &osm.ways {
        let t = &w.tags;
        let moves = t.contains_key("bridge:movable")
            || t.get("bridge").map(String::as_str) == Some("movable");
        if !moves || !(t.contains_key("highway") || t.contains_key("railway")) {
            continue;
        }
        let Some(l) = line(&w.refs).filter(|l| l.len() >= 2) else {
            continue;
        };
        let (a, b) = (l[0], l[l.len() - 1]);
        for h in &mut out {
            let (s, side) = h.place([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
            if side.abs() < 20.0 {
                h.opens.push(s);
            }
        }
    }
    for h in &mut out {
        h.towers.sort_by(|a, b| a.s.total_cmp(&b.s));
    }
    out.retain(|h| h.towers.len() >= if h.kind == Kind::Suspension { 2 } else { 1 });
    out
}

/// The girder a hung deck rests on, as wide as the cables stand apart: the lanes in the map
/// are two strips with a gap, and the hangers would end in the air beside them.
pub fn girder(h: &Hung, deck: &dyn Fn(P2) -> Option<f64>, m: &mut Mesh) {
    let wide = h
        .towers
        .iter()
        .map(|t| t.left - t.right)
        .fold(0.0, f64::max);
    if wide < 9.0 {
        return;
    }
    let left = h.towers.iter().map(|t| t.left).sum::<f64>() / h.towers.len() as f64;
    let right = h.towers.iter().map(|t| t.right).sum::<f64>() / h.towers.len() as f64;
    let n = ((h.to - h.from) / 10.0).ceil().max(1.0) as usize;
    let at = |k: usize| h.from + (h.to - h.from) * k as f64 / n as f64;
    // just under the lanes, so that they lie on it
    let level = |k: usize| {
        let s = at(k).clamp(h.from + 0.5, h.to - 0.5);
        [0.0, 6.0, -6.0, 12.0, -12.0, 18.0, -18.0]
            .iter()
            .find_map(|side| deck(h.at(s, *side)))
            .map(|z| z - 0.06)
    };
    const DEEP: f64 = 1.6;
    for k in 0..n {
        let (Some(z0), Some(z1)) = (level(k), level(k + 1)) else {
            continue;
        };
        let p = |k: usize, side: f64, z: f64| {
            let q = h.at(at(k), side);
            [q[0] as f32, q[1] as f32, z as f32]
        };
        let (a, b) = (k, k + 1);
        // top, underside and the two edges
        m.quad(
            p(a, right, z0),
            p(b, right, z1),
            p(b, left, z1),
            p(a, left, z0),
        );
        let (y0, y1) = (z0 - DEEP, z1 - DEEP);
        m.quad(
            p(a, left, y0),
            p(b, left, y1),
            p(b, right, y1),
            p(a, right, y0),
        );
        m.quad(
            p(a, right, y0),
            p(b, right, y1),
            p(b, right, z1),
            p(a, right, z0),
        );
        m.quad(
            p(b, left, y1),
            p(a, left, y0),
            p(a, left, z0),
            p(b, left, z1),
        );
    }
}

/// The cables of a bridge. `deck` gives the top of the deck near a point, `gz` the ground.
pub fn draw(
    h: &Hung,
    deck: &dyn Fn(P2) -> Option<f64>,
    gz: &dyn Fn(f64, f64) -> f64,
    m: &mut Mesh,
) -> usize {
    // the deck's height at a place along the bridge: wherever across it a carriageway lies
    let floor = |s: f64| -> Option<f64> {
        [0.0, 6.0, -6.0, 12.0, -12.0, 18.0, -18.0, 26.0, -26.0]
            .iter()
            .find_map(|side| deck(h.at(s, *side)))
    };
    let p3 = |s: f64, side: f64, z: f64| {
        let p = h.at(s, side);
        [p[0], p[1], z]
    };
    let top = |t: &Tower| {
        let p = h.at(t.s, (t.left + t.right) / 2.0);
        gz(p[0], p[1]) + t.top
    };
    // a cable plane over each leg, or one where the tower is a single slim mast
    let planes = |t: &Tower| -> Vec<f64> {
        if t.left - t.right < 9.0 {
            vec![(t.left + t.right) / 2.0]
        } else {
            vec![t.left - 1.5, t.right + 1.5]
        }
    };
    let mut n = 0;
    match h.kind {
        Kind::Suspension => {
            for pair in h.towers.windows(2) {
                let (a, b) = (&pair[0], &pair[1]);
                if h.opens.iter().any(|s| *s > a.s && *s < b.s) {
                    continue;
                }
                let span = b.s - a.s;
                let (za, zb) = (top(a), top(b));
                let Some(low) = floor((a.s + b.s) / 2.0) else {
                    continue;
                };
                if za.min(zb) < low + 10.0 {
                    continue;
                }
                let sides = planes(a);
                let far = planes(b);
                if sides.len() != far.len() {
                    continue;
                }
                for (x, y) in sides.iter().zip(&far) {
                    // a parabola through both tops, just clear of the deck in the middle
                    let sag = (za + zb) / 2.0 - (low + 2.5);
                    let on = |f: f64| {
                        let z = za + (zb - za) * f - 4.0 * sag * f * (1.0 - f);
                        p3(a.s + span * f, x + (y - x) * f, z)
                    };
                    const N: usize = 48;
                    for k in 0..N {
                        beam(
                            m,
                            on(k as f64 / N as f64),
                            on((k + 1) as f64 / N as f64),
                            0.9,
                        );
                    }
                    n += 1;
                    let count = (span / (span / 60.0).clamp(8.0, 20.0)).round() as usize;
                    for k in 1..count {
                        let f = k as f64 / count as f64;
                        let p = on(f);
                        if let Some(z) = floor(a.s + span * f).filter(|z| p[2] > z + 1.0) {
                            beam(m, p, [p[0], p[1], z], 0.25);
                            n += 1;
                        }
                    }
                }
            }
            // down to the anchorages behind the first and the last tower
            let (a, b) = (h.towers[0], h.towers[h.towers.len() - 1]);
            // (where the middle opens, the spans beside it are the ones that hang)
            let part = if h.opens.is_empty() { 0.45 } else { 1.2 };
            let side = part * (h.towers[1].s - a.s);
            for (t, end) in [(a, h.from.max(a.s - side)), (b, h.to.min(b.s + side))] {
                if (end - t.s).abs() < 20.0 {
                    continue;
                }
                let g = h.at(end, 0.0);
                let z = floor(end).unwrap_or_else(|| gz(g[0], g[1]));
                for x in planes(&t) {
                    beam(m, p3(t.s, x, top(&t)), p3(end, x, z), 0.9);
                    n += 1;
                }
            }
        }
        Kind::Stayed => {
            for (i, t) in h.towers.iter().enumerate() {
                let (z, reach) = (top(t), h.reach(i));
                for x in planes(t) {
                    for way in [-1.0, 1.0] {
                        let count = ((reach - 12.0) / 9.0).floor().max(0.0) as usize;
                        for k in 0..=count {
                            let s = t.s + way * (12.0 + k as f64 * 9.0);
                            if s < h.from || s > h.to {
                                continue;
                            }
                            let Some(low) = floor(s).filter(|low| z > low + 10.0) else {
                                continue;
                            };
                            // the far ones from the top, the near ones from lower down
                            let f = k as f64 / count.max(1) as f64;
                            let from = z - 1.0 - (1.0 - f) * 0.3 * (z - low);
                            beam(m, p3(t.s, x, from), p3(s, x, low), 0.3);
                            n += 1;
                        }
                    }
                }
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hung(kind: Kind) -> Hung {
        let tower = |s| Tower {
            s,
            left: 17.0,
            right: -17.0,
            top: 155.0,
        };
        Hung {
            kind,
            o: [0.0, 0.0],
            d: [1.0, 0.0],
            from: -200.0,
            to: 1200.0,
            towers: vec![tower(0.0), tower(1000.0)],
            opens: Vec::new(),
        }
    }

    #[test]
    fn the_main_cable_hangs_to_just_over_the_deck() {
        let h = hung(Kind::Suspension);
        let mut m = Mesh::default();
        let n = draw(&h, &|_| Some(60.0), &|_, _| 0.0, &mut m);
        // two cables, about sixty hangers each, four cables behind the towers
        assert!((110..140).contains(&n), "{n}");
        let (lo, hi) = m.bounds().unwrap();
        assert!((hi[2] - 155.0).abs() < 1.0 && lo[2] > 59.0);
        // over the middle of the span the cable is close to the deck, none is higher
        let mid = m
            .positions
            .iter()
            .filter(|p| (p[0] - 500.0).abs() < 30.0)
            .fold(f32::MIN, |a, p| a.max(p[2]));
        assert!((62.0..66.0).contains(&mid), "{mid}");
        assert!(h.hangs([500.0, 5.0]) && !h.hangs([-100.0, 0.0]) && !h.hangs([500.0, 90.0]));
    }

    #[test]
    fn nothing_hangs_over_a_deck_that_opens() {
        let mut h = hung(Kind::Suspension);
        h.opens.push(500.0);
        let mut m = Mesh::default();
        // the four cables behind the towers are left
        assert_eq!(draw(&h, &|_| Some(60.0), &|_, _| 0.0, &mut m), 4);
        assert!(m.positions.iter().all(|p| p[0] < 5.0 || p[0] > 995.0));
    }

    #[test]
    fn stays_fan_out_from_each_tower() {
        let h = hung(Kind::Stayed);
        let mut m = Mesh::default();
        let n = draw(&h, &|_| Some(60.0), &|_, _| 0.0, &mut m);
        assert!(n > 100);
        assert!(m.positions.iter().all(|p| p[2] > 59.0 && p[2] < 155.5));
        let mut g = Mesh::default();
        girder(&h, &|_| Some(60.0), &mut g);
        let (lo, hi) = g.bounds().unwrap();
        assert!(hi[2] < 60.0 && lo[2] > 58.0 && hi[1] - lo[1] == 34.0);
        // it faces up on top
        assert!(g.normals[0][2] > 0.9);
        // no deck there: nothing to hold
        let mut none = Mesh::default();
        assert_eq!(draw(&h, &|_| None, &|_, _| 0.0, &mut none), 0);
        assert!(none.indices.is_empty());
    }
}
