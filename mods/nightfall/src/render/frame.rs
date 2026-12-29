//! One picture of the first person. The order of its parts (the reasons are in `light` and `gpu`):
//!   1  light buffer (half size): depth of the solid world, then the layers of darkness and light
//!   2  the solid world, from near to far
//!   3  picture times light, the baked glow on top, the parts that are bright by themselves again
//!   4  glass and glows, from far to near
//!   5  fog into the light buffer (its depth is kept), laid over the picture; sky where nothing was drawn
//!   6  figures from far to near (their light and fog are worked out by `figures`), marks on top, the hand, the dark rim
use super::gpu::*;
use super::math::*;
use super::package::Kind;
use super::stage::Stage;
use super::world::*;
use super::{hand, light};
use game::*;
use il2::prelude::*;

/// Everything one picture depends on, put together anew for every frame.
#[derive(Clone, Copy)]
pub struct View {
    /// Where the player is (the rules), and where the camera is: the same place kept clear of the walls
    pub at: Vector2, pub eye_at: Vector2, pub eye_height: f32,
    /// Radians: counter-clockwise from +x, and up. The torch trails the head.
    pub heading: f32, pub pitch: f32, pub torch_to: f32,
    /// Vertical, radians
    pub fov: f32,
    pub time: f32,
    /// The own sight of the werewolf in his other shape
    pub predator: bool,
    pub torch_range: f32, pub torch_power: f32,
    /// Behind this everything is fog; people further than `person_range` are never shown.
    pub sight: f32, pub person_range: f32,
    /// 0 night, 1 lights on
    pub level: f32,
    pub fade: f32,
    pub hand: Color,
}
/// Something standing upright in the world: a player, a pet, a body, a thing of some role, a mark.
#[derive(Clone, Copy)]
pub struct Figure {
    /// Its foot
    pub at: Vector2, pub base: f32,
    pub height: f32, pub width: f32, pub picture: Texture, pub flip: bool,
    /// Light and fog are in here already
    pub tint: Color,
    pub lying: bool, pub on_top: bool, pub person: bool,
}
impl Figure { pub fn new(at: Vector2, base: f32, width: f32, height: f32, picture: impl Is<Texture>, tint: Color) -> Figure { Figure { at, base, height, width, picture: picture.up(), flip: false, tint, lying: false, on_top: false, person: false } } }

#[derive(Clone, Copy)]
pub struct Frame {
    pub view: View, pub eye: Vector3, pub torch_from: Vector3, pub torch_to: Vector3,
    pub ambient: Color, pub grade: Color, pub fog: Color, pub fog_start: f32, pub fog_end: f32,
    camera: Mat, projection: Mat, outdoor: bool,
    /// How far the player has walked, for the swing of the hand
    step: f32,
}
/// Its corners reach 0.06 from the eye, well inside of what `eye` keeps free.
const NEAR: f32 = 0.03;

impl Frame {
    pub fn new(v: View, w: &World, aspect: f32, step: f32) -> Frame {
        let eye = v3(v.eye_at.x, v.eye_height, v.eye_at.y);
        let ((sh, ch), (sp, cp), (st, ct)) = (v.heading.sin_cos(), v.pitch.sin_cos(), v.torch_to.sin_cos());
        let p = &w.pack;
        let fog_end = p.fog_end.min(v.sight);
        let grade = if v.predator { Color::rgb(1.0, 0.42, 0.38) } else { Color::rgb(1.0, 0.93, 0.84).lerp(Color::WHITE, v.level) };
        Frame {
            view: v, eye,
            // held low and to the right
            torch_from: eye + v3(sh, 0.0, -ch) * 0.17 - UP * 0.2 + v3(ch, 0.0, sh) * 0.12, torch_to: v3(ct * cp, sp - 0.05, st * cp).normalized(),
            // the beast sees in the dark, in red
            ambient: if v.predator { grey(0.62) } else { scaled(light::ambient(p, v.level), v.fade) }, grade, fog: if v.predator { Color::rgb(0.10, 0.03, 0.035) } else { p.fog },
            fog_start: p.fog_start.min(fog_end * 0.55), fog_end,
            camera: Mat::looking(eye, v3(ch * cp, sp, sh * cp), v3(1.0, 1.0, -1.0)).inverse(), projection: Mat::perspective(v.fov, aspect, NEAR, 500.0),
            outdoor: w.outdoor(v.at), step,
        }
    }
    fn reaches(&self, l: &Lamp, planes: &Frustum) -> bool { l.at.distance(self.eye) - l.radius <= self.fog_end && planes.ball(l.at, l.radius) && l.seen(flat(self.eye), self.view.time) }
}

