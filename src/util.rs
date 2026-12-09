//! Küçük yardımcılar: rastgele sayı, gürültü, eğriler, renk dönüşümleri.
#![allow(dead_code)]

use glam::Vec3;

pub const PI: f32 = std::f32::consts::PI;
pub const TAU: f32 = std::f32::consts::TAU;

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
pub fn saturate(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

/// Hermite yumuşak geçiş. `e0 > e1` verilirse azalan bir eğri olur.
#[inline]
pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = saturate((x - e0) / (e1 - e0));
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

#[inline]
pub fn mul3(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// Üstel yumuşatma katsayısı: `rate` 1/sn, kare hızından bağımsız.
#[inline]
pub fn damp(rate: f32, dt: f32) -> f32 {
    1.0 - (-rate * dt).exp()
}

/// Açıyı (-π, π] aralığına sarar.
#[inline]
pub fn wrap_angle(a: f32) -> f32 {
    let mut x = (a + PI) % TAU;
    if x < 0.0 {
        x += TAU;
    }
    x - PI
}

// ---------------------------------------------------------------------------
// Renk
// ---------------------------------------------------------------------------

#[inline]
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
pub fn linear_to_srgb(c: f32) -> f32 {
    let c = saturate(c);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// 0xRRGGBB sRGB rengini doğrusal uzaya çevirir.
pub fn hex(rgb: u32) -> [f32; 3] {
    let r = ((rgb >> 16) & 255) as f32 / 255.0;
    let g = ((rgb >> 8) & 255) as f32 / 255.0;
    let b = (rgb & 255) as f32 / 255.0;
    [srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b)]
}

#[inline]
pub fn to_u8(x: f32) -> u8 {
    (saturate(x) * 255.0 + 0.5) as u8
}

// ---------------------------------------------------------------------------
// Rastgele sayı (splitmix64)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut r = Rng(seed ^ 0x9E37_79B9_7F4A_7C15);
        r.next_u64();
        r
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// [0, 1)
    pub fn f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f32()
    }

    /// [-1, 1)
    pub fn sym(&mut self) -> f32 {
        self.f32() * 2.0 - 1.0
    }

    pub fn chance(&mut self, p: f32) -> bool {
        self.f32() < p
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n.max(1) as u64) as usize
    }

    /// Birim küre içinde rastgele nokta.
    pub fn in_sphere(&mut self) -> Vec3 {
        loop {
            let v = Vec3::new(self.sym(), self.sym(), self.sym());
            if v.length_squared() <= 1.0 {
                return v;
            }
        }
    }
}

