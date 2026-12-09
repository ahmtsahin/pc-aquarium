//! Balık dokularını işlemsel olarak boyar: pullar, tür desenleri, yüzgeç ışınları.
//!
//! Her tür için iki doku üretilir:
//!   albedo  (sRGB RGBA): renk + yüzgeç saydamlığı
//!   detail  (doğrusal RGBA): RG = teğet uzayı normali, B = gümüşi yansıma, A = pürüzlülük
//! Atlasın üst yarısı gövde (u: burun→kuyruk, v: sırt→karın), alt yarısı yüzgeç karolarıdır.

use super::meshgen::{tile_rect, BODY_U0, BODY_U1, BODY_V0, BODY_V1};
use super::species::*;
use crate::util::*;

pub struct FishTextures {
    pub size: u32,
    pub albedo: Vec<u8>,
    pub detail: Vec<u8>,
}

#[derive(Clone, Copy)]
struct Skin {
    col: [f32; 3],
    alpha: f32,
    silver: f32,
    rough: f32,
    height: f32,
}

impl Skin {
    fn new(col: [f32; 3]) -> Self {
        Skin { col, alpha: 1.0, silver: 0.0, rough: 0.45, height: 0.0 }
    }
    fn tint(&mut self, to: [f32; 3], k: f32) {
        self.col = mix3(self.col, to, saturate(k));
    }
    fn shade(&mut self, k: f32) {
        self.col = mul3(self.col, k);
    }
}

pub fn paint(sp: &Species, eye_uv: [f32; 4]) -> FishTextures {
    let n = sp.tex_size as usize;
    let mut skins = vec![Skin::new([0.0; 3]); n * n];
    let seed = sp.id.index() as u32 * 977 + 13;

    // Gövde: atlasın üst yarısı.
    for py in 0..n / 2 {
        for px in 0..n {
            let xn = (px as f32 + 0.5) / n as f32;
            let yn = (py as f32 + 0.5) / n as f32;
            let u = saturate((xn - BODY_U0) / (BODY_U1 - BODY_U0));
            let v = saturate((yn - BODY_V0) / (BODY_V1 - BODY_V0));
            skins[py * n + px] = if sp.id == SpeciesId::Manta { manta_skin(u, v, seed) } else { body_skin(sp, u, v, eye_uv, seed) };
        }
    }
    // Yüzgeç karoları.
    for tile in 0..8u32 {
        let (x0, y0, x1, y1) = tile_rect(tile);
        let (col, row) = ((tile % 4) as usize, (tile / 4) as usize);
        for py in (n / 2 + row * n / 4)..(n / 2 + (row + 1) * n / 4) {
            for px in (col * n / 4)..((col + 1) * n / 4) {
                let xn = (px as f32 + 0.5) / n as f32;
                let yn = (py as f32 + 0.5) / n as f32;
                let a = saturate((xn - x0) / (x1 - x0));
                let b = saturate((yn - y0) / (y1 - y0));
                skins[py * n + px] = fin_skin(sp, tile, a, b, seed);
            }
        }
    }

    // Yükseklikten normal: her bölge kendi içinde türev alır.
    let region = |px: usize, py: usize| -> (usize, usize, usize, usize) {
        if py < n / 2 {
            (0, 0, n - 1, n / 2 - 1)
        } else {
            let col = px / (n / 4);
            let row = (py - n / 2) / (n / 4);
            (col * n / 4, n / 2 + row * n / 4, (col + 1) * n / 4 - 1, n / 2 + (row + 1) * n / 4 - 1)
        }
    };
    let slope = sp.mat.scale_bump.max(0.25) * (n as f32 / 512.0) * 0.8;
    let mut albedo = vec![0u8; n * n * 4];
    let mut detail = vec![0u8; n * n * 4];
    for py in 0..n {
        for px in 0..n {
            let (x0, y0, x1, y1) = region(px, py);
            let h = |x: usize, y: usize| skins[y.clamp(y0, y1) * n + x.clamp(x0, x1)].height;
            let dx = (h(px + 1, py) - h(px.saturating_sub(1), py)) * 0.5;
            let dy = (h(px, py + 1) - h(px, py.saturating_sub(1))) * 0.5;
            let (nx, ny) = (-dx * slope, -dy * slope);
            let inv = 1.0 / (nx * nx + ny * ny + 1.0).sqrt();
            let s = skins[py * n + px];
            let i = (py * n + px) * 4;
            albedo[i] = to_u8(linear_to_srgb(s.col[0]));
            albedo[i + 1] = to_u8(linear_to_srgb(s.col[1]));
            albedo[i + 2] = to_u8(linear_to_srgb(s.col[2]));
            albedo[i + 3] = to_u8(s.alpha);
            detail[i] = to_u8(nx * inv * 0.5 + 0.5);
            detail[i + 1] = to_u8(ny * inv * 0.5 + 0.5);
            detail[i + 2] = to_u8(s.silver);
            detail[i + 3] = to_u8(s.rough);
        }
    }
    FishTextures { size: n as u32, albedo, detail }
}

