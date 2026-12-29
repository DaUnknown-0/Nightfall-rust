//! The package of the current map on the graphics card. `Prepared` tasks read it on a worker and put it up in small pieces, one picture
//! or a few meshes per frame, so the game does not stand still. After that everything is at rest but the doors (tied to the game's own
//! by distance) and the parts that turn, bob or ride; those only change the matrix they are drawn with.
use super::gpu::*;
use super::light::{self, Shells};
use super::math::*;
use super::package::*;
use super::shapes;
use game::*;
use il2::prelude::*;
use il2::task;
use std::io::Read;
use std::path::PathBuf;
use std::rc::Rc;

pub struct Drawn {
    pub mesh: Gc<Mesh>, pub surface: usize, pub tinted: bool,
    door: Option<usize>, motion: Option<usize>, ride: bool, pivot: Vector3,
    /// Widened by the way of its door or motion
    pub bounds: Cuboid,
}
/// Its materials, made once; empty where the part never uses them.
pub struct Look3 { pub kind: Kind, pub late: bool, pub solid: Gc<Material>, pub sprite: Gc<Material>, pub glow: Gc<Material>, pub glow_tint: Color }
pub struct Blade {
    door: Door,
    /// The door of the game it follows: one of ShipStatus.AllDoors, or one the game moves by itself (decontamination).
    game: Gc<SomeKindaDoor>, openable: Gc<OpenableDoor>, solid: Gc<Collider2D>,
    stand_in: bool, open: Cell<f32>,
}
impl Blade {
    /// A door in an unknown state counts as open.
    fn is_open(&self) -> bool { if !self.game.alive() { true } else if self.openable.alive() { self.openable.IsOpen() } else if self.solid.alive() { !self.solid.enabled() } else { true } }
}
/// A light that brightens what is around it on screen. Who can be seen is not decided here (`light::lamps_at`).
pub struct Lamp { pub at: Vector3, pub radius: f32, pub strength: f32, pub flicker: f32, seen: Cell<(bool, f32, Vector2)> }
impl Lamp {
    pub fn new(at: Vector3, radius: f32, strength: f32, flicker: f32) -> Lamp { Lamp { at, radius, strength, flicker, seen: Cell::new((false, -99.0, Vector2::ZERO)) } }
    /// The same lamp a little further on: what was found about the walls still counts for its moment.
    pub fn moved(&self, at: Vector3, radius: f32) -> Lamp { Lamp { at, radius, strength: self.strength, flicker: self.flicker, seen: self.seen.clone() } }
    /// Can the eye see it past the walls? Kept for a fifth of a second. A lamp in the next room must not light this side of the wall.
    pub fn seen(&self, eye: Vector2, now: f32) -> bool {
        let (seen, at, from) = self.seen.get();
        if now - at < 0.2 && now >= at && (from - eye).sqr_magnitude() < 0.09 { return seen; }
        let lamp = flat(self.at);
        let way = eye - lamp;
        let len = way.magnitude();
        // lamps hang on walls: a point a little into the room counts too
        let seen = !light::blocked(eye, lamp) || len > 0.5 && !light::blocked(eye, lamp + way * (0.4 / len));
        self.seen.set((seen, now, eye));
        seen
    }
}

