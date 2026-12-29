//! The players, their pets, the bodies, and the copy an Illusionist sends around, which has to look like one of them in every way.
use crate::collection;
use crate::photo::{bounds, Lens, Parts, Photo, Print};
use crate::prelude::*;
use crate::render::{frame::Figure, math::*, stage::Pictures};
use crate::scene::{Hidden, Scene};
use crate::torches::Bearer;
use std::collections::BTreeMap;

/// Seconds between two looks at somebody, near and far, and what counts as near.
const NEAR: (f32, f32) = (0.08, 6.0);
const FAR: f32 = 0.3;
/// New photos in one frame.
const BUDGET: i32 = 4;
const PERSON: Lens = Lens(220.0, 384);
const SMALL: Lens = Lens(220.0, 256);
/// How far somebody has to walk before he turns, and how fast he does.
const STEP: f32 = 0.12;
const TURN: f32 = 14.0;
/// The Illusionist's copy, among the numbers of the players.
const COPY: i32 = 256;

#[derive(Default)]
struct Person { facing: f32, from: Option<Vector2>, to: Option<f32>, left: bool, parts: Parts, photo: Photo, /** Without what is private */ clean: Photo, private_at: Option<f32>, outlined: bool, pet: Pet }
#[derive(Default)]
struct Pet { of: Held<PetBehaviour>, parts: Parts, photo: Photo }
#[derive(Default)]
struct Corpse { body: Gc<DeadBody>, parts: Parts, photo: Photo }
#[derive(Default)]
struct State { people: BTreeMap<i32, Person>, corpses: Vec<Corpse>, /** Roots of the scene, and whether there are others since the last look */ roots: i32, changed: bool, looked: f32, searches: u32 }
static S: MainCell<RefCell<Option<State>>> = MainCell::new(RefCell::new(None));
pub fn reset() {
    let Some(s) = S.take() else { return };
    for mut p in s.people.into_values() { for x in [&mut p.photo, &mut p.clean, &mut p.pet.photo] { x.release(); } }
    for mut c in s.corpses { c.photo.release(); }
}

pub fn body(p: PlayerControl) -> Option<SpriteRenderer> { p.cosmetics().live()?.currentBodySprite().live_ref()?.BodySprite().live() }
trait LiveRef: Sized { fn live_ref(self) -> Option<Self>; }
impl LiveRef for PlayerBodySprite { fn live_ref(self) -> Option<Self> { (!self.is_null()).then_some(self) } }
#[cfg(debug_assertions)]
pub fn searches() -> u32 { S.borrow().as_ref().map_or(0, |s| s.searches) }
/// Not made invisible by the game or a role.
pub fn visible(p: PlayerControl) -> bool { body(p).is_none_or(|b| b.enabled() && b.color().a > 0.15) }
fn id_of(name: &str) -> i32 { Shader::PropertyToID(name) }
/// The colour somebody wears right now.
pub fn color_of(p: PlayerControl) -> Color {
    static BODY: MainCell<Cell<i32>> = MainCell::new(Cell::new(0));
    if BODY.get() == 0 { BODY.set(id_of("_BodyColor")); }
    if let Some(m) = body(p).and_then(|b| b.sharedMaterial().live()).filter(|m| m.HasProperty(BODY.get())) {
        let c = m.GetColor_Int32(BODY.get());
        if c.a > 0.01 { return c.alpha(1.0); }
    }
    let outfit = p.CurrentOutfit();
    let id = if !outfit.is_null() { outfit.ColorId() } else { now::data(p).map_or(-1, |d| d.DefaultOutfit().ColorId()) };
    Palette::PlayerColors().iter().nth(id as usize).map_or(grey(0.7), |c| Color::from(c).alpha(1.0))
}
/// Marked as a target of one of my buttons.
fn outline(m: Material) -> f32 {
    static ID: MainCell<Cell<i32>> = MainCell::new(Cell::new(0));
    if ID.get() == 0 { ID.set(id_of("_Outline")); }
    if m.alive() && m.HasProperty(ID.get()) { m.GetFloat_Int32(ID.get()) } else { 0.0 }
}

