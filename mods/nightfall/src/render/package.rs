//! A map package (.nf2): meta.json, the floor (height.bin), the model (scene.glb) and its pictures (tex/n.dds). Everything here runs on a
//! worker thread and touches no object of the game. Vertices come out ready for the graphics card, in Unity's space (x, height, y).
use super::archive::{Archive, Entry};
use super::eye::EyeField;
use super::math::*;
use il2::math::*;
use kit::Json;
use std::io::Read;
use std::path::Path;

/// Beyond these a package is refused, or it would slow everybody in the lobby down.
const MAX_TRIANGLES: usize = 350_000;
const MAX_PARTS: usize = 120;
const MAX_BYTES: u64 = 40 << 20;
const MAX_EDGE: usize = 4096;
const MAX_GLOW_EDGE: usize = 2048;
const MAX_COLOR_PICTURES: usize = 6;
const MAX_GLOW_PICTURES: usize = 4;

type Res<T> = Result<T, String>;
fn text(e: impl ToString) -> String { e.to_string() }

/// Lit by the scene (its glow is baked), always bright, or added on top.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Lit, Bright, Glow }
pub struct Surface {
    pub kind: Kind,
    /// Glass and pictures with holes: drawn after the solid parts, from far to near.
    pub late: bool,
    /// Glass alone: the eye may come near it.
    glass: bool,
    pub picture: Option<usize>, pub glow: Option<usize>, pub glow_tint: Color, factor: Color,
}
/// Vertices as they go to the graphics card: place (3 floats), the colour if there is one (4 halves), picture (2 floats).
pub struct Shape { pub words: Vec<u32>, pub colored: bool, pub idx: Index }
pub enum Index { Short(Vec<u16>), Long(Vec<u32>) }
impl Index {
    pub fn len(&self) -> usize { match self { Index::Short(v) => v.len(), Index::Long(v) => v.len() } }
    pub fn get(&self, i: usize) -> usize { match self { Index::Short(v) => v[i].into(), Index::Long(v) => v[i] as usize } }
}
impl Shape {
    pub fn stride(&self) -> usize { if self.colored { 7 } else { 5 } }
    pub fn point(&self, i: usize) -> Vector3 { let w = &self.words[i * self.stride()..]; v3(f32::from_bits(w[0]), f32::from_bits(w[1]), f32::from_bits(w[2])) }
}
pub struct Part {
    pub shape: Shape,
    pub surface: usize,
    /// The node of a door, a moving part or the platform it hangs on, and where that node stands.
    pub group: Option<String>, pub pivot: Vector3,
    pub bounds: Cuboid,
    /// Its vertex colours differ from white somewhere.
    pub tinted: bool,
}
/// Blocks for the graphics card, still packed, or a picture for the engine's own decoder.
pub enum Picture { Blocks { w: i32, h: i32, levels: i32, wide: bool, bc7: bool, size: usize, skip: usize, entry: Entry }, File(Vec<u8>) }
#[derive(Clone, Copy)]
pub struct Light { pub at: Vector3, pub color: Color, pub radius: f32, pub flicker: f32 }
pub struct Door { pub node: String, pub at: Vector2, pub slide: Vector3 }
pub struct Motion { pub node: String, pub bob: bool, pub axis: Vector3, pub speed: f32, pub amp: f32, pub pivot: Option<Vector3> }
pub struct Room { pub indoor: bool, pub ceiling: Option<f32>, pub poly: Vec<Vector2> }
impl Room {
    pub fn holds(&self, x: f32, y: f32) -> bool {
        let p = &self.poly;
        (0..p.len()).fold(false, |c, i| { let (a, b) = (p[i], p[(i + p.len() - 1) % p.len()]); c ^ ((a.y > y) != (b.y > y) && x < (b.x - a.x) * (y - a.y) / (b.y - a.y) + a.x) })
    }
}
/// The heights of the floor in a raster; NaN where there is none.
#[derive(Default)]
pub struct Floor { pub x0: f32, pub y0: f32, pub cell: f32, pub w: usize, pub h: usize, pub at: Vec<f32> }
impl Floor {
    pub fn cell_at(&self, i: i32, j: i32) -> Option<f32> {
        if i < 0 || j < 0 || i as usize >= self.w || j as usize >= self.h { return None; }
        self.at.get(j as usize * self.w + i as usize).copied().filter(|v| !v.is_nan())
    }
    /// Between the known cells around the place; None where no floor is known.
    pub fn height(&self, x: f32, y: f32) -> Option<f32> {
        let (fx, fy) = ((x - self.x0) / self.cell, (y - self.y0) / self.cell);
        let (i, j) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - i, fy - j);
        let (mut sum, mut weight) = (0.0, 0.0);
        for (di, dj) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let Some(v) = self.cell_at(i as i32 + di, j as i32 + dj) else { continue };
            let w = (if di == 0 { 1.0 - tx } else { tx }) * (if dj == 0 { 1.0 - ty } else { ty }) + 1e-4;
            sum += v * w;
            weight += w;
        }
        (weight > 0.0).then(|| sum / weight)
    }
}
pub struct Pack {
    pub key: String, pub archive: Archive,
    pub eye: f32, pub dark: Color, pub lit: Color, pub fog: Color, pub fog_start: f32, pub fog_end: f32, pub sky: String,
    pub floor: Floor, pub rooms: Vec<Room>, pub lights: Vec<Light>, pub doors: Vec<Door>, pub motions: Vec<Motion>,
    pub surfaces: Vec<Surface>, pub parts: Vec<Part>, pub pictures: Vec<Picture>,
    pub triangles: usize, pub eyes: Option<EyeField>, pub ms: u128,
}
impl Pack { pub fn has_outdoor(&self) -> bool { self.rooms.iter().any(|r| !r.indoor) } }

