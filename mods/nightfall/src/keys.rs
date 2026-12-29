//! A key for every ability. In the first person the mouse turns the head instead of pointing, so a button without a key could not be used at
//! all: it gets one that is free, and every button shows its key. While somebody writes in the chat no ability has a key.
use crate::prelude::*;
use common::link;
use il2::host::{self, Dir};
use tor::CustomButton;

/// Handed out in this order. Not in here: W A S D, the keys of the game, V B N (other mods) and X (the compass of Forgotten Fixes).
const FREE: [KeyCode; 15] = [
    KeyCode::M, KeyCode::Y, KeyCode::Z, KeyCode::U, KeyCode::O, KeyCode::P, KeyCode::Comma, KeyCode::Period, KeyCode::Semicolon, KeyCode::Quote, KeyCode::LeftBracket, KeyCode::RightBracket, KeyCode::Slash, KeyCode::Minus, KeyCode::Equals,
];
struct Row { button: Managed, /** What it had before the chat was opened */ held: Option<Option<i32>>, /** From here, the same for the whole round */ given: Option<i32>, wish: Option<KeyCode>, shown: bool, label: Gc<TextMeshPro>, text: String }
#[derive(Default)]
struct State { rows: Vec<Row>, at: f32, count: usize, chat: bool, broken: bool }
static S: MainCell<RefCell<Option<State>>> = MainCell::new(RefCell::new(None));
/// Keys are waiting to be given back.
pub fn held_back() -> bool { S.borrow().as_ref().is_some_and(|s| s.chat) }

