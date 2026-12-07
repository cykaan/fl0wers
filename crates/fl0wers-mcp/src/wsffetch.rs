// SPDX-License-Identifier: AGPL-3.0-or-later
//! DLR World Settlement Footprint Evolution (30 m, 1985-2015, CC BY 4.0): the year each
//! spot was first built up. Tiles are 2 x 2 degrees (a few MB), downloaded whole and cached.

use fl0wers_core::settled::Settled;
use std::io::Read;
use std::path::Path;

pub const CREDIT: &str = "settlement age: World Settlement Footprint Evolution (c) DLR, CC BY 4.0";

/// Read a WSF GeoTIFF and keep the part covering `bbox` (south, west, north, east).
pub fn read(path: &Path, bbox: [f64; 4]) -> Result<Settled, String> {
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
    let (px, lon0, lat0) = (scale[0], tie[3], tie[4]);
    let full: Vec<u16> = match d.read_image().map_err(err)? {
        DecodingResult::I32(v) => v.into_iter().map(|x| x.clamp(0, 65535) as u16).collect(),
        DecodingResult::U16(v) => v,
        DecodingResult::I16(v) => v.into_iter().map(|x| x.max(0) as u16).collect(),
        DecodingResult::U32(v) => v.into_iter().map(|x| x.min(65535) as u16).collect(),
        _ => return Err(format!("{}: unexpected sample type", path.display())),
    };
    let (w, h) = (w as usize, h as usize);
    let c0 = (((bbox[1] - lon0) / px).floor().max(0.0) as usize).min(w - 1);
    let c1 = (((bbox[3] - lon0) / px).ceil().max(0.0) as usize).min(w - 1);
    let r0 = (((lat0 - bbox[2]) / px).floor().max(0.0) as usize).min(h - 1);
    let r1 = (((lat0 - bbox[0]) / px).ceil().max(0.0) as usize).min(h - 1);
    let (cw, ch) = (c1 - c0 + 1, r1 - r0 + 1);
    let mut data = vec![0u16; cw * ch];
    for r in 0..ch {
        data[r * cw..(r + 1) * cw].copy_from_slice(&full[(r0 + r) * w + c0..(r0 + r) * w + c1 + 1]);
    }
    Ok(Settled {
        lon0: lon0 + c0 as f64 * px,
        lat0: lat0 - r0 as f64 * px,
        px,
        w: cw,
        h: ch,
        data,
        source: CREDIT.into(),
    })
}

/// Download (or reuse) the tile under the box's centre and cut the box out of it.
pub fn settled_for(bbox: [f64; 4], cache: &Path) -> Result<Settled, String> {
    let (lat, lon) = ((bbox[0] + bbox[2]) / 2.0, (bbox[1] + bbox[3]) / 2.0);
    let (tx, ty) = (
        (lon / 2.0).floor() as i32 * 2,
        (lat / 2.0).floor() as i32 * 2,
    );
    let name = format!("WSFevolution_v1_{tx}_{ty}");
    let path = cache.join(format!("{name}.tif"));
    if !path.exists() {
        let url = format!("https://download.geoservice.dlr.de/WSF_EVO/files/{name}/{name}.tif");
        let resp = crate::osmfetch::agent()
            .get(&url)
            .call()
            .map_err(|e| format!("settlement age download failed ({url}): {e}"))?;
        let mut buf = Vec::new();
        resp.into_body()
            .into_reader()
            .take(200 << 20)
            .read_to_end(&mut buf)
            .map_err(|e| format!("settlement age download failed: {e}"))?;
        std::fs::create_dir_all(cache).map_err(|e| e.to_string())?;
        std::fs::write(&path, &buf).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    read(&path, bbox)
}
