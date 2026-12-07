// SPDX-License-Identifier: AGPL-3.0-or-later
//! Real tree positions and heights from a canopy height map (Meta / WRI Global Canopy
//! Height, about 1 m per pixel, CC BY 4.0). OpenStreetMap has few single trees; the map
//! adds the missing ones and gives every tree its measured height.
//!
//! The grid is in Web Mercator (EPSG:3857) metres, as the source tiles are. Trees are found
//! without any AI model: canopy pixels (over 2 m) away from buildings; the distance to the
//! canopy edge peaks at a crown's centre, which gives its radius; crowns are taken biggest
//! first and ones overlapping an earlier crown are dropped. Everything is deterministic.

const R: f64 = 6_378_137.0;

#[derive(Debug, Clone)]
pub struct Canopy {
    /// Web Mercator x, y (metres) of the top-left corner of the top-left pixel.
    pub x0: f64,
    pub y0: f64,
    /// Pixel size, metres (Web Mercator, i.e. stretched by 1/cos(lat) on the ground).
    pub px: f64,
    pub w: usize,
    pub h: usize,
    /// Canopy height in whole metres, row-major from the top.
    pub data: Vec<u8>,
    pub source: String,
}

/// A tree found in the canopy map: local position, crown radius and height (metres).
#[derive(Debug, Clone, Copy)]
pub struct CanopyTree {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    pub height: f64,
}

pub fn mercator(lat: f64, lon: f64) -> (f64, f64) {
    let la = lat.clamp(-85.0, 85.0).to_radians();
    (
        R * lon.to_radians(),
        R * (std::f64::consts::FRAC_PI_4 + la / 2.0).tan().ln(),
    )
}

pub fn unmercator(x: f64, y: f64) -> (f64, f64) {
    (
        (2.0 * (y / R).exp().atan() - std::f64::consts::FRAC_PI_2).to_degrees(),
        (x / R).to_degrees(),
    )
}

impl Canopy {
    /// Canopy height (m) at a point, None outside the grid.
    pub fn height(&self, lat: f64, lon: f64) -> Option<f64> {
        let (x, y) = mercator(lat, lon);
        let c = ((x - self.x0) / self.px).floor();
        let r = ((self.y0 - y) / self.px).floor();
        if c < 0.0 || r < 0.0 || c >= self.w as f64 || r >= self.h as f64 {
            return None;
        }
        Some(self.data[r as usize * self.w + c as usize] as f64)
    }