/// 2×2 kutu süzgeciyle mip zinciri (ilk eleman özgün doku).
pub fn mip_chain(base: &[u8], size: u32, srgb: bool) -> Vec<Vec<u8>> {
    let lut: Vec<f32> = (0..256).map(|i| srgb_to_linear(i as f32 / 255.0)).collect();
    let mut levels = vec![base.to_vec()];
    let mut s = size as usize;
    while s > 1 {
        let prev = levels.last().unwrap();
        let h = s / 2;
        let mut next = vec![0u8; h * h * 4];
        for y in 0..h {
            for x in 0..h {
                for c in 0..4 {
                    let at = |dx: usize, dy: usize| prev[((y * 2 + dy) * s + x * 2 + dx) * 4 + c];
                    let v = if srgb && c < 3 {
                        let l = (lut[at(0, 0) as usize] + lut[at(1, 0) as usize] + lut[at(0, 1) as usize] + lut[at(1, 1) as usize]) * 0.25;
                        to_u8(linear_to_srgb(l))
                    } else {
                        ((at(0, 0) as u32 + at(1, 0) as u32 + at(0, 1) as u32 + at(1, 1) as u32 + 2) / 4) as u8
                    };
                    next[(y * h + x) * 4 + c] = v;
                }
            }
        }
        levels.push(next);
        s = h;
    }
    levels
}

// ---------------------------------------------------------------------------
// Pullar
// ---------------------------------------------------------------------------

struct ScaleHit {
    /// Pulun serbest kenarına doğru yükselen yüzey.
    height: f32,
    /// Pul merkezinden uzaklık (0..1).
    r: f32,
    id: u32,
}

/// Kiremit gibi üst üste binen pullar: öndeki pul arkadakinin üstünü örter.
fn scales(sp: &Species, u: f32, v: f32) -> Option<ScaleHit> {
    let cnt = sp.scales.count;
    if cnt <= 0.0 {
        return None;
    }
    let bs = &sp.body;
    let hh = (bs.dorsal.eval(u) + bs.ventral.eval(u)) * 0.5;
    let w = bs.width.eval(u);
    let half_circ = PI * ((hh * hh + w * w) * 0.5).sqrt();
    let cell = 1.0 / cnt;
    let ax = u / cell;
    let ay = (v - 0.5) * half_circ / (cell * 0.82);
    let row0 = ay.floor() as i32;
    let mut best: Option<(f32, f32, f32, i32, i32)> = None;
    for dr in -1..=1 {
        let row = row0 + dr;
        let off = if row & 1 != 0 { 0.5 } else { 0.0 };
        let col0 = (ax - off).floor() as i32;
        for dc in -1..=1 {
            let col = col0 + dc;
            let cx = col as f32 + 0.5 + off;
            let cy = row as f32 + 0.5;
            let (dx, dy) = (ax - cx, ay - cy);
            let q = (dx / 0.98).powi(2) + (dy / 0.66).powi(2);
            if q < 1.0 && best.map(|b| cx < b.0).unwrap_or(true) {
                best = Some((cx, dx, q, col, row));
            }
        }
    }
    best.map(|(_, dx, q, col, row)| {
        let r = q.sqrt();
        let t = saturate(dx / 0.98);
        let height = t.powf(0.8) * (1.0 - 0.35 * smoothstep(0.82, 1.0, r));
        ScaleHit { height, r, id: hash_u32((col as u32).wrapping_mul(7919) ^ (row as u32).wrapping_mul(104_729)) }
    })
}

fn apply_scales(sp: &Species, s: &mut Skin, u: f32, v: f32) {
    let Some(hit) = scales(sp, u, v) else { return };
    let mut mask = smoothstep(sp.scales.start_u - 0.015, sp.scales.start_u + 0.035, u) * (1.0 - smoothstep(0.95, 1.0, u));
    if sp.id != SpeciesId::Sardine {
        // Yanak ve solungaç kapağında da silik, küçük pullar bulunur.
        mask = mask.max(0.32 * smoothstep(sp.eye.u + 0.02, sp.eye.u + 0.07, u));
    }
    if mask <= 0.0 {
        return;
    }
    let jitter = (hit.id & 0xffff) as f32 / 65535.0;
    let jitter2 = (hit.id >> 16) as f32 / 65535.0;
    // Pullar renkten çok ışığın kırılmasıyla görünür: ton farkı azdır, ama her pul
    // ışığı biraz farklı yansıtır (parıltı).
    let shade = 0.94 + 0.09 * hit.height + 0.02 * smoothstep(0.7, 0.95, hit.r);
    s.shade(lerp(1.0, shade * (0.93 + 0.14 * jitter), mask));
    s.height += hit.height * mask;
    s.silver *= lerp(1.0, 0.68 + 0.55 * jitter2, mask);
    s.rough *= lerp(1.0, 0.82 + 0.36 * jitter, mask);
}

// ---------------------------------------------------------------------------
// Gövde
// ---------------------------------------------------------------------------

fn countershade(ys: f32, back: [f32; 3], flank: [f32; 3], belly: [f32; 3], hi: f32, lo: f32) -> [f32; 3] {
    let c = mix3(flank, back, smoothstep(hi - 0.25, hi + 0.2, ys));
    mix3(c, belly, smoothstep(lo + 0.2, lo - 0.25, ys))
}

/// Yumuşak kenarlı elips lekesi: merkezde 1, dışarıda 0.
fn blob(u: f32, ys: f32, cu: f32, cy: f32, ru: f32, ry: f32) -> f32 {
    let d = ((u - cu) / ru).powi(2) + ((ys - cy) / ry).powi(2);
    1.0 - smoothstep(0.55, 1.15, d)
}

