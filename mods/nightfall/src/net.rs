//! Channel 231: who has Nightfall with the same package, and the flares. The bytes are those of the C# mod:
//!   `player id, string "key:checksum"` (empty without a package), and `0xFE, string (the same), 1, float x, float y` for a flare.
//! With "RequireEveryone" the view stays down for all until everybody has said the same package; the host reads who is missing, in the lobby
//! already. A guest without Nightfall never answers.
use crate::prelude::*;
use crate::{collection, flares, maps, options, packages};
use common::payload::{Payload, Res};
use std::collections::BTreeMap;

const CHANNEL: u8 = 231;
/// No player has this number.
const FLARE: u8 = 0xFE;
const THROWN: u8 = 1;
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Flying { pub at: Vector2 }
#[derive(PartialEq, Debug)]
enum Message { World(String), Flare(Flying), Other }

/// What everybody has said about his package. One's own is in there too.
struct State { said: RefCell<BTreeMap<u8, String>>, last: RefCell<String>, spoke: Cell<f32>, first: Cell<Option<f32>>, told: Cell<bool>, looked: Cell<f32>, /** When somebody came last */ arrived: Cell<f32>, fits: Cell<(f32, bool)>, line: RefCell<(f32, String)> }
static S: MainCell<State> = MainCell::new(State { said: RefCell::new(BTreeMap::new()), last: RefCell::new(String::new()), spoke: Cell::new(f32::MIN), first: Cell::new(None), told: Cell::new(false), looked: Cell::new(f32::MIN), arrived: Cell::new(f32::MIN), fits: Cell::new((f32::MIN, false)), line: RefCell::new((f32::MIN, String::new())) });
fn stale() { S.fits.set((f32::MIN, false)); S.line.borrow_mut().0 = f32::MIN; }

pub fn open() { rpc::register_legacy(CHANNEL, received); }
fn read(p: &mut Payload) -> Res<Message> {
    if p.byte()? != FLARE { return Ok(Message::World(if p.remaining() > 0 { p.string(200).unwrap_or_default() } else { String::new() })); }
    p.string(200)?;
    Ok(if p.byte()? == THROWN { Message::Flare(Flying { at: v2(p.float()?, p.float()?) }) } else { Message::Other })
}
/// Whatever number is written in it, a message counts for whoever sent it.
fn received(r: MessageReader, sender: PlayerControl) {
    if !sender.alive() { return; }
    match Payload::peek(r).and_then(|mut p| read(&mut p)) {
        Ok(Message::World(w)) => {
            let new = S.said.borrow_mut().insert(sender.PlayerId(), w.clone()) != Some(w);
            if new { stale(); }
        }
        Ok(Message::Flare(f)) => flares::received(sender, f),
        _ => {}
    }
}
pub fn send_flare(at: Vector2) {
    let world = my_world();
    if rpc::can_send() { rpc::send_raw(CHANNEL, -1, |w| { w.Write_Byte(FLARE); w.Write_String(&*world); w.Write_Byte(THROWN); w.Write_Single(at.x); w.Write_Single(at.y); }); }
}

