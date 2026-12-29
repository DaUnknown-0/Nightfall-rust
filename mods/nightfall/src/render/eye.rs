//! Keeps the camera out of the walls. The player may stand closer to a wall than the camera can, and the walls of a model stand in front of
//! the game's collider. So the eye (of the picture only) climbs a distance field until it is far enough from every surface at eye height,
//! never further than `MAX_PUSH` from the player. Who can be seen is still decided from the player's own place.
//!
//! The field is made once per package on the worker: every solid triangle is cut to the slab between `LOW` and `HIGH` above the floor and
//! drawn into a raster from above; small holes inside of walls are filled; then the distance to the nearest taken cell, below zero inside.
use super::math::*;
use super::package::{stands_in_the_way, Pack};
use il2::math::*;

const CELL: f32 = 0.05;
const LOW: f32 = 0.5;
const HIGH: f32 = 1.0;
/// Free places smaller than this (2 square units) inside of taken ones count as taken, the eye would climb into them.
const POCKET: usize = 800;

pub struct EyeField { x0: f32, y0: f32, pub w: usize, pub h: usize, mm: Vec<i16>, pub taken: usize }

impl EyeField {
    /// Distance at a place of the game; 9 outside.
    fn sample(&self, x: f32, y: f32) -> f32 {
        let (fx, fy) = ((x - self.x0) / CELL, (y - self.y0) / CELL);
        let (i, j) = (fx.floor(), fy.floor());
        if i < 0.0 || j < 0.0 || i as usize + 1 >= self.w || j as usize + 1 >= self.h { return 9.0; }
        let (tx, ty, o) = (fx - i, fy - j, j as usize * self.w + i as usize);
        let row = |o: usize| self.mm[o] as f32 * (1.0 - tx) + self.mm[o + 1] as f32 * tx;
        (row(o) * (1.0 - ty) + row(o + self.w) * ty) * 0.001
    }
    pub fn build(p: &Pack) -> Option<EyeField> {
        let floor = &p.floor;
        if floor.at.is_empty() { return None; }
        let size = |n: usize| (n as f32 * floor.cell / CELL).ceil() as usize + 1;
        let mut f = EyeField { x0: floor.x0, y0: floor.y0, w: size(floor.w), h: size(floor.h), mm: Vec::new(), taken: 0 };
        let mut taken = vec![false; f.w * f.h];
        for part in p.parts.iter().filter(|x| stands_in_the_way(p, x)) {
            let s = &part.shape;
            for t in 0..s.idx.len() / 3 {
                // (x, y, height)
                let corners = [0, 1, 2].map(|k| { let u = s.point(s.idx.get(t * 3 + k)); v3(u.x, u.z, u.y) });
                let [a, b, c] = corners;
                let (lo, hi) = around(p, (a.x + b.x + c.x) / 3.0, (a.y + b.y + c.y) / 3.0);
                let (lo, hi) = (lo + LOW, hi + HIGH);
                if a.z.max(b.z).max(c.z) < lo || a.z.min(b.z).min(c.z) > hi { continue; }
                let mut poly = Poly::default();
                corners.into_iter().for_each(|c| poly.add(c));
                let poly = poly.cut(lo, 1.0);
                if poly.n < 2 { continue; }
                let poly = poly.cut(hi, -1.0);
                if poly.n > 0 { f.draw(&mut taken, poly.all()); }
            }
        }
        fill(&mut taken, f.w, f.h);
        f.taken = taken.iter().filter(|t| **t).count();
        let (out, inside) = (squares(&taken, f.w, f.h, true), squares(&taken, f.w, f.h, false));
        f.mm = taken.iter().zip(out.iter().zip(&inside)).map(|(t, (o, i))| (if *t { -i.sqrt() } else { o.sqrt() } * CELL * 1000.0).round().clamp(-32000.0, 32000.0) as i16).collect();
        Some(f)
    }
    /// A cell is taken when its middle lies in the polygon or within half a cell of its edge.
    fn draw(&self, taken: &mut [bool], poly: &[Vector3]) {
        const HALF: f32 = CELL * 0.5;
        let range = |get: fn(&Vector3) -> f32, from: f32, n: usize| {
            let (lo, hi) = poly.iter().map(get).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
            (((lo - HALF - from) / CELL).floor().max(0.0) as usize)..((((hi + HALF - from) / CELL).ceil() + 1.0).max(0.0) as usize).min(n)
        };
        let across = range(|p| p.x, self.x0, self.w);
        for j in range(|p| p.y, self.y0, self.h) {
            let y = self.y0 + j as f32 * CELL;
            for i in across.clone() {
                let o = j * self.w + i;
                if taken[o] { continue; }
                let x = self.x0 + i as f32 * CELL;
                let (mut left, mut right, mut best) = (true, true, f32::MAX);
                for (k, a) in poly.iter().enumerate() {
                    let b = poly[(k + 1) % poly.len()];
                    let (dx, dy) = (b.x - a.x, b.y - a.y);
                    let l = dx * dx + dy * dy;
                    let t = if l > 1e-12 { clamp01(((x - a.x) * dx + (y - a.y) * dy) / l) } else { 0.0 };
                    let (ex, ey) = (x - a.x - dx * t, y - a.y - dy * t);
                    best = best.min(ex * ex + ey * ey);
                    let side = dx * (y - a.y) - dy * (x - a.x);
                    left &= side >= 0.0;
                    right &= side <= 0.0;
                }
                taken[o] = best <= HALF * HALF || poly.len() >= 3 && (left || right);
            }
        }
    }
}

