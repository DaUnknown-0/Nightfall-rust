//! The pictures of the security cameras must not show the sheet of the view, nor what the UI hides on layer 31.
use crate::prelude::*;
use crate::view;

const OURS: i32 = 1 << 1 | 1 << 31;
static OPEN: MainCell<Held<Minigame>> = MainCell::new(Held::new(Minigame::NULL));
static FRAMES: MainCell<Cell<u32>> = MainCell::new(Cell::new(0));
pub fn tick() {
    let game = if view::up() { Minigame::Instance() } else { Minigame::NULL };
    if !game.alive() { OPEN.set(Minigame::NULL); return; }
    if !OPEN.get().same(game) {
        OPEN.set(game);
        let o = game.obj();
        let any = !o.cast::<SurveillanceMinigame>().is_null() || !o.cast::<PlanetSurveillanceMinigame>().is_null() || !o.cast::<FungleSurveillanceMinigame>().is_null();
        FRAMES.set(if any { 0 } else { u32::MAX });
    }
    // some cameras are only made while the screen opens
    let n = FRAMES.get();
    if n > 30 { return; }
    FRAMES.set(n + 1);
    if n > 3 && n % 10 != 0 { return; }
    for c in game.gameObject().all_in_children::<Camera>(true).iter().filter(|c| c.alive()) { let mask = c.cullingMask(); if mask & OURS != 0 { c.set_cullingMask(mask & !OURS); } }
}
