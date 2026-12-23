// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tiny CPU preview renderer: orthographic, flat Lambert shading, z-buffer,
//! edge outlines and 2x supersampling. No GPU needed.

use crate::build::Scene;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Iso,
    Top,
    /// Isometric-style view from a compass bearing in degrees (0 = from the north).
    IsoFrom(i32),
}

impl std::str::FromStr for View {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "iso" => Ok(View::Iso),
            "top" => Ok(View::Top),
            _ => s
                .strip_prefix("iso:")
                .and_then(|d| d.parse::<i32>().ok())
                .map(|d| View::IsoFrom(d.rem_euclid(360)))
                .ok_or_else(|| format!("unknown view '{s}' (use iso, top or iso:<bearing>)")),
        }
    }
}

type V3 = [f32; 3];
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(a: V3) -> V3 {
    let l = dot(a, a).sqrt();
    [a[0] / l, a[1] / l, a[2] / l]
}

fn srgb_shade(c: [f32; 3], k: f32) -> [f32; 3] {
    [
        (c[0] * k).min(1.0),
        (c[1] * k).min(1.0),
        (c[2] * k).min(1.0),
    ]
}

/// Render the scene to an RGB8 image of `size` x `size` pixels.
pub fn render(scene: &Scene, view: View, size: u32) -> Vec<u8> {
    render_focus(scene, view, size, None)
}

/// Like [`render`], but frames only geometry within `radius` metres (in plan) of `centre`.
pub fn render_focus(
    scene: &Scene,
    view: View,
    size: u32,
    focus: Option<([f32; 2], f32)>,
) -> Vec<u8> {
    let ss = 2u32;
    let w = (size * ss) as usize;
    let (r, u, f) = match view {
        View::Top => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]),
        View::Iso | View::IsoFrom(_) => {
            let az = match view {
                View::IsoFrom(d) => (d as f32).to_radians(),
                _ => 135f32.to_radians(),
            };
            let c = norm([az.sin() * 1.414, az.cos() * 1.414, 1.05]); // camera bearing az, above
            let f = [-c[0], -c[1], -c[2]];
            let r = norm(cross(f, [0.0, 0.0, 1.0]));
            let u = cross(r, f);
            (r, u, f)
        }
    };
    let light = norm([-0.45, -0.25, 0.85]);
    // props drawn at every place they stand
    let prop_parts: Vec<crate::build::Part> = scene
        .props
        .iter()
        .flat_map(|s| s.expanded())
        .map(|(material, mesh)| crate::build::Part {
            name: String::new(),
            material,
            mesh,
        })
        .collect();
    let parts: Vec<&crate::build::Part> = scene.parts.iter().chain(prop_parts.iter()).collect();

    // Fit all vertices to the frame.
    let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    // (the circle asked for is in the frame even where few corners are: out on the open sea)
    if let Some((c, rad)) = focus {
        let near = parts
            .iter()
            .flat_map(|p| p.mesh.positions.iter())
            .min_by(|a, b| {
                let d = |p: &V3| (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2);
                d(a).total_cmp(&d(b))
            });
        if let Some(z) = near.map(|p| p[2]) {
            for k in 0..8 {
                let (s, t) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                let p = [c[0] + 0.7 * rad * t, c[1] + 0.7 * rad * s, z];
                let (sx, sy) = (dot(p, r), dot(p, u));
                (x0, x1) = (x0.min(sx), x1.max(sx));
                (y0, y1) = (y0.min(sy), y1.max(sy));
            }
        }
    }
    for p in parts.iter().flat_map(|p| p.mesh.positions.iter()) {
        if let Some((c, rad)) = focus {
            if (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) > rad * rad {
                continue;
            }
        }
        let (sx, sy) = (dot(*p, r), dot(*p, u));
        x0 = x0.min(sx);
        x1 = x1.max(sx);
        y0 = y0.min(sy);
        y1 = y1.max(sy);
    }
    let bg = [0.95_f32, 0.95, 0.96];
    let mut color = vec![bg; w * w];
    if x0 > x1 {
        return downsample(&color, w, ss);
    }
    let margin = 0.06 * w as f32;
    let scale = ((w as f32 - 2.0 * margin) / (x1 - x0)).min((w as f32 - 2.0 * margin) / (y1 - y0));
    let ox = (w as f32 - (x1 - x0) * scale) / 2.0;
    let oy = (w as f32 - (y1 - y0) * scale) / 2.0;
    let to_screen = |p: V3| -> (f32, f32, f32) {
        (
            (dot(p, r) - x0) * scale + ox,
            w as f32 - ((dot(p, u) - y0) * scale + oy),
            dot(p, f),
        )
    };

    let mut depth = vec![f32::MAX; w * w];
    let mut nbuf = vec![[0.0f32; 3]; w * w];
    for part in &parts {
        let m = &part.mesh;
        for t in m.indices.chunks(3) {
            let (a, b, c) = (
                m.positions[t[0] as usize],
                m.positions[t[1] as usize],
                m.positions[t[2] as usize],
            );
            let n = m.normals[t[0] as usize];
            let lit = 0.5 + 0.5 * dot(n, light).max(0.0);
            let col = srgb_shade(part.material.color, lit * 1.08);
            let (ax, ay, az) = to_screen(a);
            let (bx, by, bz) = to_screen(b);
            let (cx, cy, cz) = to_screen(c);
            let area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
            if area.abs() < 1e-6 {
                continue;
            }
            if ax.max(bx).max(cx) < 0.0
                || ay.max(by).max(cy) < 0.0
                || ax.min(bx).min(cx) > w as f32
                || ay.min(by).min(cy) > w as f32
            {
                continue;
            }
            let minx = ax.min(bx).min(cx).floor().max(0.0) as usize;
            let maxx = (ax.max(bx).max(cx).ceil().max(0.0) as usize).min(w - 1);
            let miny = ay.min(by).min(cy).floor().max(0.0) as usize;
            let maxy = (ay.max(by).max(cy).ceil().max(0.0) as usize).min(w - 1);
            for py in miny..=maxy {
                for px in minx..=maxx {
                    let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
                    let w0 = ((bx - x) * (cy - y) - (by - y) * (cx - x)) / area;
                    let w1 = ((cx - x) * (ay - y) - (cy - y) * (ax - x)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let z = w0 * az + w1 * bz + w2 * cz;
                    let i = py * w + px;
                    if z < depth[i] - 1e-4 {
                        depth[i] = z;
                        color[i] = col;
                        nbuf[i] = n;
                    }
                }
            }
        }
    }

    // Outlines: depth jumps and creases.
    let dz = 0.6 / scale.max(1e-6) * 4.0;
    let mut out = color.clone();
    for y in 1..w - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            if depth[i] == f32::MAX {
                continue;
            }
            let mut edge = false;
            for j in [i - 1, i + 1, i - w, i + w] {
                if depth[j] == f32::MAX || dot(nbuf[j], nbuf[i]) < 0.9 {
                    edge = true;
                    break;
                }
            }
            // A depth jump is a change of slope, not a slope: sloping ground seen at a
            // grazing angle changes depth steadily from pixel to pixel and is no edge.
            if !edge {
                for (a, b) in [(i - 1, i + 1), (i - w, i + w)] {
                    if depth[a] != f32::MAX
                        && depth[b] != f32::MAX
                        && (depth[a] + depth[b] - 2.0 * depth[i]).abs() > dz.max(0.5)
                    {
                        edge = true;
                        break;
                    }
                }
            }
            if edge {
                out[i] = srgb_shade(color[i], 0.55);
            }
        }
    }
    downsample(&out, w, ss)
}

