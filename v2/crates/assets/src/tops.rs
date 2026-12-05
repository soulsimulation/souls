//! The walkable tops of a model (#5916, after #5906 and #5907): its upward-facing flat faces with a body's headroom,
//! measured from the GLB's own triangles, as `geometry.floors` rows. A port of `tools/mesh-floors/tops.mjs` and the
//! `extractFloorPatches` it calls (`tools/mesh-floors/geometry.mjs`, policy `mesh-floors/1`), so the engine measures a
//! library model, an upload or a god-made shape the moment it enters a world, with no offline list.
//!
//! - [`model_triangles`] reads a GLB (plain, or packed with `EXT_meshopt_compression` and `KHR_mesh_quantization`, as
//!   the core models ship) and fits it as the viewer does: world transforms, base-centred, scaled uniformly on its
//!   largest axis to the def's box.
//! - [`walkable_tops`] finds the tops: a 15 cm cell is kept when a connected flat patch wholly covers it, no patch
//!   edge cuts it, and nothing lies within 1.8 m over its centre; patches under 1 m² are dropped. A top within two
//!   steps of the base ([`STEP_UP_MM`]) is a floor; a higher one needs a stair, ramp or ladder.
//! - [`Cache`] keeps each answer by the model's SHA-256, the fit box and [`VERSION`], so a model is measured once.
//!
//! Every number follows the JavaScript's order of operations and its rounding (`Math.round`, half up), so the rows
//! are the same rows. Nothing here reads a clock or draws at random; maps are ordered (the repeat rule).

use crate::check::Refused;
use replica::ids::sha256;
use replica::rules::json::{self, Value as Json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The measuring rule's version, part of every cache key: a change to the rule is a new version, never new answers
/// under an old key. 1 is `mesh-floors/1`.
pub const VERSION: u32 = 1;

/// Two steps of 220 mm (`sim::ground::STEP`): the highest top a body steps onto from the ground.
pub const STEP_UP_MM: i64 = 440;

/// The most triangles read from one model, counted after instancing (a mesh drawn by several nodes counts each
/// time), and the most bytes of buffer views one read holds, copied or decoded.
pub const MAX_TRIANGLES: usize = 4_000_000;
pub const MAX_DECODED_BYTES: usize = 256 << 20;
/// The most nodes that draw a mesh, and the deepest a node lies under its root (#5916 review): a model's work grows
/// with both, so past them it is refused `tops.too-large` before any triangle is read.
pub const MAX_MESH_NODES: usize = 65_536;
pub const MAX_DEPTH: usize = 64;
/// The most rows (floors and higher tops together) one answer holds, so a kept answer's size is bounded: past it,
/// `tops.too-large`. Chiba, the largest core model, has 3,232.
pub const MAX_ROWS: usize = 4_096;
/// The most (triangle, metre cell) pairs filed for the headroom test: four a triangle at [`MAX_TRIANGLES`].
pub const MAX_BUCKET_ENTRIES: usize = 4 * MAX_TRIANGLES;
/// The farthest a measured coordinate lies from the model's origin, in metres (1000 km), so cell indices stay far
/// inside `i64`.
pub const MAX_REACH_M: f64 = 1.0e6;

/// `extractFloorPatches`' options: cell size and headroom in metres, least patch area in m², and the bound on cells
/// examined over every band.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opts {
    pub cell: f64,
    pub min_area: f64,
    pub headroom: f64,
    pub max_cells: usize,
}

impl Default for Opts {
    fn default() -> Opts {
        Opts {
            cell: 0.15,
            min_area: 1.0,
            headroom: 1.8,
            max_cells: 250_000,
        }
    }
}

/// One triangle, in metres: x, y (up), z.
pub type Tri = [[f64; 3]; 3];

/// One top as a `geometry.floors` row in whole mm of the model's frame: its height over the base and its rectangle's
/// corners. `tops.mjs` writes it as `{top_mm, size_mm: hi - lo, at_mm: (lo + hi) / 2}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Row {
    pub top_mm: i64,
    pub lo_mm: [i64; 2],
    pub hi_mm: [i64; 2],
}

impl Row {
    pub fn size_mm(&self) -> [i64; 2] {
        [self.hi_mm[0] - self.lo_mm[0], self.hi_mm[1] - self.lo_mm[1]]
    }

    /// The centre, which may fall on a half millimetre.
    pub fn at_mm(&self) -> [f64; 2] {
        [
            (self.lo_mm[0] + self.hi_mm[0]) as f64 / 2.0,
            (self.lo_mm[1] + self.hi_mm[1]) as f64 / 2.0,
        ]
    }
}

/// A model's walkable tops: `floors`, stood on or stepped onto from the ground (no more than [`STEP_UP_MM`] over the
/// base, no more than 50 mm under it), and `higher`, reached only by a declared stair, ramp or ladder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tops {
    pub floors: Vec<Row>,
    pub higher: Vec<Row>,
}

fn bad<T>(code: &'static str, detail: impl Into<String>) -> Result<T, Refused> {
    Err(Refused {
        code,
        measured: None,
        limit: None,
        detail: detail.into(),
    })
}

fn too_large<T>(measured: usize, limit: usize, what: &str) -> Result<T, Refused> {
    Err(Refused {
        code: "tops.too-large",
        measured: Some(measured as u64),
        limit: Some(limit as u64),
        detail: what.into(),
    })
}

/// JavaScript's `Math.round`: halves go up.
fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// `r` in geometry.mjs: to a tenth of a millimetre.
fn r4(v: f64) -> f64 {
    js_round(v * 10000.0) / 10000.0
}

/// `mm` in tops.mjs.
fn mm(v: f64) -> i64 {
    js_round(v * 1000.0) as i64
}

// ---------------------------------------------------------------- the GLB

