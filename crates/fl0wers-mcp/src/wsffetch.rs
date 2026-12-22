// SPDX-License-Identifier: MIT OR Apache-2.0
//! DLR World Settlement Footprint Evolution (30 m, 1985-2015, CC BY 4.0): the year each
//! spot was first built up. Tiles are 2 x 2 degrees (a few MB), downloaded whole and cached.

use fl0wers_core::settled::Settled;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

pub const CREDIT: &str = "settlement age: World Settlement Footprint Evolution (c) DLR, CC BY 4.0";

/// Read a WSF GeoTIFF and keep the part covering `bbox` (south, west, north, east). A file the
/// TIFF reader cannot cope with is an error, never a panic: the level goes on without it.
pub fn read(path: &Path, bbox: [f64; 4]) -> Result<Settled, String> {
    std::panic::catch_unwind(|| read_part(path, bbox))
        .unwrap_or_else(|_| Err(format!("{}: the TIFF reader failed on it", path.display())))
}

fn read_part(path: &Path, bbox: [f64; 4]) -> Result<Settled, String> {
    use tiff::decoder::{ChunkType, Decoder, DecodingResult};
    use tiff::tags::Tag;
    let err = |e: tiff::TiffError| format!("{}: {e}", path.display());
    let bad = |what: &str| format!("{}: {what}", path.display());
    let io = |e: std::io::Error| format!("{}: {e}", path.display());
    let f = std::fs::File::open(path).map_err(io)?;
    let mut d = Decoder::new(std::io::BufReader::new(f))
        .map_err(err)?
        .with_limits(tiff::decoder::Limits::unlimited());
    let (w, h) = d.dimensions().map_err(err)?;
    let (w, h) = (w as usize, h as usize);
    let scale = d.get_tag_f64_vec(Tag::Unknown(33550)).map_err(err)?;
    let tie = d.get_tag_f64_vec(Tag::Unknown(33922)).map_err(err)?;
    if scale.is_empty() || tie.len() < 5 || w == 0 || h == 0 {
        return Err(bad("no position in the file"));
    }
    let (px, lon0, lat0) = (scale[0], tie[3], tie[4]);
    let c0 = (((bbox[1] - lon0) / px).floor().max(0.0) as usize).min(w - 1);
    let c1 = (((bbox[3] - lon0) / px).ceil().max(0.0) as usize).min(w - 1);
    let r0 = (((lat0 - bbox[2]) / px).floor().max(0.0) as usize).min(h - 1);
    let r1 = (((lat0 - bbox[0]) / px).ceil().max(0.0) as usize).min(h - 1);
    let (cw, ch) = (c1 - c0 + 1, r1 - r0 + 1);
    let mut data = vec![0u16; cw * ch];
    // only the pieces (tiles or strips) the box touches
    let (tw, th) = d.chunk_dimensions();
    let (tw, th) = (tw as usize, th as usize);
    let across = w.div_ceil(tw);
    let tag = |d: &mut Decoder<_>, t: Tag| d.find_tag_unsigned::<u32>(t).ok().flatten();
    let lzw = tag(&mut d, Tag::Compression) == Some(5)
        && tag(&mut d, Tag::Predictor).unwrap_or(1) == 1
        && tag(&mut d, Tag::SamplesPerPixel).unwrap_or(1) == 1;
    let bits = tag(&mut d, Tag::BitsPerSample).unwrap_or(0);
    let (at, size) = match d.get_chunk_type() {
        ChunkType::Tile => (Tag::TileOffsets, Tag::TileByteCounts),
        ChunkType::Strip => (Tag::StripOffsets, Tag::StripByteCounts),
    };
    let places = if lzw && matches!(bits, 16 | 32) {
        let (a, n) = (
            d.get_tag_u64_vec(at).map_err(err)?,
            d.get_tag_u64_vec(size).map_err(err)?,
        );
        a.into_iter().zip(n).collect()
    } else {
        Vec::new()
    };
    let mut raw_file = std::fs::File::open(path).map_err(io)?;
    let length = raw_file.metadata().map_err(io)?.len();
    let mut order = [0u8; 2];
    raw_file.read_exact(&mut order).map_err(io)?;
    let big_endian = &order == b"MM";
    for tr in r0 / th..=r1 / th {
        for tc in c0 / tw..=c1 / tw {
            let i = tr * across + tc;
            // pieces past the image's edge: a tile keeps its full width in the file
            let (part, wide): (Vec<u16>, usize) = if let Some(&(a, n)) = places.get(i) {
                // (the tiff crate's own LZW reader panics on some of DLR's files: it takes a
                // step that reads input and gives no output yet for the end of the data)
                if a.checked_add(n).is_none_or(|end| end > length) {
                    return Err(bad("the file ends too early"));
                }
                let mut raw = vec![0u8; n as usize];
                raw_file.seek(SeekFrom::Start(a)).map_err(io)?;
                raw_file.read_exact(&mut raw).map_err(io)?;
                let raw = weezl::decode::Decoder::with_tiff_size_switch(weezl::BitOrder::Msb, 8)
                    .decode(&raw)
                    .map_err(|e| bad(&format!("LZW: {e}")))?;
                let v = if bits == 32 {
                    raw.as_chunks::<4>()
                        .0
                        .iter()
                        .map(|b| match big_endian {
                            true => i32::from_be_bytes(*b),
                            false => i32::from_le_bytes(*b),
                        })
                        .map(|x| x.clamp(0, 65535) as u16)
                        .collect()
                } else {
                    raw.as_chunks::<2>()
                        .0
                        .iter()
                        .map(|b| match big_endian {
                            true => u16::from_be_bytes(*b),
                            false => u16::from_le_bytes(*b),
                        })
                        .collect()
                };
                (v, tw)
            } else {
                let v = match d.read_chunk(i as u32).map_err(err)? {
                    DecodingResult::I32(v) => {
                        v.into_iter().map(|x| x.clamp(0, 65535) as u16).collect()
                    }
                    DecodingResult::U16(v) => v,
                    DecodingResult::I16(v) => v.into_iter().map(|x| x.max(0) as u16).collect(),
                    DecodingResult::U32(v) => v.into_iter().map(|x| x.min(65535) as u16).collect(),
                    _ => return Err(bad("unexpected sample type")),
                };
                (v, d.chunk_data_dimensions(i as u32).0 as usize)
            };
            let (y0, x0) = (tr * th, tc * tw);
            for r in r0.max(y0)..=r1.min(y0 + th - 1) {
                let (a, b) = (c0.max(x0), c1.min(x0 + tw - 1));
                let from = (r - y0) * wide;
                let row = part
                    .get(from + a - x0..=from + b - x0)
                    .ok_or_else(|| bad("a piece is shorter than it should be"))?;
                data[(r - r0) * cw + a - c0..=(r - r0) * cw + b - c0].copy_from_slice(row);
            }
        }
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

#[cfg(test)]
mod tests {
    use tiff::encoder::{colortype::Gray16, Compression, TiffEncoder};
    use tiff::tags::Tag;

    #[test]
    fn a_box_is_cut_out_of_an_lzw_file_and_a_broken_file_is_an_error() {
        let (w, h) = (90u32, 70u32);
        // long runs, as the settlement map has: the reader takes many codes in one step
        let px: Vec<u16> = (0..h)
            .flat_map(|r| (0..w).map(move |c| if c < 60 { 1985 } else { 1985 + r as u16 }))
            .collect();
        let path = std::env::temp_dir().join(format!("fl0wers-wsf-{}.tif", std::process::id()));
        for lzw in [true, false] {
            let f = std::fs::File::create(&path).unwrap();
            let how = if lzw {
                Compression::Lzw
            } else {
                Compression::Uncompressed
            };
            let mut e = TiffEncoder::new(f).unwrap().with_compression(how);
            let mut i = e.new_image::<Gray16>(w, h).unwrap();
            i.rows_per_strip(16).unwrap();
            i.encoder()
                .write_tag(Tag::Unknown(33550), &[0.01f64, 0.01, 0.0][..])
                .unwrap();
            i.encoder()
                .write_tag(
                    Tag::Unknown(33922),
                    &[0.0f64, 0.0, 0.0, 40.0, 42.0, 0.0][..],
                )
                .unwrap();
            i.write_data(&px).unwrap();
            // rows 20-41, columns 55-71: across strips
            let s = super::read(&path, [41.585, 40.555, 41.795, 40.705]).unwrap();
            assert_eq!(s.at(41.695, 40.565), Some(1985), "lzw {lzw}");
            assert_eq!(s.at(41.695, 40.655), Some(1985 + 30), "lzw {lzw}");
            assert_eq!(s.at(41.595, 40.655), Some(1985 + 40), "lzw {lzw}");
        }
        let b = std::fs::read(&path).unwrap();
        std::fs::write(&path, &b[..b.len() / 2]).unwrap();
        assert!(super::read(&path, [41.3, 40.0, 42.0, 40.9]).is_err());
        std::fs::remove_file(&path).ok();
    }
}