/// FNV-1a: aynı ad her zaman aynı sayıyı verir (balığın kimliği buna bağlı).
pub fn hash_str(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

#[inline]
pub fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

/// Tam sayı ızgara noktası için [0,1) karma değeri.
#[inline]
pub fn hash2(x: i32, y: i32, seed: u32) -> f32 {
    let h = hash_u32(
        (x as u32).wrapping_mul(0x9E37_79B1)
            ^ hash_u32((y as u32).wrapping_mul(0x85EB_CA6B) ^ seed.wrapping_mul(0xC2B2_AE35)),
    );
    (h >> 8) as f32 / 16_777_216.0
}

#[inline]
pub fn hash3(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let h = hash_u32(
        (x as u32).wrapping_mul(0x9E37_79B1)
            ^ hash_u32(
                (y as u32).wrapping_mul(0x85EB_CA6B)
                    ^ hash_u32((z as u32).wrapping_mul(0x27D4_EB2F) ^ seed.wrapping_mul(0xC2B2_AE35)),
            ),
    );
    (h >> 8) as f32 / 16_777_216.0
}

// ---------------------------------------------------------------------------
// Değer gürültüsü
// ---------------------------------------------------------------------------

#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// 2B değer gürültüsü, [0,1].
pub fn vnoise2(x: f32, y: f32, seed: u32) -> f32 {
    let xi = x.floor();
    let yi = y.floor();
    let fx = fade(x - xi);
    let fy = fade(y - yi);
    let (xi, yi) = (xi as i32, yi as i32);
    let a = hash2(xi, yi, seed);
    let b = hash2(xi + 1, yi, seed);
    let c = hash2(xi, yi + 1, seed);
    let d = hash2(xi + 1, yi + 1, seed);
    lerp(lerp(a, b, fx), lerp(c, d, fx), fy)
}

/// Döşenebilir 2B değer gürültüsü (ızgara `period` ile sarılır).
pub fn vnoise2_tile(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let xi = x.floor();
    let yi = y.floor();
    let fx = fade(x - xi);
    let fy = fade(y - yi);
    let (xi, yi) = (xi as i32, yi as i32);
    let w = |v: i32| v.rem_euclid(period);
    let a = hash2(w(xi), w(yi), seed);
    let b = hash2(w(xi + 1), w(yi), seed);
    let c = hash2(w(xi), w(yi + 1), seed);
    let d = hash2(w(xi + 1), w(yi + 1), seed);
    lerp(lerp(a, b, fx), lerp(c, d, fx), fy)
}

/// Fraktal gürültü, yaklaşık [0,1].
pub fn fbm2(x: f32, y: f32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    let (mut fx, mut fy) = (x, y);
    for o in 0..octaves {
        sum += amp * vnoise2(fx, fy, seed.wrapping_add(o * 131));
        norm += amp;
        amp *= 0.5;
        fx = fx * 2.03 + 17.1;
        fy = fy * 2.03 + 9.7;
    }
    sum / norm
}

pub fn fbm2_tile(x: f32, y: f32, period: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    let mut f = 1;
    for o in 0..octaves {
        sum += amp * vnoise2_tile(x * f as f32, y * f as f32, period * f, seed.wrapping_add(o * 131));
        norm += amp;
        amp *= 0.5;
        f *= 2;
    }
    sum / norm
}

pub fn vnoise3(x: f32, y: f32, z: f32, seed: u32) -> f32 {
    let (xi, yi, zi) = (x.floor(), y.floor(), z.floor());
    let (fx, fy, fz) = (fade(x - xi), fade(y - yi), fade(z - zi));
    let (xi, yi, zi) = (xi as i32, yi as i32, zi as i32);
    let h = |dx: i32, dy: i32, dz: i32| hash3(xi + dx, yi + dy, zi + dz, seed);
    let x00 = lerp(h(0, 0, 0), h(1, 0, 0), fx);
    let x10 = lerp(h(0, 1, 0), h(1, 1, 0), fx);
    let x01 = lerp(h(0, 0, 1), h(1, 0, 1), fx);
    let x11 = lerp(h(0, 1, 1), h(1, 1, 1), fx);
    lerp(lerp(x00, x10, fy), lerp(x01, x11, fy), fz)
}

pub fn fbm3(p: Vec3, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    let mut q = p;
    for o in 0..octaves {
        sum += amp * vnoise3(q.x, q.y, q.z, seed.wrapping_add(o * 131));
        norm += amp;
        amp *= 0.5;
        q = q * 2.03 + Vec3::new(17.1, 9.7, 4.3);
    }
    sum / norm
}

// ---------------------------------------------------------------------------
// Eğri (kontrol noktalarından geçen yumuşak eğri)
// ---------------------------------------------------------------------------

/// Kontrol noktalarından geçen kübik Hermite eğrisi. Balık gövde profilleri ve
/// yüzgeç biçimleri bununla tanımlanır.
#[derive(Clone, Debug)]
pub struct Curve {
    pts: Vec<(f32, f32)>,
}

impl Curve {
    pub fn new(pts: &[(f32, f32)]) -> Self {
        assert!(pts.len() >= 2, "eğri en az iki nokta ister");
        Curve { pts: pts.to_vec() }
    }

    pub fn constant(v: f32) -> Self {
        Curve { pts: vec![(0.0, v), (1.0, v)] }
    }

    fn tangent(&self, i: usize) -> f32 {
        let n = self.pts.len();
        let (a, b) = if i == 0 {
            (0, 1)
        } else if i == n - 1 {
            (n - 2, n - 1)
        } else {
            (i - 1, i + 1)
        };
        let dx = self.pts[b].0 - self.pts[a].0;
        if dx.abs() < 1e-9 {
            0.0
        } else {
            (self.pts[b].1 - self.pts[a].1) / dx
        }
    }

    pub fn eval(&self, x: f32) -> f32 {
        let n = self.pts.len();
        if x <= self.pts[0].0 {
            return self.pts[0].1;
        }
        if x >= self.pts[n - 1].0 {
            return self.pts[n - 1].1;
        }
        let mut i = 0;
        while i + 2 < n && x > self.pts[i + 1].0 {
            i += 1;
        }
        let (x0, y0) = self.pts[i];
        let (x1, y1) = self.pts[i + 1];
        let dx = x1 - x0;
        let t = (x - x0) / dx;
        let (m0, m1) = (self.tangent(i), self.tangent(i + 1));
        let t2 = t * t;
        let t3 = t2 * t;
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = t3 - t2;
        h00 * y0 + h10 * dx * m0 + h01 * y1 + h11 * dx * m1
    }

    pub fn max_value(&self) -> f32 {
        let mut m = f32::MIN;
        for i in 0..=64 {
            let x = lerp(self.pts[0].0, self.pts[self.pts.len() - 1].0, i as f32 / 64.0);
            m = m.max(self.eval(x));
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_passes_through_points() {
        let c = Curve::new(&[(0.0, 0.0), (0.5, 1.0), (1.0, 0.25)]);
        assert!((c.eval(0.0) - 0.0).abs() < 1e-6);
        assert!((c.eval(0.5) - 1.0).abs() < 1e-6);
        assert!((c.eval(1.0) - 0.25).abs() < 1e-6);
        assert!((c.eval(-3.0) - 0.0).abs() < 1e-6);
        assert!((c.eval(9.0) - 0.25).abs() < 1e-6);
    }

    #[test]
    fn noise_is_in_range_and_tiles() {
        for i in 0..200 {
            let x = i as f32 * 0.37;
            let v = vnoise2(x, x * 1.7, 5);
            assert!((0.0..=1.0).contains(&v));
            let a = vnoise2_tile(x, 3.3, 8, 1);
            let b = vnoise2_tile(x + 8.0, 3.3 + 8.0, 8, 1);
            assert!((a - b).abs() < 1e-4);
        }
    }

    #[test]
    fn smoothstep_edges() {
        assert_eq!(smoothstep(0.0, 1.0, -1.0), 0.0);
        assert_eq!(smoothstep(0.0, 1.0, 2.0), 1.0);
        assert!((smoothstep(1.0, 0.0, 0.25) - (1.0 - smoothstep(0.0, 1.0, 0.25))).abs() < 1e-6);
    }
}
