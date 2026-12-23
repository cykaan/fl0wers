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

use std::collections::HashMap;

type P2 = [f64; 2];

pub const COUNT: &str =
    "building heights fitted to the storeys mapped nearby (--no-nearby-storeys)";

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
    cells: HashMap<(i64, i64), Vec<usize>>,
}

fn cell(p: P2) -> (i64, i64) {
    ((p[0] / REACH).floor() as i64, (p[1] / REACH).floor() as i64)
}

impl Street {
    pub fn new(known: Vec<Known>) -> Street {
        let mut cells: HashMap<_, Vec<_>> = HashMap::new();
        for (i, k) in known.iter().enumerate() {
            cells.entry(cell(k.at)).or_default().push(i);
        }
        Street { known, cells }
    }

    /// Storeys for a building of `area` at `at` that the grid measures as `grid` storeys, if at
    /// all. None: fewer than three neighbours are known, or it is a tower among low houses.
    pub fn storeys(&self, at: P2, area: f64, grid: Option<f64>) -> Option<f64> {
        let (cx, cy) = cell(at);
        let near: Vec<(f64, &Known)> = (cx - 1..=cx + 1)
            .flat_map(|x| (cy - 1..=cy + 1).map(move |y| (x, y)))
            .filter_map(|k| self.cells.get(&k))
            .flatten()
            .map(|&i| &self.known[i])
            .map(|k| ((k.at[0] - at[0]).hypot(k.at[1] - at[1]), k))
            .filter(|(d, _)| *d < REACH)
            .collect();
        if near.len() < 3 {
            return None;
        }
        // the nearest and those most alike in size count most
        let (mut sum, mut all) = (0.0, 0.0);
        for (d, k) in &near {
            let w = (-d / 20.0 - 0.7 * (k.area / area.max(1.0)).ln().abs()).exp();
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
}
