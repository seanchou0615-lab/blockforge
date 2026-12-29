//! BlockForge 3D geometry, rendering modes, and Blender model importers
//! (Wavefront `.obj`, Binary glTF 2.0 `.glb`, and `.stl`).

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use std::f32::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RenderMode {
    #[default]
    Lit,
    Toon,
    Wireframe,
    Flat,
    Normal,
    Unlit,
    Points,
}

impl RenderMode {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "toon" | "cel" | "cartoon" => Self::Toon,
            "wireframe" | "wire" => Self::Wireframe,
            "flat" | "lowpoly" => Self::Flat,
            "normal" | "normals" => Self::Normal,
            "unlit" | "solid" => Self::Unlit,
            "points" | "pointcloud" => Self::Points,
            _ => Self::Lit,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lit => "lit",
            Self::Toon => "toon",
            Self::Wireframe => "wireframe",
            Self::Flat => "flat",
            Self::Normal => "normal",
            Self::Unlit => "unlit",
            Self::Points => "points",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mesh3D {
    pub name: String,
    /// Interleaved xyz positions (`positions.len() == vertex_count * 3`).
    pub positions: Vec<f32>,
    /// Per-vertex unit normals (`normals.len() == vertex_count * 3`).
    pub normals: Vec<f32>,
    /// Triangle indices (`indices.len() == triangle_count * 3`).
    pub indices: Vec<u32>,
}

impl Mesh3D {
    pub fn vertex_count(&self) -> usize {
        self.positions.len() / 3
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Center the mesh at the origin and scale its largest extent to `target_size`.
    pub fn normalize(&mut self, target_size: f32) {
        if self.positions.len() < 3 {
            return;
        }
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for p in self.positions.chunks_exact(3) {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        let center = [
            (min[0] + max[0]) * 0.5,
            (min[1] + max[1]) * 0.5,
            (min[2] + max[2]) * 0.5,
        ];
        let extent = (max[0] - min[0])
            .max(max[1] - min[1])
            .max(max[2] - min[2]);
        let scale = if extent > 1e-6 {
            target_size / extent
        } else {
            1.0
        };
        for p in self.positions.chunks_exact_mut(3) {
            for k in 0..3 {
                p[k] = (p[k] - center[k]) * scale;
            }
        }
    }

    /// Compute smooth area-weighted vertex normals if missing.
    pub fn recompute_normals(&mut self) {
        let mut norms = vec![0.0f32; self.positions.len()];
        for tri in self.indices.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0] as usize * 3, tri[1] as usize * 3, tri[2] as usize * 3);
            if i0 + 2 >= self.positions.len()
                || i1 + 2 >= self.positions.len()
                || i2 + 2 >= self.positions.len()
            {
                continue;
            }
            let p0 = &self.positions[i0..i0 + 3];
            let p1 = &self.positions[i1..i1 + 3];
            let p2 = &self.positions[i2..i2 + 3];
            let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
            let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
            let n = cross(e1, e2);
            for &idx in &[i0, i1, i2] {
                norms[idx] += n[0];
                norms[idx + 1] += n[1];
                norms[idx + 2] += n[2];
            }
        }
        for n in norms.chunks_exact_mut(3) {
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if len > 1e-6 {
                n[0] /= len;
                n[1] /= len;
                n[2] /= len;
            } else {
                n[1] = 1.0;
            }
        }
        self.normals = norms;
    }
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Built-in procedural primitives (`cube`, `sphere`, `pyramid`, `plane`, `torus`, `cylinder`).
pub fn primitive(name: &str) -> Option<Mesh3D> {
    match name.to_ascii_lowercase().as_str() {
        "cube" | "box" => Some(make_cube()),
        "sphere" => Some(make_sphere(16, 12)),
        "pyramid" => Some(make_pyramid()),
        "plane" => Some(make_plane()),
        "torus" | "donut" => Some(make_torus(24, 14, 0.7, 0.28)),
        "cylinder" => Some(make_cylinder(20)),
        _ => None,
    }
}

pub fn make_cube() -> Mesh3D {
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        ([0.0, 0.0, 1.0], [[-0.5, -0.5, 0.5], [0.5, -0.5, 0.5], [0.5, 0.5, 0.5], [-0.5, 0.5, 0.5]]),
        ([0.0, 0.0, -1.0], [[0.5, -0.5, -0.5], [-0.5, -0.5, -0.5], [-0.5, 0.5, -0.5], [0.5, 0.5, -0.5]]),
        ([1.0, 0.0, 0.0], [[0.5, -0.5, 0.5], [0.5, -0.5, -0.5], [0.5, 0.5, -0.5], [0.5, 0.5, 0.5]]),
        ([-1.0, 0.0, 0.0], [[-0.5, -0.5, -0.5], [-0.5, -0.5, 0.5], [-0.5, 0.5, 0.5], [-0.5, 0.5, -0.5]]),
        ([0.0, 1.0, 0.0], [[-0.5, 0.5, 0.5], [0.5, 0.5, 0.5], [0.5, 0.5, -0.5], [-0.5, 0.5, -0.5]]),
        ([0.0, -1.0, 0.0], [[-0.5, -0.5, -0.5], [0.5, -0.5, -0.5], [0.5, -0.5, 0.5], [-0.5, -0.5, 0.5]]),
    ];
    let mut positions = Vec::with_capacity(72);
    let mut normals = Vec::with_capacity(72);
    let mut indices = Vec::with_capacity(36);
    for (fi, (n, verts)) in faces.iter().enumerate() {
        let base = (fi * 4) as u32;
        for v in verts {
            positions.extend_from_slice(v);
            normals.extend_from_slice(n);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    Mesh3D { name: "cube".into(), positions, normals, indices }
}

pub fn make_sphere(seg_u: usize, seg_v: usize) -> Mesh3D {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    for v in 0..=seg_v {
        let phi = PI * (v as f32) / (seg_v as f32);
        for u in 0..=seg_u {
            let theta = 2.0 * PI * (u as f32) / (seg_u as f32);
            let nx = phi.sin() * theta.cos();
            let ny = phi.cos();
            let nz = phi.sin() * theta.sin();
            positions.extend_from_slice(&[nx * 0.65, ny * 0.65, nz * 0.65]);
            normals.extend_from_slice(&[nx, ny, nz]);
        }
    }
    let row = (seg_u + 1) as u32;
    for v in 0..seg_v as u32 {
        for u in 0..seg_u as u32 {
            let a = v * row + u;
            let b = a + row;
            indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    Mesh3D { name: "sphere".into(), positions, normals, indices }
}

pub fn make_pyramid() -> Mesh3D {
    let apex = [0.0f32, 0.7, 0.0];
    let b = [[-0.6, -0.5, 0.6], [0.6, -0.5, 0.6], [0.6, -0.5, -0.6], [-0.6, -0.5, -0.6]];
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for i in 0..4 {
        let base = (positions.len() / 3) as u32;
        positions.extend_from_slice(&b[i]);
        positions.extend_from_slice(&b[(i + 1) % 4]);
        positions.extend_from_slice(&apex);
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    let base = (positions.len() / 3) as u32;
    for v in b {
        positions.extend_from_slice(&v);
    }
    indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
    let mut m = Mesh3D { name: "pyramid".into(), positions, normals: vec![], indices };
    m.recompute_normals();
    m
}

pub fn make_plane() -> Mesh3D {
    Mesh3D {
        name: "plane".into(),
        positions: vec![-1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 0.0, -1.0, -1.0, 0.0, -1.0],
        normals: vec![0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0],
        indices: vec![0, 1, 2, 0, 2, 3],
    }
}

pub fn make_torus(major_seg: usize, minor_seg: usize, r_major: f32, r_minor: f32) -> Mesh3D {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    for i in 0..=major_seg {
        let u = 2.0 * PI * (i as f32) / (major_seg as f32);
        let (cu, su) = (u.cos(), u.sin());
        for j in 0..=minor_seg {
            let v = 2.0 * PI * (j as f32) / (minor_seg as f32);
            let (cv, sv) = (v.cos(), v.sin());
            let r = r_major + r_minor * cv;
            positions.extend_from_slice(&[r * cu, r_minor * sv, r * su]);
            normals.extend_from_slice(&[cv * cu, sv, cv * su]);
        }
    }
    let row = (minor_seg + 1) as u32;
    for i in 0..major_seg as u32 {
        for j in 0..minor_seg as u32 {
            let a = i * row + j;
            let b = a + row;
            indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    Mesh3D { name: "torus".into(), positions, normals, indices }
}

pub fn make_cylinder(seg: usize) -> Mesh3D {
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for i in 0..=seg {
        let a = 2.0 * PI * (i as f32) / (seg as f32);
        let (x, z) = (a.cos() * 0.5, a.sin() * 0.5);
        positions.extend_from_slice(&[x, -0.6, z, x, 0.6, z]);
    }
    for i in 0..seg as u32 {
        let b = i * 2;
        indices.extend_from_slice(&[b, b + 2, b + 1, b + 1, b + 2, b + 3]);
    }
    let mut m = Mesh3D { name: "cylinder".into(), positions, normals: vec![], indices };
    m.recompute_normals();
    m
}

/// Parse a Blender Wavefront `.obj` mesh (supports triangles, quads, n-gons,
/// negative indices, and optional vertex normals).
pub fn load_obj(text: &str, name: impl Into<String>) -> Result<Mesh3D, String> {
    let mut raw_v: Vec<[f32; 3]> = Vec::new();
    let mut raw_vn: Vec<[f32; 3]> = Vec::new();
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    let mut has_normals = true;

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("v") => {
                let coords: Vec<f32> = parts.take(3).filter_map(|s| s.parse().ok()).collect();
                if coords.len() == 3 {
                    raw_v.push([coords[0], coords[1], coords[2]]);
                }
            }
            Some("vn") => {
                let coords: Vec<f32> = parts.take(3).filter_map(|s| s.parse().ok()).collect();
                if coords.len() == 3 {
                    raw_vn.push([coords[0], coords[1], coords[2]]);
                }
            }
            Some("f") => {
                let mut face_verts = Vec::new();
                for tok in parts {
                    let mut segs = tok.split('/');
                    let vi_raw: i32 = segs.next().and_then(|s| s.parse().ok()).unwrap_or(0);
                    let _vt = segs.next();
                    let vn_raw: Option<i32> = segs.next().and_then(|s| s.parse().ok());
                    let vi = resolve_obj_index(vi_raw, raw_v.len())
                        .ok_or_else(|| format!("OBJ vertex index {vi_raw} out of bounds"))?;
                    let v = raw_v[vi];
                    let vn = vn_raw
                        .and_then(|idx| resolve_obj_index(idx, raw_vn.len()))
                        .map(|idx| raw_vn[idx]);
                    if vn.is_none() {
                        has_normals = false;
                    }
                    let out_idx = (positions.len() / 3) as u32;
                    positions.extend_from_slice(&v);
                    normals.extend_from_slice(&vn.unwrap_or([0.0, 1.0, 0.0]));
                    face_verts.push(out_idx);
                }
                // Fan-triangulate polygons (quads / Blender n-gons)
                for i in 1..face_verts.len().saturating_sub(1) {
                    indices.extend_from_slice(&[face_verts[0], face_verts[i], face_verts[i + 1]]);
                }
            }
            _ => {}
        }
    }

    if indices.is_empty() {
        return Err("OBJ file contains no faces".into());
    }
    let mut mesh = Mesh3D { name: name.into(), positions, normals, indices };
    mesh.normalize(1.8);
    if !has_normals {
        mesh.recompute_normals();
    }
    Ok(mesh)
}

fn resolve_obj_index(raw: i32, len: usize) -> Option<usize> {
    if raw > 0 {
        let i = (raw - 1) as usize;
        (i < len).then_some(i)
    } else if raw < 0 {
        let offset = (-raw) as usize;
        (offset <= len).then(|| len - offset)
    } else {
        None
    }
}

/// Parse a Blender Binary glTF 2.0 (`.glb`) file into a unified normalized [`Mesh3D`].
pub fn load_glb(bytes: &[u8], name: impl Into<String>) -> Result<Mesh3D, String> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
        return Err("not a valid GLB file (missing glTF magic header)".into());
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if version != 2 {
        return Err(format!("unsupported glTF version {version} (expected 2)"));
    }

    let mut offset = 12usize;
    let mut json_bytes: Option<&[u8]> = None;
    let mut bin_bytes: Option<&[u8]> = None;
    while offset + 8 <= bytes.len() {
        let chunk_len = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
        let chunk_type = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap());
        offset += 8;
        if offset + chunk_len > bytes.len() {
            return Err("truncated GLB chunk".into());
        }
        let slice = &bytes[offset..offset + chunk_len];
        match chunk_type {
            0x4E4F_534A => json_bytes = Some(slice), // JSON
            0x004E_4942 => bin_bytes = Some(slice),  // BIN
            _ => {}
        }
        offset += chunk_len;
    }

    let json: JsonValue = serde_json::from_slice(json_bytes.ok_or("GLB missing JSON chunk")?)
        .map_err(|e| format!("invalid GLB JSON: {e}"))?;
    let bin = bin_bytes.ok_or("GLB missing BIN chunk")?;

    let accessors = json["accessors"].as_array().ok_or("GLB has no accessors")?;
    let views = json["bufferViews"].as_array().ok_or("GLB has no bufferViews")?;
    let meshes = json["meshes"].as_array().ok_or("GLB has no meshes")?;

    let read_vec3 = |acc_idx: usize| -> Result<Vec<f32>, String> {
        let acc = accessors.get(acc_idx).ok_or("invalid accessor")?;
        let bv_idx = acc["bufferView"].as_u64().ok_or("accessor missing bufferView")? as usize;
        let bv = views.get(bv_idx).ok_or("invalid bufferView")?;
        let count = acc["count"].as_u64().unwrap_or(0) as usize;
        let base = bv["byteOffset"].as_u64().unwrap_or(0) as usize
            + acc["byteOffset"].as_u64().unwrap_or(0) as usize;
        let stride = bv["byteStride"].as_u64().unwrap_or(12) as usize;
        let mut out = Vec::with_capacity(count * 3);
        for i in 0..count {
            let p = base + i * stride;
            if p + 12 > bin.len() {
                return Err("GLB vertex buffer out of bounds".into());
            }
            out.push(f32::from_le_bytes(bin[p..p + 4].try_into().unwrap()));
            out.push(f32::from_le_bytes(bin[p + 4..p + 8].try_into().unwrap()));
            out.push(f32::from_le_bytes(bin[p + 8..p + 12].try_into().unwrap()));
        }
        Ok(out)
    };

    let read_indices = |acc_idx: usize| -> Result<Vec<u32>, String> {
        let acc = accessors.get(acc_idx).ok_or("invalid index accessor")?;
        let bv_idx = acc["bufferView"].as_u64().ok_or("index accessor missing bufferView")? as usize;
        let bv = views.get(bv_idx).ok_or("invalid bufferView")?;
        let count = acc["count"].as_u64().unwrap_or(0) as usize;
        let comp = acc["componentType"].as_u64().unwrap_or(5123);
        let base = bv["byteOffset"].as_u64().unwrap_or(0) as usize
            + acc["byteOffset"].as_u64().unwrap_or(0) as usize;
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let val = match comp {
                5121 => *bin.get(base + i).ok_or("GLB u8 index OOB")? as u32,
                5123 => {
                    let p = base + i * 2;
                    u16::from_le_bytes(bin.get(p..p + 2).ok_or("GLB u16 index OOB")?.try_into().unwrap()) as u32
                }
                5125 => {
                    let p = base + i * 4;
                    u32::from_le_bytes(bin.get(p..p + 4).ok_or("GLB u32 index OOB")?.try_into().unwrap())
                }
                other => return Err(format!("unsupported index componentType {other}")),
            };
            out.push(val);
        }
        Ok(out)
    };

    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    let mut all_have_normals = true;

    for mesh in meshes {
        let Some(prims) = mesh["primitives"].as_array() else { continue };
        for prim in prims {
            let Some(pos_acc) = prim["attributes"]["POSITION"].as_u64() else { continue };
            let base_vert = (positions.len() / 3) as u32;
            let pos = read_vec3(pos_acc as usize)?;
            let v_count = pos.len() / 3;
            positions.extend_from_slice(&pos);
            if let Some(norm_acc) = prim["attributes"]["NORMAL"].as_u64() {
                normals.extend_from_slice(&read_vec3(norm_acc as usize)?);
            } else {
                all_have_normals = false;
                normals.resize(positions.len(), 0.0);
            }
            if let Some(idx_acc) = prim["indices"].as_u64() {
                for idx in read_indices(idx_acc as usize)? {
                    indices.push(base_vert + idx);
                }
            } else {
                for i in 0..v_count as u32 {
                    indices.push(base_vert + i);
                }
            }
        }
    }

    if indices.is_empty() {
        return Err("GLB contains no triangle primitives".into());
    }
    let mut mesh = Mesh3D { name: name.into(), positions, normals, indices };
    mesh.normalize(1.8);
    if !all_have_normals {
        mesh.recompute_normals();
    }
    Ok(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primitives_generate_valid_geometry() {
        for name in ["cube", "sphere", "pyramid", "plane", "torus", "cylinder"] {
            let m = primitive(name).unwrap();
            assert!(m.vertex_count() > 0 && m.triangle_count() > 0, "{name}");
            assert_eq!(m.positions.len(), m.normals.len());
        }
    }

    #[test]
    fn loads_blender_obj_quad_and_computes_normals() {
        let obj = "
            # Blender Export
            v 0 0 0
            v 2 0 0
            v 2 2 0
            v 0 2 0
            f 1 2 3 4
        ";
        let m = load_obj(obj, "quad").unwrap();
        assert_eq!(m.triangle_count(), 2);
        assert_eq!(m.normals.len(), m.positions.len());
        assert!(m.positions.iter().all(|v| v.abs() <= 0.91));
    }

    #[test]
    fn loads_binary_glb_triangle() {
        let mut bin = Vec::new();
        for &f in &[0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let idx_offset = bin.len();
        for &i in &[0u16, 1, 2] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let mut json = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}},{{"buffer":0,"byteOffset":{},"byteLength":6}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},{{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}]}}"#,
            bin.len(),
            idx_offset
        )
        .into_bytes();
        while json.len() % 4 != 0 {
            json.push(b' ');
        }
        let total = (12 + 8 + json.len() + 8 + bin.len()) as u32;
        let mut glb = Vec::new();
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&total.to_le_bytes());
        glb.extend_from_slice(&(json.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
        glb.extend_from_slice(&json);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        glb.extend_from_slice(&bin);

        let m = load_glb(&glb, "tri").unwrap();
        assert_eq!(m.vertex_count(), 3);
        assert_eq!(m.triangle_count(), 1);
    }
}
