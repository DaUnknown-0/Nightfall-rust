//! What Nightfall asks Unknown's Collection: the night of the Werewolf, and the few marks that hang on names, which nobody can read in the first
//! person. In this DLL it answers by itself, the one in C# is asked by the names of its classes (the classes in the loader of the Rust version are
//! named the same). Without it nobody is the Werewolf.
use crate::prelude::*;
use common::collection as here;
use il2::host::Thunk;

fn there() -> bool {
    static T: MainCell<Cell<Option<bool>>> = MainCell::new(Cell::new(None));
    !il2::own::active() && T.get().unwrap_or_else(|| {
        let t = guard(|| Thunk::new("sget|UnknownsCollection.Werewolf|active").get()).is_ok();
        T.set(Some(t));
        if !t { info!("Unknown's Collection is not there: no night of the Werewolf, only \"Always\" brings the view up."); }
        t
    })
}
macro_rules! ask { ($else:expr; $($thunk:tt)*) => { if there() { guard(|| thunk!($($thunk)*)).unwrap_or($else) } else { $else } }; }

/// Somebody is the Werewolf in this round.
pub fn werewolf_in_round() -> bool { if here::here() { here::holder("werewolf").is_some() } else { ask!(false; "sget|UnknownsCollection.Werewolf|active" => bool) } }
/// The Werewolf, while he is the beast.
pub fn beast() -> Option<PlayerControl> {
    if here::here() { return here::beast(); }
    if !(werewolf_in_round() && ask!(false; "sget|UnknownsCollection.Werewolf|wolfForm" => bool)) { return None; }
    ask!(PlayerControl::NULL; "sget|UnknownsCollection.Werewolf|werewolf" => PlayerControl).live()
}
/// The lights are out because of him: he is the beast, or he howled.
pub fn night() -> bool {
    if here::here() { return here::ask("Werewolf", "WolfDarkActive"); }
    werewolf_in_round() && (ask!(false; "sget|UnknownsCollection.Werewolf|wolfForm" => bool) || ask!(false; "sget|UnknownsCollection.Werewolf|howlNight" => bool))
}
/// In the lobby: can there be one? His option in The Other Roles.
pub fn werewolf_possible() -> bool {
    guard(|| tor::CustomOption::options().to_vec().iter().any(|o| o.id() == 1551 && o.selection() > 0)).unwrap_or(false)
}

/// The local player is the Witness: the name of the killer he saw is red for him.
pub fn i_am_witness() -> bool {
    let Some(me) = now::me() else { return false };
    if here::here() { return here::holder("witness").is_some_and(|w| w.same(me)); }
    ask!(false; "sget|UnknownsCollection.Witness|active" => bool) && ask!(PlayerControl::NULL; "sget|UnknownsCollection.Witness|witness" => PlayerControl).same(me)
}
/// Who hears the fuse of the bomb of the Maniac. (In this DLL.)
static CARRIER: MainCell<Cell<u8>> = MainCell::new(Cell::new(255));
il2::on_load! { here::on_deed(|d| match d.what {
    here::What::BombNoticed => CARRIER.set(d.on),
    here::What::BombGiven if d.on != CARRIER.get() => CARRIER.set(255),
    here::What::BombGone => CARRIER.set(255),
    _ => {}
}); }
/// The local player carries the bomb and knows it. Nobody else is told, in the view from above neither: it hangs on his own name.
pub fn i_carry_the_bomb() -> bool {
    let Some(me) = now::me() else { return false };
    if here::here() { return CARRIER.get() == me.PlayerId() && here::holder("maniac").is_some(); }
    ask!(false; "sget|UnknownsCollection.Maniac|bombDetected" => bool) && ask!(PlayerControl::NULL; "sget|UnknownsCollection.Maniac|bombCarrier" => PlayerControl).same(me)
}
