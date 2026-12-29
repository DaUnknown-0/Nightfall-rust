//! The light, once for the screen and once for the rules.
//!
//! THE SCREEN. The game's shaders know no lights, so light is drawn as geometry into a buffer of half the size, which is laid over the
//! picture. The buffer holds the darkness D, the product of (1 - a) over every layer; the picture is multiplied by K * (1 - D), which is
//! K * (1 - exp(-light / K)): straight in the dark, softly full in a bright spot. The layers are shells: a sphere of radius r around the
//! torch, drawn with the depth test "greater or equal", touches exactly the points closer than r. More than a hundred of them, each
//! changing the light by the same small share, make the falloff at every point without a shader for it. The fog works the same way with
//! the test the other way round. A lamp stands in the middle of the view, so its shells are drawn twice: the far halves light everything
//! in front of them, the near halves take that back for everything in front of the lamp.
//!
//! THE RULES. Who can be seen comes from functions of its own (`torch_at`, `lamps_at`), the light radius of the game and a line against
//! the game's colliders: the same on every computer, whatever its picture looks like. The softer light of the picture is no part of it.
use super::gpu::*;
use super::math::*;
use super::package::{Light, Pack};
use game::*;
use il2::icall;
use il2::prelude::*;
use std::f32::consts::{PI, TAU};

icall! { fn linecast(scene: *const i32, a: *const Vector2, b: *const Vector2, filter: *const Filter, hit: *mut [u32; 9]) = "UnityEngine.PhysicsScene2D::Linecast_Internal_Injected" }
icall! { fn raycast(scene: *const i32, from: *const Vector2, to: *const Vector2, distance: f32, filter: *const Filter, hit: *mut RaycastHit2D) = "UnityEngine.PhysicsScene2D::Raycast_Internal_Injected" }
icall! { pub fn noise(x: f32, y: f32) -> f32 = "UnityEngine.Mathf::PerlinNoise" }

// ------------------------------------------------------------------------------------------------------------------ the rules: frozen

/// Falloff of the torch: 1 at the hand, 0 at its range.
pub fn torch_falloff(d: f32, range: f32) -> f32 { let k = d / (0.38 * range).max(0.5); 1.0 / (1.0 + k * k) * (1.0 - smooth(0.68 * range, range, d)) }
fn cone(angle: f32) -> f32 { let e = 1.0 - smooth(0.21, 0.72, angle); e * e + 0.35 * (1.0 - smooth(0.0, 0.21, angle)) }
/// Light of a torch at a point, with the faint light all round the one who carries it.
pub fn torch_at(p: Vector3, from: Vector3, to: Vector3, eye: Vector3, range: f32, power: f32) -> f32 {
    let v = p - from;
    let d = v.magnitude();
    let angle = if d > 1e-3 { (v / d).dot(to).clamp(-1.0, 1.0).acos() } else { 0.0 };
    let beam = if d < range { torch_falloff(d, range) * cone(angle) * power * 1.15 } else { 0.0 };
    beam + 0.10 * (1.0 - smooth(0.4, 2.4, p.distance(eye))) * power
}
pub fn ambient(p: &Pack, level: f32) -> Color { p.dark.lerp(p.lit, level).alpha(1.0) }
/// What is left of a flickering lamp right now.
pub fn flicker(at: Vector3, share: f32, time: f32) -> f32 {
    if share <= 0.0 { return 1.0; }
    let n = noise(time * 7.0, at.x * 3.1 + at.z);
    1.0 - share * if n < 0.35 { 0.9 } else { 0.15 * n }
}
/// Light of the map's lamps on a figure or a moving thing; walls of the game keep it out. At night only a share of it is left.
pub fn lamps_at(lights: &[Light], p: Vector3, time: f32, level: f32) -> Color {
    let share = mix(0.18, 1.0, level);
    let (mut sum, mut used) = (Color::CLEAR, 0);
    for l in lights {
        let d = p.distance(l.at);
        if d >= l.radius { continue; }
        let f = (1.0 - d / l.radius).powi(2) * flicker(l.at, l.flicker, time);
        if f < 0.02 || blocked(flat(p), flat(l.at)) { continue; }
        let k = scaled(l.color, f * share);
        sum = Color::new(sum.r + k.r, sum.g + k.g, sum.b + k.b, sum.a + k.a);
        used += 1;
        if used >= 6 { break; }
    }
    sum
}
/// ContactFilter2D
#[repr(C)]
struct Filter { triggers: bool, by_layer: bool, rest: [bool; 4], layers: i32, depths: [f32; 2], angles: [f32; 2] }
impl Filter { const fn of(layers: i32) -> Filter { Filter { triggers: false, by_layer: true, rest: [false; 4], layers, depths: [f32::NEG_INFINITY, f32::INFINITY], angles: [0.0; 2] } } }
/// What casts the shadows from above: Ship, Shadow, Objects
pub const WALLS: i32 = 1 << 9 | 1 << 10 | 1 << 11;
/// Is the line cut by a wall of the game: the `WALLS`? Triggers do not count:
/// on several maps whole rooms are trigger colliders on these layers.
pub fn blocked(a: Vector2, b: Vector2) -> bool {
    static FILTER: Filter = Filter::of(WALLS);
    if (a - b).sqr_magnitude() < 0.0004 { return false; }
    let mut hit = [0; 9];
    linecast(&0, &a, &b, &FILTER, &mut hit);
    hit[8] != 0
}
/// How far something gets from here before it meets a collider on these layers. `most` without one.
pub fn free(from: Vector2, to: Vector2, most: f32, layers: i32) -> f32 {
    let mut hit = unsafe { core::mem::zeroed::<RaycastHit2D>() };
    raycast(&0, &from, &to, most, &Filter::of(layers), &mut hit);
    if hit.m_Collider != 0 { hit.m_Distance } else { most }
}
/// How bright a sum of light looks: as in the buffer on screen.
pub fn soft(light: f32) -> f32 { K * (1.0 - (-light.max(0.0) / K).exp()) }
/// Share of fog at a distance, the same as in the picture.
pub fn fog_at(d: f32, start: f32, end: f32) -> f32 { if d <= start { 0.0 } else if d >= end { 1.0 } else { 1.0 - fog_left(((d - start) / (end - start) * FOG as f32) as usize) } }