fn body_skin(sp: &Species, u: f32, v: f32, eye_uv: [f32; 4], seed: u32) -> Skin {
    // Yandan bakışta yükseklik: +1 sırt, -1 karın.
    let ys = (PI * v).cos();
    let n_lo = fbm2(u * 6.0, v * 3.0, 4, seed);
    let n_hi = fbm2(u * 48.0, v * 24.0, 3, seed + 7);
    let mut s = match sp.id {
        SpeciesId::Sardine => sardine_body(u, ys, n_lo),
        SpeciesId::Bream => bream_body(u, ys, n_lo),
        SpeciesId::Clown => clown_body(u, ys, n_lo, n_hi),
        SpeciesId::BlueTang => blue_tang_body(u, ys, n_lo, n_hi),
        SpeciesId::YellowTang => yellow_tang_body(u, ys, n_lo),
        SpeciesId::Idol => idol_body(u, ys, n_lo, n_hi),
        SpeciesId::Bonito => bonito_body(u, ys, n_lo),
        SpeciesId::Grouper => grouper_body(u, v, ys, seed),
        SpeciesId::Shark => shark_body(u, ys, n_lo),
        SpeciesId::Whale => whale_body(u, v, ys, n_lo, seed),
        SpeciesId::Manta => unreachable!(),
    };
    // İnce deri dokusu.
    s.shade(0.95 + 0.1 * n_hi);
    s.height += (n_hi - 0.5) * 0.08;
    // Büyük ölçekli ton dalgalanması: hiçbir balığın derisi tek düze değildir.
    let mottle = fbm2(u * 13.0 + 5.0, v * 7.0, 3, seed + 19);
    s.shade(0.93 + 0.14 * mottle);
    apply_scales(sp, &mut s, u, v);

    if sp.scales.count > 0.0 {
        // Yan çizgi: solungaçtan kuyruğa uzanan ince duyu kanalı.
        let ly = 0.2 - 0.17 * smoothstep(0.3, 0.85, u);
        let line = (1.0 - smoothstep(0.012, 0.03, (ys - ly).abs())) * smoothstep(sp.gill_u, sp.gill_u + 0.04, u) * (1.0 - smoothstep(0.93, 0.99, u));
        s.shade(1.0 - 0.1 * line);
        s.height -= 0.25 * line;
    }
    if sp.gill_u > 0.0 {
        head_features(sp, &mut s, u, ys);
    }
    // Göz çukuru: gözün çevresinde ince bir gölge.
    if eye_uv[2] > 0.0 {
        let d = (((u - eye_uv[0]) / (eye_uv[2] * 1.3)).powi(2) + ((v - eye_uv[1]) / (eye_uv[3] * 1.3)).powi(2)).sqrt();
        let ring = 1.0 - smoothstep(0.8, 1.0, d);
        s.tint(mul3(s.col, 0.45), ring * 0.6);
        s.silver *= 1.0 - 0.7 * ring;
        s.height -= ring * 0.3;
    }
    s
}

/// Solungaç kapağı, ağız çizgisi, burun deliği.
fn head_features(sp: &Species, s: &mut Skin, u: f32, ys: f32) {
    let g = sp.gill_u;
    let shark = sp.id == SpeciesId::Shark;
    if !shark {
        // Solungaç kapağının arka kenarı: geriye doğru bombeli bir yay.
        let edge = g - 0.055 * (ys - 0.05) * (ys - 0.05);
        let in_range = smoothstep(-0.92, -0.7, ys) * smoothstep(0.72, 0.5, ys);
        let line = (1.0 - smoothstep(0.0015, 0.0045, (u - edge).abs())) * in_range;
        let shadow = smoothstep(edge + 0.022, edge, u) * smoothstep(edge - 0.001, edge + 0.001, u) * in_range;
        s.tint(mul3(s.col, 0.35), line * 0.8);
        s.shade(1.0 - 0.3 * shadow);
        // Kapak plakası hafifçe kabarık.
        s.height += 0.55 * (1.0 - smoothstep(edge - 0.003, edge + 0.004, u)) * in_range;
        // Ön solungaç kapağı: daha silik ikinci bir yay.
        let pre = g * 0.72 - 0.04 * (ys + 0.1) * (ys + 0.1);
        let pline = (1.0 - smoothstep(0.001, 0.004, (u - pre).abs())) * smoothstep(-0.85, -0.6, ys) * smoothstep(0.45, 0.25, ys);
        s.shade(1.0 - 0.22 * pline);
    }
    // Ağız çizgisi.
    let (mlen, my0, mslope) = match sp.id {
        SpeciesId::Grouper => (0.115, -0.12, -3.2),
        SpeciesId::Shark => (0.0, 0.0, 0.0),
        SpeciesId::Bonito | SpeciesId::Sardine => (0.085, -0.12, -2.6),
        SpeciesId::YellowTang | SpeciesId::Idol => (0.022, -0.05, -2.0),
        SpeciesId::BlueTang => (0.03, -0.2, -2.5),
        _ => (0.055, -0.3, -3.0),
    };
    if mlen > 0.0 {
        let my = my0 + mslope * u;
        let m = (1.0 - smoothstep(0.03, 0.085, (ys - my).abs())) * (1.0 - smoothstep(mlen * 0.8, mlen, u));
        s.tint([0.012, 0.008, 0.008], m * 0.85);
        s.height -= m * 0.5;
        s.silver *= 1.0 - m;
        // Burun deliği.
        let nostril = blob(u, ys, mlen * 0.75, 0.42, 0.006, 0.07);
        s.tint([0.01, 0.01, 0.012], nostril * 0.8);
    }
}

