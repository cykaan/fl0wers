// SPDX-License-Identifier: MIT OR Apache-2.0
//! Building heights from Google's GEM-15 (15 m global surface and terrain models,
//! CC BY 4.0, commercial use allowed): surface (band 4, a high percentile of the surface)
//! minus terrain gives the height of what stands on the ground.
//!
//! GEM-15 sits on Google Cloud as cloud-optimised GeoTIFFs, one per 1° cell, in that cell's
//! UTM zone: 512 x 512 pixel tiles, deflate-compressed float32. Only the header, the tile
//! tables and the tiles over the area are read (a 1 km area is a few hundred kB); every range
//! read is cached.

use fl0wers_core::heightgrid::{utm, HeightGrid};
use std::path::Path;

const BASE: &str = "https://storage.googleapis.com/climate-and-sustainability/gem-15/";
pub const CREDIT: &str =
    "GEM-15 surface and terrain heights (This dataset is produced by Google, CC BY 4.0)";

/// Reads `len` bytes of `url` from `start`.
pub type Ranged<'a> = dyn Fn(&str, u64, u64) -> Result<Vec<u8>, String> + 'a;

/// The GEM-15 folder for the 1° cell holding (lat, lon), e.g. `p30_p30/w38s38/`.
pub fn cell_dir(lat: f64, lon: f64) -> String {
    let (la, lo) = (lat.floor() as i64, lon.floor() as i64);
    let ten = |x: i64| x.div_euclid(10) * 10;
    let tag = |x: i64| format!("{}{}", if x >= 0 { "p" } else { "m" }, x.abs());
    format!("{}_{}/w{lo}s{la}/", tag(ten(la)), tag(ten(lo)))
}

/// What the reader needs from a GeoTIFF's first directory.
#[derive(Debug, Clone)]
pub struct Tiff {
    pub w: u64,
    pub h: u64,
    pub tw: u64,
    pub th: u64,
    pub spp: u64,
    pub compression: u64,
    pub offsets: Vec<u64>,
    pub counts: Vec<u64>,
    /// Top-left corner (easting, northing) and pixel size.
    pub x0: f64,
    pub y0: f64,
    pub px: f64,
    /// EPSG code of the projection (326zz: UTM north zone zz).
    pub epsg: u64,
}