pub struct World {
    pub pack: Pack, pub parts: Vec<Drawn>, pub looks: Vec<Look3>, pub blades: Vec<Blade>, pub lamps: Vec<Lamp>,
    pub shells: RefCell<Shells>, pub sky: Gc<Mesh>, pub night: Gc<Mesh>, textures: Vec<Gc<Texture2D>>, ride: Cell<Vector3>,
}
impl Drop for World {
    fn drop(&mut self) {
        for p in &self.parts { destroy(*p.mesh); }
        for l in &self.looks { for m in [&l.solid, &l.sprite, &l.glow] { destroy(**m); } }
        for t in &self.textures { destroy(**t); }
        for m in [&self.sky, &self.night] { destroy(**m); }
        self.shells.borrow_mut().release();
    }
}
impl World {
    pub fn ground(&self, p: Vector2) -> Option<f32> { self.pack.floor.height(p.x, p.y) }
    /// Under the open sky?
    pub fn outdoor(&self, p: Vector2) -> bool { self.pack.rooms.iter().any(|r| !r.indoor && r.holds(p.x, p.y)) }
    /// `ride`: how far the moving platform is from where the package has it.
    pub fn tick(&self, dt: f32, ride: Vector3) {
        for b in &self.blades { let to = if b.is_open() { 1.0 } else { 0.0 }; let o = b.open.get(); if o != to { b.open.set(o + (to - o).clamp(-dt * 2.6, dt * 2.6)); } }
        self.ride.set(ride);
    }
    /// Where a part is this frame.
    pub fn place(&self, p: &Drawn, time: f32) -> Mat {
        let mut m = Mat::ONE;
        if p.ride { m = Mat::moved(self.ride.get()); }
        if let Some(b) = p.door.map(|i| &self.blades[i]) { let t = b.open.get(); m = Mat::moved(b.door.slide * (t * t * (3.0 - 2.0 * t))); }
        if let Some(a) = p.motion.map(|i| &self.pack.motions[i]) {
            m = if a.bob { Mat::moved(a.axis * (a.amp * (time * a.speed).to_radians().sin())) * m } else {
                let c = a.pivot.unwrap_or(p.pivot);
                Mat::trs(c, angle_axis(time * a.speed % 360.0, a.axis), Vector3::ONE) * Mat::moved(-c) * m
            };
        }
        m
    }
}

// ------------------------------------------------------------------------------------------------------------------ loading

#[derive(Default)]
struct State { world: Option<Rc<World>>, wanted: Option<String>, busy: bool, retry_at: f32 }
static STATE: MainCell<RefCell<State>> = MainCell::new(RefCell::new(State { world: None, wanted: None, busy: false, retry_at: 0.0 }));
pub fn current() -> Option<Rc<World>> { STATE.borrow().world.clone() }
pub fn ready() -> bool { STATE.borrow().world.is_some() }
/// Gives everything back; the next `prepare` starts anew.
pub fn reset() { let old = { let mut s = STATE.borrow_mut(); s.wanted = None; s.retry_at = 0.0; s.world.take() }; drop(old); }

/// Sees to it that the package of this map gets on the card. `file`: where it is, None while there is none.
pub fn prepare(key: Option<&str>, file: impl FnOnce() -> Option<PathBuf>) {
    let now = engine::real_time();
    if STATE.borrow().wanted.as_deref() != key {
        if STATE.borrow().world.as_ref().is_some_and(|w| Some(w.pack.key.as_str()) != key) { reset(); }
        STATE.borrow_mut().wanted = key.map(Into::into);
    }
    let Some(key) = key else { return };
    if { let s = STATE.borrow(); s.busy || s.world.is_some() || now < s.retry_at } { return; }
    let Some(path) = file() else { STATE.borrow_mut().retry_at = now + 5.0; return };
    STATE.borrow_mut().busy = true;
    let key = key.to_string();
    task::spawn(async move {
        let r = build(&key, path).await;
        let mut s = STATE.borrow_mut();
        s.busy = false;
        match r {
            Ok(w) if s.wanted.as_deref() == Some(&key) => s.world = w.map(Rc::new),
            // the map was left in the meantime
            Ok(w) => { drop(s); drop(w); }
            Err(e) => { s.retry_at = engine::real_time() + 30.0; warning!("package '{key}' cannot be used: {e}"); }
        }
    });
}
fn left(key: &str) -> bool { STATE.borrow().wanted.as_deref() != Some(key) }