// ------------------------------------------------------------------------------------------------------------------ the picture

pub const K: f32 = 3.0;
const TORCH: usize = 160;
const SPILL: usize = 20;
const FOG: usize = 64;
const LAMP: usize = 10;
/// Widest angle of the torch on screen.
const WIDE: f32 = 1.45;

/// A bright core, a wide half shadow without an edge, and a faint light that reaches the rim of the screen.
fn screen_cone(angle: f32) -> f32 { let (a, b, w) = (angle / 0.15, angle / 0.36, 1.0 - smooth(0.0, WIDE, angle)); 0.45 * (-a * a).exp() + 0.72 * (-b * b).exp() + 0.16 * w * w }
fn screen_spill(d: f32) -> f32 { 0.17 * (1.0 - smooth(0.3, 3.4, d)) }
/// How much one layer darkens for a step of light.
fn layer(step: f32) -> f32 { 1.0 - (-step.max(0.0) / K).exp() }
fn black(a: f32) -> Color { Color::new(0.0, 0.0, 0.0, a) }
/// The falloff for a range of 1; for every range the game gives it depends on distance / range alone, so one mesh serves all.
fn unit_falloff(x: f32) -> f32 { let k = x / 0.38; 1.0 / (1.0 + k * k) * (1.0 - smooth(0.68, 1.0, x)) }
fn radius_for(level: f32) -> f32 { let (mut lo, mut hi) = (0.0f32, 1.0f32); for _ in 0..40 { let mid = 0.5 * (lo + hi); if unit_falloff(mid) > level { lo = mid } else { hi = mid } } 0.5 * (lo + hi) }
/// What can still be seen behind shell k of the fog.
fn fog_left(k: usize) -> f32 { if k >= FOG { 0.0 } else { 1.0 - smooth(0.0, 1.0, k as f32 / FOG as f32) * 0.97 } }

