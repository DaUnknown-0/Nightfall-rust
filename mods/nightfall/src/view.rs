//! The view itself: up or down, the world of the game out of sight behind it, and the picture of every frame.
use crate::prelude::*;
use crate::render::{self, eye, frame::*, math::*, stage::Pictures, world::{self, World}};
use crate::rides::Rides;
use crate::scene::{Hidden, Reach, Scene};
use crate::{collection, controls, flares, maps, marks, packages, people, things, torches};

struct State {
    up: Cell<bool>, view: Cell<Option<View>>, /** Light radius of the game right now, and the largest one */ radius: Cell<(f32, f32)>,
    rides: RefCell<Option<Rc<Rides>>>, /** The ground of the last frame */ ground: Cell<Option<f32>>, eye: Cell<Option<f32>>, at: Cell<Vector2>, step: Cell<f32>,
    /** Mask of the camera of the game before the world was hidden */ mask: Cell<Option<i32>>,
}
static S: MainCell<State> = MainCell::new(State { up: Cell::new(false), view: Cell::new(None), radius: Cell::new((5.0, 5.0)), rides: RefCell::new(None), ground: Cell::new(None), eye: Cell::new(None), at: Cell::new(Vector2::ZERO), step: Cell::new(0.0), mask: Cell::new(None) });

pub fn up() -> bool { S.up.get() }
pub fn with_beast_eyes() -> bool { S.view.get().is_some_and(|v| v.predator) }
/// What the camera of the game showed before, while the world is hidden (Unknown's Smokescreen draws it once more).
pub fn world_mask() -> Option<i32> { S.mask.get() }
/// Ground for something that lies down somewhere.
pub fn ground(p: Vector2) -> f32 {
    let last = S.ground.get().unwrap_or(0.0);
    let Some(w) = world::current() else { return last };
    let rides = S.rides.borrow().clone();
    rides.and_then(|r| r.ground(&w, p)).or_else(|| w.ground(p)).unwrap_or(last)
}

/// Sees to the package of this map. True once its world stands.
pub fn prepare() -> bool {
    let key = maps::key();
    world::prepare(key.as_deref(), || packages::path(key.as_deref()?));
    world::ready()
}
/// False if it does not come up.
pub fn start() -> bool {
    if up() { return true; }
    if !render::looks(|l| l.ready()) { warning!("the shaders the view needs are missing."); return false; }
    let Some(w) = world::current() else { return false };
    if !Camera::main().alive() { return false; }
    *S.rides.borrow_mut() = Some(Rc::new(Rides::find(&w)));
    S.eye.set(None);
    S.ground.set(None);
    S.up.set(true);
    info!("first person on.");
    true
}
pub fn stop() {
    if S.up.replace(false) { info!("first person off."); }
    show_game();
    marks::bomb_line(false);
    controls::let_go();
}
/// Back to the picture of the game, for as long as the view has nothing to show.
fn show_game() {
    render::with_stage(|s| s.hide());
    if let Some(mask) = S.mask.take() { if let Some(c) = Camera::main().live() { c.set_cullingMask(mask); } facade(None); }
    marks::show_arrows();
}
/// The round is over or the map has changed: everything on the card is given back.
pub fn reset() {
    let had = world::ready() || up();
    stop();
    S.view.set(None);
    *S.rides.borrow_mut() = None;
    people::reset();
    things::reset();
    torches::reset();
    flares::reset();
    crate::photo::put_away();
    render::with_stage(|s| s.release());
    world::reset();
    if had { info!("the world of the first person is given back."); }
}
/// The mod in C# has this field, and Unknown's Smokescreen in C# reads it there.
fn facade(mask: Option<i32>) { let _ = guard(|| thunk!("sset|Nightfall.NightfallView|savedCullingMask" => (), mask.unwrap_or(i32::MIN) => i32)); }
fn hide_game(cam: Camera) {
    // the sheet of the view is on layer 1
    const VIEW: i32 = 1 << 1;
    let have = cam.cullingMask();
    if have == VIEW { return; }
    if S.mask.get().is_none() { S.mask.set(Some(have)); facade(Some(have)); }
    cam.set_cullingMask(VIEW);
}

