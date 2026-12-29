//! Flares: thrown with the middle mouse button, they burn for half a minute and light the room for everybody. The host sets how many each
//! player has in a round.
use crate::prelude::*;
use crate::render::{frame::Figure, light, math::*, world::Lamp};
use crate::scene::Scene;
use crate::{controls, net::Flying, options, view};
use common::net::near;

const BURNS: f32 = 30.0;
pub const RADIUS: f32 = 4.2;
const STRENGTH: f32 = 1.35;
pub const REACH: f32 = 2.6;
/// The layer of tables and the like
const THINGS: i32 = 1 << 12;
const STANDING: f32 = 0.8;
const COLOR: Color = Color::rgb(1.0, 0.42, 0.28);

struct Flare { at: Vector2, ground: f32, lit: f32, owner: u8, seed: f32, lamp: Rc<Lamp> }
static BURNING: MainCell<RefCell<Vec<Flare>>> = MainCell::new(RefCell::new(Vec::new()));
static USED: MainCell<Cell<usize>> = MainCell::new(Cell::new(0));

pub fn left() -> usize { options::flares().saturating_sub(USED.get()) }
/// A new round
pub fn reset() { BURNING.borrow_mut().clear(); USED.set(0); hide_count(); }

pub fn tick() {
    let now = engine::time();
    if !BURNING.borrow().is_empty() { BURNING.borrow_mut().retain(|f| now - f.lit <= BURNS); }
    let show = view::up() && options::flares() > 0 && !view::with_beast_eyes();
    count(show);
    if show && Input::GetKeyDown(settings::FLARE_KEY.get()) && left() > 0 && !now::i_am_dead() && !controls::busy() { throw(); }
}
pub fn throw() {
    let Some(me) = now::me() else { return };
    let (from, h) = (me.GetTruePosition(), controls::heading());
    let to = v2(h.cos(), h.sin());
    // up to the first wall, or thing in the room; what one stands at right now does not count
    let wall = light::free(from, to, REACH, light::WALLS);
    let thing = light::free(from + to * STANDING, to, REACH - STANDING, THINGS);
    let thing = if thing > 0.0 && thing < REACH - STANDING { STANDING + thing } else { REACH };
    let first = wall.min(thing);
    let reach = if first < REACH { (first - 0.3).max(0.0) } else { REACH };
    let at = from + to * reach;
    USED.set(USED.get() + 1);
    land(at, me.PlayerId());
    crate::net::send_flare(at);
    info!("flare thrown at ({:.2}, {:.2}), {} left.", at.x, at.y, left());
}
/// From somebody else. He has to be near, and to have one left.
pub fn received(sender: PlayerControl, f: Flying) {
    let allowed = options::flares();
    let owner = sender.PlayerId();
    if near(sender, f.at, REACH, 2.0) && BURNING.borrow().iter().filter(|b| b.owner == owner).count() < allowed { land(f.at, owner); }
}
fn land(at: Vector2, owner: u8) {
    let ground = view::ground(at);
    BURNING.borrow_mut().push(Flare { at, ground, lit: engine::time(), owner, seed: Random::value() * 100.0, lamp: Rc::new(Lamp::new(v3(at.x, ground + 0.35, at.y), RADIUS, STRENGTH, 0.0)) });
}
/// How brightly it burns after so many seconds: it takes fire, flickers, and gives up in the last four.
fn burn(age: f32, seed: f32, now: f32, noise: impl Fn(f32, f32) -> f32) -> f32 {
    if !(0.0..=BURNS).contains(&age) { return 0.0; }
    let mut b = clamp01(age / 0.4) * (0.88 + 0.12 * noise(now * 9.0, seed));
    let rest = BURNS - age;
    if rest < 4.0 { b *= clamp01(rest / 4.0) * if noise(now * 14.0, seed + 7.0) < 0.4 { 0.35 } else { 1.0 }; }
    b
}
impl Flare { fn burn(&self, now: f32) -> f32 { burn(now - self.lit, self.seed, now, light::noise) } }

