// SPDX-License-Identifier: MIT OR Apache-2.0
//! Real ground elevation from a height grid (ESRI ASCII grid, `.asc`, lat/lon cells).
//!
//! Any DEM can be cut to this format (GDAL: `gdal_translate -of AAIGrid`); the repo's
//! `tools/dem/make_asc.py` does it for Copernicus GLO-30 tiles. Heights are metres above
//! sea level; the builder subtracts the height at the scene centre so the level stays
//! near z = 0.

#[derive(Debug, Clone)]
pub struct Terrain {
    pub ncols: usize,
    pub nrows: usize,
    /// Longitude / latitude of the lower-left corner of the lower-left cell.
    pub xll: f64,
    pub yll: f64,
    /// Cell size in degrees.
    pub cell: f64,
    /// Row-major, first row is the northernmost.
    pub data: Vec<f32>,
    pub nodata: f32,
    /// Credit line for the data (goes into the exported file's copyright field).
    pub source: String,
}

impl Terrain {
    pub fn parse_asc(text: &str) -> Result<Terrain, String> {
        let mut it = text.split_ascii_whitespace().peekable();
        let (mut ncols, mut nrows, mut cell, mut nodata) = (0usize, 0usize, 0.0f64, -9999.0f32);
        let (mut xll, mut yll, mut centre) = (f64::NAN, f64::NAN, false);
        while let Some(k) = it.peek() {
            if k.parse::<f64>().is_ok() {
                break;
            }
            let key = it.next().unwrap().to_ascii_lowercase();
            let v = it.next().ok_or("terrain: header value missing")?;
            let num = |v: &str| {
                v.parse::<f64>()
                    .map_err(|_| format!("terrain: bad header value '{v}' for {key}"))
            };
            match key.as_str() {
                "ncols" => ncols = num(v)? as usize,
                "nrows" => nrows = num(v)? as usize,
                "xllcorner" => xll = num(v)?,
                "yllcorner" => yll = num(v)?,
                "xllcenter" => {
                    xll = num(v)?;
                    centre = true
                }
                "yllcenter" => {
                    yll = num(v)?;
                    centre = true
                }
                "cellsize" => cell = num(v)?,
                "nodata_value" => nodata = num(v)? as f32,
                _ => return Err(format!("terrain: unknown header '{key}'")),
            }
        }
        if ncols < 2 || nrows < 2 || cell <= 0.0 || xll.is_nan() || yll.is_nan() {
            return Err(
                "terrain: header needs ncols, nrows (>= 2), xllcorner, yllcorner, cellsize".into(),
            );
        }
        if centre {
            xll -= cell / 2.0;
            yll -= cell / 2.0;
        }
        let data: Vec<f32> = it
            .map(|v| {
                v.parse::<f32>()
                    .map_err(|_| format!("terrain: bad height '{v}'"))
            })
            .collect::<Result<_, _>>()?;
        if data.len() != ncols * nrows {
            return Err(format!(
                "terrain: expected {} heights, found {}",
                ncols * nrows,
                data.len()
            ));
        }
        Ok(Terrain {
            ncols,
            nrows,
            xll,
            yll,
            cell,
            data,
            nodata,
            source: String::new(),
        })
    }

    /// Like `height`, but points outside the grid take the height of its nearest edge
    /// (so roads that run past the data do not drop to a cliff). Also reports whether
    /// the point was inside.
    pub fn height_clamped(&self, lat: f64, lon: f64) -> Option<(f64, bool)> {
        let lo = (
            self.xll + self.cell * 0.5,
            self.xll + self.cell * (self.ncols as f64 - 0.5),
        );
        let la = (
            self.yll + self.cell * 0.5,
            self.yll + self.cell * (self.nrows as f64 - 0.5),
        );
        let (cl, cn) = (lat.clamp(la.0, la.1), lon.clamp(lo.0, lo.1));
        self.height(cl, cn).map(|h| (h, cl == lat && cn == lon))
    }

