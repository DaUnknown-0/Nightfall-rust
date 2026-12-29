//! Everything drawn that comes from no package, made in code once: the sky with its stars, the sheets, the glass of the torch, the claws of
//! the werewolf, the dark rim, and small pictures (marker, glow, a plain crewmate, the face of a stand-in door). No picture of the game.
use super::gpu::*;
use super::math::*;
use game::*;
use il2::prelude::*;
use std::f32::consts::TAU;

/// `System.Random` with a seed: the stars stand where they stood in C#.
struct Dice { t: [i32; 56], i: usize }
impl Dice {
    fn new(seed: i32) -> Dice {
        let (mut j, mut k, mut at, mut t) = (161_803_398 - seed, 1, 0, [0; 56]);
        t[55] = j;
        for _ in 1..55 { at = (at + 21) % 55; t[at] = k; k = j - k; if k < 0 { k += i32::MAX; } j = t[at]; }
        for _ in 0..4 { for i in 1..56 { t[i] = i32::wrapping_sub(t[i], t[1 + (i + 30) % 55]); if t[i] < 0 { t[i] += i32::MAX; } } }
        Dice { t, i: 0 }
    }
    /// 0 to 1
    fn next(&mut self) -> f32 {
        self.i = self.i % 55 + 1;
        let mut v = self.t[self.i].wrapping_sub(self.t[(self.i + 20) % 55 + 1]);
        if v == i32::MAX { v -= 1; }
        if v < 0 { v += i32::MAX; }
        self.t[self.i] = v;
        (v as f64 * (1.0 / i32::MAX as f64)) as f32
    }
}

/// A dome around the eye; None for a kind without a sky.
pub fn sky(kind: &str) -> Option<Paint> {
    let (zenith, horizon, stars) = match kind {
        "space" => (Color::rgb(0.005, 0.006, 0.02), Color::rgb(0.03, 0.03, 0.08), 2400), "night" => (Color::rgb(0.01, 0.015, 0.05), Color::rgb(0.07, 0.09, 0.16), 1300),
        "dusk" => (Color::rgb(0.05, 0.05, 0.14), Color::rgb(0.45, 0.22, 0.18), 300), "overcast" => (Color::rgb(0.10, 0.11, 0.13), Color::rgb(0.16, 0.17, 0.19), 0), _ => return None,
    };
    const R: f32 = 300.0;
    const RINGS: usize = 24;
    let mut s = Paint::default();
    super::light::ball(&mut s, R, Color::WHITE, 48, RINGS as u32);
    for (i, row) in s.color.chunks_mut(49).enumerate() {
        let h = (std::f32::consts::PI * i as f32 / RINGS as f32).cos();
        row.fill(if h < 0.0 { horizon.lerp(scaled(horizon, 0.35), -h * 3.0) } else { horizon.lerp(zenith, h.min(1.0).powf(0.6)) });
    }
    let across = |d: Vector3| { let t = cross(d, UP).normalized(); if t.sqr_magnitude() < 0.01 { v3(1.0, 0.0, 0.0) } else { t } };
    let mut dice = Dice::new(1207);
    for _ in 0..stars {
        // evenly over the upper half, a little below the horizon too
        let y = dice.next() * 1.05 - 0.05;
        let (sin, cos) = (dice.next() * TAU).sin_cos();
        let r = (1.0 - y * y).max(0.0).sqrt();
        let to = v3(r * cos, y, r * sin);
        let big = dice.next();
        let size = if big > 0.985 { 1.5 } else if big > 0.9 { 0.9 } else { 0.5 };
        let bright = 0.35 + 0.65 * dice.next();
        let tint = if dice.next() < 0.2 { Color::rgb(1.0, 0.85, 0.7) } else if dice.next() < 0.3 { Color::rgb(0.75, 0.85, 1.0) } else { Color::WHITE };
        let c = scaled(tint, bright * clamp01(y * 6.0 + 0.6));
        let (p, a) = (to * (R * 0.98), across(to));
        let b = cross(to, a);
        let from = s.len();
        for q in [p + a * size, p + b * size, p - a * size, p - b * size] { s.point(q, c); }
        s.quad(from, [0, 1, 2, 3]);
    }
    if matches!(kind, "space" | "night") {
        // a soft band of haze (the galaxy)
        for k in 0..220 {
            let a = k as f32 / 220.0 * TAU;
            let to = v3(a.cos(), 0.35 + 0.25 * (a * 2.0).sin(), a.sin()).normalized();
            let (p, x) = (to * (R * 0.99), cross(to, UP).normalized() * 6.0);
            let y = cross(to, x).normalized() * (10.0 + 6.0 * (a * 5.0).sin());
            let c = scaled(Color::rgb(0.05, 0.05, 0.09), if kind == "space" { 1.0 } else { 0.6 });
            let from = s.len();
            for (q, k) in [(p + x + y, 0.2), (p - x + y, 0.2), (p - x - y, 1.0), (p + x - y, 1.0)] { s.point(q, scaled(c, k)); }
            s.quad(from, [0, 1, 2, 3]);
        }
    }
    Some(s)
}

