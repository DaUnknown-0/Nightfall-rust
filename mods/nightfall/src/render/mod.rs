//! The picture: a map package from the disk to the graphics card, and the light in it.
pub mod archive;
pub mod eye;
pub mod frame;
pub mod gpu;
pub mod hand;
pub mod light;
pub mod math;
pub mod package;
pub mod shapes;
pub mod stage;
pub mod world;

use il2::prelude::*;
static LOOKS: MainCell<RefCell<Option<gpu::Looks>>> = MainCell::new(RefCell::new(None));
/// The materials. Only plain engine calls inside, they do not come back here.
pub fn looks<R>(f: impl FnOnce(&mut gpu::Looks) -> R) -> R { f(LOOKS.borrow_mut().get_or_insert_default()) }
static STAGE: MainCell<RefCell<Option<stage::Stage>>> = MainCell::new(RefCell::new(None));
/// Targets, sheet and small shapes; made at the first use.
pub fn stage<R>(f: impl FnOnce(&mut stage::Stage) -> R) -> R {
    let mut s = STAGE.borrow_mut();
    if s.as_ref().is_some_and(|s| !s.whole()) { if let Some(mut old) = s.take() { old.release(); } }
    f(s.get_or_insert_with(stage::Stage::new))
}
/// The same, but only when there is one.
pub fn with_stage(f: impl FnOnce(&mut stage::Stage)) { if let Some(s) = STAGE.borrow_mut().as_mut() { f(s) } }
