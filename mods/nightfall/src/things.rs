//! What stands in the world besides people: traps, garlic, portals, bombs, footprints and whatever else a mod puts on the map. Nobody tells
//! Nightfall about them; every object at the top of the scene that shows a sprite counts, apart from the map, the HUD and the players.
//!
//! They follow the rule for people (range and light), so nothing in the dark gives itself away; only what really shines is seen from afar.
use crate::photo::{bounds, lasting, shows, Lens, Parts, Photo, Print, LAYER};
use crate::prelude::*;
use crate::render::{frame::Figure, math::*};
use crate::scene::{Hidden, Scene};
use std::collections::HashMap;

const SCAN: f32 = 0.5;
const REFRESH: f32 = 0.2;
/// Shown at once: the nearest ones, and of those not more than so many footprints.
const MOST: usize = 64;
const TRACKS: usize = 24;
/// Larger ones are a backdrop.
const LARGEST: f32 = 8.0;
const LENS: Lens = Lens(128.0, 192);
const FAINT: f32 = 0.06;

/// Layers of the UI, and the one of the photos
fn ui(layer: i32) -> bool { matches!(layer, 5 | 15 | LAYER) }
/// One of a trail: many of them, and each tells little.
fn is_track(name: &str) -> bool { ["Footprint", "UC_MudPrint", "ColdCase_Footprint"].iter().any(|n| name.starts_with(n)) }
/// Shines by itself: electric arcs, the portal, lanterns, candles and circles of the summonings, fireworks.
fn shines(name: &str) -> bool {
    ["Tesla", "Portal", "WerewolfFlare", "PumpkinLantern", "Ritual", "Summon", "ColdCase_WinterSummon", "CastielWings", "Atlas_Fireworks_", "Atlas_Firefly_", "Atlas_Lantern_", "Atlas_Laser_"].iter().any(|n| name.starts_with(n))
}
/// What the Illusionist of Unknown's Collection sends out. It counts as a person, see `people`.
const COPY: &str = "IllusionistClone";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Thing, Shining, Track, /** Of the Security Guard */ Camera }
struct Entry {
    root: Gc<GameObject>, kind: Kind, parts: Parts, photo: Photo,
    /** Without what is private */ clean: Photo, private_at: Option<f32>,
    /** Middle and foot, last time it was measured; far ones are measured only now and then */ at: Vector2, measured: f32,
    distance: f32, chosen: bool, seen: u32,
}
#[derive(Default)]
struct State { entries: HashMap<usize, Entry>, /** The chosen ones, by address */ live: Vec<usize>, scans: u32, scanned: f32, copy: Gc<GameObject> }
static S: MainCell<RefCell<Option<State>>> = MainCell::new(RefCell::new(None));
pub fn reset() { if let Some(s) = S.take() { for mut e in s.entries.into_values() { e.release(); } } }
/// The copy the Illusionist sent out
pub fn copy() -> Option<GameObject> { S.borrow().as_ref().and_then(|s| s.copy.live()) }

struct Box2 { at: Vector2, depth: f32, alpha: f32 }
impl Entry {
    fn release(&mut self) { self.photo.release(); self.clean.release(); }
    /// The sprites one can see, and where they are. None: nothing to see, or too large.
    fn measure(&mut self, hide: Option<Hidden>) -> Option<(Vec<SpriteRenderer>, Box2)> {
        self.measured = engine::time();
        let parts: Vec<_> = self.parts.shown().into_iter().filter(|r| r.color().a >= FAINT && hide.is_none_or(|h| !h(r.up()))).collect();
        let (lo, hi) = bounds(&parts)?;
        if hi.x - lo.x > LARGEST || hi.y - lo.y > LARGEST { return None; }
        let (mut depth, mut alpha) = (0.0, 0.0f32);
        for r in &parts { depth += engine::position(Obj(r.transform().0)).z; alpha = alpha.max(r.color().a); }
        let at = v2((lo.x + hi.x) * 0.5, lo.y);
        self.at = at;
        let depth = depth / parts.len() as f32;
        Some((parts, Box2 { at, depth, alpha }))
    }
    fn private(&mut self, hidden: Hidden) -> bool {
        let now = engine::time();
        if self.parts.iter().any(|r| shows(r) && hidden(r.up())) { self.private_at = Some(now); }
        self.private_at.is_some_and(|at| (0.0..2.0 * REFRESH + 0.1).contains(&(now - at)))
    }
}

