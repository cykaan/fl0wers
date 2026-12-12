// SPDX-License-Identifier: AGPL-3.0-or-later
//! Building heights from a surface-minus-terrain grid (nDSM), e.g. Google's GEM-15 (15 m,
//! CC BY 4.0, commercial use allowed): for buildings the map gives neither height nor
//! storeys, including footprints added from satellite outlines.
//!
//! A building's height is the 75th percentile of the grid cells whose middle lies inside its
//! outline (the middle cell for buildings smaller than a cell), as the PIAP city pipeline does;
//! below 2.5 m it is not trusted (rubble, a wrong outline) and the usual guess is used.

/// A north-up grid in one UTM zone (WGS 84), metres. Cells are NaN where there is no data.
#[derive(Debug, Clone)]
pub struct HeightGrid {
    /// UTM zone number (northern hemisphere).
    pub zone: u32,
    /// Easting and northing of the grid's top-left corner.
    pub x0: f64,
    pub y0: f64,
    /// Cell size in metres.
    pub cell: f64,
    pub w: usize,
    pub h: usize,
    /// Row-major, top row first.
    pub data: Vec<f32>,
    /// Credit line.
    pub source: String,
}

/// UTM easting/northing (WGS 84, northern hemisphere) of a point, in a given zone.
pub fn utm(lat: f64, lon: f64, zone: u32) -> (f64, f64) {
    let a = 6_378_137.0_f64;
    let f = 1.0 / 298.257_223_563;
    let k0 = 0.9996;
    let e2 = f * (2.0 - f);
    let ep2 = e2 / (1.0 - e2);
    let lon0 = ((zone as f64) * 6.0 - 183.0).to_radians();
    let (phi, lam) = (lat.to_radians(), lon.to_radians());
    let n = a / (1.0 - e2 * phi.sin().powi(2)).sqrt();
    let t = phi.tan().powi(2);
    let c = ep2 * phi.cos().powi(2);
    let aa = phi.cos() * (lam - lon0);
    let e4 = e2 * e2;
    let e6 = e4 * e2;
    let m = a
        * ((1.0 - e2 / 4.0 - 3.0 * e4 / 64.0 - 5.0 * e6 / 256.0) * phi
            - (3.0 * e2 / 8.0 + 3.0 * e4 / 32.0 + 45.0 * e6 / 1024.0) * (2.0 * phi).sin()
            + (15.0 * e4 / 256.0 + 45.0 * e6 / 1024.0) * (4.0 * phi).sin()
            - (35.0 * e6 / 3072.0) * (6.0 * phi).sin());
    let x = k0
        * n
        * (aa
            + (1.0 - t + c) * aa.powi(3) / 6.0
            + (5.0 - 18.0 * t + t * t + 72.0 * c - 58.0 * ep2) * aa.powi(5) / 120.0)
        + 500_000.0;
    let y = k0
        * (m + n
            * phi.tan()
            * (aa * aa / 2.0
                + (5.0 - t + 9.0 * c + 4.0 * c * c) * aa.powi(4) / 24.0
                + (61.0 - 58.0 * t + t * t + 600.0 * c - 330.0 * ep2) * aa.powi(6) / 720.0));
    (x, y)
}

/// The UTM zone a longitude falls in.
pub fn zone_of(lon: f64) -> u32 {
    (((lon + 180.0) / 6.0).floor() as i64).clamp(0, 59) as u32 + 1
}

fn inside(p: (f64, f64), poly: &[(f64, f64)]) -> bool {
    let mut c = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            c = !c;
        }
        j = i;
    }
    c
}

impl HeightGrid {
    fn at(&self, col: i64, row: i64) -> Option<f32> {
        if col < 0 || row < 0 || col as usize >= self.w || row as usize >= self.h {
            return None;
        }
        Some(self.data[row as usize * self.w + col as usize]).filter(|v| v.is_finite())
    }

