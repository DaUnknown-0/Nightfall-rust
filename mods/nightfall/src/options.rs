//! What has to be the same for everybody: options of The Other Roles, so the host decides and sends them. Ids 1700 to 1719 belong to Nightfall.
use crate::prelude::*;
use common::opt::{Kind, Opt, With};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode { /** While the werewolf of Unknown's Collection is the beast */ Werewolf, /** The whole round */ Always, Never }
static MODE: Opt = Opt::new();
static FLARES: Opt = Opt::new();
static TORCHES: Opt = Opt::new();
static BEYOND: Opt = Opt::new();
const ALL: [i32; 4] = [1700, 1701, 1702, 1703];

/// False without The Other Roles.
pub fn create() -> bool {
    let made = guard(|| {
        MODE.choice(1700, Kind::General, "Nightfall: 3D Mode", &["Werewolf Only", "Always", "Never"], With::HEADER);
        FLARES.choice(1701, Kind::General, "Nightfall: Flares Per Player", &["Off", "1", "2", "3"], With::NONE);
        TORCHES.choice(1702, Kind::General, "Nightfall: Visible Torches", &["Off", "On"], With::NONE);
        BEYOND.choice(1703, Kind::General, "Nightfall: Torch Glow Beyond Sight", &["Off", "On"], With::NONE);
    });
    if let Err(e) = &made { warning!("the options could not be made with The Other Roles ({e}). The local config entry counts, which is NOT shared with the lobby."); }
    made.is_ok()
}
pub fn mode() -> Mode {
    if !MODE.created() { return match settings::LOCAL_MODE.get().as_str() { "Always" => Mode::Always, "Never" => Mode::Never, _ => Mode::Werewolf }; }
    match MODE.sel() { 1 => Mode::Always, 2 => Mode::Never, _ => Mode::Werewolf }
}
/// Flares for each player in a round.
pub fn flares() -> usize { FLARES.sel().clamp(0, 3) as usize }
/// The torches of the others light the world too.
pub fn torches() -> bool { TORCHES.sel() == 1 }
/// Their light is seen from further than the player himself.
pub fn beyond_sight() -> bool { BEYOND.sel() == 1 }

// The host sends all options in their order, and a client of The Other Roles stops reading at the first id he does not know. Ours stand at the
// end, so a guest without Nightfall loses only them. All mods have made theirs by now.
patch! { LAST = MainMenuManager::M_Start, (this: MainMenuManager); when { MODE.created() } postfix {
    static DONE: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));
    if DONE.replace(true) { return; }
    let list = tor::CustomOption::options();
    for id in ALL {
        let Some(at) = list.to_vec().iter().position(|o| o.id() == id).filter(|i| i + 1 < list.len()) else { continue };
        let o = list.to_vec().swap_remove(at);
        list.remove_at(at);
        list.add(&o);
    }
} }
