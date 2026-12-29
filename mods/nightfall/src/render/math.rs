//! What the plain structs of `il2::math` leave out: matrices, turned directions, boxes, and the curves of the light. Formulas and
//! rounding are Unity's. Game coordinates are (x, y) with a height h; in Unity's space that is (x, h, y).
use il2::math::*;
use std::f32::consts::{PI, TAU};

pub fn clamp01(v: f32) -> f32 { v.clamp(0.0, 1.0) }
pub fn mix(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * clamp01(t) }
/// Smoothstep between two edges.
pub fn smooth(e0: f32, e1: f32, x: f32) -> f32 { let t = clamp01((x - e0) / (e1 - e0)); t * t * (3.0 - 2.0 * t) }
pub fn wrap_angle(mut a: f32) -> f32 { while a > PI { a -= TAU; } while a < -PI { a += TAU; } a }
pub fn cross(a: Vector3, b: Vector3) -> Vector3 { v3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x) }
pub fn low(a: Vector3, b: Vector3) -> Vector3 { v3(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z)) }
pub fn high(a: Vector3, b: Vector3) -> Vector3 { v3(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z)) }
pub fn all(v: f32) -> Vector3 { v3(v, v, v) }
pub const UP: Vector3 = v3(0.0, 1.0, 0.0);
/// The place on the map below a point in space.
pub fn flat(v: Vector3) -> Vector2 { v2(v.x, v.z) }
pub fn grey(v: f32) -> Color { Color::rgb(v, v, v) }
/// Colour times number, alpha too.
pub fn scaled(c: Color, k: f32) -> Color { Color::new(c.r * k, c.g * k, c.b * k, c.a * k) }
/// Colour times number, alpha kept.
pub fn dimmed(c: Color, k: f32) -> Color { Color::new(c.r * k, c.g * k, c.b * k, c.a) }
pub fn lum(c: Color) -> f32 { 0.3 * c.r + 0.55 * c.g + 0.15 * c.b }

/// Centre and half size.
#[derive(Clone, Copy, Default, Debug)]
pub struct Cuboid { pub c: Vector3, pub e: Vector3 }
impl Cuboid {
    pub fn between(min: Vector3, max: Vector3) -> Cuboid { let e = (max - min) * 0.5; Cuboid { c: min + e, e } }
    pub fn min(&self) -> Vector3 { self.c - self.e }
    pub fn max(&self) -> Vector3 { self.c + self.e }
    pub fn with(self, o: Cuboid) -> Cuboid { Cuboid::between(low(self.min(), o.min()), high(self.max(), o.max())) }
    pub fn sqr_distance(&self, p: Vector3) -> f32 {
        let d = |p: f32, c: f32, e: f32| ((p - c).abs() - e).max(0.0);
        v3(d(p.x, self.c.x, self.e.x), d(p.y, self.c.y, self.e.y), d(p.z, self.c.z, self.e.z)).sqr_magnitude()
    }
}

pub fn quat(x: f32, y: f32, z: f32, w: f32) -> Quaternion { Quaternion { x, y, z, w } }
/// Degrees, around Z, then X, then Y.
pub fn euler(x: f32, y: f32, z: f32) -> Quaternion {
    let ((sx, cx), (sy, cy), (sz, cz)) = ((x.to_radians() * 0.5).sin_cos(), (y.to_radians() * 0.5).sin_cos(), (z.to_radians() * 0.5).sin_cos());
    quat(cy * sx * cz + sy * cx * sz, sy * cx * cz - cy * sx * sz, cy * cx * sz - sy * sx * cz, cy * cx * cz + sy * sx * sz)
}
pub fn angle_axis(degrees: f32, axis: Vector3) -> Quaternion {
    let m = axis.magnitude();
    if m <= 1e-6 { return Quaternion::IDENTITY; }
    let (s, c) = (degrees.to_radians() * 0.5).sin_cos();
    quat(axis.x * s / m, axis.y * s / m, axis.z * s / m, c)
}

