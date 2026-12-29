//! Mouse and walking while the view is up. The mouse turns the head, so there is no pointer; it is given back whenever something needs one:
//! a meeting, a task, the map, a vent, the chat, every open menu (also those of our other mods), and while Alt is held.
use crate::prelude::*;
use crate::render::math::*;
use crate::view;
use std::f32::consts::PI;

const UP: f32 = 0.96;
const DOWN: f32 = -0.52;
/// Radians for a unit of the mouse, times the setting
const TURN: f32 = 0.06;
struct State { heading: Cell<f32>, pitch: Cell<f32>, /** The torch trails the head */ torch: Cell<f32>, begun: Cell<bool>, caught: Cell<bool> }
static S: MainCell<State> = MainCell::new(State { heading: Cell::new(0.0), pitch: Cell::new(0.0), torch: Cell::new(0.0), begun: Cell::new(false), caught: Cell::new(false) });
pub fn heading() -> f32 { S.heading.get() }
pub fn pitch() -> f32 { S.pitch.get() }
pub fn torch() -> f32 { S.torch.get() }

pub fn chatting() -> bool { now::hud().and_then(|h| h.Chat().live()).is_some_and(|c| c.IsOpenOrOpening()) }
/// A task, a meeting: neither looking nor walking.
fn held() -> bool { now::meeting_or_exile() || Minigame::Instance().alive() || now::me().is_some_and(|m| m.inVent()) || chatting() }
/// The windows that have been up. To look through the whole scene for one costs a millisecond.
static POPUPS: MainCell<RefCell<Vec<Gc<GenericPopup>>>> = MainCell::new(RefCell::new(Vec::new()));
patch! { POPUP = GenericPopup::M_Show, (this: GenericPopup, text: Str); postfix {
    let mut all = POPUPS.borrow_mut();
    all.retain(|p| p.alive());
    if !all.iter().any(|p| p.same(this)) { all.push(Gc::new(this)); }
} }
fn menu() -> bool { now::hud().and_then(|h| h.GameMenu().live()).is_some_and(|m| m.IsOpen()) || POPUPS.borrow().iter().any(|p| p.alive() && p.gameObject().activeInHierarchy()) }
pub fn busy() -> bool { held() || MapBehaviour::Instance().live().is_some_and(|m| m.IsOpen() || m.isActiveAndEnabled()) || common::modal::clicks_blocked() || menu() }
/// Looks where the figure looks.
pub fn face(heading: f32) { S.heading.set(wrap_angle(heading)); S.torch.set(S.heading.get()); S.pitch.set(0.0); S.begun.set(true); }
#[cfg(debug_assertions)]
pub fn look(heading: f32, pitch: f32) { face(heading); S.pitch.set(pitch); }
pub fn reset() { S.begun.set(false); let_go(); }

pub fn tick() {
    let Some(me) = now::me() else { let_go(); return };
    if !S.begun.get() { face(if crate::people::body(me).is_some_and(|b| b.flipX()) { PI } else { 0.0 }); }
    if Input::GetKey(KeyCode::LeftAlt) || Input::GetKey(KeyCode::RightAlt) || busy() { let_go(); return; }
    crate::lap("busy");
    // setting it is dear, also to what it is already
    if Cursor::lockState() != CursorLockMode::Locked { Cursor::set_lockState(CursorLockMode::Locked); }
    if Cursor::visible() { Cursor::set_visible(false); }
    crate::lap("pointer");
    S.caught.set(true);
    let k = settings::MOUSE.get() * TURN;
    let (x, y) = (Input::GetAxisRaw("Mouse X"), Input::GetAxisRaw("Mouse Y"));
    S.heading.set(wrap_angle(heading() - x * k));
    S.pitch.set((pitch() + if settings::INVERT_Y.get() { -y } else { y } * k).clamp(DOWN, UP));
    S.torch.set(wrap_angle(torch() + wrap_angle(heading() - torch()) * clamp01(engine::delta_time() * 16.0)));
}
pub fn let_go() { if S.caught.replace(false) { Cursor::set_lockState(CursorLockMode::None); Cursor::set_visible(true); } }

/// Forward is where one looks: (x, y) of the keys turned into the map.
fn turned(v: Vector2, heading: f32) -> Vector2 { let (s, c) = heading.sin_cos(); v2(v.y * c + v.x * s, v.y * s - v.x * c) }
patch! { WALK = PlayerPhysics::M_FixedUpdate, (this: PlayerPhysics); while { view::up() } postfix {
    if !settings::RELATIVE_MOVEMENT.get() || held() { return; }
    let Some(me) = now::me().filter(|m| m.moveable() && m.MyPhysics().same(this)) else { return };
    let Some(body) = this.body().live().filter(|_| now::mine(me)) else { return };
    let v = body.velocity();
    if v.sqr_magnitude() >= 1e-6 { body.set_velocity(turned(v, heading())); }
} }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn forward_is_where_one_looks() {
        let near = |a: Vector2, b: Vector2| (a - b).magnitude() < 1e-6;
        let (w, d) = (v2(0.0, 1.0), v2(1.0, 0.0));
        assert!(near(turned(w, PI * 0.5), w) && near(turned(d, PI * 0.5), d), "looking north nothing changes");
        assert!(near(turned(w, 0.0), v2(1.0, 0.0)) && near(turned(d, 0.0), v2(0.0, -1.0)) && near(turned(w, PI), v2(-1.0, 0.0)));
    }
}
