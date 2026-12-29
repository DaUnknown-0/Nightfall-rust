//! When the view is up: the host's choice, the round, and whether everybody has it. Asked in every frame of a round.
use crate::options::{self, Mode};
use crate::prelude::*;
use crate::{lap, cameras, collection, controls, flares, keys, maps, net as ours, packages, public, view};

/// The picture brightens out of the dark for so long.
const FADE: f32 = 0.9;
const TRIES: u32 = 5;
struct State {
    /** F9 */ forced: Cell<bool>, up: Cell<bool>, since: Cell<f32>, /** The end screen is coming */ over: Cell<bool>,
    failed: Cell<(u32, f32)>, ship: Held<ShipStatus>, lights: Held<SwitchSystem>, lit_for: Cell<usize>, looked: Cell<f32>,
}
static S: MainCell<State> = MainCell::new(State { forced: Cell::new(false), up: Cell::new(false), since: Cell::new(0.0), over: Cell::new(false), failed: Cell::new((0, 0.0)), ship: Held::new(ShipStatus::NULL), lights: Held::new(SwitchSystem::NULL), lit_for: Cell::new(0), looked: Cell::new(0.0) });

fn clear() { view::reset(); S.forced.set(false); S.up.set(false); S.failed.set((0, 0.0)); }
/// Into a lobby
pub fn joined() { clear(); controls::reset(); S.over.set(false); S.lights.set(SwitchSystem::NULL); S.lit_for.set(0); }
#[cfg(debug_assertions)]
pub fn force(on: bool) { S.forced.set(on); }

/// Everything but the packages of the others: does this round want the view for this player right now?
fn wanted() -> bool {
    let Some(d) = now::my_data() else { return false };
    // ghosts keep the view from above
    if d.Disconnected() || d.IsDead() || !now::ship() || now::meeting_or_exile() || S.over.get() || !(now::started() || now::free_play()) { return false; }
    match options::mode() {
        // the host's word counts, also against F9
        Mode::Never => false,
        _ if S.forced.get() => true,
        _ if !settings::ON.get() => false,
        Mode::Always => !now::intro(),
        Mode::Werewolf => collection::night(),
    }
}
/// Its world is made while there is still time.
fn soon() -> bool {
    match options::mode() { Mode::Never => false, _ if S.forced.get() => true, _ if !settings::ON.get() => false, Mode::Always => now::intro() || now::started() || now::free_play(), Mode::Werewolf => collection::werewolf_in_round() }
}

fn tick() {
    let t = engine::time();
    if !(0.0..0.5).contains(&(t - S.looked.get())) { S.looked.set(t); if !view::up() && soon() && ours::all_ready() { view::prepare(); } }
    let want = wanted() && ours::all_ready();
    if !want {
        if S.up.replace(false) { view::stop(); }
        S.failed.set((0, 0.0));
    } else if !S.up.get() && view::prepare() {
        let (n, again) = S.failed.get();
        if n < TRIES && t >= again {
            controls::reset();
            if view::start() { S.up.set(true); S.since.set(t); S.failed.set((0, 0.0)); } else {
                S.failed.set((n + 1, t + 2.0));
                warning!("{}", if n + 1 < TRIES { "the view did not come up, once more in 2 s." } else { "the view did not come up five times, this round stays as seen from above." });
            }
        }
    }
    if !view::up() { crate::render::with_stage(|s| s.idle()); return; }
    lap("wanted");
    controls::tick();
    lap("controls");
    let (radius, most) = light_radius();
    let level = if collection::night() { 0.0 } else { level() };
    lap("radius");
    view::frame(view::Now { radius, most, level, fade: ((t - S.since.get()) / FADE).clamp(0.0, 1.0).powi(2) });
}
/// How far the game lets this player see, with everything roles do to it.
fn light_radius() -> (f32, f32) {
    let (Some(ship), Some(d)) = (ShipStatus::Instance().live(), now::my_data()) else { return (5.0, 5.0) };
    // the game asks for it 50 times a second and keeps it in the light of the player; every role and mod is asked anew each time
    let light = now::me().map_or(LightSource::NULL, |m| m.lightSource());
    (if light.alive() { light.viewDistance() } else { ship.CalculateLightRadius(d) }.clamp(0.6, 12.0), ship.MaxLightRadius())
}
/// 1 with the lights on, down to 0 while they are sabotaged.
fn level() -> f32 {
    let Some(ship) = ShipStatus::Instance().live() else { return 1.0 };
    if S.lit_for.get() != ship.0 as usize && !ship.Systems().is_null() {
        S.lit_for.set(ship.0 as usize);
        S.lights.set(ship.Systems().get(SystemTypes::Electrical).map_or(SwitchSystem::NULL, |s| s.obj().cast()));
    }
    let l = S.lights.get();
    if l.is_null() { 1.0 } else { l.Level().clamp(0.0, 1.0) }
}

/// Another map is another round.
fn map_changed(ship: ShipStatus) {
    S.ship.set(ship);
    clear();
    S.lights.set(SwitchSystem::NULL);
    S.lit_for.set(0);
    S.over.set(false);
    maps::forget();
    ours::round();
    if !ship.alive() { return; }
    match maps::key() {
        Some(k) => info!("map '{}' uses the package '{k}'{}.", ship.name(), if packages::there(&k) { "" } else { ", which is not here yet" }),
        None => info!("map '{}' has no package.", ship.name()),
    }
}
fn test_key() {
    if !Input::GetKeyDown(KeyCode::F9) { return; }
    let say = |text: &str| if let Some(n) = now::hud().and_then(|h| h.Notifier().live()) { n.AddDisconnectMessage(text); };
    if !(now::free_play() || now::am_host() || settings::TEST_KEY.get()) { return; }
    if options::mode() == Mode::Never { say("Nightfall: the 3D mode is set to Never."); return; }
    S.forced.set(!S.forced.get());
    info!("forced by F9: {}.", S.forced.get());
    if S.forced.get() && !ours::all_ready() { say("Nightfall: the package of this map is missing here or at somebody else."); }
}

// The end screen: the world has to go before the game takes its scene apart.
patch! { END = AmongUsClient::M_OnGameEnd, (this: AmongUsClient, result: EndGameResult); prefix @FIRST { S.over.set(true); clear(); Run } }
patch! { HUD = HudManager::M_Update, (this: HudManager); postfix {
    let ship = ShipStatus::Instance();
    let ship = if ship.alive() { ship } else { ShipStatus::NULL };
    if !S.ship.get().same(ship) || !S.ship.get().is_null() && !S.ship.get().alive() { map_changed(ship); }
    if ship.is_null() { return; }
    lap("");
    test_key();
    ours::tick();
    lap("net");
    tick();
    lap("rest");
    public::tick();
    flares::tick();
    cameras::tick();
    lap("after");
    if settings::KEYS_ALWAYS.get() || view::up() || keys::held_back() { keys::tick(); }
    lap("keys");
} }
