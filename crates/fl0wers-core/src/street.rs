// SPDX-License-Identifier: MIT OR Apache-2.0
//! How many storeys the buildings round one have in the map, for a building the map gives
//! none.
//!
//! The height grid (heightgrid.rs) measures single buildings loosely: its cells are 15 m wide.
//! Checked on the 5,000 buildings with mapped storeys in 14 old quarters (Istanbul, Lyon,
//! Naples, Munich, ...), each left out in turn, it is off by 1.73 storeys on average; drawn
//! towards the mapped storeys nearby, and scaled by how it reads those, by 1.08. Where the
//! grid says nothing, the storeys nearby are off by 0.92 and the default of three by 1.53.
//! With half of the mapped storeys taken away and the whole builder run on 16 quarters, the
//! hidden half is off by 1.44 instead of 1.88.
//!
//! The same for roofs: whether they are pitched is a matter of the quarter more than of the
//! country (Porto's old houses are, up to seven storeys; Naples' are not). Of the 3,700
//! buildings with a mapped roof in 12 towns, each left out in turn, the roofs nearby tell
//! pitched from flat for 95 of 100, and the shape for 84.
//! With half of those taken away and the whole builder run on 10 towns, the hidden half is
//! right in 88 of 100, where the country and the style alone were in 58.

use crate::roof::RoofShape;
use std::collections::HashMap;

type P2 = [f64; 2];

pub const COUNT: &str =
    "building heights fitted to the storeys mapped nearby (--no-nearby-storeys)";

pub const ROOFS: &str = "roof shapes taken from the roofs mapped nearby (--no-nearby-roofs)";

/// How far a neighbour counts, metres.
const REACH: f64 = 100.0;
/// How much the neighbours weigh against the measure.
const TRUST: f64 = 0.65;

/// A building whose storeys the map gives.
#[derive(Debug, Clone, Copy)]
pub struct Known {
    pub at: P2,
    pub area: f64,
    pub storeys: f64,
    /// What the height grid says of it, in storeys.
    pub grid: Option<f64>,
}

#[derive(Default)]
pub struct Street {
    known: Vec<Known>,
    cells: Cells,
}

/// A building whose roof the map gives.
#[derive(Debug, Clone, Copy)]
pub struct Roof {
    pub at: P2,
    pub area: f64,
    pub storeys: Option<f64>,
    pub shape: RoofShape,
    /// See [`grey`].
    pub grey: Option<bool>,
}

#[derive(Default)]
pub struct Roofs {
    known: Vec<Roof>,
    cells: Cells,
}

type Cells = HashMap<(i64, i64), Vec<usize>>;

fn cells(at: impl Iterator<Item = P2>) -> Cells {
    let mut cells = Cells::new();
    for (i, p) in at.enumerate() {
        cells.entry(cell(p)).or_default().push(i);
    }
    cells
}

/// Those in the cells round `at`.
fn around(cells: &Cells, at: P2) -> impl Iterator<Item = usize> + '_ {
    let (cx, cy) = cell(at);
    (cx - 1..=cx + 1)
        .flat_map(move |x| (cy - 1..=cy + 1).map(move |y| (x, y)))
        .filter_map(|k| cells.get(&k))
        .flatten()
        .copied()
}