/// The glass of the torch, bright by itself.
pub fn lens() -> Paint {
    let mut s = Paint::default();
    s.point(v3(0.0, 0.0, 0.0895), Color::rgb(1.0, 0.97, 0.85));
    for i in 0..=20 { let (sin, cos) = (i as f32 * TAU / 20.0).sin_cos(); s.point(v3(cos * 0.049, sin * 0.049, 0.0895), Color::rgb(1.0, 0.85, 0.55)); }
    for i in 1..=20 { s.idx.extend([0, i, i + 1]); }
    s
}
/// Two clawed paws in the lower corners, in front of the eye.
pub fn claws() -> Paint {
    let mut s = Paint::default();
    let (fur, light, nail, dark) = (Color::rgb(0.13, 0.08, 0.06), Color::rgb(0.30, 0.18, 0.12), Color::rgb(0.75, 0.70, 0.62), Color::rgb(0.25, 0.2, 0.18));
    for side in [-1.0f32, 1.0] {
        let c = v3(0.36 * side, -0.34, 0.62);
        let from = s.len();
        s.point(c, light);
        for i in 0..=12 {
            let (sin, cos) = mix(0.2, 2.9, i as f32 / 12.0).sin_cos();
            let r = 0.17 + 0.03 * (i as f32 * 2.1).sin();
            s.point(c + v3(cos * r * side, sin * r * 0.75 - 0.05, 0.0), fur);
        }
        for i in 1..=12 { s.idx.extend([from, from + i, from + i + 1]); }
        // four claws curving up and inwards
        for k in 0..4 {
            let (sin, cos) = mix(0.55, 2.45, k as f32 / 3.0).sin_cos();
            let root = c + v3(cos * 0.15 * side, sin * 0.11, -0.01);
            let to = v3(cos * side * 0.6 - side * 0.25, 1.0, 0.0).normalized();
            let across = v3(to.y, -to.x, 0.0);
            let from = s.len();
            for i in 0..=6 {
                let t = i as f32 / 6.0;
                let p = root + to * (t * 0.13) + v3(-side * t * t * 0.05, 0.0, -0.005);
                s.point(p + across * (0.018 * (1.0 - t)), dark.lerp(nail, t));
                s.point(p - across * (0.018 * (1.0 - t)), dark.lerp(scaled(nail, 0.8), t));
            }
            for i in 0..6 { let q = from + i * 2; s.idx.extend([q, q + 2, q + 1, q + 1, q + 2, q + 3]); }
        }
    }
    s
}
/// Over the whole screen: clear in the middle, dark in the corners.
pub fn rim() -> Paint {
    const N: u32 = 24;
    let mut s = Paint::default();
    for j in 0..=N { for i in 0..=N { let (x, y) = (i as f32 / N as f32 * 2.0 - 1.0, j as f32 / N as f32 * 2.0 - 1.0); s.point(v3(x, y, 0.5), Color::WHITE.alpha(smooth(0.55, 1.45, (x * x * 0.8 + y * y).sqrt()))); } }
    for j in 0..N { for i in 0..N { let a = j * (N + 1) + i; s.idx.extend([a, a + N + 2, a + 1, a, a + N + 1, a + N + 2]); } }
    s
}