fn sardine_body(u: f32, ys: f32, n: f32) -> Skin {
    let back = hex(0x1b3d4f);
    let flank = hex(0xc3d0d6);
    let belly = hex(0xf3f5f2);
    let back_t = smoothstep(0.3, 0.75, ys);
    let mut s = Skin::new(countershade(ys, mul3(back, 0.8 + 0.4 * n), flank, belly, 0.55, -0.45));
    // Sırt ile gümüş yan arasındaki altın-yeşil ve mavi yanardöner şeritler.
    s.tint(hex(0x93a05a), 0.38 * (-((ys - 0.42) / 0.09).powi(2)).exp());
    s.tint(hex(0x6aa0c8), 0.28 * (-((ys - 0.26) / 0.08).powi(2)).exp());
    for k in 0..8 {
        let cu = 0.27 + k as f32 * 0.062;
        s.tint(hex(0x15252e), blob(u, ys, cu, 0.3, 0.011, 0.07) * 0.7 * (1.0 - k as f32 / 10.0));
    }
    if u < 0.21 {
        s.tint(hex(0xd9d3b4), 0.4 * (1.0 - back_t));
    }
    s.silver = 0.97 * (1.0 - back_t * 0.82);
    s.rough = lerp(0.24, 0.4, back_t);
    s
}

fn bream_body(u: f32, ys: f32, n: f32) -> Skin {
    let back = hex(0x56646b);
    let flank = hex(0xb4bec3);
    let belly = hex(0xeceeea);
    let back_t = smoothstep(0.25, 0.7, ys);
    let mut s = Skin::new(countershade(ys, mul3(back, 0.85 + 0.3 * n), flank, belly, 0.5, -0.5));
    // Pul sıralarını izleyen silik boyuna çizgiler.
    let lines = 0.5 + 0.5 * (ys * 34.0).sin();
    s.shade(1.0 - 0.08 * lines * smoothstep(-0.55, 0.0, ys) * smoothstep(0.2, 0.3, u));
    // Çipuranın adını veren, iki göz arasındaki altın bant.
    let bar = (1.0 - smoothstep(0.012, 0.03, (u - 0.105).abs())) * smoothstep(0.3, 0.7, ys);
    s.tint(hex(0xd8a21c), bar * 0.9);
    // Yan çizginin başındaki koyu leke ve solungaç kapağındaki kızıl kenar.
    s.tint(hex(0x141414), blob(u, ys, 0.258, 0.42, 0.028, 0.17) * 0.78);
    s.tint(hex(0xa8452f), blob(u, ys, 0.232, 0.05, 0.012, 0.28) * 0.55);
    s.silver = 0.86 * (1.0 - back_t * 0.7) * (1.0 - bar);
    s.rough = lerp(0.28, 0.42, back_t);
    s
}

fn clown_body(u: f32, ys: f32, n: f32, n_hi: f32) -> Skin {
    let orange = hex(0xf0660f);
    let deep = hex(0xd64e08);
    let light = hex(0xf78a2e);
    let mut c = mix3(orange, deep, smoothstep(0.2, 0.9, ys));
    c = mix3(c, light, smoothstep(-0.2, -0.9, ys));
    let mut s = Skin::new(mul3(c, 0.92 + 0.16 * n));
    let white = hex(0xf6f2ea);
    let black = hex(0x0c0c0e);
    let wob = (n_hi - 0.5) * 0.012;
    let bell = |k: f32| (-(ys / k).powi(2)).exp();
    let bands = [
        (0.205 + 0.03 * (1.0 - ys * ys), 0.04 + 0.012 * (1.0 - ys * ys)),
        (0.53 - 0.055 * bell(0.55), 0.05 + 0.02 * bell(0.5)),
        (0.9, 0.032),
    ];
    for (cu, hw) in bands {
        let d = (u + wob - cu).abs();
        let wmask = 1.0 - smoothstep(hw - 0.004, hw + 0.002, d);
        let bmask = saturate(1.0 - smoothstep(hw + 0.011, hw + 0.019, d) - wmask);
        s.tint(black, bmask);
        s.tint(white, wmask);
    }
    s.silver = 0.06;
    s.rough = 0.4;
    s
}

fn blue_tang_body(u: f32, ys: f32, n: f32, n_hi: f32) -> Skin {
    let blue = hex(0x1746c8);
    let blue_l = hex(0x2f6ff0);
    let black = hex(0x06060f);
    let yellow = hex(0xf6d21a);
    let mut s = Skin::new(mul3(mix3(blue, blue_l, smoothstep(0.2, -0.8, ys)), 0.92 + 0.16 * n));
    let wob = (n_hi - 0.5) * 0.02;
    // "Ressam paleti": gözden kuyruğa sırt boyunca uzanan siyah alan, içinde mavi bir pencere.
    let upper = 0.9;
    let lower = 0.5 - 0.6 * smoothstep(0.14, 0.34, u) + 0.28 * smoothstep(0.5, 0.92, u) + wob * 4.0;
    let inside = smoothstep(lower - 0.05, lower + 0.05, ys) * smoothstep(upper + 0.04, upper - 0.04, ys) * smoothstep(0.12, 0.17, u + wob) * smoothstep(0.95, 0.9, u);
    let window = blob(u + wob, ys, 0.36, 0.3, 0.125, 0.3);
    s.tint(black, inside * (1.0 - window));
    // Kuyruk sapındaki sarı kama.
    let wedge = smoothstep(0.86, 0.9, u) * smoothstep(0.2 + 4.5 * (u - 0.86), 0.1 + 4.5 * (u - 0.86), ys.abs());
    s.tint(yellow, wedge);
    s.silver = 0.1;
    s.rough = 0.36;
    s
}