/// What a new object is. None: nothing for this view.
fn kind_of(o: GameObject, cameras: &[SurvCamera]) -> Option<Kind> {
    let n = o.name().to_string();
    if n == "Arrow" || n.starts_with("Nightfall") || o.get::<Camera>().alive() || o.get::<PlayerControl>().alive() || o.get::<DeadBody>().alive() || o.get::<PetBehaviour>().alive() { return None; }
    Some(if is_track(&n) { Kind::Track } else if shines(&n) { Kind::Shining } else if cameras.iter().any(|c| c.gameObject().same(o)) { Kind::Camera } else { Kind::Thing })
}
/// The cameras a Security Guard has put up, from the lists of The Other Roles: before the meeting only he sees them.
fn guard_cameras() -> Vec<SurvCamera> {
    let mut all: Vec<SurvCamera> = guard(|| tor::TORMapOptions::camerasToAdd().to_vec()).unwrap_or_default();
    if let Some(ship) = ShipStatus::Instance().live() { all.extend(ship.AllCameras().iter().filter(|c| c.alive() && c.CamName().to_string().starts_with("Security Camera "))); }
    all.retain(|c| c.alive());
    all
}
impl State {
    fn scan(&mut self, eye: Vector2) {
        let now = engine::time();
        self.scanned = now;
        self.scans += 1;
        let ship = ShipStatus::Instance().live().map(|s| s.gameObject());
        let hud = now::hud().map(|h| h.transform().root().gameObject());
        let scene = scene_now();
        let cameras = guard_cameras();
        let mut all = scene_roots(scene);
        // and the objects that outlive a scene
        let own = lasting().scene();
        if own.m_Handle != scene.m_Handle { all.extend(scene_roots(own)); }
        // a camera may hang below something else
        for c in &cameras { let o = c.gameObject(); if !all.iter().any(|a| a.same(o)) { all.push(o); } }
        self.copy = Gc::default();
        for o in all {
            if !o.alive() || !o.activeInHierarchy() || ship.is_some_and(|s| s.same(o)) || hud.is_some_and(|h| h.same(o)) { continue; }
            let key = o.0 as usize;
            let known = self.entries.get(&key).is_some_and(|e| e.root.same(o) && e.root.alive());
            if !known {
                if o.name().to_string() == COPY { self.copy = Gc::new(o); continue; }
                let Some(kind) = kind_of(o, &cameras) else { continue };
                if let Some(mut old) = self.entries.remove(&key) { old.release(); }
                self.entries.insert(key, Entry { root: Gc::new(o), kind, parts: Parts::none(), photo: Photo::NONE, clean: Photo::NONE, private_at: None, at: Vector2::ZERO, measured: f32::MIN, distance: 0.0, chosen: false, seen: 0 });
            }
            let e = self.entries.get_mut(&key).unwrap();
            e.seen = self.scans;
            // a footprint is one sprite that never changes
            if e.kind != Kind::Track || e.parts.at == f32::MIN { e.parts.set(o.all_in_children::<SpriteRenderer>(false).iter().filter(|r| r.alive() && !ui(r.gameObject().layer()))); }
            e.chosen = e.measure(None).is_some();
            e.distance = (e.at - eye).magnitude();
        }
        let scans = self.scans;
        self.entries.retain(|_, e| { let stays = e.seen == scans || e.root.alive() && scans - e.seen < 8; if !stays { e.release(); } else if e.seen != scans { e.chosen = false; } stays });
        let mut list: Vec<(usize, f32, Kind)> = self.entries.iter().filter(|(_, e)| e.chosen).map(|(k, e)| (*k, e.distance, e.kind)).collect();
        choose(&mut list);
        self.live = list.into_iter().map(|l| l.0).collect();
        for (k, e) in &mut self.entries { e.chosen = self.live.contains(k); if !e.chosen { e.release(); } }
    }
}
/// The nearest first, footprints behind everything else and only some of them.
fn choose<K>(list: &mut Vec<(K, f32, Kind)>) {
    let track = |k: Kind| (k == Kind::Track) as u8;
    list.sort_by(|a, b| track(a.2).cmp(&track(b.2)).then(a.1.total_cmp(&b.1)));
    let others = list.iter().filter(|l| l.2 != Kind::Track).count();
    list.truncate((others + TRACKS).min(MOST));
}