/// The package this player has for the map that is played, or chosen in the lobby.
fn my_world() -> String {
    if !settings::ON.get() { return String::new(); }
    if now::ship() { maps::key().map(|k| packages::identity(&k)) } else { maps::chosen().map(|k| packages::identity(&k)) }.unwrap_or_default()
}
fn say(world: String) {
    let Some(me) = now::me() else { return };
    let id = me.PlayerId();
    S.spoke.set(engine::time());
    if rpc::can_send() { rpc::send_raw(CHANNEL, -1, |w| { w.Write_Byte(id); w.Write_String(&*world); }); }
    S.said.borrow_mut().insert(id, world.clone());
    *S.last.borrow_mut() = world;
    stale();
}
/// Everybody who counts.
fn everybody() -> Vec<PlayerControl> { now::players().into_iter().filter(|p| now::data(*p).is_some_and(|d| !d.Disconnected())).collect() }

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Why { Silent, NoPackage, Other }
fn why(said: Option<&str>, mine: &str) -> Option<Why> {
    match said { None => Some(Why::Silent), Some("") => Some(Why::NoPackage), Some(w) if !mine.is_empty() && w != mine => Some(Why::Other), _ => None }
}
fn missing(mine: &str) -> Vec<(Why, String)> {
    let said = S.said.borrow();
    let mut l: Vec<_> = everybody().into_iter().filter_map(|p| Some((why(said.get(&p.PlayerId()).map(String::as_str), mine)?, now::data(p)?.PlayerName().to_string()))).collect();
    l.sort();
    l
}
/// "not active at A, B; map package missing at C; other package version at D". `between`: what stands between two reasons.
fn reasons(missing: &[(Why, String)], silent: &str, between: &str) -> String {
    [(Why::Silent, silent), (Why::NoPackage, "map package missing at"), (Why::Other, "other package version at")].iter().filter_map(|(w, text)| {
        let who: Vec<&str> = missing.iter().filter(|m| m.0 == *w).map(|m| m.1.as_str()).collect();
        (!who.is_empty()).then(|| format!("{text} {}", who.join(", ")))
    }).collect::<Vec<_>>().join(between)
}
/// Everybody can have the view on this map. Looked at four times a second, and when something has changed.
pub fn all_ready() -> bool {
    let now = engine::unscaled_time();
    if !(0.0..0.25).contains(&(now - S.fits.get().0)) {
        let mine = my_world();
        let alone = !settings::REQUIRE_EVERYONE.get() || now::free_play();
        S.fits.set((now, !mine.is_empty() && (alone || missing(&mine).is_empty())));
    }
    S.fits.get().1
}

/// A line in the chat, only on this computer.
fn chat(text: &str) {
    let (Some(me), Some(chat)) = (now::me().filter(|_| now::am_host()), now::hud().and_then(|h| h.Chat().live())) else { return };
    let _ = guard(|| chat.AddChat(me, text, true));
}
/// Would the view come up in this round if everybody had it?
fn wanted_this_round() -> bool { match options::mode() { options::Mode::Always => true, options::Mode::Werewolf => collection::werewolf_in_round(), options::Mode::Never => false } }
/// While a map stands. Only the first few seconds can still be missing answers.
pub fn tick() {
    if now::me().is_none() || !settings::ON.get() { return; }
    let now = engine::time();
    if (0.0..0.25).contains(&(now - S.looked.get())) { return; }
    S.looked.set(now);
    let world = my_world();
    if !(0.0..5.0).contains(&(now - S.spoke.get())) || *S.last.borrow() != world {
        if S.first.get().is_none() { S.first.set(Some(now)); }
        say(world.clone());
    }
    let since = now - S.first.get().unwrap_or(now);
    if S.told.get() || since < 6.0 || now - S.spoke.get() > 1.0 || !now::am_host() || now::free_play() || !settings::REQUIRE_EVERYONE.get() || !wanted_this_round() || all_ready() { return; }
    S.told.set(true);
    let line = if maps::key().is_none_or(|k| !packages::known(&k)) { "this map has no first-person world, the view stays off here".into() } else {
        format!("the first-person view stays off for now: {}", reasons(&missing(&world), "not active at", "; "))
    };
    warning!("{line}.");
    chat(&format!("Nightfall: {line}."));
}
/// A new round: everybody is asked anew whether the host has to read something.
pub fn round() { S.looked.set(f32::MIN); S.first.set(None); S.spoke.set(f32::MIN); S.told.set(false); stale(); }
fn forget_all() { S.said.borrow_mut().clear(); S.last.borrow_mut().clear(); round(); }

patch! { JOINED = AmongUsClient::M_OnGameJoined, (this: AmongUsClient, code: Str); postfix { forget_all(); S.arrived.set(engine::time()); crate::state::joined(); } }
patch! { ARRIVED = AmongUsClient::M_OnPlayerJoined, (this: AmongUsClient, who: ClientData); postfix { S.arrived.set(engine::time()); } }
patch! { LEFT = AmongUsClient::M_OnPlayerLeft, (this: AmongUsClient, who: ClientData, reason: DisconnectReasons); postfix {
    if let Some(p) = if who.is_null() { None } else { who.Character().live() } { S.said.borrow_mut().remove(&p.PlayerId()); stale(); }
} }