/// Where somebody looks to, from the way he walks.
fn turn(p: &mut Person, at: Vector2, first: impl FnOnce() -> f32) {
    match p.from {
        None => (p.facing, p.from) = (first(), Some(at)),
        Some(from) => {
            let way = at - from;
            if way.sqr_magnitude() > STEP * STEP { (p.to, p.from) = (Some(way.y.atan2(way.x)), Some(at)); }
            if let Some(to) = p.to { p.facing = wrap_angle(p.facing + wrap_angle(to - p.facing) * clamp01(engine::delta_time() * TURN)); }
        }
    }
}
/// Does he look to the left on screen? Looking straight at the eye or away from it he stays as he was.
fn screen_left(p: &mut Person, heading: f32) -> bool {
    let d = p.facing.cos() * heading.sin() - p.facing.sin() * heading.cos();
    if d.abs() >= 0.2 { p.left = d < 0.0; }
    p.left
}
/// A pet stands beside its owner on screen, never inside or behind him.
fn beside(owner: Vector2, pet: Vector2, widths: f32, owner_left: bool, eye: Vector2) -> Vector2 {
    let look = owner - eye;
    if look.sqr_magnitude() < 1e-6 { return pet; }
    let look = look.normalized();
    let side = v2(look.y, -look.x);
    let off = (pet - owner).dot(side);
    let need = widths * 0.5 * 0.92;
    if off.abs() >= need { return pet; }
    let sign = if off.abs() > 0.05 { off.signum() } else if owner_left { 1.0 } else { -1.0 };
    pet + side * (sign * need - off)
}

/// Everything somebody consists of, without shadows, glows and his pet.
fn parts_of(root: GameObject, pet: PetBehaviour) -> Vec<SpriteRenderer> {
    let pet = if pet.alive() { pet.transform() } else { Transform::NULL };
    root.all_in_children::<SpriteRenderer>(true).iter().filter(|r| {
        if !r.alive() || pet.alive() && r.transform().IsChildOf(pet) { return false; }
        let n = r.name().to_string();
        !["Shadow", "Glow", "Light"].iter().any(|w| n.contains(w))
    }).collect()
}
struct Source { id: i32, root: GameObject, body: Option<SpriteRenderer>, pet: PetBehaviour, left: bool }
impl Person {
    fn photo(&mut self, x: &Source, distance: f32, budget: &mut i32) {
        let now = engine::time();
        if *budget <= 0 && self.photo.whole() || !self.photo.due(if distance < NEAR.1 { NEAR.0 } else { FAR }) { return; }
        if !(0.0..0.5).contains(&(now - self.parts.at)) { self.parts.set(parts_of(x.root, x.pet).into_iter()); }
        let shown = self.parts.shown();
        let (print, outlined) = print(&shown, x.body);
        self.outlined = outlined;
        if self.photo.update(&shown, x.body, print, PERSON, x.left) { *budget -= 1; }
    }
    /// Something of it is for the local player alone, or was a moment ago.
    fn private(&mut self, hidden: Hidden) -> bool {
        let now = engine::time();
        if self.parts.iter().any(|r| hidden(r.up())) { self.private_at = Some(now); }
        self.outlined || self.private_at.is_some_and(|at| (0.0..FAR + 0.1).contains(&(now - at)))
    }
    fn clean(&mut self, x: &Source, hidden: Hidden) -> Option<&Photo> {
        if !self.photo.whole() { return None; }
        if !self.private(hidden) { return Some(&self.photo); }
        if self.clean.due(NEAR.0) {
            let shown: Vec<_> = self.parts.shown().into_iter().filter(|r| !hidden(r.up())).collect();
            let (print, _) = print(&shown, x.body);
            self.clean.update(&shown, x.body, print, PERSON, x.left);
        }
        self.clean.whole().then_some(&self.clean)
    }
}
fn print(shown: &[SpriteRenderer], body: Option<SpriteRenderer>) -> (u64, bool) {
    let mut p = Print::new();
    p.sprites(shown);
    let mut outlined = false;
    if let Some(m) = body.and_then(|b| b.sharedMaterial().live()) {
        static IDS: MainCell<Cell<[i32; 2]>> = MainCell::new(Cell::new([0; 2]));
        if IDS.get()[0] == 0 { IDS.set(["_BodyColor", "_BackColor"].map(id_of)); }
        for id in IDS.get() { if m.HasProperty(id) { p.color(m.GetColor_Int32(id)); } }
        let o = outline(m);
        outlined = o != 0.0;
        p.add(o.to_bits());
    }
    (p.value(), outlined)
}

