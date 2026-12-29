//! The way to the graphics card: meshes out of one block of memory, the materials (the game's shaders in different states), textures, and
//! the list of draws of one frame. Plain calls into the engine, nothing on the heap of the game.
use super::math::*;
use super::package::{halves, Index};
use game::*;
use il2::icall;
use il2::prelude::*;

icall! { fn set_layout(m: Mesh, vertices: i32, attributes: *const Attribute, count: i32) = "UnityEngine.Mesh::SetVertexBufferParamsFromPtr" }
icall! { fn put_vertices(m: Mesh, stream: i32, data: *const u8, from: i32, to: i32, count: i32, size: i32, flags: i32) = "UnityEngine.Mesh::InternalSetVertexBufferData" }
icall! { fn set_index_layout(m: Mesh, count: i32, format: i32) = "UnityEngine.Mesh::SetIndexBufferParams" }
icall! { fn put_indices(m: Mesh, data: *const u8, from: i32, to: i32, count: i32, size: i32, flags: i32) = "UnityEngine.Mesh::InternalSetIndexBufferData" }
icall! { fn put_part(m: Mesh, i: i32, part: *mut SubMesh, flags: i32) = "UnityEngine.Mesh::SetSubMesh_Injected" }
icall! { fn put_bounds(m: Mesh, b: *mut Bounds) = "UnityEngine.Mesh::set_bounds_Injected" }
icall! { fn upload(m: Mesh, forget: bool) = "UnityEngine.Mesh::UploadMeshDataImpl" }
icall! { pub fn pixels(t: Texture2D, frame: i32) -> *mut u8 = "UnityEngine.Texture2D::GetWritableImageData" }
icall! { fn draw_mesh(cb: CommandBuffer, m: Mesh, at: *const Mat, material: Material, part: i32, pass: i32, values: MaterialPropertyBlock) = "UnityEngine.Rendering.CommandBuffer::Internal_DrawMesh_Injected" }
icall! { fn put_camera(cb: CommandBuffer, view: *const Mat, projection: *const Mat) = "UnityEngine.Rendering.CommandBuffer::SetViewProjectionMatrices_Injected" }
icall! { fn put_color(b: MaterialPropertyBlock, id: i32, c: *const Color) = "UnityEngine.MaterialPropertyBlock::SetColorImpl_Injected" }
icall! { fn put_texture(b: MaterialPropertyBlock, id: i32, t: Texture) = "UnityEngine.MaterialPropertyBlock::SetTextureImpl" }

#[repr(C)]
struct Attribute { what: i32, format: i32, numbers: i32, stream: i32 }
#[repr(C)]
struct SubMesh { bounds: Bounds, topology: i32, index_start: i32, index_count: i32, base: i32, first: i32, vertices: i32 }
/// The data is right as it is: no checks, no bounds worked out.
const AS_IT_IS: i32 = 15;
const PLACE: Attribute = Attribute { what: 0, format: 0, numbers: 3, stream: 0 };
const COLOR: Attribute = Attribute { what: 3, format: 1, numbers: 4, stream: 0 };
const PICTURE: Attribute = Attribute { what: 4, format: 0, numbers: 2, stream: 0 };

pub fn destroy(o: impl Is<UObject>) { let o = o.up(); if o.alive() { UObject::Destroy(o); } }

