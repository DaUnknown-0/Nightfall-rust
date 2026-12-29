//! Photos of flat things (players, pets, bodies, things of a role) for the upright figures: a camera of its own sees nothing but the
//! sprites of the one thing, on a layer nobody else uses. A photo is only taken anew when something about the sprites has changed; once in a
//! while it is anyway, for what a shader does by itself.
use crate::prelude::*;
use crate::render::gpu::destroy;

pub const LAYER: i32 = 30;
/// The longest time a photo stands without having changed.
const OLD: f32 = 1.0;

/// The sprites something is made of. They are kept over frames, so every one is asked whether it is still there.
#[derive(Default)]
pub struct Parts { all: Vec<Gc<SpriteRenderer>>, pub at: f32 }
impl Parts {
    pub const fn none() -> Parts { Parts { all: Vec::new(), at: f32::MIN } }
    /// What has not changed keeps its handle.
    pub fn set(&mut self, new: impl Iterator<Item = SpriteRenderer>) {
        let mut n = 0;
        for r in new {
            match self.all.get_mut(n) { Some(old) => old.set(r), None => self.all.push(Gc::new(r)) }
            n += 1;
        }
        self.all.truncate(n);
        self.at = engine::time();
    }
    pub fn iter(&self) -> impl Iterator<Item = SpriteRenderer> + '_ { self.all.iter().filter_map(|r| r.live()) }
    /// Those on screen.
    pub fn shown(&self) -> Vec<SpriteRenderer> { self.iter().filter(|r| shows(*r)).collect() }
}
pub fn shows(r: SpriteRenderer) -> bool { r.enabled() && !r.sprite().is_null() && r.gameObject().activeInHierarchy() }
/// The box around all of them.
pub fn bounds(rs: &[SpriteRenderer]) -> Option<(Vector2, Vector2)> {
    rs.iter().map(|r| r.bounds()).fold(None, |s: Option<(Vector2, Vector2)>, b| {
        let (lo, hi) = (v2(b.center.x - b.extents.x, b.center.y - b.extents.y), v2(b.center.x + b.extents.x, b.center.y + b.extents.y));
        Some(s.map_or((lo, hi), |(a, z)| (v2(a.x.min(lo.x), a.y.min(lo.y)), v2(z.x.max(hi.x), z.y.max(hi.y)))))
    })
}

/// A small, quick sum over everything that makes two photos differ.
#[derive(Clone, Copy)]
pub struct Print(u64);
impl Print {
    pub fn new() -> Print { Print(0xcbf2_9ce4_8422_2325) }
    pub fn add(&mut self, v: u32) { self.0 = (self.0 ^ v as u64).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(23); }
    /// Rounded: what moves by less than this is the same.
    fn near(&mut self, v: f32) { self.add((v * 200.0).round() as i32 as u32); }
    pub fn color(&mut self, c: Color) { for v in [c.r, c.g, c.b, c.a] { self.add((v * 255.0).round() as i32 as u32); } }
    /// The sprites as they stand to each other, wherever the whole is.
    pub fn sprites(&mut self, rs: &[SpriteRenderer]) {
        let Some((lo, _)) = bounds(rs) else { return };
        for r in rs {
            let b = r.bounds();
            self.add(r.0 as u32);
            self.add(r.sprite().0 as u32);
            self.add(r.flipX() as u32 | (r.flipY() as u32) << 1);
            self.color(r.color());
            for v in [b.center.x - lo.x, b.center.y - lo.y, b.extents.x, b.extents.y] { self.near(v); }
        }
    }
    pub fn value(self) -> u64 { self.0 }
}