/// Reads the whole package but the pictures. The file has been compared with the catalogue already.
pub fn load(key: &str, path: &Path) -> Res<Pack> {
    let start = std::time::Instant::now();
    let size = std::fs::metadata(path).map_err(text)?.len();
    if size > MAX_BYTES { return Err(format!("package is {} MB, the limit is 40 MB", size >> 20)); }
    let archive = Archive::open(path).map_err(text)?;
    let need = |name: &str| archive.read(name).map_err(text)?.ok_or_else(|| format!("{name} missing"));
    let mut p = meta(key, &Json::parse(&String::from_utf8_lossy(&need("meta.json")?))?, archive.clone())?;
    let floor = need("height.bin").unwrap_or_default();
    let cells = p.floor.w * p.floor.h;
    if cells > 0 && floor.len() >= cells * 4 { p.floor.at = floor.chunks_exact(4).take(cells).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect(); }
    model(&mut p, &need("scene.glb")?)?;
    p.eyes = EyeField::build(&p);
    p.ms = start.elapsed().as_millis();
    Ok(p)
}

fn number(j: &Json, or: f32) -> f32 { if let Json::Num(n) = j { *n as f32 } else { or } }
fn at(j: &Json, i: usize) -> f32 { j[i].num() as f32 }
fn vector(j: &Json) -> Vector3 { v3(at(j, 0), at(j, 1), at(j, 2)) }
fn color(j: &Json, or: Color) -> Color { if j.list().len() < 3 { or } else { Color::new(at(j, 0), at(j, 1), at(j, 2), number(&j[3], 1.0)) } }