/// Puts everybody who can be seen into `into`. Returns who carries a torch, seen or not.
pub fn collect(s: &Scene, copy: Option<GameObject>, pics: &Pictures, into: &mut Vec<Figure>) -> Vec<Bearer> {
    let mut state = S.borrow_mut();
    let state = state.get_or_insert_default();
    let Some(me) = now::me() else { return vec![] };
    let (beast, mut budget, mut bearers) = (collection::beast(), BUDGET, Vec::new());
    for p in now::players() {
        if p.same(me) || now::data(p).is_none_or(|d| d.Disconnected() || d.IsDead()) || !visible(p) { continue; }
        let body = body(p);
        if s.hidden.is_some() && body.is_some_and(|b| s.is_hidden(b)) { continue; }
        let cos = p.cosmetics();
        let x = Source { id: p.PlayerId() as i32, root: p.gameObject(), body, pet: if cos.alive() { cos.currentPet() } else { PetBehaviour::NULL }, left: body.is_some_and(|b| b.flipX()) };
        let is_beast = beast.is_some_and(|b| b.same(p));
        let plain = || if is_beast { Color::rgb(0.35, 0.25, 0.2) } else { color_of(p) };
        let b = person(s, state.people.entry(x.id).or_default(), &x, p.GetTruePosition(), is_beast, &plain, &mut budget, pics, into);
        if !is_beast && !p.inVent() { bearers.push(b); }
    }
    if let Some(root) = copy.filter(|c| c.activeInHierarchy()) {
        let person = state.people.entry(COPY).or_default();
        if person.parts.at + 0.5 < engine::time() || !person.photo.whole() { person.parts.set(parts_of(root, PetBehaviour::NULL).into_iter()); }
        let first = person.parts.iter().next();
        if first.is_some_and(|r| r.enabled() && r.color().a > 0.15 && !s.is_hidden(r)) {
            // it stands where the body of a player would: that is a little above his feet
            let feet = self::body(me).map_or(v3(0.0, 0.36, 0.0), |b| b.transform().position() - me.GetTruePosition().xy0());
            let at = root.transform().position() - feet;
            let x = Source { id: COPY, root, body: first, pet: PetBehaviour::NULL, left: root.transform().localScale().x < 0.0 };
            let b = self::person(s, state.people.entry(COPY).or_default(), &x, at.xy(), false, &|| grey(0.7), &mut budget, pics, into);
            bearers.push(b);
        }
    } else if let Some(mut p) = state.people.remove(&COPY) { p.photo.release(); p.clean.release(); }
    crate::lap("players");
    corpses(s, state, budget, pics, into);
    bearers
}
fn person(s: &Scene, p: &mut Person, x: &Source, at: Vector2, is_beast: bool, plain: &dyn Fn() -> Color, budget: &mut i32, pics: &Pictures, into: &mut Vec<Figure>) -> Bearer {
    let v = &s.f.view;
    if s.hidden.is_none() { turn(p, at, || if x.left { std::f32::consts::PI } else { 0.0 }); }
    let ground = s.ground(at);
    let mut bearer = Bearer { id: x.id, at, facing: p.facing, shown: false };
    let Some(seen) = s.sees(at, ground) else { return bearer };
    bearer.shown = true;
    let left = screen_left(p, v.heading);
    let photo = match s.hidden { None => { p.photo(x, seen.distance, budget); p.photo.whole().then_some(&p.photo) } Some(h) => p.clean(x, h) };
    let (mut f, body_w) = match photo {
        Some(shot) => { let mut f = Figure::new(at, ground - shot.below, shot.w, shot.h, shot.picture(), s.shade(Color::WHITE, &seen, v.predator)); f.flip = left != shot.left; (f, shot.body) }
        None => { let h = if is_beast { 1.15 } else { 0.78 }; let mut f = Figure::new(at, ground, h * 0.66, h, *pics.crewmate, s.shade(plain(), &seen, v.predator)); f.flip = left; (f, h * 0.66) }
    };
    f.person = true;
    into.push(f);
    let to_eye = (v.at - at).normalized();
    if is_beast && !v.predator && p.facing.cos() * to_eye.x + p.facing.sin() * to_eye.y > 0.2 {
        let h = f.height;
        into.push(Figure::new(at + to_eye * 0.05, f.base + h * 0.66, h * 0.3, h * 0.12, *pics.glow, scaled(Color::rgb(1.0, 0.55, 0.15), 1.0 - seen.fog * 0.6)));
    }
    if let Some(shot) = p.pet.look(x.pet, seen.distance, s.hidden.is_none(), budget) {
        let ((pet, w, h, body), picture, flip) = (shot.0, shot.1, left != shot.2);
        let g = s.ground(pet);
        if let Some(seen) = s.sees(pet, g) {
            let mut f = Figure::new(beside(at, pet, body_w + body, left, v.at), g, w, h, picture, s.shade(Color::WHITE, &seen, v.predator));
            (f.flip, f.person) = (flip, true);
            into.push(f);
        }
    }
    bearer
}
type PetShot = ((Vector2, f32, f32, f32), RenderTexture, bool);
impl Pet {
    /// Where it is, its size, its photo and whether it looks to the left there.
    fn look(&mut self, pet: PetBehaviour, distance: f32, take: bool, budget: &mut i32) -> Option<PetShot> {
        if !pet.alive() || !pet.gameObject().activeInHierarchy() { return None; }
        if !self.of.get().same(pet) || !(0.0..0.5).contains(&(engine::time() - self.parts.at)) {
            self.of.set(pet);
            self.parts.set(pet.all_in_children::<SpriteRenderer>(false).iter().filter(|r| r.alive()));
        }
        let shown = self.parts.shown();
        let at = bounds(&shown).map_or_else(|| pet.transform().position().xy(), |(lo, hi)| v2((lo.x + hi.x) * 0.5, lo.y + 0.06));
        if take && (*budget > 0 || !self.photo.whole()) && self.photo.due(if distance < NEAR.1 { NEAR.0 } else { FAR }) {
            let mut p = Print::new();
            p.sprites(&shown);
            if self.photo.update(&shown, None, p.value(), SMALL, shown.first().is_some_and(|r| r.flipX())) { *budget -= 1; }
        }
        self.photo.whole().then(|| ((at, self.photo.w, self.photo.h, self.photo.body), self.photo.picture(), self.photo.left))
    }
}
fn corpses(s: &Scene, state: &mut State, mut budget: i32, pics: &Pictures, into: &mut Vec<Figure>) {
    let now = engine::time();
    if s.hidden.is_none() {
        // To look through the whole scene costs a millisecond. A new body is a new root of it, so without one there is nothing to look for.
        let roots = scene_root_count();
        if state.roots != roots { state.roots = roots; state.changed = true; }
        let since = now - state.looked;
        if !(0.0..5.0).contains(&since) || state.changed && since >= 0.25 {
            state.looked = now;
            state.changed = false;
            for b in UObject::find_all::<DeadBody>(false).iter().filter(|b| b.alive()) { if !state.corpses.iter().any(|c| c.body.same(b)) { state.corpses.push(Corpse { body: Gc::new(b), ..Default::default() }); } }
            state.searches += 1;
        }
        state.corpses.retain_mut(|c| { let stays = c.body.alive(); if !stays { c.photo.release(); } stays });
    }
    for c in state.corpses.iter_mut().filter(|c| c.body.alive() && c.body.gameObject().activeInHierarchy()) {
        let at = c.body.TruePosition();
        let ground = s.ground(at);
        let Some(seen) = s.sees(at, ground) else { continue };
        if s.hidden.is_none() && (budget > 0 || !c.photo.whole()) && c.photo.due(FAR) {
            if !(0.0..1.0).contains(&(now - c.parts.at)) { c.parts.set(c.body.all_in_children::<SpriteRenderer>(false).iter().filter(|r| r.alive())); }
            let shown = c.parts.shown();
            let mut p = Print::new();
            p.sprites(&shown);
            if c.photo.update(&shown, None, p.value(), SMALL, false) { budget -= 1; }
        }
        let f = if c.photo.whole() { Figure::new(at, ground, c.photo.w, c.photo.h, c.photo.picture(), s.shade(Color::WHITE, &seen, false)) } else { Figure::new(at, ground, 0.7, 0.4, *pics.crewmate, s.shade(Color::rgb(0.6, 0.2, 0.2), &seen, false)) };
        into.push(Figure { person: true, ..f });
    }
}
/// Would the public picture have to leave something out here?
pub fn any_private(hidden: Hidden) -> bool {
    let Some(me) = now::me() else { return true };
    let mut state = S.borrow_mut();
    let Some(state) = state.as_mut() else { return false };
    now::players().into_iter().any(|p| !p.same(me) && (body(p).is_some_and(|b| hidden(b.up())) || state.people.get_mut(&(p.PlayerId() as i32)).is_some_and(|x| x.photo.whole() && x.private(hidden))))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sides() {
        let mut p = Person { facing: std::f32::consts::PI, ..Default::default() };
        // the eye looks north: somebody walking west goes to the left
        let north = std::f32::consts::FRAC_PI_2;
        assert!(screen_left(&mut p, north));
        p.facing = north;
        assert!(screen_left(&mut p, north), "walking away he stays as he was");
        p.facing = 0.0;
        assert!(!screen_left(&mut p, north) && screen_left(&mut p, -north));
    }
    #[test]
    fn pets_stand_beside() {
        let (owner, eye) = (v2(0.0, 5.0), Vector2::ZERO);
        let at = |x: f32, left| beside(owner, v2(x, 5.2), 1.0, left, eye);
        assert!((at(0.0, true).x - 0.46).abs() < 1e-5 && (at(0.0, false).x + 0.46).abs() < 1e-5);
        assert!((at(-0.2, true).x + 0.46).abs() < 1e-5 && at(0.8, true).x == 0.8);
        assert_eq!(beside(owner, v2(0.0, 1.0), 1.0, true, owner), v2(0.0, 1.0));
    }
}