pub struct Photo {
    picture: Gc<RenderTexture>,
    /// Size of the sheet in units; what is on it stands at its lower edge, `body` wide.
    pub w: f32, pub h: f32, pub body: f32,
    /// How far the sheet reaches below the feet: the pictures of large costumes have an empty rim there.
    pub below: f32,
    /// It looks to the left.
    pub left: bool,
    at: f32, looked: f32, failed: f32, print: u64,
}
impl Default for Photo { fn default() -> Photo { Photo::NONE } }
/// How a kind of thing is photographed: points for a unit, longest edge
#[derive(Clone, Copy)]
pub struct Lens(pub f32, pub i32);
impl Photo {
    pub const NONE: Photo = Photo { picture: Gc::empty(RenderTexture::NULL), w: 0.0, h: 0.0, body: 0.0, below: 0.0, left: false, at: f32::MIN, looked: f32::MIN, failed: f32::MIN, print: 0 };
    pub fn whole(&self) -> bool { self.w > 0.0 && self.picture.alive() && self.picture.IsCreated() }
    pub fn picture(&self) -> RenderTexture { *self.picture }
    pub fn release(&mut self) { if self.picture.alive() { self.picture.Release(); destroy(*self.picture); } *self = Photo::NONE; }
    /// Time to look at the thing again?
    pub fn due(&self, every: f32) -> bool { let now = engine::time(); now - self.failed >= 1.0 && (!self.whole() || now - self.looked >= every) }
    /// Takes the photo, unless it would be the same as the last one. True when one was taken. `body` is what stands on the ground of them.
    pub fn update(&mut self, rs: &[SpriteRenderer], body: Option<SpriteRenderer>, print: u64, lens: Lens, left: bool) -> bool {
        let now = engine::time();
        self.looked = now;
        if self.whole() && print == self.print && now - self.at < OLD { self.left = left; return false; }
        match guard(std::panic::AssertUnwindSafe(|| self.take(rs, lens))) {
            Ok(true) => {
                (self.at, self.print, self.left) = (now, print, left);
                let low = body.and_then(|b| Some(bounds(&[b])?.0.y - bounds(rs)?.0.y)).unwrap_or(0.0);
                self.below = if low > 0.05 { low.min(self.h * 0.4) } else { 0.0 };
                true
            }
            Ok(false) => false,
            Err(e) => { self.failed = now; warning!("photo failed: {e}"); false }
        }
    }
    fn take(&mut self, rs: &[SpriteRenderer], Lens(density, most): Lens) -> bool {
        let Some((lo, hi)) = bounds(rs) else { return false };
        let (h, w) = (((hi.y - lo.y) * 1.04).clamp(0.1, 8.0), ((hi.x - lo.x) * 1.04).clamp(0.1, 8.0));
        let points = |v: f32| (((v * density).round() as i32).clamp(16, most) + 15) / 16 * 16;
        let (pw, ph) = (points(w), points(h));
        // points for a unit now; the sheet may be larger than needed, a walking figure changes its size with every step
        let d = ph as f32 / h;
        let (mut sw, mut sh) = if self.picture.alive() && self.picture.IsCreated() { (self.picture.width(), self.picture.height()) } else { (0, 0) };
        if sw < pw || sh < ph || sw * sh > 2 * pw * ph {
            self.release();
            (sw, sh) = (pw, ph);
            let t = RenderTexture::new_Int32_Int32_Int32_RenderTextureFormat(pw, ph, 16, RenderTextureFormat::ARGB32);
            keep(t);
            t.set_name("NightfallPhoto");
            t.set_filterMode(FilterMode::Bilinear);
            t.set_wrapMode(TextureWrapMode::Clamp);
            t.Create();
            self.picture = Gc::new(t);
        }
        (self.w, self.h, self.body) = (sw as f32 / d, sh as f32 / d, w);
        let (cx, foot) = ((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5 - h * 0.5);
        let _alone = Alone::new(rs);
        let c = camera();
        c.set_orthographicSize(self.h * 0.5);
        c.set_aspect(self.w / self.h);
        c.transform().set_position(v3(cx, foot + self.h * 0.5, -50.0));
        c.set_targetTexture(*self.picture);
        c.Render();
        c.set_targetTexture(RenderTexture::NULL);
        TAKEN.set(TAKEN.get() + 1);
        true
    }
}
/// Photos since the start, for the tests.
pub static TAKEN: MainCell<Cell<u32>> = MainCell::new(Cell::new(0));

/// The sprites on the layer of the photo and out of every mask, put back afterwards whatever happens.
struct Alone(Vec<(SpriteRenderer, GameObject, i32, SpriteMaskInteraction)>);
impl Alone {
    fn new(rs: &[SpriteRenderer]) -> Alone {
        let mut a = Alone(Vec::with_capacity(rs.len()));
        for &r in rs {
            let o = r.gameObject();
            a.0.push((r, o, o.layer(), r.maskInteraction()));
            o.set_layer(LAYER);
            r.set_maskInteraction(SpriteMaskInteraction::None);
        }
        a
    }
}
impl Drop for Alone { fn drop(&mut self) { for &(r, o, layer, mask) in self.0.iter().rev() { if o.alive() { o.set_layer(layer); } if r.alive() { r.set_maskInteraction(mask); } } } }

static CAMERA: MainCell<Held<Camera>> = MainCell::new(Held::new(Camera::NULL));
fn camera() -> Camera {
    if let Some(c) = CAMERA.get().live() { return c; }
    let o = GameObject::named("NightfallSnapshotCam");
    UObject::DontDestroyOnLoad(o);
    let c: Camera = o.add();
    c.set_orthographic(true);
    c.set_cullingMask(1 << LAYER);
    c.set_clearFlags(CameraClearFlags::SolidColor);
    c.set_backgroundColor(Color::CLEAR);
    c.set_nearClipPlane(-100.0);
    c.set_farClipPlane(100.0);
    c.set_allowMSAA(false);
    c.set_allowHDR(false);
    c.set_enabled(false);
    CAMERA.set(c);
    c
}
/// The object that lives as long as the program, to find the others that do.
pub fn lasting() -> GameObject { camera().gameObject() }
pub fn put_away() { if let Some(c) = CAMERA.take().live() { destroy(c.gameObject()); } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prints() {
        let p = |v: &[u32]| { let mut p = Print::new(); v.iter().for_each(|v| p.add(*v)); p.value() };
        assert!(p(&[1, 2]) != p(&[2, 1]) && p(&[0]) != p(&[0, 0]) && p(&[7, 9]) == p(&[7, 9]));
        let n = |v: f32| { let mut p = Print::new(); p.near(v); p.value() };
        assert!(n(1.0) == n(1.001) && n(1.0) != n(1.01) && n(-0.001) == n(0.001));
        let c = |a| { let mut p = Print::new(); p.color(Color::new(1.0, 0.5, 0.0, a)); p.value() };
        assert!(c(1.0) != c(0.9) && c(1.0) == c(0.9999));
    }
}
