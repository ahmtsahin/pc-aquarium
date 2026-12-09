//! Sahne: su hacminin ölçüleri, kamera, günün saatine göre ışık.

pub mod env;

use crate::gfx::Globals;
use crate::util::*;
use glam::{Mat4, Vec2, Vec3, Vec4};

pub const SURFACE_Y: f32 = 7.0;
pub const FLOOR_Y: f32 = -6.0;
pub const CAM_Z: f32 = 16.0;

pub struct Camera {
    pub pos: Vec3,
    pub target: Vec3,
    pub fov_y: f32,
    pub aspect: f32,
    pub view: Mat4,
    pub view_proj: Mat4,
}

impl Camera {
    /// `t`: saniye; kamera çok yavaş salınır, böylece derinlik hissedilir.
    pub fn new(aspect: f32, t: f64) -> Camera {
        let aspect = aspect.max(0.2);
        let fov_y = 38.0f32.to_radians() * (1.778 / aspect).powf(0.35).clamp(0.75, 1.3);
        // Zaman çift duyarlıklıdır: günlerce açık kalan duvar kâğıdında da salınım pürüzsüz kalır.
        let s = |k: f64, phase: f64| (t * k + phase).sin() as f32;
        let sway = Vec3::new(s(0.043, 0.0) * 0.55, s(0.031, 1.0) * 0.22, s(0.027, std::f64::consts::FRAC_PI_2) * 0.3);
        let pos = Vec3::new(0.0, 0.55, CAM_Z) + sway;
        let target = Vec3::new(s(0.021, 0.0) * 0.4, -0.95, 0.0);
        let view = Mat4::look_at_rh(pos, target, Vec3::Y);
        let proj = Mat4::perspective_rh(fov_y, aspect, 0.3, 220.0);
        Camera { pos, target, fov_y, aspect, view, view_proj: proj * view }
    }

    /// Verilen derinlikte (z) görünen alanın yarı genişliği ve yarı yüksekliği.
    pub fn half_extent(&self, z: f32) -> (f32, f32) {
        let d = (CAM_Z - z).max(1.0);
        let hh = d * (self.fov_y * 0.5).tan();
        (hh * self.aspect, hh)
    }

    pub fn right(&self) -> Vec3 {
        self.view.row(0).truncate()
    }

    pub fn up(&self) -> Vec3 {
        self.view.row(1).truncate()
    }

    /// Dünya noktasını ekran pikseline çevirir; kameranın arkasındaysa None.
    pub fn project(&self, p: Vec3, w: f32, h: f32) -> Option<(Vec2, f32)> {
        let c = self.view_proj * Vec4::new(p.x, p.y, p.z, 1.0);
        if c.w <= 0.01 {
            return None;
        }
        let ndc = c.truncate() / c.w;
        Some((Vec2::new((ndc.x * 0.5 + 0.5) * w, (0.5 - ndc.y * 0.5) * h), c.w))
    }

    /// Ekran pikselinden dünyaya giden ışın (başlangıç, yön).
    pub fn ray(&self, px: f32, py: f32, w: f32, h: f32) -> (Vec3, Vec3) {
        let ndc = Vec2::new(px / w * 2.0 - 1.0, 1.0 - py / h * 2.0);
        let inv = self.view_proj.inverse();
        let far = inv * Vec4::new(ndc.x, ndc.y, 1.0, 1.0);
        let far = far.truncate() / far.w;
        (self.pos, (far - self.pos).normalize())
    }
}

/// Günün saatine ve sistemin yüküne göre suyun görünümü.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub night: f32,
    pub sun_dir: Vec3,
    pub sun_int: f32,
    pub sun_col: Vec3,
    pub amb_up: Vec3,
    pub amb_dn: Vec3,
    pub water_deep: Vec3,
    pub water_mid: Vec3,
    pub water_top: Vec3,
    pub absorb: Vec3,
    pub fog_start: f32,
    pub turbidity: f32,
    pub shaft: f32,
    pub exposure: f32,
    pub glow: f32,
    pub caustic: f32,
}

fn v3(c: [f32; 3]) -> Vec3 {
    Vec3::new(c[0], c[1], c[2])
}