/// The model's triangles in metres, fitted as the viewer fits it: base-centred, scaled uniformly on its largest axis
/// to `fit[axis]` (its own size without a box). Triangle-list primitives only, as `tops.mjs` reads them.
pub fn model_triangles(glb: &[u8], fit: Option<[f64; 3]>) -> Result<Vec<Tri>, Refused> {
    let gltf = Gltf::read(glb)?;
    let mut tris = gltf.triangles()?;
    let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for t in &tris {
        for p in t {
            for j in 0..3 {
                min[j] = min[j].min(p[j]);
                max[j] = max[j].max(p[j]);
            }
        }
    }
    if min.iter().chain(&max).any(|v| !v.is_finite()) && !tris.is_empty() {
        return inv("a position or node transform is not a finite number");
    }
    if fit.is_some_and(|b| b.iter().any(|v| !(v.is_finite() && *v > 0.0))) {
        return inv("the fit box is not three finite sizes over zero");
    }
    if tris.is_empty() {
        return Ok(tris);
    }
    let ext = [max[0] - min[0], max[1] - min[1], max[2] - min[2]];
    let big = ext[0].max(ext[1]).max(ext[2]);
    let axis = ext.iter().position(|&e| e == big).unwrap_or(0);
    if ext[axis] <= 0.0 {
        return bad("tops.invalid", "GLB: the model has no size");
    }
    let scale = fit.map_or(1.0, |b| b[axis] / ext[axis]);
    let origin = [(min[0] + max[0]) / 2.0, min[1], (min[2] + max[2]) / 2.0];
    for t in &mut tris {
        for p in t.iter_mut() {
            for j in 0..3 {
                p[j] = (p[j] - origin[j]) * scale;
                if !p[j].is_finite() {
                    return inv("a fitted position is not a finite number");
                }
            }
        }
    }
    Ok(tris)
}

struct Gltf<'a> {
    json: Json,
    bin: Option<&'a [u8]>,
    views: Vec<Option<Vec<u8>>>,
    /// Bytes held in `views`, copied or decoded, against [`MAX_DECODED_BYTES`].
    held: usize,
}

fn le32(b: &[u8], p: usize) -> usize {
    u32::from_le_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]]) as usize
}

fn inv<T>(d: impl std::fmt::Display) -> Result<T, Refused> {
    bad("tops.invalid", format!("GLB: {d}"))
}

fn num(v: Option<&Json>) -> Option<f64> {
    match v? {
        Json::Int(i) => Some(*i as f64),
        Json::Num(s) => s.parse().ok(),
        _ => None,
    }
}

fn uint(v: Option<&Json>) -> Option<usize> {
    match v? {
        Json::Int(i) => usize::try_from(*i).ok(),
        _ => None,
    }
}

fn nums<const N: usize>(v: Option<&Json>, default: [f64; N]) -> Result<[f64; N], Refused> {
    let Some(v) = v else { return Ok(default) };
    let a = v.arr().filter(|a| a.len() == N);
    let Some(a) = a else {
        return inv(format!("a node transform is not {N} numbers"));
    };
    let mut out = [0.0; N];
    for (o, x) in out.iter_mut().zip(a) {
        *o = num(Some(x)).map_or_else(|| inv("a node transform holds a non-number"), Ok)?;
    }
    Ok(out)
}

/// gl-matrix's `fromRotationTranslationScale`, as glTF-Transform composes a node's matrix (column-major).
fn compose(t: [f64; 3], q: [f64; 4], s: [f64; 3]) -> [f64; 16] {
    let [x, y, z, w] = q;
    let (x2, y2, z2) = (x + x, y + y, z + z);
    let (xx, xy, xz) = (x * x2, x * y2, x * z2);
    let (yy, yz, zz) = (y * y2, y * z2, z * z2);
    let (wx, wy, wz) = (w * x2, w * y2, w * z2);
    [
        (1.0 - (yy + zz)) * s[0],
        (xy + wz) * s[0],
        (xz - wy) * s[0],
        0.0,
        (xy - wz) * s[1],
        (1.0 - (xx + zz)) * s[1],
        (yz + wx) * s[1],
        0.0,
        (xz + wy) * s[2],
        (yz - wx) * s[2],
        (1.0 - (xx + yy)) * s[2],
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ]
}

/// gl-matrix's `multiply(out, a, b)`: `a × b`.
fn multiply(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut out = [0.0; 16];
    for col in 0..4 {
        let [b0, b1, b2, b3] = [b[col * 4], b[col * 4 + 1], b[col * 4 + 2], b[col * 4 + 3]];
        for row in 0..4 {
            out[col * 4 + row] = b0 * a[row] + b1 * a[4 + row] + b2 * a[8 + row] + b3 * a[12 + row];
        }
    }
    out
}

/// `mul` in tops.mjs: a point through a column-major matrix.
fn transform(m: &[f64; 16], v: [f64; 3]) -> [f64; 3] {
    [
        m[0] * v[0] + m[4] * v[1] + m[8] * v[2] + m[12],
        m[1] * v[0] + m[5] * v[1] + m[9] * v[2] + m[13],
        m[2] * v[0] + m[6] * v[1] + m[10] * v[2] + m[14],
    ]
}

/// An accessor's layout: where its elements are, how many and of what.
struct Accessor {
    view: usize,
    offset: usize,
    count: usize,
    components: usize,
    ty: u64,
    normalized: bool,
}

impl<'a> Gltf<'a> {
    fn read(b: &'a [u8]) -> Result<Gltf<'a>, Refused> {
        if b.len() < 20 || &b[0..4] != b"glTF" {
            return inv("not a GLB");
        }
        if le32(b, 4) != 2 {
            return inv("only glTF 2.0");
        }
        let (mut p, mut json, mut bin) = (12, None, None);
        while p + 8 <= b.len() {
            let (n, ty) = (le32(b, p), le32(b, p + 4));
            let Some(data) = b.get(p + 8..p + 8 + n) else {
                return inv("a truncated chunk");
            };
            if ty == 0x4E4F_534A && json.is_none() {
                let s = std::str::from_utf8(data).or_else(|_| inv("JSON that is not UTF-8"))?;
                json = Some(json::parse(s).or_else(|e| inv(format!("JSON: {e}")))?);
            } else if ty == 0x004E_4942 && bin.is_none() {
                bin = Some(data);
            }
            p += 8 + n;
        }
        let Some(json) = json else {
            return inv("no JSON chunk");
        };
        let views = vec![
            None;
            json.get("bufferViews")
                .and_then(Json::arr)
                .map_or(0, <[Json]>::len)
        ];
        Ok(Gltf {
            json,
            bin,
            views,
            held: 0,
        })
    }

    fn list(&self, key: &str) -> &[Json] {
        self.json.get(key).and_then(Json::arr).unwrap_or(&[])
    }

    /// Buffer `i`'s bytes: the GLB's BIN chunk for a buffer with no `uri`. A meshopt fallback buffer has none.
    fn buffer(&self, i: usize) -> Result<&'a [u8], Refused> {
        let Some(b) = self.list("buffers").get(i) else {
            return inv(format!("buffers.{i} is missing"));
        };
        if b.get("uri").is_some() || i != 0 {
            return inv(format!("buffers.{i} is not the GLB's own data"));
        }
        self.bin.map_or_else(|| inv("no BIN chunk"), Ok)
    }