    /// Bilinear height (metres) at a point, or None outside the grid / on missing data.
    pub fn height(&self, lat: f64, lon: f64) -> Option<f64> {
        // continuous cell-centre coordinates
        let fx = (lon - self.xll) / self.cell - 0.5;
        let fy = (self.yll + self.nrows as f64 * self.cell - lat) / self.cell - 0.5;
        if fx < -0.5 || fy < -0.5 || fx > self.ncols as f64 - 0.5 || fy > self.nrows as f64 - 0.5 {
            return None;
        }
        let fx = fx.clamp(0.0, (self.ncols - 1) as f64);
        let fy = fy.clamp(0.0, (self.nrows - 1) as f64);
        let (c0, r0) = (
            (fx.floor() as usize).min(self.ncols - 2),
            (fy.floor() as usize).min(self.nrows - 2),
        );
        let (tx, ty) = (fx - c0 as f64, fy - r0 as f64);
        let g = |r: usize, c: usize| {
            let v = self.data[r * self.ncols + c];
            if v == self.nodata {
                None
            } else {
                Some(v as f64)
            }
        };
        let (a, b, c, d) = (
            g(r0, c0)?,
            g(r0, c0 + 1)?,
            g(r0 + 1, c0)?,
            g(r0 + 1, c0 + 1)?,
        );
        Some((a * (1.0 - tx) + b * tx) * (1.0 - ty) + (c * (1.0 - tx) + d * tx) * ty)
    }
}

/// What `clean_surface` did (goes into the build report).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CleanStats {
    /// Share of grid cells (inside the cleaned window) that were masked, 0..1.
    pub masked: f64,
    /// Mean and largest lowering of masked cells, metres.
    pub mean_drop: f64,
    pub max_drop: f64,
}

/// A mask outline: ring of (lat, lon) points and how far around it to mask (metres).
pub struct MaskRing {
    pub ring: Vec<[f64; 2]>,
    pub buffer_m: f64,
    /// How high what stands there can be: the ground is lowered by no more (metres). A wood
    /// over a whole mountain has no bare ground to go by, and was levelled with its valley.
    pub most_m: f64,
}

