// SPDX-License-Identifier: MIT OR Apache-2.0
//! When a place was first built up: DLR's World Settlement Footprint Evolution (30 m,
//! yearly 1985-2015, CC BY 4.0). A pixel holds the first year it was seen built up;
//! 1985 means "1985 or earlier". It cannot date a single building, but it tells an old
//! town quarter from a new estate, which helps choose a style where the map is silent.

#[derive(Debug, Clone)]
pub struct Settled {
    /// Longitude / latitude of the top-left corner of the top-left pixel.
    pub lon0: f64,
    pub lat0: f64,
    /// Pixel size in degrees.
    pub px: f64,
    pub w: usize,
    pub h: usize,
    /// Year first built up, 0 = never (up to 2015).
    pub data: Vec<u16>,
    pub source: String,
}

impl Settled {
    pub fn at(&self, lat: f64, lon: f64) -> Option<u16> {
        let c = ((lon - self.lon0) / self.px).floor();
        let r = ((self.lat0 - lat) / self.px).floor();
        if c < 0.0 || r < 0.0 || c >= self.w as f64 || r >= self.h as f64 {
            return None;
        }
        Some(self.data[r as usize * self.w + c as usize])
    }

    /// The year a building's spot was first built up: the median of the built-up pixels
    /// under its outline's centre and corners (lat, lon pairs). When none is built up, a
    /// `big` building (one 30 m pixels cannot miss) counts as built after 2015.
    pub fn year_of(&self, pts: &[[f64; 2]], big: bool) -> Option<u16> {
        let mut ys: Vec<u16> = pts
            .iter()
            .filter_map(|p| self.at(p[0], p[1]))
            .filter(|y| (1985..=2030).contains(y))
            .collect();
        if ys.is_empty() {
            // a big building on ground WSF never saw built up: built after 2015 (the data's
            // last year); small ones may simply be too small for 30 m pixels
            let inside = pts.iter().filter(|p| self.at(p[0], p[1]).is_some()).count();
            return (big && inside == pts.len() && inside > 0).then_some(2016);
        }
        ys.sort_unstable();
        Some(ys[ys.len() / 2])
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn median_year_of_built_pixels() {
        let s = super::Settled {
            lon0: 32.0,
            lat0: 40.0,
            px: 0.001,
            w: 3,
            h: 1,
            data: vec![0, 1990, 2008],
            source: String::new(),
        };
        assert_eq!(s.at(39.9995, 32.0005), Some(0));
        assert_eq!(
            s.year_of(
                &[[39.9995, 32.0015], [39.9995, 32.0025], [39.9995, 32.0005]],
                false
            ),
            Some(2008)
        );
        assert_eq!(s.year_of(&[[39.9995, 32.0005]], false), None);
        assert_eq!(s.year_of(&[[39.9995, 32.0005]], true), Some(2016));
        assert_eq!(s.year_of(&[[38.0, 32.0005]], true), None); // outside the grid
    }
}
