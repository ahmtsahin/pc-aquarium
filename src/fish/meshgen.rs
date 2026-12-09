//! Tür tanımından üç boyutlu balık geometrisi üretir.
//!
//! Model uzayı: +X burun yönü, +Y yukarı, +Z balığın sağı. Gövde boyu 1 birimdir.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use super::species::*;
use crate::util::{lerp, PI, TAU};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct FishVertex {
    pub pos: [f32; 3],
    pub nrm: [f32; 3],
    pub uv: [f32; 2],
    pub part: f32,
    pub flex: f32,
    pub aux: [f32; 3],
}

pub struct FishMesh {
    pub verts: Vec<FishVertex>,
    pub idx: Vec<u32>,
    /// Gövde dokusunda gözün yeri ve yarıçapı (u, v, du, dv): boyacı göz çukurunu buraya çizer.
    pub eye_uv: [f32; 4],
    /// Model merkezinden en uzak nokta (gövde boyu birimi).
    #[cfg_attr(not(test), allow(dead_code))]
    pub radius: f32,
}

// --- Doku atlası yerleşimi (texgen ile ortak) -------------------------------

pub const BODY_U0: f32 = 0.004;
pub const BODY_U1: f32 = 0.996;
pub const BODY_V0: f32 = 0.008;
pub const BODY_V1: f32 = 0.492;

/// Gövde parametresi (u boyunca, v sırttan karına) -> atlas koordinatı.
pub fn body_uv(u: f32, v: f32) -> [f32; 2] {
    [lerp(BODY_U0, BODY_U1, u), lerp(BODY_V0, BODY_V1, v)]
}

/// Yüzgeç karosunun atlastaki dikdörtgeni: (x0, y0, x1, y1).
pub fn tile_rect(tile: u32) -> (f32, f32, f32, f32) {
    let col = (tile % 4) as f32;
    let row = (tile / 4) as f32;
    (
        col * 0.25 + 0.008,
        0.5 + row * 0.25 + 0.008,
        (col + 1.0) * 0.25 - 0.008,
        0.5 + (row + 1.0) * 0.25 - 0.008,
    )
}

pub fn tile_uv(tile: u32, a: f32, b: f32) -> [f32; 2] {
    let (x0, y0, x1, y1) = tile_rect(tile);
    [lerp(x0, x1, a), lerp(y0, y1, b)]
}

// --- Gövde yüzeyi ---------------------------------------------------------------

/// Gövde yüzeyinde bir nokta. `theta`: 0 sırt, π/2 sağ yan, π karın.
pub fn ring_point(b: &BodySpec, u: f32, theta: f32) -> Vec3 {
    let d = b.dorsal.eval(u).max(0.0);
    let v = b.ventral.eval(u).max(0.0);
    let w = b.width.eval(u).max(0.0);
    let c = (d - v) * 0.5;
    let hh = (d + v) * 0.5;
    let (st, ct) = theta.sin_cos();
    let pz = st * lerp(1.0, st.abs(), b.pinch);
    Vec3::new(0.5 - u, c + hh * ct, w * pz)
}

pub fn ring_normal(b: &BodySpec, u: f32, theta: f32) -> Vec3 {
    let e = 1.5e-3;
    let pu = ring_point(b, (u + e).min(1.0), theta) - ring_point(b, (u - e).max(0.0), theta);
    let pt = ring_point(b, u, theta + e) - ring_point(b, u, theta - e);
    let n = pu.cross(pt);
    if n.length_squared() < 1e-16 {
        Vec3::X
    } else {
        n.normalize()
    }
}

/// Yan görünüşteki yükseklikten (gövde ekseninden y) halka açısını bulur.
fn theta_for_height(b: &BodySpec, u: f32, y: f32) -> f32 {
    let d = b.dorsal.eval(u).max(1e-4);
    let v = b.ventral.eval(u).max(1e-4);
    let c = (d - v) * 0.5;
    let hh = (d + v) * 0.5;
    ((y - c) / hh).clamp(-0.92, 0.92).acos()
}

