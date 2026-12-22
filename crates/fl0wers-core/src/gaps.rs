// SPDX-License-Identifier: MIT OR Apache-2.0
//! Building parts that hang in the air over the building below them.
//!
//! Mappers give a part its lower edge with `min_height`, and now and then leave a gap: the
//! main dome of Istanbul's Blue Mosque starts at 52 m, and nothing under it goes above 39 m.
//! Such a part is let down onto what is below it (a guess, counted; `--no-closed-gaps` leaves
//! the gap). What is open in truth stays open: a part over a street or a yard has no building
//! below it, and a bridge between two towers is held by them at its sides.

use crate::features::{inside, seg_d};
use crate::mesh::signed_area;

type P2 = [f64; 2];

/// What a building is called in the counts.
pub const COUNT: &str =
    "building parts let down onto what is below them, guessed (--no-closed-gaps)";

/// A gap taller than this is not closed: more is missing than a mapper's slip.
const TALLEST: f64 = 15.0;
/// What is lower than this is a plinth or steps, not a building: what is over it stands on
/// columns (a temple's beams, a porch) and is open in truth.
const PLINTH: f64 = 2.0;
/// Things closer than this, in metres, touch.
const TOUCH: f64 = 0.3;

/// One drawn piece of a building: its outline and holes, lower edge, and top where the map gives it in metres.
pub struct Piece<'a> {
    pub outer: &'a [P2],
    pub holes: &'a [Vec<P2>],
    pub bbox: [f64; 4],
    pub lo: f64,
    pub hi: Option<f64>,
    /// A part that may be let down (not a roof, a balcony or a bridge).
    pub may: bool,
}

fn within(p: &Piece, q: P2) -> bool {
    inside(p.outer, q) && !p.holes.iter().any(|h| inside(h, q))
}

/// Whether the outlines of two pieces meet, or come within half a metre.
fn touch(a: &Piece, b: &Piece) -> bool {
    let near = |r: &[P2], s: &[P2]| {
        r.iter()
            .any(|&p| (0..s.len()).any(|i| seg_d(p, s[i], s[(i + 1) % s.len()]) < 0.5))
    };
    near(a.outer, b.outer) || near(b.outer, a.outer)
}