    fn slice(&self, buffer: usize, offset: usize, len: usize) -> Result<&'a [u8], Refused> {
        let b = self.buffer(buffer)?;
        offset
            .checked_add(len)
            .and_then(|end| b.get(offset..end))
            .map_or_else(|| inv(format!("a view outside buffers.{buffer}")), Ok)
    }

    /// Buffer view `i`'s bytes, decoded once when meshopt packs them.
    fn view(&mut self, i: usize) -> Result<&[u8], Refused> {
        if self.views.get(i).is_some_and(Option::is_some) {
            return Ok(self.views[i].as_deref().unwrap_or(&[]));
        }
        let Some(v) = self.list("bufferViews").get(i) else {
            return inv(format!("bufferViews.{i} is missing"));
        };
        let ext = v.get("extensions");
        if ext.is_some_and(|e| e.get("KHR_meshopt_compression").is_some()) {
            return bad(
                "tops.unsupported",
                format!("GLB: bufferViews.{i}: KHR_meshopt_compression"),
            );
        }
        let bytes = if let Some(m) = ext.and_then(|e| e.get("EXT_meshopt_compression")) {
            let (Some(buffer), Some(len), Some(count), Some(stride)) = (
                uint(m.get("buffer")),
                uint(m.get("byteLength")),
                uint(m.get("count")),
                uint(m.get("byteStride")),
            ) else {
                return inv(format!(
                    "bufferViews.{i}: a meshopt view lacks buffer, byteLength, count or byteStride"
                ));
            };
            let filter = m.get("filter").and_then(Json::str).unwrap_or("NONE");
            if filter != "NONE" {
                return bad(
                    "tops.unsupported",
                    format!("GLB: bufferViews.{i}: meshopt filter {filter}"),
                );
            }
            let out = count.saturating_mul(stride).saturating_add(self.held);
            if out > MAX_DECODED_BYTES {
                return too_large(out, MAX_DECODED_BYTES, "bytes of views read");
            }
            let src = self.slice(buffer, uint(m.get("byteOffset")).unwrap_or(0), len)?;
            let decoded = match m.get("mode").and_then(Json::str) {
                Some("ATTRIBUTES") => meshopt::vertices(src, count, stride),
                Some("TRIANGLES") => meshopt::triangles(src, count, stride),
                mode => {
                    return bad(
                        "tops.unsupported",
                        format!("GLB: bufferViews.{i}: meshopt mode {mode:?}"),
                    );
                }
            };
            decoded.or_else(|e| inv(format!("bufferViews.{i}: meshopt: {e}")))?
        } else {
            let (Some(buffer), Some(len)) = (uint(v.get("buffer")), uint(v.get("byteLength")))
            else {
                return inv(format!("bufferViews.{i} lacks buffer or byteLength"));
            };
            if len.saturating_add(self.held) > MAX_DECODED_BYTES {
                return too_large(
                    len.saturating_add(self.held),
                    MAX_DECODED_BYTES,
                    "bytes of views read",
                );
            }
            self.slice(buffer, uint(v.get("byteOffset")).unwrap_or(0), len)?
                .to_vec()
        };
        self.held += bytes.len();
        self.views[i] = Some(bytes);
        Ok(self.views[i].as_deref().unwrap_or(&[]))
    }

    fn accessor(&self, i: usize) -> Result<(Accessor, usize), Refused> {
        let Some(a) = self.list("accessors").get(i) else {
            return inv(format!("accessors.{i} is missing"));
        };
        if a.get("sparse").is_some() {
            return bad("tops.unsupported", format!("GLB: accessors.{i} is sparse"));
        }
        let (Some(view), Some(count), Some(ty)) = (
            uint(a.get("bufferView")),
            uint(a.get("count")),
            uint(a.get("componentType")),
        ) else {
            return inv(format!(
                "accessors.{i} lacks bufferView, count or componentType"
            ));
        };
        let components = match a.get("type").and_then(Json::str) {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            t => return inv(format!("accessors.{i}: type {t:?}")),
        };
        let size = match ty {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return inv(format!("accessors.{i}: componentType {ty}")),
        };
        let element = size * components;
        let stride = match self
            .list("bufferViews")
            .get(view)
            .map(|v| v.get("byteStride"))
        {
            Some(Some(s)) => match uint(Some(s)) {
                Some(s) if s.is_multiple_of(4) && (4..=252).contains(&s) && s >= element => s,
                _ => {
                    return inv(format!(
                        "bufferViews.{view}: byteStride is not a multiple of 4 from 4 to 252 holding accessors.{i}'s element"
                    ));
                }
            },
            _ => element,
        };
        let acc = Accessor {
            view,
            offset: uint(a.get("byteOffset")).unwrap_or(0),
            count,
            components,
            ty: ty as u64,
            normalized: a.get("normalized") == Some(&Json::Bool(true)),
        };
        Ok((acc, stride))
    }

    /// An accessor's elements as numbers, as glTF-Transform's `getElement` gives them (normalized integers mapped as
    /// `decodeNormalizedInt` maps them).
    fn read_accessor(&mut self, i: usize) -> Result<Vec<f64>, Refused> {
        let (a, stride) = self.accessor(i)?;
        let size = match a.ty {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            _ => 4,
        };
        let data = self.view(a.view)?;
        let need = if a.count == 0 {
            0
        } else {
            (a.count - 1)
                .checked_mul(stride)
                .and_then(|n| n.checked_add(a.offset))
                .and_then(|n| n.checked_add(a.components * size))
                .unwrap_or(usize::MAX)
        };
        if need > data.len() {
            return inv(format!("accessors.{i} runs past its view"));
        }
        let mut out = Vec::with_capacity(a.count * a.components);
        for e in 0..a.count {
            for c in 0..a.components {
                let p = a.offset + e * stride + c * size;
                let v = match a.ty {
                    5120 => {
                        let v = f64::from(data[p] as i8);
                        if a.normalized {
                            (v / 127.0).max(-1.0)
                        } else {
                            v
                        }
                    }
                    5121 => {
                        let v = f64::from(data[p]);
                        if a.normalized { v / 255.0 } else { v }
                    }
                    5122 => {
                        let v = f64::from(i16::from_le_bytes([data[p], data[p + 1]]));
                        if a.normalized {
                            (v / 32767.0).max(-1.0)
                        } else {
                            v
                        }
                    }
                    5123 => {
                        let v = f64::from(u16::from_le_bytes([data[p], data[p + 1]]));
                        if a.normalized { v / 65535.0 } else { v }
                    }
                    5125 => f64::from(u32::from_le_bytes([
                        data[p],
                        data[p + 1],
                        data[p + 2],
                        data[p + 3],
                    ])),
                    _ => f64::from(f32::from_le_bytes([
                        data[p],
                        data[p + 1],
                        data[p + 2],
                        data[p + 3],
                    ])),
                };
                out.push(v);
            }
        }
        Ok(out)
    }

    /// Every node's world matrix, as glTF-Transform's `getWorldMatrix` builds it: root first, `world × local`.
    fn world_matrices(&self) -> Result<Vec<[f64; 16]>, Refused> {
        let nodes = self.list("nodes");
        let mut local = Vec::with_capacity(nodes.len());
        let mut parent = vec![None; nodes.len()];
        for (i, n) in nodes.iter().enumerate() {
            let m = if let Some(m) = n.get("matrix") {
                nums::<16>(Some(m), [0.0; 16])?
            } else {
                compose(
                    nums(n.get("translation"), [0.0; 3])?,
                    nums(n.get("rotation"), [0.0, 0.0, 0.0, 1.0])?,
                    nums(n.get("scale"), [1.0; 3])?,
                )
            };
            local.push(m);
            for c in n.get("children").and_then(Json::arr).unwrap_or(&[]) {
                match uint(Some(c)).filter(|&c| c < nodes.len()) {
                    Some(c) if parent[c].is_none() && c != i => parent[c] = Some(i),
                    _ => return inv(format!("nodes.{i} has a bad or shared child")),
                }
            }
        }
        let mut world = Vec::with_capacity(nodes.len());
        for i in 0..nodes.len() {
            let mut chain = vec![i];
            while let Some(p) = parent[*chain.last().unwrap_or(&i)] {
                if chain.len() > nodes.len() {
                    return inv("the node graph has a cycle");
                }
                if chain.len() > MAX_DEPTH {
                    return too_large(chain.len(), MAX_DEPTH, "node depth");
                }
                chain.push(p);
            }
            let mut m = local[chain.pop().unwrap_or(i)];
            while let Some(n) = chain.pop() {
                m = multiply(&m, &local[n]);
            }
            world.push(m);
        }
        Ok(world)
    }

    /// Every triangle of every node's mesh, through the node's world matrix, in node order.
    fn triangles(mut self) -> Result<Vec<Tri>, Refused> {
        let world = self.world_matrices()?;
        let nodes: Vec<Option<usize>> = self
            .list("nodes")
            .iter()
            .map(|n| uint(n.get("mesh")))
            .collect();
        let drawn = nodes.iter().flatten().count();
        if drawn > MAX_MESH_NODES {
            return too_large(drawn, MAX_MESH_NODES, "nodes that draw a mesh");
        }
        let meshes = self.list("meshes").to_vec();
        // Each accessor is read (and decoded) once, however many nodes draw its mesh.
        let mut read: BTreeMap<usize, Arc<Vec<f64>>> = BTreeMap::new();
        let mut tris = Vec::new();
        for (n, mesh) in nodes.into_iter().enumerate() {
            let Some(mesh) = mesh else { continue };
            let Some(mesh) = meshes.get(mesh) else {
                return inv(format!("nodes.{n} names a missing mesh"));
            };
            for p in mesh.get("primitives").and_then(Json::arr).unwrap_or(&[]) {
                if uint(p.get("mode")).unwrap_or(4) != 4 {
                    continue;
                }
                let Some(pos) = uint(p.get("attributes").and_then(|a| a.get("POSITION"))) else {
                    continue;
                };
                let ty = |i: usize, key: &str| {
                    self.list("accessors")
                        .get(i)
                        .and_then(|a| a.get(key))
                        .cloned()
                };
                if ty(pos, "type") != Some(Json::s("VEC3")) {
                    return inv(format!("accessors.{pos}: POSITION is not VEC3"));
                }
                let index = uint(p.get("indices"));
                if let Some(i) = index {
                    let ok = matches!(ty(i, "componentType"), Some(Json::Int(5121 | 5123 | 5125)))
                        && ty(i, "type") == Some(Json::s("SCALAR"));
                    if !ok {
                        return inv(format!("accessors.{i}: indices are not unsigned SCALAR"));
                    }
                }
                let mut once = |i: usize| -> Result<Arc<Vec<f64>>, Refused> {
                    if let Some(v) = read.get(&i) {
                        return Ok(v.clone());
                    }
                    let v = Arc::new(self.read_accessor(i)?);
                    read.insert(i, v.clone());
                    Ok(v)
                };
                let positions = once(pos)?;
                let indices = match index {
                    Some(i) => Some(once(i)?),
                    None => None,
                };
                let len = indices.as_ref().map_or(positions.len() / 3, |ix| ix.len());
                if tris.len() + len / 3 > MAX_TRIANGLES {
                    return too_large(tris.len() + len / 3, MAX_TRIANGLES, "triangles");
                }
                let mut k = 0;
                while k + 2 < len {
                    let mut t = [[0.0; 3]; 3];
                    for (j, point) in t.iter_mut().enumerate() {
                        let v = indices.as_ref().map_or(k + j, |ix| ix[k + j] as usize);
                        let at = v.checked_mul(3).and_then(|s| Some(s..s.checked_add(3)?));
                        let Some(xyz) = at.and_then(|r| positions.get(r)) else {
                            return inv(format!("meshes.{n}: an index past its positions"));
                        };
                        *point = transform(&world[n], [xyz[0], xyz[1], xyz[2]]);
                    }
                    tris.push(t);
                    k += 3;
                }
            }
        }
        Ok(tris)
    }
}