impl Terrain {
    /// Satellite height grids (Copernicus GLO-30, SRTM) measure the top of what stands on
    /// the ground: roofs and tree crowns. Under buildings (plus a buffer, because a 30 m
    /// pixel smears them out) and woods, replace the height with the ground around it:
    /// a morphological opening (min then max filter, ~40 m radius) as the first guess, then
    /// harmonic (Laplace) fill from the unmasked ground. Heights only ever go down.
    /// `window` = (lat_min, lon_min, lat_max, lon_max) limits the work to the area in use.
    pub fn clean_surface(&mut self, masks: &[MaskRing], window: [f64; 4]) -> CleanStats {
        let (nc, nr) = (self.ncols, self.nrows);
        let lat_mid = (window[0] + window[2]) / 2.0;
        let my = 111_320.0 * self.cell; // metres per cell, north
        let mx = my * lat_mid.to_radians().cos(); // metres per cell, east
                                                  // grid window (with a margin so the fill has real ground at its edge)
        let margin = (60.0 / my.min(mx)).ceil() as isize + 2;
        let col = |lon: f64| ((lon - self.xll) / self.cell - 0.5).floor() as isize;
        let row = |lat: f64| {
            ((self.yll + nr as f64 * self.cell - lat) / self.cell - 0.5).floor() as isize
        };
        let c0 = (col(window[1]) - margin).clamp(0, nc as isize - 1) as usize;
        let c1 = (col(window[3]) + margin + 1).clamp(0, nc as isize - 1) as usize;
        let r0 = (row(window[2]) - margin).clamp(0, nr as isize - 1) as usize;
        let r1 = (row(window[0]) + margin + 1).clamp(0, nr as isize - 1) as usize;
        if c1 <= c0 || r1 <= r0 {
            return CleanStats::default();
        }
        let (w, h) = (c1 - c0 + 1, r1 - r0 + 1);
        let centre_of = |r: usize, c: usize| -> (f64, f64) {
            (
                self.yll + (nr as f64 - r as f64 - 0.5) * self.cell,
                self.xll + (c as f64 + 0.5) * self.cell,
            )
        };
        // 1. mask
        let mut mask = vec![false; w * h];
        let mut most = vec![0.0f32; w * h];
        for m in masks {
            if m.ring.len() < 3 {
                continue;
            }
            // local metres around the ring's first point
            let (la0, lo0) = (m.ring[0][0], m.ring[0][1]);
            let ky = 111_320.0;
            let kx = ky * la0.to_radians().cos();
            let pts: Vec<(f64, f64)> = m
                .ring
                .iter()
                .map(|p| ((p[1] - lo0) * kx, (p[0] - la0) * ky))
                .collect();
            let (mut lamin, mut lamax, mut lomin, mut lomax) =
                (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
            for p in &m.ring {
                lamin = lamin.min(p[0]);
                lamax = lamax.max(p[0]);
                lomin = lomin.min(p[1]);
                lomax = lomax.max(p[1]);
            }
            let bl = m.buffer_m / ky;
            let bo = m.buffer_m / kx;
            let rr0 = (row(lamax + bl) - 1).max(r0 as isize);
            let rr1 = (row(lamin - bl) + 1).min(r1 as isize);
            let cc0 = (col(lomin - bo) - 1).max(c0 as isize);
            let cc1 = (col(lomax + bo) + 1).min(c1 as isize);
            for r in rr0..=rr1 {
                for c in cc0..=cc1 {
                    let (r, c) = (r as usize, c as usize);
                    let i = (r - r0) * w + (c - c0);
                    if mask[i] && most[i] >= m.most_m as f32 {
                        continue;
                    }
                    let (la, lo) = centre_of(r, c);
                    let q = ((lo - lo0) * kx, (la - la0) * ky);
                    if inside(&pts, q) || (m.buffer_m > 0.0 && dist_to_ring(&pts, q) <= m.buffer_m)
                    {
                        mask[i] = true;
                        most[i] = most[i].max(m.most_m as f32);
                    }
                }
            }
        }
        let raw: Vec<f32> = (0..h)
            .flat_map(|r| (0..w).map(move |c| (r, c)))
            .map(|(r, c)| self.data[(r + r0) * nc + c + c0])
            .collect();
        let nodata = self.nodata;
        let n_masked = mask
            .iter()
            .zip(&raw)
            .filter(|(m, v)| **m && **v != nodata)
            .count();
        if n_masked == 0 {
            return CleanStats::default();
        }
        // 2. opening: min filter then max filter (square window, radius ~40 m)
        let rad_c = (40.0 / mx).round().max(1.0) as usize;
        let rad_r = (40.0 / my).round().max(1.0) as usize;
        let filt = |src: &[f32], take_min: bool| -> Vec<f32> {
            // separable: rows then columns
            let pick = |a: f32, b: f32| {
                if a == nodata {
                    b
                } else if b == nodata {
                    a
                } else if take_min {
                    a.min(b)
                } else {
                    a.max(b)
                }
            };
            let mut tmp = vec![nodata; w * h];
            for r in 0..h {
                for c in 0..w {
                    let mut v = nodata;
                    for k in c.saturating_sub(rad_c)..=(c + rad_c).min(w - 1) {
                        v = pick(v, src[r * w + k]);
                    }
                    tmp[r * w + c] = v;
                }
            }
            let mut out = vec![nodata; w * h];
            for r in 0..h {
                for c in 0..w {
                    let mut v = nodata;
                    for k in r.saturating_sub(rad_r)..=(r + rad_r).min(h - 1) {
                        v = pick(v, tmp[k * w + c]);
                    }
                    out[r * w + c] = v;
                }
            }
            out
        };
        let opened = filt(&filt(&raw, true), false);
        let mut g: Vec<f32> = raw
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                if mask[i] && v != nodata && opened[i] != nodata {
                    v.min(opened[i].max(v - most[i]))
                } else {
                    v
                }
            })
            .collect();
        // 3. harmonic fill, never above the raw height
        for _ in 0..400 {
            let prev = g.clone();
            for r in 0..h {
                for c in 0..w {
                    let i = r * w + c;
                    if !mask[i] || raw[i] == nodata {
                        continue;
                    }
                    let (mut s, mut k) = (0.0f32, 0.0f32);
                    let mut add = |j: usize| {
                        if prev[j] != nodata {
                            s += prev[j];
                            k += 1.0;
                        }
                    };
                    if r > 0 {
                        add(i - w);
                    }
                    if r + 1 < h {
                        add(i + w);
                    }
                    if c > 0 {
                        add(i - 1);
                    }
                    if c + 1 < w {
                        add(i + 1);
                    }
                    if k > 0.0 {
                        g[i] = (s / k).max(raw[i] - most[i]).min(raw[i]);
                    }
                }
            }
        }
        let (mut sum, mut mx_drop) = (0.0f64, 0.0f64);
        for r in 0..h {
            for c in 0..w {
                let i = r * w + c;
                if mask[i] && raw[i] != nodata {
                    let d = (raw[i] - g[i]) as f64;
                    sum += d;
                    mx_drop = mx_drop.max(d);
                    self.data[(r + r0) * nc + c + c0] = g[i];
                }
            }
        }
        let inner = ((w as isize - 2 * margin).max(1) * (h as isize - 2 * margin).max(1)) as f64;
        CleanStats {
            masked: (n_masked as f64 / inner).min(1.0),
            mean_drop: sum / n_masked as f64,
            max_drop: mx_drop,
        }
    }
}

fn inside(poly: &[(f64, f64)], q: (f64, f64)) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a.1 > q.1) != (b.1 > q.1) && q.0 < (b.0 - a.0) * (q.1 - a.1) / (b.1 - a.1) + a.0 {
            c = !c;
        }
    }
    c
}