fn yellow_tang_body(u: f32, ys: f32, n: f32) -> Skin {
    let mut c = mix3(hex(0xf7cf07), hex(0xeeb300), smoothstep(0.3, 0.95, ys));
    c = mix3(c, hex(0xfbe35a), smoothstep(-0.2, -0.9, ys));
    let mut s = Skin::new(mul3(c, 0.93 + 0.14 * n));
    // Kuyruk sapındaki beyaz diken.
    s.tint(hex(0xfffbe8), blob(u, ys, 0.925, 0.0, 0.03, 0.1));
    s.silver = 0.06;
    s.rough = 0.4;
    s
}

fn idol_body(u: f32, ys: f32, n: f32, n_hi: f32) -> Skin {
    let white = hex(0xf3efe2);
    let yellow = hex(0xf3cc2e);
    let black = hex(0x0b0b0d);
    let orange = hex(0xe9821a);
    let uu = u - 0.035 * ys + (n_hi - 0.5) * 0.012;
    let mut c = mix3(white, yellow, smoothstep(0.4, 0.54, uu));
    let band = |a: f32, b: f32| smoothstep(a - 0.008, a + 0.008, uu) * smoothstep(b + 0.008, b - 0.008, uu);
    c = mix3(c, black, band(0.165, 0.335));
    c = mix3(c, black, band(0.565, 0.77));
    c = mix3(c, mix3(white, yellow, 0.45), band(0.77, 0.905));
    c = mix3(c, black, smoothstep(0.9, 0.915, uu));
    // Burun üstündeki turuncu eyer ve siyah ağız ucu.
    let snout = smoothstep(0.16, 0.14, uu);
    c = mix3(c, orange, snout * blob(u, ys, 0.085, 0.55, 0.05, 0.55));
    c = mix3(c, black, smoothstep(0.022, 0.012, u));
    let mut s = Skin::new(mul3(c, 0.94 + 0.12 * n));
    s.silver = 0.08;
    s.rough = 0.38;
    s
}

fn bonito_body(u: f32, ys: f32, n: f32) -> Skin {
    let back = hex(0x16364f);
    let flank = hex(0xc2ccd2);
    let belly = hex(0xf1f2ef);
    let back_t = smoothstep(0.1, 0.5, ys);
    let mut s = Skin::new(countershade(ys, mul3(back, 0.85 + 0.3 * n), flank, belly, 0.35, -0.5));
    // Sırttaki eğik koyu çizgiler.
    let sc = u * 34.0 + ys * 8.0 + (n - 0.5) * 1.6;
    let stripe = smoothstep(0.55, 0.82, 0.5 + 0.5 * (sc * 1.9).sin());
    s.tint(hex(0x091520), stripe * smoothstep(0.08, 0.38, ys) * smoothstep(0.22, 0.3, u) * 0.82);
    // Sırt ile yan arasındaki mavi-yeşil parıltı.
    s.tint(hex(0x3f8fa8), 0.3 * (-((ys - 0.12) / 0.1).powi(2)).exp());
    s.silver = 0.97 * (1.0 - back_t * 0.85);
    s.rough = lerp(0.2, 0.34, back_t);
    s
}

fn grouper_body(u: f32, v: f32, ys: f32, seed: u32) -> Skin {
    let base = hex(0x6a4a30);
    let dark = hex(0x33231a);
    let pale = hex(0xb79f7a);
    let belly = hex(0xa48d6c);
    let m = fbm2(u * 9.0, v * 5.0, 4, seed + 11);
    let blot = fbm2(u * 5.0 + 3.0, v * 2.8, 3, seed + 23);
    let fr = fbm2(u * 60.0, v * 30.0, 2, seed + 5);
    let mut s = Skin::new(mix3(base, dark, smoothstep(0.42, 0.72, m)));
    s.tint(pale, smoothstep(0.56, 0.68, blot) * 0.78);
    s.tint(belly, smoothstep(-0.3, -0.9, ys) * 0.8);
    s.shade(1.0 - 0.25 * smoothstep(0.6, 0.8, fr));
    // Kalın koyu dudaklar.
    s.tint(dark, smoothstep(0.03, 0.0, u) * 0.6);
    s.silver = 0.05;
    s.rough = 0.55;
    s
}

fn shark_body(u: f32, ys: f32, n: f32) -> Skin {
    let top = hex(0x66635f);
    let top2 = hex(0x7c766f);
    let belly = hex(0xe6e5e0);
    let edge = -0.14 + 0.03 * (u * 9.0).sin() + (n - 0.5) * 0.16;
    let mut s = Skin::new(mix3(top, top2, n));
    s.tint(belly, smoothstep(edge + 0.13, edge - 0.13, ys));
    // Yanda soluk bir şerit (karaağız resif köpekbalığının belirgin izi).
    s.tint(hex(0xa9a59d), 0.35 * (-((ys - 0.02) / 0.1).powi(2)).exp() * smoothstep(0.3, 0.45, u) * smoothstep(0.8, 0.6, u));
    // Beş solungaç yarığı.
    for i in 0..5 {
        let gu = 0.19 + i as f32 * 0.0135;
        let m = (1.0 - smoothstep(0.0012, 0.0032, (u - gu - 0.006 * ys).abs())) * smoothstep(-0.5, -0.38, ys) * smoothstep(0.3, 0.18, ys);
        s.tint(hex(0x1c1a19), m * 0.9);
        s.height -= m * 0.6;
    }
    // Altta, burnun gerisinde yay biçimli ağız.
    let mouth = (1.0 - smoothstep(0.003, 0.007, (u - 0.085 - 0.05 * (ys + 1.0).powi(2) * 6.0).abs())) * smoothstep(-0.55, -0.7, ys);
    s.tint(hex(0x141212), mouth * 0.9);
    s.silver = 0.05;
    s.rough = 0.5;
    s
}