/// The new lower edge of piece `i`, where it hangs over others with nothing between.
/// `near` are the pieces whose boxes may meet its own.
pub fn let_down(pieces: &[Piece], i: usize, near: &[usize]) -> Option<f64> {
    let p = &pieces[i];
    if !p.may || p.lo < 2.0 || p.outer.len() < 3 {
        return None;
    }
    let area = signed_area(p.outer).abs();
    let b = p.bbox;
    let below: Vec<&Piece> = near
        .iter()
        .filter(|&&j| j != i)
        .map(|&j| &pieces[j])
        .filter(|o| {
            o.lo < p.lo - TOUCH
                && o.bbox[0] < b[2] + 0.5
                && o.bbox[2] > b[0] - 0.5
                && o.bbox[1] < b[3] + 0.5
                && o.bbox[3] > b[1] - 0.5
                // a spire or a pole through the middle holds nothing up
                && signed_area(o.outer).abs() >= 0.05 * area
        })
        .collect();
    // held at its side by something that goes up past its lower edge, or may
    if below
        .iter()
        .any(|o| o.hi.is_none_or(|h| h > p.lo + TOUCH) && touch(p, o))
    {
        return None;
    }
    // what is below, at points spread over the part
    const N: usize = 12;
    let mut tops: Vec<f64> = Vec::new();
    let mut n = 0;
    for x in 0..N {
        for y in 0..N {
            let q = [
                b[0] + (b[2] - b[0]) * (x as f64 + 0.5) / N as f64,
                b[1] + (b[3] - b[1]) * (y as f64 + 0.5) / N as f64,
            ];
            if !within(p, q) {
                continue;
            }
            n += 1;
            let mut top: Option<f64> = None;
            for o in below.iter().filter(|o| within(o, q)) {
                // a height the map does not give: whether there is a gap is not known
                top = Some(top.unwrap_or(0.0).max(o.hi?));
            }
            tops.extend(top);
        }
    }
    // a tenth or more of it is over open ground: a passage, an overhang over a street
    if n == 0 || tops.len() * 10 < n * 9 {
        return None;
    }
    tops.sort_by(f64::total_cmp);
    let highest = tops[tops.len() - 1];
    if highest > p.lo - TOUCH || p.lo - highest > TALLEST {
        return None;
    }
    // down to nearly the lowest of it, so no gap is left at the side; what is higher sinks in
    Some(tops[tops.len() / 10]).filter(|&z| z >= PLINTH)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sq(x: f64, y: f64, r: f64) -> Vec<P2> {
        vec![
            [x - r, y - r],
            [x + r, y - r],
            [x + r, y + r],
            [x - r, y + r],
        ]
    }

    fn run(v: &[(Vec<P2>, f64, Option<f64>)]) -> Option<f64> {
        let p: Vec<Piece> = v
            .iter()
            .map(|(r, lo, hi)| Piece {
                outer: r,
                holes: &[],
                bbox: [r[0][0], r[0][1], r[2][0], r[2][1]],
                lo: *lo,
                hi: *hi,
                may: true,
            })
            .collect();
        let all: Vec<usize> = (0..p.len()).collect();
        let_down(&p, 0, &all)
    }

    #[test]
    fn a_dome_in_the_air_comes_down() {
        // the Blue Mosque: a dome from 52 m over a hall of 30 m and half domes of 39 m, four
        // pillars beside it, a spire through it
        let hall = (sq(0.0, 0.0, 25.0), 0.0, Some(30.0));
        let half = (sq(8.0, 0.0, 11.0), 30.0, Some(39.0));
        let pillar = (sq(22.0, 22.0, 2.0), 0.0, Some(55.0));
        let spire = (sq(0.0, 0.0, 1.0), 0.0, Some(65.0));
        let dome = (sq(0.0, 0.0, 14.0), 52.0, Some(62.0));
        let v = [dome, hall, half, pillar, spire];
        assert_eq!(run(&v), Some(30.0));
    }

    #[test]
    fn what_rests_or_is_open_in_truth_stays() {
        let up = (sq(0.0, 0.0, 5.0), 20.0, Some(30.0));
        // on a roof of its own height
        assert_eq!(
            run(&[up.clone(), (sq(0.0, 0.0, 9.0), 0.0, Some(20.0))]),
            None
        );
        // over a street: nothing below; over a yard, a wall under one side only
        assert_eq!(run(std::slice::from_ref(&up)), None);
        assert_eq!(
            run(&[up.clone(), (sq(-4.5, 0.0, 1.5), 0.0, Some(10.0))]),
            None
        );
        // a quarter of it reaches out over a street
        assert_eq!(
            run(&[up.clone(), (sq(6.5, 0.0, 9.0), 0.0, Some(12.0))]),
            None
        );
        // a bridge between two towers, over their low podium
        let podium = (sq(0.0, 0.0, 30.0), 0.0, Some(10.0));
        let tower = (sq(15.0, 0.0, 10.0), 0.0, Some(60.0));
        assert_eq!(run(&[up.clone(), podium, tower]), None);
        // a temple's beams on columns, over its steps
        let beams = (sq(0.0, 0.0, 5.0), 11.0, Some(11.75));
        assert_eq!(run(&[beams, (sq(0.0, 0.0, 6.0), 0.0, Some(0.75))]), None);
        // towers whose height is not known
        let podium = (sq(0.0, 0.0, 30.0), 0.0, Some(10.0));
        let tower = (sq(15.0, 0.0, 10.0), 0.0, None);
        assert_eq!(run(&[up.clone(), podium, tower]), None);
        // a gap too tall for a slip, and a height below that is not known
        assert_eq!(
            run(&[up.clone(), (sq(0.0, 0.0, 9.0), 0.0, Some(3.0))]),
            None
        );
        assert_eq!(run(&[up, (sq(0.0, 0.0, 9.0), 0.0, None)]), None);
    }
}