/// The `EXT_meshopt_compression` decoders (meshoptimizer's vertex codec version 0 and index codec versions 0 and 1,
/// as its bitstream is documented in the extension). The core models carry no filters.
mod meshopt {
    const VERTEX_HEADER: u8 = 0xa0;
    const INDEX_HEADER: u8 = 0xe0;
    const BLOCK_BYTES: usize = 8192;
    const BLOCK_MAX: usize = 256;
    const GROUP: usize = 16;
    const GROUP_DECODE_LIMIT: usize = 24;
    const TAIL_MIN: usize = 32;

    fn block_size(vertex_size: usize) -> usize {
        ((BLOCK_BYTES / vertex_size) & !(GROUP - 1)).min(BLOCK_MAX)
    }

    /// `meshopt_decodeVertexBuffer`, version 0.
    pub fn vertices(src: &[u8], count: usize, size: usize) -> Result<Vec<u8>, String> {
        if size == 0 || size > 256 || !size.is_multiple_of(4) {
            return Err(format!("vertex size {size}"));
        }
        let Some((&header, rest)) = src.split_first() else {
            return Err("empty".into());
        };
        if header != VERTEX_HEADER {
            return Err(format!("vertex header {header:#x} (only version 0)"));
        }
        let tail_pad = size.max(TAIL_MIN);
        if rest.len() < tail_pad {
            return Err("no tail".into());
        }
        let mut last = rest[rest.len() - size..].to_vec();
        let mut out = vec![0u8; count * size];
        let (mut data, block) = (0usize, block_size(size));
        let mut buffer = vec![0u8; BLOCK_MAX];
        let mut at = 0;
        while at < count {
            let n = block.min(count - at);
            let aligned = n.div_ceil(GROUP) * GROUP;
            for k in 0..size {
                data = bytes(rest, data, &mut buffer[..aligned])?;
                let mut p = last[k];
                for i in 0..n {
                    let v = buffer[i];
                    p = p.wrapping_add((v >> 1) ^ (v & 1).wrapping_neg());
                    out[(at + i) * size + k] = p;
                }
                last[k] = p;
            }
            at += n;
        }
        if rest.len() - data != tail_pad {
            return Err("trailing bytes".into());
        }
        Ok(out)
    }

