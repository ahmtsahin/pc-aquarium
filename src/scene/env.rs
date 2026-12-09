//! Deniz tabanı: kum, kayalar, deniz çayırı, yosun, mercanlar, amfora.
//! Hepsi işlemsel olarak üretilir; tek bir köşe/dizin arabelleğinde toplanır.

use super::FLOOR_Y;
use crate::util::*;
use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Quat, Vec3};
use std::collections::HashMap;

/// env.wgsl'deki `SIn` ile aynı düzen (56 bayt).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct SceneVertex {
    pub pos: [f32; 3],
    pub nrm: [f32; 3],
    /// rgb + malzeme (0 kum, 1 kaya, 2 bitki, 3 mercan)
    pub col: [f32; 4],
    /// salınım ağırlığı, faz, hız
    pub sway: [f32; 4],
}

const SAND: f32 = 0.0;
const ROCK: f32 = 1.0;
const PLANT: f32 = 2.0;
const CORAL: f32 = 3.0;

#[derive(Clone, Copy, Debug)]
pub struct Obstacle {
    pub pos: Vec3,
    pub r: f32,
}

pub struct Scenery {
    pub verts: Vec<SceneVertex>,
    pub idx: Vec<u32>,
    /// İlk bu kadar dizin kum tabandır (gölge geçişinde çizilmez).
    pub floor_indices: u32,
    pub obstacles: Vec<Obstacle>,
    /// Palyaço balıklarının yuvası.
    pub anemone: Vec3,
}

/// Taban yüksekliği: yumuşak kum tepeleri; arkaya ve yanlara doğru yükselir.
pub fn floor_height(x: f32, z: f32) -> f32 {
    let dunes = (fbm2(x * 0.06 + 11.0, z * 0.06 + 5.0, 4, 77) - 0.5) * 2.4;
    let ripples = (fbm2(x * 0.3, z * 0.3, 2, 91) - 0.5) * 0.3;
    let back = smoothstep(-14.0, -52.0, z) * 8.0;
    let sides = smoothstep(18.0, 46.0, x.abs()) * 5.5;
    FLOOR_Y + dunes + ripples + back + sides
}

pub fn floor_normal(x: f32, z: f32) -> Vec3 {
    let e = 0.25;
    let dx = floor_height(x + e, z) - floor_height(x - e, z);
    let dz = floor_height(x, z + e) - floor_height(x, z - e);
    Vec3::new(-dx, 2.0 * e, -dz).normalize()
}

struct Mb {
    verts: Vec<SceneVertex>,
    idx: Vec<u32>,
}

impl Mb {
    fn v(&mut self, p: Vec3, n: Vec3, col: [f32; 3], mat: f32, sway: [f32; 4]) -> u32 {
        self.verts.push(SceneVertex { pos: p.to_array(), nrm: n.to_array(), col: [col[0], col[1], col[2], mat], sway });
        (self.verts.len() - 1) as u32
    }

    fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.idx.extend_from_slice(&[a, b, c]);
    }

    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.idx.extend_from_slice(&[a, b, c, a, c, d]);
    }
}