// ---- the lobby

/// The view is going to be used with what the host has set.
fn wanted_in_lobby() -> bool { match options::mode() { options::Mode::Always => true, options::Mode::Werewolf => collection::werewolf_possible(), options::Mode::Never => false } }
patch! { LOBBY = GameStartManager::M_Update, (this: GameStartManager); postfix @LOW {
    if !now::lobby() || now::me().is_none() || !settings::ON.get() { return; }
    let now = engine::time();
    static LOOKED: MainCell<Cell<f32>> = MainCell::new(Cell::new(f32::MIN));
    if !(0.0..0.25).contains(&(now - LOOKED.get())) {
        LOOKED.set(now);
        // whoever has just come has not heard it; a change is said at once, and everything again after a while
        let since = now - S.spoke.get();
        let world = my_world();
        if *S.last.borrow() != world || S.arrived.get() >= S.spoke.get() && since > 1.0 || !(0.0..10.0).contains(&since) { say(world); }
    }
    if !now::am_host() || !settings::REQUIRE_EVERYONE.get() || this.startState() == GameStartManager_StartingStates::Countdown { return; }
    if now - S.line.borrow().0 >= 0.5 || S.line.borrow().0 > now {
        let l = if wanted_in_lobby() { warning() } else { String::new() };
        *S.line.borrow_mut() = (now, l);
    }
    let line = S.line.borrow().1.clone();
    if !line.is_empty() { common::handshake::show(this, "Nightfall", || format!("<color=#B18CFF>{line}</color>")); }
} }
/// Who keeps the view from coming up, for the host. A guest with the C# mod speaks only once a round has begun.
fn warning() -> String {
    let Some(key) = maps::chosen() else { return "Nightfall: no first-person view\non this map".into() };
    if !packages::known(&key) { return "Nightfall: no first-person view\non this map".into(); }
    if let Some(p) = packages::loading(&key) { return format!("Nightfall: loading the package\nof this map ({p} %)"); }
    let mine = packages::identity(&key);
    if mine.is_empty() { return "Nightfall: no first-person view\nmap package missing here".into(); }
    // whoever has just come needs a moment to answer
    if everybody().len() < 2 || (0.0..5.0).contains(&(engine::time() - S.arrived.get())) { return String::new(); }
    let missing = missing(&mine);
    if missing.is_empty() { String::new() } else { format!("Nightfall: no first-person view\n{}", reasons(&missing, "missing or older at", "\n")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bytes(parts: &[&[u8]]) -> Message { read(&mut Payload::new(&parts.concat())).unwrap_or(Message::Other) }
    #[test]
    fn messages_as_in_csharp() {
        assert_eq!(bytes(&[&[3, 10], b"skeld:0123"]), Message::World("skeld:0123".into()));
        assert_eq!((bytes(&[&[3, 0]]), bytes(&[&[3]])), (Message::World("".into()), Message::World("".into())));
        let f = [&[FLARE, 1][..], b"x", &[1], &1.5f32.to_le_bytes(), &(-2.0f32).to_le_bytes()];
        assert_eq!(bytes(&f), Message::Flare(Flying { at: v2(1.5, -2.0) }));
        assert_eq!((bytes(&[&[FLARE, 0, 2]]), bytes(&[&[FLARE, 0, 1, 0]]), bytes(&[&[FLARE, 0, 1], &f32::NAN.to_le_bytes(), &[0; 4]])), (Message::Other, Message::Other, Message::Other));
    }
    #[test]
    fn who_is_missing() {
        assert_eq!([why(None, "a"), why(Some(""), "a"), why(Some("b"), "a"), why(Some("a"), "a"), why(Some("b"), "")], [Some(Why::Silent), Some(Why::NoPackage), Some(Why::Other), None, None]);
        let m = |w, n: &str| (w, n.to_string());
        assert_eq!(reasons(&[m(Why::Silent, "A"), m(Why::Silent, "B"), m(Why::NoPackage, "C"), m(Why::Other, "D")], "not active at", "; "), "not active at A, B; map package missing at C; other package version at D");
        assert_eq!(reasons(&[], "x", "; "), "");
    }
}