fn dist_to_ring(poly: &[(f64, f64)], q: (f64, f64)) -> f64 {
    let n = poly.len();
    let mut best = f64::MAX;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 {
            (((q.0 - a.0) * dx + (q.1 - a.1) * dy) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (px, py) = (a.0 + t * dx - q.0, a.1 + t * dy - q.1);
        best = best.min((px * px + py * py).sqrt());
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRID: &str = "ncols 3\nnrows 2\nxllcorner 10.0\nyllcorner 45.0\ncellsize 0.5\nNODATA_value -9999\n100 110 120\n0 10 20\n";

    #[test]
    fn a_wooded_mountain_keeps_its_height() {
        // a cone 200 m high, all of it wood: crowns come off, not the mountain
        let n = 60;
        let mut asc = format!(
            "ncols {n}\nnrows {n}\nxllcorner 30.0\nyllcorner 40.0\ncellsize 0.0002777\nNODATA_value -9999\n"
        );
        for r in 0..n {
            for c in 0..n {
                let d = (r as f64 - 30.0).hypot(c as f64 - 30.0);
                asc += &format!("{:.1} ", 300.0 - 8.0 * d.min(25.0));
            }
            asc.push('\n');
        }
        let mut t = Terrain::parse_asc(&asc).unwrap();
        let all = [
            [39.99, 29.99],
            [39.99, 30.03],
            [40.03, 30.03],
            [40.03, 29.99],
        ];
        let st = t.clean_surface(
            &[MaskRing {
                ring: all.to_vec(),
                buffer_m: 0.0,
                most_m: 20.0,
            }],
            [40.0, 30.0, 40.0166, 30.0166],
        );
        assert!(st.max_drop <= 20.01, "{st:?}");
        assert!(t.height(40.0083, 30.0083).unwrap() > 270.0);
    }

    #[test]
    fn parses_and_interpolates() {
        let t = Terrain::parse_asc(GRID).unwrap();
        // cell centres: row 0 (north) at lat 45.75, row 1 at 45.25; cols at lon 10.25, 10.75, 11.25
        assert!((t.height(45.75, 10.25).unwrap() - 100.0).abs() < 1e-9);
        assert!((t.height(45.25, 11.25).unwrap() - 20.0).abs() < 1e-9);
        assert!((t.height(45.5, 10.5).unwrap() - 55.0).abs() < 1e-9);
        assert!(t.height(44.0, 10.5).is_none());
    }

    #[test]
    fn rejects_short_data() {
        assert!(Terrain::parse_asc(
            "ncols 3\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 1\n1 2 3"
        )
        .is_err());
    }

    #[test]
    fn clean_surface_removes_roofs_and_never_raises() {
        // 60x60 cells of ~11 m on a gentle slope, with a 15 m "building" bump in the middle
        let n = 60;
        let cell = 0.0001;
        let mut data = vec![0f32; n * n];
        for r in 0..n {
            for c in 0..n {
                data[r * n + c] = 100.0 + c as f32 * 0.1;
                if (28..33).contains(&r) && (28..33).contains(&c) {
                    data[r * n + c] += 15.0;
                }
            }
        }
        let mut t = Terrain {
            ncols: n,
            nrows: n,
            xll: 30.0,
            yll: 40.0,
            cell,
            data,
            nodata: -9999.0,
            source: String::new(),
        };
        let before = t.clone();
        // building outline over the bump (cells 28..33 -> lon/lat edges)
        let lo = |c: f64| 30.0 + c * cell;
        let la = |r: f64| 40.0 + (n as f64 - r) * cell;
        let ring = vec![
            [la(28.0), lo(28.0)],
            [la(28.0), lo(33.0)],
            [la(33.0), lo(33.0)],
            [la(33.0), lo(28.0)],
        ];
        let st = t.clean_surface(
            &[MaskRing {
                ring,
                buffer_m: 12.0,
                most_m: 60.0,
            }],
            [40.0, 30.0, 40.006, 30.006],
        );
        assert!(st.masked > 0.0 && st.max_drop > 14.0, "{st:?}");
        let mid = t.data[30 * n + 30];
        assert!(
            (mid - (100.0 + 3.0)).abs() < 0.6,
            "ground under the building {mid}"
        );
        for (a, b) in t.data.iter().zip(&before.data) {
            assert!(a <= b);
        }
        // far from the building nothing changes
        assert_eq!(t.data[5 * n + 5], before.data[5 * n + 5]);
    }
}