    /// `decodeBytes`: groups of 16 bytes at 0, 2, 4 or 8 bits, their widths in a header of 2 bits a group.
    fn bytes(src: &[u8], mut at: usize, buffer: &mut [u8]) -> Result<usize, String> {
        let groups = buffer.len() / GROUP;
        let header = at;
        at += groups.div_ceil(4);
        if at > src.len() {
            return Err("truncated header".into());
        }
        for g in 0..groups {
            if src.len() - at < GROUP_DECODE_LIMIT {
                return Err("truncated group".into());
            }
            let bits = (src[header + g / 4] >> ((g % 4) * 2)) & 3;
            let out = &mut buffer[g * GROUP..(g + 1) * GROUP];
            at = match bits {
                0 => {
                    out.fill(0);
                    at
                }
                3 => {
                    out.copy_from_slice(&src[at..at + GROUP]);
                    at + GROUP
                }
                _ => {
                    let width = if bits == 1 { 2 } else { 4 };
                    let sel_bytes = GROUP * width / 8;
                    let mut extra = at + sel_bytes;
                    let sentinel = (1u8 << width) - 1;
                    for (i, o) in out.iter_mut().enumerate() {
                        let byte = src[at + i * width / 8];
                        let shift = 8 - width - (i * width) % 8;
                        let enc = (byte >> shift) & sentinel;
                        *o = if enc == sentinel {
                            let Some(&v) = src.get(extra) else {
                                return Err("truncated group".into());
                            };
                            extra += 1;
                            v
                        } else {
                            enc
                        };
                    }
                    extra
                }
            };
        }
        Ok(at)
    }

    fn vbyte(src: &[u8], at: &mut usize) -> Result<u32, String> {
        let mut get = || {
            let b = src.get(*at).copied().ok_or("truncated index");
            *at += 1;
            b
        };
        let lead = get()?;
        if lead < 128 {
            return Ok(u32::from(lead));
        }
        let (mut result, mut shift) = (u32::from(lead & 127), 7);
        for _ in 0..4 {
            let group = get()?;
            result |= u32::from(group & 127).wrapping_shl(shift);
            shift += 7;
            if group < 128 {
                break;
            }
        }
        Ok(result)
    }

    fn index(src: &[u8], at: &mut usize, last: u32) -> Result<u32, String> {
        let v = vbyte(src, at)?;
        Ok(last.wrapping_add((v >> 1) ^ (v & 1).wrapping_neg()))
    }

