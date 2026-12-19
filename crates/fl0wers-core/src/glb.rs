// SPDX-License-Identifier: MIT OR Apache-2.0
//! Binary glTF 2.0 (.glb) writer.
//!
//! One node + mesh per scene part, one PBR material each. Internal Z-up metres are
//! converted to glTF's Y-up metres: (x, y, z) -> (x, z, -y).

use crate::build::Scene;
use serde_json::{json, Value};

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn to_gltf(p: [f32; 3]) -> [f32; 3] {
    [p[0], p[2], -p[1]]
}

fn pad4(buf: &mut Vec<u8>, byte: u8) {
    while !buf.len().is_multiple_of(4) {
        buf.push(byte);
    }
}

/// How props are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropNodes {
    /// One node per placed copy, all pointing at the model's one mesh (glTF instancing;
    /// Godot, Unity, Blender and viewers keep the mesh shared).
    Instances,
    /// One node per model at the origin and no placed copies: for importers that bake every
    /// node into its own mesh (Unreal); the engine script places the instances from the
    /// manifest.
    Models,
}

/// Serialise a scene to GLB bytes.
pub fn write(scene: &Scene) -> Vec<u8> {
    write_with(scene, PropNodes::Instances)
}

/// Write a scene as a .glb file at `path`, straight into the file (see `write_to`).
pub fn write_file(
    path: &std::path::Path,
    scene: &Scene,
    props: PropNodes,
    drop_flat_normals: bool,
) -> std::io::Result<()> {
    // the bytes first, then the file: if making them fails, the old file is still there
    let (js, bin) = chunks(scene, props, drop_flat_normals);
    let mut w = std::io::BufWriter::new(std::fs::File::create(path)?);
    put(&mut w, &js, &bin)?;
    std::io::Write::flush(&mut w)
}

/// Serialise a scene to GLB bytes, with props written as `props` says.
pub fn write_with(scene: &Scene, props: PropNodes) -> Vec<u8> {
    write_opts(scene, props, false)
}

