//! The picture of this frame once more, as a Crewmate without a role would see it, for the stream window of Unknown's Smokescreen. By the time
//! such a tool sees the view it is one flat picture and nothing can be taken out of it any more. From Rust it is asked for through
//! `common::link`, from C# through the AppDomain ("Nightfall.PublicPicture", see `Facades.cs` of the loader).
use crate::prelude::*;
use crate::{render, scene::Hidden, view};
use common::link::slot;

/// The second picture is given back after so many seconds without a question.
const KEEP: f32 = 20.0;
/// When it was drawn last.
static USED: MainCell<Cell<Option<f32>>> = MainCell::new(Cell::new(None));

pub fn offer() {
    slot::nightfall.set(Some(|| true));
    slot::nightfall_picture.set(Some(|radius, glove, hidden| picture(radius, glove, &|r| hidden.ask(r))));
    slot::nightfall_mask.set(Some(view::world_mask));
    if let Err(e) = guard(|| thunk!("call|Nightfall.PublicPicture|Offer" => (), from_net as *const () as usize as i32 => i32)) { warning!("no picture for C# mods: {e}"); }
}
fn picture(crew_radius: f32, glove: Option<Color>, hidden: Hidden) -> Texture {
    let Some(p) = view::public(crew_radius, glove, hidden) else { return Texture::NULL };
    if !p.same(render::stage(|s| *s.picture)) { USED.set(Some(engine::real_time())); }
    p.up()
}
extern "system" fn from_net(crew_radius: f32, glove: *const [f32; 3], hidden: extern "system" fn(Renderer) -> i32) -> Texture {
    let hand = unsafe { glove.as_ref() }.map(|c| Color { r: c[0], g: c[1], b: c[2], a: 1.0 });
    guard(|| picture(crew_radius, hand, &|r| hidden(r) != 0)).unwrap_or_else(|e| { error!("picture for others: {e}"); Texture::NULL })
}
/// Once in every frame.
pub fn tick() {
    if USED.get().is_some_and(|t| engine::real_time() - t > KEEP) { USED.set(None); render::with_stage(|s| s.free_public()); }
}