pub fn collect(s: &Scene, into: &mut Vec<Figure>) {
    let mut state = S.borrow_mut();
    let state = state.get_or_insert_default();
    let now = engine::time();
    if s.hidden.is_none() && !(0.0..SCAN).contains(&(now - state.scanned)) { state.scan(s.f.view.at); }
    let (person, far, mut budget) = (s.f.view.person_range, s.f.fog_end.min(s.rule.sight), 2);
    for key in &state.live {
        let Some(e) = state.entries.get_mut(key).filter(|e| e.root.alive() && e.root.activeInHierarchy()) else { continue };
        let reach = if e.kind == Kind::Shining { far } else { person };
        // nothing gets here within a moment from so far away
        if s.distance(e.at) > reach + 3.0 && (0.0..0.25).contains(&(now - e.measured)) { continue; }
        let private = s.hidden.filter(|h| e.private(h));
        let Some((parts, b)) = e.measure(private) else { continue };
        if b.alpha <= FAINT || s.distance(b.at) > reach { continue; }
        let ground = s.ground(b.at);
        let Some(seen) = (if e.kind == Kind::Shining { s.sees_shining(b.at, ground) } else { s.sees_thing(b.at, ground) }) else { continue };
        let own = s.hidden.is_none();
        let photo = if private.is_some() { &mut e.clean } else { &mut e.photo };
        if (own || private.is_some()) && (budget > 0 || !photo.whole()) && photo.due(REFRESH) {
            let mut p = Print::new();
            p.sprites(&parts);
            if photo.update(&parts, None, p.value(), LENS, false) { budget -= 1; }
        }
        if !photo.whole() { continue; }
        // in front of everything else: it hangs in the air. A camera hangs on the wall.
        let lift = match e.kind { Kind::Camera => 1.35, _ if b.depth < -0.5 => 0.45, _ => 0.0 };
        into.push(Figure::new(b.at, ground + lift, photo.w, photo.h, photo.picture(), s.shade(Color::WHITE, &seen, false).alpha(clamp01(b.alpha))));
        if into.len() > 220 { break; }
    }
}
/// Would the public picture have to leave something out here?
pub fn any_private(hidden: Hidden) -> bool {
    let mut state = S.borrow_mut();
    let Some(s) = state.as_mut() else { return false };
    let mut any = false;
    for key in &s.live { if let Some(e) = s.entries.get_mut(key).filter(|e| e.root.alive() && e.root.activeInHierarchy()) { any |= e.private(hidden); } }
    any
}
#[cfg(debug_assertions)]
pub fn report() -> String {
    let s = S.borrow();
    let Some(s) = s.as_ref() else { return "nothing".into() };
    let mut l: Vec<_> = s.live.iter().filter_map(|k| s.entries.get(k)).map(|e| format!("{} {:?} {:.1} away, photo {}", if e.root.alive() { e.root.name().to_string() } else { "gone".into() }, e.kind, e.distance, e.photo.whole())).collect();
    l.insert(0, format!("{} of {} chosen, copy {}", s.live.len(), s.entries.len(), s.copy.alive()));
    l.join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kinds() {
        assert!(["Footprint", "UC_MudPrint", "ColdCase_Footprint(Clone)"].iter().all(|n| is_track(n)) && !is_track("Trap"));
        assert!(["TeslaSparks", "Portal", "PortalAnimationFG", "RitualCandle_3", "SummonBeing", "PumpkinLanterns"].iter().all(|n| shines(n)));
        assert!(["Garlic", "SaboteurTrap", "IllusionistClone", "UC_MudPrint", "ColdCase_Footprint", "JackInTheBox", "NinjaTrace"].iter().all(|n| !shines(n)));
        assert!(ui(5) && ui(15) && ui(LAYER) && !ui(0));
    }
    #[test]
    fn a_trap_goes_before_a_hundred_footprints() {
        let mut l: Vec<_> = (0..100).map(|i| (i, i as f32 * 0.1, Kind::Track)).collect();
        l.push((100, 20.0, Kind::Thing));
        l.push((101, 5.0, Kind::Shining));
        choose(&mut l);
        assert_eq!((l.len(), l[0].0, l[1].0, l[2].0, l[25].0), (26, 101, 100, 0, 23));
        let mut l: Vec<_> = (0..90).map(|i| (i, 90.0 - i as f32, Kind::Thing)).chain((90..99).map(|i| (i, 0.0, Kind::Track))).collect();
        choose(&mut l);
        assert_eq!((l.len(), l[0].0, l[63].0), (64, 89, 26));
    }
}