/// None when the map was left while it was being read.
async fn build(key: &str, path: PathBuf) -> Result<Option<World>, String> {
    let k = key.to_string();
    let (pack, painted, sky, night) = kit::work(move || load(&k, &path).map(|p| { let sky = shapes::sky(&p.sky).map(Paint::done); (p, light::shells(), sky, shapes::sky("night").unwrap().done()) })).await??;
    if left(key) { return Ok(None); }
    let start = engine::real_time();
    let mut w = World { shells: RefCell::new(Shells::new(&painted)), sky: sky.map(|s| s.mesh("nf_sky")).unwrap_or_default(), night: night.mesh("nf_sky"), pack, parts: Vec::new(), looks: Vec::new(), blades: Vec::new(), lamps: Vec::new(), textures: Vec::new(), ride: Cell::default() };
    drop(painted);
    for i in 0..w.pack.pictures.len() {
        task::next_frame().await;
        let t = texture(&mut w, i).await?;
        w.textures.push(t);
        if left(key) { return Ok(None); }
    }
    let shaders = crate::render::looks(|l| l.ready().then(|| {
        let picture = |i: Option<usize>| i.map_or(Texture::NULL, |i| w.textures[i].up());
        w.pack.surfaces.iter().map(|s| Look3 {
            kind: s.kind, late: s.late, glow_tint: s.glow_tint, solid: if s.late { Gc::default() } else { l.solid(picture(s.picture)) },
            sprite: if s.late { l.picture(picture(s.picture)) } else { Gc::default() }, glow: if s.glow.is_some() { l.picture(picture(s.glow)) } else { Gc::default() },
        }).collect()
    }));
    w.looks = shaders.ok_or("the shaders of the game are missing")?;
    w.lamps = w.pack.lights.iter().map(|l| Lamp::new(l.at, (l.radius * 0.75).clamp(1.0, 6.0), lum(l.color).clamp(0.5, 1.2), l.flicker)).collect();
    w.blades = std::mem::take(&mut w.pack.doors).into_iter().map(|door| Blade { door, game: Gc::default(), openable: Gc::default(), solid: Gc::default(), stand_in: false, open: Cell::new(1.0) }).collect();
    let mut words = 0;
    for p in std::mem::take(&mut w.pack.parts) {
        words += p.shape.words.len();
        if words > 400_000 { words = 0; task::next_frame().await; if left(key) { return Ok(None); } }
        let mut d = Drawn { mesh: mesh("nf_part", &p.shape.words, p.shape.colored, true, &p.shape.idx, p.bounds), surface: p.surface, tinted: p.tinted, door: None, motion: None, ride: false, pivot: p.pivot, bounds: p.bounds };
        if let Some(g) = &p.group {
            d.door = w.blades.iter().position(|b| b.door.node == *g);
            d.motion = w.pack.motions.iter().position(|m| m.node == *g);
            d.ride = g.starts_with("ride_");
            if d.ride { d.bounds.e = d.bounds.e + v3(15.0, 1.0, 15.0); }
            if let Some(i) = d.door { let b = d.bounds; d.bounds = b.with(Cuboid { c: b.c + w.blades[i].door.slide, e: b.e }); }
            if let Some(m) = d.motion.map(|i| &w.pack.motions[i]) {
                let c = m.pivot.unwrap_or(p.pivot);
                d.bounds = d.bounds.with(Cuboid { c, e: all(d.bounds.e.magnitude().max(0.1) + c.distance(d.bounds.c) + m.amp) });
            }
        }
        w.parts.push(d);
    }
    let doors = tie_doors(&mut w);
    let bytes: usize = w.pack.pictures.iter().map(|p| if let Picture::Blocks { size, .. } = p { *size } else { 0 }).sum();
    info!("package '{}' ready: {} triangles, {} parts, {} pictures ({} MB on the card), {} lights; read in {} ms, put up in {:.0} ms over several frames. {doors}", w.pack.key, w.pack.triangles, w.parts.len(), w.textures.len(), bytes >> 20, w.lamps.len(), w.pack.ms, (engine::real_time() - start) * 1000.0);
    Ok(Some(w))
}