fn distance(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The nearest and those most alike in size count most.
fn weight(d: f64, area: f64, other: f64) -> f64 {
    (-d / 20.0 - 0.7 * (other / area.max(1.0)).ln().abs()).exp()
}

fn cell(p: P2) -> (i64, i64) {
    ((p[0] / REACH).floor() as i64, (p[1] / REACH).floor() as i64)
}

impl Street {
    pub fn new(known: Vec<Known>) -> Street {
        let cells = cells(known.iter().map(|k| k.at));
        Street { known, cells }
    }

    /// Storeys for a building of `area` at `at` that the grid measures as `grid` storeys, if at
    /// all. None: fewer than three neighbours are known, or it is a tower among low houses.
    pub fn storeys(&self, at: P2, area: f64, grid: Option<f64>) -> Option<f64> {
        let near: Vec<(f64, &Known)> = around(&self.cells, at)
            .map(|i| &self.known[i])
            .map(|k| (distance(k.at, at), k))
            .filter(|(d, _)| *d < REACH)
            .collect();
        if near.len() < 3 {
            return None;
        }
        let (mut sum, mut all) = (0.0, 0.0);
        for (d, k) in &near {
            let w = weight(*d, area, k.area);
            sum += w * k.storeys;
            all += w;
        }
        let street = sum / all.max(1e-300);
        let Some(grid) = grid else {
            return Some(street.round().max(1.0));
        };
        if grid >= 12.0 && grid > 2.5 * street {
            return None;
        }
        // how the grid reads the neighbours: high roofs and high floors make it say more
        let mut reads: Vec<f64> = near
            .iter()
            .filter_map(|(_, k)| Some(k.grid? / k.storeys))
            .collect();
        reads.sort_by(f64::total_cmp);
        let scale = if reads.len() >= 5 {
            reads[reads.len() / 2].clamp(0.6, 1.6)
        } else {
            1.0
        };
        let s = TRUST * street + (1.0 - TRUST) * grid / scale;
        Some(s.round().max(1.0))
    }
}

/// Whether the map gives a roof the grey of concrete and tar, not that of tiles. None: it says
/// nothing of it. (Of the roofs with a colour and a shape in the towns looked at, 94 of 100 coloured ones
/// are pitched, but only half of the grey.)
pub fn grey(colour: Option<[f32; 3]>) -> Option<bool> {
    colour.map(|c| {
        let (least, most) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
        most - least < 0.1
    })
}

impl Roofs {
    pub fn new(known: Vec<Roof>) -> Roofs {
        let cells = cells(known.iter().map(|k| k.at));
        Roofs { known, cells }
    }

    /// The roof usual round `at` for a building of `area` and `storeys`; None where fewer than
    /// three are known. A grey roof with no shape among tiled ones that have theirs is taken
    /// for flat: whoever mapped those (all of old Porto) left it out.
    pub fn shape(&self, at: P2, area: f64, storeys: f64, grey: Option<bool>) -> Option<RoofShape> {
        const SHAPES: [RoofShape; 4] = [
            RoofShape::Flat,
            RoofShape::Gabled,
            RoofShape::Hipped,
            RoofShape::Mansard,
        ];
        let (mut n, mut votes, mut tiled) = (0, [0.0; 4], 0);
        for k in around(&self.cells, at).map(|i| &self.known[i]) {
            let d = distance(k.at, at);
            let Some(s) = SHAPES.iter().position(|s| *s == k.shape) else {
                continue;
            };
            if d < REACH && grey == Some(true) && k.grey == Some(false) {
                tiled += 1;
            } else if d < REACH {
                let apart = k.storeys.map_or(0.0, |l| (l - storeys).abs());
                votes[s] += weight(d, area, k.area) * (-0.3 * apart).exp();
                n += 1;
            }
        }
        if n < 3 {
            return (tiled >= 3).then_some(RoofShape::Flat);
        }
        // flat or pitched first, then which of the pitched
        if votes[0] >= votes[1..].iter().sum() {
            return Some(RoofShape::Flat);
        }
        (1..4)
            .max_by(|a, b| votes[*a].total_cmp(&votes[*b]))
            .map(|s| SHAPES[s])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(n: usize, storeys: f64, grid: Option<f64>) -> Street {
        Street::new(
            (0..n)
                .map(|k| Known {
                    at: [15.0 * k as f64, 0.0],
                    area: 200.0,
                    storeys,
                    grid,
                })
                .collect(),
        )
    }

    #[test]
    fn a_loose_measure_is_drawn_to_the_street() {
        let s = row(6, 5.0, None);
        assert_eq!(s.storeys([30.0, 15.0], 200.0, Some(10.0)), Some(7.0));
        assert_eq!(s.storeys([30.0, 15.0], 200.0, Some(5.0)), Some(5.0));
        assert_eq!(s.storeys([30.0, 15.0], 200.0, None), Some(5.0));
        // a tower keeps what was measured
        assert_eq!(s.storeys([30.0, 15.0], 900.0, Some(25.0)), None);
        // too far, or too few
        assert_eq!(s.storeys([30.0, 150.0], 200.0, None), None);
        assert_eq!(row(2, 5.0, None).storeys([5.0, 5.0], 200.0, None), None);
    }

    #[test]
    fn a_grid_that_reads_high_is_scaled() {
        let s = row(6, 5.0, Some(7.5));
        assert_eq!(s.storeys([30.0, 15.0], 200.0, Some(7.5)), Some(5.0));
    }

    #[test]
    fn a_roof_takes_after_the_roofs_nearby() {
        let roofs = |shapes: &[RoofShape]| {
            Roofs::new(
                (0..)
                    .zip(shapes)
                    .map(|(k, s)| Roof {
                        at: [15.0 * k as f64, 0.0],
                        area: 200.0,
                        storeys: Some(5.0),
                        shape: *s,
                        grey: Some(false),
                    })
                    .collect(),
            )
        };
        use RoofShape::{Dome, Flat, Gabled, Hipped};
        let at = |r: &Roofs| r.shape([15.0, 15.0], 200.0, 5.0, None);
        assert_eq!(at(&roofs(&[Gabled, Gabled, Hipped])), Some(Gabled));
        // pitched, though flat is the commonest single shape
        assert_eq!(at(&roofs(&[Gabled, Flat, Hipped, Gabled])), Some(Gabled));
        assert_eq!(at(&roofs(&[Flat, Flat, Hipped])), Some(Flat));
        assert_eq!(at(&roofs(&[Dome, Gabled, Gabled])), None);
        assert_eq!(
            roofs(&[Flat; 5]).shape([0.0, 150.0], 200.0, 5.0, None),
            None
        );
        // the one grey roof among tiled ones
        let tiled = roofs(&[Hipped; 5]);
        assert_eq!(
            tiled.shape([15.0, 15.0], 200.0, 5.0, Some(true)),
            Some(Flat)
        );
        assert_eq!(
            tiled.shape([15.0, 15.0], 200.0, 5.0, Some(false)),
            Some(Hipped)
        );
    }

    #[test]
    fn a_shed_takes_after_sheds() {
        let mut k = row(5, 6.0, None).known;
        for i in 0..5 {
            k.push(Known {
                at: [15.0 * i as f64, 12.0],
                area: 30.0,
                storeys: 1.0,
                grid: None,
            });
        }
        let s = Street::new(k);
        assert!(s.storeys([30.0, 6.0], 30.0, None) < Some(4.0));
        assert!(s.storeys([30.0, 6.0], 220.0, None) > Some(3.0));
    }

    #[test]
    fn a_building_with_no_height_takes_after_its_street() {
        // a row of eight, 20 m apart; the last two say nothing of their height
        let mut x = String::from("<osm version=\"0.6\">");
        let mut ways = String::new();
        for i in 0..8 {
            for (k, (dx, dy)) in [(0, 0), (12, 0), (12, 12), (0, 12)].iter().enumerate() {
                let (n, e) = (*dy as f64, (i * 20 + dx) as f64);
                x += &format!(
                    "<node id=\"{}\" lat=\"{:.7}\" lon=\"{:.7}\"/>",
                    i * 10 + k as i32 + 1,
                    45.0 + n / 111_320.0,
                    7.6 + e / 78_700.0
                );
            }
            ways += &format!("<way id=\"{}\">", 1000 + i);
            for k in [1, 2, 3, 4, 1] {
                ways += &format!("<nd ref=\"{}\"/>", i * 10 + k);
            }
            ways += "<tag k=\"building\" v=\"apartments\"/>";
            if i < 6 {
                ways += "<tag k=\"building:levels\" v=\"6\"/>";
            }
            ways += "</way>";
        }
        let map = x + &ways + "</osm>";
        let run = |on: bool| {
            let o = crate::BuildOptions {
                nearby_storeys: on,
                pcg: true,
                ..Default::default()
            };
            let (scene, st) = crate::build_from_osm(&map, &o).unwrap();
            let top = |way: i64| {
                let mut all = scene.pcg.as_ref().unwrap()["buildings"]
                    .as_array()
                    .unwrap()
                    .iter();
                all.find(|b| b["way"] == way).unwrap()["top_z"]
                    .as_f64()
                    .unwrap()
            };
            let n = st.features.get(COUNT).copied().unwrap_or(0);
            (n, (top(1007) - top(1000)).abs() < 1.6)
        };
        assert_eq!(run(true), (2, true));
        assert_eq!(run(false), (0, false));
    }

    #[test]
    fn flats_in_an_old_street_are_roofed_like_it_unless_a_style_is_set() {
        // Porto: eight blocks of flats of five storeys, the last two with no roof in the map
        let mut nodes = String::new();
        let mut ways = String::new();
        for i in 0..8 {
            for (k, (dx, dy)) in [(0, 0), (12, 0), (12, 16), (0, 16)].iter().enumerate() {
                nodes += &format!(
                    "<node id=\"{}\" lat=\"{:.7}\" lon=\"{:.7}\"/>",
                    i * 10 + k as i32 + 1,
                    41.145 + *dy as f64 / 111_320.0,
                    -8.61 + (i * 14 + dx) as f64 / 83_800.0
                );
            }
            ways += &format!("<way id=\"{}\">", 1000 + i);
            for k in [1, 2, 3, 4, 1] {
                ways += &format!("<nd ref=\"{}\"/>", i * 10 + k);
            }
            ways += "<tag k=\"building\" v=\"apartments\"/><tag k=\"building:levels\" v=\"5\"/>";
            if i < 6 {
                ways += "<tag k=\"roof:shape\" v=\"gabled\"/>";
            }
            ways += "</way>";
        }
        let map = format!("<osm version=\"0.6\">{nodes}{ways}</osm>");
        let run = |o: crate::BuildOptions| {
            let (scene, st) = crate::build_from_osm(&map, &o).unwrap();
            let all = scene.pcg.as_ref().unwrap()["buildings"].as_array().unwrap();
            let gabled = all.iter().filter(|b| b["roof"] == "gabled").count();
            (gabled, st.features.get(ROOFS).copied().unwrap_or(0))
        };
        let on = crate::BuildOptions {
            pcg: true,
            ..Default::default()
        };
        assert_eq!(run(on.clone()), (8, 2));
        let off = crate::BuildOptions {
            nearby_roofs: false,
            ..on.clone()
        };
        assert_eq!(run(off), (6, 0));
        let set = crate::BuildOptions {
            style_all: Some("toki_block".into()),
            ..on
        };
        assert_eq!(run(set), (6, 0));
    }
}
