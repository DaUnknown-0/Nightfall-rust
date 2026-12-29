//! Who and what can be seen. The rule is the same for everybody: near enough for the light radius of the game, no wall between, and enough
//! light on it. How far a player lets his torch shine in his own picture (`TorchRange`) is no part of it.
use crate::prelude::*;
use crate::render::{frame::Frame, light, math::*, world::World};
use crate::{flares, rides::Rides};

/// Light a person needs to be seen; closer than `TOUCH` he always is.
const ENOUGH: f32 = 0.10;
const TOUCH: f32 = 0.9;
/// Tells what belongs to the local player alone (`public`).
pub type Hidden<'a> = &'a dyn Fn(Renderer) -> bool;

/// What a light radius of the game means here.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Reach { /** The torch */ pub torch: f32, pub power: f32, /** Where the picture ends in fog */ pub sight: f32, pub person: f32 }
impl Reach {
    /// `torch`: the setting, 13 for the rules.
    pub fn of(radius: f32, most: f32, torch: f32) -> Reach {
        let k = torch.clamp(4.0, settings::TORCH_MOST) / 13.0;
        Reach { torch: (radius * 1.55 * k).max(2.0), power: if most > 0.01 { radius / most } else { 1.0 }.clamp(1.0, 2.2), sight: (radius * 2.6 * k).clamp(4.0, 40.0), person: radius * 1.1 }
    }
}

/// One picture that is being put together.
pub struct Scene<'a> { pub f: Frame, pub world: &'a World, pub rides: &'a Rides, /** The rules */ pub rule: Reach, pub now: f32, /** What the ground was last, for places without any */ pub last_ground: f32, pub hidden: Option<Hidden<'a>> }
#[derive(Clone, Copy)]
pub struct Seen { pub light: Color, pub fog: f32, pub distance: f32 }
impl Scene<'_> {
    pub fn ground(&self, p: Vector2) -> f32 { self.rides.ground(self.world, p).or_else(|| self.world.ground(p)).unwrap_or(self.last_ground) }
    pub fn distance(&self, p: Vector2) -> f32 { (p - self.f.view.at).magnitude() }
    pub fn is_hidden(&self, r: impl Is<Renderer>) -> bool { self.hidden.is_some_and(|h| h(r.up())) }
    /// The light at a point: once as the rules have it, once as in this picture.
    fn light(&self, p: Vector3) -> (Color, Color) {
        let (v, mut sum) = (&self.f.view, self.f.ambient);
        for c in [light::lamps_at(&self.world.pack.lights, p, v.time, v.level), flares::light_at(p, self.now)] { sum = Color::new(sum.r + c.r, sum.g + c.g, sum.b + c.b, 1.0); }
        let with = |range: f32| {
            let t = if v.predator { 0.0 } else { light::torch_at(p, self.f.torch_from, self.f.torch_to, self.f.eye, range, v.torch_power * v.fade) };
            Color::rgb(light::soft(sum.r + t), light::soft(sum.g + 0.92 * t), light::soft(sum.b + 0.8 * t))
        };
        let rule = with(self.rule.torch);
        (rule, if v.torch_range == self.rule.torch { rule } else { with(v.torch_range) })
    }
    /// The rule for people, and for everything that does not shine by itself.
    pub fn sees(&self, p: Vector2, ground: f32) -> Option<Seen> {
        let d = self.distance(p);
        if d > self.f.view.person_range || light::blocked(self.f.view.at, p) { return None; }
        let fog = light::fog_at(d, self.f.fog_start, self.f.fog_end);
        if self.f.view.predator { return Some(Seen { light: Color::WHITE, fog, distance: d }); }
        let (rule, light) = self.light(v3(p.x, ground + 0.45, p.y));
        (lum(rule) >= ENOUGH || d < TOUCH).then_some(Seen { light, fog, distance: d })
    }
    /// The same for a thing: the beast sees the warmth of the living, not of things.
    pub fn sees_thing(&self, p: Vector2, ground: f32) -> Option<Seen> {
        let s = self.sees(p, ground)?;
        Some(if self.f.view.predator { Seen { light: self.light(v3(p.x, ground + 0.45, p.y)).1, ..s } } else { s })
    }
    /// The rule for what shines: as far as the picture goes, never dark.
    pub fn sees_shining(&self, p: Vector2, ground: f32) -> Option<Seen> {
        let d = self.distance(p);
        // the fog of the rules: a longer torch does not show more
        if d > self.f.fog_end.min(self.rule.sight) || light::blocked(self.f.view.at, p) { return None; }
        let l = self.light(v3(p.x, ground + 0.4, p.y)).1;
        Some(Seen { light: Color::rgb(l.r.max(0.55), l.g.max(0.55), l.b.max(0.55)), fog: light::fog_at(d, self.f.fog_start, self.f.fog_end), distance: d })
    }
    /// Light and fog on a colour. `warm`: as the beast sees living things.
    pub fn shade(&self, c: Color, s: &Seen, warm: bool) -> Color {
        if warm { return dimmed(Color::rgb(1.5, 0.85, 0.35), 1.0 - 0.5 * s.fog); }
        let (l, g) = (s.light, self.f.grade);
        Color::rgb(c.r * l.r.min(1.6) * g.r, c.g * l.g.min(1.6) * g.g, c.b * l.b.min(1.6) * g.b).lerp(self.f.fog, s.fog).alpha(if c.a > 0.0 { c.a } else { 1.0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_longer_torch_changes_only_the_picture() {
        let (rule, own) = (Reach::of(5.0, 5.0, 13.0), Reach::of(5.0, 5.0, 30.0));
        assert_eq!((rule.torch, rule.sight, rule.person, rule.power), (7.75, 13.0, 5.5, 1.0));
        assert!(own.torch > rule.torch && own.person == rule.person && own.power == rule.power);
        assert_eq!(own, Reach::of(5.0, 5.0, settings::TORCH_MOST));
        // lights out, and a Lighter
        assert_eq!((Reach::of(0.6, 5.0, 13.0).torch, Reach::of(0.6, 5.0, 13.0).sight, Reach::of(12.0, 5.0, 13.0).power), (2.0, 4.0, 2.2));
    }
}