/// The lowest and the highest floor near a place: the first ring of cells around it that knows any.
fn around(p: &Pack, x: f32, y: f32) -> (f32, f32) {
    let f = &p.floor;
    let (i, j) = (((x - f.x0) / f.cell).round_ties_even() as i32, ((y - f.y0) / f.cell).round_ties_even() as i32);
    (0..=3i32).find_map(|r| {
        (-r..=r).flat_map(|dj| (-r..=r).map(move |di| (di, dj))).filter(|(a, b)| a.abs().max(b.abs()) == r).filter_map(|(di, dj)| f.cell_at(i + di, j + dj))
            .fold(None, |m: Option<(f32, f32)>, v| Some(m.map_or((v, v), |(a, b)| (a.min(v), b.max(v)))))
    }).unwrap_or_default()
}

/// A triangle after up to two cuts.
#[derive(Default)]
struct Poly { p: [Vector3; 8], n: usize }
impl Poly {
    fn add(&mut self, v: Vector3) { if self.n < self.p.len() { self.p[self.n] = v; self.n += 1; } }
    fn all(&self) -> &[Vector3] { &self.p[..self.n] }
    /// Keeps what lies above the level (`side` 1) or below it (-1).
    fn cut(&self, level: f32, side: f32) -> Poly {
        let mut out = Poly::default();
        for k in 0..self.n {
            let (a, b) = (self.p[k], self.p[(k + 1) % self.n]);
            let (ina, inb) = ((a.z - level) * side >= 0.0, (b.z - level) * side >= 0.0);
            if ina { out.add(a); }
            if ina != inb { out.add(a + (b - a) * ((level - a.z) / (b.z - a.z))); }
        }
        out
    }
}

fn fill(taken: &mut [bool], w: usize, h: usize) {
    let (mut seen, mut queue) = (taken.to_vec(), Vec::new());
    for start in 0..taken.len() {
        if seen[start] { continue; }
        queue.clear();
        queue.push(start);
        seen[start] = true;
        let mut at = 0;
        while let Some(&k) = queue.get(at) {
            at += 1;
            let (x, y) = (k % w, k / w);
            for (ok, n) in [(x > 0, k.wrapping_sub(1)), (x + 1 < w, k + 1), (y > 0, k.wrapping_sub(w)), (y + 1 < h, k + w)] { if ok && !seen[n] { seen[n] = true; queue.push(n); } }
        }
        if queue.len() < POCKET { for k in &queue { taken[*k] = true; } }
    }
}

