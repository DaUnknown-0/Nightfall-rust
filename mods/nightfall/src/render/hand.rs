//! The gloved hand with the torch: a torch with a ribbed head, a button and a coloured band, and a glove in the colour of the player.
//! The light is in the vertex colours (three soft steps, like the drawn figures), and so is the ink line: every part is there a second
//! time, a little fatter, dark and turned inside out. Without back sides only the far side of that shell is left, the line around the part.
//! Space: the torch's own, metres, +Z along the beam, +Y up, +X to the right.
use super::gpu::*;
use super::math::*;
use il2::math::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const LINE: f32 = 0.0026;
const INK: Color = Color::rgb(0.055, 0.045, 0.075);
/// Where hand and torch are in front of the eye.
pub const REST: Vector3 = v3(0.215, -0.178, 0.475);

pub fn torch() -> Paint {
    let mut s = Paint::default();
    let (grip, steel, bright, band) = (Color::rgb(0.20, 0.21, 0.27), Color::rgb(0.47, 0.51, 0.61), Color::rgb(0.80, 0.84, 0.92), Color::rgb(0.98, 0.66, 0.16));
    const E: f32 = 0.0012;
    // the grip behind and between the fingers
    lathe(&mut s, &[(-0.30, 0.0, grip), (-0.30, 0.026, grip), (-0.285, 0.030, grip), (-0.012, 0.030, grip)]);
    // neck, coloured band, ribbed head, rim
    lathe(&mut s, &[(-0.014, 0.030, steel), (0.0, 0.036, steel), (0.006, 0.0365, steel), (0.006 + E, 0.0405, band), (0.019, 0.0405, band), (0.019 + E, 0.040, steel), (0.030, 0.0465, steel), (0.036, 0.0475, steel), (0.036 + E, 0.0440, grip), (0.042, 0.0445, grip),
        (0.042 + E, 0.0495, steel), (0.049, 0.0505, steel), (0.049 + E, 0.0470, grip), (0.055, 0.0475, grip), (0.055 + E, 0.0530, steel), (0.066, 0.0550, steel), (0.066 + E, 0.0585, bright), (0.086, 0.0600, bright), (0.090, 0.0560, bright), (0.0885, 0.0480, grip)]);
    // the button under the thumb
    tube(&mut s, Color::rgb(0.93, 0.24, 0.20), 12, 6, 1.0, UP, &[(v3(0.0, 0.030, -0.012), 0.0085), (v3(0.0, 0.0345, -0.004), 0.0085)]);
    s
}
/// White; it is drawn in the player's colour.
pub fn glove() -> Paint {
    let mut s = Paint::default();
    let cloth = Color::WHITE;
    // three fingers from the palm (right) under the grip and up on the left
    for (i, (r, tip)) in [(0.0190, 146.0), (0.0190, 140.0), (0.0172, 148.0)].into_iter().enumerate() {
        let z = -0.034 - i as f32 * 0.0355;
        let path: Vec<_> = (0..8).map(|k| {
            let t = k as f32 / 7.0;
            let (sin, cos) = mix(380.0, tip, t).to_radians().sin_cos();
            let rr = 0.030 + r * mix(1.05, 0.80, t);
            (v3(cos * rr, sin * rr, z + 0.006 * (t * PI).sin()), r * mix(1.06, 0.96, t))
        }).collect();
        tube(&mut s, cloth, 16, 24, 1.0, v3(0.0, 0.0, 1.0), &path);
    }
    // palm and back of the hand
    tube(&mut s, cloth, 22, 14, 0.80, v3(0.9, 0.3, 0.0), &[(v3(0.040, 0.012, -0.020), 0.024), (v3(0.047, 0.012, -0.055), 0.041), (v3(0.050, 0.008, -0.095), 0.043), (v3(0.056, -0.004, -0.135), 0.039), (v3(0.066, -0.022, -0.178), 0.036)]);
    // thumb: over the grip, forward to the button
    tube(&mut s, cloth, 16, 16, 1.0, UP, &[(v3(0.050, 0.026, -0.106), 0.0215), (v3(0.034, 0.046, -0.084), 0.0215), (v3(0.014, 0.056, -0.060), 0.0200), (v3(0.000, 0.049, -0.034), 0.0205)]);
    // sleeve, then the cuff over it
    tube(&mut s, Color::rgb(0.86, 0.86, 0.90), 26, 14, 1.0, UP, &[(v3(0.060, -0.012, -0.150), 0.043), (v3(0.080, -0.045, -0.215), 0.052), (v3(0.112, -0.100, -0.320), 0.062)]);
    ring(&mut s, cloth, v3(0.0585, -0.009, -0.143), v3(-0.27, 0.42, 0.87), 0.041, 0.0145);
    s
}
/// The player's colour, never so dark that the hand is gone.
pub fn glove_tint(c: Color, lit: f32) -> Color { let f = |v: f32| (0.10 + 0.90 * v) * lit; Color::rgb(f(c.r), f(c.g), f(c.b)) }

/// The ink shell is wound the other way.
fn face(s: &mut Paint, from: u32, [a, b, c, d]: [u32; 4], ink: bool) { s.quad(from, if ink { [a, d, c, b] } else { [a, b, c, d] }); }