/// A glowing pin: a diamond over a soft glow, white.
pub fn marker() -> Gc<Texture2D> {
    painted(64, 128, |u, v| {
        let d = (u - 0.5).abs() * 2.0 + (v - 0.62).abs() / 0.36;
        let diamond = 1.0 - smooth(0.85, 1.0, d);
        let stem = (1.0 - smooth(0.06, 0.1, (u - 0.5).abs())) * (1.0 - smooth(0.2, 0.26, v)) * smooth(0.0, 0.04, v);
        let halo = (1.0 - ((u - 0.5).powi(2) * 4.0 + (v - 0.62).powi(2) * 4.0).sqrt()).max(0.0).powi(2) * 0.6;
        grey(0.75 + 0.25 * (1.0 - smooth(0.25, 0.5, d))).alpha(clamp01(diamond.max(stem).max(halo)))
    })
}
/// A soft round glow
pub fn glow() -> Gc<Texture2D> {
    painted(64, 64, |u, v| {
        let d = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt() * 2.0;
        let rest = smooth(0.15, 0.35, d);
        Color::new(1.0, 1.0 - 0.2 * rest, 1.0 - 0.4 * rest, (1.0 - d).max(0.0).powf(1.6))
    })
}
/// A plain white crewmate until there is a picture of the real one.
pub fn crewmate() -> Gc<Texture2D> {
    painted(64, 96, |u, y| {
        let x = (u - 0.5) * 2.0;
        let body = x * x / 0.72 + ((y - 0.55).max(0.0) / 0.42).powi(2) <= 1.0 && y > 0.18 && x.abs() < 0.85;
        let legs = y <= 0.2 && x.abs() < 0.82 && x.abs() > 0.08;
        let pack = x < -0.78 && x > -1.0 && y > 0.3 && y < 0.7;
        if ((x - 0.25) / 0.5).powi(2) + ((y - 0.66) / 0.12).powi(2) <= 1.0 { Color::rgb(0.6, 0.85, 0.95) } else if body || legs || pack { grey(0.75 + 0.25 * clamp01(1.0 - (x + 0.3).abs())) } else { Color::CLEAR }
    })
}
/// A steel door with a frame, two panels per half, a seam and a warning band near the floor.
pub fn door() -> Gc<Texture2D> {
    let steel = Color::rgb(0.50, 0.55, 0.60);
    painted(128, 256, |u, v| {
        let edge = (u.min(1.0 - u) * 2.2).min(v.min(1.0 - v) * 4.4);
        if edge < 0.06 { return dimmed(steel, 0.55 + 2.5 * edge); }
        if v > 0.07 && v < 0.15 { return if ((u * 2.2 + v * 4.4) * 2.5).fract() < 0.5 { Color::rgb(0.92, 0.74, 0.16) } else { Color::rgb(0.12, 0.12, 0.13) }; }
        if (u - 0.5).abs() < 0.012 { return dimmed(steel, 0.45); }
        let (pu, pv) = ((u * 2.0).fract(), if v < 0.55 { (v - 0.19) / 0.33 } else { (v - 0.58) / 0.36 });
        if pu > 0.12 && pu < 0.88 && pv > 0.0 && pv < 1.0 {
            let k = if ((pu - 0.12).min(0.88 - pu) * 3.0).min(pv.min(1.0 - pv)) < 0.03 { 0.78 } else { 1.08 - 0.06 * v };
            return Color::rgb(steel.r * k, steel.g * k, steel.b * k * 1.02);
        }
        dimmed(steel, 0.96 + 0.04 * super::light::noise(u * 9.0, v * 17.0))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dice() {
        // new Random(1207): the first values of .NET
        let mut d = Dice::new(1207);
        let v: Vec<f32> = (0..200).map(|_| d.next()).collect();
        assert!(v.iter().all(|v| (0.0..1.0).contains(v)));
        println!("{:?}", &v[..4]);
    }
    #[test]
    fn whole() {
        assert!(sky("none").is_none());
        for p in [sky("night").unwrap(), sky("dusk").unwrap(), lens(), claws(), rim()] { assert!(p.idx.iter().all(|i| *i < p.len()) && p.at.len() == p.color.len() && p.idx.len() % 3 == 0); }
    }
}