// --- Kurucu -----------------------------------------------------------------------

#[derive(Default)]
struct Builder {
    verts: Vec<FishVertex>,
    idx: Vec<u32>,
}

impl Builder {
    fn push(&mut self, pos: Vec3, nrm: Vec3, uv: [f32; 2], part: f32, flex: f32, aux: [f32; 3]) -> u32 {
        self.verts.push(FishVertex { pos: pos.to_array(), nrm: nrm.to_array(), uv, part, flex, aux });
        (self.verts.len() - 1) as u32
    }

    fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.idx.extend_from_slice(&[a, b, c]);
    }

    /// Üçgeni, yüzey normali `want` yönüne bakacak sırayla ekler.
    fn tri_facing(&mut self, a: u32, b: u32, c: u32, want: Vec3) {
        let p = |i: u32| Vec3::from_array(self.verts[i as usize].pos);
        let n = (p(b) - p(a)).cross(p(c) - p(a));
        if n.dot(want) >= 0.0 {
            self.tri(a, b, c);
        } else {
            self.tri(a, c, b);
        }
    }

    /// (na+1)×(nb+1) köşeli bir ızgarayı üçgenler. Köşeler satır satır (a dışta) eklenmiş olmalı.
    fn grid(&mut self, base: u32, na: u32, nb: u32) {
        for ia in 0..na {
            for ib in 0..nb {
                let a = base + ia * (nb + 1) + ib;
                let b = a + 1;
                let c = a + (nb + 1);
                let d = c + 1;
                self.tri(a, c, b);
                self.tri(b, c, d);
            }
        }
    }

    /// Bir ızgaranın normallerini komşu köşelerden hesaplar.
    fn grid_normals(&mut self, base: u32, na: u32, nb: u32) {
        let at = |v: &Vec<FishVertex>, ia: u32, ib: u32| Vec3::from_array(v[(base + ia * (nb + 1) + ib) as usize].pos);
        let mut out = Vec::with_capacity(((na + 1) * (nb + 1)) as usize);
        for ia in 0..=na {
            for ib in 0..=nb {
                let a0 = at(&self.verts, ia.saturating_sub(1), ib);
                let a1 = at(&self.verts, (ia + 1).min(na), ib);
                let b0 = at(&self.verts, ia, ib.saturating_sub(1));
                let b1 = at(&self.verts, ia, (ib + 1).min(nb));
                let n = (a1 - a0).cross(b1 - b0);
                out.push(if n.length_squared() < 1e-16 { Vec3::Z } else { n.normalize() });
            }
        }
        for (i, n) in out.into_iter().enumerate() {
            self.verts[base as usize + i].nrm = n.to_array();
        }
    }
}

// --- Üretim -------------------------------------------------------------------

pub fn generate(sp: &Species) -> FishMesh {
    if sp.id == SpeciesId::Manta {
        return manta(sp);
    }
    let mut b = Builder::default();
    body(sp, &mut b);
    for f in &sp.median {
        median_fin(sp, f, &mut b);
    }
    if let Some(c) = &sp.caudal {
        caudal_fin(sp, c, &mut b);
    }
    for f in &sp.paired {
        paired_fin(sp, f, 1.0, &mut b);
        paired_fin(sp, f, -1.0, &mut b);
    }
    let eye_uv = eyes(sp, &mut b);
    finish(b, eye_uv)
}

fn finish(b: Builder, eye_uv: [f32; 4]) -> FishMesh {
    let radius = b
        .verts
        .iter()
        .map(|v| Vec3::from_array(v.pos).length())
        .fold(0.0f32, f32::max);
    FishMesh { verts: b.verts, idx: b.idx, eye_uv, radius }
}

fn station_u(i: usize, ns: usize) -> f32 {
    let t = i as f32 / (ns - 1) as f32;
    lerp(t, t * t * (3.0 - 2.0 * t), 0.55)
}

