// SPDX-License-Identifier: MIT OR Apache-2.0
//! Download the part of Meta / WRI's Global Canopy Height map (about 1 m per pixel,
//! CC BY 4.0) that covers an area, without fetching whole tiles.
//!
//! The data sits in 65,536 x 65,536 pixel GeoTIFFs, one per zoom-9 Web Mercator tile
//! (about 78 km), one image row per strip, deflate-compressed with horizontal differencing.
//! Only the header, the two strip tables for the rows needed, and one byte range holding
//! those rows are read (a 1 km area is a few MB). Results are cached.

use fl0wers_core::canopy::{mercator, Canopy};
use std::path::Path;

const BASE: &str =
    "https://dataforgood-fb-data.s3.amazonaws.com/forests/v1/alsgedi_global_v6_float/chm/";
pub const CREDIT: &str = "tree heights: Meta and World Resources Institute, High Resolution Canopy Height Maps (2024), CC BY 4.0";
const R: f64 = 6_378_137.0;
const N: usize = 65_536;

fn range(url: &str, a: u64, b: u64) -> Result<Vec<u8>, String> {
    let mut resp = crate::osmfetch::agent()
        .get(url)
        .header("Range", &format!("bytes={a}-{b}"))
        .call()
        .map_err(|e| format!("canopy map: {e}"))?;
    resp.body_mut()
        .with_config()
        .limit(512 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| format!("canopy map: {e}"))
}

fn quadkey(x: u32, y: u32, z: u32) -> String {
    (1..=z)
        .rev()
        .map(|i| {
            let m = 1 << (i - 1);
            char::from(b'0' + ((x & m != 0) as u8) + 2 * ((y & m != 0) as u8))
        })
        .collect()
}

/// (offset of the strip-offset table, offset of the strip-byte-count table) from the
/// BigTIFF header, and checks it is the layout this reader knows.
fn tables(head: &[u8]) -> Result<(u64, u64), String> {
    let u16_at = |p: usize| u16::from_le_bytes([head[p], head[p + 1]]);
    let u64_at = |p: usize| u64::from_le_bytes(head[p..p + 8].try_into().unwrap());
    if head.len() < 64 || &head[..4] != b"II+\0" {
        return Err("canopy map: not a little-endian BigTIFF".into());
    }
    let ifd = u64_at(8) as usize;
    let n = u64_at(ifd) as usize;
    let (mut offs, mut counts, mut ok) = (None, None, (false, false, false));
    for i in 0..n {
        let e = ifd + 8 + i * 20;
        if e + 20 > head.len() {
            break;
        }
        let tag = u16_at(e);
        let val = u64_at(e + 12);
        match tag {
            256 | 257 => ok.0 = (val & 0xFFFF_FFFF) as usize == N,
            259 => ok.1 = (val & 0xFFFF) == 8,
            278 => ok.2 = (val & 0xFFFF) == 1 || (val & 0xFFFF_FFFF) == 1,
            273 => offs = Some(val),
            279 => counts = Some(val),
            _ => {}
        }
    }
    match (offs, counts) {
        (Some(o), Some(c)) if ok.0 && ok.1 => Ok((o, c)),
        _ => Err("canopy map: unexpected file layout".into()),
    }
}

/// Rows r0..=r1, columns c0..=c1 of one tile.
fn read_tile(quad: &str, r0: usize, r1: usize, c0: usize, c1: usize) -> Result<Vec<u8>, String> {
    let url = format!("{BASE}{quad}.tif");
    let head = range(&url, 0, 4095)?;
    let (offs_at, counts_at) = tables(&head)?;
    let n = (r1 - r0 + 1) as u64;
    let le = |b: &[u8]| -> Vec<u64> {
        b.chunks(8)
            .map(|c| u64::from_le_bytes(c.try_into().unwrap()))
            .collect()
    };
    let offs = le(&range(
        &url,
        offs_at + 8 * r0 as u64,
        offs_at + 8 * (r0 as u64 + n) - 1,
    )?);
    let counts = le(&range(
        &url,
        counts_at + 8 * r0 as u64,
        counts_at + 8 * (r0 as u64 + n) - 1,
    )?);
    let (lo, hi) = (offs[0], offs[offs.len() - 1] + counts[counts.len() - 1]);
    if offs.windows(2).any(|w| w[1] < w[0]) || hi - lo > 300 * 1024 * 1024 {
        return Err("canopy map: rows are not stored in order".into());
    }
    let body = range(&url, lo, hi - 1)?;
    let w = c1 - c0 + 1;
    let mut out = vec![0u8; w * n as usize];
    for (k, (&o, &c)) in offs.iter().zip(&counts).enumerate() {
        let s = (o - lo) as usize;
        let row = miniz_oxide::inflate::decompress_to_vec_zlib(&body[s..s + c as usize])
            .map_err(|e| format!("canopy map: bad row: {e:?}"))?;
        if row.len() < N {
            return Err("canopy map: short row".into());
        }
        // undo horizontal differencing
        let mut acc = 0u8;
        let mut full = row;
        for v in full.iter_mut().take(c1 + 1) {
            acc = acc.wrapping_add(*v);
            *v = acc;
        }
        out[k * w..(k + 1) * w].copy_from_slice(&full[c0..=c1]);
    }
    Ok(out)
}