/// What the state of the round gives to the picture of this frame.
pub struct Now { pub radius: f32, pub most: f32, pub level: f32, pub fade: f32 }
pub fn frame(n: Now) {
    let (Some(me), Some(cam)) = (now::me(), Camera::main().live()) else { return };
    if me.inVent() { show_game(); return; }
    if !prepare() { show_game(); return; }
    let Some(w) = world::current() else { return };
    let rides = S.rides.borrow_mut().get_or_insert_with(|| Rc::new(Rides::find(&w))).clone();
    let dt = engine::delta_time().clamp(0.0, 0.1);
    w.tick(dt, rides.moved());

    let at = me.GetTruePosition();
    let ground = rides.ground(&w, at).or_else(|| w.ground(at));
    if ground.is_some() { S.ground.set(ground); }
    let ground = S.ground.get().unwrap_or(0.0);
    let want = w.pack.eye + ground;
    let height = match S.eye.get() { Some(h) if (want - h).abs() <= 0.9 => mix(h, want, 1.0 - (-12.0 * dt).exp()), _ => want };
    S.eye.set(Some(height));
    if (at - S.at.replace(at)).sqr_magnitude() > 1e-6 { S.step.set(S.step.get() + dt * 9.0); }

    crate::lap("world");
    let r = Reach::of(n.radius, n.most, settings::TORCH.get());
    S.radius.set((n.radius, n.most));
    let aspect = match Screen::height() { h if h > 0 => (Screen::width() as f32 / h as f32).max(1.0), _ => 16.0 / 9.0 };
    let wide = settings::FIELD_OF_VIEW.get().clamp(60.0, 110.0).to_radians();
    let beast = collection::beast().is_some_and(|b| b.same(me));
    let v = View {
        at, eye_at: w.pack.eyes.as_ref().map_or(at, |f| eye::clear_of_walls(f, at)), eye_height: height,
        heading: controls::heading(), pitch: controls::pitch(), torch_to: controls::torch(), fov: 2.0 * ((wide * 0.5).tan() / aspect).atan(), time: engine::time(),
        predator: beast, torch_range: r.torch, torch_power: r.power, sight: r.sight, person_range: r.person, level: n.level, fade: n.fade, hand: people::color_of(me),
    };
    #[cfg(debug_assertions)]
    let v = crate::test::changed(v);
    S.view.set(Some(v));

    crate::lap("eye");
    let samples = settings::SAMPLES.get();
    render::looks(|l| render::stage(|s| s.show(l, cam, samples)));
    hide_game(cam);
    crate::lap("stage");
    marks::hide_arrows();
    marks::bomb_line(true);
    let (aspect, to) = render::stage(|s| (s.aspect, *s.picture));
    draw(&w, &rides, Frame::new(v, &w, aspect, S.step.get()), Reach::of(n.radius, n.most, 13.0), None, to);
}
/// Puts everything into one picture that is in sight there.
fn draw(w: &World, rides: &Rides, f: Frame, rule: Reach, hidden: Option<Hidden>, to: RenderTexture) {
    let pics = render::stage(|s| { let p = &s.pictures; Pictures { marker: p.marker.clone(), glow: p.glow.clone(), crewmate: p.crewmate.clone() } });
    let s = Scene { f, world: w, rides, rule, now: engine::time(), last_ground: S.ground.get().unwrap_or(0.0), hidden };
    let mut figures = Vec::with_capacity(48);
    crate::lap("arrows");
    let bearers = people::collect(&s, things::copy(), &pics, &mut figures);
    crate::lap("people");
    marks::collect(&s, &pics, &mut figures);
    crate::lap("marks");
    things::collect(&s, &mut figures);
    crate::lap("things");
    flares::figures(&s, *pics.glow, &mut figures);
    let torches = torches::collect(&s, &bearers, *pics.glow, &mut figures);
    let eye = flat(s.f.eye);
    figures.sort_by(|a, b| (b.at - eye).sqr_magnitude().total_cmp(&(a.at - eye).sqr_magnitude()));
    let lamps = flares::lamps(s.now);
    crate::lap("lights");
    render::looks(|l| render::stage(|st| render::frame::draw(st, l, w, &s.f, &Extra { flares: &lamps, torches: &torches, stream: hidden.is_some() }, &figures, to)));
}

/// The picture as somebody without a role would have it (`public`): his radius, no eyes of the beast, nothing `hidden`. None while the
/// view is down.
pub fn public(crew_radius: f32, glove: Option<Color>, hidden: Hidden) -> Option<RenderTexture> {
    let (true, Some(v), Some(w), Some(rides)) = (up(), S.view.get(), world::current(), S.rides.borrow().clone()) else { return None };
    let (showing, picture, aspect) = render::stage(|s| (s.showing, *s.picture, s.aspect));
    if !showing || !picture.alive() { return None; }
    let (own, most) = S.radius.get();
    let radius = own.min(crew_radius).clamp(0.6, 12.0);
    let hand = glove.unwrap_or(v.hand);
    let same = [(hand.r, v.hand.r), (hand.g, v.hand.g), (hand.b, v.hand.b)].iter().all(|(a, b)| (a - b).abs() < 0.01);
    if !v.predator && radius > own - 0.01 && same && !any_private(hidden) { return Some(picture); }
    let r = Reach::of(radius, most, settings::TORCH.get());
    let v = View { predator: false, hand, torch_range: r.torch, torch_power: r.power, sight: r.sight, person_range: r.person, ..v };
    let to = render::stage(|s| s.public());
    draw(&w, &rides, Frame::new(v, &w, aspect, S.step.get()), Reach::of(radius, most, 13.0), Some(hidden), to);
    Some(to)
}
fn any_private(hidden: Hidden) -> bool { marks::any_private(hidden) || people::any_private(hidden) || things::any_private(hidden) }