fn body(sp: &Species, out: &mut Builder) {
    let bs = &sp.body;
    let ns = bs.stations as usize;
    let nr = bs.ring as usize;
    let base = out.verts.len() as u32;
    for i in 0..ns {
        let u = station_u(i, ns);
        for j in 0..nr {
            let theta = TAU * j as f32 / nr as f32;
            let p = ring_point(bs, u, theta);
            let n = ring_normal(bs, u, theta);
            let v = if j <= nr / 2 { 2.0 * j as f32 / nr as f32 } else { 2.0 * (nr - j) as f32 / nr as f32 };
            out.push(p, n, body_uv(u, v), PART_BODY, 0.0, [u, v, 0.0]);
        }
    }
    for i in 0..ns - 1 {
        for j in 0..nr {
            let a = base + (i * nr + j) as u32;
            let bq = base + (i * nr + (j + 1) % nr) as u32;
            let c = base + ((i + 1) * nr + j) as u32;
            let d = base + ((i + 1) * nr + (j + 1) % nr) as u32;
            out.tri(a, c, bq);
            out.tri(bq, c, d);
        }
    }
    // Kuyruk sapının ucunu kapat.
    let tail = Vec3::new(-0.5, (bs.dorsal.eval(1.0) - bs.ventral.eval(1.0)) * 0.5, 0.0);
    let center = out.push(tail, -Vec3::X, body_uv(1.0, 0.5), PART_BODY, 0.0, [1.0, 0.5, 0.0]);
    let last = base + ((ns - 1) * nr) as u32;
    for j in 0..nr {
        out.tri_facing(center, last + j as u32, last + ((j + 1) % nr) as u32, -Vec3::X);
    }
}

fn median_fin(sp: &Species, f: &MedianFin, out: &mut Builder) {
    let bs = &sp.body;
    let base = out.verts.len() as u32;
    let sign = if f.ventral { -1.0 } else { 1.0 };
    for ia in 0..=f.na {
        let a = ia as f32 / f.na as f32;
        let u = lerp(f.u0, f.u1, a);
        let edge = if f.ventral { -bs.ventral.eval(u) } else { bs.dorsal.eval(u) };
        let embed = 0.014;
        let h = f.height.eval(a).max(0.0);
        let rake0 = lerp(f.rake.0, f.rake.1, a).to_radians();
        let curl = f.curl.to_radians();
        let dir_at = |t: f32| {
            let ang = rake0 + curl * t * t;
            Vec3::new(-ang.sin(), sign * ang.cos(), 0.0)
        };
        // Kök gövdenin biraz içinde başlar ki dalgalanırken boşluk açılmasın.
        let mut p = Vec3::new(0.5 - u, edge, 0.0) - dir_at(0.0) * embed;
        for ib in 0..=f.nb {
            let bb = ib as f32 / f.nb as f32;
            if ib > 0 {
                let mid = (ib as f32 - 0.5) / f.nb as f32;
                p += dir_at(mid) * ((h + embed) / f.nb as f32);
            }
            out.push(p, Vec3::Z, tile_uv(f.tile, a, bb), f.part, bb, [a, bb, 0.0]);
        }
    }
    out.grid(base, f.na, f.nb);
}