/// A mesh from finished vertices: place, colour (4 halves), picture. It lives until it is destroyed; no copy stays in the process.
pub fn mesh(name: &str, words: &[u32], color: bool, picture: bool, idx: &Index, b: Cuboid) -> Gc<Mesh> { let m = build(name, words, color, picture, idx, b); upload(*m, true); m }
fn build(name: &str, words: &[u32], color: bool, picture: bool, idx: &Index, b: Cuboid) -> Gc<Mesh> {
    let layout: &[Attribute] = match (color, picture) { (true, true) => &[PLACE, COLOR, PICTURE], (true, false) => &[PLACE, COLOR], (false, true) => &[PLACE, PICTURE], _ => &[PLACE] };
    let stride = 3 + 2 * (layout.len() - 1);
    let n = (words.len() / stride) as i32;
    let m = Mesh::new();
    let kept = Gc::new(m);
    keep(m);
    m.set_name(name);
    set_layout(m, n, layout.as_ptr(), layout.len() as i32);
    put_vertices(m, 0, words.as_ptr() as _, 0, 0, n, stride as i32 * 4, AS_IT_IS);
    let count = idx.len() as i32;
    let (data, long) = match idx { Index::Short(v) => (v.as_ptr() as *const u8, false), Index::Long(v) => (v.as_ptr() as _, true) };
    set_index_layout(m, count, long as i32);
    put_indices(m, data, 0, 0, count, if long { 4 } else { 2 }, AS_IT_IS);
    let mut bounds = Bounds { center: b.c, extents: b.e };
    put_part(m, 0, &mut SubMesh { bounds, topology: 0, index_start: 0, index_count: count, base: 0, first: 0, vertices: n }, AS_IT_IS);
    put_bounds(m, &mut bounds);
    kept
}