fn meta(key: &str, j: &Json, archive: Archive) -> Res<Pack> {
    if !j["format"].is_null() && j["format"].int() != 2 { return Err(format!("meta.json format {}, this Nightfall reads format 2", j["format"].int())); }
    let (fog, h) = (&j["fog"], &j["height"]);
    let fog_start = number(&fog["start"], 6.0);
    Ok(Pack {
        key: key.into(), archive, eye: number(&j["eye"], 0.72),
        dark: color(&j["ambient"]["dark"], Color::rgb(0.05, 0.06, 0.09)), lit: color(&j["ambient"]["lit"], grey(0.85)),
        fog: color(&fog["color"], Color::rgb(0.02, 0.03, 0.05)), fog_start, fog_end: number(&fog["end"], 22.0).max(fog_start + 0.5), sky: j["sky"]["kind"].str().into(),
        floor: Floor { x0: number(&h["x0"], 0.0), y0: number(&h["y0"], 0.0), cell: number(&h["cell"], 0.1).max(0.01), w: h["w"].int().clamp(0, 20_000) as usize, h: h["h"].int().clamp(0, 20_000) as usize, at: Vec::new() },
        rooms: j["rooms"].list().iter().map(|r| Room { indoor: r["indoor"] != Json::Bool(false), ceiling: if let Json::Num(n) = r["ceiling"] { Some(n as f32) } else { None }, poly: r["poly"].list().iter().map(|p| v2(at(p, 0), at(p, 1))).collect() }).collect(),
        lights: j["lights"].list().iter().filter(|l| l["pos"].list().len() >= 3).map(|l| Light { at: vector(&l["pos"]), color: color(&l["color"], Color::WHITE), radius: number(&l["radius"], 4.0).max(0.2), flicker: clamp01(number(&l["flicker"], 0.0)) }).collect(),
        // the way of a door is (dx, dh, dy), which is Unity's order already, like every other vector in here
        doors: j["doors"].list().iter().filter(|d| d["game"].list().len() >= 2 && d["slide"].list().len() >= 3).map(|d| Door { node: d["node"].str().into(), at: v2(at(&d["game"], 0), at(&d["game"], 1)), slide: vector(&d["slide"]) }).collect(),
        motions: j["anims"].list().iter().filter(|a| a["node"].text().is_some()).map(|a| Motion {
            node: a["node"].str().into(), bob: a["kind"].str() == "bob", axis: if a["axis"].list().len() >= 3 { vector(&a["axis"]).normalized() } else { UP },
            speed: number(&a["speed"], 90.0), amp: number(&a["amp"], 0.1), pivot: (a["pivot"].list().len() >= 3).then(|| vector(&a["pivot"])),
        }).collect(),
        surfaces: Vec::new(), parts: Vec::new(), pictures: Vec::new(), triangles: 0, eyes: None, ms: 0,
    })
}

/// The head of a DDS file: BC1, BC3 or BC7 with its smaller sizes.
fn blocks(a: &Archive, name: &str) -> Option<Picture> {
    let entry = a.find(name)?.clone();
    let mut d = [0u8; 148];
    a.reader(&entry).ok()?.read_exact(&mut d).ok()?;
    let n = |i: usize| i32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]);
    if &d[..3] != b"DDS" { return None; }
    let (skip, wide, bc7) = match (&d[84..88], n(128)) { (b"DXT1", _) => (128, false, false), (b"DXT5", _) => (128, true, false), (b"DX10", 71 | 72) => (148, false, false), (b"DX10", 77 | 78) => (148, true, false), (b"DX10", 98 | 99) => (148, true, true), _ => return None };
    let (w, h, levels) = (n(16), n(12), n(28).max(1));
    if !(1..=MAX_EDGE as i32).contains(&w) || !(1..=MAX_EDGE as i32).contains(&h) { return None; }
    let size = (0..levels).map(|l| (((w >> l).max(1) + 3) / 4) as usize * (((h >> l).max(1) + 3) / 4) as usize * if wide { 16 } else { 8 }).sum();
    (entry.size >= skip + size).then_some(Picture::Blocks { w, h, levels, wide, bc7, size, skip, entry })
}

/// A float as 16 bits: enough for colours, also above 1.
fn half(v: f32) -> u32 {
    let b = v.to_bits();
    let (sign, e, m) = (b >> 16 & 0x8000, (b >> 23 & 0xff) as i32 - 112, b & 0x7f_ffff);
    if e <= 0 { return if e < -10 { sign } else { let m = m | 0x80_0000; let s = 14 - e; sign | ((m + (1 << (s - 1))) >> s) }; }
    if e >= 31 { return sign | 0x7bff; }
    (sign | (e as u32) << 10 | m >> 13) + (m >> 12 & 1)
}

pub fn halves(c: Color) -> [u32; 2] { [half(c.r) | half(c.g) << 16, half(c.b) | half(c.a) << 16] }