fn caudal_fin(sp: &Species, f: &CaudalFin, out: &mut Builder) {
    let bs = &sp.body;
    let base = out.verts.len() as u32;
    let top = bs.dorsal.eval(1.0);
    let bot = bs.ventral.eval(1.0);
    let wid = bs.width.eval(1.0);
    let embed = 0.035;
    for ia in 0..=f.na {
        let a = ia as f32 / f.na as f32;
        let ang0 = lerp(f.spread.0, -f.spread.1, a).to_radians();
        let len = f.len.eval(a).max(0.0) + embed;
        // Loblar uca doğru hafifçe geriye kıvrılır.
        let dir_at = |t: f32| {
            let ang = ang0 * (1.0 - 0.28 * t);
            if f.horizontal {
                Vec3::new(-ang.cos(), 0.0, ang.sin())
            } else {
                Vec3::new(-ang.cos(), ang.sin(), 0.0)
            }
        };
        let mut p = if f.horizontal {
            Vec3::new(-0.5 + embed, (top - bot) * 0.5, lerp(wid, -wid, a) * 0.85)
        } else {
            Vec3::new(-0.5 + embed, lerp(top, -bot, a) * 0.9, 0.0)
        };
        for ib in 0..=f.nb {
            let bb = ib as f32 / f.nb as f32;
            if ib > 0 {
                let mid = (ib as f32 - 0.5) / f.nb as f32;
                p += dir_at(mid) * (len / f.nb as f32);
            }
            let n = if f.horizontal { Vec3::Y } else { Vec3::Z };
            out.push(p, n, tile_uv(TILE_CAUDAL, a, bb), PART_CAUDAL, bb, [a, bb, 0.0]);
        }
    }
    out.grid(base, f.na, f.nb);
}

fn paired_fin(sp: &Species, f: &PairedFin, side: f32, out: &mut Builder) {
    let bs = &sp.body;
    let theta = f.theta.to_radians();
    let mut h = ring_point(bs, f.u, theta);
    let mut n = ring_normal(bs, f.u, theta);
    h.z *= side;
    n.z *= side;
    let hinge = h - n * 0.006;
    let sw = f.sweep.to_radians();
    let dr = f.drop.to_radians();
    let c = Vec3::new(-sw.cos() * dr.cos(), -dr.sin(), side * sw.sin() * dr.cos()).normalize();
    let e_vert = (Vec3::Y - c * c.dot(Vec3::Y)).normalize();
    let e_flat = (Vec3::X - c * c.dot(Vec3::X)).normalize();
    let e2 = e_vert.lerp(e_flat, f.flat).normalize();
    let nrm = c.cross(e2).normalize();
    let base = out.verts.len() as u32;
    for ia in 0..=f.na {
        let a = ia as f32 / f.na as f32;
        let phi = lerp(f.fan.0, f.fan.1, a).to_radians();
        let dir = c * phi.cos() + e2 * phi.sin();
        let len = f.len.eval(a).max(0.0);
        for ib in 0..=f.nb {
            let bb = ib as f32 / f.nb as f32;
            let p = hinge + dir * (len * bb);
            out.push(p, nrm, tile_uv(f.tile, a, bb), f.part, bb, hinge.to_array());
        }
    }
    out.grid(base, f.na, f.nb);
}

fn eyes(sp: &Species, out: &mut Builder) -> [f32; 4] {
    let bs = &sp.body;
    let e = sp.eye;
    let theta = theta_for_height(bs, e.u, e.y);
    let hh = (bs.dorsal.eval(e.u) + bs.ventral.eval(e.u)) * 0.5;
    for side in [1.0f32, -1.0] {
        eye_cap(out, bs, e, theta, side);
    }
    let dv = e.r / (PI * (hh * theta.sin()).max(0.01));
    [e.u, theta / PI, e.r, dv]
}

fn eye_cap(out: &mut Builder, bs: &BodySpec, e: EyeSpec, theta: f32, side: f32) {
    let mut p = ring_point(bs, e.u, theta);
    let mut n = ring_normal(bs, e.u, theta);
    p.z *= side;
    n.z *= side;
    // Göz ekseni yüzey normaliyle yana bakış arasında: balık yana bakar.
    let axis = (n + Vec3::new(0.0, 0.0, side) * 0.8).normalize();
    // Göz, başa gömülü daha büyük bir kürenin küçük bir takkesidir: hafifçe bombeli durur.
    let big = e.r * 1.6;
    eye_sphere(out, p - axis * (e.r * 1.32), axis, big, 46.0, 0.9 * e.r / big);
}

