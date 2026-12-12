// SPDX-License-Identifier: AGPL-3.0-or-later
//! Real ground for `build_level` (`terrain: "auto"`): downloads the Copernicus GLO-30 tiles
//! (1°x1°, ~30 m cells, free and open) covering the level from the public AWS bucket, and cuts
//! them to a height grid around it. Tiles are cached in `<out_dir>/dem/`.

use fl0wers_core::terrain::Terrain;
use std::io::Read;
use std::path::Path;

pub const CREDIT: &str = "Copernicus DEM GLO-30 (c) DLR e.V. 2010-2014 and (c) Airbus Defence and Space GmbH 2014-2018, provided under COPERNICUS by the European Union and ESA; all rights reserved";

/// One decoded tile: heights row-major from the north-west corner.
struct Tile {
    w: usize,
    h: usize,
    lon0: f64,
    lat0: f64,
    sx: f64,
    sy: f64,
    data: Vec<f32>,
}

impl Tile {
    fn at(&self, lat: f64, lon: f64) -> Option<f32> {
        let fx = (lon - self.lon0) / self.sx - 0.5;
        let fy = (self.lat0 - lat) / self.sy - 0.5;
        let (x0, y0) = (fx.floor().max(0.0) as usize, fy.floor().max(0.0) as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        if x0 >= self.w || y0 >= self.h {
            return None;
        }
        let (tx, ty) = (
            (fx - x0 as f64).clamp(0.0, 1.0) as f32,
            (fy - y0 as f64).clamp(0.0, 1.0) as f32,
        );
        let g = |x: usize, y: usize| self.data[y * self.w + x];
        let top = g(x0, y0) * (1.0 - tx) + g(x1, y0) * tx;
        let bot = g(x0, y1) * (1.0 - tx) + g(x1, y1) * tx;
        Some(top * (1.0 - ty) + bot * ty)
    }
}

fn tile_name(lat: i32, lon: i32) -> String {
    format!(
        "Copernicus_DSM_COG_10_{}{:02}_00_{}{:03}_00_DEM",
        if lat >= 0 { 'N' } else { 'S' },
        lat.abs(),
        if lon >= 0 { 'E' } else { 'W' },
        lon.abs()
    )
}

/// Download (or reuse) a tile. Ok(None): no tile there (open sea).
fn fetch(lat: i32, lon: i32, cache: &Path) -> Result<Option<Tile>, String> {
    let name = tile_name(lat, lon);
    let path = cache.join(format!("{name}.tif"));
    if !path.exists() {
        let url = format!("https://copernicus-dem-30m.s3.amazonaws.com/{name}/{name}.tif");
        let resp = match crate::osmfetch::agent().get(&url).call() {
            Ok(r) => r,
            Err(ureq::Error::StatusCode(403 | 404)) => return Ok(None),
            Err(e) => return Err(format!("terrain download failed ({url}): {e}")),
        };
        let mut buf = Vec::new();
        resp.into_body()
            .into_reader()
            .take(200 << 20)
            .read_to_end(&mut buf)
            .map_err(|e| format!("terrain download failed ({url}): {e}"))?;
        std::fs::create_dir_all(cache).map_err(|e| e.to_string())?;
        std::fs::write(&path, &buf).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    decode(&path).map(Some)
}

fn decode(path: &Path) -> Result<Tile, String> {
    use tiff::decoder::{Decoder, DecodingResult};
    use tiff::tags::Tag;
    let err = |e: tiff::TiffError| format!("{}: {e}", path.display());
    let f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut d = Decoder::new(std::io::BufReader::new(f))
        .map_err(err)?
        .with_limits(tiff::decoder::Limits::unlimited());
    let (w, h) = d.dimensions().map_err(err)?;
    let scale = d.get_tag_f64_vec(Tag::Unknown(33550)).map_err(err)?;
    let tie = d.get_tag_f64_vec(Tag::Unknown(33922)).map_err(err)?;
    if scale.len() < 2 || tie.len() < 6 {
        return Err(format!("{}: no georeference", path.display()));
    }
    let (sx, sy) = (scale[0], scale[1]);
    let (lon0, lat0) = (tie[3] - tie[0] * sx, tie[4] + tie[1] * sy);
    let data = match d.read_image().map_err(err)? {
        DecodingResult::F32(v) => v,
        DecodingResult::F64(v) => v.into_iter().map(|x| x as f32).collect(),
        DecodingResult::I16(v) => v.into_iter().map(|x| x as f32).collect(),
        _ => return Err(format!("{}: unexpected sample type", path.display())),
    };
    Ok(Tile {
        w: w as usize,
        h: h as usize,
        lon0,
        lat0,
        sx,
        sy,
        data,
    })
}

/// A height grid (1 arc-second cells) over `[south, west, north, east]` plus `margin_m`.
pub fn terrain_for(bbox: [f64; 4], margin_m: f64, cache: &Path) -> Result<Terrain, String> {
    let [s, w, n, e] = bbox;
    let dlat = margin_m / 111_195.0;
    let dlon = dlat / ((s + n) / 2.0).to_radians().cos().max(0.05);
    let (s, w, n, e) = (s - dlat, w - dlon, n + dlat, e + dlon);
    if n - s > 0.3 || e - w > 0.3 {
        return Err("terrain: the area is too large for automatic terrain (over ~30 km)".into());
    }
    let mut tiles: Vec<((i32, i32), Option<Tile>)> = Vec::new();
    for la in s.floor() as i32..=n.floor() as i32 {
        for lo in w.floor() as i32..=e.floor() as i32 {
            tiles.push(((la, lo), fetch(la, lo, cache)?));
        }
    }
    if tiles.iter().all(|t| t.1.is_none()) {
        return Err("terrain: no elevation data here (open sea?)".into());
    }
    let cell = 1.0 / 3600.0;
    let ncols = ((e - w) / cell).ceil() as usize + 1;
    let nrows = ((n - s) / cell).ceil() as usize + 1;
    let mut data = Vec::with_capacity(ncols * nrows);
    for r in 0..nrows {
        let lat = s + (nrows - 1 - r) as f64 * cell + cell / 2.0;
        for c in 0..ncols {
            let lon = w + c as f64 * cell + cell / 2.0;
            let key = (lat.floor() as i32, lon.floor() as i32);
            let v = tiles
                .iter()
                .find(|t| t.0 == key)
                .and_then(|t| t.1.as_ref())
                .and_then(|t| t.at(lat, lon))
                .unwrap_or(0.0); // no tile: sea level
            data.push(v);
        }
    }
    Ok(Terrain {
        ncols,
        nrows,
        xll: w,
        yll: s,
        cell,
        data,
        nodata: -9999.0,
        source: CREDIT.to_string(),
    })
}

/// Extent of all nodes in an OSM XML file: [south, west, north, east].
pub fn osm_bbox(xml: &str) -> Option<[f64; 4]> {
    // the area the map was cut for, when the file says so: downloads include whole ways
    // that run far outside it (a river, a long road)
    if let Some(i) = xml.find("<bounds ") {
        let tag = &xml[i..i + xml[i..].find('>').unwrap_or(0)];
        let attr = |k: &str| -> Option<f64> {
            let j = tag.find(&format!("{k}=\""))? + k.len() + 2;
            tag[j..].split('"').next()?.parse().ok()
        };
        if let (Some(s), Some(w), Some(n), Some(e)) = (
            attr("minlat"),
            attr("minlon"),
            attr("maxlat"),
            attr("maxlon"),
        ) {
            if s < n && w < e {
                return Some([s, w, n, e]);
            }
        }
    }
    let d = fl0wers_core::osm::parse(xml).ok()?;
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for n in d.nodes.values() {
        b = [
            b[0].min(n.lat),
            b[1].min(n.lon),
            b[2].max(n.lat),
            b[3].max(n.lon),
        ];
    }
    (b[0] <= b[2]).then_some(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bbox_prefers_the_files_bounds() {
        let xml = r#"<osm><bounds minlat="38.1" minlon="27.1" maxlat="38.2" maxlon="27.2"/>
<node id="1" lat="37.0" lon="26.0"/><node id="2" lat="38.15" lon="27.15"/></osm>"#;
        assert_eq!(osm_bbox(xml), Some([38.1, 27.1, 38.2, 27.2]));
        let bare = r#"<osm><node id="1" lat="37.0" lon="26.0"/><node id="2" lat="38.0" lon="27.0"/></osm>"#;
        assert_eq!(osm_bbox(bare), Some([37.0, 26.0, 38.0, 27.0]));
    }

    #[test]
    fn tile_names() {
        assert_eq!(
            tile_name(38, 38),
            "Copernicus_DSM_COG_10_N38_00_E038_00_DEM"
        );
        assert_eq!(
            tile_name(-1, -70),
            "Copernicus_DSM_COG_10_S01_00_W070_00_DEM"
        );
    }
}