/// Coloured triangles while they are put together.
#[derive(Default)]
pub struct Paint { pub at: Vec<Vector3>, pub color: Vec<Color>, pub idx: Vec<u32> }
impl Paint {
    pub fn len(&self) -> u32 { self.at.len() as u32 }
    pub fn point(&mut self, at: Vector3, c: Color) { self.at.push(at); self.color.push(c); }
    /// Two triangles a b c, a c d, counted from `from`.
    pub fn quad(&mut self, from: u32, [a, b, c, d]: [u32; 4]) { self.idx.extend([a, b, c, a, c, d].map(|i| from + i)); }
    /// Ready for the card; this and all before it runs on any thread.
    pub fn done(self) -> Painted {
        let words = self.at.iter().zip(&self.color).flat_map(|(p, c)| { let h = halves(*c); [p.x.to_bits(), p.y.to_bits(), p.z.to_bits(), h[0], h[1]] }).collect();
        Painted { words, idx: if self.at.len() <= 65535 { Index::Short(self.idx.iter().map(|i| *i as u16).collect()) } else { Index::Long(self.idx) } }
    }
    pub fn mesh(self, name: &str) -> Gc<Mesh> { self.done().mesh(name) }
}
pub struct Painted { words: Vec<u32>, idx: Index }
const EVERYWHERE: Cuboid = Cuboid { c: Vector3::ZERO, e: v3(1000.0, 1000.0, 1000.0) };
impl Painted {
    /// The same shape several times, each with a size and a colour of its own.
    pub fn copies(one: &Paint, each: &[(f32, Color)]) -> Painted {
        let n = one.at.len();
        let mut words = Vec::with_capacity(n * each.len() * 5);
        for (r, c) in each { let h = halves(*c); words.extend(one.at.iter().flat_map(|p| [(p.x * r).to_bits(), (p.y * r).to_bits(), (p.z * r).to_bits(), h[0], h[1]])); }
        let mut idx = Vec::with_capacity(one.idx.len() * each.len());
        for k in 0..each.len() { idx.extend(one.idx.iter().map(|i| (k * n) as u16 + *i as u16)); }
        debug_assert!(n * each.len() <= 65535);
        Painted { words, idx: Index::Short(idx) }
    }
    pub fn mesh(&self, name: &str) -> Gc<Mesh> { mesh(name, &self.words, true, false, &self.idx, EVERYWHERE) }
    /// One whose points can be moved later, which takes a copy in the process.
    pub fn movable(&self, name: &str) -> Gc<Mesh> { let m = build(name, &self.words, true, false, &self.idx, EVERYWHERE); upload(*m, false); m }
    /// Its points into a `movable` mesh made of as many. The triangles stay.
    pub fn move_points(&self, m: Mesh) { put_vertices(m, 0, self.words.as_ptr() as _, 0, 0, self.words.len() as i32 / 5, 20, AS_IT_IS); upload(m, false); }
}
/// A white rectangle with a whole picture on it.
pub fn sheet(name: &str, from: Vector3, to: Vector3) -> Gc<Mesh> {
    let one = halves(Color::WHITE);
    let words: Vec<u32> = [(from.x, from.y, 0.0, 0.0), (to.x, from.y, 1.0, 0.0), (to.x, to.y, 1.0, 1.0), (from.x, to.y, 0.0, 1.0)].iter().flat_map(|(x, y, u, v)| [x.to_bits(), y.to_bits(), from.z.to_bits(), one[0], one[1], f32::to_bits(*u), f32::to_bits(*v)]).collect();
    mesh(name, &words, true, true, &Index::Short(vec![0, 2, 1, 0, 3, 2]), Cuboid { c: Vector3::ZERO, e: all(1000.0) })
}
/// A picture worked out point by point, (0, 0) to (1, 1) from below left.
pub fn painted(w: usize, h: usize, f: impl Fn(f32, f32) -> Color) -> Gc<Texture2D> {
    let t = Texture2D::new_Int32_Int32_TextureFormat_Boolean(w as i32, h as i32, TextureFormat::RGBA32, true);
    let kept = Gc::new(t);
    keep(t);
    t.set_wrapMode(TextureWrapMode::Clamp);
    t.set_filterMode(FilterMode::Trilinear);
    let to = pixels(t, 0) as *mut Color32;
    if !to.is_null() { for y in 0..h { for x in 0..w { unsafe { to.add(y * w + x).write(f((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32).into()) } } } }
    t.Apply_Boolean_Boolean(true, true);
    kept
}

/// There is no Unity editor behind this mod, so it has no shaders of its own. Three of the game's do: vertex colour with every state
/// open to be set (light, fog, sky, hand), a picture alone (the solid world), a picture times colour, blended (figures, glass, glows).
/// The states of the first:
#[derive(Clone, Copy)]
pub enum Look { /// Depth only
    Depth, /// Darkens everything by its alpha
    Dark, /// The same for what lies in front of it (a shell of light)
    Shell, /// The far half of a lamp's shell, and the near one
    LampFar, LampNear, /// Vertex colours over the solid part just drawn
    Tint, /// Times a colour
    Times, Fog, Sky, /// The hand
    Solid, /// The same without back sides
    Shape, Over }
/// Source, destination, writes depth, depth test, sides left out
const STATES: [[i32; 5]; 12] = [[0, 1, 1, 4, 2], [0, 10, 0, 8, 0], [0, 10, 0, 7, 0], [0, 10, 0, 7, 2], [0, 10, 0, 7, 1], [2, 0, 0, 3, 0], [2, 0, 0, 8, 0], [1, 10, 0, 4, 0], [1, 0, 0, 4, 0], [1, 0, 1, 4, 0], [1, 0, 1, 4, 2], [5, 10, 0, 8, 0]];

/// The shaders and the materials with a fixed state.
#[derive(Default)]
pub struct Looks { colored: Gc<Shader>, sprite: Gc<Shader>, solid: Gc<Shader>, by_state: [Gc<Material>; 12], plain: Gc<Material> }
impl Looks {
    /// False when the game does not have what it takes. The game throws unused assets away between rounds, so a shader is held, and
    /// looked up again should one be gone.
    pub fn ready(&mut self) -> bool {
        for (s, name) in [(&mut self.colored, "Hidden/Internal-Colored"), (&mut self.sprite, "Sprites/Default"), (&mut self.solid, "Unlit/Texture")] {
            if s.alive() { continue; }
            let found = Shader::Find(name);
            if !found.alive() || !found.isSupported() { il2::error!("shader {name} is missing"); return false; }
            found.set_hideFlags(HideFlags(found.hideFlags().0 | HideFlags::DontUnloadUnusedAsset.0));
            *s = Gc::new(found);
        }
        for (m, state) in self.by_state.iter_mut().zip(STATES) {
            if m.alive() { continue; }
            *m = material(*self.colored);
            for (name, v) in ["_SrcBlend", "_DstBlend", "_ZWrite", "_ZTest", "_Cull"].into_iter().zip(state) { m.SetInt(name, v); }
            m.SetColor("_Color", Color::WHITE);
        }
        if !self.plain.alive() { self.plain = self.picture(Texture2D::whiteTexture().up()); }
        true
    }
    pub fn get(&self, l: Look) -> Material { *self.by_state[l as usize] }
    /// A picture times colour; the draw brings the picture.
    pub fn figure(&self) -> Material { *self.plain }
    /// A picture times colour, blended.
    pub fn picture(&self, t: Texture) -> Gc<Material> {
        let m = material(*self.sprite);
        m.set_mainTexture(if t.alive() { t } else { Texture2D::whiteTexture().up() });
        m.SetColor("_Color", Color::WHITE);
        m.SetColor("_RendererColor", Color::WHITE);
        m
    }
    /// A picture as it is, solid.
    pub fn solid(&self, t: Texture) -> Gc<Material> { let m = material(*self.solid); m.set_mainTexture(if t.alive() { t } else { Texture2D::whiteTexture().up() }); m }
}
fn material(s: Shader) -> Gc<Material> { let m = Gc::new(Material::new(s)); keep(*m); m }

/// The draws of a frame. The engine copies the values with every draw, so one block per kind is enough.
#[derive(Default)]
pub struct Draws { cb: Gc<CommandBuffer>, tint: Gc<MaterialPropertyBlock>, sprite: Gc<MaterialPropertyBlock>, picture: Gc<MaterialPropertyBlock>, ids: [i32; 3], pub count: u32 }
impl Draws {
    pub fn begin(&mut self) {
        self.count = 0;
        if !self.cb.is_null() { return self.cb.Clear(); }
        self.cb = Gc::new(CommandBuffer::new());
        self.cb.set_name("Nightfall");
        self.ids = ["_Color", "_MainTex", "_RendererColor"].map(Shader::PropertyToID);
        for b in [&mut self.tint, &mut self.sprite, &mut self.picture] { *b = Gc::new(MaterialPropertyBlock::new()); }
        for b in [&self.sprite, &self.picture] { put_color(**b, self.ids[2], &Color::WHITE); }
    }
    pub fn run(&self) { Graphics::ExecuteCommandBuffer(*self.cb); }
    pub fn target(&self, t: RenderTexture) {
        self.cb.SetRenderTarget(RenderTargetIdentifier { m_Type: BuiltinRenderTextureType::BindableTexture, m_NameID: -1, m_InstanceID: t.GetInstanceID(), m_BufferPointer: 0, m_MipLevel: 0, m_CubeFace: CubemapFace::Unknown, m_DepthSlice: 0 });
    }
    pub fn clear(&self, depth: bool, color: Option<Color>) { self.cb.ClearRenderTarget(depth, color.is_some(), color.unwrap_or(Color::CLEAR)); }
    pub fn camera(&self, view: &Mat, projection: &Mat) { put_camera(*self.cb, view, projection); }
    fn draw(&mut self, m: Mesh, at: &Mat, look: Material, values: MaterialPropertyBlock) { draw_mesh(*self.cb, m, at, look, 0, 0, values); self.count += 1; }
    pub fn mesh(&mut self, m: Mesh, at: &Mat, look: Material) { self.draw(m, at, look, MaterialPropertyBlock::NULL); }
    pub fn tinted(&mut self, m: Mesh, at: &Mat, look: Material, c: Color) { put_color(*self.tint, self.ids[0], &c); self.draw(m, at, look, *self.tint); }
    pub fn sprite(&mut self, m: Mesh, at: &Mat, look: Material, c: Color) { put_color(*self.sprite, self.ids[0], &c); self.draw(m, at, look, *self.sprite); }
    pub fn textured(&mut self, m: Mesh, at: &Mat, look: Material, t: Texture, c: Color) {
        put_color(*self.picture, self.ids[0], &c);
        put_texture(*self.picture, self.ids[1], if t.alive() { t } else { Texture2D::whiteTexture().up() });
        self.draw(m, at, look, *self.picture);
    }
}