    /// `meshopt_decodeIndexBuffer`, versions 0 and 1, written out as `size`-byte little-endian indices.
    pub fn triangles(src: &[u8], count: usize, size: usize) -> Result<Vec<u8>, String> {
        if !count.is_multiple_of(3) || (size != 2 && size != 4) {
            return Err(format!("{count} indices of {size} bytes"));
        }
        if src.len() < 1 + count / 3 + 16 {
            return Err("too short".into());
        }
        if src[0] & 0xf0 != INDEX_HEADER || src[0] & 0x0f > 1 {
            return Err(format!("index header {:#x}", src[0]));
        }
        let fecmax = if src[0] & 0x0f >= 1 { 13 } else { 15 };
        let mut edges = [[u32::MAX; 2]; 16];
        let mut verts = [u32::MAX; 16];
        let (mut eo, mut vo) = (0usize, 0usize);
        let (mut next, mut last) = (0u32, 0u32);
        let mut code = 1usize;
        let mut data = 1 + count / 3;
        let safe_end = src.len() - 16;
        let aux = &src[safe_end..];
        let mut out = Vec::with_capacity(count * size);
        let write = |out: &mut Vec<u8>, a: u32, b: u32, c: u32| {
            for v in [a, b, c] {
                if size == 2 {
                    out.extend_from_slice(&(v as u16).to_le_bytes());
                } else {
                    out.extend_from_slice(&v.to_le_bytes());
                }
            }
        };
        let push_edge = |edges: &mut [[u32; 2]; 16], eo: &mut usize, a: u32, b: u32| {
            edges[*eo] = [a, b];
            *eo = (*eo + 1) & 15;
        };
        let push_vert = |verts: &mut [u32; 16], vo: &mut usize, v: u32, cond: bool| {
            verts[*vo] = v;
            *vo = (*vo + usize::from(cond)) & 15;
        };
        for _ in 0..count / 3 {
            if data > safe_end {
                return Err("truncated data".into());
            }
            let codetri = src[code];
            code += 1;
            if codetri < 0xf0 {
                let fe = usize::from(codetri >> 4);
                let [a, b] = edges[eo.wrapping_sub(1 + fe) & 15];
                let fec = codetri & 15;
                let c;
                if fec < fecmax {
                    let cf = verts[vo.wrapping_sub(1 + usize::from(fec)) & 15];
                    c = if fec == 0 { next } else { cf };
                    next += u32::from(fec == 0);
                    push_vert(&mut verts, &mut vo, c, fec == 0);
                } else {
                    c = if fec != 15 {
                        last.wrapping_add((i32::from(fec) - i32::from(fec ^ 3)) as u32)
                    } else {
                        index(src, &mut data, last)?
                    };
                    last = c;
                    push_vert(&mut verts, &mut vo, c, true);
                }
                push_edge(&mut edges, &mut eo, c, b);
                push_edge(&mut edges, &mut eo, a, c);
                write(&mut out, a, b, c);
            } else if codetri < 0xfe {
                let codeaux = aux[usize::from(codetri & 15)];
                let (feb, fec) = (usize::from(codeaux >> 4), usize::from(codeaux & 15));
                let a = next;
                next += 1;
                let b = if feb == 0 {
                    next
                } else {
                    verts[vo.wrapping_sub(feb) & 15]
                };
                next += u32::from(feb == 0);
                let c = if fec == 0 {
                    next
                } else {
                    verts[vo.wrapping_sub(fec) & 15]
                };
                next += u32::from(fec == 0);
                write(&mut out, a, b, c);
                push_vert(&mut verts, &mut vo, a, true);
                push_vert(&mut verts, &mut vo, b, feb == 0);
                push_vert(&mut verts, &mut vo, c, fec == 0);
                push_edge(&mut edges, &mut eo, b, a);
                push_edge(&mut edges, &mut eo, c, b);
                push_edge(&mut edges, &mut eo, a, c);
            } else {
                let codeaux = src[data];
                data += 1;
                let fea = if codetri == 0xfe { 0 } else { 15 };
                let (feb, fec) = (usize::from(codeaux >> 4), usize::from(codeaux & 15));
                if codeaux == 0 {
                    next = 0;
                }
                let mut take = || {
                    let v = next;
                    next += 1;
                    v
                };
                let mut a = if fea == 0 { take() } else { 0 };
                let mut b = if feb == 0 {
                    take()
                } else {
                    verts[vo.wrapping_sub(feb) & 15]
                };
                let mut c = if fec == 0 {
                    take()
                } else {
                    verts[vo.wrapping_sub(fec) & 15]
                };
                if fea == 15 {
                    a = index(src, &mut data, last)?;
                    last = a;
                }
                if feb == 15 {
                    b = index(src, &mut data, last)?;
                    last = b;
                }
                if fec == 15 {
                    c = index(src, &mut data, last)?;
                    last = c;
                }
                write(&mut out, a, b, c);
                push_vert(&mut verts, &mut vo, a, true);
                push_vert(&mut verts, &mut vo, b, feb == 0 || feb == 15);
                push_vert(&mut verts, &mut vo, c, fec == 0 || fec == 15);
                push_edge(&mut edges, &mut eo, b, a);
                push_edge(&mut edges, &mut eo, c, b);
                push_edge(&mut edges, &mut eo, a, c);
            }
        }
        if data != safe_end {
            return Err("data does not end at the table".into());
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------- the tops

/// A point's welding key: x and z to a tenth of a millimetre (`key` in geometry.mjs).
type Key = (i64, i64);

fn key(p: &[f64; 3]) -> Key {
    (
        js_round(p[0] * 10000.0) as i64,
        js_round(p[2] * 10000.0) as i64,
    )
}

/// `inside` in geometry.mjs: `p` (x, z) within triangle `t` seen from above, edges included.
fn inside(p: [f64; 2], t: &Tri) -> bool {
    let cross =
        |a: &[f64; 3], b: &[f64; 3]| (b[0] - a[0]) * (p[1] - a[2]) - (b[2] - a[2]) * (p[0] - a[0]);
    let (a, b, c) = (
        cross(&t[0], &t[1]),
        cross(&t[1], &t[2]),
        cross(&t[2], &t[0]),
    );
    (a >= -1e-8 && b >= -1e-8 && c >= -1e-8) || (a <= 1e-8 && b <= 1e-8 && c <= 1e-8)
}

/// `cuts`: segment a–b crosses the open cell at (x, z) (Liang–Barsky), so a floor edge on its border is safe.
fn cuts(a: &[f64; 3], b: &[f64; 3], x: f64, z: f64, cell: f64) -> bool {
    let lo = [x + 1e-7, z + 1e-7];
    let hi = [x + cell - 1e-7, z + cell - 1e-7];
    let (mut start, mut end) = (0.0f64, 1.0f64);
    for k in 0..2 {
        let q = if k == 0 { 0 } else { 2 };
        let d = b[q] - a[q];
        if d.abs() < 1e-10 {
            if a[q] <= lo[k] || a[q] >= hi[k] {
                return false;
            }
            continue;
        }
        let u = (lo[k] - a[q]) / d;
        let v = (hi[k] - a[q]) / d;
        start = start.max(u.min(v));
        end = end.min(u.max(v));
        if start > end {
            return false;
        }
    }
    true
}

/// The 1 m buckets a triangle's footprint touches (`Math.floor` of its extent).
fn metre_buckets(t: &Tri) -> impl Iterator<Item = Key> {
    let ([x0, x1], [z0, z1]) = (span(t, 0), span(t, 2));
    (x0..=x1).flat_map(move |x| (z0..=z1).map(move |z| (x, z)))
}

/// The whole metres a triangle spans on axis `j`, by `Math.floor` (saturating; NaN reads as 0).
fn span(t: &Tri, j: usize) -> [i64; 2] {
    [
        t[0][j].min(t[1][j]).min(t[2][j]).floor() as i64,
        t[0][j].max(t[1][j]).max(t[2][j]).floor() as i64,
    ]
}

/// One connected flat patch: its height in metres (to the mm), area in m², and the disjoint rectangles of its cells
/// as `[x0, z0, x1, z1]` in metres.
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub y: f64,
    pub area: f64,
    pub rects: Vec<[f64; 4]>,
}

struct Band {
    y: f64,
    tris: Vec<usize>,
}

fn too_many(max: usize) -> Refused {
    Refused {
        code: "tops.too-many-cells",
        measured: None,
        limit: Some(max as u64),
        detail: format!("floor extraction exceeds {max} cells"),
    }
}

/// `extractFloorPatches` (policy `mesh-floors/1`): the connected upward flat patches of `tris` with headroom, in
/// band order (lowest first).
pub fn floor_patches(tris: &[Tri], opts: &Opts) -> Result<Vec<Patch>, Refused> {
    let Opts {
        cell,
        min_area,
        headroom,
        max_cells,
    } = *opts;
    // Each triangle is filed under every metre it spans; bounded before any is filed, so a vast or non-finite
    // triangle is refused rather than walked.
    let mut entries = 0i128;
    for t in tris {
        if t.iter()
            .flatten()
            .any(|v| !v.is_finite() || v.abs() > MAX_REACH_M)
        {
            return bad(
                "tops.invalid",
                format!("a coordinate is not a finite number within {MAX_REACH_M} m"),
            );
        }
        let ([x0, x1], [z0, z1]) = (span(t, 0), span(t, 2));
        let cells = (i128::from(x1) - i128::from(x0) + 1) * (i128::from(z1) - i128::from(z0) + 1);
        entries = entries.saturating_add(cells);
        if entries > MAX_BUCKET_ENTRIES as i128 {
            return Err(Refused {
                code: "tops.too-many-cells",
                measured: None,
                limit: Some(MAX_BUCKET_ENTRIES as u64),
                detail: format!("triangles span more than {MAX_BUCKET_ENTRIES} metre cells"),
            });
        }
    }
    let mut overhead: BTreeMap<Key, Vec<usize>> = BTreeMap::new();
    for (i, t) in tris.iter().enumerate() {
        for k in metre_buckets(t) {
            overhead.entry(k).or_default().push(i);
        }
    }
    let mut bands: BTreeMap<i64, Band> = BTreeMap::new();
    let mut seen: BTreeSet<(i64, [Key; 3])> = BTreeSet::new();
    for (i, t) in tris.iter().enumerate() {
        let [a, b, c] = t;
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let (ymax, ymin) = (a[1].max(b[1]).max(c[1]), a[1].min(b[1]).min(c[1]));
        // Horizontal support only: sloped ramps keep their authored link or override.
        if len < 1e-8 || n[1] / len < 0.9999 || ymax - ymin > 0.01 {
            continue;
        }
        let y_mm = js_round((a[1] + b[1] + c[1]) / 3.0 * 1000.0) as i64;
        let y = y_mm as f64 / 1000.0;
        let mut keys = [key(a), key(b), key(c)];
        keys.sort_unstable();
        if !seen.insert((y_mm, keys)) {
            continue;
        }
        let by = js_round(y * 100.0) as i64;
        let band = bands.entry(by).or_insert(Band {
            y,
            tris: Vec::new(),
        });
        band.y = band.y.max(y);
        band.tris.push(i);
    }
    let mut bands: Vec<Band> = bands.into_values().collect();
    bands.sort_by(|a, b| a.y.total_cmp(&b.y));
    let (mut patches, mut checked) = (Vec::new(), 0usize);
    for band in &bands {
        let mut edges: BTreeMap<(Key, Key), (usize, usize, u32)> = BTreeMap::new();
        let mut buckets: BTreeMap<Key, Vec<usize>> = BTreeMap::new();
        for &ti in &band.tris {
            let t = &tris[ti];
            for i in 0..3 {
                let (ka, kb) = (key(&t[i]), key(&t[(i + 1) % 3]));
                let e = edges.entry((ka.min(kb), ka.max(kb))).or_insert((ti, i, 0));
                e.2 += 1;
            }
            for k in metre_buckets(t) {
                buckets.entry(k).or_default().push(ti);
            }
        }
        let boundary: Vec<([f64; 3], [f64; 3])> = edges
            .values()
            .filter(|e| e.2 != 2)
            .map(|&(ti, i, _)| (tris[ti][i], tris[ti][(i + 1) % 3]))
            .collect();
        let (mut candidates, mut order) = (BTreeSet::new(), Vec::new());
        for &ti in &band.tris {
            let t = &tris[ti];
            let (xmin, xmax) = (
                t[0][0].min(t[1][0]).min(t[2][0]),
                t[0][0].max(t[1][0]).max(t[2][0]),
            );
            let (zmin, zmax) = (
                t[0][2].min(t[1][2]).min(t[2][2]),
                t[0][2].max(t[1][2]).max(t[2][2]),
            );
            let (x0, x1) = ((xmin / cell).floor() as i64, (xmax / cell).ceil() as i64);
            let (z0, z1) = ((zmin / cell).floor() as i64, (zmax / cell).ceil() as i64);
            for x in x0..x1 {
                for z in z0..z1 {
                    if candidates.insert((x, z)) {
                        order.push((x, z));
                    }
                    if checked + candidates.len() > max_cells {
                        return Err(too_many(max_cells));
                    }
                }
            }
        }
        checked += candidates.len();
        if checked > max_cells {
            return Err(too_many(max_cells));
        }
        let mut free = Vec::new();
        for &(i, j) in &order {
            let (x, z) = (i as f64 * cell, j as f64 * cell);
            let p = [x + cell / 2.0, z + cell / 2.0];
            let at = (p[0].floor() as i64, p[1].floor() as i64);
            if !buckets
                .get(&at)
                .is_some_and(|b| b.iter().any(|&t| inside(p, &tris[t])))
            {
                continue;
            }
            if boundary.iter().any(|(a, b)| cuts(a, b, x, z, cell)) {
                continue;
            }
            // Headroom: any surface over the cell's centre within a body's height denies support, a table or a
            // shelf as much as a wall.
            let blocked = overhead.get(&at).is_some_and(|b| {
                b.iter().any(|&ti| {
                    let t = &tris[ti];
                    let (tmax, tmin) = (
                        t[0][1].max(t[1][1]).max(t[2][1]),
                        t[0][1].min(t[1][1]).min(t[2][1]),
                    );
                    if tmax <= band.y + 0.05 || tmin >= band.y + headroom || !inside(p, t) {
                        return false;
                    }
                    let [a, b, c] = t;
                    let den = (b[2] - c[2]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[2] - c[2]);
                    if den.abs() < 1e-8 {
                        return false;
                    }
                    let u = ((b[2] - c[2]) * (p[0] - c[0]) + (c[0] - b[0]) * (p[1] - c[2])) / den;
                    let v = ((c[2] - a[2]) * (p[0] - c[0]) + (a[0] - c[0]) * (p[1] - c[2])) / den;
                    let y = u * a[1] + v * b[1] + (1.0 - u - v) * c[1];
                    y > band.y + 0.05 && y < band.y + headroom
                })
            });
            if !blocked {
                free.push((i, j));
            }
        }
        for cells in clusters(&free) {
            let area = r4(cells.len() as f64 * cell * cell);
            if area < min_area {
                continue;
            }
            patches.push(Patch {
                y: band.y,
                area,
                rects: rectangles(&cells, cell),
            });
        }
    }
    Ok(patches)
}

/// `clusters`: the 4-connected groups of `cells`, each in the order it was reached.
fn clusters(cells: &[Key]) -> Vec<Vec<Key>> {
    let mut unseen: BTreeSet<Key> = cells.iter().copied().collect();
    let mut out = Vec::new();
    for &start in cells {
        if !unseen.remove(&start) {
            continue;
        }
        let mut queue = vec![start];
        let mut i = 0;
        while i < queue.len() {
            let (x, z) = queue[i];
            for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                if unseen.remove(&(x + dx, z + dz)) {
                    queue.push((x + dx, z + dz));
                }
            }
            i += 1;
        }
        out.push(queue);
    }
    out
}

/// `rectangles`: greedy disjoint rectangles over `cells`, row by row (z, then x), each as wide and then as deep as
/// it goes, in metres rounded as geometry.mjs rounds them.
fn rectangles(cells: &[Key], cell: f64) -> Vec<[f64; 4]> {
    let mut left: BTreeSet<Key> = cells.iter().copied().collect();
    let mut coords: Vec<Key> = left.iter().copied().collect();
    coords.sort_by_key(|&(x, z)| (z, x));
    let mut out = Vec::new();
    for (x, z) in coords {
        if !left.contains(&(x, z)) {
            continue;
        }
        let mut w = 1;
        while left.contains(&(x + w, z)) {
            w += 1;
        }
        let mut h = 1;
        'outer: loop {
            for i in 0..w {
                if !left.contains(&(x + i, z + h)) {
                    break 'outer;
                }
            }
            h += 1;
        }
        for j in 0..h {
            for i in 0..w {
                left.remove(&(x + i, z + j));
            }
        }
        out.push([
            r4(x as f64 * cell),
            r4(z as f64 * cell),
            r4((x + w) as f64 * cell),
            r4((z + h) as f64 * cell),
        ]);
    }
    out
}