/// `hour`: 0..24 yerel saat. `turbidity`: 0 (berrak) .. 1 (bulanık; bellek doluyken).
pub fn look_for(hour: f32, turbidity: f32) -> Look {
    let h = hour.rem_euclid(24.0);
    let day = smoothstep(5.3, 7.6, h) * (1.0 - smoothstep(17.6, 20.3, h));
    let night = 1.0 - day;
    // Gün doğumu ve batımında ışık sıcak tonlara kayar.
    let golden = (1.0 - ((h - 6.6).abs() / 1.6).min(1.0)).max(1.0 - ((h - 18.9).abs() / 1.7).min(1.0));
    let golden = golden * golden * (3.0 - 2.0 * golden);

    // Güneş gün boyunca bir yandan öbür yana geçer; gece ay sabit durur.
    let a = saturate((h - 6.0) / 13.0) * PI;
    let sun_day = Vec3::new(0.62 * a.cos(), -1.0, -0.2 - 0.1 * a.sin()).normalize();
    let moon = Vec3::new(-0.28, -1.0, -0.16).normalize();
    let sun_dir = sun_day.lerp(moon, night).normalize();

    let day_col = Vec3::new(1.0, 0.95, 0.84).lerp(Vec3::new(1.0, 0.56, 0.26), golden);
    let moon_col = Vec3::new(0.5, 0.68, 1.0);
    let sun_col = day_col.lerp(moon_col, night);
    let sun_int = lerp(2.9 - 0.7 * golden, 0.72, night);

    let t = saturate(turbidity);
    let clear = |day_c: u32, night_c: u32| v3(hex(day_c)).lerp(v3(hex(night_c)), night);
    let mut water_top = clear(0x58c9d8, 0x1b4c86);
    let mut water_mid = clear(0x127fa3, 0x0b2f66);
    let mut water_deep = clear(0x04304f, 0x03112b);
    // Bulanık su yeşile döner ve daha az ışık geçirir.
    let murk = Vec3::new(0.62, 1.0, 0.72);
    water_top = water_top.lerp(water_top * murk, t * 0.8) * (1.0 + 0.25 * golden);
    water_mid = water_mid.lerp(water_mid * murk, t * 0.8);
    water_deep = water_deep.lerp(water_deep * murk, t * 0.8);
    // Gün doğumu ve batımında yüzey sıcak tonlara döner; derinlik mavi kalır.
    water_top = water_top.lerp(Vec3::new(0.96, 0.6, 0.36), golden * 0.5);
    water_mid = water_mid.lerp(water_mid * Vec3::new(1.25, 0.95, 0.9), golden * 0.5);

    let amb_up = (water_top * 0.62 + Vec3::splat(0.01)) * lerp(1.0, 1.15, night);
    let amb_dn = water_deep * 1.25 + water_mid * 0.1;
    let absorb = Vec3::new(0.105, 0.043, 0.031) * (1.0 + 1.5 * t);
    Look {
        night,
        sun_dir,
        sun_int,
        sun_col,
        amb_up,
        amb_dn,
        water_deep,
        water_mid,
        water_top,
        absorb,
        fog_start: lerp(6.0, 3.0, t),
        turbidity: t,
        shaft: lerp(1.0, 0.55, night) * (1.0 + 0.5 * golden),
        exposure: lerp(1.0, 1.4, night),
        glow: smoothstep(0.55, 1.0, night),
        caustic: lerp(1.0, 0.75, night) * (1.0 - 0.4 * t),
    }
}

/// Gölge haritası için güneşin gözünden dik izdüşüm.
pub fn light_view_proj(sun_dir: Vec3) -> Mat4 {
    let center = Vec3::new(0.0, 0.0, -4.0);
    let eye = center - sun_dir * 40.0;
    let view = Mat4::look_at_rh(eye, center, Vec3::Z);
    let proj = Mat4::orthographic_rh(-25.0, 25.0, -21.0, 21.0, 20.0, 62.0);
    proj * view
}

/// `time`: gölgelendiricilerin gördüğü (sarılmış) zaman. `drift`: parçacıkların akıntıyla
/// kat ettiği toplam yol.
pub fn globals(cam: &Camera, look: &Look, time: f32, current: f32, drift: f32, w: u32, h: u32) -> Globals {
    let (wf, hf) = (w.max(1) as f32, h.max(1) as f32);
    let r = cam.right();
    let u = cam.up();
    let v4 = |v: Vec3, w: f32| [v.x, v.y, v.z, w];
    Globals {
        view_proj: cam.view_proj.to_cols_array_2d(),
        inv_view_proj: cam.view_proj.inverse().to_cols_array_2d(),
        light_vp: light_view_proj(look.sun_dir).to_cols_array_2d(),
        cam_pos: v4(cam.pos, time),
        sun_dir: v4(look.sun_dir, look.sun_int),
        sun_col: v4(look.sun_col, look.caustic),
        amb_up: v4(look.amb_up, SURFACE_Y),
        amb_dn: v4(look.amb_dn, FLOOR_Y),
        water_deep: v4(look.water_deep, drift),
        water_mid: v4(look.water_mid, look.fog_start),
        water_top: v4(look.water_top, look.turbidity),
        screen: [wf, hf, 1.0 / wf, 1.0 / hf],
        misc: [look.night, current, look.shaft, look.exposure],
        absorb: v4(look.absorb, look.glow),
        cam_right: v4(r, 0.0),
        cam_up: v4(u, 0.0),
    }
}