/// Küre takkesi biçiminde göz: aux.xy göz diskindeki konum (görünen kenarda 1),
/// gölgelendirici iris ve göz bebeğini bundan çizer.
fn eye_sphere(out: &mut Builder, center: Vec3, axis: Vec3, r: f32, phi_max_deg: f32, sin_vis: f32) {
    let mut t1 = Vec3::X - axis * axis.dot(Vec3::X);
    if t1.length_squared() < 1e-6 {
        t1 = Vec3::Y - axis * axis.dot(Vec3::Y);
    }
    let t1 = t1.normalize();
    let mut t2 = axis.cross(t1).normalize();
    if t2.y < 0.0 {
        t2 = -t2;
    }
    let (rings, segs) = (6u32, 16u32);
    let phi_max = phi_max_deg.to_radians();
    let base = out.verts.len() as u32;
    for ip in 0..=rings {
        let phi = phi_max * ip as f32 / rings as f32;
        for iq in 0..segs {
            let psi = TAU * iq as f32 / segs as f32;
            let d = axis * phi.cos() + (t1 * psi.cos() + t2 * psi.sin()) * phi.sin();
            let k = phi.sin() / sin_vis;
            out.push(center + d * r, d, [0.0, 0.0], PART_EYE, 0.0, [k * psi.cos(), k * psi.sin(), 1.0]);
        }
    }
    for ip in 0..rings {
        for iq in 0..segs {
            let a = base + ip * segs + iq;
            let b = base + ip * segs + (iq + 1) % segs;
            let c = base + (ip + 1) * segs + iq;
            let d = base + (ip + 1) * segs + (iq + 1) % segs;
            out.tri_facing(a, c, b, axis);
            out.tri_facing(b, c, d, axis);
        }
    }
}

// --- Manta vatozu -----------------------------------------------------------------

pub const MANTA_HALF_SPAN: f32 = 1.12;

/// Kanat ön kenarı (x), açıklık oranı t (0 orta hat .. 1 kanat ucu).
fn manta_le(t: f32) -> f32 {
    // Baş yüzgeçleri (ağzın iki yanındaki öne uzanan loblar).
    let lobe = 0.15 * (-((t - 0.105) / 0.034).powi(2)).exp();
    0.42 - 0.05 * t - 0.55 * t.powf(2.2) + lobe
}

fn manta_te(t: f32) -> f32 {
    -0.5 + 0.38 * t.powf(1.3) - 0.06 * t
}

fn manta_surface(t: f32, c: f32, top: bool) -> Vec3 {
    let le = manta_le(t);
    let te = manta_te(t);
    let x = lerp(le, te, c);
    let thick = 0.085 * (1.0 - t).powf(1.4) + 0.004 * (1.0 - t) + 0.0015;
    let foil = (2.75 * c.sqrt() * (1.0 - c).powf(1.3)).min(1.0);
    // Baş bölgesi şişkin, kanatlar ince.
    let head = (-(t / 0.16).powi(2)).exp() * (-((c - 0.3) / 0.3).powi(2)).exp() * 0.03;
    let y = if top { thick * foil * 0.62 + head } else { -thick * foil * 0.38 - head * 0.4 };
    Vec3::new(x, y + 0.03 * t * t, MANTA_HALF_SPAN * t)
}

