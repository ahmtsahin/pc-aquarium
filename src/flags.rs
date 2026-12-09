//! Bayrak atlası: baloncukların içinde ve bilgi kartlarında görünen ülke bayrakları.
//!
//! Bayraklar resim dosyası olarak gelmez; burada, kodla çizilir. Her biri kare bir hücreye
//! (daire içinde gösterilmek üzere) sığacak biçimde sadeleştirilmiştir. Listede olmayan
//! ülkeler için iki harfli kodu taşıyan bir hücre üretilir.

use crate::gfx::renderer::{FLAG_ATLAS, FLAG_CELL};
use crate::sys::{cc, cc_str, CC_LAN};
use crate::util::{hash_u32, PI, TAU};
use std::collections::HashMap;

const W: u32 = 0xFFFFFF;
const K: u32 = 0x000000;

/// Çizimi hazır ülkeler; sıraları atlastaki hücre numaralarıdır.
pub const KNOWN: &[&str] = &[
    "US", "TR", "DE", "NL", "GB", "FR", "IE", "SG", "JP", "RU", "CN", "KR", "IN", "BR", "CA", "AU", "IT", "ES", "SE", "CH", "PL", "FI", "NO", "DK", "BE", "AT", "UA", "CZ", "RO", "BG", "GR", "HU", "PT", "LU", "IL", "AE", "SA", "EG", "ZA", "MX",
    "AR", "CL", "CO", "PE", "ID", "MY", "TH", "VN", "PH", "HK", "TW", "NZ", "EE", "LV", "LT", "IS", "AZ", "GE", "AM", "KZ", "IR", "IQ", "PK", "BD", "NG", "KE", "MA", "RS", "HR", "SK", "SI", "CY", "BY", "QA",
];

// --- Biçim yardımcıları (u sağa, v aşağı; 0..1) --------------------------------------

fn hs(v: f32, c: &[u32]) -> u32 {
    c[((v * c.len() as f32) as usize).min(c.len() - 1)]
}

fn hw(v: f32, parts: &[(f32, u32)]) -> u32 {
    let total: f32 = parts.iter().map(|p| p.0).sum();
    let mut acc = 0.0;
    for (w, c) in parts {
        acc += w / total;
        if v < acc {
            return *c;
        }
    }
    parts[parts.len() - 1].1
}

fn disk(u: f32, v: f32, cx: f32, cy: f32, r: f32) -> bool {
    (u - cx) * (u - cx) + (v - cy) * (v - cy) < r * r
}

fn rect(u: f32, v: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> bool {
    u >= x0 && u < x1 && v >= y0 && v < y1
}

/// `n` köşeli yıldız; `inner` iç köşelerin dış yarıçapa oranı, `rot` derece (0 = bir uç yukarı).
#[allow(clippy::too_many_arguments)]
fn star(u: f32, v: f32, cx: f32, cy: f32, r: f32, n: u32, inner: f32, rot: f32) -> bool {
    let (dx, dy) = (u - cx, v - cy);
    let d = (dx * dx + dy * dy).sqrt();
    if d > r {
        return false;
    }
    let sector = TAU / n as f32;
    let mut t = (dx.atan2(-dy) - rot.to_radians()).rem_euclid(sector);
    if t > sector * 0.5 {
        t = sector - t;
    }
    let alpha = PI / n as f32;
    let rho = inner * r;
    d <= r * rho * alpha.sin() / (rho * (alpha - t).sin() + r * t.sin())
}

fn star5(u: f32, v: f32, cx: f32, cy: f32, r: f32, rot: f32) -> bool {
    star(u, v, cx, cy, r, 5, 0.382, rot)
}

/// Eşkenar üçgen; `r` çevrel çemberin yarıçapı, `rot` = 0 iken bir köşe yukarı bakar.
fn tri(u: f32, v: f32, cx: f32, cy: f32, r: f32, rot: f32) -> bool {
    let (dx, dy) = (u - cx, v - cy);
    let d = (dx * dx + dy * dy).sqrt();
    let a = (dx.atan2(-dy) - rot.to_radians()).rem_euclid(TAU / 3.0) - TAU / 6.0;
    d * a.cos() <= r * 0.5
}

/// Göndere bitişik üçgen (ucu `depth` kadar içeride).
fn tri_hoist(u: f32, v: f32, depth: f32) -> bool {
    u < depth * (1.0 - (2.0 * v - 1.0).abs())
}

fn seg_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (abx, aby) = (bx - ax, by - ay);
    let t = (((px - ax) * abx + (py - ay) * aby) / (abx * abx + aby * aby)).clamp(0.0, 1.0);
    let (dx, dy) = (px - (ax + abx * t), py - (ay + aby * t));
    (dx * dx + dy * dy).sqrt()
}