/// `walkableTops` in tops.mjs: the patches of `tris` as rows, split into floors and higher tops, each sorted.
pub fn walkable_tops(tris: &[Tri], opts: &Opts) -> Result<Tops, Refused> {
    let mut tops = Tops::default();
    for p in floor_patches(tris, opts)? {
        let top_mm = mm(p.y);
        let rows = p.rects.iter().map(|r| {
            let (xa, xb, za, zb) = (mm(r[0]), mm(r[2]), mm(r[1]), mm(r[3]));
            Row {
                top_mm,
                lo_mm: [xa.min(xb), za.min(zb)],
                hi_mm: [xa.max(xb), za.max(zb)],
            }
        });
        let rows = rows.filter(|r| r.size_mm()[0] > 0 && r.size_mm()[1] > 0);
        if (-50..=STEP_UP_MM).contains(&top_mm) {
            tops.floors.extend(rows);
        } else if top_mm > STEP_UP_MM {
            tops.higher.extend(rows);
        }
    }
    tops.floors.sort();
    tops.higher.sort();
    capped(tops)
}

/// `tops` while it holds no more than [`MAX_ROWS`] rows, else `tops.too-large`.
pub fn capped(tops: Tops) -> Result<Tops, Refused> {
    let rows = tops.floors.len() + tops.higher.len();
    if rows > MAX_ROWS {
        return too_large(rows, MAX_ROWS, "rows");
    }
    Ok(tops)
}

