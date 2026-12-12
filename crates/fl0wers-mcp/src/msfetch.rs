// SPDX-License-Identifier: AGPL-3.0-or-later
//! Download Microsoft's Global ML Building Footprints (ODbL) for an area: outlines found in
//! satellite images, for the buildings OpenStreetMap lacks (whole villages often are).
//!
//! Microsoft publishes one gzip file of GeoJSON lines per country and zoom-9 quadkey (about
//! 78 km), listed in `dataset-links.csv`. The list (refreshed every 30 days) and each file are
//! cached, so an area is downloaded once.

use fl0wers_core::footprints::{parse_geojsonl, Footprint};
use std::path::Path;

const LINKS: &str =
    "https://minedbuildings.z5.web.core.windows.net/global-buildings/dataset-links.csv";
pub const CREDIT: &str = "Microsoft Global ML Building Footprints (ODbL)";

fn fetch(url: &str) -> Result<Vec<u8>, String> {
    let mut resp = crate::osmfetch::agent()
        .get(url)
        .call()
        .map_err(|e| format!("building footprints: {e}"))?;
    resp.body_mut()
        .with_config()
        .limit(1024 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| format!("building footprints: {e}"))
}

/// A gzip file's contents (one member, as Microsoft's files are).
pub fn gunzip(b: &[u8]) -> Result<Vec<u8>, String> {
    if b.len() < 18 || b[0] != 0x1f || b[1] != 0x8b || b[2] != 8 {
        return Err("not a gzip file".into());
    }
    let flags = b[3];
    let mut p = 10;
    if flags & 4 != 0 {
        let n = u16::from_le_bytes([b[p], b[p + 1]]) as usize;
        p += 2 + n;
    }
    for bit in [8u8, 16] {
        if flags & bit != 0 {
            while p < b.len() && b[p] != 0 {
                p += 1;
            }
            p += 1;
        }
    }
    if flags & 2 != 0 {
        p += 2;
    }
    let body = b.get(p..).ok_or("gzip header past end")?;
    miniz_oxide::inflate::decompress_to_vec(body).map_err(|e| format!("gzip: {e:?}"))
}

/// The zoom-9 quadkey of a point.
pub fn quadkey(lat: f64, lon: f64) -> String {
    let z = 9;
    let n = (1u32 << z) as f64;
    let x = (((lon + 180.0) / 360.0) * n).floor().clamp(0.0, n - 1.0) as u32;
    let s = lat.to_radians().sin();
    let y = ((0.5 - ((1.0 + s) / (1.0 - s)).ln() / (4.0 * std::f64::consts::PI)) * n)
        .floor()
        .clamp(0.0, n - 1.0) as u32;
    (1..=z)
        .rev()
        .map(|i| {
            let m = 1 << (i - 1);
            char::from(b'0' + ((x & m != 0) as u8) + 2 * ((y & m != 0) as u8))
        })
        .collect()
}

/// Quadkeys touching a box (south, west, north, east).
pub fn quadkeys(bbox: [f64; 4]) -> Vec<String> {
    let mut v = Vec::new();
    for i in 0..=8 {
        for j in 0..=8 {
            let la = bbox[0] + (bbox[2] - bbox[0]) * i as f64 / 8.0;
            let lo = bbox[1] + (bbox[3] - bbox[1]) * j as f64 / 8.0;
            v.push(quadkey(la, lo));
        }
    }
    v.sort();
    v.dedup();
    v
}

/// (file name for the cache, URL) of every file covering these quadkeys.
pub fn files_for(links_csv: &str, keys: &[String]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in links_csv.lines().skip(1) {
        let f: Vec<&str> = line.split(',').collect();
        if f.len() < 3 || !keys.iter().any(|k| k == f[1]) {
            continue;
        }
        let name: String = format!("{}_{}", f[0], f[1])
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        out.push((format!("{name}.csv.gz"), f[2].to_string()));
    }
    out
}

/// Footprints whose middle lies in `bbox` (south, west, north, east), downloading what is not
/// cached in `cache`.
pub fn footprints_for(bbox: [f64; 4], cache: &Path) -> Result<Vec<Footprint>, String> {
    std::fs::create_dir_all(cache).map_err(|e| format!("building footprints cache: {e}"))?;
    let links_path = cache.join("dataset-links.csv");
    let fresh = std::fs::metadata(&links_path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age.as_secs() < 30 * 24 * 3600);
    let links = if fresh {
        std::fs::read_to_string(&links_path).map_err(|e| e.to_string())?
    } else {
        let b = fetch(LINKS)?;
        let _ = std::fs::write(&links_path, &b);
        String::from_utf8_lossy(&b).into_owned()
    };
    let mut out = Vec::new();
    for (name, url) in files_for(&links, &quadkeys(bbox)) {
        let path = cache.join(&name);
        let gz = match std::fs::read(&path) {
            Ok(b) => b,
            Err(_) => {
                let b = fetch(&url)?;
                let tmp = path.with_extension("part");
                std::fs::write(&tmp, &b).map_err(|e| e.to_string())?;
                let _ = std::fs::rename(&tmp, &path);
                b
            }
        };
        let text = gunzip(&gz)?;
        out.extend(parse_geojsonl(&String::from_utf8_lossy(&text), bbox));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quadkeys_match_microsofts_files() {
        // central Malatya is in Microsoft's Turkey file 122110310
        assert_eq!(quadkey(38.353, 38.309), "122110310");
        let csv = "Location,QuadKey,Url,Size,UploadDate\nTurkey,122110310,https://x/a.csv.gz,10MB,2026\nSyria,122110311,https://x/b.csv.gz,1MB,2026\n";
        let f = files_for(csv, &quadkeys([38.35, 38.30, 38.36, 38.31]));
        assert_eq!(
            f,
            vec![(
                "Turkey_122110310.csv.gz".to_string(),
                "https://x/a.csv.gz".to_string()
            )]
        );
    }

    #[test]
    fn gunzip_reads_a_gzip_file() {
        // "hello\n" gzipped (with a file name in the header)
        let gz: &[u8] = &[
            0x1f, 0x8b, 0x08, 0x08, 0, 0, 0, 0, 2, 0xff, b'a', 0, 0xcb, 0x48, 0xcd, 0xc9, 0xc9,
            0xe7, 0x02, 0x00, 0x20, 0x30, 0x3a, 0x36, 0x06, 0, 0, 0,
        ];
        assert_eq!(gunzip(gz).unwrap(), b"hello\n");
    }
}