fn manta(sp: &Species) -> FishMesh {
    let mut out = Builder::default();
    let (nt, nc) = (30u32, 18u32);
    for side in [1.0f32, -1.0] {
        for top in [true, false] {
            let base = out.verts.len() as u32;
            for it in 0..=nt {
                let t = (it as f32 / nt as f32).powf(1.5);
                for ic in 0..=nc {
                    let cl = ic as f32 / nc as f32;
                    // Kenarlarda daha sık örnekle.
                    let c = lerp(cl, cl * cl * (3.0 - 2.0 * cl), 0.6);
                    let mut p = manta_surface(t, c, top);
                    p.z *= side;
                    let half = if top { 0.0 } else { 0.5 };
                    let uv = body_uv(half + t * 0.5, c);
                    out.push(p, Vec3::Y, uv, PART_BODY, t, [t, c, if top { 0.0 } else { 1.0 }]);
                }
            }
            out.grid_normals(base, nt, nc);
            // Normalleri dışa çevir ve üçgenleri ona göre sırala.
            let want = if top { Vec3::Y } else { -Vec3::Y };
            for v in &mut out.verts[base as usize..] {
                let n = Vec3::from_array(v.nrm);
                if n.dot(want) < 0.0 {
                    v.nrm = (-n).to_array();
                }
            }
            for it in 0..nt {
                for ic in 0..nc {
                    let a = base + it * (nc + 1) + ic;
                    let b = a + 1;
                    let c = a + (nc + 1);
                    let d = c + 1;
                    out.tri_facing(a, c, b, want);
                    out.tri_facing(b, c, d, want);
                }
            }
        }
    }
    // İnce kamçı kuyruk.
    let base = out.verts.len() as u32;
    let (ns, nr) = (10u32, 6u32);
    for i in 0..=ns {
        let f = i as f32 / ns as f32;
        let x = lerp(-0.46, -1.35, f);
        let r = lerp(0.012, 0.0012, f.sqrt());
        for j in 0..nr {
            let ang = TAU * j as f32 / nr as f32;
            let d = Vec3::new(0.0, ang.cos(), ang.sin());
            out.push(Vec3::new(x, 0.004, 0.0) + d * r, d, body_uv(0.02, 0.98), PART_BODY, 0.0, [0.0, 1.0, 0.0]);
        }
    }
    for i in 0..ns {
        for j in 0..nr {
            let a = base + i * nr + j;
            let b = base + i * nr + (j + 1) % nr;
            let c = base + (i + 1) * nr + j;
            let d = base + (i + 1) * nr + (j + 1) % nr;
            let want = Vec3::from_array(out.verts[a as usize].nrm);
            out.tri_facing(a, c, b, want);
            out.tri_facing(b, c, d, want);
        }
    }
    // Gözler başın iki yanında.
    for side in [1.0f32, -1.0] {
        let axis = Vec3::new(0.25, 0.1, side).normalize();
        let p = Vec3::new(0.36, 0.012, side * 0.175);
        eye_sphere(&mut out, p - axis * (sp.eye.r * 0.4), axis, sp.eye.r, 82.0, 0.92);
    }
    finish(out, [0.0, 0.0, 0.0, 0.0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_species_builds_a_sane_mesh() {
        for id in ALL_SPECIES {
            let sp = species(id);
            let m = generate(&sp);
            assert!(m.verts.len() > 100, "{:?}: az köşe", id);
            assert_eq!(m.idx.len() % 3, 0);
            let n = m.verts.len() as u32;
            assert!(m.idx.iter().all(|&i| i < n), "{:?}: taşan indis", id);
            for v in &m.verts {
                assert!(v.pos.iter().all(|c| c.is_finite()), "{:?}: sonsuz konum", id);
                let l = Vec3::from_array(v.nrm).length();
                assert!((l - 1.0).abs() < 1e-2, "{:?}: normal uzunluğu {}", id, l);
                assert!(v.uv[0] >= 0.0 && v.uv[0] <= 1.0 && v.uv[1] >= 0.0 && v.uv[1] <= 1.0);
            }
            assert!(m.radius > 0.4 && m.radius < 2.0, "{:?}: yarıçap {}", id, m.radius);
        }
    }

    #[test]
    fn body_normals_point_outward() {
        let sp = species(SpeciesId::Bream);
        for &(u, th) in &[(0.3f32, 0.5f32), (0.5, 1.6), (0.7, 2.8), (0.4, 4.0)] {
            let p = ring_point(&sp.body, u, th);
            let n = ring_normal(&sp.body, u, th);
            let axis = Vec3::new(p.x, 0.0, 0.0);
            assert!(n.dot(p - axis) > 0.0, "normal içe bakıyor u={} th={}", u, th);
        }
    }
}