/// A GLB's walkable tops, fitted to `fit` (metres; the model's own size without one).
pub fn measure(glb: &[u8], fit: Option<[f64; 3]>) -> Result<Tops, Refused> {
    walkable_tops(&model_triangles(glb, fit)?, &Opts::default())
}

/// What a measurement is kept under: the model file's SHA-256, the fit box (each side's bits, `-0` as `0`) and the
/// rule's [`VERSION`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CacheKey {
    pub model: [u8; 32],
    pub fit: Option<[u64; 3]>,
    pub version: u32,
}

impl CacheKey {
    pub fn new(glb: &[u8], fit: Option<[f64; 3]>) -> CacheKey {
        CacheKey {
            model: sha256(glb),
            fit: fit.map(|b| b.map(|v| (v + 0.0).to_bits())),
            version: VERSION,
        }
    }
}

/// Measurements by [`CacheKey`]: a model fitted to one box is measured once, and a refusal is kept as well, so a bad
/// model is not read again.
#[derive(Default)]
pub struct Cache {
    kept: BTreeMap<CacheKey, Result<Arc<Tops>, Refused>>,
}

impl Cache {
    pub fn new() -> Cache {
        Cache::default()
    }

    /// The tops of `glb` fitted to `fit`, measured now or kept from before.
    pub fn tops(&mut self, glb: &[u8], fit: Option<[f64; 3]>) -> Result<Arc<Tops>, Refused> {
        self.kept
            .entry(CacheKey::new(glb, fit))
            .or_insert_with(|| measure(glb, fit).map(Arc::new))
            .clone()
    }

    /// Keeps `answer` as the measurement under `key` (one made elsewhere: in a child process, `crate::child`), unless
    /// one is kept already; the kept answer.
    pub fn keep(
        &mut self,
        key: CacheKey,
        answer: Result<Arc<Tops>, Refused>,
    ) -> Result<Arc<Tops>, Refused> {
        self.kept.entry(key).or_insert(answer).clone()
    }

    /// A kept answer, without measuring.
    pub fn get(&self, key: &CacheKey) -> Option<&Result<Arc<Tops>, Refused>> {
        self.kept.get(key)
    }

    pub fn len(&self) -> usize {
        self.kept.len()
    }

    pub fn is_empty(&self) -> bool {
        self.kept.is_empty()
    }
}