fn whale_body(u: f32, v: f32, ys: f32, n: f32, seed: u32) -> Skin {
    let top = hex(0x2a2e34);
    let mid = hex(0x3b4048);
    let white = hex(0xd9dad8);
    let mut s = Skin::new(mix3(top, mid, n));
    // Boğazdan karna uzanan düzensiz beyaz alan.
    let rag = (fbm2(u * 7.0, v * 4.0, 4, seed + 31) - 0.5) * 0.8;
    let wb = smoothstep(-0.3, -0.55, ys + rag) * (1.0 - smoothstep(0.62, 0.82, u));
    s.tint(white, wb);
    // Boğaz olukları.
    let gm = smoothstep(-0.12, -0.38, ys) * (1.0 - smoothstep(0.5, 0.58, u)) * smoothstep(0.0, 0.05, u);
    let gr = 0.5 + 0.5 * (v * PI * 52.0).sin();
    s.shade(1.0 - 0.4 * gm * smoothstep(0.55, 0.95, gr));
    s.height -= gm * smoothstep(0.55, 0.95, gr) * 0.9;
    // Baştaki yumrular ve gövdeye dağılmış midye/yara izleri.
    for k in 0..9 {
        let cu = 0.02 + k as f32 * 0.016;
        let cy = 0.35 + 0.3 * hash2(k, 3, seed);
        let b = blob(u, ys, cu, cy, 0.006, 0.07);
        s.height += b * 0.9;
        s.shade(1.0 + 0.2 * b);
    }
    // Deriye yapışmış midyeler ve yara izleri: düzensiz, soluk benekler.
    let specks = fbm2(u * 46.0 + 9.0, v * 23.0, 2, seed + 3);
    let scars = fbm2(u * 9.0, v * 30.0 + 4.0, 3, seed + 13);
    s.tint(hex(0xb9b6ad), smoothstep(0.76, 0.82, specks) * 0.55);
    s.tint(hex(0x565b63), smoothstep(0.66, 0.72, scars) * 0.35);
    s.height += smoothstep(0.76, 0.82, specks) * 0.5;
    // Ağız çizgisi: başın yanından göze doğru kavis.
    let mouth = (1.0 - smoothstep(0.02, 0.05, (ys - (-0.22 + 1.1 * u)).abs())) * smoothstep(0.2, 0.17, u);
    s.tint(hex(0x101214), mouth * 0.8);
    s.silver = 0.02;
    s.rough = 0.58;
    s
}

/// Manta: atlasın sol yarısı sırt, sağ yarısı karın. u = kanat açıklığı, v = veter.
fn manta_skin(u: f32, v: f32, seed: u32) -> Skin {
    let top = u < 0.5;
    let t = saturate(if top { u * 2.0 } else { (u - 0.5) * 2.0 });
    let c = v;
    let n = fbm2(t * 5.0, c * 5.0, 4, seed);
    let mut s;
    if top {
        s = Skin::new(mul3(hex(0x14171b), 0.8 + 0.5 * n));
        // Omuzlardaki soluk "V" lekeleri.
        let edge = (n - 0.5) * 0.18;
        let patch = blob(t + edge, c, 0.3, 0.2, 0.26, 0.13) * smoothstep(0.03, 0.12, t);
        s.tint(hex(0xb9c0c4), patch * 0.85);
        s.tint(hex(0x9aa3a8), smoothstep(0.9, 1.0, t) * 0.5);
    } else {
        s = Skin::new(mul3(hex(0xe6e6e3), 0.92 + 0.12 * n));
        // Kanat uçlarına ve arka kenara doğru kararan kenar.
        s.tint(hex(0x2a2e33), smoothstep(0.72, 1.0, c + (n - 0.5) * 0.3) * 0.8);
        s.tint(hex(0x2a2e33), smoothstep(0.8, 1.0, t) * 0.6);
        // Beş çift solungaç yarığı ve karındaki koyu benekler.
        for i in 0..5 {
            let gc = 0.24 + i as f32 * 0.045;
            let m = (1.0 - smoothstep(0.004, 0.009, (c - gc - 0.25 * (t - 0.13).powi(2)).abs())) * smoothstep(0.04, 0.07, t) * smoothstep(0.24, 0.2, t);
            s.tint(hex(0x15171a), m * 0.9);
        }
        let spots = fbm2(t * 16.0, c * 16.0, 2, seed + 9);
        s.tint(hex(0x25282c), smoothstep(0.7, 0.78, spots) * smoothstep(0.45, 0.6, c) * smoothstep(0.5, 0.2, t) * 0.8);
    }
    // Ön kenarın ortasında geniş ağız.
    let mouth = smoothstep(0.035, 0.0, c) * smoothstep(0.075, 0.05, t);
    s.tint(hex(0x08090a), mouth * 0.9);
    s.height = (n - 0.5) * 0.15;
    s.silver = 0.03;
    s.rough = 0.5;
    s
}

// ---------------------------------------------------------------------------
// Yüzgeçler
// ---------------------------------------------------------------------------

struct FinStyle {
    root: [f32; 3],
    tip: [f32; 3],
    /// Dış kenar rengi ve genişliği (b ekseninde).
    edge: Option<([f32; 3], f32)>,
    rays: f32,
    alpha_membrane: f32,
    alpha_ray: f32,
    opaque: bool,
}

