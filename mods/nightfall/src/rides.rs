//! The ground under whoever is moved by the map: on the moving platform, a ladder or the zipline. All of them live on the ship.
use crate::prelude::*;
use crate::render::world::World;

/// How far beside the line somebody still counts as on it.
const LADDER: f32 = 0.45;
const ZIPLINE: f32 = 0.7;

#[derive(Default)]
pub struct Rides { platform: Option<Platform>, ladders: Vec<(Vector2, Vector2)>, /** Handles and landing places, top first */ zipline: Option<[Vector2; 4]> }
struct Platform { object: Gc<MovingPlatformBehaviour>, left: Vector3, ground: f32, reach: f32 }

fn at(o: impl Is<Component>) -> Vector2 { let p = engine::position(Obj(o.up().transform().0)); v2(p.x, p.y) }
fn flat(v: Vector3) -> Vector2 { v2(v.x, v.y) }
fn eased(t: f32) -> f32 { t * t * (3.0 - 2.0 * t) }
fn mix(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
/// How far along the line from a to b, if p is on it. The ends belong to the ground there.
fn along(p: Vector2, a: Vector2, b: Vector2, beside: f32) -> Option<f32> {
    let ab = b - a;
    let len = ab.sqr_magnitude();
    if len < 1e-4 { return None; }
    let t = (p - a).dot(ab) / len;
    (t > 0.04 && t < 0.96 && (p - (a + ab * t)).sqr_magnitude() <= beside * beside).then_some(t)
}

impl Rides {
    pub fn find(w: &World) -> Rides {
        let Some(ship) = ShipStatus::Instance().live() else { return Rides::default() };
        let ground = |p: Vector2| w.ground(p).unwrap_or(0.0);
        let mut r = Rides::default();
        if let Some(p) = ship.gameObject().get_in_children::<MovingPlatformBehaviour>(true).live() {
            let s = p.gameObject().get_in_children::<SpriteRenderer>(false);
            let half = s.live().map(|s| s.bounds().extents.x).filter(|x| *x > 0.2).map_or(0.75, |x| x.clamp(0.4, 1.5));
            r.platform = Some(Platform { left: p.LeftPosition(), ground: ground(flat(p.LeftUsePosition())).max(ground(flat(p.RightUsePosition()))), reach: half + 0.3, object: Gc::new(p) });
        }
        for l in UObject::find_all::<Ladder>(false).iter().filter(|l| l.alive() && !l.IsTop() && l.Destination().alive()) { r.ladders.push((at(l), at(l.Destination()))); }
        if let Some(z) = ship.gameObject().get_in_children::<ZiplineBehaviour>(true).live() {
            let all = [z.handleTop(), z.handleBottom(), z.landingPositionTop(), z.landingPositionBottom()];
            if all.iter().all(|t| t.alive()) { r.zipline = Some(all.map(at)); }
        }
        if r.platform.is_some() || r.zipline.is_some() || !r.ladders.is_empty() { info!("rides on this map: platform {}, ladders {}, zipline {}.", r.platform.is_some(), r.ladders.len(), r.zipline.is_some()); }
        r
    }
    /// The ground of the ride at this place, if one goes over it.
    pub fn ground(&self, w: &World, p: Vector2) -> Option<f32> {
        if let Some(f) = self.platform.as_ref().filter(|f| f.object.alive() && (at(*f.object) - p).sqr_magnitude() <= f.reach * f.reach) { return Some(f.ground); }
        let ground = |p: Vector2| w.ground(p).unwrap_or(0.0);
        for &(low, high) in &self.ladders {
            let Some(t) = along(p, low, high, LADDER) else { continue };
            let up = (high - low).normalized() * LADDER;
            return Some(mix(ground(low - up), ground(high + up), eased(t)));
        }
        let [top, bottom, from, to] = self.zipline?;
        along(p, top, bottom, ZIPLINE).map(|t| mix(ground(from), ground(to), t))
    }
    /// How far the platform is from where the package shows it.
    pub fn moved(&self) -> Vector3 {
        self.platform.as_ref().filter(|f| f.object.alive()).map_or(Vector3::ZERO, |f| { let p = at(*f.object); v3(p.x - f.left.x, 0.0, p.y - f.left.y) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn on_the_line() {
        let (a, b) = (v2(1.0, 1.0), v2(1.0, 5.0));
        assert_eq!(along(v2(1.4, 3.0), a, b, 0.45), Some(0.5));
        assert!(along(v2(1.5, 3.0), a, b, 0.45).is_none() && along(v2(1.0, 1.1), a, b, 0.45).is_none() && along(v2(1.0, 4.9), a, b, 0.45).is_none() && along(a, a, a, 1.0).is_none());
        assert!(eased(0.0) == 0.0 && eased(1.0) == 1.0 && eased(0.5) == 0.5 && mix(2.0, 4.0, 0.25) == 2.5);
    }
}
