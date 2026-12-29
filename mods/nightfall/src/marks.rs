//! Signs in the picture: where an arrow of the game points, what can be used, the vents one can go on to, and the killer the Witness knows.
use crate::collection;
use crate::people;
use crate::prelude::*;
use crate::render::{frame::Figure, light, stage::Pictures};
use crate::scene::{Hidden, Scene};

/// The arrows of the game are drawn from above, over everything: they go to a layer no camera of the view shows.
const LAYER: i32 = 2;
struct Arrow { it: Gc<ArrowBehaviour>, object: Gc<GameObject>, /** Its own layer */ was: Option<i32> }
/// Every arrow there is, from its `Awake` on: to look through the whole scene for them costs a millisecond.
static ARROWS: MainCell<RefCell<Vec<Arrow>>> = MainCell::new(RefCell::new(Vec::new()));
patch! { AWAKE = ArrowBehaviour::M_Awake, (this: ArrowBehaviour); postfix {
    let new = Arrow { it: Gc::new(this), object: Gc::new(this.gameObject()), was: None };
    let mut all = ARROWS.borrow_mut();
    all.retain(|a| a.it.alive());
    if !all.iter().any(|a| a.it.same(this)) { all.push(new); }
} }
/// Where they point, in which colour
static SHOWN: MainCell<RefCell<Vec<(Vector2, Color, SpriteRenderer)>>> = MainCell::new(RefCell::new(Vec::new()));

/// Takes the arrows off the screen and remembers where they point.
pub fn hide_arrows() {
    let mut shown = SHOWN.borrow_mut();
    shown.clear();
    for a in ARROWS.borrow_mut().iter_mut() {
        if !a.it.alive() || !a.object.alive() { continue; }
        let layer = a.object.layer();
        if layer != LAYER { a.was = Some(layer); a.object.set_layer(LAYER); }
        let Some(image) = a.it.image().live().filter(|i| i.enabled() && a.object.activeInHierarchy()) else { continue };
        let c = image.color();
        if c.a >= 0.1 { shown.push((a.it.target().xy(), c.alpha(1.0), image)); }
    }
}
pub fn show_arrows() {
    SHOWN.borrow_mut().clear();
    for a in ARROWS.borrow_mut().iter_mut() { if let Some(l) = a.was.take() { if a.object.alive() { a.object.set_layer(l); } } }
}

pub fn collect(s: &Scene, pics: &Pictures, into: &mut Vec<Figure>) {
    let Some(me) = now::me() else { return };
    let at = s.f.view.at;
    let mark = |p: Vector2, up: f32, h: f32, c: Color| Figure::new(p, s.ground(p) + up, h * 0.5, h, *pics.marker, c);
    for (target, c, image) in SHOWN.borrow().iter() {
        if s.hidden.is_some() && (!image.alive() || s.is_hidden(*image)) { continue; }
        let d = *target - at;
        let far = d.magnitude();
        if far >= 0.7 { into.push(Figure { on_top: true, ..mark(at + d * (far.min(2.4) / far), 0.9, 0.36, *c) }); }
    }
    let used = me.closest();
    if let Some(u) = used.obj().cast::<MonoBehaviour>().live().filter(|_| s.hidden.is_none() || !is_vent(used)) {
        let p = u.transform().position().xy();
        if s.distance(p) < 3.0 && !light::blocked(at, p) { into.push(mark(p, 1.15, 0.22, Color::new(1.0, 0.9, 0.35, 0.9))); }
    }
    if s.hidden.is_some() || !collection::i_am_witness() { return; }
    // from above the name of the killer is red for the Witness; here he gets a red mark, while he is in sight anyway
    for p in now::players() {
        if p.same(me) || now::dead(p) || !people::visible(p) { continue; }
        let c = p.cosmetics().live().and_then(|c| c.nameText().live()).filter(|t| t.gameObject().activeInHierarchy()).map_or(Color::WHITE, |t| t.color());
        if !(c.r > 0.7 && c.g < 0.4 && c.b < 0.4) { continue; }
        let p = p.GetTruePosition();
        if s.sees(p, s.ground(p)).is_some() { into.push(mark(p, 1.2, 0.3, Color::rgb(1.0, 0.12, 0.12))); }
    }
}
fn is_vent(u: IUsable) -> bool { !u.obj().cast::<Vent>().is_null() }
/// Would the public picture have to leave something out here?
pub fn any_private(hidden: Hidden) -> bool {
    SHOWN.borrow().iter().any(|x| !x.2.alive() || hidden(x.2.up())) || now::me().is_some_and(|me| is_vent(me.closest())) || collection::i_am_witness()
}

// ---- what hangs on the own name when seen from above

static LINE: MainCell<Held<TextMeshPro>> = MainCell::new(Held::new(TextMeshPro::NULL));
/// The carrier of the bomb of the Maniac who has noticed it reads so at his own name, which the first person never sees.
pub fn bomb_line(up: bool) {
    let show = up && collection::i_carry_the_bomb();
    let t = LINE.get();
    if !show { if engine::active_self(if t.alive() { t.gameObject() } else { GameObject::NULL }) { t.gameObject().SetActive(false); } return; }
    if !t.alive() {
        let Some(hud) = now::hud() else { return };
        let Some(model) = hud.KillButton().live().and_then(|k| k.cooldownTimerText().live()) else { return };
        let t = instantiate(model, hud.transform());
        t.set_name("NightfallBomb");
        t.set_enableWordWrapping(false);
        t.set_alignment(TextAlignmentOptions::Center);
        t.transform().set_localScale(v3(0.55, 0.55, 0.55));
        t.transform().set_localPosition(v3(0.0, 1.15, -60.0));
        t.set_text("You carry a bomb!");
        t.set_color(Color::rgb(1.0, 0.3, 0.15));
        t.gameObject().SetActive(true);
        LINE.set(t);
    } else if !t.gameObject().activeSelf() { t.gameObject().SetActive(true); }
}