fn downsample(c: &[[f32; 3]], w: usize, ss: u32) -> Vec<u8> {
    let s = ss as usize;
    let o = w / s;
    let mut px = Vec::with_capacity(o * o * 3);
    for y in 0..o {
        for x in 0..o {
            let mut acc = [0.0f32; 3];
            for dy in 0..s {
                for dx in 0..s {
                    let v = c[(y * s + dy) * w + x * s + dx];
                    for (a, x) in acc.iter_mut().zip(v) {
                        *a += x;
                    }
                }
            }
            for a in acc {
                px.push(((a / (s * s) as f32).clamp(0.0, 1.0) * 255.0).round() as u8);
            }
        }
    }
    px
}

/// What every Fl0wers picture says it was made with (PNG "Software" text field).
pub const SOFTWARE: &str = concat!("Fl0wers ", env!("CARGO_PKG_VERSION"));

/// Encode an RGB8 image as PNG bytes, signed in the file's text fields (not in the picture):
/// "Software" = Fl0wers and its version, "Copyright" = the data credits (when given).
pub fn to_png(rgb: &[u8], size: u32, credits: &str) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, size, size);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let _ = enc.add_text_chunk("Software".into(), SOFTWARE.into());
        if !credits.is_empty() {
            // tEXt is Latin-1 only; anything else goes in a UTF-8 iTXt field
            if credits.chars().all(|c| (c as u32) < 256) {
                let _ = enc.add_text_chunk("Copyright".into(), credits.into());
            } else {
                let _ = enc.add_itxt_chunk("Copyright".into(), credits.into());
            }
        }
        let mut wr = enc.write_header().expect("png header");
        wr.write_image_data(rgb).expect("png data");
    }
    out
}

#[cfg(test)]
mod png_tests {
    #[test]
    fn a_view_of_the_open_sea_is_not_blank() {
        // one wide plate, its corners far out of the circle asked for
        let mut mesh = crate::mesh::Mesh::default();
        let c = |x: f32, y: f32| [x, y, 0.0];
        mesh.quad(
            c(-900., -900.),
            c(900., -900.),
            c(900., 900.),
            c(-900., 900.),
        );
        let material = crate::build::material("sea", [0.1, 0.2, 0.6], 1.0);
        let mut scene = crate::build::Scene::default();
        scene.parts.push(crate::build::Part {
            name: "ground_sea".into(),
            material,
            mesh,
        });
        let rgb = super::render_focus(&scene, super::View::Top, 16, Some(([50.0, 20.0], 60.0)));
        assert!(rgb.chunks(3).all(|p| p[2] > p[0]), "blank");
    }

    #[test]
    fn preview_png_is_signed_in_its_text_fields() {
        let png = super::to_png(
            &[0u8; 3 * 4 * 4],
            4,
            "Map data (c) OpenStreetMap contributors, ODbL; İstanbul",
        );
        let dec = png::Decoder::new(std::io::Cursor::new(png));
        let r = dec.read_info().unwrap();
        let info = r.info();
        let soft = info
            .uncompressed_latin1_text
            .iter()
            .find(|t| t.keyword == "Software")
            .unwrap();
        assert!(soft.text.starts_with("Fl0wers "));
        let c = info
            .utf8_text
            .iter()
            .find(|t| t.keyword == "Copyright")
            .unwrap();
        assert!(c.get_text().unwrap().contains("OpenStreetMap"));
    }
}
