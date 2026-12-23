// SPDX-License-Identifier: MIT OR Apache-2.0
//! Wide waters of which the map area holds only a piece of the shore.
//!
//! A river such as the Thames, or Sydney's harbour, is one relation of many shore lines. A
//! map of a few hundred metres comes with the lines that cross it and not the rest, so the
//! outline does not close, and the water was left out. Here the lines are cut at the edge of
//! the map and closed along it. That gives two answers, one bank side or the other: the water
//! is the one with no buildings and streets on it.

type P2 = [f64; 2];
type Rings = Vec<Vec<P2>>;

/// How far round the box (from its lower left corner, counter-clockwise) a point on its edge
/// lies; None where it is not on the edge.
fn round(p: P2, q: [f64; 4]) -> Option<f64> {
    const E: f64 = 1e-3;
    let (w, h) = (q[2] - q[0], q[3] - q[1]);
    if (p[1] - q[1]).abs() < E {
        Some(p[0] - q[0])
    } else if (p[0] - q[2]).abs() < E {
        Some(w + p[1] - q[1])
    } else if (p[1] - q[3]).abs() < E {
        Some(w + h + q[2] - p[0])
    } else if (p[0] - q[0]).abs() < E {
        Some(2.0 * w + h + q[3] - p[1])
    } else {
        None
    }
}

/// The two ways to close shore lines (`lines`, joined end to end) at the edge of the box `q`,
/// each a set of outlines, and the shores that lie in it whole. None where no line crosses
/// the box, or one ends inside it: then a piece is missing in the map itself.
pub fn close(lines: &[Vec<P2>], q: [f64; 4]) -> Option<([Rings; 2], Rings)> {
    let whole = |l: &[P2]| l.len() >= 4 && l[0] == l[l.len() - 1];
    let mut islands = Vec::new();
    let mut cuts: Vec<Vec<P2>> = Vec::new();
    for l in lines {
        let mut parts = crate::build::clip_line(l, q);
        if whole(l) {
            if parts.len() == 1 && whole(&parts[0]) {
                islands.push(l[..l.len() - 1].to_vec());
                continue;
            }
            // a closed line that leaves the box: its first and last pieces are one
            let n = parts.len();
            if n > 1 && parts[0][0] == *parts[n - 1].last()? {
                let first = parts.remove(0);
                parts.last_mut()?.extend_from_slice(&first[1..]);
            }
        }
        cuts.extend(parts);
    }
    // (a line that only touches the edge)
    cuts.retain(|c| {
        c.windows(2)
            .map(|s| (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1]))
            .sum::<f64>()
            > 0.01
    });
    if cuts.is_empty() {
        return None;
    }
    // where the lines cross the edge, in order round it: (place, line, at its end)
    let mut ends = Vec::new();
    for (i, c) in cuts.iter().enumerate() {
        ends.push((round(c[0], q)?, i, false));
        ends.push((round(*c.last()?, q)?, i, true));
    }
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    let n = ends.len();
    let other = |k: usize| {
        let (_, line, last) = ends[k];
        ends.iter()
            .position(|e| e.1 == line && e.2 != last)
            .unwrap_or(k)
    };
    let (w, h) = (q[2] - q[0], q[3] - q[1]);
    let corners = [
        (0.0, [q[0], q[1]]),
        (w, [q[2], q[1]]),
        (w + h, [q[2], q[3]]),
        (2.0 * w + h, [q[0], q[3]]),
    ];
    let total = 2.0 * (w + h);
    let mut sides = [Vec::new(), Vec::new()];
    for (odd, side) in sides.iter_mut().enumerate() {
        let mut done = vec![false; n];
        for start in (odd..n).step_by(2) {
            let mut ring = Vec::new();
            let mut k = start;
            while !done[k] {
                done[k] = true;
                // along the edge to the next crossing, by the corners between
                let next = (k + 1) % n;
                let (a, mut b) = (ends[k].0, ends[next].0);
                if b <= a {
                    b += total;
                }
                for lap in [0.0, total] {
                    for (t, c) in corners {
                        if t + lap > a + 1e-6 && t + lap < b - 1e-6 {
                            ring.push(c);
                        }
                    }
                }
                // then along that line to where it leaves the box
                let line = &cuts[ends[next].1];
                if ends[next].2 {
                    ring.extend(line.iter().rev());
                } else {
                    ring.extend(line.iter());
                }
                k = other(next);
                if k % 2 != odd {
                    return None; // lines that cross each other
                }
            }
            if ring.len() >= 3 {
                side.push(ring);
            }
        }
    }
    Some((sides, islands))
}