pub fn tick() {
    let mut s = S.borrow_mut();
    let s = s.get_or_insert_default();
    if s.broken { return; }
    if let Err(e) = guard(std::panic::AssertUnwindSafe(|| s.tick())) { s.broken = true; warning!("no keys for the buttons any more: {e}"); }
}
impl State {
    fn tick(&mut self) {
        let chat = crate::controls::chatting();
        let now = engine::time();
        if chat == self.chat && (0.0..0.25).contains(&(now - self.at)) { return; }
        self.at = now;
        let list = CustomButton::buttons();
        if list.is_null() { return; }
        let n = list.len();
        if n != self.count || n > 0 && !list.to_vec()[0].0.same(&self.rows[0].button) { self.count = n; self.read(list.to_vec()); }
        if chat {
            for r in &mut self.rows { let b = r.button(); if r.held.is_none() { r.held = Some(b.hotkey()); } if b.hotkey() != Some(0) { b.set_hotkey(Some(KeyCode::None.0)); } }
            self.chat = true;
            return;
        }
        for r in &mut self.rows { if let Some(k) = r.held.take() { r.button().set_hotkey(k); } }
        self.chat = false;
        self.give();
        if settings::SHOW_KEYS.get() { for r in &mut self.rows { r.show(); } }
    }
    /// The buttons are new: a new round, or a role has added one.
    fn read(&mut self, all: Vec<CustomButton>) {
        let mut old = std::mem::take(&mut self.rows);
        let wishes = wishes();
        self.rows = all.into_iter().map(|b| match old.iter().position(|r| r.button.same(&b.0)) {
            Some(i) => old.swap_remove(i),
            None => Row { wish: wishes.iter().find(|w| w.0.same(&b.0)).map(|w| w.1), button: b.0, held: None, given: None, shown: false, label: Gc::default(), text: String::new() },
        }).collect();
    }
    fn give(&mut self) {
        let mut wanted = Vec::with_capacity(self.rows.len());
        for r in &mut self.rows {
            let has = r.button().HasButton();
            r.shown = !has.is_null() && guard(|| il2::own::ask(&has)).unwrap_or(false);
            wanted.push(Wants { shown: r.shown, wish: r.wish.map(|k| k.0), given: r.given, own: r.button().hotkey().filter(|k| *k != KeyCode::None.0) });
        }
        static POOL: MainCell<RefCell<Vec<i32>>> = MainCell::new(RefCell::new(Vec::new()));
        if POOL.borrow().is_empty() { let taken = compass(); *POOL.borrow_mut() = FREE.iter().filter(|k| Some(k.to_string()) != taken).map(|k| k.0).collect(); }
        for (r, (key, given)) in self.rows.iter_mut().zip(share(&wanted, &POOL.borrow())) {
            r.given = given;
            if let Some(k) = key { if r.button().hotkey() != Some(k) { r.button().set_hotkey(Some(k)); } }
        }
    }
}
struct Wants { shown: bool, wish: Option<i32>, /** Handed out before */ given: Option<i32>, own: Option<i32> }
/// Which key each button gets (None: it stays as it is), and what it has from here.
fn share(all: &[Wants], pool: &[i32]) -> Vec<(Option<i32>, Option<i32>)> {
    let mut used = Vec::new();
    let mut take = |k: i32| { let free = !used.contains(&k); if free { used.push(k); } free };
    let mut out: Vec<(Option<i32>, Option<i32>)> = all.iter().map(|w| (None, w.given)).collect();
    let mut open = Vec::new();
    for (i, w) in all.iter().enumerate().filter(|(_, w)| w.shown) {
        if let Some(k) = w.wish { take(k); out[i] = (Some(k), Some(k)); continue; }
        if let Some(k) = w.given { if take(k) { out[i].0 = Some(k); continue; } out[i].1 = None; }
        // two buttons on one key: the later one moves. What it was given and has lost does not count as its own.
        if w.given.is_none() && w.own.is_some_and(&mut take) { continue; }
        open.push(i);
    }
    for i in open { if let Some(k) = pool.iter().copied().find(|k| take(*k)) { out[i] = (Some(k), Some(k)); } }
    out
}
/// Buttons that have no key of their own get the same one in every round, so it can be learned.
fn wishes() -> Vec<(Managed, KeyCode)> {
    // straight from our mod in this DLL, else from the one in C#
    let theirs = |here: Managed, there: fn() -> Managed| if !here.is_null() { Some(here) } else if il2::own::active() { None } else { guard(there).ok() };
    [
        (guard(|| tor::HudManagerStartPatch::shifterShiftButton().0).ok(), KeyCode::Y),
        (guard(|| tor::HudManagerStartPatch::garlicButton().0).ok(), KeyCode::Z),
        (guard(|| tor::HudManagerStartPatch::defuseButton().0).ok(), KeyCode::O),
        (theirs(link::uc_search_button(), || thunk!("sget|UnknownsCollection.Saboteur|searchButton" => Managed)), KeyCode::M),
        (theirs(link::ff_revenger_button(), || thunk!("sget|UsefulTORStuff.LoverRevenger|revengerButton" => Managed)), KeyCode::U),
    ].into_iter().filter_map(|(b, k)| Some((b.filter(|b| !b.is_null())?, k))).collect()
}
/// The key of the Task Compass in Forgotten Fixes, if the player has moved it to one of ours.
fn compass() -> Option<String> { key_in(&std::fs::read_to_string(host::path(Dir::Config).join("com.tormod.usefultorstuff.cfg")).ok()?) }
fn key_in(cfg: &str) -> Option<String> {
    let mut lines = cfg.lines().skip_while(|l| l.trim() != "[TaskCompass]").skip(1).take_while(|l| !l.starts_with('['));
    lines.find_map(|l| l.strip_prefix("Key")?.trim_start().strip_prefix('=').map(|v| v.trim().to_string()))
}