/// True when every triangle of `m` is flat-shaded with the normal its own winding gives, so a
/// viewer that computes flat normals (as glTF asks of it when NORMAL is absent) draws it the
/// same: leaving the normals out loses nothing.
pub fn flat_by_winding(m: &crate::mesh::Mesh) -> bool {
    if m.normals.len() != m.positions.len() || m.indices.is_empty() {
        return false;
    }
    m.indices.chunks(3).all(|t| {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.positions[i as usize]);
        let (u, v) = (
            [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
            [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
        );
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if l < 1e-9 {
            // a sliver with no face: whatever normal it had, it shows nothing
            return true;
        }
        t.iter().all(|&i| {
            let s = m.normals[i as usize];
            (s[0] * n[0] + s[1] * n[1] + s[2] * n[2]) / l > 0.9999
        })
    })
}

/// Serialise a scene to GLB bytes. With `drop_flat_normals`, parts whose normals are exactly
/// the flat ones their winding gives (`flat_by_winding`: walls, windows, roads, roofs) are
/// written without NORMAL, which glTF viewers then compute themselves; that saves a third of
/// those parts' bytes. Smooth parts (tree crowns, domes) keep theirs.
pub fn write_opts(scene: &Scene, props: PropNodes, drop_flat_normals: bool) -> Vec<u8> {
    let (js, bin) = chunks(scene, props, drop_flat_normals);
    let mut out = Vec::with_capacity(12 + 8 + js.len() + 8 + bin.len());
    put(&mut out, &js, &bin).expect("writing to memory");
    out
}

/// As `write_opts`, written straight into `w` (a file): the scene's bytes are not first joined
/// into one more buffer as big as the level (645 MB for all of Malatya).
pub fn write_to(
    w: &mut impl std::io::Write,
    scene: &Scene,
    props: PropNodes,
    drop_flat_normals: bool,
) -> std::io::Result<()> {
    let (js, bin) = chunks(scene, props, drop_flat_normals);
    put(w, &js, &bin)
}

/// The GLB header, the JSON chunk and the binary chunk, in order.
fn put(w: &mut impl std::io::Write, js: &[u8], bin: &[u8]) -> std::io::Result<()> {
    let total = 12 + 8 + js.len() + 8 + bin.len();
    w.write_all(b"glTF")?;
    w.write_all(&2u32.to_le_bytes())?;
    w.write_all(&(total as u32).to_le_bytes())?;
    w.write_all(&(js.len() as u32).to_le_bytes())?;
    w.write_all(b"JSON")?;
    w.write_all(js)?;
    w.write_all(&(bin.len() as u32).to_le_bytes())?;
    w.write_all(b"BIN\0")?;
    w.write_all(bin)
}

/// The JSON chunk (padded with spaces) and the binary chunk (padded with zeros).
fn chunks(scene: &Scene, props: PropNodes, drop_flat_normals: bool) -> (Vec<u8>, Vec<u8>) {
    // an upper bound on the binary chunk (positions, normals and indices, each view padded to
    // 4 bytes; less where flat normals are dropped): taken at once, it is not grown and copied
    // over and over on a big level
    let size = |m: &crate::mesh::Mesh| {
        m.positions.len() * 12 + m.normals.len() * 12 + m.indices.len() * 4 + 12
    };
    let mut bin: Vec<u8> = Vec::with_capacity(
        scene.parts.iter().map(|p| size(&p.mesh)).sum::<usize>()
            + scene
                .props
                .iter()
                .flat_map(|s| &s.parts)
                .map(|p| size(&p.mesh))
                .sum::<usize>(),
    );
    let mut buffer_views = Vec::new();
    let mut accessors = Vec::new();
    let mut meshes = Vec::new();
    let mut materials = Vec::new();
    let mut nodes = Vec::new();
    // One material per distinct look: parts that share a name and colour share the material,
    // so engines do not import dozens of copies (Unreal renames each copy otherwise).
    let mut mat_index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();

    // The parts' bytes, made on every core: each part's place in the chunk is known before
    // (every view is a multiple of 4 bytes long, so none needs padding), so the chunk is sized
    // once, cut into one slice per part, and each core fills its own run of parts.
    let keep: Vec<bool> = par_map(&scene.parts, |p| {
        !(drop_flat_normals && flat_by_winding(&p.mesh))
    });
    let mut at = Vec::with_capacity(scene.parts.len());
    let mut off = bin.len();
    for (part, &k) in scene.parts.iter().zip(&keep) {
        let m = &part.mesh;
        let (np, nn, ni) = (
            m.positions.len() * 12,
            if k { m.normals.len() * 12 } else { 0 },
            m.indices.len() * 4,
        );
        at.push([off, off + np, off + np + nn, off + np + nn + ni]);
        off += np + nn + ni;
    }
    let start = bin.len();
    bin.resize(off, 0);
    let bounds = fill_parts(&mut bin[start..], start, &scene.parts, &keep, &at);
    for (i, part) in scene.parts.iter().enumerate() {
        let m = &part.mesh;
        let [p0, n0, i0, end] = at[i];
        let (lo, hi) = bounds[i];
        let mut view = |off: usize, len: usize, target: u32| -> usize {
            buffer_views
                .push(json!({"buffer": 0, "byteOffset": off, "byteLength": len, "target": target}));
            buffer_views.len() - 1
        };
        let vp = view(p0, n0 - p0, 34962);
        let vn = keep[i].then(|| view(n0, i0 - n0, 34962));
        let vi = view(i0, end - i0, 34963);
        let (pos, nor) = (&m.positions, &m.normals);

        let a_pos = accessors.len();
        accessors.push(json!({"bufferView": vp, "componentType": 5126, "count": pos.len(), "type": "VEC3", "min": lo, "max": hi}));
        let a_nor = vn.map(|vn| {
            accessors.push(
                json!({"bufferView": vn, "componentType": 5126, "count": nor.len(), "type": "VEC3"}),
            );
            accessors.len() - 1
        });
        let a_idx = accessors.len();
        accessors.push(json!({"bufferView": vi, "componentType": 5125, "count": m.indices.len(), "type": "SCALAR"}));

        let c = part.material.color;
        let key = format!("{}|{:?}|{}", part.material.name, c, part.material.roughness);
        let mi = match mat_index.get(&key) {
            Some(&k) => k,
            None => {
                let taken = materials
                    .iter()
                    .any(|m: &Value| m["name"] == json!(part.material.name));
                let name = if taken {
                    format!("{}_{}", part.material.name, materials.len())
                } else {
                    part.material.name.clone()
                };
                materials.push(json!({
            "name": name,
            "pbrMetallicRoughness": {
                "baseColorFactor": [srgb_to_linear(c[0]), srgb_to_linear(c[1]), srgb_to_linear(c[2]), 1.0],
                "metallicFactor": 0.0,
                "roughnessFactor": part.material.roughness
            }
                }));
                mat_index.insert(key, materials.len() - 1);
                materials.len() - 1
            }
        };
        let attributes = match a_nor {
            Some(n) => json!({"POSITION": a_pos, "NORMAL": n}),
            None => json!({"POSITION": a_pos}),
        };
        meshes.push(json!({
            "name": part.name,
            "primitives": [{"attributes": attributes, "indices": a_idx, "material": mi}]
        }));
        nodes.push(json!({"name": part.name, "mesh": i}));
    }
    // Props: each model is one glTF mesh (a primitive per material, materials as the model
    // made them), and every place it stands is a node pointing at that mesh, so engines import
    // one mesh and many instances. Turns are about the vertical axis (glTF +y).
    let mut prop_roots = Vec::new();
    for set in &scene.props {
        let mut prims = Vec::new();
        for part in &set.parts {
            let m = &part.mesh;
            let pos: Vec<[f32; 3]> = m.positions.iter().map(|p| to_gltf(*p)).collect();
            let nor: Vec<[f32; 3]> = m.normals.iter().map(|n| to_gltf(*n)).collect();
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for p in &pos {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            let mut view = |bytes: &[u8], target: u32, bin: &mut Vec<u8>| -> usize {
                pad4(bin, 0);
                let off = bin.len();
                bin.extend_from_slice(bytes);
                buffer_views.push(json!({"buffer": 0, "byteOffset": off, "byteLength": bytes.len(), "target": target}));
                buffer_views.len() - 1
            };
            let vp = view(&f3_bytes(&pos), 34962, &mut bin);
            let vn = view(&f3_bytes(&nor), 34962, &mut bin);
            let vi = view(&u32_bytes(&m.indices), 34963, &mut bin);
            let a0 = accessors.len();
            accessors.push(json!({"bufferView": vp, "componentType": 5126, "count": pos.len(), "type": "VEC3", "min": lo, "max": hi}));
            accessors.push(json!({"bufferView": vn, "componentType": 5126, "count": nor.len(), "type": "VEC3"}));
            accessors.push(json!({"bufferView": vi, "componentType": 5125, "count": m.indices.len(), "type": "SCALAR"}));
            // the model's own material, unchanged, shared by models that use the same one
            let key = format!("prop|{}", part.gltf_material);
            let mi = match mat_index.get(&key) {
                Some(&k) => k,
                None => {
                    let mut gm = part.gltf_material.clone();
                    let want = format!("prop_{}", part.material.name);
                    let taken = |n: &str| materials.iter().any(|m: &Value| m["name"] == json!(n));
                    let name = if taken(&want) {
                        format!("{want}_{}", materials.len())
                    } else {
                        want
                    };
                    gm["name"] = json!(name);
                    materials.push(gm);
                    mat_index.insert(key, materials.len() - 1);
                    materials.len() - 1
                }
            };
            prims.push(json!({"attributes": {"POSITION": a0, "NORMAL": a0 + 1}, "indices": a0 + 2, "material": mi}));
        }
        if prims.is_empty() {
            continue;
        }
        meshes.push(json!({"name": set.name, "primitives": prims}));
        let mesh_i = meshes.len() - 1;
        if props == PropNodes::Models {
            nodes.push(json!({"name": set.name, "mesh": mesh_i, "extras": {"prop": set.rule}}));
            prop_roots.push(nodes.len() - 1);
            continue;
        }
        let mut children = Vec::new();
        for (k, inst) in set.instances.iter().enumerate() {
            let p = inst.pos;
            let (s, c) = (inst.yaw / 2.0).sin_cos();
            nodes.push(json!({
                "name": format!("{}_{}", set.name, k + 1),
                "mesh": mesh_i,
                "translation": [p[0], p[2], -p[1]],
                "rotation": [0.0, s, 0.0, c],
                "extras": {"osm": inst.osm, "prop": set.rule}
            }));
            children.push(nodes.len() - 1);
        }
        nodes.push(json!({"name": set.name, "children": children}));
        prop_roots.push(nodes.len() - 1);
    }
    pad4(&mut bin, 0);

    // scene roots: the level parts, then one group node per prop model
    let mut roots: Vec<usize> = (0..scene.parts.len()).collect();
    roots.extend(prop_roots);
    let doc = json!({
        "asset": {"version": "2.0", "generator": concat!("fl0wers ", env!("CARGO_PKG_VERSION")), "copyright": scene.attribution},
        "scene": 0,
        "scenes": [{"name": "fl0wers", "nodes": roots}],
        "nodes": nodes,
        "meshes": meshes,
        "materials": materials,
        "accessors": accessors,
        "bufferViews": buffer_views,
        "buffers": [{"byteLength": bin.len()}]
    });
    let mut doc = doc;
    if !scene.extras.is_null() {
        doc["extras"] = scene.extras.clone();
    }
    let mut js = serde_json::to_vec(&doc).expect("json");
    pad4(&mut js, b' ');
    (js, bin)
}

/// `f` over every item, on every core (in order).
fn par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(8);
    if n < 2 || items.len() < 2 {
        return items.iter().map(&f).collect();
    }
    let per = items.len().div_ceil(n);
    std::thread::scope(|sc| {
        let hs: Vec<_> = items
            .chunks(per)
            .map(|c| sc.spawn(|| c.iter().map(&f).collect::<Vec<R>>()))
            .collect();
        hs.into_iter()
            .flat_map(|h| h.join().expect("worker"))
            .collect()
    })
}

/// Fill `out` (the chunk from byte `base` on) with the parts' positions, normals (where
/// `keep`) and indices at `at`, on every core; each part's bounds (glTF axes) come back.
fn fill_parts(
    out: &mut [u8],
    base: usize,
    parts: &[crate::build::Part],
    keep: &[bool],
    at: &[[usize; 4]],
) -> Vec<([f32; 3], [f32; 3])> {
    // one slice per part, then runs of parts of about equal bytes, one run per core
    let mut slices = Vec::with_capacity(parts.len());
    let mut rest = out;
    for a in at {
        let (s, r) = rest.split_at_mut(a[3] - a[0]);
        slices.push(s);
        rest = r;
    }
    let _ = base;
    let one = |part: &crate::build::Part, k: bool, out: &mut [u8]| {
        let m = &part.mesh;
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        let mut w = 0;
        for p in &m.positions {
            let q = to_gltf(*p);
            for k in 0..3 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
                out[w..w + 4].copy_from_slice(&q[k].to_le_bytes());
                w += 4;
            }
        }
        if k {
            for n in &m.normals {
                for x in to_gltf(*n) {
                    out[w..w + 4].copy_from_slice(&x.to_le_bytes());
                    w += 4;
                }
            }
        }
        for x in &m.indices {
            out[w..w + 4].copy_from_slice(&x.to_le_bytes());
            w += 4;
        }
        (lo, hi)
    };
    let n = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(8);
    let total: usize = at.iter().map(|a| a[3] - a[0]).sum();
    if n < 2 || parts.len() < 2 {
        return parts
            .iter()
            .zip(keep)
            .zip(slices)
            .map(|((p, &k), s)| one(p, k, s))
            .collect();
    }
    // cut where a run reaches its share of the bytes
    let mut runs: Vec<Vec<(usize, &mut [u8])>> = (0..n).map(|_| Vec::new()).collect();
    let mut filled = 0;
    for (i, s) in slices.into_iter().enumerate() {
        let r = (filled * n / total.max(1)).min(n - 1);
        filled += s.len();
        runs[r].push((i, s));
    }
    let mut bounds = vec![([0.0; 3], [0.0; 3]); parts.len()];
    std::thread::scope(|sc| {
        let hs: Vec<_> = runs
            .into_iter()
            .map(|run| {
                sc.spawn(move || {
                    run.into_iter()
                        .map(|(i, s)| (i, one(&parts[i], keep[i], s)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for h in hs {
            for (i, b) in h.join().expect("worker") {
                bounds[i] = b;
            }
        }
    });
    bounds
}

/// Little-endian bytes of 3-vectors, sized up front (a `flat_map` over them could not say how
/// many bytes it would make, so the buffer grew and was copied over and over).
fn f3_bytes(v: &[[f32; 3]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 12);
    for p in v {
        for x in p {
            out.extend_from_slice(&x.to_le_bytes());
        }
    }
    out
}

/// Little-endian bytes of indices, sized up front.
fn u32_bytes(v: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 4);
    for x in v {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod flat_normal_tests {
    use super::*;

    #[test]
    fn flat_parts_drop_their_normals_smooth_ones_keep_them() {
        let (scene, _) = crate::build_from_osm(crate::tests::SAMPLE, &Default::default()).unwrap();
        let full = write(&scene);
        let small = write_opts(&scene, PropNodes::Instances, true);
        assert!(small.len() < full.len());
        let json_of = |b: &[u8]| -> Value {
            let l = u32::from_le_bytes([b[12], b[13], b[14], b[15]]) as usize;
            serde_json::from_slice(&b[20..20 + l]).unwrap()
        };
        let (jf, js) = (json_of(&full), json_of(&small));
        let mut dropped = 0;
        for (k, part) in scene.parts.iter().enumerate() {
            let has = |j: &Value| {
                j["meshes"][k]["primitives"][0]["attributes"]
                    .get("NORMAL")
                    .is_some()
            };
            assert!(has(&jf));
            // dropped exactly where the normals are the winding's own
            assert_eq!(has(&js), !flat_by_winding(&part.mesh), "{}", part.name);
            dropped += usize::from(!has(&js));
        }
        assert!(dropped > 0);
        // same bytes every time
        assert_eq!(small, write_opts(&scene, PropNodes::Instances, true));
    }

    #[test]
    fn a_smooth_or_reversed_mesh_is_not_flat() {
        let mut m = crate::mesh::Mesh::default();
        m.quad(
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        );
        assert!(flat_by_winding(&m));
        // a normal bent away from the face (smooth shading)
        let mut bent = m.clone();
        bent.normals[0] = [0.3, 0.0, 0.954];
        assert!(!flat_by_winding(&bent));
        // a normal opposite to the winding
        let mut flipped = m.clone();
        for n in &mut flipped.normals {
            *n = [-n[0], -n[1], -n[2]];
        }
        assert!(!flat_by_winding(&flipped));
    }
}
