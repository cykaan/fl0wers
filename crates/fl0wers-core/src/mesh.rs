// SPDX-License-Identifier: MIT OR Apache-2.0
//! Triangle meshes and the small set of primitives the level builder needs.
//!
//! Coordinates are metres, Z-up, X east, Y north (converted to glTF Y-up on export).

#[derive(Debug, Clone, Default)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

impl Mesh {
    pub fn tri_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Move every vertex up by `dz` metres.
    pub fn lift(&mut self, dz: f32) {
        for p in &mut self.positions {
            p[2] += dz;
        }
    }

    /// Move each vertex up by a height that depends on its x, y (drape on terrain).
    /// Normals are left as they are; draped pieces here are thin and nearly flat.
    pub fn drape(&mut self, f: impl Fn(f64, f64) -> f64) {
        for p in &mut self.positions {
            p[2] += f(p[0] as f64, p[1] as f64) as f32;
        }
    }

    pub fn append(&mut self, other: &Mesh) {
        let base = self.positions.len() as u32;
        self.positions.extend_from_slice(&other.positions);
        self.normals.extend_from_slice(&other.normals);
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }

    /// Add one flat-shaded quad (a, b, c, d counter-clockwise seen from outside).
    pub fn quad(&mut self, a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]) {
        let n = normal(a, b, c);
        let base = self.positions.len() as u32;
        self.positions.extend_from_slice(&[a, b, c, d]);
        self.normals.extend_from_slice(&[n, n, n, n]);
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// Add one flat-shaded triangle (counter-clockwise seen from outside).
    pub fn tri(&mut self, a: [f32; 3], b: [f32; 3], c: [f32; 3]) {
        let n = normal(a, b, c);
        let base = self.positions.len() as u32;
        self.positions.extend_from_slice(&[a, b, c]);
        self.normals.extend_from_slice(&[n, n, n]);
        self.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }

    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let mut it = self.positions.iter();
        let first = *it.next()?;
        let (mut lo, mut hi) = (first, first);
        for p in it {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        Some((lo, hi))
    }
}