/// glTF 2.0: triangles with place, picture and colour, their nodes and surfaces. The third axis is turned round (glTF looks the other way),
/// so every triangle is too.
struct Gltf<'a> { j: Json, bin: &'a [u8] }
impl Gltf<'_> {
    fn view(&self, i: &Json) -> (&Json, usize) { let v = &self.j["bufferViews"][i.int() as usize]; (v, v["byteOffset"].int() as usize) }
    /// Every element of an accessor: `n` numbers each.
    fn numbers(&self, i: &Json, n: usize) -> Res<Vec<f32>> {
        let a = &self.j["accessors"][i.int() as usize];
        let (v, from) = self.view(&a["bufferView"]);
        let (count, from, kind) = (a["count"].int() as usize, from + a["byteOffset"].int() as usize, a["componentType"].int());
        let size = match kind { 5126 | 5125 => 4, 5123 | 5122 => 2, _ => 1 };
        let stride = if v["byteStride"].is_null() { size * n } else { v["byteStride"].int() as usize };
        if count > 0 && from + (count - 1) * stride + size * n > self.bin.len() { return Err("scene.glb is cut short".into()); }
        let get = |q: usize| { let b = &self.bin[q..]; match kind {
            5126 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]), 5123 => u16::from_le_bytes([b[0], b[1]]) as f32 / 65535.0, 5121 => b[0] as f32 / 255.0,
            5122 => (i16::from_le_bytes([b[0], b[1]]) as f32 / 32767.0).max(-1.0), 5120 => (b[0] as i8 as f32 / 127.0).max(-1.0), _ => 0.0,
        } };
        Ok((0..count).flat_map(|k| (0..n).map(move |c| from + k * stride + c * size)).map(get).collect())
    }
    fn indices(&self, i: &Json) -> Res<Vec<u32>> {
        let a = &self.j["accessors"][i.int() as usize];
        let (count, from) = (a["count"].int() as usize, self.view(&a["bufferView"]).1 + a["byteOffset"].int() as usize);
        let size = match a["componentType"].int() { 5125 => 4, 5123 => 2, _ => 1 };
        let b = self.bin.get(from..from + count * size).ok_or("scene.glb is cut short")?;
        Ok(match size { 4 => b.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect(), 2 => b.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]]).into()).collect(), _ => b.iter().map(|b| *b as u32).collect() })
    }
}

