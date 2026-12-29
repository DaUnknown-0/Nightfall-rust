//! What the pictures are drawn into, and the sheet in front of the camera that shows them. The picture has the size of the game's own,
//! several samples and half floats; the buffer for light and fog has half the size and one sample.
use super::gpu::*;
use super::{hand, shapes};
use game::*;
use il2::prelude::*;

pub struct Shapes { pub full: Gc<Mesh>, pub figure: Gc<Mesh>, screen: Gc<Mesh>, pub torch: Gc<Mesh>, pub glove: Gc<Mesh>, pub lens: Gc<Mesh>, pub claws: Gc<Mesh>, pub rim: Gc<Mesh> }
/// Small pictures for the figures
pub struct Pictures { pub marker: Gc<Texture2D>, pub glow: Gc<Texture2D>, pub crewmate: Gc<Texture2D> }
pub struct Stage {
    pub draws: Draws, pub shapes: Shapes, pub pictures: Pictures,
    pub picture: Gc<RenderTexture>, pub low: Gc<RenderTexture>, public: Gc<RenderTexture>, size: (i32, i32, i32), pub aspect: f32,
    screen: Gc<GameObject>, material: Gc<Material>,
    /// On screen right now, and for which camera and size
    pub showing: bool, shown: (usize, f32, f32), last: f32,
}
/// The targets are the largest thing of this mod (about 100 MB on the card). Out of use for this long they are given back.
const IDLE: f32 = 20.0;

fn target(w: i32, h: i32, samples: i32) -> Gc<RenderTexture> {
    let t = Gc::new(RenderTexture::new_Int32_Int32_Int32_RenderTextureFormat(w, h, 24, RenderTextureFormat::ARGBHalf));
    keep(*t);
    t.set_antiAliasing(samples);
    t.set_filterMode(FilterMode::Bilinear);
    t.set_wrapMode(TextureWrapMode::Clamp);
    t.set_name("NightfallFrame");
    t.Create();
    t
}
fn free(t: &mut Gc<RenderTexture>) { if t.alive() { t.Release(); destroy(**t); } *t = Gc::default(); }

impl Stage {
    pub fn new() -> Stage {
        let m = |p: Paint| p.mesh("nf_shape");
        Stage {
            draws: Draws::default(),
            shapes: Shapes { full: sheet("nf_full", v3(-1.0, -1.0, 0.5), v3(1.0, 1.0, 0.5)), figure: sheet("nf_figure", v3(-0.5, 0.0, 0.0), v3(0.5, 1.0, 0.0)), screen: sheet("nf_screen", v3(-0.5, -0.5, 0.0), v3(0.5, 0.5, 0.0)), torch: m(hand::torch()), glove: m(hand::glove()), lens: m(shapes::lens()), claws: m(shapes::claws()), rim: m(shapes::rim()) },
            pictures: Pictures { marker: shapes::marker(), glow: shapes::glow(), crewmate: shapes::crewmate() },
            picture: Gc::default(), low: Gc::default(), public: Gc::default(), size: (0, 0, 0), aspect: 16.0 / 9.0, screen: Gc::default(), material: Gc::default(), showing: false, shown: (0, 0.0, 0.0), last: 0.0,
        }
    }
    /// Puts the picture in front of the camera: a sheet on layer 1. `samples`: the setting.
    pub fn show(&mut self, looks: &Looks, cam: Camera, samples: i32) {
        self.last = engine::real_time();
        let (w, h) = (Screen::width(), Screen::height());
        let size = (w.max(64), h.max(64), match samples { 8.. => 8, 4.. => 4, 2.. => 2, _ => 1 });
        if self.size != size || !self.picture.alive() || !self.picture.IsCreated() || !self.low.IsCreated() {
            self.free_targets();
            self.size = size;
            self.picture = target(size.0, size.1, size.2);
            self.low = target(((size.0 + 1) / 2).max(32), ((size.1 + 1) / 2).max(32), 1);
            if self.material.alive() { self.material.set_mainTexture(*self.picture); }
            info!("picture {}x{}, {} samples; light {}x{}.", size.0, size.1, size.2, self.low.width(), self.low.height());
        }
        self.aspect = if h > 0 { w as f32 / h as f32 } else { 16.0 / 9.0 };
        if !self.screen.alive() {
            self.showing = false;
            let o = GameObject::named("NightfallScreen");
            self.screen = Gc::new(o);
            UObject::DontDestroyOnLoad(o);
            o.set_layer(1);
            o.add::<MeshFilter>().set_sharedMesh(*self.shapes.screen);
            destroy(*self.material);
            self.material = looks.solid(self.picture.up());
            let r: MeshRenderer = o.add();
            r.set_sharedMaterial(*self.material);
            r.set_sortingOrder(30000);
        }
        let (high, wide) = (cam.orthographicSize() * 2.0, cam.orthographicSize() * 2.0 * cam.aspect());
        if self.showing && self.shown == (cam.0 as usize, wide, high) { return; }
        let t = self.screen.transform();
        t.SetParent_Transform_Boolean(cam.transform(), false);
        t.set_localPosition(v3(0.0, 0.0, 1.0));
        t.set_localRotation(Quaternion::IDENTITY);
        t.set_localScale(v3(wide * 1.01, high * 1.01, 1.0));
        self.screen.SetActive(true);
        (self.showing, self.shown) = (true, (cam.0 as usize, wide, high));
    }
    pub fn hide(&mut self) { if self.showing { self.showing = false; if self.screen.alive() { self.screen.SetActive(false); } } }
    /// While the view is off
    pub fn idle(&mut self) { if !self.showing && !self.picture.is_null() && engine::real_time() - self.last > IDLE { self.free_targets(); } }
    /// The second picture for `public`: like the first one, made when it is asked for.
    pub fn public(&mut self) -> RenderTexture {
        if !self.public.alive() || !self.public.IsCreated() { free(&mut self.public); self.public = target(self.size.0, self.size.1, self.size.2); }
        *self.public
    }
    pub fn free_public(&mut self) { free(&mut self.public); }
    fn free_targets(&mut self) { for t in [&mut self.picture, &mut self.low, &mut self.public] { free(t); } self.size = (0, 0, 0); }
    /// After the round. The small shapes stay.
    pub fn release(&mut self) { self.hide(); destroy(*self.screen); self.screen = Gc::default(); destroy(*self.material); self.material = Gc::default(); self.free_targets(); }
    /// Has the game thrown the small shapes away?
    pub fn whole(&self) -> bool { let s = &self.shapes; [&s.full, &s.figure, &s.screen, &s.torch, &s.glove, &s.lens, &s.claws, &s.rim].iter().all(|m| m.alive()) && self.pictures.glow.alive() }
}