/// Square of the distance (in cells) to the nearest cell that is `to`, exact (Felzenszwalb and Huttenlocher): rows, then columns.
fn squares(taken: &[bool], w: usize, h: usize, to: bool) -> Vec<f32> {
    let mut g: Vec<f32> = taken.iter().map(|t| if *t == to { 0.0 } else { 1e10 }).collect();
    let n = w.max(h);
    let (mut line, mut out, mut v, mut z) = (vec![0.0; n], vec![0.0; n], vec![0usize; n], vec![0.0; n + 1]);
    for j in 0..h { let row = &mut g[j * w..(j + 1) * w]; line[..w].copy_from_slice(row); lower(&line[..w], row, &mut v, &mut z); }
    for i in 0..w {
        for j in 0..h { line[j] = g[j * w + i]; }
        lower(&line[..h], &mut out[..h], &mut v, &mut z);
        for j in 0..h { g[j * w + i] = out[j]; }
    }
    g
}
/// The lower edge of the parabolas that stand on `f`.
fn lower(f: &[f32], d: &mut [f32], v: &mut [usize], z: &mut [f32]) {
    let meet = |q: usize, r: usize| ((f[q] + (q * q) as f32) - (f[r] + (r * r) as f32)) / (2.0 * q as f32 - 2.0 * r as f32);
    let mut k = 0;
    v[0] = 0;
    z[0] = f32::MIN;
    z[1] = f32::MAX;
    for q in 1..f.len() {
        let mut s = meet(q, v[k]);
        while s <= z[k] && k > 0 { k -= 1; s = meet(q, v[k]); }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f32::MAX;
    }
    k = 0;
    for (q, d) in d.iter_mut().enumerate() {
        while z[k + 1] < q as f32 { k += 1; }
        let dq = q as f32 - v[k] as f32;
        *d = dq * dq + f[v[k]];
    }
}

/// The near corners of the camera reach 0.054 from the eye; the rest is for the raster and for steps in the floor.
const CLEARANCE: f32 = 0.22;
const MAX_PUSH: f32 = 0.45;
/// Where the eye stands for a player at `p`. Depends on the place alone, so the picture does not tremble.
pub fn clear_of_walls(f: &EyeField, p: Vector2) -> Vector2 {
    let mut e = p;
    for _ in 0..4 {
        let d = f.sample(e.x, e.y);
        if d >= CLEARANCE - 0.002 { break; }
        // in the very middle of a thin wall the slope is found further out
        let slope = [1.0, 3.0, 6.0].map(|s| s * CELL).into_iter().map(|s| v2(f.sample(e.x + s, e.y) - f.sample(e.x - s, e.y), f.sample(e.x, e.y + s) - f.sample(e.x, e.y - s))).find(|g| g.sqr_magnitude() > 1e-8);
        let Some(g) = slope else { break };
        e = e + g * ((CLEARANCE - d) / g.magnitude());
    }
    let (way, m) = (e - p, e.distance(p));
    if m > MAX_PUSH { p + way * (MAX_PUSH / m) } else { e }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 8 x 6 units with a wall of one cell at x = 4.
    fn field() -> EyeField {
        let (w, h) = (161, 121);
        let taken: Vec<bool> = (0..w * h).map(|k| k % w == 80).collect();
        let (o, i) = (squares(&taken, w, h, true), squares(&taken, w, h, false));
        EyeField { x0: 0.0, y0: 0.0, w, h, taken: h, mm: (0..w * h).map(|k| (if taken[k] { -i[k].sqrt() } else { o[k].sqrt() } * CELL * 1000.0) as i16).collect() }
    }
    #[test]
    fn distance() {
        let f = field();
        assert!((f.sample(3.0, 3.0) - 1.0).abs() < 1e-3 && (f.sample(4.5, 3.0) - 0.5).abs() < 1e-3 && f.sample(4.0, 3.0) < 0.0 && f.sample(-1.0, 0.0) == 9.0);
    }
    #[test]
    fn eye() {
        let f = field();
        assert_eq!(clear_of_walls(&f, v2(2.0, 3.0)), v2(2.0, 3.0));
        let e = clear_of_walls(&f, v2(3.9, 3.0));
        assert!((e.x - (4.0 - CLEARANCE)).abs() < 0.01 && e.y == 3.0, "{e:?}");
        assert!(clear_of_walls(&f, v2(4.05, 3.0)).x > 4.15);
    }
    #[test]
    fn pockets() {
        // a ring with a small hole, and the open field around it
        let (w, h) = (60, 60);
        let mut t: Vec<bool> = (0..w * h).map(|k| { let (x, y) = (k % w, k / w); (10..=20).contains(&x) && (10..=20).contains(&y) && !((12..=18).contains(&x) && (12..=18).contains(&y)) }).collect();
        fill(&mut t, w, h);
        assert!(t[15 * w + 15] && !t[0] && t.iter().filter(|t| **t).count() == 121);
    }
    #[test]
    fn cut() {
        let mut p = Poly::default();
        for c in [v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, 0.0, 2.0)] { p.add(c); }
        let q = p.cut(1.0, 1.0);
        assert!(q.n == 3 && q.all().iter().all(|v| v.z >= 1.0));
        assert_eq!(p.cut(1.0, -1.0).n, 4);
    }
}