fn style(root: u32, tip: u32, rays: f32, alpha_membrane: f32, alpha_ray: f32) -> FinStyle {
    FinStyle { root: hex(root), tip: hex(tip), edge: None, rays, alpha_membrane, alpha_ray, opaque: false }
}

fn solid(root: u32, tip: u32) -> FinStyle {
    FinStyle { root: hex(root), tip: hex(tip), edge: None, rays: 0.0, alpha_membrane: 1.0, alpha_ray: 1.0, opaque: true }
}

fn fin_style(id: SpeciesId, tile: u32) -> FinStyle {
    use SpeciesId::*;
    let edge = |mut s: FinStyle, c: u32, w: f32| {
        s.edge = Some((hex(c), w));
        s
    };
    match (id, tile) {
        (Sardine, TILE_CAUDAL) => edge(style(0x4a5a62, 0x8d9aa0, 18.0, 0.5, 0.9), 0x2a3338, 0.1),
        (Sardine, _) => style(0x8a989e, 0xc0cacd, 12.0, 0.4, 0.85),
        (Bream, TILE_CAUDAL) => edge(style(0x6f7b81, 0x99a5aa, 22.0, 0.62, 0.95), 0x23292c, 0.09),
        (Bream, TILE_PECTORAL) => style(0xa99a92, 0xcabdb6, 15.0, 0.38, 0.82),
        (Bream, _) => style(0x707c84, 0x9eaab0, 22.0, 0.6, 0.93),
        (Clown, _) => edge(style(0xf0660f, 0xf47a1c, 16.0, 0.85, 0.98), 0x0c0c0e, 0.13),
        (BlueTang, TILE_CAUDAL) => style(0xf6d21a, 0xf2c40f, 20.0, 0.85, 0.97),
        (BlueTang, TILE_PECTORAL) => style(0x1e4fd0, 0xf0cf2a, 14.0, 0.6, 0.9),
        (BlueTang, _) => edge(style(0x0a0d2a, 0x2a5fe0, 26.0, 0.88, 0.98), 0x06060f, 0.1),
        (YellowTang, _) => style(0xf3c800, 0xf9de4a, 24.0, 0.78, 0.96),
        (Idol, TILE_DORSAL) => style(0xf2e9c4, 0xf7f3e6, 22.0, 0.9, 0.98),
        (Idol, TILE_ANAL) => style(0x0b0b0d, 0xf3efe2, 18.0, 0.9, 0.98),
        (Idol, TILE_CAUDAL) => edge(style(0x0b0b0d, 0x151518, 18.0, 0.9, 0.98), 0xe9e6dc, 0.09),
        (Idol, TILE_PELVIC) => style(0x0b0b0d, 0x1c1c20, 8.0, 0.9, 0.98),
        (Idol, _) => style(0xbcb8aa, 0xdedbd0, 14.0, 0.4, 0.8),
        (Bonito, TILE_CAUDAL) => solid(0x1a2630, 0x10181f),
        (Bonito, TILE_FINLET) => solid(0x4d4a2a, 0x2a2c1c),
        (Bonito, TILE_PECTORAL) | (Bonito, TILE_PELVIC) => solid(0x26333e, 0x141c24),
        (Bonito, _) => edge(style(0x22303b, 0x1a252e, 16.0, 0.82, 0.97), 0x0e151b, 0.12),
        (Grouper, _) => edge(style(0x5a3f2a, 0x6e5238, 18.0, 0.88, 0.98), 0x2a1c14, 0.14),
        (Shark, TILE_DORSAL) => edge(solid(0x6a6763, 0xb5b0a6), 0x0d0d0f, 0.3),
        (Shark, TILE_CAUDAL) => edge(solid(0x6a6763, 0x77726b), 0x0d0d0f, 0.2),
        (Shark, TILE_PECTORAL) => edge(solid(0x6a6763, 0x716d67), 0x0d0d0f, 0.22),
        (Shark, _) => edge(solid(0x6a6763, 0x77726b), 0x141416, 0.3),
        (Whale, TILE_PECTORAL) => solid(0x9c9e9c, 0xd9dad8),
        (Whale, _) => solid(0x2a2e34, 0x1d2025),
        (Manta, _) => solid(0x14171b, 0x14171b),
    }
}