/// İskandinav haçı: göndere doğru kaymış haç.
fn nordic(u: f32, v: f32, bg: u32, cross: u32, inner: Option<u32>, w_out: f32, w_in: f32) -> u32 {
    let d = (u - 0.4).abs().min((v - 0.5).abs());
    match inner {
        Some(c) if d < w_in => c,
        _ if d < w_out => cross,
        _ => bg,
    }
}

/// Birleşik Krallık bayrağı (x, y: 0..1).
fn union_jack(x: f32, y: f32) -> u32 {
    let (blue, red) = (0x012169, 0xC8102E);
    let (dx, dy) = ((x - 0.5).abs(), (y - 0.5).abs());
    if dx < 0.085 || dy < 0.085 {
        return red;
    }
    if dx < 0.15 || dy < 0.15 {
        return W;
    }
    let d = ((x - y).abs() * 0.7071).min((x + y - 1.0).abs() * 0.7071);
    if d < 0.032 {
        red
    } else if d < 0.09 {
        W
    } else {
        blue
    }
}

fn poly(u: f32, v: f32, pts: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let (xi, yi) = pts[i];
        let (xj, yj) = pts[j];
        if (yi > v) != (yj > v) && u < (xj - xi) * (v - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Akçaağaç yaprağı: sağ yarının dış çizgisi (x sağa, y yukarı), sol yarı ayna görüntüsüdür.
const LEAF: [(f32, f32); 14] = [
    (0.0, 1.0),
    (0.14, 0.72),
    (0.30, 0.80),
    (0.24, 0.36),
    (0.50, 0.58),
    (0.56, 0.42),
    (0.86, 0.48),
    (0.76, 0.18),
    (0.92, 0.08),
    (0.52, -0.26),
    (0.58, -0.44),
    (0.07, -0.38),
    (0.07, -0.95),
    (0.0, -0.95),
];

fn maple_leaf(u: f32, v: f32, cx: f32, cy: f32, s: f32) -> bool {
    let x = ((u - cx) / s).abs();
    let y = -(v - cy) / s;
    poly(x, y, &LEAF)
}

/// Kalkan: üstü düz, altı yuvarlak.
fn shield(u: f32, v: f32, cx: f32, top: f32, half_w: f32, height: f32) -> bool {
    let body = height - half_w;
    rect(u, v, cx - half_w, top, cx + half_w, top + body) || (v >= top + body && disk(u, v, cx, top + body, half_w))
}

/// `code` ülkesinin bayrağında (u, v) noktasının rengi (0xRRGGBB, sRGB).
fn paint(code: &str, u: f32, v: f32) -> u32 {
    let (du, dv) = (u - 0.5, v - 0.5);
    let r = (du * du + dv * dv).sqrt();
    match code {
        "US" => {
            if u < 0.52 && v < 0.5 {
                let (fx, fy) = ((u / 0.52 * 4.0).fract() - 0.5, (v / 0.5 * 4.0).fract() - 0.5);
                if star5(fx, fy, 0.0, 0.03, 0.34, 0.0) {
                    W
                } else {
                    0x3C3B6E
                }
            } else {
                hs(v, &[0xB22234, W, 0xB22234, W, 0xB22234, W, 0xB22234])
            }
        }
        "TR" => {
            let crescent = disk(u, v, 0.40, 0.5, 0.25) && !disk(u, v, 0.465, 0.5, 0.2);
            if crescent || star5(u, v, 0.66, 0.5, 0.115, -90.0) {
                W
            } else {
                0xE30A17
            }
        }
        "DE" => hs(v, &[K, 0xDD0000, 0xFFCE00]),
        "NL" => hs(v, &[0xAE1C28, W, 0x21468B]),
        "LU" => hs(v, &[0xED2939, W, 0x00A1DE]),
        "GB" => union_jack(u, v),
        "FR" => hs(u, &[0x0055A4, W, 0xEF4135]),
        "IT" => hs(u, &[0x009246, W, 0xCE2B37]),
        "IE" => hs(u, &[0x169B62, W, 0xFF883E]),
        "BE" => hs(u, &[K, 0xFDDA24, 0xEF3340]),
        "RO" => hs(u, &[0x002B7F, 0xFCD116, 0xCE1126]),
        "PE" => hs(u, &[0xD91023, W, 0xD91023]),
        "NG" => hs(u, &[0x008751, W, 0x008751]),
        "RU" => hs(v, &[W, 0x0039A6, 0xD52B1E]),
        "BG" => hs(v, &[W, 0x00966E, 0xD62612]),
        "HU" => hs(v, &[0xCE2939, W, 0x477050]),
        "AT" => hs(v, &[0xED2939, W, 0xED2939]),
        "EE" => hs(v, &[0x0072CE, K, W]),
        "LT" => hs(v, &[0xFDB913, 0x006A44, 0xC1272D]),
        "AM" => hs(v, &[0xD90012, 0x0033A0, 0xF2A800]),
        "UA" => hs(v, &[0x0057B7, 0xFFD700]),
        "PL" => hs(v, &[W, 0xDC143C]),
        "ID" => hs(v, &[0xE70011, W]),
        "LV" => hw(v, &[(2.0, 0x9E3039), (1.0, W), (2.0, 0x9E3039)]),
        "CO" => hw(v, &[(2.0, 0xFCD116), (1.0, 0x003893), (1.0, 0xCE1126)]),
        "TH" => hw(v, &[(1.0, 0xA51931), (1.0, W), (2.0, 0x2D2A4A), (1.0, W), (1.0, 0xA51931)]),
        "SE" => nordic(u, v, 0x006AA7, 0xFECC02, None, 0.085, 0.0),
        "DK" => nordic(u, v, 0xC8102E, W, None, 0.075, 0.0),
        "FI" => nordic(u, v, W, 0x003580, None, 0.1, 0.0),
        "NO" => nordic(u, v, 0xBA0C2F, W, Some(0x00205B), 0.12, 0.06),
        "IS" => nordic(u, v, 0x02529C, W, Some(0xDC1E35), 0.12, 0.06),
        "CH" => {
            let (ax, ay) = (du.abs(), dv.abs());
            if (ax < 0.085 && ay < 0.27) || (ay < 0.085 && ax < 0.27) {
                W
            } else {
                0xDA291C
            }
        }
        "JP" => {
            if r < 0.27 {
                0xBC002D
            } else {
                W
            }
        }
        "BD" => {
            if disk(u, v, 0.45, 0.5, 0.23) {
                0xF42A41
            } else {
                0x006A4E
            }
        }
        "VN" => {
            if star5(u, v, 0.5, 0.52, 0.24, 0.0) {
                0xFFFF00
            } else {
                0xDA251D
            }
        }
        "CN" => {
            let small = [(0.52, 0.17), (0.60, 0.27), (0.60, 0.41), (0.52, 0.51)];
            if star5(u, v, 0.31, 0.33, 0.165, 0.0) || small.iter().any(|(x, y)| star5(u, v, *x, *y, 0.055, 20.0)) {
                0xFFFF00
            } else {
                0xEE1C25
            }
        }
        "KR" => {
            // Taegeuk ile dört köşedeki üçlü çizgiler, bayrağın köşegenlerine göre döndürülür.
            let rot = |deg: f32| -> (f32, f32) {
                let (s, c) = deg.to_radians().sin_cos();
                (du * c + dv * s, -du * s + dv * c)
            };
            let (x, y) = rot(33.7);
            let rad = 0.205;
            if x * x + y * y < rad * rad {
                let red = if disk(x, y, -rad * 0.5, 0.0, rad * 0.5) {
                    true
                } else if disk(x, y, rad * 0.5, 0.0, rad * 0.5) {
                    false
                } else {
                    y < 0.0
                };
                return if red { 0xCD2E3A } else { 0x0047A0 };
            }
            let bars = |p: (f32, f32)| -> bool {
                let k = p.0.abs() - 0.345;
                p.1.abs() < 0.1 && k.abs() < 0.072 && ((k + 0.072) / 0.048).fract() < 0.62
            };
            if bars(rot(33.7)) || bars(rot(-33.7)) {
                K
            } else {
                W
            }
        }
        "IN" => {
            let navy = 0x000080;
            if (r - 0.115).abs() < 0.014 || r < 0.026 {
                return navy;
            }
            if r < 0.115 {
                let k = TAU / 12.0;
                let a = dv.atan2(du).rem_euclid(k);
                if r * a.min(k - a).sin() < 0.007 {
                    return navy;
                }
            }
            hs(v, &[0xFF9933, W, 0x138808])
        }
        "BR" => {
            if r < 0.2 {
                let d = ((u - 0.42).powi(2) + (v - 0.95).powi(2)).sqrt();
                if (d - 0.47).abs() < 0.022 {
                    W
                } else {
                    0x002776
                }
            } else if du.abs() / 0.43 + dv.abs() / 0.33 < 1.0 {
                0xFFDF00
            } else {
                0x009C3B
            }
        }
        "CA" => {
            if !(0.22..=0.78).contains(&u) || maple_leaf(u, v, 0.5, 0.51, 0.27) {
                0xD80621
            } else {
                W
            }
        }
        "AU" => {
            if u < 0.5 && v < 0.5 {
                return union_jack(u * 2.0, v * 2.0);
            }
            let stars = [(0.75, 0.2, 0.05), (0.63, 0.45, 0.05), (0.87, 0.4, 0.05), (0.75, 0.8, 0.055), (0.25, 0.74, 0.115)];
            if stars.iter().any(|(x, y, s)| star(u, v, *x, *y, *s, 7, 0.45, 0.0)) || star5(u, v, 0.81, 0.58, 0.028, 0.0) {
                W
            } else {
                0x00008B
            }
        }
        "NZ" => {
            if u < 0.5 && v < 0.5 {
                return union_jack(u * 2.0, v * 2.0);
            }
            let stars = [(0.75, 0.24), (0.64, 0.47), (0.86, 0.44), (0.75, 0.76)];
            if stars.iter().any(|(x, y)| star5(u, v, *x, *y, 0.045, 0.0)) {
                0xCC142B
            } else if stars.iter().any(|(x, y)| star5(u, v, *x, *y, 0.075, 0.0)) {
                W
            } else {
                0x00247D
            }
        }
        "ES" => {
            if rect(u, v, 0.28, 0.4, 0.4, 0.6) {
                0xAD1519
            } else if rect(u, v, 0.29, 0.345, 0.39, 0.4) {
                0xAD8A00
            } else {
                hw(v, &[(1.0, 0xAA151B), (2.0, 0xF1BF00), (1.0, 0xAA151B)])
            }
        }
        "PT" => {
            if disk(u, v, 0.4, 0.5, 0.175) {
                if shield(u, v, 0.4, 0.4, 0.06, 0.17) {
                    W
                } else if shield(u, v, 0.4, 0.375, 0.085, 0.22) {
                    0xDA291C
                } else {
                    0xFFE900
                }
            } else if u < 0.4 {
                0x046A38
            } else {
                0xDA291C
            }
        }
        "GR" => {
            let blue = 0x0D5EAF;
            if u < 0.444 && v < 0.444 {
                if (u - 0.222).abs() < 0.045 || (v - 0.222).abs() < 0.045 {
                    W
                } else {
                    blue
                }
            } else {
                hs(v, &[blue, W, blue, W, blue, W, blue, W, blue])
            }
        }
        "CZ" => {
            if tri_hoist(u, v, 0.5) {
                0x11457E
            } else if v < 0.5 {
                W
            } else {
                0xD7141A
            }
        }
        "PH" => {
            if tri_hoist(u, v, 0.52) {
                if disk(u, v, 0.19, 0.5, 0.07) || star(u, v, 0.19, 0.5, 0.11, 8, 0.55, 0.0) {
                    0xFCD116
                } else {
                    W
                }
            } else if v < 0.5 {
                0x0038A8
            } else {
                0xCE1126
            }
        }
        "IL" => {
            let blue = 0x0038B8;
            if (v > 0.13 && v < 0.25) || (v > 0.75 && v < 0.87) {
                return blue;
            }
            let up = tri(u, v, 0.5, 0.5, 0.2, 0.0) && !tri(u, v, 0.5, 0.5, 0.14, 0.0);
            let down = tri(u, v, 0.5, 0.5, 0.2, 180.0) && !tri(u, v, 0.5, 0.5, 0.14, 180.0);
            if up || down {
                blue
            } else {
                W
            }
        }
        "AE" => {
            if u < 0.27 {
                0xFF0000
            } else {
                hs(v, &[0x00732F, W, K])
            }
        }
        "SA" => {
            let sword = rect(u, v, 0.27, 0.655, 0.73, 0.688) || rect(u, v, 0.27, 0.625, 0.305, 0.72);
            let wave = |y0: f32, amp: f32, f: f32, th: f32| (v - (y0 + amp * (u * f).sin())).abs() < th && u > 0.25 && u < 0.75;
            if sword || wave(0.36, 0.03, 38.0, 0.022) || wave(0.48, 0.035, 31.0, 0.026) {
                W
            } else {
                0x006C35
            }
        }
        "EG" => {
            if r < 0.055 || rect(u, v, 0.42, 0.47, 0.58, 0.53) {
                0xC09300
            } else {
                hs(v, &[0xCE1126, W, K])
            }
        }
        "IR" => {
            if (r - 0.065).abs() < 0.016 || (du.abs() < 0.012 && dv.abs() < 0.085) {
                0xDA0000
            } else {
                hs(v, &[0x239F40, W, 0xDA0000])
            }
        }
        "IQ" => {
            if (dv - 0.03 * (u * 45.0).sin()).abs() < 0.03 && u > 0.3 && u < 0.7 {
                0x007A3D
            } else {
                hs(v, &[0xCE1126, W, K])
            }
        }
        "ZA" => {
            let jx = 0.42;
            let d_h = if u > jx { dv.abs() } else { ((u - jx).powi(2) + dv * dv).sqrt() };
            let d = d_h.min(seg_dist(u, v, jx, 0.5, -jx, -0.5)).min(seg_dist(u, v, jx, 0.5, -jx, 1.5));
            let hoist = tri_hoist(u, v, jx);
            if d < 0.085 {
                0x007749
            } else if d < 0.14 {
                if hoist {
                    0xFFB81C
                } else {
                    W
                }
            } else if hoist {
                K
            } else if v < 0.5 {
                0xE03C31
            } else {
                0x001489
            }
        }
        "MX" => {
            if r < 0.085 {
                0x8C6239
            } else if (r - 0.12).abs() < 0.015 && dv > 0.03 {
                0x3F7F3A
            } else {
                hs(u, &[0x006847, W, 0xCE1126])
            }
        }
        "AR" => {
            if r < 0.075 || star(u, v, 0.5, 0.5, 0.125, 16, 0.6, 0.0) {
                0xF6B40E
            } else {
                hs(v, &[0x74ACDF, W, 0x74ACDF])
            }
        }
        "CL" => {
            if v >= 0.5 {
                0xD52B1E
            } else if u < 0.42 {
                if star5(u, v, 0.21, 0.26, 0.125, 0.0) {
                    W
                } else {
                    0x0039A6
                }
            } else {
                W
            }
        }
        "MY" => {
            if u < 0.5 && v < 0.5 {
                let crescent = disk(u, v, 0.22, 0.25, 0.15) && !disk(u, v, 0.265, 0.25, 0.125);
                if crescent || star(u, v, 0.33, 0.25, 0.085, 14, 0.5, 0.0) {
                    0xFFCC00
                } else {
                    0x010066
                }
            } else {
                hs(v, &[0xCC0001, W, 0xCC0001, W, 0xCC0001, W, 0xCC0001, W])
            }
        }
        "SG" => {
            if v >= 0.5 {
                return W;
            }
            if disk(u, v, 0.32, 0.27, 0.13) && !disk(u, v, 0.37, 0.27, 0.115) {
                return W;
            }
            for k in 0..5 {
                let a = (k as f32 * 72.0 - 90.0).to_radians();
                if star5(u, v, 0.46 + 0.075 * a.cos(), 0.27 + 0.075 * a.sin(), 0.03, 0.0) {
                    return W;
                }
            }
            0xED2939
        }
        "HK" => {
            for k in 0..5 {
                let a = (k as f32 * 72.0 - 90.0).to_radians();
                let (ca, sa) = (a.cos(), a.sin());
                let (px, py) = (du - 0.14 * ca, dv - 0.14 * sa);
                let (x, y) = (px * ca + py * sa, -px * sa + py * ca);
                if (x / 0.125).powi(2) + (y / 0.06).powi(2) < 1.0 {
                    return W;
                }
            }
            0xDE2910
        }
        "TW" => {
            if u < 0.5 && v < 0.5 {
                if disk(u, v, 0.25, 0.25, 0.075) || (star(u, v, 0.25, 0.25, 0.15, 12, 0.62, 0.0) && !disk(u, v, 0.25, 0.25, 0.09)) {
                    W
                } else {
                    0x000095
                }
            } else {
                0xFE0000
            }
        }
        "AZ" => {
            if v > 0.333 && v < 0.667 {
                let crescent = disk(u, v, 0.45, 0.5, 0.115) && !disk(u, v, 0.48, 0.5, 0.095);
                if crescent || star(u, v, 0.585, 0.5, 0.06, 8, 0.5, 0.0) {
                    return W;
                }
            }
            hs(v, &[0x00B5E2, 0xEF3340, 0x509E2F])
        }
        "GE" => {
            let (ax, ay) = (du.abs(), dv.abs());
            let (qx, qy) = ((ax - 0.26).abs(), (ay - 0.26).abs());
            if ax < 0.07 || ay < 0.07 || (qx < 0.025 && qy < 0.08) || (qy < 0.025 && qx < 0.08) {
                0xFF0000
            } else {
                W
            }
        }
        "KZ" => {
            let sun = disk(u, v, 0.5, 0.42, 0.105) || star(u, v, 0.5, 0.42, 0.17, 24, 0.75, 0.0);
            let eagle = (du / 0.21).powi(2) + ((v - 0.64) / 0.035).powi(2) < 1.0;
            if sun || eagle {
                0xFEC50C
            } else {
                0x00AFCA
            }
        }
        "PK" => {
            if u < 0.25 {
                return W;
            }
            let crescent = disk(u, v, 0.6, 0.52, 0.2) && !disk(u, v, 0.655, 0.47, 0.17);
            if crescent || star5(u, v, 0.7, 0.42, 0.065, 30.0) {
                W
            } else {
                0x01411C
            }
        }
        "KE" => {
            if (du / 0.09).powi(2) + (dv / 0.22).powi(2) < 1.0 {
                return if du.abs() < 0.016 {
                    W
                } else if du.abs() > 0.055 {
                    K
                } else {
                    0xBB0000
                };
            }
            hw(v, &[(6.0, K), (1.0, W), (6.0, 0xBB0000), (1.0, W), (6.0, 0x006600)])
        }
        "MA" => {
            if star5(u, v, 0.5, 0.52, 0.21, 0.0) && !star5(u, v, 0.5, 0.52, 0.135, 0.0) {
                0x006233
            } else {
                0xC1272D
            }
        }
        "RS" => {
            if rect(u, v, 0.31, 0.235, 0.41, 0.315) {
                0xEDB92E
            } else if shield(u, v, 0.36, 0.33, 0.09, 0.3) {
                if disk(u, v, 0.36, 0.46, 0.055) || rect(u, v, 0.29, 0.43, 0.43, 0.47) {
                    W
                } else {
                    0xC6363C
                }
            } else {
                hs(v, &[0xC6363C, 0x0C4076, W])
            }
        }
        "HR" => {
            if rect(u, v, 0.34, 0.3, 0.66, 0.66) {
                let (cx, cy) = (((u - 0.34) / 0.064) as i32, ((v - 0.3) / 0.072) as i32);
                if (cx + cy) % 2 == 0 {
                    0xFF0000
                } else {
                    W
                }
            } else if rect(u, v, 0.34, 0.2, 0.66, 0.3) {
                0x0093DD
            } else {
                hs(v, &[0xFF0000, W, 0x171796])
            }
        }
        "SK" => {
            if shield(u, v, 0.38, 0.3, 0.115, 0.4) {
                let cross = (u - 0.38).abs() < 0.02 && v > 0.35 && v < 0.6;
                let bars = ((v - 0.43).abs() < 0.018 && (u - 0.38).abs() < 0.055) || ((v - 0.5).abs() < 0.018 && (u - 0.38).abs() < 0.075);
                if cross || bars {
                    W
                } else if v > 0.6 {
                    0x0B4EA2
                } else {
                    0xEE1C25
                }
            } else if shield(u, v, 0.38, 0.28, 0.135, 0.445) {
                W
            } else {
                hs(v, &[W, 0x0B4EA2, 0xEE1C25])
            }
        }
        "SI" => {
            if shield(u, v, 0.3, 0.19, 0.085, 0.24) {
                if v > 0.27 + 0.9 * (u - 0.3).abs() {
                    W
                } else {
                    0x005DA4
                }
            } else if shield(u, v, 0.3, 0.175, 0.1, 0.27) {
                0xED1C24
            } else {
                hs(v, &[W, 0x005DA4, 0xED1C24])
            }
        }
        "CY" => {
            let (s, c) = (-12.0f32).to_radians().sin_cos();
            let (x, y) = (du * c + (v - 0.42) * s, -du * s + (v - 0.42) * c);
            if (x / 0.25).powi(2) + (y / 0.085).powi(2) < 1.0 {
                0xD57800
            } else if (((u - 0.5).powi(2) + (v - 0.48).powi(2)).sqrt() - 0.2).abs() < 0.02 && v > 0.6 {
                0x4E5B31
            } else {
                W
            }
        }
        "BY" => {
            if u < 0.14 {
                let (a, b) = ((u / 0.14 * 2.0).fract(), (v * 9.0).fract());
                if (a - 0.5).abs() + (b - 0.5).abs() < 0.36 {
                    0xCF101A
                } else {
                    W
                }
            } else if v < 0.667 {
                0xCF101A
            } else {
                0x007C30
            }
        }
        "QA" => {
            if u < 0.27 + 0.09 * ((v * 9.0).fract() - 0.5).abs() * 2.0 {
                W
            } else {
                0x8A1538
            }
        }
        _ => 0x808080,
    }
}

fn hsv(h: f32, s: f32, v: f32) -> [u8; 3] {
    let k = |n: f32| {
        let t = (n + h * 6.0).rem_euclid(6.0);
        v - v * s * t.min(4.0 - t).clamp(0.0, 1.0)
    };
    [(k(5.0) * 255.0) as u8, (k(3.0) * 255.0) as u8, (k(1.0) * 255.0) as u8]
}

/// Yazılı hücrelerde kullanılan, önceden çizilmiş harf.
struct Letter {
    ch: char,
    px: u8,
    xmin: i32,
    ymin: i32,
    width: usize,
    height: usize,
    advance: f32,
    bitmap: Vec<u8>,
}

/// İki harfli ülke kodlarının ve üç harfli yazıların ("LAN") harf boyu (piksel).
const LETTER_PX: [u8; 2] = [27, 21];

/// Yazılı hücrelerde geçebilecek harfleri (A-Z ve ?) baştan çizer. Yazı tipi yalnızca burada,
/// açılışta yüklenir ve hemen bırakılır. Eskiden yeni bir ülke koduyla karşılaşılınca yüklenirdi;
/// diskten yazı tipi okumak o kareyi 30 ms geciktirir, balıklar bir an takılırdı.
fn draw_letters() -> Vec<Letter> {
    let Some(font) = crate::gfx::ui::load_font(&["seguisb.ttf", "segoeuib.ttf", "arialbd.ttf", "tahomabd.ttf", "segoeui.ttf", "arial.ttf"]) else { return Vec::new() };
    let mut letters = Vec::new();
    for px in LETTER_PX {
        for ch in ('A'..='Z').chain(['?']) {
            let (m, bitmap) = font.rasterize(ch, px as f32);
            letters.push(Letter { ch, px, xmin: m.xmin, ymin: m.ymin, width: m.width, height: m.height, advance: m.advance_width, bitmap });
        }
    }
    letters
}

pub struct FlagAtlas {
    /// FLAG_ATLAS × FLAG_ATLAS, RGBA (sRGB).
    pub pixels: Vec<u8>,
    cells: HashMap<u16, u32>,
    next: u32,
    /// Sonradan üretilip ekran kartına yollanmayı bekleyen hücreler.
    pub pending: Vec<(u32, Vec<u8>)>,
    letters: Vec<Letter>,
}

impl Default for FlagAtlas {
    fn default() -> Self {
        Self::new()
    }
}

impl FlagAtlas {
    pub fn new() -> FlagAtlas {
        let n = FLAG_CELL as usize;
        let mut atlas = FlagAtlas {
            pixels: vec![0u8; (FLAG_ATLAS * FLAG_ATLAS * 4) as usize],
            cells: HashMap::new(),
            next: 0,
            pending: Vec::new(),
            letters: draw_letters(),
        };
        // Her piksel 3×3 alt örnekle çizilir: kenarlar yumuşak olur.
        const SS: usize = 3;
        for code in KNOWN {
            let mut cell = vec![0u8; n * n * 4];
            for y in 0..n {
                for x in 0..n {
                    let mut acc = [0u32; 3];
                    for sy in 0..SS {
                        for sx in 0..SS {
                            let u = (x as f32 + (sx as f32 + 0.5) / SS as f32) / n as f32;
                            let v = (y as f32 + (sy as f32 + 0.5) / SS as f32) / n as f32;
                            let c = paint(code, u, v);
                            acc[0] += (c >> 16) & 255;
                            acc[1] += (c >> 8) & 255;
                            acc[2] += c & 255;
                        }
                    }
                    let k = (SS * SS) as u32;
                    let i = (y * n + x) * 4;
                    cell[i] = (acc[0] / k) as u8;
                    cell[i + 1] = (acc[1] / k) as u8;
                    cell[i + 2] = (acc[2] / k) as u8;
                    cell[i + 3] = 255;
                }
            }
            let index = atlas.next;
            atlas.next += 1;
            atlas.cells.insert(cc(code), index);
            atlas.blit(index, &cell);
        }
        atlas.pending.clear();
        atlas
    }

    fn blit(&mut self, cell: u32, rgba: &[u8]) {
        let n = FLAG_CELL as usize;
        let cols = (FLAG_ATLAS / FLAG_CELL) as usize;
        let (cx, cy) = (cell as usize % cols, cell as usize / cols);
        for y in 0..n {
            let dst = ((cy * n + y) * FLAG_ATLAS as usize + cx * n) * 4;
            self.pixels[dst..dst + n * 4].copy_from_slice(&rgba[y * n * 4..(y + 1) * n * 4]);
        }
        self.pending.push((cell, rgba.to_vec()));
    }

    /// Yazılı hücre: düz zemin üstünde kısa bir metin (ülke kodu, "LAN", "?").
    fn text_cell(&self, text: &str, bg: [u8; 3]) -> Vec<u8> {
        let n = FLAG_CELL as usize;
        let mut cell = vec![0u8; n * n * 4];
        for (i, p) in cell.chunks_exact_mut(4).enumerate() {
            // Üstten alta hafif bir geçiş, düz renkten daha az yapay durur.
            let t = 1.12 - 0.26 * (i / n) as f32 / n as f32;
            p[0] = (bg[0] as f32 * t).min(255.0) as u8;
            p[1] = (bg[1] as f32 * t).min(255.0) as u8;
            p[2] = (bg[2] as f32 * t).min(255.0) as u8;
            p[3] = 255;
        }
        // Harfler açılışta çizilmiştir; burada diske dokunulmaz.
        let px = if text.chars().count() >= 3 { LETTER_PX[1] } else { LETTER_PX[0] };
        let glyphs: Vec<&Letter> = text.chars().filter_map(|ch| self.letters.iter().find(|l| l.px == px && l.ch == ch.to_ascii_uppercase())).collect();
        let width: f32 = glyphs.iter().map(|g| g.advance).sum();
        let mut pen = (n as f32 - width) * 0.5;
        let baseline = n as f32 * 0.5 + px as f32 * 0.36;
        for m in &glyphs {
            let x0 = (pen + m.xmin as f32).round() as i32;
            let y0 = (baseline - m.ymin as f32 - m.height as f32).round() as i32;
            for gy in 0..m.height {
                for gx in 0..m.width {
                    let (x, y) = (x0 + gx as i32, y0 + gy as i32);
                    if x < 0 || y < 0 || x >= n as i32 || y >= n as i32 {
                        continue;
                    }
                    let a = m.bitmap[gy * m.width + gx] as u32;
                    let i = (y as usize * n + x as usize) * 4;
                    for c in 0..3 {
                        cell[i + c] = ((cell[i + c] as u32 * (255 - a) + 255 * a) / 255) as u8;
                    }
                }
            }
            pen += m.advance;
        }
        cell
    }

    /// Ülke kodunun hücresi; ilk kez görülen kodlar için o anda üretilir.
    pub fn cell(&mut self, code: u16) -> u32 {
        if let Some(c) = self.cells.get(&code) {
            return *c;
        }
        let max = (FLAG_ATLAS / FLAG_CELL) * (FLAG_ATLAS / FLAG_CELL);
        if self.next >= max {
            return self.cells.get(&0).copied().unwrap_or(0);
        }
        let rgba = if code == CC_LAN {
            self.text_cell("LAN", [18, 92, 108])
        } else if code == 0 {
            self.text_cell("?", [84, 92, 104])
        } else {
            let h = (hash_u32((code as u32).wrapping_mul(2654435761)) % 360) as f32 / 360.0;
            self.text_cell(&cc_str(code), hsv(h, 0.55, 0.5))
        };
        let index = self.next;
        self.next += 1;
        self.cells.insert(code, index);
        self.blit(index, &rgba);
        index
    }

    /// Hücrenin atlastaki dikdörtgeni: [u0, v0, u1, v1].
    pub fn uv(cell: u32) -> [f32; 4] {
        let cols = FLAG_ATLAS / FLAG_CELL;
        let k = 1.0 / cols as f32;
        let (cx, cy) = ((cell % cols) as f32, (cell / cols) as f32);
        [cx * k, cy * k, (cx + 1.0) * k, (cy + 1.0) * k]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_known_flag_is_drawn() {
        // Tanınmayan kod gri döner; listedeki her ülkenin gerçekten bir çizimi olmalı.
        for code in KNOWN {
            let mut distinct = std::collections::HashSet::new();
            for i in 0..24 {
                for j in 0..24 {
                    distinct.insert(paint(code, (i as f32 + 0.5) / 24.0, (j as f32 + 0.5) / 24.0));
                }
            }
            assert!(!(distinct.len() == 1 && distinct.contains(&0x808080)), "{code} çizilmemiş");
            assert!(distinct.len() >= 2, "{code} tek renk");
        }
    }

    #[test]
    fn unknown_codes_get_their_own_cell() {
        let mut atlas = FlagAtlas::new();
        let known = atlas.cell(cc("TR"));
        assert_eq!(known, 1);
        let a = atlas.cell(cc("XQ"));
        let b = atlas.cell(cc("XQ"));
        let c = atlas.cell(CC_LAN);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a as usize >= KNOWN.len());
        assert_eq!(atlas.pending.len(), 2);
    }

    #[test]
    fn text_cells_carry_their_letters_without_loading_a_font() {
        let mut atlas = FlagAtlas::new();
        if atlas.letters.is_empty() {
            // Sistemde yazı tipi yoksa hücreler yazısız kalır; sınanacak bir şey yok.
            return;
        }
        // Harfler açılışta çizildi: iki boyda A-Z ve soru işareti.
        assert_eq!(atlas.letters.len(), 2 * 27);
        let bright = |rgba: &[u8]| rgba.chunks_exact(4).filter(|p| p[0] > 235 && p[1] > 235 && p[2] > 235).count();
        for code in [cc("XQ"), CC_LAN, 0] {
            atlas.cell(code);
            let (_, rgba) = atlas.pending.last().expect("yeni hücre üretilmedi");
            assert!(bright(rgba) > 40, "{} hücresinde yazı yok ({} açık piksel)", cc_str(code), bright(rgba));
        }
    }
}