impl Row {
    fn button(&self) -> CustomButton { CustomButton(self.button.clone()) }
    fn show(&mut self) {
        let key = self.button().hotkey().filter(|k| self.shown && *k != KeyCode::None.0).map(KeyCode);
        if !self.label.alive() {
            if key.is_none() { return; }
            let Some(l) = label(&self.button()) else { return };
            self.label = Gc::new(l);
            self.text.clear();
        }
        let o = self.label.gameObject();
        if o.activeSelf() != key.is_some() { o.SetActive(key.is_some()); }
        let Some(key) = key else { return };
        let text = short(key);
        if self.text != text { self.label.set_text(&*text); self.text = text; }
    }
}
/// In the upper right corner, a copy of the number of the cooldown.
fn label(b: &CustomButton) -> Option<TextMeshPro> {
    let a = b.actionButton().live()?;
    let t = instantiate(a.cooldownTimerText().live()?, a.transform());
    t.set_name("NightfallKey");
    t.transform().set_localPosition(v3(0.29, 0.30, -9.0));
    t.transform().set_localScale(Vector3::ONE);
    t.set_fontSize(1.9);
    t.set_fontSizeMin(1.0);
    t.set_fontSizeMax(2.4);
    t.set_enableWordWrapping(false);
    t.set_alignment(TextAlignmentOptions::Center);
    t.set_color(Color::rgb(1.0, 0.94, 0.62));
    t.set_outlineWidth(0.22);
    t.set_outlineColor(Color32 { r: 0, g: 0, b: 0, a: 255 });
    Some(t)
}
fn short(k: KeyCode) -> String {
    match k {
        KeyCode::Comma => ",", KeyCode::Period => ".", KeyCode::Semicolon => ";", KeyCode::Quote => "'", KeyCode::LeftBracket => "[", KeyCode::RightBracket => "]", KeyCode::Slash => "/", KeyCode::Minus => "-", KeyCode::Equals => "=",
        KeyCode::LeftShift | KeyCode::RightShift => "SHF", KeyCode::KeypadPlus => "+", KeyCode::Space => "SPC", KeyCode::Mouse0 => "LMB", KeyCode::Mouse1 => "RMB",
        _ => { let n = k.to_string(); return if n.len() <= 3 { n } else { n.to_uppercase().chars().take(3).collect() }; }
    }.into()
}
#[cfg(debug_assertions)]
pub fn report() -> String {
    let s = S.borrow();
    let found = wishes().iter().map(|w| w.1.to_string()).collect::<String>();
    s.as_ref().map_or("nothing".into(), |s| format!("own keys for {found}; ") + &*s.rows.iter().filter(|r| r.shown).map(|r| format!("{}={}", r.button().buttonText(), r.button().hotkey().map_or("-".into(), |k| KeyCode(k).to_string()))).collect::<Vec<_>>().join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn everybody_gets_a_key_of_his_own() {
        let w = |wish, given, own| Wants { shown: true, wish, given, own };
        let pool = [1, 2, 3];
        // two on the same key: the first keeps it
        assert_eq!(share(&[w(None, None, Some(70)), w(None, None, Some(70)), w(None, None, None)], &pool), [(None, None), (Some(1), Some(1)), (Some(2), Some(2))]);
        // what was given stays, also when another button without a key comes before it
        assert_eq!(share(&[w(None, None, None), w(None, Some(1), Some(1))], &pool), [(Some(2), Some(2)), (Some(1), Some(1))]);
        // a wish goes first and moves the one who had it
        assert_eq!(share(&[w(Some(1), None, None), w(None, Some(1), Some(1))], &pool), [(Some(1), Some(1)), (Some(2), Some(2))]);
        // hidden ones keep what they had and take nothing; without a free key a button stays as it is
        assert_eq!(share(&[Wants { shown: false, ..w(None, Some(1), Some(1)) }, w(None, None, None)], &[1]), [(None, Some(1)), (Some(1), Some(1))]);
        assert_eq!(share(&[w(None, None, None)], &[]), [(None, None)]);
    }
    #[test]
    fn the_key_of_the_compass() {
        assert_eq!(key_in("[A]\r\nKey = M\r\n\r\n[TaskCompass]\r\n\r\n## Key that\r\n# Default value: X\r\nKey = U\r\nSeconds = 4\r\n[B]\r\n"), Some("U".into()));
        assert!(key_in("[TaskCompass]\nSeconds = 4\n[B]\nKey = U\n").is_none() && key_in("").is_none());
        assert_eq!([short(KeyCode::F), short(KeyCode::Period), short(KeyCode::Mouse0), short(KeyCode::Backspace)], ["F", ".", "LMB", "BAC"]);
    }
}