/// A body turned around +Z; an edge where two neighbouring points nearly share their z.
fn lathe(s: &mut Paint, prof: &[(f32, f32, Color)]) {
    const SEG: u32 = 28;
    for ink in [true, false] {
        for (i, w) in prof.windows(2).enumerate() {
            let ((z0, r0, _), (z1, r1, c)) = (w[0], w[1]);
            let (dz, dr) = (z1 - z0, r1 - r0);
            let len = (dz * dz + dr * dr).sqrt();
            if len < 1e-6 { continue; }
            let from = s.len();
            for j in 0..=SEG {
                let (y, x) = (j as f32 * TAU / SEG as f32).sin_cos();
                if ink {
                    s.point(v3(x * (r0 + LINE), y * (r0 + LINE), if i == 0 { z0 - LINE } else { z0 }), INK);
                    s.point(v3(x * (r1 + LINE), y * (r1 + LINE), if i == prof.len() - 2 { z1 + LINE } else { z1 }), INK);
                } else {
                    let c = tone(c, v3(x * dz / len, y * dz / len, -dr / len));
                    s.point(v3(x * r0, y * r0, z0), c);
                    s.point(v3(x * r1, y * r1, z1), c);
                }
            }
            for j in 0..SEG { face(s, from + j * 2, [0, 2, 3, 1], ink); }
        }
    }
}

/// A tube with round ends along a smooth curve through the points; `flat` squeezes it along `axis`.
fn tube(s: &mut Paint, c: Color, seg: u32, steps: usize, flat: f32, axis: Vector3, pts: &[(Vector3, f32)]) {
    const CAP: usize = 6;
    let n = pts.len();
    let line: Vec<(Vector3, f32)> = (0..=steps).map(|i| {
        let u = i as f32 / steps as f32 * (n - 1) as f32;
        let k = (u as usize).min(n - 2);
        let t = u - k as f32;
        let (a, b, d, e) = (pts[k.saturating_sub(1)], pts[k], pts[k + 1], pts[(k + 2).min(n - 1)]);
        (spline(a.0, b.0, d.0, e.0, t), mix(b.1, d.1, t * t * (3.0 - 2.0 * t)))
    }).collect();
    let dir = |i: usize| (line[(i + 1).min(steps)].0 - line[i.saturating_sub(1)].0).normalized();
    // middle, direction, radius and slope of every ring: round start, curve, round end
    let cap = |k: usize| (k as f32 / CAP as f32 * FRAC_PI_2).sin_cos();
    let mut rings: Vec<(Vector3, Vector3, f32, f32)> = (0..CAP).map(|k| { let ((sin, cos), (p, r)) = (cap(k), line[0]); (p - dir(0) * (r * cos), dir(0), r * sin, -cos) }).collect();
    rings.extend(line.iter().enumerate().map(|(i, (p, r))| (*p, dir(i), *r, 0.0)));
    rings.extend((0..CAP).rev().map(|k| { let ((sin, cos), (p, r)) = (cap(k), line[steps]); (p + dir(steps) * (r * cos), dir(steps), r * sin, cos) }));
    for ink in [true, false] {
        let from = s.len();
        // the frame is carried along the curve, so the tube never twists
        let mut up = axis;
        for (at, d, r, slope) in &rings {
            up = (up - *d * up.dot(*d)).normalized();
            let right = cross(up, *d);
            let cs = (1.0 - slope * slope).max(0.0).sqrt();
            for j in 0..=seg {
                let (sin, cos) = (j as f32 * TAU / seg as f32).sin_cos();
                let normal = (right * cos + up * (sin / flat)).normalized() * cs + *d * *slope;
                let p = *at + (right * cos + up * (sin * flat)) * *r;
                if ink { s.point(p + normal * LINE, INK); } else { s.point(p, tone(c, normal)); }
            }
        }
        for i in 0..rings.len() as u32 - 1 { for j in 0..seg { face(s, from + i * (seg + 1) + j, [0, 1, seg + 2, seg + 1], ink); } }
    }
}

/// The cuff
fn ring(s: &mut Paint, c: Color, at: Vector3, axis: Vector3, big: f32, small: f32) {
    const SEG: u32 = 30;
    const SUB: u32 = 14;
    let axis = axis.normalized();
    let u = cross(UP, axis).normalized();
    let v = cross(axis, u);
    for ink in [true, false] {
        let from = s.len();
        for i in 0..=SEG {
            let (sin, cos) = (i as f32 * TAU / SEG as f32).sin_cos();
            let o = u * cos + v * sin;
            for j in 0..=SUB {
                let (sin, cos) = (j as f32 * TAU / SUB as f32).sin_cos();
                let normal = o * cos + axis * sin;
                s.point(at + o * big + normal * if ink { small + LINE } else { small }, if ink { INK } else { tone(c, normal) });
            }
        }
        for i in 0..SEG { for j in 0..SUB { face(s, from + i * (SUB + 1) + j, [0, SUB + 1, SUB + 2, 1], ink); } }
    }
}

fn spline(a: Vector3, b: Vector3, c: Vector3, d: Vector3, t: f32) -> Vector3 {
    (b * 2.0 + (c - a) * t + (a * 2.0 - b * 5.0 + c * 4.0 - d) * (t * t) + (b * 3.0 - a - c * 3.0 + d) * (t * t * t)) * 0.5
}
/// Shadow, body tone and a small patch of light with soft edges; the shadow leans to blue. The light comes over the left shoulder.
fn tone(c: Color, normal: Vector3) -> Color {
    let l = normal.normalized().dot(v3(-0.40, 0.70, -0.62).normalized());
    let (body, hi) = (smooth(-0.05, 0.24, l), smooth(0.86, 0.96, l));
    let f = |v: f32, dark: f32, lit: f32| v * mix(dark, lit, body) * (1.0 + 0.10 * hi) + 0.09 * hi;
    Color::rgb(f(c.r, 0.50, 0.96), f(c.g, 0.48, 0.95), f(c.b, 0.62, 0.95))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn closed() { for p in [torch(), glove()] { assert!(p.idx.iter().all(|i| *i < p.len()) && p.idx.len() % 6 == 0 && p.at.iter().all(|p| p.magnitude() < 0.5)); } }
}