/// Column by column, as Unity keeps it: `m[column][row]`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Mat(pub [[f32; 4]; 4]);
il2::abi_same!(Mat);
impl Mat {
    pub const ONE: Mat = Mat([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
    pub fn basis(x: Vector3, y: Vector3, z: Vector3, at: Vector3) -> Mat { Mat([[x.x, x.y, x.z, 0.0], [y.x, y.y, y.z, 0.0], [z.x, z.y, z.z, 0.0], [at.x, at.y, at.z, 1.0]]) }
    pub fn moved(t: Vector3) -> Mat { Self::ball(t, 1.0) }
    /// Moved and grown alike in all directions.
    pub fn ball(t: Vector3, s: f32) -> Mat { Self::basis(v3(s, 0.0, 0.0), v3(0.0, s, 0.0), v3(0.0, 0.0, s), t) }
    pub fn trs(t: Vector3, q: Quaternion, s: Vector3) -> Mat {
        let (x2, y2, z2) = (q.x * 2.0, q.y * 2.0, q.z * 2.0);
        let (xx, yy, zz, xy, xz, yz) = (q.x * x2, q.y * y2, q.z * z2, q.x * y2, q.x * z2, q.y * z2);
        let (wx, wy, wz) = (q.w * x2, q.w * y2, q.w * z2);
        Self::basis(v3(1.0 - (yy + zz), xy + wz, xz - wy) * s.x, v3(xy - wz, 1.0 - (xx + zz), yz + wx) * s.y, v3(xz + wy, yz - wx, 1.0 - (xx + yy)) * s.z, t)
    }
    /// +Z along `to`, upright.
    pub fn looking(at: Vector3, to: Vector3, s: Vector3) -> Mat {
        let z = to.normalized();
        let x = cross(UP, z);
        let x = if x.sqr_magnitude() < 1e-10 { v3(1.0, 0.0, 0.0) } else { x.normalized() };
        Self::basis(x * s.x, cross(z, x) * s.y, z * s.z, at)
    }
    /// OpenGL's convention. `fov` is vertical, in radians.
    pub fn perspective(fov: f32, aspect: f32, near: f32, far: f32) -> Mat {
        let (cot, d) = (1.0 / (fov * 0.5).tan(), near - far);
        Mat([[cot / aspect, 0.0, 0.0, 0.0], [0.0, cot, 0.0, 0.0], [0.0, 0.0, (far + near) / d, -1.0], [0.0, 0.0, 2.0 * near * far / d, 0.0]])
    }
    pub fn point(&self, p: Vector3) -> Vector3 { let m = &self.0; let r = |i: usize| m[0][i] * p.x + m[1][i] * p.y + m[2][i] * p.z + m[3][i]; v3(r(0), r(1), r(2)) }
    /// A matrix without an inverse gives zeros.
    pub fn inverse(&self) -> Mat {
        let m = self.0.map(|c| c.map(|v| v as f64));
        // the 2x2 minors of the upper and the lower two rows
        let two = |r: usize, a: usize, b: usize| m[a][r] * m[b][r + 1] - m[b][r] * m[a][r + 1];
        let (s0, s1, s2, s3, s4, s5) = (two(0, 0, 1), two(0, 0, 2), two(0, 0, 3), two(0, 1, 2), two(0, 1, 3), two(0, 2, 3));
        let (c0, c1, c2, c3, c4, c5) = (two(2, 0, 1), two(2, 0, 2), two(2, 0, 3), two(2, 1, 2), two(2, 1, 3), two(2, 2, 3));
        let det = s0 * c5 - s1 * c4 + s2 * c3 + s3 * c2 - s4 * c1 + s5 * c0;
        if det == 0.0 { return Mat([[0.0; 4]; 4]); }
        let a = |r: usize, c: usize| m[c][r];
        let f = |v: f64| (v / det) as f32;
        Mat([
            [f(a(1, 1) * c5 - a(1, 2) * c4 + a(1, 3) * c3), f(-a(1, 0) * c5 + a(1, 2) * c2 - a(1, 3) * c1), f(a(1, 0) * c4 - a(1, 1) * c2 + a(1, 3) * c0), f(-a(1, 0) * c3 + a(1, 1) * c1 - a(1, 2) * c0)],
            [f(-a(0, 1) * c5 + a(0, 2) * c4 - a(0, 3) * c3), f(a(0, 0) * c5 - a(0, 2) * c2 + a(0, 3) * c1), f(-a(0, 0) * c4 + a(0, 1) * c2 - a(0, 3) * c0), f(a(0, 0) * c3 - a(0, 1) * c1 + a(0, 2) * c0)],
            [f(a(3, 1) * s5 - a(3, 2) * s4 + a(3, 3) * s3), f(-a(3, 0) * s5 + a(3, 2) * s2 - a(3, 3) * s1), f(a(3, 0) * s4 - a(3, 1) * s2 + a(3, 3) * s0), f(-a(3, 0) * s3 + a(3, 1) * s1 - a(3, 2) * s0)],
            [f(-a(2, 1) * s5 + a(2, 2) * s4 - a(2, 3) * s3), f(a(2, 0) * s5 - a(2, 2) * s2 + a(2, 3) * s1), f(-a(2, 0) * s4 + a(2, 1) * s2 - a(2, 3) * s0), f(a(2, 0) * s3 - a(2, 1) * s1 + a(2, 2) * s0)],
        ])
    }
}
impl core::ops::Mul for Mat {
    type Output = Mat;
    fn mul(self, b: Mat) -> Mat { Mat(core::array::from_fn(|c| core::array::from_fn(|r| (0..4).map(|k| self.0[k][r] * b.0[c][k]).sum()))) }
}

/// The six planes of a view: inside is `n . p + d >= 0`.
pub struct Frustum([(Vector3, f32); 6]);
impl Frustum {
    /// From projection * view.
    pub fn of(m: &Mat) -> Frustum {
        let row = |r: usize| (v3(m.0[0][r], m.0[1][r], m.0[2][r]), m.0[3][r]);
        let w = row(3);
        Frustum(core::array::from_fn(|i| {
            let (n, d) = row(i / 2);
            let k = if i % 2 == 0 { 1.0 } else { -1.0 };
            let (n, d) = (w.0 + n * k, w.1 + d * k);
            let l = n.magnitude();
            (n / l, d / l)
        }))
    }
    pub fn ball(&self, c: Vector3, r: f32) -> bool { self.0.iter().all(|(n, d)| n.dot(c) + d >= -r) }
    pub fn cuboid(&self, b: &Cuboid) -> bool { self.0.iter().all(|(n, d)| n.dot(b.c) + d >= -(b.e.x * n.x.abs() + b.e.y * n.y.abs() + b.e.z * n.z.abs())) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: Vector3, b: Vector3) -> bool { a.distance(b) < 1e-4 }
    #[test]
    fn matrices() {
        let m = Mat::trs(v3(1.0, 2.0, 3.0), euler(20.0, 130.0, -40.0), v3(1.0, 2.0, 0.5));
        let p = v3(0.3, -4.0, 2.0);
        assert!(near((m.inverse() * m).point(p), p) && near(m.inverse().point(m.point(p)), p));
        assert!(near((Mat::moved(v3(1.0, 0.0, 0.0)) * Mat::ball(v3(0.0, 1.0, 0.0), 2.0)).point(p), v3(1.6, -7.0, 4.0)));
        let p4 = Mat::perspective(1.2, 1.5, 0.03, 500.0);
        let i = p4 * p4.inverse();
        assert!((0..16).all(|k| (i.0[k / 4][k % 4] - Mat::ONE.0[k / 4][k % 4]).abs() < 1e-4));
        assert_eq!(Mat([[0.0; 4]; 4]).inverse(), Mat([[0.0; 4]; 4]));
        // yaw 90 degrees turns forward to the right
        assert!(near(Mat::trs(Vector3::ZERO, euler(0.0, 90.0, 0.0), Vector3::ONE).point(v3(0.0, 0.0, 1.0)), v3(1.0, 0.0, 0.0)));
        assert!(near(Mat::looking(Vector3::ZERO, v3(1.0, 0.0, 0.0), Vector3::ONE).point(v3(0.0, 0.0, 1.0)), v3(1.0, 0.0, 0.0)));
        assert!(near(Mat::trs(Vector3::ZERO, angle_axis(90.0, UP), Vector3::ONE).point(v3(0.0, 0.0, 2.0)), v3(2.0, 0.0, 0.0)));
    }
    #[test]
    fn seen() {
        let view = Mat::looking(Vector3::ZERO, v3(0.0, 0.0, 1.0), v3(1.0, 1.0, -1.0)).inverse();
        let f = Frustum::of(&(Mat::perspective(1.0, 1.0, 0.1, 100.0) * view));
        assert!(f.ball(v3(0.0, 0.0, 5.0), 0.1) && !f.ball(v3(0.0, 0.0, -5.0), 0.1) && !f.ball(v3(9.0, 0.0, 5.0), 0.1) && f.ball(v3(9.0, 0.0, 5.0), 8.0));
        assert!(f.cuboid(&Cuboid { c: v3(0.0, 0.0, 5.0), e: all(1.0) }) && !f.cuboid(&Cuboid { c: v3(0.0, 40.0, 5.0), e: all(1.0) }));
        let b = Cuboid::between(v3(0.0, 0.0, 0.0), v3(1.0, 1.0, 1.0)).with(Cuboid::between(v3(2.0, 0.0, 0.0), v3(3.0, 1.0, 1.0)));
        assert_eq!((b.min(), b.max(), b.sqr_distance(v3(5.0, 0.5, 0.5))), (v3(0.0, 0.0, 0.0), v3(3.0, 1.0, 1.0), 4.0));
    }
    #[test]
    fn curves() { assert!((wrap_angle(4.0) + 2.283_185).abs() < 1e-5 && smooth(0.0, 1.0, 0.5) == 0.5 && smooth(1.0, 0.0, 0.25) == 0.84375 && lum(Color::WHITE) == 1.0); }
}
