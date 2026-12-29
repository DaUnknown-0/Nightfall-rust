//! What the test plans ask for ("do tormods nf_look 90 0"), only in a build with checks.
use crate::prelude::*;
use crate::render::{self, frame::View, world};
use crate::{collection, controls, flares, keys, maps, packages, photo, state, things, view};

/// Light level and eyes of the beast instead of the real ones.
static LIGHT: MainCell<Cell<Option<f32>>> = MainCell::new(Cell::new(None));
static BEAST: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));
static SEEN: MainCell<Cell<Option<View>>> = MainCell::new(Cell::new(None));

pub fn changed(v: View) -> View {
    let v = View { level: LIGHT.get().unwrap_or(v.level), predator: v.predator || BEAST.get(), ..v };
    SEEN.set(Some(v));
    v
}
/// How long every part of a frame took, since `nf_times` was asked last. The first lap of a frame is "".
static TIMES: MainCell<RefCell<(Option<std::time::Instant>, Vec<(&'static str, f64)>, u32)>> = MainCell::new(RefCell::new((None, Vec::new(), 0)));
pub fn lap(name: &'static str) {
    let (mut t, now) = (TIMES.borrow_mut(), std::time::Instant::now());
    if let (Some(from), false) = (t.0, name.is_empty()) { let us = (now - from).as_secs_f64() * 1e6; match t.1.iter_mut().find(|x| x.0 == name) { Some(x) => x.1 += us, None => t.1.push((name, us)) } }
    if name.is_empty() { t.2 += 1; }
    t.0 = Some(now);
}
fn numbers(a: &[&str]) -> Vec<f32> { a.iter().filter_map(|x| x.parse().ok()).collect() }
fn on(a: &[&str]) -> bool { a.first() == Some(&"1") }

il2::on_test! {
    "nf_force" => |a| { state::force(on(a)); "ok".into() };
    "nf_look" => |a| { let n = numbers(a); controls::look(n[0].to_radians(), n[1].to_radians()); "ok".into() };
    "nf_light" => |a| { LIGHT.set(numbers(a).first().copied().filter(|l| *l >= 0.0)); "ok".into() };
    "nf_predator" => |a| { BEAST.set(on(a)); "ok".into() };
    "nf_view" => |_| match SEEN.get() {
        Some(v) => format!("active {} ready {} key {:?} package {} eye {:.3},{:.3} h {:.3} heading {:.4} pitch {:.4} fov {:.5} light {} torch {} power {} sight {} person {} predator {} night {} mask {:?}", view::up(), world::ready(), maps::key(),
            maps::key().map(|k| packages::identity(&k)).unwrap_or_default(), v.eye_at.x, v.eye_at.y, v.eye_height, v.heading, v.pitch, v.fov, v.level, v.torch_range, v.torch_power, v.sight, v.person_range, v.predator, collection::night(), view::world_mask()),
        None => format!("active {} never seen, key {:?} package {}", view::up(), maps::key(), maps::key().map(|k| packages::identity(&k)).unwrap_or_default()),
    };
    // what the game works out for this player, and what its light holds
    "nf_radius" => |_| { let (Some(s), Some(me)) = (ShipStatus::Instance().live(), now::me()) else { return "no map".into() }; let l = me.lightSource(); format!("asked {} light {}", s.CalculateLightRadius(me.Data()), if l.alive() { l.viewDistance() } else { -1.0 }) };
    "nf_things" => |_| things::report();
    "nf_keys" => |_| keys::report();
    "nf_times" => |_| { let t = TIMES.take(); format!("{} frames, {} draws, us each: ", t.2, render::stage(|s| s.draws.count)) + &t.1.iter().map(|(n, us)| format!("{n} {:.1}", us / t.2.max(1) as f64)).collect::<Vec<_>>().join(", ") };
    "nf_flares" => |_| flares::report();
    "nf_photos" => |_| format!("{} photos, {} searches for bodies", photo::TAKEN.get(), crate::people::searches());
    // a window of the game, as the updater of our mods brings one up: 1 up, 0 away; then who has the mouse
    "nf_popup" => |a| {
        static POPUP: MainCell<Held<GenericPopup>> = MainCell::new(Held::new(GenericPopup::NULL));
        if on(a) { let Some(kind) = find_loaded::<GenericPopup>().iter().find(|p| p.alive()) else { return "none here".into() }; let p = instantiate_free(kind); p.transform().SetParent_Transform_Boolean(now::hud().map_or(Transform::NULL, |h| h.transform()), false); p.transform().set_localPosition(v3(0.0, 0.0, -400.0)); p.Show("Nightfall"); POPUP.set(p); } else if let Some(p) = POPUP.take().live() { p.Close(); }
        format!("busy {}", controls::busy())
    };
    // once from outside, as a stream tool does it: the size of the picture, and whether it is the ordinary one
    "nf_public" => |a| {
        let radius = numbers(a).first().copied().unwrap_or(f32::MAX);
        let p = common::link::nightfall_picture(radius, None, common::wire::Ask::of(&|_| false));
        if p.alive() { format!("{}x{} ordinary {}", p.width(), p.height(), p.same(render::stage(|s| *s.picture))) } else { "none".into() }
    };
}
