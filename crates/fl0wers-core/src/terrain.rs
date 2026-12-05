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

#[cfg(test)]
mod tests {
    use super::*;

    const GRID: &str = "ncols 3\nnrows 2\nxllcorner 10.0\nyllcorner 45.0\ncellsize 0.5\nNODATA_value -9999\n100 110 120\n0 10 20\n";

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
}