fn model(pack: &mut Pack, glb: &[u8]) -> Res<()> {
    let n = |i: usize| glb.get(i..i + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    if n(0) != 0x46546C67 { return Err("scene.glb is not a GLB file".into()); }
    let json = glb.get(20..20 + n(12)).ok_or("scene.glb is cut short")?;
    let g = Gltf { j: Json::parse(core::str::from_utf8(json).map_err(text)?)?, bin: glb.get(28 + n(12)..).unwrap_or(&[]) };
    let j = &g.j;

    let pictures = j["images"].list();
    if pictures.len() > MAX_COLOR_PICTURES + MAX_GLOW_PICTURES { return Err(format!("{} textures, the limit is {MAX_COLOR_PICTURES} colour + {MAX_GLOW_PICTURES} glow", pictures.len())); }
    for (i, im) in pictures.iter().enumerate() {
        pack.pictures.push(match blocks(&pack.archive, &format!("tex/{i}.dds")) {
            Some(b) => b,
            None if !im["bufferView"].is_null() => { let (v, from) = g.view(&im["bufferView"]); Picture::File(g.bin.get(from..from + v["byteLength"].int() as usize).ok_or("scene.glb is cut short")?.to_vec()) }
            None => return Err("only embedded images are supported".into()),
        });
    }
    let source = |t: &Json| if t["index"].is_null() { None } else { Some(j["textures"][t["index"].int() as usize]["source"].int() as usize).filter(|i| *i < pictures.len()) };
    for m in j["materials"].list() {
        let name = m["name"].str().to_lowercase();
        let (kind, mode, base) = (if name.starts_with("self_") { Kind::Bright } else if name.starts_with("add_") { Kind::Glow } else { Kind::Lit }, m["alphaMode"].str(), &m["pbrMetallicRoughness"]);
        let glow = if kind == Kind::Lit { source(&m["emissiveTexture"]) } else { None };
        pack.surfaces.push(Surface {
            kind, late: kind == Kind::Glow || matches!(mode, "MASK" | "BLEND"), glass: kind == Kind::Glow || mode == "BLEND",
            picture: source(&base["baseColorTexture"]), glow, glow_tint: if glow.is_some() { color(&m["emissiveFactor"], Color::WHITE) } else { Color::WHITE }, factor: color(&base["baseColorFactor"], Color::WHITE),
        });
    }
    if pack.surfaces.is_empty() { pack.surfaces.push(Surface { kind: Kind::Lit, late: false, glass: false, picture: None, glow: None, glow_tint: Color::WHITE, factor: Color::WHITE }); }
    let count = |f: fn(&Surface) -> Option<usize>| { let mut l: Vec<_> = pack.surfaces.iter().filter_map(f).collect(); l.sort(); l.dedup(); l };
    if count(|s| s.picture).len() > MAX_COLOR_PICTURES { return Err(format!("more than {MAX_COLOR_PICTURES} colour textures")); }
    let glows = count(|s| s.glow);
    if glows.len() > MAX_GLOW_PICTURES { return Err(format!("more than {MAX_GLOW_PICTURES} glow textures")); }
    if glows.iter().any(|i| matches!(pack.pictures[*i], Picture::Blocks { w, h, .. } if w.max(h) as usize > MAX_GLOW_EDGE)) { return Err(format!("a glow texture is larger than {MAX_GLOW_EDGE}")); }

    let nodes = j["nodes"].list();
    let mut parent = vec![usize::MAX; nodes.len()];
    for (i, n) in nodes.iter().enumerate() { for c in n["children"].list() { if let Some(p) = parent.get_mut(c.int() as usize) { *p = i; } } }
    // the node itself and everything it hangs on
    let up = |i: usize| std::iter::successors(Some(i), |k| Some(parent[*k]).filter(|p| *p < nodes.len())).take(nodes.len());
    let world = |i: usize| up(i).map(|k| local(&nodes[k])).reduce(|m, p| p * m).unwrap_or(Mat::ONE);
    for (i, node) in nodes.iter().enumerate().filter(|(_, n)| !n["mesh"].is_null()) {
        let to = world(i);
        let group = up(i).find(|k| ["door_", "spin_", "bob_", "ride_"].iter().any(|p| nodes[*k]["name"].str().starts_with(p)));
        let pivot = group.map_or(Vector3::ZERO, |k| { let p = world(k).0[3]; v3(p[0], p[1], -p[2]) });
        for p in j["meshes"][node["mesh"].int() as usize]["primitives"].list().iter().filter(|p| p["mode"].is_null() || p["mode"].int() == 4) {
            let a = &p["attributes"];
            let surface = Some(p["material"].int() as usize).filter(|s| *s < pack.surfaces.len()).unwrap_or(0);
            let s = &pack.surfaces[surface];
            let places = g.numbers(&a["POSITION"], 3)?;
            let points = places.len() / 3;
            let uv = if a["TEXCOORD_0"].is_null() { vec![0.0; points * 2] } else { g.numbers(&a["TEXCOORD_0"], 2)? };
            let (colors, n) = if a["COLOR_0"].is_null() { (Vec::new(), 4) } else { let n = if j["accessors"][a["COLOR_0"].int() as usize]["type"].str() == "VEC3" { 3 } else { 4 }; (g.numbers(&a["COLOR_0"], n)?, n) };
            if uv.len() < points * 2 || !colors.is_empty() && colors.len() < points * n { return Err("scene.glb is damaged".into()); }
            // rows of a DDS picture start at the top, those of a decoded one at the bottom
            let turn = !matches!(s.picture.map(|i| &pack.pictures[i]), Some(Picture::Blocks { .. }));
            let f = s.factor;
            let mut tinted = f.r < 0.999 || f.g < 0.999 || f.b < 0.999 || f.a < 0.999;
            let colored = tinted || !colors.is_empty();
            let (mut min, mut max) = (all(f32::MAX), all(f32::MIN));
            let mut words = Vec::with_capacity(points * if colored { 7 } else { 5 });
            for k in 0..points {
                let w = to.point(v3(places[k * 3], places[k * 3 + 1], places[k * 3 + 2]));
                let w = v3(w.x, w.y, -w.z);
                (min, max) = (low(min, w), high(max, w));
                words.extend([w.x, w.y, w.z].map(f32::to_bits));
                if colored {
                    let c = |i: usize| if colors.is_empty() || i >= n { 1.0 } else { colors[k * n + i] };
                    let c = Color::new(c(0) * f.r, c(1) * f.g, c(2) * f.b, c(3) * f.a);
                    tinted |= c.r < 0.995 || c.g < 0.995 || c.b < 0.995;
                    words.extend(halves(c));
                }
                let v = uv[k * 2 + 1];
                words.extend([uv[k * 2], if turn { 1.0 - v } else { v }].map(f32::to_bits));
            }
            let mut idx = if p["indices"].is_null() { (0..points as u32).collect() } else { g.indices(&p["indices"])? };
            idx.truncate(idx.len() / 3 * 3);
            if idx.iter().any(|i| *i as usize >= points) { return Err("scene.glb is damaged".into()); }
            idx.chunks_exact_mut(3).for_each(|t| t.swap(1, 2));
            pack.triangles += idx.len() / 3;
            let idx = if points <= 65535 { Index::Short(idx.into_iter().map(|i| i as u16).collect()) } else { Index::Long(idx) };
            pack.parts.push(Part { shape: Shape { words, colored, idx }, surface, group: group.map(|k| nodes[k]["name"].str().into()), pivot, bounds: Cuboid::between(min, max), tinted });
        }
    }
    if pack.triangles > MAX_TRIANGLES { return Err(format!("{} triangles, the limit is {MAX_TRIANGLES}", pack.triangles)); }
    if pack.parts.len() > MAX_PARTS { return Err(format!("{} primitives, the limit is {MAX_PARTS}", pack.parts.len())); }
    Ok(())
}
fn local(n: &Json) -> Mat {
    if n["matrix"].list().len() == 16 { return Mat(core::array::from_fn(|c| core::array::from_fn(|r| at(&n["matrix"], c * 4 + r)))); }
    let or = |k: &str, d: Vector3| if n[k].is_null() { d } else { vector(&n[k]) };
    let q = &n["rotation"];
    Mat::trs(or("translation", Vector3::ZERO), if q.is_null() { Quaternion::IDENTITY } else { quat(at(q, 0), at(q, 1), at(q, 2), at(q, 3)) }, or("scale", Vector3::ONE))
}
/// May the eye not come near this part? Walls and furniture; no glass, no light, nothing that moves.
pub fn stands_in_the_way(p: &Pack, part: &Part) -> bool { part.group.is_none() && !p.surfaces[part.surface].glass }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn halves() {
        assert_eq!([0.0, 1.0, 0.5, 1.0885, -2.0, 1e-9, 1e9].map(half), [0, 0x3c00, 0x3800, 0x3c5b, 0xc000, 0, 0x7bff]);
        assert_eq!(half(6.1e-5 / 2.0), 0x0200);
    }
    #[test]
    fn floor() {
        let f = Floor { x0: 0.0, y0: 0.0, cell: 1.0, w: 2, h: 2, at: vec![0.0, 1.0, f32::NAN, 1.0] };
        assert!((f.height(0.5, 0.0).unwrap() - 0.5).abs() < 1e-3 && (f.height(0.0, 0.9).unwrap()).abs() < 2e-3 && f.height(5.0, 5.0).is_none());
    }
    #[test]
    fn rooms() { let r = Room { indoor: true, ceiling: None, poly: vec![v2(0.0, 0.0), v2(4.0, 0.0), v2(4.0, 2.0), v2(0.0, 2.0)] }; assert!(r.holds(1.0, 1.0) && !r.holds(5.0, 1.0) && !r.holds(1.0, 3.0)); }
    /// With NIGHTFALL_MODELS_DIR set: every package in there.
    #[test]
    fn packages() {
        let Ok(dir) = std::env::var("NIGHTFALL_MODELS_DIR") else { return };
        for f in std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "nf2")) {
            let p = load("x", &f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
            assert!(p.parts.iter().all(|p| p.bounds.min().x.is_finite()) && p.pictures.iter().all(|p| matches!(p, Picture::Blocks { .. })) && p.surfaces.iter().any(|s| s.glow.is_some()));
            let e = p.eyes.as_ref().unwrap();
            println!("{}: {} triangles, {} parts, {} pictures, {} lights, {} doors, eye field {}x{} with {} taken, {} ms", f.file_stem().unwrap().to_string_lossy(), p.triangles, p.parts.len(), p.pictures.len(), p.lights.len(), p.doors.len(), e.w, e.h, e.taken, p.ms);
        }
    }
}