/// Which side is the water: the one the middle line of a river runs through (`river`, points on
/// it), or else the one that holds far fewer of `land` (points on buildings and streets). None
/// where that does not tell.
pub fn wet(sides: &[Rings; 2], land: &[P2], river: &[P2]) -> Option<usize> {
    let dry = |s: &Rings| {
        land.iter()
            .filter(|p| s.iter().any(|r| crate::roof::contains(r, **p)))
            .count()
    };
    let on = |s: &Rings| {
        river
            .iter()
            .filter(|p| s.iter().any(|r| crate::roof::contains(r, **p)))
            .count()
    };
    let land_on = [dry(&sides[0]), dry(&sides[1])];
    let (a, b) = (on(&sides[0]), on(&sides[1]));
    if a.max(b) >= 3 && a.min(b) * 5 <= a.max(b) {
        // (a river beside the moat of a castle is on the side of the town: not this water's)
        let w = (b > a) as usize;
        if land_on[w] <= land_on[1 - w] {
            return Some(w);
        }
    }
    let [a, b] = land_on;
    let (few, many, i) = if a < b { (a, b, 0) } else { (b, a, 1) };
    (many >= 5 && few * 5 <= many).then_some(i)
}

#[cfg(test)]
mod tests {
    use super::*;

    const Q: [f64; 4] = [0.0, 0.0, 100.0, 100.0];
    fn area(r: &Rings) -> f64 {
        r.iter().map(|r| crate::mesh::signed_area(r).abs()).sum()
    }

    #[test]
    fn a_river_across_the_map_closes_at_its_edge() {
        // two banks, 40 m apart, that go on outside; one with a bend, the other the wrong way
        let banks = vec![
            vec![[-50.0, 30.0], [50.0, 30.0], [150.0, 30.0]],
            vec![[150.0, 70.0], [-50.0, 70.0]],
        ];
        let (sides, islands) = close(&banks, Q).unwrap();
        assert!(islands.is_empty());
        let land: Vec<P2> = (0..10).map(|k| [k as f64 * 10.0 + 5.0, 10.0]).collect();
        let w = wet(&sides, &land, &[]).unwrap();
        assert!((area(&sides[w]) - 4000.0).abs() < 1.0);
        assert!((area(&sides[1 - w]) - 6000.0).abs() < 1.0);
        // streets on both sides alike: not known
        let both: Vec<P2> = (0..20).map(|k| [50.0, k as f64 * 5.0 + 1.0]).collect();
        assert_eq!(wet(&sides, &both, &[]), None);
        // but the line down the middle of the river tells, whatever stands on its piers
        let mid: Vec<P2> = (0..5).map(|k| [k as f64 * 20.0 + 5.0, 50.0]).collect();
        assert_eq!(wet(&sides, &both, &mid), Some(w));
        // a river on the side where the town is runs beside this water, not in it
        let beside: Vec<P2> = (0..5).map(|k| [k as f64 * 20.0 + 5.0, 20.0]).collect();
        assert_eq!(wet(&sides, &land, &beside), Some(w));
    }

    #[test]
    fn a_headland_and_an_island_in_a_harbour() {
        // the shore comes in from below and goes back: a headland, water on three sides
        let shore = vec![[40.0, -20.0], [40.0, 60.0], [60.0, 60.0], [60.0, -20.0]];
        let isle = vec![
            [80.0, 80.0],
            [90.0, 80.0],
            [90.0, 90.0],
            [80.0, 90.0],
            [80.0, 80.0],
        ];
        let (sides, islands) = close(&[shore, isle], Q).unwrap();
        assert_eq!(islands.len(), 1);
        let land: Vec<P2> = (0..8).map(|k| [50.0, k as f64 * 7.0 + 1.0]).collect();
        let w = wet(&sides, &land, &[]).unwrap();
        assert!((area(&sides[w]) - 8800.0).abs() < 1.0);
    }

    #[test]
    fn piers_in_a_river_do_not_hide_it() {
        // numbers whose sums round: the ring must still be seen as whole (the Thames at
        // Westminster was left out over the piers of its bridge)
        let bank = vec![[30.0, -50.0], [33.3, 150.0]];
        let p = [99.65531672108494 / 2.0, 6.994170546254568];
        let mut isle: Vec<P2> = (0..6)
            .map(|k| f64::from(k) * std::f64::consts::TAU / 6.0)
            .map(|a| [p[0] + 1.7 * a.cos(), p[1] + 3.3 * a.sin()])
            .collect();
        isle.push(isle[0]);
        let (sides, islands) = close(&[bank, isle], Q).unwrap();
        assert_eq!((sides[0].len(), sides[1].len(), islands.len()), (1, 1, 1));
    }

    #[test]
    fn a_line_that_stops_inside_says_nothing() {
        assert!(close(&[vec![[-10.0, 50.0], [50.0, 50.0]]], Q).is_none());
        assert!(close(&[vec![[-10.0, 150.0], [50.0, 150.0]]], Q).is_none());
    }
}
