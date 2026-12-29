//! Which package belongs to the map that stands, and to the one the lobby is going to play.
//!
//! Every map of Unknown's Atlas is built into the Skeld, so Atlas is asked first. Some of its maps exist in more than one shape under one key,
//! each with a package of its own: `villa_large` (the house with its grounds) and `amberhive_2f` (with the second floor; both floors lie side by
//! side in one package, so nothing changes on the stairs). The shape comes from the plan the round was built with, the same for everybody. While
//! the package of a shape is missing, that of the plain map is used.
use crate::packages;
use crate::prelude::*;
use common::maps::Shape;
use il2::host::Thunk;

/// Atlas in C#. `chosen`: what the lobby is going to play.
fn foreign(chosen: bool) -> Option<Shape> {
    static THERE: MainCell<Cell<Option<bool>>> = MainCell::new(Cell::new(None));
    if il2::own::active() { return None; }
    let there = THERE.get().unwrap_or_else(|| { let t = guard(|| Thunk::new("sget|UnknownsAtlas.AtlasMuseumBuilder|D").get()).is_ok(); THERE.set(Some(t)); t });
    if !there { return None; }
    guard(|| {
        let d = if chosen { thunk!("call|UnknownsAtlas.AtlasSelection|Selected" => Managed) } else { thunk!("sget|UnknownsAtlas.AtlasMuseumBuilder|D" => Managed) };
        if d.is_null() { return None; }
        let stairs = thunk!("get|UnknownsAtlas.AtlasMapDef|Stairs" => Managed, &d => &Managed);
        Some(Shape {
            key: thunk!("get|UnknownsAtlas.AtlasMapDef|Key" => Str, &d => &Managed).to_string().to_lowercase(),
            width: thunk!("get|UnknownsAtlas.AtlasMapDef|MaxX" => f32, &d => &Managed) - thunk!("get|UnknownsAtlas.AtlasMapDef|MinX" => f32, &d => &Managed),
            stairs: !stairs.is_null() && thunk!("get|System.Array|Length" => i32, &stairs => &Managed) > 0,
        })
    }).ok().flatten()
}
fn shape(chosen: bool) -> Option<Shape> { common::maps::shape(chosen).or_else(|| foreign(chosen)) }
/// The key of the package made for this shape.
fn variant(s: &Shape) -> &str {
    match &*s.key { "villa" if s.width > 40.0 => "villa_large", "amberhive" if s.stairs => "amberhive_2f", k => k }
}
/// The maps of the game. The mirrored Skeld has no package.
fn of_game(name: &str) -> Option<&'static str> {
    let n = name.to_lowercase();
    if n.contains("dleks") { return None; }
    ["skeld", "mira", "polus", "airship", "fungle"].into_iter().find(|k| n.contains(k))
}

static NOW: MainCell<RefCell<(usize, f32, Option<Rc<str>>, String)>> = MainCell::new(RefCell::new((0, 0.0, None, String::new())));
/// The package for the map that stands. Looked up four times a second.
pub fn key() -> Option<Rc<str>> {
    let Some(ship) = ShipStatus::Instance().live() else { NOW.borrow_mut().0 = 0; return None };
    let now = engine::unscaled_time();
    { let n = NOW.borrow(); if n.0 == ship.0 as usize && (0.0..0.25).contains(&(now - n.1)) { return n.2.clone(); } }
    let found: Option<Rc<str>> = match common::maps::atlas() {
        Some(atlas) => {
            let atlas = atlas.to_lowercase();
            let own = shape(false).filter(|s| s.key == atlas).map_or(atlas.clone(), |s| variant(&s).to_string());
            packages::want(&[&own, &atlas]);
            let used = if own != atlas && !packages::there(&own) { &atlas } else { &own };
            let line = format!("package for this map: '{own}'{}", if *used != own { format!(", it is missing, '{used}' is used") } else { String::new() });
            if NOW.borrow().3 != line { info!("{line}."); NOW.borrow_mut().3 = line; }
            Some(used.as_str().into())
        }
        None => { let k = of_game(&ship.name().to_string()); if let Some(k) = k { packages::want(&[k]); } k.map(Into::into) }
    };
    let mut n = NOW.borrow_mut();
    (n.0, n.1, n.2) = (ship.0 as usize, now, found.clone());
    found
}
/// The map stands anew: look at it at once.
pub fn forget() { NOW.borrow_mut().0 = 0; }

/// The package the lobby is going to need, by what the host has chosen. Loaded while everybody waits.
pub fn chosen() -> Option<String> {
    let keys = if let Some(s) = shape(true) { let v = variant(&s).to_string(); if v == s.key { vec![v] } else { vec![v, s.key] } } else {
        let m = GameOptionsManager::Instance();
        if m.is_null() || m.CurrentGameOptions().is_null() { return None; }
        vec![["skeld", "mira", "polus", "", "airship", "fungle"].get(m.CurrentGameOptions().MapId() as usize).filter(|k| !k.is_empty())?.to_string()]
    };
    packages::want(&keys.iter().map(String::as_str).collect::<Vec<_>>());
    keys.iter().find(|k| packages::there(k)).or(keys.first()).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys() {
        let s = |key: &str, width, stairs| variant(&Shape { key: key.into(), width, stairs }).to_string();
        assert_eq!([s("villa", 40.0, true), s("villa", 40.1, false), s("amberhive", 90.0, false), s("amberhive", 1.0, true), s("glacier", 99.0, true)], ["villa", "villa_large", "amberhive", "amberhive_2f", "glacier"]);
        assert_eq!([of_game("SkeldShip(Clone)"), of_game("AprilShip dlekS_ehT Dleks"), of_game("FungleShip(Clone)"), of_game("Submerged")], [Some("skeld"), None, Some("fungle"), None]);
    }
}