/// Compressed blocks go from the disk into the memory of the engine without a stop, on a worker. No copy stays in the process.
async fn texture(w: &mut World, i: usize) -> Result<Gc<Texture2D>, String> {
    let t;
    match &mut w.pack.pictures[i] {
        Picture::Blocks { w: x, h, levels, wide, bc7, size, skip, entry } => {
            let format = if *bc7 { GraphicsFormat::RGBA_BC7_SRGB } else if *wide { GraphicsFormat::RGBA_DXT5_SRGB } else { GraphicsFormat::RGBA_DXT1_SRGB };
            // with smaller sizes, memory not cleared, not sent to the card yet
            t = Gc::new(Texture2D::new_Int32_Int32_GraphicsFormat_Int32_TextureCreationFlags(*x, *h, format, *levels, (*levels > 1) as i32 | 4 | 1024));
            keep(*t);
            if t.GetRawImageDataSize() as usize != *size { destroy(*t); return Err(format!("picture {i} has an odd size")); }
            let (to, size, skip, entry, archive) = (pixels(*t, 0) as usize, *size, *skip, entry.clone(), w.pack.archive.clone());
            let read = kit::work(move || -> std::io::Result<()> {
                let mut r = archive.reader(&entry)?;
                r.read_exact(&mut vec![0; skip])?;
                // the texture is kept until this is done (see below), and nobody else looks at its memory before Apply
                r.read_exact(unsafe { std::slice::from_raw_parts_mut(to as *mut u8, size) })
            }).await;
            if let Err(e) = read.and_then(|r| r.map_err(|e| e.to_string())) { destroy(*t); return Err(format!("picture {i}: {e}")); }
        }
        // only in packages somebody is still working on
        Picture::File(data) => {
            t = Gc::new(Texture2D::new_Int32_Int32_TextureFormat_Boolean(2, 2, TextureFormat::RGBA32, true));
            keep(*t);
            ImageConversion::LoadImage_Texture2D_Array_Boolean(*t, bytes(data), false);
            if t.width() % 4 == 0 && t.height() % 4 == 0 { t.Compress(false); }
            *data = Vec::new();
        }
    }
    t.Apply_Boolean_Boolean(false, true);
    t.set_wrapMode(TextureWrapMode::Repeat);
    t.set_filterMode(FilterMode::Trilinear);
    t.set_anisoLevel(4);
    Ok(t)
}

// ------------------------------------------------------------------------------------------------------------------ doors