/// A ball with `seg` x `rings` faces.
pub fn ball(p: &mut Paint, r: f32, c: Color, seg: u32, rings: u32) {
    let from = p.len();
    for i in 0..=rings {
        let (st, ct) = (PI * i as f32 / rings as f32).sin_cos();
        for j in 0..=seg { let (sp, cp) = (TAU * j as f32 / seg as f32).sin_cos(); p.point(v3(st * cp * r, ct * r, st * sp * r), c); }
    }
    for i in 0..rings { for j in 0..seg { let a = i * (seg + 1) + j; p.quad(from, [a, a + seg + 1, a + seg + 2, a + 1]); } }
}

/// The fog around the eye, for an end of 1.
#[derive(Default)]
struct Fog { mesh: Gc<Mesh>, /** Start / end */ ratio: f32 }
impl Fog { fn fits(&self, ratio: f32) -> bool { self.mesh.alive() && (ratio - self.ratio).abs() < 0.02 } }
/// The meshes of the light, about 7 MB on the card: made with the map, given back after the round.
#[derive(Default)]
pub struct Shells { pub torch: Gc<Mesh>, pub spill: Gc<Mesh>, /** For the picture of the player, and for the one of the stream, which may see less far */ fogs: [Fog; 2], pub lamp: [Gc<Mesh>; 2] }
/// Torch, scattered light, the far and the near halves of a lamp. Takes a while, for a worker.
pub fn shells() -> [Painted; 4] { [torch(), spill(), lamp(true), lamp(false)].map(Paint::done) }
impl Shells {
    pub fn new([torch, spill, far, near]: &[Painted; 4]) -> Shells {
        let fogs = [Fog { mesh: fog(0.55).movable("nf_fog"), ratio: 0.55 }, Fog::default()];
        Shells { torch: torch.mesh("nf_torch"), spill: spill.mesh("nf_spill"), fogs, lamp: [far.mesh("nf_lamp"), near.mesh("nf_lamp")] }
    }
    pub fn alive(&self) -> bool { self.torch.alive() && self.spill.alive() && self.lamp.iter().all(|m| m.alive()) }
    /// The mesh and the size to draw it in. While start and end change alike (as in most of a lights sabotage) the mesh stays.
    pub fn fog(&mut self, stream: bool, start: f32, end: f32) -> (Mesh, f32) {
        let ratio = start / end;
        let own = stream as usize;
        let Some(f) = [own, 1 - own].into_iter().find(|i| self.fogs[*i].fits(ratio)) else {
            let f = &mut self.fogs[own];
            f.ratio = ratio;
            let p = fog(ratio);
            if f.mesh.alive() { p.move_points(*f.mesh) } else { f.mesh = p.movable("nf_fog") }
            return (*f.mesh, end);
        };
        (*self.fogs[f].mesh, end)
    }
    pub fn release(&mut self) { for m in [&self.torch, &self.spill, &self.fogs[0].mesh, &self.fogs[1].mesh, &self.lamp[0], &self.lamp[1]] { destroy(**m); } *self = Shells::default(); }
}
/// In the torch's own space (+Z is the beam) for a range of 1. The falloff drops by the same share from one shell to the next, plus a
/// small floor so that the dim end is covered too.
fn torch() -> Paint {
    const RINGS: u32 = 24;
    const SEG: u32 = 40;
    const EPS: f32 = 0.012;
    let (top, bottom) = ((1.0 + EPS).ln(), EPS.ln());
    // closer together near the axis, where the light bends most
    let ring = |i: u32| WIDE * (i as f32 / RINGS as f32).powf(1.35);
    let (mut p, mut before) = (Paint::default(), 1.0);
    for s in 1..=TORCH {
        let last = s == TORCH;
        let r = if last { 1.0 } else { radius_for((top + (bottom - top) * s as f32 / TORCH as f32).exp() - EPS).max(0.03) };
        let at = if last { 0.0 } else { unit_falloff(r) };
        let step = (before - at).max(0.0);
        before = at;
        if step <= 1e-5 { continue; }
        let shade = |angle: f32| black(layer(step * screen_cone(angle) * 1.3));
        let from = p.len();
        p.point(v3(0.0, 0.0, r), shade(0.0));
        for i in 1..=RINGS {
            let (st, ct) = ring(i).sin_cos();
            let c = shade(ring(i));
            for j in 0..SEG { let (sp, cp) = (TAU * j as f32 / SEG as f32).sin_cos(); p.point(v3(st * cp * r, st * sp * r, ct * r), c); }
        }
        for j in 0..SEG { p.idx.extend([from, from + 1 + j, from + 1 + (j + 1) % SEG]); }
        for i in 1..RINGS { for j in 0..SEG { let (a, b, n) = (1 + (i - 1) * SEG, 1 + i * SEG, (j + 1) % SEG); p.quad(from, [a + j, b + j, b + n, a + n]); } }
    }
    p
}
fn spill() -> Paint {
    let (mut p, mut before) = (Paint::default(), screen_spill(0.0));
    for s in 1..=SPILL {
        let r = 0.2 + s as f32 * (3.2 / SPILL as f32);
        let v = screen_spill(r);
        let step = (before - v).max(0.0) + if s == SPILL { v } else { 0.0 };
        before = v;
        ball(&mut p, r, black(layer(step)), 24, 12);
    }
    p
}
/// Brightest light of a lamp next to itself; it falls off as (1 - d / r) squared.
const LAMP_PEAK: f32 = 0.32;
fn lamp(far: bool) -> Paint {
    let mut p = Paint::default();
    for k in 0..LAMP { let a = layer(LAMP_PEAK / LAMP as f32); ball(&mut p, 1.0 - (k as f32 / LAMP as f32).sqrt(), black(if far { a } else { a / (1.0 - a) }), 20, 10); }
    p
}
/// Size and strength of the shells of the fog. Each takes what lies behind it a step towards the colour of the fog, the last one, of
/// size 1, all the way.
fn fog_layers(start: f32) -> [(f32, f32); FOG] {
    core::array::from_fn(|i| {
        let (before, left) = (fog_left(i), fog_left(i + 1));
        (start + (1.0 - start) * (i + 1) as f32 / FOG as f32, clamp01(if before > 1e-4 { 1.0 - left / before } else { 1.0 }))
    })
}
fn fog(start: f32) -> Painted {
    let mut one = Paint::default();
    ball(&mut one, 1.0, Color::CLEAR, 36, 18);
    Painted::copies(&one, &fog_layers(start).map(|(r, a)| (r, Color::new(a, a, a, a))))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rules() {
        assert!(torch_falloff(0.0, 8.0) == 1.0 && torch_falloff(8.0, 8.0) == 0.0);
        let (eye, to) = (Vector3::ZERO, v3(0.0, 0.0, 1.0));
        let at = |x: f32, z: f32| torch_at(v3(x, 0.0, z), eye, to, eye, 8.0, 1.0);
        assert!(at(0.0, 2.0) > at(0.0, 4.0) && at(0.0, 4.0) > at(3.0, 3.0) && at(0.0, 9.0) == 0.0 && at(0.0, -0.3) == 0.10);
        assert!((torch_falloff(3.0, 8.0) - unit_falloff(3.0 / 8.0)).abs() < 1e-6);
    }
    #[test]
    fn shells() {
        // the layers of one direction give the light of the formula at every distance
        let p = torch();
        let light = |d: f32| { let mut dark = 1.0; for i in 0..p.at.len() { if p.at[i].x == 0.0 && p.at[i].y == 0.0 && p.at[i].z >= d { dark *= 1.0 - p.color[i].a; } } K * (1.0 - dark) };
        for d in [0.05, 0.2, 0.5, 0.8] { let want = soft(unit_falloff(d) * screen_cone(0.0) * 1.3); assert!((light(d) - want).abs() < 0.03, "{d}: {} {want}", light(d)); }
        assert_eq!((p.len(), p.idx.len() % 3), ((TORCH as u32) * (24 * 40 + 1), 0));
        for _ in 0..3 { let t = std::time::Instant::now(); let made = std::hint::black_box(fog(0.5)); println!("fog made in {:?}", t.elapsed()); drop(made); }
        let left: f32 = fog_layers(0.5).iter().filter(|(r, _)| *r <= 0.75).map(|(_, a)| 1.0 - a).product();
        assert!((1.0 - left - fog_at(7.5, 5.0, 10.0)).abs() < 1e-3 && fog_at(4.0, 5.0, 10.0) == 0.0 && fog_at(11.0, 5.0, 10.0) == 1.0);
    }
}
