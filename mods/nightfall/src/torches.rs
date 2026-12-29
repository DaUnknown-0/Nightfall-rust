//! The torches of the others (an option of the host): two soft lights in front of everybody who carries one, and the lit lens for whoever he
//! looks at.
use crate::prelude::*;
use crate::render::{frame::{adding, Figure}, light, math::*, world::Lamp};
use crate::scene::Scene;
use crate::options;

/// Distance from the hand, radius and strength
const NEAR: (f32, f32, f32) = (1.5, 1.55, 3.5);
const FAR: (f32, f32, f32) = (3.3, 2.1, 2.6);
/// Somebody with a torch: a player, or the copy of one. `shown`: he stands in the picture himself.
#[derive(Clone, Copy)]
pub struct Bearer { pub id: i32, pub at: Vector2, pub facing: f32, pub shown: bool }
type Pair = (i32, Rc<Lamp>, Rc<Lamp>);
/// Kept from picture to picture: a lamp remembers for a moment whether a wall is in front of it.
static LAMPS: MainCell<RefCell<Vec<Pair>>> = MainCell::new(RefCell::new(Vec::new()));
pub fn reset() { LAMPS.borrow_mut().clear(); }

pub fn collect(s: &Scene, bearers: &[Bearer], glow: Texture2D, into: &mut Vec<Figure>) -> Vec<(Rc<Lamp>, f32)> {
    let mut lamps = Vec::new();
    if !options::torches() { return lamps; }
    let (beyond, eye, end) = (options::beyond_sight(), s.f.view.at, s.f.fog_end);
    let mut kept = LAMPS.borrow_mut();
    for b in bearers.iter().filter(|b| s.distance(b.at) <= end + 3.0) {
        let to = v2(b.facing.cos(), b.facing.sin());
        let free = light::free(b.at, to, FAR.0 + FAR.1 * 0.5, light::WALLS);
        let g = s.ground(b.at);
        let near = b.at + to * NEAR.0.min((free - 0.25).max(0.35));
        let far = FAR.0.min(free - 0.3);
        let place = |l: &mut Rc<Lamp>, at: Vector3, r: f32| if l.at != at { *l = Rc::new(l.moved(at, r)); };
        let k = kept.iter().position(|k| k.0 == b.id).unwrap_or_else(|| { let l = || Rc::new(Lamp::new(Vector3::ZERO, 0.0, 1.0, 0.0)); kept.push((b.id, l(), l())); kept.len() - 1 });
        place(&mut kept[k].1, v3(near.x, g + 0.3, near.y), NEAR.1);
        lamps.push((kept[k].1.clone(), NEAR.2));
        if free > NEAR.0 + 0.6 {
            let at = b.at + to * far;
            place(&mut kept[k].2, v3(at.x, g + 0.4, at.y), FAR.1);
            lamps.push((kept[k].2.clone(), FAR.2 * clamp01((far - NEAR.0) / (FAR.0 - NEAR.0) + 0.3)));
        }
        let d = s.distance(near);
        if beyond && d > end - 1.0 && d < end + 5.0 && !light::blocked(eye, near) {
            let k = smooth(end - 1.0, end, d) * (1.0 - 0.7 * smooth(end, end + 5.0, d));
            let mut pool = Figure::new(near, g, 2.2, 2.2, glow, adding(Color::rgb(1.0, 0.93, 0.78), 0.45 * k));
            pool.lying = true;
            into.push(pool);
        }
        // the lens, for whoever stands in front of it
        let back = eye - b.at;
        let d = back.magnitude();
        if d < 0.3 || d > end + 5.0 || !(beyond || b.shown) { continue; }
        let back = back / d;
        let face = to.dot(back);
        if face < 0.15 || light::blocked(eye, b.at) { continue; }
        let k = clamp01((face - 0.15) / 0.6) * (1.0 - 0.75 * smooth(end, end + 5.0, d));
        let hand = b.at + to * 0.22 + v2(to.y, -to.x) * 0.16 + back * 0.08;
        into.push(Figure::new(hand, g + 0.2, 0.55, 0.55, glow, adding(Color::rgb(1.0, 0.9, 0.7), 0.55 * k)));
        into.push(Figure::new(hand, g + 0.42, 0.12, 0.12, glow, adding(Color::rgb(1.0, 0.97, 0.9), k)));
    }
    lamps
}