    /// Find trees. `to_local` maps (lat, lon) to scene metres; `blocked(x, y)` says a local
    /// point is under a building or water (canopy there is not a tree). `sens` 0..1 moves all
    /// thresholds together (0.5 default). At most `max` trees, biggest first.
    pub fn trees(
        &self,
        to_local: &dyn Fn(f64, f64) -> [f64; 2],
        blocked: &dyn Fn(f64, f64) -> bool,
        sens: f64,
        max: usize,
    ) -> Vec<CanopyTree> {
        let (w, h) = (self.w, self.h);
        if w < 3 || h < 3 {
            return Vec::new();
        }
        // ground metres per pixel here (Mercator stretches by 1/cos(lat))
        let (lat_mid, _) = unmercator(self.x0, self.y0 - self.px * h as f64 / 2.0);
        let gpx = self.px * lat_mid.to_radians().cos();
        let min_h = (3.0 - 1.5 * sens).max(1.0) as u8; // canopy pixel threshold
        let local_of = |r: usize, c: usize| {
            let (la, lo) = unmercator(
                self.x0 + (c as f64 + 0.5) * self.px,
                self.y0 - (r as f64 + 0.5) * self.px,
            );
            to_local(la, lo)
        };
        let mut mask = vec![false; w * h];
        for r in 0..h {
            for c in 0..w {
                if self.data[r * w + c] > min_h {
                    let p = local_of(r, c);
                    mask[r * w + c] = !blocked(p[0], p[1]);
                }
            }
        }
        // distance to the canopy edge, 3-4 chamfer, two passes
        let big = u32::MAX / 4;
        let mut d: Vec<u32> = mask.iter().map(|&m| if m { big } else { 0 }).collect();
        for r in 0..h {
            for c in 0..w {
                let i = r * w + c;
                if d[i] == 0 {
                    continue;
                }
                let mut v = d[i];
                if c > 0 {
                    v = v.min(d[i - 1] + 3);
                }
                if r > 0 {
                    v = v.min(d[i - w] + 3);
                    if c > 0 {
                        v = v.min(d[i - w - 1] + 4);
                    }
                    if c + 1 < w {
                        v = v.min(d[i - w + 1] + 4);
                    }
                }
                if c == 0 || r == 0 || c + 1 == w {
                    v = v.min(3); // the grid's edge counts as an edge
                }
                d[i] = v;
            }
        }
        for r in (0..h).rev() {
            for c in (0..w).rev() {
                let i = r * w + c;
                if d[i] == 0 {
                    continue;
                }
                let mut v = d[i];
                if c + 1 < w {
                    v = v.min(d[i + 1] + 3);
                }
                if r + 1 < h {
                    v = v.min(d[i + w] + 3);
                    if c + 1 < w {
                        v = v.min(d[i + w + 1] + 4);
                    }
                    if c > 0 {
                        v = v.min(d[i + w - 1] + 4);
                    }
                } else {
                    v = v.min(3);
                }
                d[i] = v;
            }
        }
        // crown centres: local maxima of the edge distance (ties broken by canopy height)
        let min_r = 1.2 + 1.2 * (1.0 - sens); // metres
        let mut cands: Vec<(f64, f64, usize, usize)> = Vec::new(); // (radius, height, r, c)
        for r in 1..h - 1 {
            for c in 1..w - 1 {
                let i = r * w + c;
                if d[i] == 0 {
                    continue;
                }
                let key = |j: usize| (d[j], self.data[j]);
                let me = key(i);
                let mut top = true;
                for (dr, dc) in [
                    (-1i64, -1i64),
                    (-1, 0),
                    (-1, 1),
                    (0, -1),
                    (0, 1),
                    (1, -1),
                    (1, 0),
                    (1, 1),
                ] {
                    let j = ((r as i64 + dr) as usize) * w + (c as i64 + dc) as usize;
                    if key(j) > me {
                        top = false;
                        break;
                    }
                }
                if !top {
                    continue;
                }
                let radius = (d[i] as f64 / 3.0 * gpx).min(5.0);
                if radius < min_r {
                    continue;
                }
                cands.push((radius, self.data[i] as f64, r, c));
            }
        }
        cands.sort_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then(b.1.total_cmp(&a.1))
                .then((a.2, a.3).cmp(&(b.2, b.3)))
        });
        // keep crowns that do not overlap a bigger one (12 m hash grid)
        let mut grid: std::collections::HashMap<(i64, i64), Vec<usize>> = Default::default();
        let mut out: Vec<CanopyTree> = Vec::new();
        for (radius, ht, r, c) in cands {
            if out.len() >= max {
                break;
            }
            let p = local_of(r, c);
            let cell = ((p[0] / 12.0).floor() as i64, (p[1] / 12.0).floor() as i64);
            let mut clash = false;
            'n: for gx in cell.0 - 1..=cell.0 + 1 {
                for gy in cell.1 - 1..=cell.1 + 1 {
                    for &k in grid.get(&(gx, gy)).map(|v| v.as_slice()).unwrap_or(&[]) {
                        let t = out[k];
                        if (t.x - p[0]).hypot(t.y - p[1]) < 0.8 * (t.radius + radius) {
                            clash = true;
                            break 'n;
                        }
                    }
                }
            }
            if clash {
                continue;
            }
            grid.entry(cell).or_default().push(out.len());
            out.push(CanopyTree {
                x: p[0],
                y: p[1],
                radius,
                height: ht.clamp(3.0, 40.0),
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_two_crowns_and_skips_the_roof() {
        // 60 x 40 px at 1 m around lat 40: two round crowns (r 4 and 3 px) and a "roof"
        let (lat, lon) = (40.0, 32.0);
        let (mx, my) = mercator(lat, lon);
        let px = 1.0 / lat.to_radians().cos(); // 1 m on the ground
        let (w, h) = (60usize, 40usize);
        let mut data = vec![0u8; w * h];
        let mut disc = |cx: f64, cy: f64, r: f64, v: u8| {
            for y in 0..h {
                for x in 0..w {
                    if ((x as f64 + 0.5 - cx).powi(2) + (y as f64 + 0.5 - cy).powi(2)).sqrt() <= r {
                        data[y * w + x] = v;
                    }
                }
            }
        };
        disc(12.0, 20.0, 4.5, 11);
        disc(30.0, 20.0, 3.5, 8);
        disc(48.0, 20.0, 5.0, 14); // under a building
        let can = Canopy {
            x0: mx,
            y0: my,
            px,
            w,
            h,
            data,
            source: String::new(),
        };
        let k = 111_195.0;
        let kx = k * lat.to_radians().cos();
        let local = move |la: f64, lo: f64| [(lo - lon) * kx, (la - lat) * k];
        let roof_x = local(
            unmercator(mx + 48.0 * px, my).0,
            unmercator(mx + 48.0 * px, my).1,
        )[0];
        let blocked = move |x: f64, _y: f64| (x - roof_x).abs() < 7.0;
        let t = can.trees(&local, &blocked, 0.5, 100);
        assert_eq!(t.len(), 2, "{t:?}");
        assert!((t[0].height - 11.0).abs() < 0.1 && t[0].radius > t[1].radius);
        assert!((t[1].height - 8.0).abs() < 0.1);
    }
}