pub fn normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if l > 0.0 {
        [n[0] / l, n[1] / l, n[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}

/// Signed area of a 2D ring (positive = counter-clockwise).
pub fn signed_area(ring: &[[f64; 2]]) -> f64 {
    let n = ring.len();
    let mut s = 0.0;
    for i in 0..n {
        let a = ring[i];
        let b = ring[(i + 1) % n];
        s += a[0] * b[1] - b[0] * a[1];
    }
    s * 0.5
}

/// Extrude a counter-clockwise footprint from z0 to z1: walls plus a triangulated flat top.
/// Returns None when the footprint cannot be triangulated.
pub fn extrude(ring: &[[f64; 2]], z0: f64, z1: f64) -> Option<Mesh> {
    if ring.len() < 3 || z1 <= z0 {
        return None;
    }
    let mut m = Mesh::default();
    let (z0f, z1f) = (z0 as f32, z1 as f32);
    let n = ring.len();
    for i in 0..n {
        let a = ring[i];
        let b = ring[(i + 1) % n];
        let (ax, ay, bx, by) = (a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32);
        m.quad([ax, ay, z0f], [bx, by, z0f], [bx, by, z1f], [ax, ay, z1f]);
    }
    let flat: Vec<f64> = ring.iter().flat_map(|p| [p[0], p[1]]).collect();
    let tris = earcutr::earcut(&flat, &[], 2).ok()?;
    if tris.is_empty() {
        return None;
    }
    let base = m.positions.len() as u32;
    for p in ring {
        m.positions.push([p[0] as f32, p[1] as f32, z1f]);
        m.normals.push([0.0, 0.0, 1.0]);
    }
    for t in tris.chunks(3) {
        // earcut keeps the ring's winding; the ring is CCW so the top faces +Z.
        m.indices
            .extend_from_slice(&[base + t[0] as u32, base + t[1] as u32, base + t[2] as u32]);
    }
    Some(m)
}

/// A flat round piece of radius `r` around `c` at height `z`: a fan of `n` triangles facing
/// up (to close the joints between ribbons).
pub fn disc(c: [f64; 2], r: f64, n: usize, z: f64) -> Mesh {
    let mut m = Mesh::default();
    let zf = z as f32;
    m.positions.push([c[0] as f32, c[1] as f32, zf]);
    for k in 0..n {
        let a = k as f64 / n as f64 * std::f64::consts::TAU;
        m.positions
            .push([(c[0] + r * a.cos()) as f32, (c[1] + r * a.sin()) as f32, zf]);
    }
    m.normals = vec![[0.0, 0.0, 1.0]; n + 1];
    for k in 0..n as u32 {
        m.indices
            .extend_from_slice(&[0, 1 + k, 1 + (k + 1) % n as u32]);
    }
    m
}

/// A flat ribbon of width `w` following a polyline, lifted to height `z`.
pub fn ribbon(line: &[[f64; 2]], w: f64, z: f64) -> Mesh {
    let mut m = Mesh::default();
    let h = (w / 2.0) as f32;
    let zf = z as f32;
    for s in line.windows(2) {
        let (a, b) = (s[0], s[1]);
        let (dx, dy) = ((b[0] - a[0]) as f32, (b[1] - a[1]) as f32);
        let l = (dx * dx + dy * dy).sqrt();
        if l < 1e-6 {
            continue;
        }
        let (nx, ny) = (-dy / l * h, dx / l * h);
        let (ax, ay, bx, by) = (a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32);
        m.quad(
            [ax - nx, ay - ny, zf],
            [bx - nx, by - ny, zf],
            [bx + nx, by + ny, zf],
            [ax + nx, ay + ny, zf],
        );
    }
    // Round joints: an octagon (inside the ribbon's width) at every bend hides the gaps;
    // straight-through points need none (square caps there gave saw-tooth edges).
    for i in 1..line.len().saturating_sub(1) {
        let (a, p, b) = (line[i - 1], line[i], line[i + 1]);
        let (d0, d1) = ([p[0] - a[0], p[1] - a[1]], [b[0] - p[0], b[1] - p[1]]);
        let (l0, l1) = (
            (d0[0] * d0[0] + d0[1] * d0[1]).sqrt(),
            (d1[0] * d1[0] + d1[1] * d1[1]).sqrt(),
        );
        if l0 < 1e-6 || l1 < 1e-6 {
            continue;
        }
        let cos = (d0[0] * d1[0] + d0[1] * d1[1]) / (l0 * l1);
        if cos > 0.995 {
            continue;
        }
        let (x, y) = (p[0] as f32, p[1] as f32);
        let ring: Vec<[f32; 3]> = (0..8)
            .map(|k| {
                let t = k as f32 / 8.0 * std::f32::consts::TAU;
                [x + h * t.cos(), y + h * t.sin(), zf]
            })
            .collect();
        for k in 1..7 {
            m.tri(ring[0], ring[k], ring[k + 1]);
        }
    }
    m
}

/// A low-poly tree: square trunk plus an eight-sided cone canopy.
pub fn tree(x: f64, y: f64, height: f64) -> (Mesh, Mesh) {
    let (x, y, h) = (x as f32, y as f32, height as f32);
    let mut trunk = Mesh::default();
    let tr = 0.15 * h / 6.0 + 0.1;
    let th = h * 0.35;
    let c = [
        [x - tr, y - tr],
        [x + tr, y - tr],
        [x + tr, y + tr],
        [x - tr, y + tr],
    ];
    for i in 0..4 {
        let a = c[i];
        let b = c[(i + 1) % 4];
        trunk.quad(
            [a[0], a[1], 0.0],
            [b[0], b[1], 0.0],
            [b[0], b[1], th],
            [a[0], a[1], th],
        );
    }
    let mut canopy = Mesh::default();
    let r = h * 0.3;
    let seg = 8;
    let z0 = th * 0.8;
    let apex = [x, y, h];
    let ring: Vec<[f32; 3]> = (0..seg)
        .map(|i| {
            let t = i as f32 / seg as f32 * std::f32::consts::TAU;
            [x + r * t.cos(), y + r * t.sin(), z0]
        })
        .collect();
    for i in 0..seg {
        let a = ring[i];
        let b = ring[(i + 1) % seg];
        canopy.tri(a, b, apex);
        canopy.tri(b, a, [x, y, z0]); // underside
    }
    (trunk, canopy)
}

/// A flat rectangle on z = `z` covering [lo, hi].
pub fn ground(lo: [f64; 2], hi: [f64; 2], z: f64) -> Mesh {
    let mut m = Mesh::default();
    let (x0, y0, x1, y1, zf) = (
        lo[0] as f32,
        lo[1] as f32,
        hi[0] as f32,
        hi[1] as f32,
        z as f32,
    );
    m.quad([x0, y0, zf], [x1, y0, zf], [x1, y1, zf], [x0, y1, zf]);
    m
}

/// Ground as a regular grid of quads whose heights come from `z(x, y)`.
pub fn ground_grid(lo: [f64; 2], hi: [f64; 2], step: f64, z: impl Fn(f64, f64) -> f64) -> Mesh {
    let nx = (((hi[0] - lo[0]) / step).ceil() as usize).max(1);
    let ny = (((hi[1] - lo[1]) / step).ceil() as usize).max(1);
    let (sx, sy) = ((hi[0] - lo[0]) / nx as f64, (hi[1] - lo[1]) / ny as f64);
    let mut m = Mesh::default();
    let mut hs = vec![0.0f32; (nx + 1) * (ny + 1)];
    for j in 0..=ny {
        for i in 0..=nx {
            hs[j * (nx + 1) + i] = z(lo[0] + i as f64 * sx, lo[1] + j as f64 * sy) as f32;
        }
    }
    // smooth vertex normals from the height field
    for j in 0..=ny {
        for i in 0..=nx {
            let h = |i: usize, j: usize| hs[j.min(ny) * (nx + 1) + i.min(nx)];
            let (il, ir) = (i.saturating_sub(1), (i + 1).min(nx));
            let (jd, ju) = (j.saturating_sub(1), (j + 1).min(ny));
            let dzdx = (h(ir, j) - h(il, j)) / (((ir - il) as f64 * sx) as f32);
            let dzdy = (h(i, ju) - h(i, jd)) / (((ju - jd) as f64 * sy) as f32);
            let l = (dzdx * dzdx + dzdy * dzdy + 1.0).sqrt();
            m.positions.push([
                (lo[0] + i as f64 * sx) as f32,
                (lo[1] + j as f64 * sy) as f32,
                h(i, j),
            ]);
            m.normals.push([-dzdx / l, -dzdy / l, 1.0 / l]);
        }
    }
    for j in 0..ny {
        for i in 0..nx {
            let a = (j * (nx + 1) + i) as u32;
            let (b, c, d) = (a + 1, a + 1 + (nx + 1) as u32, a + (nx + 1) as u32);
            m.indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
    m
}

/// Split polyline segments only where the ground `h` bends under them (down to `min_len`
/// pieces), so a draped ribbon follows slopes without extra points on flat ground.
pub fn densify_on(line: &[[f64; 2]], min_len: f64, h: &dyn Fn(f64, f64) -> f64) -> Vec<[f64; 2]> {
    #[allow(clippy::too_many_arguments)]
    fn split(
        a: [f64; 2],
        b: [f64; 2],
        ha: f64,
        hb: f64,
        min_len: f64,
        h: &dyn Fn(f64, f64) -> f64,
        out: &mut Vec<[f64; 2]>,
        depth: u32,
    ) {
        let l = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let hm = h(m[0], m[1]);
        let q = [a[0] + (b[0] - a[0]) * 0.25, a[1] + (b[1] - a[1]) * 0.25];
        let r = [a[0] + (b[0] - a[0]) * 0.75, a[1] + (b[1] - a[1]) * 0.75];
        let bent = (hm - (ha + hb) / 2.0).abs() > 0.05
            || (h(q[0], q[1]) - (0.75 * ha + 0.25 * hb)).abs() > 0.05
            || (h(r[0], r[1]) - (0.25 * ha + 0.75 * hb)).abs() > 0.05;
        if l <= min_len || depth > 12 || !bent {
            out.push(a);
            return;
        }
        split(a, m, ha, hm, min_len, h, out, depth + 1);
        split(m, b, hm, hb, min_len, h, out, depth + 1);
    }
    let mut out = Vec::with_capacity(line.len());
    for s in line.windows(2) {
        split(
            s[0],
            s[1],
            h(s[0][0], s[0][1]),
            h(s[1][0], s[1][1]),
            min_len,
            h,
            &mut out,
            0,
        );
    }
    if let Some(&l) = line.last() {
        out.push(l);
    }
    out
}

/// Split long polyline segments so a draped ribbon follows the ground.
pub fn densify(line: &[[f64; 2]], max_len: f64) -> Vec<[f64; 2]> {
    let mut out = Vec::with_capacity(line.len());
    for s in line.windows(2) {
        let (a, b) = (s[0], s[1]);
        let l = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let n = ((l / max_len).ceil() as usize).max(1);
        for k in 0..n {
            let t = k as f64 / n as f64;
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    if let Some(&l) = line.last() {
        out.push(l);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn densify_on_adds_points_only_on_slopes() {
        let line = [[0.0, 0.0], [100.0, 0.0]];
        assert_eq!(densify_on(&line, 3.0, &|_, _| 5.0).len(), 2);
        // a bump in the middle: points are added around it
        let bump = |x: f64, _: f64| if (40.0..60.0).contains(&x) { 2.0 } else { 0.0 };
        let d = densify_on(&line, 3.0, &bump);
        assert!(d.len() > 4 && d.len() < 40, "{}", d.len());
    }

    #[test]
    fn extrude_square_is_closed_on_top_and_sides() {
        let sq = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let m = extrude(&sq, 0.0, 6.0).unwrap();
        assert_eq!(m.tri_count(), 4 * 2 + 2);
        let (lo, hi) = m.bounds().unwrap();
        assert_eq!(lo, [0.0, 0.0, 0.0]);
        assert_eq!(hi, [10.0, 10.0, 6.0]);
    }

    #[test]
    fn l_shape_triangulates() {
        let l = [
            [0.0, 0.0],
            [12.0, 0.0],
            [12.0, 8.0],
            [6.0, 8.0],
            [6.0, 14.0],
            [0.0, 14.0],
        ];
        assert!(signed_area(&l) > 0.0);
        let m = extrude(&l, 0.0, 9.0).unwrap();
        assert_eq!(m.tri_count(), 6 * 2 + 4);
    }
}