/// Rows `r0`..=`r1` in bands of `BAND`.
fn bands(r0: usize, r1: usize) -> impl Iterator<Item = (usize, usize)> {
    const BAND: usize = 2048;
    (r0..=r1)
        .step_by(BAND)
        .map(move |a| (a, (a + BAND - 1).min(r1)))
}

/// One band; a request that fails is tried once more (a city takes many).
fn read_band(quad: &str, a: usize, b: usize, c0: usize, c1: usize) -> Result<Vec<u8>, String> {
    read_tile(quad, a, b, c0, c1).or_else(|_| read_tile(quad, a, b, c0, c1))
}

/// Canopy heights for a box (south, west, north, east) plus a margin, cached in `cache`.
pub fn canopy_for(bbox: [f64; 4], margin_m: f64, cache: &Path) -> Result<Canopy, String> {
    let k = margin_m / 111_195.0;
    let (x0, y1) = mercator(bbox[2] + k, bbox[1] - k / bbox[0].to_radians().cos());
    let (x1, y0) = mercator(bbox[0] - k, bbox[3] + k / bbox[0].to_radians().cos());
    let tile = 2.0 * std::f64::consts::PI * R / 512.0;
    let px = tile / N as f64;
    let world_left = -std::f64::consts::PI * R;
    let world_top = std::f64::consts::PI * R;
    // global pixel columns / rows at zoom 9 x 65536
    let gc0 = ((x0 - world_left) / px).floor() as u64;
    let gc1 = ((x1 - world_left) / px).floor() as u64;
    let gr0 = ((world_top - y1) / px).floor() as u64;
    let gr1 = ((world_top - y0) / px).floor() as u64;
    let (w, h) = ((gc1 - gc0 + 1) as usize, (gr1 - gr0 + 1) as usize);
    // (one byte a pixel: 1.5 GB, about 35 km each way at 40 degrees)
    if w.saturating_mul(h) > 1_500_000_000 {
        return Err("canopy map: area too large (over about 35 x 35 km)".into());
    }
    std::fs::create_dir_all(cache).ok();
    let file = cache.join(format!("chm_{gc0}_{gr0}_{w}_{h}.bin"));
    let data = match std::fs::read(&file) {
        Ok(d) if d.len() == w * h => d,
        _ => {
            let mut data = vec![0u8; w * h];
            let n = N as u64;
            for ty in gr0 / n..=gr1 / n {
                for tx in gc0 / n..=gc1 / n {
                    let r0 = gr0.max(ty * n) - ty * n;
                    let r1 = gr1.min(ty * n + n - 1) - ty * n;
                    let c0 = gc0.max(tx * n) - tx * n;
                    let c1 = gc1.min(tx * n + n - 1) - tx * n;
                    let quad = quadkey(tx as u32, ty as u32, 9);
                    let pw = (c1 - c0 + 1) as usize;
                    // a band of rows at a time: each row in the file is 78 km long, so a
                    // whole city's rows are more than one request should bring
                    for (a, b) in bands(r0 as usize, r1 as usize) {
                        let part = read_band(&quad, a, b, c0 as usize, c1 as usize)?;
                        for (k, row) in part.chunks_exact(pw).enumerate() {
                            let gy = ty as usize * N + a + k - gr0 as usize;
                            let gx = (tx * n + c0) as usize - gc0 as usize;
                            data[gy * w + gx..gy * w + gx + pw].copy_from_slice(row);
                        }
                    }
                }
            }
            let _ = std::fs::write(&file, &data);
            data
        }
    };
    Ok(Canopy {
        x0: world_left + gc0 as f64 * px,
        y0: world_top - gr0 as f64 * px,
        px,
        w,
        h,
        data,
        source: CREDIT.to_string(),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn bands_cover_every_row_once() {
        let v: Vec<_> = super::bands(100, 5000).collect();
        assert_eq!(v, [(100, 2147), (2148, 4195), (4196, 5000)]);
        assert_eq!(super::bands(7, 7).collect::<Vec<_>>(), [(7, 7)]);
    }

    #[test]
    fn quadkey_matches_bing() {
        // Kızılay, Ankara at zoom 9
        let (lat, lon) = (39.9208f64, 32.8541f64);
        let n = 512.0;
        let x = ((lon + 180.0) / 360.0 * n) as u32;
        let la = lat.to_radians();
        let y = ((1.0 - (la.tan() + 1.0 / la.cos()).ln() / std::f64::consts::PI) / 2.0 * n) as u32;
        assert_eq!(super::quadkey(x, y, 9), "122101112");
    }
}
