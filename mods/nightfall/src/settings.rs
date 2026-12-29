//! What a player sets for himself, in the file com.tormod.nightfall.cfg. Nothing here changes who can be seen.
use crate::prelude::*;

il2::cfg! {
    /// The view counts as off for this player: with `RequireEveryone` it then stays off for the lobby.
    pub ON: bool = ("Nightfall", "Enabled", true, "Use the first-person view (in every mode). Off: this player keeps the top-down view and counts as a player without Nightfall, so with RequireEveryone the view stays off for the whole lobby.");
    pub REQUIRE_EVERYONE: bool = ("Nightfall", "RequireEveryone", true, "Only arm the view when every player in the lobby has Nightfall installed. Whoever is missing it would otherwise keep the top-down overview during the hunt, which is a real advantage. Turn off for solo testing.");
    pub RELATIVE_MOVEMENT: bool = ("Nightfall", "RelativeMovement", true, "Move relative to where you are looking (W walks forwards). Off means Among Us' normal world-axis movement, which is far less disorienting but also far less first person.");
    /// Without The Other Roles there is no option of the host.
    pub LOCAL_MODE: String = ("Nightfall", "Mode", "WerewolfOnly", "When the first-person view applies: WerewolfOnly, Always or Never. With The Other Roles installed this is a HOST setting (TOR Settings tab) and this entry is only the fallback for a lobby without it.");
    pub TEST_KEY: bool = ("Nightfall", "TestKeyOnline", false, "F9 forces the view on for testing. It works in freeplay and for the host; with this switch also as a guest. The host's choice \"Never\" always counts.");
    pub FIELD_OF_VIEW: f32 = ("Look", "HorizontalFieldOfView", 105.0, "Horizontal field of view in degrees (converted to the vertical angle with the screen's aspect ratio).") in "60;110";
    pub TORCH: f32 = ("Look", "TorchRange", 13.0, "How far the flashlight shines in your own picture. Who and what can be seen never depends on it: that uses 13 for everybody.") in "4;20";
    pub MOUSE: f32 = ("Look", "MouseSensitivity", 3.2, "How far the view turns per unit of mouse movement.") in "0.5;12";
    pub INVERT_Y: bool = ("Look", "InvertY", false, "Mouse up looks down, as in flight controls.");
    pub SAMPLES: i32 = ("Look", "Antialiasing", 4, "Edge smoothing of the first-person picture (1 = off, 2, 4 or 8 samples). Only the sharpness changes: light, fog and who can be seen are the same for everyone.") in "1;8";
    pub SHOW_KEYS: bool = ("Keys", "ShowKeyOnButton", true, "Print each ability's key in the top-right corner of its button. In the first-person view the mouse turns the head instead of pointing, so the key is the only way to fire an ability.");
    pub KEYS_ALWAYS: bool = ("Keys", "AlwaysOn", true, "Hand out keys and label the buttons all the time, not only while the first-person view is up. On, because a key learned during the round is a key already known when the lights go out; off if the labels are unwanted in the normal top-down game.");
    pub FLARE_KEY: KeyCode = ("Flares", "Key", KeyCode::Mouse2, "Key that throws a flare in the first-person view (when the host allows flares).");
}
/// The longest `TORCH`
pub const TORCH_MOST: f32 = 20.0;

/// The switches among them on the page of the Mod Options all mods hang theirs on ("Unknowns.Options.Toggles").
pub fn rows() {
    for (title, s) in [("3D View for Me", &ON), ("3D View: Walk Where You Look", &RELATIVE_MOVEMENT), ("3D View: Mouse Up Looks Down", &INVERT_Y), ("3D View: Keys on Buttons", &SHOW_KEYS)] {
        let title = il2::net_fn!("System.Func{string}", | | -> Str { Str::new(title) });
        let get = il2::net_fn!("System.Func{bool}", | | -> bool { s.get() });
        let set = il2::net_fn!("System.Action{bool}", |v: bool| { s.set(v) });
        thunk!("call|TorRust.Box|AddRow" => (), Str::new("Unknowns.Options.Toggles") => Str, &title => &Managed, &get => &Managed, &set => &Managed);
    }
}