fn place_of(c: impl Is<Component>) -> Vector2 { engine::position(c.up().transform().obj()).xy() }
/// Every door of the map: those that can be sabotaged, and those the game moves by itself (decontamination), which are in no list.
fn game_doors() -> Vec<Gc<SomeKindaDoor>> {
    let Some(ship) = ShipStatus::Instance().live() else { return Vec::new() };
    let mut all: Vec<SomeKindaDoor> = ship.AllDoors().iter().map(|d| d.up()).collect();
    for (_, s) in ship.Systems().iter() { let d: DeconSystem = s.obj().cast(); if d.alive() { all.extend([d.UpperDoor(), d.LowerDoor()]); } }
    all.extend(ship.all_in_children::<SomeKindaDoor>(true).iter());
    let mut seen = Vec::new();
    all.retain(|d| d.alive() && !seen.contains(&d.0) && { seen.push(d.0); true });
    all.into_iter().map(Gc::new).collect()
}
/// The collider that blocks the way while the door is shut.
fn solid_of(d: SomeKindaDoor) -> Collider2D {
    let m: ManualDoor = d.obj().cast();
    if let Some(c) = m.live().and_then(|m| m.myCollider().live()) { return c.up(); }
    d.all_in_children::<BoxCollider2D>(true).iter().find(|c| c.alive() && !c.isTrigger()).map_or(Collider2D::NULL, |c| c.up())
}
impl Blade {
    fn follow(&mut self, d: SomeKindaDoor) {
        self.game = Gc::new(d);
        self.openable = Gc::new(d.obj().cast());
        self.solid = Gc::new(if self.openable.alive() { Collider2D::NULL } else { solid_of(d) });
    }
}
/// Ties every door of the package to the nearest of the game (within two units), and gives a plain blade to those of the game that the
/// package does not know.
fn tie_doors(w: &mut World) -> String {
    let all = game_doors();
    let at: Vec<Vector2> = all.iter().map(|d| place_of(**d)).collect();
    let known = w.blades.len();
    for b in &mut w.blades {
        if let Some((d, _)) = all.iter().zip(&at).map(|(d, p)| (d, p.distance(b.door.at))).filter(|x| x.1 < 2.0).min_by(|a, b| a.1.total_cmp(&b.1)) { b.follow(**d); }
    }
    // a package made from an older plan of the map shows walls where there are none; the doors tell
    let lost = at.iter().filter(|p| w.blades.iter().all(|b| p.distance(b.door.at) >= 1.0)).count();
    if known >= 4 && all.len() >= 4 && lost * 2 > all.len() { warning!("the 3D package does not match this map: {lost} of {} doors have no counterpart, the package is probably older than the map", all.len()); }
    for (d, p) in all.iter().zip(&at) {
        if w.blades.iter().any(|b| b.game.same(**d) || p.distance(b.door.at) < 2.5) { continue; }
        let Some(c) = solid_of(**d).live() else { continue };
        let b = c.bounds();
        let (sx, sy) = (b.extents.x * 2.0, b.extents.y * 2.0);
        if sx.min(sy) < 0.05 || sx.max(sy) > 4.0 { continue; }
        let along = sx >= sy;
        let middle = b.center.xy();
        let floor = w.pack.floor.height(middle.x, middle.y).unwrap_or(0.0);
        let top = ceiling(&w.pack, middle, along);
        let (mesh, bounds) = stand_in(middle, along, sx.max(sy), (sx.min(sy) * 0.35).clamp(0.08, 0.2), floor, floor + top);
        let slide = v3(0.0, -(top + 0.05), 0.0);
        let mut blade = Blade { door: Door { node: String::new(), at: *p, slide }, game: Gc::default(), openable: Gc::default(), solid: Gc::default(), stand_in: true, open: Cell::new(1.0) };
        blade.follow(**d);
        w.blades.push(blade);
        if w.blades.iter().filter(|b| b.stand_in).count() == 1 {
            let t = shapes::door();
            w.looks.push(Look3 { kind: Kind::Lit, late: false, solid: crate::render::looks(|l| l.solid(t.up())), sprite: Gc::default(), glow: Gc::default(), glow_tint: Color::WHITE });
            w.textures.push(t);
        }
        w.parts.push(Drawn { mesh, surface: w.looks.len() - 1, tinted: false, door: Some(w.blades.len() - 1), motion: None, ride: false, pivot: Vector3::ZERO, bounds: bounds.with(Cuboid { c: bounds.c + slide, e: bounds.e }) });
    }
    format!("Doors: {} in the game, {} of {known} in the package tied to them, {} stand-ins.", all.len(), w.blades.iter().filter(|b| b.game.alive() && !b.stand_in).count(), w.blades.len() - known)
}
/// Height of the room a door stands in or beside.
fn ceiling(p: &Pack, c: Vector2, along: bool) -> f32 {
    let across = if along { v2(0.0, 0.6) } else { v2(0.6, 0.0) };
    let best = [c, c + across, c - across].iter().flat_map(|q| p.rooms.iter().filter(|r| r.indoor && r.holds(q.x, q.y)).filter_map(|r| r.ceiling)).fold(f32::NAN, f32::max);
    if best.is_nan() { 2.4 } else { (best + 0.02).clamp(1.6, 3.6) }
}
/// A box; the picture runs across the door on both faces and up from the floor.
fn stand_in(c: Vector2, along: bool, len: f32, thick: f32, y0: f32, y1: f32) -> (Gc<Mesh>, Cuboid) {
    let (hl, ht) = (len * 0.5, thick * 0.5);
    let p = |a: f32, n: f32, h: f32| if along { v3(c.x + a, h, c.y + n) } else { v3(c.x + n, h, c.y + a) };
    let (mut words, mut idx) = (Vec::new(), Vec::new());
    let mut face = |at: [Vector3; 4], u0: f32, u1: f32, v0: f32| {
        let from = (words.len() / 5) as u16;
        for (p, (u, v)) in at.into_iter().zip([(u0, v0), (u1, v0), (u1, 1.0), (u0, 1.0)]) { words.extend([p.x, p.y, p.z, u, v].map(f32::to_bits)); }
        // both ways round: it is seen from either side, and from inside the light
        idx.extend([0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2].map(|i| from + i));
    };
    face([p(-hl, ht, y0), p(hl, ht, y0), p(hl, ht, y1), p(-hl, ht, y1)], 0.0, 1.0, 0.0);
    face([p(hl, -ht, y0), p(-hl, -ht, y0), p(-hl, -ht, y1), p(hl, -ht, y1)], 0.0, 1.0, 0.0);
    // the edges and the top, out of the frame of the picture
    face([p(-hl, -ht, y0), p(-hl, ht, y0), p(-hl, ht, y1), p(-hl, -ht, y1)], 0.005, 0.02, 0.0);
    face([p(hl, ht, y0), p(hl, -ht, y0), p(hl, -ht, y1), p(hl, ht, y1)], 0.005, 0.02, 0.0);
    face([p(-hl, ht, y1), p(hl, ht, y1), p(hl, -ht, y1), p(-hl, -ht, y1)], 0.0, 1.0, 0.99);
    let b = Cuboid::between(p(-hl, -ht, y0), p(hl, ht, y1));
    (mesh("nf_door", &words, false, true, &crate::render::package::Index::Short(idx), b), b)
}
