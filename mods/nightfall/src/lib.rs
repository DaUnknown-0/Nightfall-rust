//! Nightfall: the round in the first person, while the werewolf hunts or all the time. Everything in the picture comes from a package made of
//! the map (`render`); who and what can be seen in it follows from the rules of the round alone, the same for everybody.
mod collection;
mod cameras;
mod controls;
mod flares;
mod keys;
mod maps;
mod marks;
mod net;
mod options;
mod packages;
mod people;
mod photo;
mod public;
pub mod render;
mod rides;
mod scene;
mod settings;
mod state;
#[cfg(debug_assertions)]
mod test;
mod things;
mod torches;
mod view;

mod prelude {
    pub(crate) use crate::{settings, VERSION};
    pub(crate) use common::{now, rpc};
    pub(crate) use game::{engine, *};
    pub(crate) use il2::prelude::*;
    pub(crate) use std::rc::Rc;
}
/// The test build notes how long the part that ends here took (`nf_times`).
#[cfg(not(debug_assertions))]
#[inline(always)]
fn lap(_: &'static str) {}
#[cfg(debug_assertions)]
use test::lap;

use common::version::Version;
use prelude::*;

pub const NAME: &str = "Nightfall";
pub const GUID: &str = "com.tormod.nightfall";
pub const VERSION: Version = Version(il2::version(include_str!("../version.txt")));

pub fn load() {
    let enabled = Setting::bind("General", "Enabled", true, "Whether this mod is loaded at all. Kept separate from the feature-level `Nightfall.Enabled` above so the Mod Manager's own enable/disable switch (which needs a restart either way) does not fight with a toggle meant to be flipped mid-session.");
    let on = enabled.get();
    il2::host::register_in_manager(&enabled, on, Color::rgb(0.68, 0.36, 0.95), "DaUnknown-0", "Nightfall", VERSION.0);
    if !on { info!("Disabled in config, the rest is skipped."); return; }
    options::create();
    common::guest_options::guard_them("Nightfall");
    net::open();
    public::offer();
    if let Err(e) = guard(settings::rows) { warning!("no switches in the Mod Options: {e}"); }
    common::collective::show(GUID, || Some(format!("<color=#B18CFF>{NAME}</color> v{}", VERSION.rich())));
    info!("{} patches. F9 forces the view on for testing (freeplay and host).", il2::hook::install_all());
}