fn icosphere(level: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let t = (1.0 + 5.0f32.sqrt()) / 2.0;
    let mut verts: Vec<Vec3> = [
        (-1.0, t, 0.0), (1.0, t, 0.0), (-1.0, -t, 0.0), (1.0, -t, 0.0),
        (0.0, -1.0, t), (0.0, 1.0, t), (0.0, -1.0, -t), (0.0, 1.0, -t),
        (t, 0.0, -1.0), (t, 0.0, 1.0), (-t, 0.0, -1.0), (-t, 0.0, 1.0),
    ]
    .iter()
    .map(|&(x, y, z)| Vec3::new(x, y, z).normalize())
    .collect();
    let mut faces: Vec<[u32; 3]> = vec![
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
        [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
        [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    for _ in 0..level {
        let mut cache: HashMap<(u32, u32), u32> = HashMap::new();
        let mut next = Vec::with_capacity(faces.len() * 4);
        let mut mid = |a: u32, b: u32, verts: &mut Vec<Vec3>| -> u32 {
            let key = (a.min(b), a.max(b));
            *cache.entry(key).or_insert_with(|| {
                verts.push(((verts[a as usize] + verts[b as usize]) * 0.5).normalize());
                (verts.len() - 1) as u32
            })
        };
        for f in &faces {
            let ab = mid(f[0], f[1], &mut verts);
            let bc = mid(f[1], f[2], &mut verts);
            let ca = mid(f[2], f[0], &mut verts);
            next.push([f[0], ab, ca]);
            next.push([f[1], bc, ab]);
            next.push([f[2], ca, bc]);
            next.push([ab, bc, ca]);
        }
        faces = next;
    }
    (verts, faces)
}

/// Konumları verilmiş kapalı bir ağ için yumuşak, dışa bakan normaller.
fn smooth_normals(pos: &[Vec3], faces: &[[u32; 3]], center: Vec3) -> Vec<Vec3> {
    let mut n = vec![Vec3::ZERO; pos.len()];
    for f in faces {
        let (a, b, c) = (pos[f[0] as usize], pos[f[1] as usize], pos[f[2] as usize]);
        let fnorm = (b - a).cross(c - a);
        for i in f {
            n[*i as usize] += fnorm;
        }
    }
    n.iter()
        .zip(pos)
        .map(|(n, p)| {
            let mut v = n.normalize_or_zero();
            if v == Vec3::ZERO {
                v = (*p - center).normalize_or_zero();
            }
            if v.dot(*p - center) < 0.0 {
                v = -v;
            }
            v
        })
        .collect()
}

/// Gürültüyle yontulmuş kaya. `scale`: eksen ölçekleri; taban kuma gömülür.
fn rock(mb: &mut Mb, obstacles: &mut Vec<Obstacle>, x: f32, z: f32, r: f32, scale: Vec3, seed: u32, level: u32, sink: f32) {
    let (dirs, faces) = icosphere(level);
    let mut rng = Rng::new(seed as u64 * 7919 + 3);
    let rot = Quat::from_rotation_y(rng.range(0.0, TAU)) * Quat::from_rotation_x(rng.range(-0.2, 0.2));
    let off = Vec3::new(rng.range(0.0, 50.0), rng.range(0.0, 50.0), rng.range(0.0, 50.0));
    let center = Vec3::new(x, floor_height(x, z) + r * scale.y * (1.0 - sink) * 0.55, z);
    let pos: Vec<Vec3> = dirs
        .iter()
        .map(|d| {
            let big = fbm3(*d * 1.1 + off, 3, seed) - 0.5;
            let mid = fbm3(*d * 3.3 + off, 3, seed + 5) - 0.5;
            // Sırtlar: keskin kenarlı çıkıntılar.
            let ridge = 1.0 - (fbm3(*d * 2.2 + off * 1.7, 3, seed + 9) * 2.0 - 1.0).abs();
            let k = 1.0 + big * 0.75 + mid * 0.28 + (ridge - 0.6) * 0.22;
            center + rot * (*d * scale * r * k)
        })
        .collect();
    let nrm = smooth_normals(&pos, &faces, center);
    let tone = rng.range(0.0, 1.0);
    let base = mix3(hex(0x6b6558), hex(0x4f5560), tone);
    let start = mb.verts.len() as u32;
    for (i, p) in pos.iter().enumerate() {
        let shade = 0.75 + 0.5 * fbm3(dirs[i] * 4.0 + off, 2, seed + 21);
        mb.v(*p, nrm[i], mul3(base, shade), ROCK, [0.0; 4]);
    }
    for f in &faces {
        mb.tri(start + f[0], start + f[1], start + f[2]);
    }
    obstacles.push(Obstacle { pos: center, r: r * scale.max_element() * 1.05 });
}

/// Yol boyunca kesiti değişen boru: mercan dalları, anemon kolları, amfora kulpları.
#[allow(clippy::too_many_arguments)]
fn tube(mb: &mut Mb, path: &[Vec3], radius: &[f32], sides: u32, col: &dyn Fn(f32) -> [f32; 3], mat: f32, sway: &dyn Fn(f32) -> [f32; 4], cap: bool) {
    let n = path.len();
    if n < 2 {
        return;
    }
    let mut prev_normal = {
        let t = (path[1] - path[0]).normalize_or_zero();
        let a = if t.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        t.cross(a).normalize_or_zero()
    };
    let start = mb.verts.len() as u32;
    for i in 0..n {
        let tangent = if i == 0 {
            path[1] - path[0]
        } else if i == n - 1 {
            path[n - 1] - path[n - 2]
        } else {
            path[i + 1] - path[i - 1]
        }
        .normalize_or_zero();
        // Çerçeveyi yol boyunca burulmadan taşı.
        let mut normal = (prev_normal - tangent * prev_normal.dot(tangent)).normalize_or_zero();
        if normal == Vec3::ZERO {
            normal = tangent.any_orthonormal_vector();
        }
        prev_normal = normal;
        let binormal = tangent.cross(normal);
        let t = i as f32 / (n - 1) as f32;
        for s in 0..sides {
            let a = s as f32 / sides as f32 * TAU;
            let dir = normal * a.cos() + binormal * a.sin();
            mb.v(path[i] + dir * radius[i], dir, col(t), mat, sway(t));
        }
    }
    for i in 0..n as u32 - 1 {
        for s in 0..sides {
            let s1 = (s + 1) % sides;
            mb.quad(start + i * sides + s, start + i * sides + s1, start + (i + 1) * sides + s1, start + (i + 1) * sides + s);
        }
    }
    if cap {
        let tip = path[n - 1];
        let dir = (path[n - 1] - path[n - 2]).normalize_or_zero();
        let c = mb.v(tip + dir * radius[n - 1] * 0.6, dir, col(1.0), mat, sway(1.0));
        let base = start + (n as u32 - 1) * sides;
        for s in 0..sides {
            mb.tri(base + s, base + (s + 1) % sides, c);
        }
    }
}

/// İnce yaprak şeridi (deniz çayırı, yosun).
#[allow(clippy::too_many_arguments)]
fn ribbon(mb: &mut Mb, path: &[Vec3], width: &dyn Fn(f32) -> f32, facing: &dyn Fn(f32) -> Vec3, col: &dyn Fn(f32) -> [f32; 3], sway: &dyn Fn(f32) -> [f32; 4]) {
    let n = path.len();
    let start = mb.verts.len() as u32;
    for i in 0..n {
        let t = i as f32 / (n - 1) as f32;
        let tangent = if i == 0 { path[1] - path[0] } else if i == n - 1 { path[n - 1] - path[n - 2] } else { path[i + 1] - path[i - 1] }.normalize_or_zero();
        let f = facing(t);
        let side = tangent.cross(f).normalize_or_zero();
        let normal = side.cross(tangent).normalize_or_zero();
        let w = width(t) * 0.5;
        mb.v(path[i] - side * w, normal, col(t), PLANT, sway(t));
        mb.v(path[i] + side * w, normal, col(t), PLANT, sway(t));
    }
    for i in 0..n as u32 - 1 {
        mb.quad(start + i * 2, start + i * 2 + 1, start + i * 2 + 3, start + i * 2 + 2);
    }
}

fn seagrass_patch(mb: &mut Mb, cx: f32, cz: f32, radius: f32, count: u32, seed: u64) {
    let mut rng = Rng::new(seed);
    for _ in 0..count {
        let a = rng.range(0.0, TAU);
        let d = radius * rng.f32().sqrt();
        let (x, z) = (cx + a.cos() * d, cz + a.sin() * d * 0.7);
        let base = Vec3::new(x, floor_height(x, z) - 0.05, z);
        let h = rng.range(1.1, 3.1) * (1.0 - 0.35 * d / radius);
        let lean = Vec3::new(rng.sym(), 0.0, rng.sym()) * rng.range(0.1, 0.5);
        let segs = 6;
        let path: Vec<Vec3> = (0..=segs)
            .map(|i| {
                let t = i as f32 / segs as f32;
                base + Vec3::Y * h * t + lean * h * t * t
            })
            .collect();
        let face_a = rng.range(0.0, TAU);
        let facing = Vec3::new(face_a.cos(), 0.0, face_a.sin());
        let w0 = rng.range(0.07, 0.13);
        let hue = rng.f32();
        let dark = mix3(hex(0x1f4a1c), hex(0x2a4d12), hue);
        let light = mix3(hex(0x6fa53a), hex(0x9aa83c), hue);
        let phase = rng.range(0.0, TAU);
        let speed = rng.range(0.7, 1.15);
        ribbon(
            mb,
            &path,
            &|t| w0 * (1.0 - 0.75 * t * t),
            &|_| facing,
            &|t| mix3(dark, light, t.powf(0.8)),
            &|t| [t * t * (0.55 + 0.2 * h / 3.0), phase, speed, 0.0],
        );
    }
}

fn kelp(mb: &mut Mb, x: f32, z: f32, height: f32, seed: u64) {
    let mut rng = Rng::new(seed);
    let base = Vec3::new(x, floor_height(x, z) - 0.1, z);
    let segs = 18;
    let lean = Vec3::new(rng.sym() * 0.12, 0.0, rng.sym() * 0.12);
    let wav = rng.range(0.0, TAU);
    let path: Vec<Vec3> = (0..=segs)
        .map(|i| {
            let t = i as f32 / segs as f32;
            base + Vec3::Y * height * t + lean * height * t * t + Vec3::new((t * 7.0 + wav).sin() * 0.14 * t, 0.0, (t * 5.0 + wav).cos() * 0.1 * t)
        })
        .collect();
    let twist0 = rng.range(0.0, TAU);
    let twist = rng.range(2.0, 4.5);
    let phase = rng.range(0.0, TAU);
    let speed = rng.range(0.5, 0.8);
    let w = rng.range(0.34, 0.52);
    let dark = hex(0x3b3a10);
    let light = hex(0x9a8a22);
    ribbon(
        mb,
        &path,
        &|t| w * (0.25 + 0.75 * (t * PI).sin().max(0.0).sqrt()) * (1.0 + 0.2 * (t * 31.0).sin()),
        &|t| {
            let a = twist0 + t * twist;
            Vec3::new(a.cos(), 0.0, a.sin())
        },
        &|t| mix3(dark, light, 0.25 + 0.75 * t),
        &|t| [t * t * 1.5, phase, speed, 0.0],
    );
}

#[allow(clippy::too_many_arguments)]
fn branch(mb: &mut Mb, rng: &mut Rng, pos: Vec3, dir: Vec3, len: f32, radius: f32, depth: u32, base: [f32; 3], tip: [f32; 3], flat: Option<Vec3>, sway_w: f32, phase: f32) {
    let segs = 4;
    let mut bend = Vec3::new(rng.sym(), rng.sym() * 0.3, rng.sym()) * 0.25;
    if let Some(n) = flat {
        bend -= n * bend.dot(n);
    }
    let path: Vec<Vec3> = (0..=segs)
        .map(|i| {
            let t = i as f32 / segs as f32;
            pos + (dir + bend * t).normalize() * len * t
        })
        .collect();
    let r1 = radius * 0.72;
    let radii: Vec<f32> = (0..=segs).map(|i| lerp(radius, r1, i as f32 / segs as f32)).collect();
    let k0 = saturate(1.0 - depth as f32 / 5.0);
    let k1 = saturate(1.0 - (depth as f32 - 1.0) / 5.0);
    tube(
        mb,
        &path,
        &radii,
        if depth >= 2 { 6 } else { 5 },
        &|t| mix3(base, tip, lerp(k0, k1, t).powf(1.5)),
        CORAL,
        &|t| [sway_w * lerp(k0, k1, t), phase, 0.8, 0.0],
        depth == 0,
    );
    if depth == 0 {
        return;
    }
    let end = *path.last().unwrap();
    let end_dir = (path[segs] - path[segs - 1]).normalize();
    let kids = if depth >= 3 { 3 } else { 2 + (rng.chance(0.45) as u32) };
    for _ in 0..kids {
        let mut spread = Vec3::new(rng.sym(), rng.range(-0.1, 0.6), rng.sym()).normalize_or_zero() * rng.range(0.5, 0.95);
        if let Some(n) = flat {
            // Yelpaze mercan: dallar tek bir düzlemde kalır.
            spread -= n * spread.dot(n);
            spread = spread.normalize_or_zero() * 0.65 + Vec3::Y * 0.3;
        }
        let d = (end_dir + spread).normalize();
        let child_len = len * rng.range(0.62, 0.82);
        branch(mb, rng, end, d, child_len, r1, depth - 1, base, tip, flat, sway_w, phase);
    }
}

fn brain_coral(mb: &mut Mb, obstacles: &mut Vec<Obstacle>, x: f32, z: f32, r: f32, col: [f32; 3], seed: u32) {
    let (dirs, faces) = icosphere(4);
    let center = Vec3::new(x, floor_height(x, z) + r * 0.1, z);
    let pos: Vec<Vec3> = dirs
        .iter()
        .map(|d| {
            // Kıvrımlı oluklar.
            let w = fbm3(*d * 2.0, 2, seed) * 6.0;
            let groove = ((d.x * 9.0 + w).sin() * (d.z * 9.0 + w * 0.7).cos()).abs();
            let k = 1.0 + 0.07 * groove + 0.12 * (fbm3(*d * 1.3, 2, seed + 3) - 0.5);
            center + *d * Vec3::new(1.0, 0.72, 1.0) * r * k
        })
        .collect();
    let nrm = smooth_normals(&pos, &faces, center);
    let start = mb.verts.len() as u32;
    for (i, p) in pos.iter().enumerate() {
        let d = dirs[i];
        let w = fbm3(d * 2.0, 2, seed) * 6.0;
        let groove = ((d.x * 9.0 + w).sin() * (d.z * 9.0 + w * 0.7).cos()).abs();
        mb.v(*p, nrm[i], mul3(col, 0.45 + 0.75 * groove), CORAL, [0.0; 4]);
    }
    for f in &faces {
        mb.tri(start + f[0], start + f[1], start + f[2]);
    }
    obstacles.push(Obstacle { pos: center, r: r * 1.05 });
}

fn tube_sponges(mb: &mut Mb, obstacles: &mut Vec<Obstacle>, x: f32, z: f32, col: [f32; 3], seed: u64) {
    let mut rng = Rng::new(seed);
    let ground = floor_height(x, z);
    for _ in 0..rng.range(4.0, 7.0) as u32 {
        let (ox, oz) = (rng.sym() * 0.55, rng.sym() * 0.45);
        let h = rng.range(0.9, 2.1);
        let r0 = rng.range(0.13, 0.2);
        let lean = Vec3::new(rng.sym() * 0.25, 0.0, rng.sym() * 0.25);
        let segs = 7;
        let base = Vec3::new(x + ox, ground - 0.1, z + oz);
        let path: Vec<Vec3> = (0..=segs).map(|i| base + (Vec3::Y + lean * (i as f32 / segs as f32)) * h * (i as f32 / segs as f32)).collect();
        let radii: Vec<f32> = (0..=segs).map(|i| r0 * (0.8 + 0.55 * (i as f32 / segs as f32).powf(1.6))).collect();
        let light = mix3(col, [1.0, 0.95, 0.8], 0.35);
        tube(mb, &path, &radii, 9, &|t| mix3(mul3(col, 0.6), light, t), CORAL, &|_| [0.0; 4], false);
        // Ağız: içe doğru koyulaşan bir halka.
        let top = *path.last().unwrap();
        let rt = *radii.last().unwrap();
        let inner: Vec<Vec3> = vec![top, top - Vec3::Y * h * 0.25];
        tube(mb, &inner, &[rt * 0.82, rt * 0.5], 9, &|t| mul3(col, 0.25 * (1.0 - t)), CORAL, &|_| [0.0; 4], true);
    }
    obstacles.push(Obstacle { pos: Vec3::new(x, ground + 0.9, z), r: 1.1 });
}

fn anemone(mb: &mut Mb, x: f32, z: f32, seed: u64) -> Vec3 {
    let mut rng = Rng::new(seed);
    let ground = floor_height(x, z);
    let base = Vec3::new(x, ground + 0.02, z);
    // Gövde: kısa, etli bir silindir.
    let trunk: Vec<Vec3> = vec![base - Vec3::Y * 0.1, base + Vec3::Y * 0.28, base + Vec3::Y * 0.5];
    tube(mb, &trunk, &[0.5, 0.56, 0.7], 14, &|t| mix3(hex(0x7a3b52), hex(0xb0627a), t), CORAL, &|_| [0.0; 4], true);
    let top = base + Vec3::Y * 0.5;
    for _ in 0..70 {
        let a = rng.range(0.0, TAU);
        let d = 0.68 * rng.f32().sqrt();
        let root = top + Vec3::new(a.cos() * d, 0.02, a.sin() * d);
        let out = Vec3::new(a.cos(), 0.0, a.sin()) * (d / 0.68) * 0.75;
        let len = rng.range(0.55, 0.95);
        let segs = 6;
        let path: Vec<Vec3> = (0..=segs)
            .map(|i| {
                let t = i as f32 / segs as f32;
                root + (Vec3::Y + out * (0.4 + 0.9 * t)).normalize() * len * t
            })
            .collect();
        let radii: Vec<f32> = (0..=segs).map(|i| lerp(0.045, 0.03, i as f32 / segs as f32)).collect();
        let phase = rng.range(0.0, TAU);
        let stalk = hex(0xc9b98a);
        let tipc = hex(0xd65a9a);
        tube(mb, &path, &radii, 5, &|t| mix3(stalk, tipc, smoothstep(0.72, 1.0, t)), PLANT, &|t| [t * t * 0.3, phase, 1.5, 0.0], true);
    }
    top + Vec3::Y * 0.5
}

/// Dönel yüzey (amfora gövdesi). `profile`: (yarıçap, yükseklik).
fn lathe(mb: &mut Mb, profile: &[(f32, f32)], xf: Mat4, col: &dyn Fn(f32, f32) -> [f32; 3], mat: f32) {
    let sides = 24u32;
    let n = profile.len();
    let nm = Mat3::from_mat4(xf);
    let start = mb.verts.len() as u32;
    for i in 0..n {
        let (r, y) = profile[i];
        let (pr, py) = profile[i.saturating_sub(1)];
        let (nr, ny) = profile[(i + 1).min(n - 1)];
        // Profilin teğetine dik, dışa bakan yön.
        let (tr, ty) = (nr - pr, ny - py);
        let len = (tr * tr + ty * ty).sqrt().max(1e-6);
        let (nrm_r, nrm_y) = (ty / len, -tr / len);
        for s in 0..sides {
            let a = s as f32 / sides as f32 * TAU;
            let p = Vec3::new(a.cos() * r, y, a.sin() * r);
            let nn = Vec3::new(a.cos() * nrm_r, nrm_y, a.sin() * nrm_r);
            mb.v(xf.transform_point3(p), (nm * nn).normalize_or_zero(), col(i as f32 / (n - 1) as f32, a), mat, [0.0; 4]);
        }
    }
    for i in 0..n as u32 - 1 {
        for s in 0..sides {
            let s1 = (s + 1) % sides;
            mb.quad(start + i * sides + s, start + i * sides + s1, start + (i + 1) * sides + s1, start + (i + 1) * sides + s);
        }
    }
}

fn amphora(mb: &mut Mb, obstacles: &mut Vec<Obstacle>, x: f32, z: f32) {
    let ground = floor_height(x, z);
    let xf = Mat4::from_translation(Vec3::new(x, ground + 0.36, z)) * Mat4::from_rotation_y(0.7) * Mat4::from_rotation_z(1.2) * Mat4::from_translation(Vec3::new(0.0, -1.0, 0.0));
    let profile = [
        (0.0, 0.0), (0.06, 0.02), (0.1, 0.12), (0.2, 0.38), (0.36, 0.7), (0.47, 1.0), (0.5, 1.25), (0.46, 1.5), (0.34, 1.72), (0.2, 1.88),
        (0.14, 2.0), (0.13, 2.18), (0.17, 2.26), (0.19, 2.3), (0.15, 2.31), (0.1, 2.24),
    ];
    let clay = hex(0xa5633c);
    let dark = hex(0x5b3a25);
    let color = |t: f32, a: f32| {
        let grime = fbm2(a * 2.0, t * 9.0, 3, 5);
        let band = if (t - 0.62).abs() < 0.012 || (t - 0.45).abs() < 0.008 { 0.6 } else { 1.0 };
        mul3(mix3(clay, dark, smoothstep(0.35, 0.8, grime)), band)
    };
    lathe(mb, &profile, xf, &color, CORAL);
    // Kulplar.
    for side in [-1.0f32, 1.0] {
        let pts: Vec<Vec3> = (0..=8)
            .map(|i| {
                let t = i as f32 / 8.0;
                let y = lerp(1.62, 2.16, t);
                let out = 0.2 + 0.22 * (t * PI).sin() + lerp(0.2, 0.0, t);
                xf.transform_point3(Vec3::new(side * out, y, 0.0))
            })
            .collect();
        tube(mb, &pts, &[0.045; 9], 6, &|_| mul3(clay, 0.85), CORAL, &|_| [0.0; 4], false);
    }
    obstacles.push(Obstacle { pos: Vec3::new(x, ground + 0.45, z), r: 1.2 });
}

fn starfish(mb: &mut Mb, x: f32, z: f32, r: f32, rot: f32, col: [f32; 3]) {
    let y = floor_height(x, z) + 0.03;
    let n = floor_normal(x, z);
    let center = mb.v(Vec3::new(x, y + r * 0.2, z), n, mul3(col, 1.1), CORAL, [0.0; 4]);
    let mut ring = Vec::new();
    for i in 0..10 {
        let a = rot + i as f32 / 10.0 * TAU;
        let rr = if i % 2 == 0 { r } else { r * 0.34 };
        let (px, pz) = (x + a.cos() * rr, z + a.sin() * rr);
        let out = Vec3::new(a.cos(), 0.35, a.sin()).normalize();
        ring.push(mb.v(Vec3::new(px, floor_height(px, pz) + 0.025, pz), (n + out * 0.8).normalize(), mul3(col, if i % 2 == 0 { 0.75 } else { 0.95 }), CORAL, [0.0; 4]));
    }
    for i in 0..10 {
        mb.tri(center, ring[i], ring[(i + 1) % 10]);
    }
}

pub fn build(seed: u64) -> Scenery {
    let mut mb = Mb { verts: Vec::with_capacity(120_000), idx: Vec::with_capacity(400_000) };
    let mut obstacles = Vec::new();
    let mut rng = Rng::new(seed);

    // --- Kum taban ---------------------------------------------------------
    let (x0, x1, z0, z1) = (-56.0f32, 56.0f32, -70.0f32, 24.0f32);
    let step = 0.55f32;
    let nx = ((x1 - x0) / step) as u32;
    let nz = ((z1 - z0) / step) as u32;
    let sand_a = hex(0xd9c79a);
    let sand_b = hex(0xb89f6f);
    for j in 0..=nz {
        for i in 0..=nx {
            let x = x0 + i as f32 * step;
            let z = z0 + j as f32 * step;
            let tone = fbm2(x * 0.09 + 3.0, z * 0.09 + 8.0, 3, 41);
            mb.v(Vec3::new(x, floor_height(x, z), z), floor_normal(x, z), mix3(sand_a, sand_b, smoothstep(0.3, 0.7, tone)), SAND, [0.0; 4]);
        }
    }
    for j in 0..nz {
        for i in 0..nx {
            let a = j * (nx + 1) + i;
            mb.quad(a, a + 1, a + nx + 2, a + nx + 1);
        }
    }
    let floor_indices = mb.idx.len() as u32;

    // --- Kayalar -----------------------------------------------------------
    let rocks: [(f32, f32, f32, [f32; 3]); 13] = [
        (-12.0, -9.5, 3.3, [1.25, 1.0, 1.0]),
        (-8.3, -6.6, 1.7, [1.2, 0.75, 1.0]),
        (-14.6, -5.2, 1.4, [1.0, 0.8, 1.1]),
        (-16.5, -12.5, 2.6, [1.0, 1.5, 1.0]),
        (12.8, -10.8, 3.6, [1.15, 1.05, 1.0]),
        (9.2, -8.0, 2.0, [1.3, 0.7, 1.0]),
        (15.2, -6.2, 1.5, [1.0, 0.85, 1.0]),
        (17.5, -14.0, 2.9, [1.0, 1.6, 1.0]),
        (1.8, -18.0, 2.8, [1.6, 0.6, 1.0]),
        (-5.0, -21.0, 3.2, [1.5, 0.8, 1.0]),
        (7.5, -23.0, 3.4, [1.4, 0.9, 1.0]),
        (-22.0, -18.0, 4.2, [1.2, 1.3, 1.0]),
        (23.0, -20.0, 4.5, [1.2, 1.2, 1.0]),
    ];
    for (i, (x, z, r, s)) in rocks.iter().enumerate() {
        rock(&mut mb, &mut obstacles, *x, *z, *r, Vec3::from_array(*s), 100 + i as u32 * 17, 4, 0.25);
    }
    // Çakıllar.
    for i in 0..90 {
        let (x, z) = (rng.range(-17.0, 17.0), rng.range(-17.0, 3.5));
        let r = rng.range(0.07, 0.26);
        let mut dummy = Vec::new();
        rock(&mut mb, &mut dummy, x, z, r, Vec3::new(rng.range(1.0, 1.5), rng.range(0.45, 0.7), 1.0), 900 + i, 1, 0.5);
    }

    // --- Bitkiler ----------------------------------------------------------
    let patches: [(f32, f32, f32, u32); 10] = [
        (-3.6, -7.8, 2.3, 110),
        (2.8, -10.5, 2.6, 120),
        (-15.5, -2.6, 2.0, 80),
        (15.8, -3.2, 2.2, 90),
        (7.2, -13.5, 2.4, 100),
        (-8.5, -13.5, 2.6, 110),
        (-9.8, 0.8, 1.7, 60),
        (10.8, 1.2, 1.8, 65),
        (-1.0, -15.0, 2.5, 90),
        (19.0, -9.0, 2.2, 70),
    ];
    for (i, (x, z, r, n)) in patches.iter().enumerate() {
        seagrass_patch(&mut mb, *x, *z, *r, *n, seed * 31 + i as u64);
    }
    let kelps: [(f32, f32); 4] = [(-15.5, -12.0), (-19.0, -8.5), (16.8, -13.0), (20.5, -9.5)];
    for (g, (kx, kz)) in kelps.iter().enumerate() {
        for k in 0..6 {
            let (x, z) = (kx + rng.sym() * 1.6, kz + rng.sym() * 1.3);
            kelp(&mut mb, x, z, rng.range(6.5, 11.5), seed * 77 + (g * 10 + k) as u64);
        }
    }

    // --- Mercanlar ve süngerler -------------------------------------------
    let corals: [(f32, f32, u32, u32, f32); 5] = [
        (-6.9, -4.3, 0xe2553d, 0xffd9c2, 0.85),
        (5.6, -8.2, 0xd9479b, 0xffd4ef, 0.7),
        (11.0, -4.4, 0xf0a030, 0xfff0c0, 0.75),
        (-11.5, -3.6, 0x8a5bd6, 0xe6d6ff, 0.65),
        (-1.2, -11.5, 0xe8743a, 0xffe2c8, 0.8),
    ];
    for (i, (x, z, base, tip, size)) in corals.iter().enumerate() {
        let mut r = Rng::new(seed * 131 + i as u64);
        let ground = Vec3::new(*x, floor_height(*x, *z) - 0.1, *z);
        for _ in 0..3 {
            let d = Vec3::new(r.sym() * 0.5, 1.0, r.sym() * 0.5).normalize();
            let root = ground + Vec3::new(r.sym() * 0.25, 0.0, r.sym() * 0.25);
            branch(&mut mb, &mut r, root, d, 0.85 * size, 0.13 * size, 4, hex(*base), hex(*tip), None, 0.0, 0.0);
        }
        obstacles.push(Obstacle { pos: ground + Vec3::Y * 1.2 * size, r: 1.5 * size });
    }
    // Yelpaze mercanlar: akıntıda hafifçe sallanır.
    let fans: [(f32, f32, u32, f32); 3] = [(-10.2, -5.6, 0xb0305a, 0.4), (13.6, -7.4, 0x7a3fc0, -0.5), (3.4, -16.5, 0xc93a2e, 0.1)];
    for (i, (x, z, col, yaw)) in fans.iter().enumerate() {
        let mut r = Rng::new(seed * 197 + i as u64);
        let ground = Vec3::new(*x, floor_height(*x, *z) - 0.05, *z);
        let normal = Vec3::new(yaw.sin(), 0.0, yaw.cos());
        let phase = r.range(0.0, TAU);
        branch(&mut mb, &mut r, ground, Vec3::Y, 0.9, 0.07, 5, mul3(hex(*col), 0.7), hex(*col), Some(normal), 0.25, phase);
    }
    brain_coral(&mut mb, &mut obstacles, 6.6, -5.4, 0.95, hex(0xc9a23a), 7);
    brain_coral(&mut mb, &mut obstacles, -4.3, -9.8, 0.75, hex(0x6fae6a), 11);
    brain_coral(&mut mb, &mut obstacles, 13.5, -3.6, 0.6, hex(0xcf7d4a), 15);
    tube_sponges(&mut mb, &mut obstacles, 9.9, -5.2, hex(0x8f4fd0), seed * 3 + 1);
    tube_sponges(&mut mb, &mut obstacles, -9.3, -8.8, hex(0xe0b020), seed * 3 + 2);
    let anemone_pos = anemone(&mut mb, 4.4, -3.4, seed * 5 + 9);
    amphora(&mut mb, &mut obstacles, -2.4, -3.9);
    starfish(&mut mb, 1.2, -1.6, 0.32, 0.3, hex(0xd8482a));
    starfish(&mut mb, -5.8, -2.6, 0.26, 1.1, hex(0xe08a2a));
    starfish(&mut mb, 8.1, -2.3, 0.28, 2.0, hex(0xb83a6a));

    Scenery { verts: mb.verts, idx: mb.idx, floor_indices, obstacles, anemone: anemone_pos }
}