/// Parse a little-endian BigTIFF's first directory. `head` is the file's start; arrays
/// stored outside it are fetched with `more(offset, length)`.
pub fn parse_tiff(
    head: &[u8],
    more: &dyn Fn(u64, u64) -> Result<Vec<u8>, String>,
) -> Result<Tiff, String> {
    if head.len() < 16 || &head[..4] != b"II+\0" {
        return Err("GEM-15: not a little-endian BigTIFF".into());
    }
    let u16_at = |b: &[u8], p: usize| u16::from_le_bytes([b[p], b[p + 1]]) as u64;
    let u32_at = |b: &[u8], p: usize| u32::from_le_bytes(b[p..p + 4].try_into().unwrap()) as u64;
    let u64_at = |b: &[u8], p: usize| u64::from_le_bytes(b[p..p + 8].try_into().unwrap());
    let f64_at = |b: &[u8], p: usize| f64::from_le_bytes(b[p..p + 8].try_into().unwrap());
    let ifd = u64_at(head, 8) as usize;
    if ifd + 8 > head.len() {
        return Err("GEM-15: directory outside the header".into());
    }
    let n = u64_at(head, ifd) as usize;
    let size_of = |t: u64| match t {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 => 4,
        _ => 8,
    };
    // (type, count, bytes of the values)
    let mut tags: std::collections::HashMap<u64, (u64, u64, Vec<u8>)> = Default::default();
    for i in 0..n {
        let e = ifd + 8 + i * 20;
        if e + 20 > head.len() {
            return Err("GEM-15: directory cut short".into());
        }
        let (tag, typ, cnt) = (u16_at(head, e), u16_at(head, e + 2), u64_at(head, e + 4));
        let len = cnt * size_of(typ);
        let bytes = if len <= 8 {
            head[e + 12..e + 12 + len as usize].to_vec()
        } else {
            let off = u64_at(head, e + 12);
            if off + len <= head.len() as u64 {
                head[off as usize..(off + len) as usize].to_vec()
            } else if matches!(tag, 324 | 325) {
                more(off, len)?
            } else {
                continue;
            }
        };
        tags.insert(tag, (typ, cnt, bytes));
    }
    let ints = |tag: u64| -> Vec<u64> {
        tags.get(&tag)
            .map(|(t, c, b)| {
                (0..*c as usize)
                    .map(|i| match t {
                        3 => u16_at(b, i * 2),
                        4 => u32_at(b, i * 4),
                        _ => u64_at(b, i * 8),
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let one = |tag: u64| ints(tag).first().copied();
    let doubles = |tag: u64| -> Vec<f64> {
        tags.get(&tag)
            .map(|(_, c, b)| (0..*c as usize).map(|i| f64_at(b, i * 8)).collect())
            .unwrap_or_default()
    };
    let scale = doubles(33550);
    let tie = doubles(33922);
    if scale.len() < 2 || tie.len() < 6 {
        return Err("GEM-15: no georeference".into());
    }
    // ProjectedCSTypeGeoKey (3072) in the GeoKey directory
    let keys = ints(34735);
    let epsg = keys
        .chunks(4)
        .skip(1)
        .find(|k| k.len() == 4 && k[0] == 3072)
        .map(|k| k[3])
        .unwrap_or(0);
    Ok(Tiff {
        w: one(256).ok_or("GEM-15: no width")?,
        h: one(257).ok_or("GEM-15: no height")?,
        tw: one(322).ok_or("GEM-15: not tiled")?,
        th: one(323).ok_or("GEM-15: not tiled")?,
        spp: one(277).unwrap_or(1),
        compression: one(259).unwrap_or(1),
        offsets: ints(324),
        counts: ints(325),
        x0: tie[3] - tie[0] * scale[0],
        y0: tie[4] + tie[1] * scale[1],
        px: scale[0],
        epsg,
    })
}

/// Band `band` (0-based) of the pixels in columns c0..c1 and rows r0..r1 (exclusive), NaN
/// where the file has no tile.
pub fn read_window(
    t: &Tiff,
    band: u64,
    (c0, c1, r0, r1): (u64, u64, u64, u64),
    tile: &dyn Fn(u64, u64) -> Result<Vec<u8>, String>,
) -> Result<Vec<f32>, String> {
    if t.compression != 8 && t.compression != 32946 && t.compression != 1 {
        return Err(format!(
            "GEM-15: compression {} not supported",
            t.compression
        ));
    }
    let (w, h) = ((c1 - c0) as usize, (r1 - r0) as usize);
    let mut out = vec![f32::NAN; w * h];
    let across = t.w.div_ceil(t.tw);
    for ty in r0 / t.th..=(r1 - 1) / t.th {
        for tx in c0 / t.tw..=(c1 - 1) / t.tw {
            let i = (ty * across + tx) as usize;
            let (Some(&off), Some(&cnt)) = (t.offsets.get(i), t.counts.get(i)) else {
                continue;
            };
            if cnt == 0 {
                continue;
            }
            let raw = tile(off, cnt)?;
            let data = if t.compression == 1 {
                raw
            } else {
                miniz_oxide::inflate::decompress_to_vec_zlib(&raw)
                    .map_err(|e| format!("GEM-15: tile {i}: {e:?}"))?
            };
            let need = (t.tw * t.th * t.spp * 4) as usize;
            if data.len() < need {
                return Err(format!("GEM-15: tile {i} is short"));
            }
            for yy in 0..t.th {
                let r = ty * t.th + yy;
                if r < r0 || r >= r1 {
                    continue;
                }
                for xx in 0..t.tw {
                    let c = tx * t.tw + xx;
                    if c < c0 || c >= c1 {
                        continue;
                    }
                    let p = (((yy * t.tw + xx) * t.spp + band) * 4) as usize;
                    let v = f32::from_le_bytes(data[p..p + 4].try_into().unwrap());
                    out[(r - r0) as usize * w + (c - c0) as usize] = v;
                }
            }
        }
    }
    Ok(out)
}

/// The height grid (surface band 4 minus terrain) over `bbox` (south, west, north, east)
/// for the 1° cell holding its middle, read through `get(url, start, len)`.
pub fn grid_with(bbox: [f64; 4], get: &Ranged) -> Result<HeightGrid, String> {
    let (lat, lon) = ((bbox[0] + bbox[2]) / 2.0, (bbox[1] + bbox[3]) / 2.0);
    let dir = format!("{BASE}{}", cell_dir(lat, lon));
    let open = |kind: &str| -> Result<(String, Tiff), String> {
        let url = format!("{dir}{kind}/zall/mosaic.tif");
        let head = get(&url, 0, 65_536)?;
        let t = parse_tiff(&head, &|o, l| get(&url, o, l))?;
        Ok((url, t))
    };
    let (dsm_url, dsm) = open("dsm")?;
    let (dtm_url, dtm) = open("dtm")?;
    let zone = match dsm.epsg {
        32601..=32660 => (dsm.epsg - 32600) as u32,
        e => return Err(format!("{NOT_COVERED} (projection EPSG:{e})")),
    };
    // the box in UTM, plus a cell of margin
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for la in [bbox[0], lat, bbox[2]] {
        for lo in [bbox[1], lon, bbox[3]] {
            let (x, y) = utm(la, lo, zone);
            xs.push(x);
            ys.push(y);
        }
    }
    let fold = |v: &[f64], f: fn(f64, f64) -> f64, s: f64| v.iter().copied().fold(s, f);
    let (xmin, xmax) = (fold(&xs, f64::min, f64::MAX), fold(&xs, f64::max, f64::MIN));
    let (ymin, ymax) = (fold(&ys, f64::min, f64::MAX), fold(&ys, f64::max, f64::MIN));
    let window = |t: &Tiff| -> Option<(u64, u64, u64, u64)> {
        let c0 = ((xmin - t.x0) / t.px).floor() as i64 - 1;
        let c1 = ((xmax - t.x0) / t.px).ceil() as i64 + 1;
        let r0 = ((t.y0 - ymax) / t.px).floor() as i64 - 1;
        let r1 = ((t.y0 - ymin) / t.px).ceil() as i64 + 1;
        let c0 = c0.max(0) as u64;
        let r0 = r0.max(0) as u64;
        let c1 = (c1.max(0) as u64).min(t.w);
        let r1 = (r1.max(0) as u64).min(t.h);
        (c1 > c0 && r1 > r0).then_some((c0, c1, r0, r1))
    };
    let win = window(&dsm).ok_or(NOT_COVERED)?;
    // the two may start at different corners (the cell of Istanbul's Bosphorus: the terrain
    // begins 4,096 rows further north), but on the same pixels: whole cells apart
    let (dc, dr) = ((dsm.x0 - dtm.x0) / dsm.px, (dtm.y0 - dsm.y0) / dsm.px);
    let whole = |v: f64| (v - v.round()).abs() < 1e-6;
    if dtm.px != dsm.px || dtm.epsg != dsm.epsg || !whole(dc) || !whole(dr) {
        return Err("GEM-15: surface and terrain grids differ".into());
    }
    let (dc, dr) = (dc.round() as i64, dr.round() as i64);
    // the same window in the terrain's own columns and rows, kept inside it
    let cut = |v: u64, d: i64, max: u64| (v as i64 + d).clamp(0, max as i64) as u64;
    let win_t = (
        cut(win.0, dc, dtm.w),
        cut(win.1, dc, dtm.w),
        cut(win.2, dr, dtm.h),
        cut(win.3, dr, dtm.h),
    );
    if win_t.1 <= win_t.0 || win_t.3 <= win_t.2 {
        return Err(NOT_COVERED.into());
    }
    let top = read_window(&dsm, 3.min(dsm.spp - 1), win, &|o, l| get(&dsm_url, o, l))?;
    let ground = read_window(&dtm, 0, win_t, &|o, l| get(&dtm_url, o, l))?;
    let (w, h) = ((win.1 - win.0) as usize, (win.3 - win.2) as usize);
    let ground_at = |c: u64, r: u64| -> f32 {
        let (c, r) = (c as i64 + dc, r as i64 + dr);
        if c < win_t.0 as i64 || c >= win_t.1 as i64 || r < win_t.2 as i64 || r >= win_t.3 as i64 {
            return f32::NAN;
        }
        let row = (r - win_t.2 as i64) as usize;
        ground[row * (win_t.1 - win_t.0) as usize + (c - win_t.0 as i64) as usize]
    };
    let data: Vec<f32> = (0..w * h)
        .map(|i| top[i] - ground_at(win.0 + (i % w) as u64, win.2 + (i / w) as u64))
        .collect();
    Ok(HeightGrid {
        zone,
        x0: dsm.x0 + win.0 as f64 * dsm.px,
        y0: dsm.y0 - win.2 as f64 * dsm.px,
        cell: dsm.px,
        w,
        h,
        data,
        source: CREDIT.to_string(),
    })
}

/// How an error starts when the download itself failed (no network): the callers keep quiet
/// about it unless the grid was asked for, but not about data they cannot read.
pub const OFFLINE: &str = "GEM-15 download: ";
/// The same for a place the grid does not cover.
pub const NOT_COVERED: &str = "GEM-15 does not cover this area";

fn http_range(url: &str, start: u64, len: u64) -> Result<Vec<u8>, String> {
    let mut resp = crate::osmfetch::agent()
        .get(url)
        .header("Range", &format!("bytes={start}-{}", start + len - 1))
        .call()
        .map_err(|e| format!("{OFFLINE}{e}"))?;
    resp.body_mut()
        .with_config()
        .limit(256 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| format!("{OFFLINE}{e}"))
}

/// The height grid over `bbox`, downloading what `cache` does not have.
pub fn grid_for(bbox: [f64; 4], cache: &Path) -> Result<HeightGrid, String> {
    std::fs::create_dir_all(cache).map_err(|e| format!("GEM-15 cache: {e}"))?;
    let get = |url: &str, start: u64, len: u64| -> Result<Vec<u8>, String> {
        let key: String = format!("{}_{start}_{len}", url.trim_start_matches(BASE))
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let path = cache.join(key);
        if let Ok(b) = std::fs::read(&path) {
            return Ok(b);
        }
        let b = http_range(url, start, len)?;
        let _ = std::fs::write(&path, &b);
        Ok(b)
    };
    grid_with(bbox, &get)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cell_folders_follow_gem15_naming() {
        assert_eq!(cell_dir(38.35, 38.31), "p30_p30/w38s38/");
        assert_eq!(cell_dir(41.01, 28.98), "p40_p20/w28s41/");
        assert_eq!(cell_dir(36.9, 37.56), "p30_p30/w37s36/");
    }

    /// A tiny BigTIFF like GEM-15's: 4 x 4 pixels in 2 x 2 tiles of 2 x 2, `spp` bands,
    /// deflate, value = band * 100 + row * 10 + col.
    fn tiny(spp: u64) -> Vec<u8> {
        tiny_at(spp, 4_331_520.0)
    }

    fn tiny_at(spp: u64, y0: f64) -> Vec<u8> {
        let mut tiles = Vec::new();
        for ty in 0..2u64 {
            for tx in 0..2u64 {
                let mut raw = Vec::new();
                for yy in 0..2u64 {
                    for xx in 0..2u64 {
                        for b in 0..spp {
                            let v = (b * 100 + (ty * 2 + yy) * 10 + tx * 2 + xx) as f32;
                            raw.extend_from_slice(&v.to_le_bytes());
                        }
                    }
                }
                tiles.push(miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6));
            }
        }
        let mut f = b"II+\0".to_vec();
        f.extend_from_slice(&8u16.to_le_bytes());
        f.extend_from_slice(&0u16.to_le_bytes());
        f.extend_from_slice(&16u64.to_le_bytes());
        // directory at 16 with 11 entries; data after it
        let n = 11u64;
        let data_at = 16 + 8 + n * 20 + 8;
        let mut data: Vec<u8> = Vec::new();
        let mut entries: Vec<(u16, u16, u64, Vec<u8>)> = Vec::new();
        let short = |v: u16| v.to_le_bytes().to_vec();
        entries.push((256, 3, 1, short(4)));
        entries.push((257, 3, 1, short(4)));
        entries.push((259, 3, 1, short(8)));
        entries.push((277, 3, 1, short(spp as u16)));
        entries.push((322, 3, 1, short(2)));
        entries.push((323, 3, 1, short(2)));
        // tile data first, then the arrays
        let mut offs = Vec::new();
        for t in &tiles {
            offs.push(data_at + data.len() as u64);
            data.extend_from_slice(t);
        }
        let o: Vec<u8> = offs.iter().flat_map(|v| v.to_le_bytes()).collect();
        let c: Vec<u8> = tiles
            .iter()
            .flat_map(|t| (t.len() as u64).to_le_bytes())
            .collect();
        entries.push((324, 16, 4, o));
        entries.push((325, 16, 4, c));
        let sc: Vec<u8> = [15.0f64, 15.0, 0.0]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        entries.push((33550, 12, 3, sc));
        let tp: Vec<u8> = [0.0f64, 0.0, 0.0, 399_360.0, y0, 0.0]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        entries.push((33922, 12, 6, tp));
        let gk: Vec<u8> = [1u16, 1, 0, 1, 3072, 0, 1, 32637]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        entries.push((34735, 3, 8, gk));
        let mut dir = n.to_le_bytes().to_vec();
        for (tag, typ, cnt, bytes) in entries {
            dir.extend_from_slice(&tag.to_le_bytes());
            dir.extend_from_slice(&typ.to_le_bytes());
            dir.extend_from_slice(&cnt.to_le_bytes());
            if bytes.len() <= 8 {
                let mut v = bytes.clone();
                v.resize(8, 0);
                dir.extend_from_slice(&v);
            } else {
                dir.extend_from_slice(&(data_at + data.len() as u64).to_le_bytes());
                data.extend_from_slice(&bytes);
            }
        }
        dir.extend_from_slice(&0u64.to_le_bytes());
        f.extend_from_slice(&dir);
        assert_eq!(f.len() as u64, data_at);
        f.extend_from_slice(&data);
        f
    }

    #[test]
    fn reads_tiles_bands_and_georeference() {
        let file = tiny(5);
        let t = parse_tiff(&file, &|o, l| {
            Ok(file[o as usize..(o + l) as usize].to_vec())
        })
        .unwrap();
        assert_eq!((t.w, t.h, t.tw, t.spp, t.epsg), (4, 4, 2, 5, 32637));
        assert_eq!((t.x0, t.y0, t.px), (399_360.0, 4_331_520.0, 15.0));
        let get = |o: u64, l: u64| Ok(file[o as usize..(o + l) as usize].to_vec());
        // band 4 (index 3), columns 1..3, rows 1..4: crosses all four tiles
        let v = read_window(&t, 3, (1, 3, 1, 4), &get).unwrap();
        assert_eq!(v, vec![311.0, 312.0, 321.0, 322.0, 331.0, 332.0]);
    }

    #[test]
    fn a_terrain_grid_that_starts_elsewhere_is_lined_up() {
        // the terrain starts `up` cells further north, as in the Bosphorus' cell
        let grid = |up: f64| {
            let (dsm, dtm) = (tiny(5), tiny_at(1, 4_331_520.0 + 15.0 * up));
            let get = |url: &str, o: u64, l: u64| -> Result<Vec<u8>, String> {
                let f = if url.contains("/dsm/") { &dsm } else { &dtm };
                Ok(f[o as usize..((o + l) as usize).min(f.len())].to_vec())
            };
            // a box around the middle of the 4 x 4 cells
            let (lat, lon) = (39.126775, 37.836048);
            grid_with([lat - 1e-5, lon - 1e-5, lat + 1e-5, lon + 1e-5], &get)
        };
        let same = grid(0.0).unwrap();
        // band 3 is 300 more than band 0 at the same cell
        assert!(same.data.iter().all(|v| *v == 300.0), "{:?}", same.data);
        // one row further north: the terrain under a surface row r is its row r + 1, 10 more
        let one = grid(1.0).unwrap();
        assert_eq!((one.w, one.h, one.y0), (same.w, same.h, same.y0));
        let known: Vec<f32> = one.data.iter().copied().filter(|v| v.is_finite()).collect();
        assert!(
            !known.is_empty() && known.iter().all(|v| *v == 290.0),
            "{known:?}"
        );
        // half a cell apart, or nowhere near: no guess
        assert!(grid(0.5).unwrap_err().contains("differ"));
        assert!(grid(100.0).unwrap_err().contains(NOT_COVERED));
    }

    #[test]
    fn header_arrays_outside_the_first_bytes_are_fetched() {
        let file = tiny(1);
        let calls = std::cell::Cell::new(0);
        let more = |o: u64, l: u64| {
            calls.set(calls.get() + 1);
            Ok(file[o as usize..(o + l) as usize].to_vec())
        };
        // only the directory is in the "header": arrays and tiles are past it
        let head = &file[..16 + 8 + 11 * 20 + 8];
        let t = parse_tiff(head, &more).unwrap_err();
        // georeference arrays are past the header too: reported, not guessed
        assert!(t.contains("georeference"), "{t}");
        // the two tile tables were fetched separately
        assert_eq!(calls.get(), 2);
        let t = parse_tiff(&file, &more).unwrap();
        assert_eq!(t.offsets.len(), 4);
        assert_eq!(
            calls.get(),
            2,
            "nothing more fetched when the header holds it all"
        );
    }
}

#[cfg(test)]
mod replay {
    /// Development check against real GEM-15 bytes fetched elsewhere into FL0WERS_GEM_REPLAY
    /// (one file per range, named like the cache); missing ranges are listed in `need.txt`.
    #[test]
    #[ignore]
    fn real_tile_from_replayed_ranges() {
        let Ok(dir) = std::env::var("FL0WERS_GEM_REPLAY") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let need = std::cell::RefCell::new(Vec::new());
        let get = |url: &str, start: u64, len: u64| -> Result<Vec<u8>, String> {
            let key: String = format!("{}_{start}_{len}", url.trim_start_matches(super::BASE))
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            match std::fs::read(dir.join(&key)) {
                Ok(b) => Ok(b),
                // a tile: list it and stand in an empty one, so one run lists every tile
                Err(_) if start > 65_536 && len > 1000 => {
                    need.borrow_mut().push(format!("{key} {url} {start} {len}"));
                    Ok(miniz_oxide::deflate::compress_to_vec_zlib(
                        &vec![0u8; 512 * 512 * 5 * 4],
                        1,
                    ))
                }
                Err(_) => {
                    need.borrow_mut().push(format!("{key} {url} {start} {len}"));
                    Err("missing".to_string())
                }
            }
        };
        // FL0WERS_GEM_BBOX=s,w,n,e picks the area (default: a square in Malatya)
        let bbox: [f64; 4] = std::env::var("FL0WERS_GEM_BBOX")
            .ok()
            .and_then(|v| {
                let p: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                (p.len() == 4).then(|| [p[0], p[1], p[2], p[3]])
            })
            .unwrap_or([38.3485, 38.3033, 38.3575, 38.3147]);
        let r = super::grid_with(bbox, &get);
        std::fs::write(dir.join("need.txt"), need.borrow().join("\n")).unwrap();
        let g = r.unwrap();
        let ok = g.data.iter().filter(|v| v.is_finite()).count();
        eprintln!(
            "grid {}x{} cell {} zone {} finite {} max {:?}",
            g.w,
            g.h,
            g.cell,
            g.zone,
            ok,
            g.data
                .iter()
                .copied()
                .filter(|v| v.is_finite())
                .fold(f32::MIN, f32::max)
        );
        std::fs::write(dir.join("grid.json"), serde_json::to_string(&serde_json::json!({
            "x0": g.x0, "y0": g.y0, "cell": g.cell, "w": g.w, "h": g.h, "data": g.data.iter().map(|v| if v.is_finite() { *v as f64 } else { -999.0 }).collect::<Vec<_>>()
        })).unwrap()).unwrap();
    }
}