fn fin_skin(sp: &Species, tile: u32, a: f32, b: f32, seed: u32) -> Skin {
    let st = fin_style(sp.id, tile);
    let n = fbm2(a * 9.0 + tile as f32 * 3.1, b * 5.0, 3, seed + 41);
    let mut base = mix3(st.root, st.tip, smoothstep(0.08, 0.9, b));
    if sp.id == SpeciesId::Idol && (tile == TILE_DORSAL || tile == TILE_ANAL) {
        // Gövdedeki bantlar yüzgeçlere de çıkar: sırtta önde beyaz uzun filaman, arkada siyah bant.
        let white = hex(0xf3efe2);
        let yellow = hex(0xf0cf3a);
        let black = hex(0x0b0b0d);
        let aa = a + 0.05 * b;
        if tile == TILE_DORSAL {
            let mut c = mix3(white, yellow, smoothstep(0.3, 0.46, aa) * 0.8);
            c = mix3(black, c, smoothstep(0.085, 0.115, aa));
            c = mix3(c, black, smoothstep(0.47, 0.5, aa));
            base = mix3(c, mix3(white, yellow, 0.4), smoothstep(0.8, 0.84, aa));
        } else {
            let mut c = mix3(mix3(white, yellow, 0.6), black, smoothstep(0.15, 0.19, aa));
            c = mix3(c, mix3(white, yellow, 0.4), smoothstep(0.7, 0.75, aa));
            // Dış kenarda ince açık mavi-beyaz şerit.
            base = mix3(c, hex(0xdfeaf2), smoothstep(0.9, 0.96, b));
        }
    }
    let mut s = Skin::new(mul3(base, 0.9 + 0.2 * n));
    s.rough = 0.48;
    s.silver = 0.03;

    if st.opaque {
        s.alpha = 1.0;
        s.height = (n - 0.5) * 0.2;
    } else {
        // Işınlar kökte tek, uca doğru ikiye ayrılır.
        let ridge = |k: f32| {
            let d = ((a * k).fract() - 0.5).abs();
            (-(d / 0.17).powi(2)).exp()
        };
        let split = smoothstep(0.5, 0.72, b);
        let r = lerp(ridge(st.rays), ridge(st.rays * 2.0), split);
        s.shade(1.0 - 0.3 * r);
        s.alpha = lerp(st.alpha_membrane, st.alpha_ray, r);
        // Zarın ucu incelir.
        s.alpha *= 1.0 - 0.35 * smoothstep(0.85, 1.0, b) * (1.0 - r);
        s.height = r;
        // Kökte yüzgeç etlidir ve gövde rengini taşır.
        let root = smoothstep(0.16, 0.0, b);
        s.alpha = lerp(s.alpha, 1.0, root);
    }
    if let Some((ec, w)) = st.edge {
        let wob = (n - 0.5) * 0.06;
        s.tint(ec, smoothstep(1.0 - w - 0.04 + wob, 1.0 - w + 0.04 + wob, b));
    }

    // Türe özgü ayrıntılar.
    match (sp.id, tile) {
        (SpeciesId::BlueTang, TILE_CAUDAL) => {
            // Sarı kuyruğun üst ve alt kenarı siyah.
            let m = smoothstep(0.26, 0.36, (a - 0.5).abs());
            s.tint(hex(0x06060f), m);
        }
        (SpeciesId::Shark, TILE_DORSAL) => {
            // Siyah ucun altında soluk bant.
            s.tint(hex(0xcfcabf), blob(a, b, 0.3, 0.6, 0.9, 0.09) * 0.6);
        }
        (SpeciesId::Bonito, TILE_FINLET) => {
            // Yüzgeççikler: testere dişi gibi küçük üçgenler.
            let t = (a * 8.0).fract();
            let tooth = 0.12 + 0.88 * (1.0 - (2.0 * t - 1.0).abs().powf(0.8));
            s.alpha = 1.0 - smoothstep(tooth - 0.12, tooth, b);
        }
        (SpeciesId::Whale, TILE_PECTORAL) => {
            // Uzun yüzgeç beyazdır; ön kenarı ve kökü düzensiz koyu lekelidir.
            let m = fbm2(a * 2.2, b * 3.0, 4, seed + 77);
            let lead = smoothstep(0.34, 0.0, a) * 0.5 + smoothstep(0.3, 0.0, b) * 0.45;
            s.tint(hex(0x2a2e34), smoothstep(0.42, 0.62, m * 0.7 + lead) * 0.9);
            s.height = (m - 0.5) * 0.3;
        }
        (SpeciesId::Clown, TILE_DORSAL) => {
            // Gövdedeki beyaz bantlar sırt yüzgecine de çıkar.
            let w = blob(a, b, 0.5, 0.2, 0.07, 0.75);
            s.tint(hex(0xf6f2ea), w * smoothstep(0.75, 0.6, b));
        }
        _ => {}
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fish::meshgen;

    #[test]
    fn textures_have_expected_size_and_content() {
        let mut sp = species(SpeciesId::Bream);
        sp.tex_size = 128;
        let mesh = meshgen::generate(&sp);
        let t = paint(&sp, mesh.eye_uv);
        assert_eq!(t.albedo.len(), 128 * 128 * 4);
        assert_eq!(t.detail.len(), 128 * 128 * 4);
        // Gövde opak olmalı; pullar normal haritasında iz bırakmalı.
        let body_alpha_min = (0..64).flat_map(|y| (0..128).map(move |x| (x, y))).map(|(x, y)| t.albedo[(y * 128 + x) * 4 + 3]).min().unwrap();
        assert_eq!(body_alpha_min, 255);
        let varied = t.detail.chunks(4).take(128 * 64).filter(|p| (p[0] as i32 - 128).abs() > 6).count();
        assert!(varied > 200, "normal haritası düz: {}", varied);
        let chain = mip_chain(&t.albedo, 128, true);
        assert_eq!(chain.len(), 8);
        assert_eq!(chain.last().unwrap().len(), 4);
    }

    #[test]
    fn scales_overlap_like_shingles() {
        let sp = species(SpeciesId::Bream);
        // Geriye doğru gidildikçe yükseklik artıp bir sonraki pula geçerken aniden düşmeli
        // (testere dişi). Örnekleme çizgisi (v = 0.5) iki pul sırasının tam arasından geçer;
        // orada her yarım pulda bir geçiş olur ve düşüş yaklaşık 0.25'tir.
        let mut drops = 0;
        let mut prev = scales(&sp, 0.5, 0.5).map(|h| h.height).unwrap_or(0.0);
        for i in 1..400 {
            let u = 0.5 + i as f32 * 0.0005;
            let h = scales(&sp, u, 0.5).map(|h| h.height).unwrap_or(0.0);
            if prev - h > 0.15 {
                drops += 1;
            }
            prev = h;
        }
        assert!(drops >= 8, "pul kenarı bulunamadı: {}", drops);
    }
}