/// The lights of one picture besides those of the map: burning flares, and the torches of the others, with their strength right now.
#[derive(Default)]
pub struct Extra<'a> { pub flares: &'a [(std::rc::Rc<Lamp>, f32)], pub torches: &'a [(std::rc::Rc<Lamp>, f32)], /** This is the picture for the stream */ pub stream: bool }
/// How much of the fog a torch takes away where it lights something (times its strength): about three quarters in the middle.
const FOG_CUT: f32 = 3.5;
/// The game has no shader that adds. The one for pictures, tinted (k, k, k, 1 / k), gives dst * (1 - a / k) + rgb * a: near enough.
pub fn adding(c: Color, k: f32) -> Color { Color::new(32.0 * k * c.r, 32.0 * k * c.g, 32.0 * k * c.b, 1.0 / 32.0) }

/// Draws `f` into `to`, which has the size of the picture on screen.
pub fn draw(stage: &mut Stage, looks: &Looks, w: &World, f: &Frame, extra: &Extra, figures: &[Figure], to: RenderTexture) {
    let Stage { draws: d, low, shapes, .. } = stage;
    let v = &f.view;
    d.begin();

    // ---- what is in sight
    let planes = Frustum::of(&(f.projection * f.camera));
    let far = (f.fog_end + 2.0).powi(2);
    let mut near_first: Vec<(f32, &Drawn)> = w.parts.iter().map(|p| (p.bounds.sqr_distance(f.eye), p)).filter(|(q, p)| *q <= far && planes.cuboid(&p.bounds)).collect();
    near_first.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (late, solid): (Vec<_>, Vec<_>) = near_first.into_iter().map(|(_, p)| (&w.looks[p.surface], p, w.place(p, v.time))).partition(|(l, ..)| l.late);

    crate::lap("sight");
    // ---- 1. the light
    let look = |l: Look| looks.get(l);
    // the whole screen, lying on the near plane of this camera: for a shader with a fixed depth test
    let on_near = (f.projection * f.camera).inverse() * Mat::moved(v3(0.0, 0.0, -1.499));
    let (full, white) = (*shapes.full, |a: f32| Color::new(1.0, 1.0, 1.0, a));
    d.target(**low);
    d.clear(true, Some(Color::WHITE));
    d.camera(&f.camera, &f.projection);
    for (_, p, m) in &solid { d.mesh(*p.mesh, m, look(Look::Depth)); }
    let ambient = lum(f.ambient);
    d.tinted(full, &on_near, look(Look::Dark), Color::new(0.0, 0.0, 0.0, 1.0 - (-ambient / light::K).exp()));
    let shells = &mut *w.shells.borrow_mut();
    let mut cuts = Vec::new();
    if !v.predator {
        let power = v.torch_power * v.fade;
        if power > 0.001 {
            d.tinted(*shells.torch, &Mat::looking(f.torch_from, f.torch_to, all(v.torch_range)), look(Look::Shell), white(power));
            d.tinted(*shells.spill, &Mat::moved(f.eye), look(Look::Shell), white(power));
        }
        let mut lamp = |m: &Mat, s: f32| { d.tinted(*shells.lamp[0], m, look(Look::LampFar), white(s)); d.tinted(*shells.lamp[1], m, look(Look::LampNear), white(-s)); };
        // with the lights on the pictures of the walls carry the light of the lamps already
        let share = mix(1.0, 0.2, v.level) * v.fade;
        if share > 0.01 {
            for l in w.lamps.iter().filter(|l| f.reaches(l, &planes)) {
                // it fades out towards the fog
                let s = l.strength * share * light::flicker(l.at, l.flicker, v.time) * (1.0 - smooth(f.fog_end * 0.7, f.fog_end, l.at.distance(f.eye) - l.radius * 0.5));
                if s >= 0.02 { lamp(&Mat::ball(l.at, l.radius), s); }
            }
        }
        for (l, s) in extra.flares { let s = s * v.fade; if s >= 0.02 && f.reaches(l, &planes) { lamp(&Mat::ball(l.at, l.radius), s); } }
        for (l, s) in extra.torches {
            let s = s * v.fade * 0.5;
            if s < 0.01 || !f.reaches(l, &planes) { continue; }
            // much stronger than a lamp, so its ten shells would show as rings: twice, half a step apart
            for k in [1.0, 0.93] { let m = Mat::ball(l.at, l.radius * k); lamp(&m, s); cuts.push((m, s)); }
        }
    }

    crate::lap("d1");
    // ---- 2. the solid world
    d.target(to);
    d.clear(true, Some(f.fog.alpha(0.0)));
    let surface = |d: &mut Draws, l: &Look3, p: &Drawn, m: &Mat| { d.mesh(*p.mesh, m, *l.solid); if p.tinted { d.mesh(*p.mesh, m, look(Look::Tint)); } };
    for (l, p, m) in &solid { surface(d, l, p, m); }

    crate::lap("d2");
    // ---- 3. times light: K * (1 - D), in the tone of the frame
    d.textured(full, &on_near, looks.figure(), low.up(), Color::BLACK);
    d.camera(&Mat::ONE, &Mat::ONE);
    d.tinted(full, &Mat::ONE, look(Look::Times), Color::rgb(light::K * f.grade.r, light::K * f.grade.g, light::K * f.grade.b));
    d.camera(&f.camera, &f.projection);
    // with the lights on the pictures of the walls carry the glow already
    let glow = if v.predator { 0.0 } else { mix(1.0, 0.15, v.level) * v.fade };
    if glow > 0.01 { for (l, p, m) in solid.iter().filter(|(l, ..)| !l.glow.is_null()) { let c = scaled(l.glow_tint, 64.0 * glow); d.sprite(*p.mesh, m, *l.glow, c.alpha(1.0 / 64.0)); } }
    for (l, p, m) in &solid { if l.kind == Kind::Bright { surface(d, l, p, m); } }

    crate::lap("d3");
    // ---- 4. glass and glows
    let through = clamp01(ambient + 0.35);
    for (l, p, m) in late.iter().rev() { d.sprite(*p.mesh, m, *l.sprite, match l.kind { Kind::Glow => adding(Color::WHITE, 1.0), Kind::Bright => f.grade, Kind::Lit => dimmed(f.grade, through) }.alpha(if l.kind == Kind::Glow { 1.0 / 32.0 } else { 1.0 })); }

    crate::lap("d4");
    // ---- 5. fog and sky
    d.target(**low);
    d.clear(false, Some(white(0.0)));
    let (fog, size) = shells.fog(extra.stream, f.fog_start, f.fog_end);
    d.tinted(fog, &Mat::ball(f.eye, size), look(Look::Fog), Color::WHITE);
    // where the torch of another player lands the fog thins, or his light would be fogged back to black
    for (m, s) in &cuts { let s = (s * FOG_CUT).min(40.0); d.tinted(*shells.lamp[0], m, look(Look::LampFar), white(s)); d.tinted(*shells.lamp[1], m, look(Look::LampNear), white(-s)); }
    d.target(to);
    d.textured(full, &on_near, looks.figure(), low.up(), f.fog.alpha(1.0));
    // also from indoors: through a window the eye reaches past the ground
    let sky = if v.predator { &w.night } else { &w.sky };
    if sky.alive() && (f.outdoor || w.pack.has_outdoor()) { d.tinted(**sky, &Mat::moved(f.eye), look(Look::Sky), if v.predator { Color::rgb(1.0, 0.4, 0.35) } else { Color::WHITE }); }

    crate::lap("d5");
    // ---- 6. figures, marks, the hand, the rim
    let stand = |d: &mut Draws, on_top: bool| for x in figures.iter().filter(|x| x.on_top == on_top) { d.textured(*shapes.figure, &upright(x, f.eye), looks.figure(), x.picture, x.tint); };
    stand(d, false);
    d.clear(true, None);
    stand(d, true);
    // space of the hand: +Z forward
    d.camera(&Mat::basis(v3(1.0, 0.0, 0.0), UP, v3(0.0, 0.0, -1.0), Vector3::ZERO), &Mat::perspective(58f32.to_radians(), stage.aspect, 0.02, 5.0));
    let swing = v3((f.step * 0.5).cos() * 0.01, f.step.sin() * 0.012, 0.0);
    if v.predator { d.tinted(*shapes.claws, &Mat::moved(swing - UP * 0.02), look(Look::Solid), Color::rgb(f.grade.r + 0.3, 0.7, 0.7)); } else {
        // the torch leans the way it trails the head; hand and torch stand in its stray light, never as dark as the room
        let m = Mat::trs(hand::REST + swing, euler(-4.0, -6.0 - wrap_angle(v.torch_to - v.heading).to_degrees() * 0.8, 0.0), Vector3::ONE);
        let lit = clamp01(ambient * 0.5 + 0.56);
        d.tinted(*shapes.torch, &m, look(Look::Shape), grey(lit));
        d.tinted(*shapes.glove, &m, look(Look::Shape), hand::glove_tint(v.hand, lit));
        d.tinted(*shapes.lens, &m, look(Look::Solid), white(1.0));
    }
    d.camera(&Mat::ONE, &Mat::ONE);
    d.tinted(*shapes.rim, &Mat::ONE, look(Look::Over), if v.predator { Color::new(0.35, 0.0, 0.02, 0.85) } else { Color::new(0.0, 0.0, 0.0, 0.55) });
    crate::lap("d6");
    d.run();
    crate::lap("run");
}

fn upright(x: &Figure, eye: Vector3) -> Mat {
    if x.lying { return Mat::trs(v3(x.at.x, x.base + 0.03, x.at.y - x.height * 0.5), euler(90.0, 0.0, 0.0), v3(x.width, x.height, 1.0)); }
    // turned around the upright axis alone, so that its back looks away from the eye
    let to = v3(x.at.x - eye.x, 0.0, x.at.y - eye.z);
    let to = if to.sqr_magnitude() < 1e-6 { v3(0.0, 0.0, 1.0) } else { to.normalized() };
    let w = if x.flip { -x.width } else { x.width };
    Mat::basis(v3(to.z * w, 0.0, -to.x * w), UP * x.height, to, v3(x.at.x, x.base, x.at.y))
}