    /// Height (m) of a building with this outline ((lat, lon) points), if the grid knows it.
    pub fn height_for(&self, ring: &[[f64; 2]]) -> Option<f64> {
        if ring.len() < 3 {
            return None;
        }
        let poly: Vec<(f64, f64)> = ring.iter().map(|p| utm(p[0], p[1], self.zone)).collect();
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for p in &poly {
            x0 = x0.min(p.0);
            x1 = x1.max(p.0);
            y0 = y0.min(p.1);
            y1 = y1.max(p.1);
        }
        let col = |x: f64| ((x - self.x0) / self.cell).floor() as i64;
        let row = |y: f64| ((self.y0 - y) / self.cell).floor() as i64;
        let mut vals: Vec<f32> = Vec::new();
        for r in row(y1)..=row(y0) {
            for c in col(x0)..=col(x1) {
                let mid = (
                    self.x0 + (c as f64 + 0.5) * self.cell,
                    self.y0 - (r as f64 + 0.5) * self.cell,
                );
                if inside(mid, &poly) {
                    if let Some(v) = self.at(c, r) {
                        vals.push(v);
                    }
                }
            }
        }
        if vals.is_empty() {
            // smaller than a cell: the cell under its middle
            let n = poly.len() as f64;
            let (mx, my) = (
                poly.iter().map(|p| p.0).sum::<f64>() / n,
                poly.iter().map(|p| p.1).sum::<f64>() / n,
            );
            vals.extend(self.at(col(mx), row(my)));
        }
        if vals.is_empty() {
            return None;
        }
        vals.sort_by(|a, b| a.total_cmp(b));
        let i = ((vals.len() - 1) as f64 * 0.75).round() as usize;
        let h = vals[i] as f64;
        (h >= 2.5).then_some(h.min(200.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utm_matches_proj() {
        // reference values from PROJ (EPSG:4326 -> EPSG:32637)
        let (x, y) = utm(38.353, 38.309, 37);
        assert!(
            (x - 439_623.668).abs() < 0.05 && (y - 4_245_208.200).abs() < 0.05,
            "{x} {y}"
        );
        let (x, y) = utm(38.0, 39.0, 37);
        assert!(
            (x - 500_000.0).abs() < 0.01 && (y - 4_205_815.020).abs() < 0.05,
            "{x} {y}"
        );
        let (x, y) = utm(41.9, 36.2, 37);
        assert!(
            (x - 267_737.808).abs() < 0.1 && (y - 4_642_465.145).abs() < 0.1,
            "{x} {y}"
        );
        assert_eq!(zone_of(38.3), 37);
        assert_eq!(zone_of(29.0), 35);
    }

    #[test]
    fn building_height_is_the_upper_quartile_inside_its_outline() {
        // a 10 x 10 grid of 15 m cells around Malatya: 6 m everywhere, 18 m in a block
        let (cx, cy) = utm(38.353, 38.309, 37);
        let (x0, y0) = (
            (cx / 15.0).floor() * 15.0 - 75.0,
            (cy / 15.0).floor() * 15.0 + 75.0,
        );
        let mut data = vec![6.0f32; 100];
        for r in 2..6 {
            for c in 2..6 {
                data[r * 10 + c] = 18.0;
            }
        }
        data[0] = f32::NAN;
        let g = HeightGrid {
            zone: 37,
            x0,
            y0,
            cell: 15.0,
            w: 10,
            h: 10,
            data,
            source: String::new(),
        };
        // a 45 m square over the tall block (rows/cols 2..5 -> 30..75 m from the corner)
        let ll = |x: f64, y: f64| -> [f64; 2] {
            // invert by small search (test only): step from a nearby lat/lon
            let (mut la, mut lo) = (38.353, 38.309);
            for _ in 0..50 {
                let (ux, uy) = utm(la, lo, 37);
                la += (y - uy) / 111_195.0;
                lo += (x - ux) / (111_195.0 * la.to_radians().cos());
            }
            [la, lo]
        };
        let sq = |a: f64, b: f64| {
            vec![
                ll(x0 + a, y0 - a),
                ll(x0 + b, y0 - a),
                ll(x0 + b, y0 - b),
                ll(x0 + a, y0 - b),
            ]
        };
        assert_eq!(g.height_for(&sq(31.0, 89.0)), Some(18.0));
        // a small shed in the 6 m area: the cell under its middle
        assert_eq!(g.height_for(&sq(121.0, 126.0)), Some(6.0));
        // outside the grid
        assert_eq!(g.height_for(&sq(400.0, 420.0)), None);
        // below 2.5 m is not trusted
        let low = HeightGrid {
            data: vec![1.0; 100],
            ..g.clone()
        };
        assert_eq!(low.height_for(&sq(31.0, 89.0)), None);
    }
}