/// Their light on a figure or a thing.
pub fn light_at(p: Vector3, now: f32) -> Color {
    let mut sum = Color::CLEAR;
    for f in BURNING.borrow().iter() {
        let d = p.distance(f.lamp.at);
        if d >= RADIUS { continue; }
        let b = f.burn(now);
        if b < 0.02 || light::blocked(flat(p), f.at) { continue; }
        let k = (1.0 - d / RADIUS).powi(2) * b * 1.6;
        sum = Color::new(sum.r + COLOR.r * k, sum.g + COLOR.g * k, sum.b + COLOR.b * k, 1.0);
    }
    sum
}
/// Whose flares burn where, for the tests.
#[cfg(debug_assertions)]
pub fn report() -> String { BURNING.borrow().iter().map(|f| format!("{} {:.2},{:.2}", f.owner, f.at.x, f.at.y)).collect::<Vec<_>>().join("; ") }
/// For the picture: the lamps with their strength right now.
pub fn lamps(now: f32) -> Vec<(Rc<Lamp>, f32)> { BURNING.borrow().iter().map(|f| (f.lamp.clone(), f.lamp.strength * f.burn(now))).collect() }
/// The burning stick, its halo and the light it throws on the ground.
pub fn figures(s: &Scene, glow: Texture2D, into: &mut Vec<Figure>) {
    for f in BURNING.borrow().iter() {
        let b = f.burn(s.now);
        let d = s.distance(f.at);
        if b < 0.02 || d > s.f.fog_end + 7.0 || light::blocked(s.f.view.at, f.at) { continue; }
        let fog = 1.0 - 0.75 * smooth(s.f.fog_end, s.f.fog_end + 7.0, d);
        let halo = b * fog * if s.f.view.predator { 0.3 } else { 1.0 };
        let mut put = |size: f32, up: f32, c: Color| { into.push(Figure::new(f.at, f.ground + up, size, size, glow, c)); into.len() - 1 };
        let pool = put(RADIUS * 1.5, 0.0, scaled(Color::rgb(COLOR.r, COLOR.g * 0.8, COLOR.b * 0.7), 0.42 * halo));
        put(1.1, -0.25, scaled(COLOR, 0.75 * halo));
        put(0.22, 0.02, scaled(Color::rgb(1.0, 0.92, 0.75), b * fog));
        into[pool].lying = true;
    }
}

// ---- how many are left, at the side of the screen

static LABEL: MainCell<Held<TextMeshPro>> = MainCell::new(Held::new(TextMeshPro::NULL));
static SHOWN: MainCell<Cell<Option<(usize, i32, i32, KeyCode)>>> = MainCell::new(Cell::new(None));
fn count(show: bool) {
    if !show { hide_count(); return; }
    let (left, w, h, key) = (left(), Screen::width(), Screen::height(), settings::FLARE_KEY.get());
    if SHOWN.get() == Some((left, w, h, key)) && LABEL.get().alive() { return; }
    let Some(hud) = now::hud() else { return };
    let Some(model) = hud.KillButton().live().and_then(|k| k.cooldownTimerText().live()) else { return };
    let t = LABEL.get().live().unwrap_or_else(|| {
        let t = instantiate(model, hud.transform());
        t.set_name("NightfallFlareCount");
        t.set_enableWordWrapping(false);
        t.set_alignment(TextAlignmentOptions::Left);
        t.transform().set_localScale(v3(0.42, 0.42, 0.42));
        LABEL.set(t);
        t
    });
    let aspect = if h > 0 { w as f32 / h as f32 } else { 16.0 / 9.0 };
    t.transform().set_localPosition(v3(-3.0 * aspect + 0.35, -0.6, -60.0));
    let name = if key == KeyCode::Mouse2 { "Middle Mouse".into() } else { key.to_string() };
    t.set_text(if left > 0 { format!("Flares: {left}  [{name}]") } else { "Flares: none left".into() });
    t.set_color(if left > 0 { Color::rgb(1.0, 0.62, 0.45) } else { Color::new(0.7, 0.7, 0.7, 0.8) });
    t.gameObject().SetActive(true);
    SHOWN.set(Some((left, w, h, key)));
}
fn hide_count() { if SHOWN.replace(None).is_some() { if let Some(t) = LABEL.get().live() { t.gameObject().SetActive(false); } } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn burns() {
        let b = |age: f32, n: f32| burn(age, 0.0, 0.0, move |_, _| n);
        assert_eq!([b(-0.1, 1.0), b(0.2, 1.0), b(10.0, 1.0), b(BURNS + 0.1, 1.0)], [0.0, 0.5, 1.0, 0.0]);
        assert!((b(28.0, 1.0) - 0.5).abs() < 1e-6 && b(28.0, 0.3) < 0.2 && b(10.0, 0.0) == 0.88);
    }
}
