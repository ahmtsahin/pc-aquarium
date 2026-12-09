//! Tür tanımları: gövde profili, yüzgeçler, yüzme biçimi, malzeme ve davranış.
//!
//! Bütün ölçüler "gövde boyu" birimindedir: burun x=+0.5'te, kuyruk sapının sonu x=-0.5'te.
//! Profil eğrilerinde u=0 burun, u=1 kuyruk sapıdır.

use crate::util::Curve;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SpeciesId {
    Sardine,
    Bream,
    Clown,
    BlueTang,
    YellowTang,
    Idol,
    Bonito,
    Grouper,
    Shark,
    Whale,
    Manta,
}

pub const ALL_SPECIES: [SpeciesId; 11] = [
    SpeciesId::Sardine,
    SpeciesId::Bream,
    SpeciesId::Clown,
    SpeciesId::BlueTang,
    SpeciesId::YellowTang,
    SpeciesId::Idol,
    SpeciesId::Bonito,
    SpeciesId::Grouper,
    SpeciesId::Shark,
    SpeciesId::Whale,
    SpeciesId::Manta,
];

impl SpeciesId {
    pub fn index(self) -> usize {
        ALL_SPECIES.iter().position(|s| *s == self).unwrap()
    }
}

/// Köşe gölgelendiricisindeki bölümlerle aynı sayılar olmalı (fish.wgsl).
pub const PART_BODY: f32 = 0.0;
pub const PART_CAUDAL: f32 = 1.0;
pub const PART_DORSAL: f32 = 2.0;
pub const PART_ANAL: f32 = 3.0;
pub const PART_PELVIC: f32 = 4.0;
pub const PART_PECT_FAN: f32 = 5.0;
pub const PART_PECT_WING: f32 = 6.0;
pub const PART_EYE: f32 = 7.0;

/// Doku atlasındaki yüzgeç karoları (4 sütun × 2 satır, atlasın alt yarısında).
pub const TILE_CAUDAL: u32 = 0;
pub const TILE_DORSAL: u32 = 1;
pub const TILE_ANAL: u32 = 2;
pub const TILE_PECTORAL: u32 = 3;
pub const TILE_PELVIC: u32 = 4;
pub const TILE_DORSAL2: u32 = 5;
pub const TILE_FINLET: u32 = 6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SwimMode {
    /// Çoğu balık: gövde yana doğru dalgalanır.
    Lateral = 0,
    /// Balina: kuyruk yukarı aşağı vurur.
    DorsoVentral = 1,
    /// Vatoz: kanat çırpar.
    Ray = 2,
}

#[derive(Clone, Debug)]
pub struct BodySpec {
    pub dorsal: Curve,
    pub ventral: Curve,
    pub width: Curve,
    /// 0 = elips kesit, 1 = sırt ve karında keskinleşen mercek kesit.
    pub pinch: f32,
    pub stations: u32,
    pub ring: u32,
}

/// Sırt ve anüs yüzgeçleri: gövde çizgisi boyunca dizilmiş ışınlar.
#[derive(Clone, Debug)]
pub struct MedianFin {
    pub tile: u32,
    pub part: f32,
    pub u0: f32,
    pub u1: f32,
    pub ventral: bool,
    /// a (0 ön .. 1 arka) -> ışın boyu.
    pub height: Curve,
    /// Işınların geriye yatma açısı (derece): önde ve arkada.
    pub rake: (f32, f32),
    /// Işın ucuna doğru ek geriye kıvrılma (derece).
    pub curl: f32,
    pub na: u32,
    pub nb: u32,
}

#[derive(Clone, Debug)]
pub struct CaudalFin {
    /// a (0 üst lob .. 1 alt lob) -> ışın boyu.
    pub len: Curve,
    /// Üst ve alt ışınların yatayla açısı (derece).
    pub spread: (f32, f32),
    /// Balina: kuyruk yatay düzlemdedir.
    pub horizontal: bool,
    pub na: u32,
    pub nb: u32,
}

/// Göğüs ve karın yüzgeçleri (çift).
#[derive(Clone, Debug)]
pub struct PairedFin {
    pub tile: u32,
    pub part: f32,
    pub u: f32,
    /// Gövde halkasındaki açı (derece): 0 sırt, 90 yan orta, 180 karın.
    pub theta: f32,
    /// Orta ışının gövdeden dışa açılması (derece): 0 = gövdeye yapışık geriye bakar.
    pub sweep: f32,
    /// Orta ışının aşağı eğimi (derece).
    pub drop: f32,
    /// Yelpaze açı aralığı (derece), orta ışına göre.
    pub fan: (f32, f32),
    pub len: Curve,
    /// 0 = dikey yelpaze (çoğu balık), 1 = yatay kanat (köpekbalığı, balina).
    pub flat: f32,
    pub na: u32,
    pub nb: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct EyeSpec {
    pub u: f32,
    /// Gövde ekseninden yükseklik (gövde boyu birimi).
    pub y: f32,
    pub r: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct SwimSpec {
    pub mode: SwimMode,
    /// Gövde dalgasının boyu (gövde boyu birimi).
    pub wavelength: f32,
    /// Kuyruk ucundaki yanal genlik.
    pub tail_amp: f32,
    /// Genlik zarfı: c0 + c1*s + c2*s² (s=1'de 1 olacak biçimde).
    pub env: [f32; 3],
    /// Dönüşte gövdenin büküldüğü nokta (s).
    pub pivot: f32,
    /// Bir kuyruk vuruşunda kat edilen yol (gövde boyu).
    pub stride: f32,
    pub fin_ripple: f32,
    pub caudal_lag: f32,
    /// Göğüs yüzgeci kürek hareketi (radyan).
    pub pect_amp: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct MaterialSpec {
    /// Gümüşi yansıma gücü (pul altındaki guanin tabakası).
    pub silver: f32,
    pub rough: f32,
    pub irid: f32,
    pub scale_bump: f32,
    /// Yüzgeçlerden ışık geçirgenliği.
    pub fin_translucency: f32,
    pub iris: [f32; 3],
    pub pupil: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct BehaviorSpec {
    /// 100 MB RAM kullanan bir programın dünya birimindeki boyu.
    pub base_len: f32,
    pub min_scale: f32,
    pub max_scale: f32,
    /// Boşta ve tam yükte seyir hızı (gövde boyu / sn).
    pub speed_idle: f32,
    pub speed_max: f32,
    /// Birim boydaki balığın en yüksek dönüş hızı (rad/sn).
    pub turn_rate: f32,
    /// Su sütununda tercih edilen yükseklik aralığı (0 taban .. 1 yüzey).
    pub y_range: (f32, f32),
    /// Derinlik aralığı (z): ön cam +, arka -.
    pub z_range: (f32, f32),
    /// Yırtıcıdan kaçma isteği.
    pub timid: f32,
    pub predator: bool,
    /// Sürü olma eğilimi (0 yalnız .. 1 sıkı sürü).
    pub schooling: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct ScaleSpec {
    /// Gövde boyunca pul sayısı (0 = pulsuz, pürüzsüz deri).
    pub count: f32,
    /// Pulların başladığı yer (baş pulsuzdur).
    pub start_u: f32,
}

#[derive(Clone, Debug)]
pub struct Species {
    pub id: SpeciesId,
    pub name_tr: &'static str,
    pub name_en: &'static str,
    pub body: BodySpec,
    pub median: Vec<MedianFin>,
    pub caudal: Option<CaudalFin>,
    pub paired: Vec<PairedFin>,
    pub eye: EyeSpec,
    pub swim: SwimSpec,
    pub mat: MaterialSpec,
    pub beh: BehaviorSpec,
    pub scales: ScaleSpec,
    /// Solungaç kapağının arka kenarı (u).
    pub gill_u: f32,
    pub tex_size: u32,
}

fn cv(p: &[(f32, f32)]) -> Curve {
    Curve::new(p)
}

fn median(
    tile: u32,
    part: f32,
    u0: f32,
    u1: f32,
    ventral: bool,
    height: &[(f32, f32)],
    rake: (f32, f32),
) -> MedianFin {
    MedianFin { tile, part, u0, u1, ventral, height: cv(height), rake, curl: 8.0, na: 14, nb: 5 }
}

#[allow(clippy::too_many_arguments)]
fn paired(
    tile: u32,
    part: f32,
    u: f32,
    theta: f32,
    sweep: f32,
    drop: f32,
    fan: (f32, f32),
    len: &[(f32, f32)],
    flat: f32,
) -> PairedFin {
    PairedFin { tile, part, u, theta, sweep, drop, fan, len: cv(len), flat, na: 8, nb: 5 }
}

fn caudal(len: &[(f32, f32)], spread: (f32, f32)) -> CaudalFin {
    CaudalFin { len: cv(len), spread, horizontal: false, na: 16, nb: 6 }
}

const CARANGIFORM: [f32; 3] = [0.2, -0.8, 1.6];

pub fn species(id: SpeciesId) -> Species {
    match id {
        SpeciesId::Sardine => sardine(),
        SpeciesId::Bream => bream(),
        SpeciesId::Clown => clown(),
        SpeciesId::BlueTang => blue_tang(),
        SpeciesId::YellowTang => yellow_tang(),
        SpeciesId::Idol => idol(),
        SpeciesId::Bonito => bonito(),
        SpeciesId::Grouper => grouper(),
        SpeciesId::Shark => shark(),
        SpeciesId::Whale => whale(),
        SpeciesId::Manta => manta(),
    }
}

fn sardine() -> Species {
    Species {
        id: SpeciesId::Sardine,
        name_tr: "Sardalya",
        name_en: "Sardine",
        body: BodySpec {
            dorsal: cv(&[(0.0, 0.0), (0.03, 0.03), (0.10, 0.06), (0.25, 0.088), (0.42, 0.098), (0.60, 0.085), (0.80, 0.05), (0.95, 0.03), (1.0, 0.028)]),
            ventral: cv(&[(0.0, 0.0), (0.03, 0.025), (0.10, 0.055), (0.25, 0.09), (0.42, 0.105), (0.60, 0.092), (0.80, 0.052), (0.95, 0.03), (1.0, 0.028)]),
            width: cv(&[(0.0, 0.0), (0.04, 0.022), (0.12, 0.04), (0.3, 0.052), (0.5, 0.05), (0.75, 0.03), (1.0, 0.008)]),
            pinch: 0.35,
            stations: 26,
            ring: 12,
        },
        median: vec![
            MedianFin { na: 8, nb: 3, ..median(TILE_DORSAL, PART_DORSAL, 0.42, 0.56, false, &[(0.0, 0.02), (0.12, 0.085), (0.45, 0.06), (1.0, 0.02)], (30.0, 50.0)) },
            MedianFin { na: 8, nb: 3, ..median(TILE_ANAL, PART_ANAL, 0.72, 0.86, true, &[(0.0, 0.015), (0.2, 0.035), (1.0, 0.012)], (35.0, 55.0)) },
        ],
        caudal: Some(CaudalFin { na: 12, nb: 4, ..caudal(&[(0.0, 0.22), (0.1, 0.21), (0.3, 0.12), (0.5, 0.075), (0.7, 0.12), (0.9, 0.21), (1.0, 0.22)], (35.0, 35.0)) }),
        paired: vec![
            PairedFin { na: 5, nb: 3, ..paired(TILE_PECTORAL, PART_PECT_FAN, 0.22, 130.0, 20.0, 35.0, (-10.0, 25.0), &[(0.0, 0.07), (0.4, 0.13), (1.0, 0.05)], 0.0) },
            PairedFin { na: 4, nb: 3, ..paired(TILE_PELVIC, PART_PELVIC, 0.52, 168.0, 12.0, 50.0, (-10.0, 20.0), &[(0.0, 0.06), (0.5, 0.06), (1.0, 0.03)], 0.0) },
        ],
        eye: EyeSpec { u: 0.075, y: 0.012, r: 0.019 },
        swim: SwimSpec { mode: SwimMode::Lateral, wavelength: 0.9, tail_amp: 0.105, env: CARANGIFORM, pivot: 0.3, stride: 0.62, fin_ripple: 0.004, caudal_lag: 0.9, pect_amp: 0.15 },
        mat: MaterialSpec { silver: 1.0, rough: 0.28, irid: 0.5, scale_bump: 0.6, fin_translucency: 0.8, iris: [0.85, 0.83, 0.72], pupil: 0.58 },
        beh: BehaviorSpec { base_len: 0.62, min_scale: 0.7, max_scale: 1.9, speed_idle: 0.75, speed_max: 3.4, turn_rate: 3.6, y_range: (0.3, 0.9), z_range: (-9.0, 4.0), timid: 1.0, predator: false, schooling: 1.0 },
        scales: ScaleSpec { count: 52.0, start_u: 0.22 },
        gill_u: 0.21,
        tex_size: 512,
    }
}

fn bream() -> Species {
    Species {
        id: SpeciesId::Bream,
        name_tr: "Çipura",
        name_en: "Gilthead bream",
        body: BodySpec {
            dorsal: cv(&[(0.0, 0.0), (0.02, 0.035), (0.08, 0.10), (0.18, 0.165), (0.30, 0.195), (0.42, 0.20), (0.55, 0.185), (0.70, 0.14), (0.85, 0.075), (0.95, 0.045), (1.0, 0.043)]),
            ventral: cv(&[(0.0, 0.0), (0.02, 0.02), (0.08, 0.06), (0.18, 0.115), (0.30, 0.16), (0.42, 0.175), (0.55, 0.165), (0.70, 0.125), (0.85, 0.065), (0.95, 0.042), (1.0, 0.04)]),
            width: cv(&[(0.0, 0.0), (0.03, 0.025), (0.10, 0.055), (0.22, 0.075), (0.38, 0.08), (0.55, 0.068), (0.72, 0.045), (0.88, 0.022), (1.0, 0.010)]),
            pinch: 0.45,
            stations: 44,
            ring: 20,
        },
        median: vec![
            MedianFin { na: 22, ..median(TILE_DORSAL, PART_DORSAL, 0.30, 0.82, false, &[(0.0, 0.03), (0.06, 0.075), (0.2, 0.09), (0.45, 0.08), (0.6, 0.072), (0.8, 0.075), (0.93, 0.055), (1.0, 0.03)], (25.0, 55.0)) },
            median(TILE_ANAL, PART_ANAL, 0.62, 0.82, true, &[(0.0, 0.03), (0.15, 0.07), (0.5, 0.065), (0.85, 0.045), (1.0, 0.025)], (30.0, 55.0)),
        ],
        caudal: Some(caudal(&[(0.0, 0.26), (0.12, 0.25), (0.3, 0.18), (0.5, 0.13), (0.7, 0.18), (0.88, 0.25), (1.0, 0.26)], (38.0, 38.0))),
        paired: vec![
            paired(TILE_PECTORAL, PART_PECT_FAN, 0.27, 105.0, 25.0, 20.0, (-25.0, 30.0), &[(0.0, 0.12), (0.3, 0.26), (0.6, 0.2), (1.0, 0.1)], 0.0),
            paired(TILE_PELVIC, PART_PELVIC, 0.36, 165.0, 15.0, 55.0, (-15.0, 25.0), &[(0.0, 0.13), (0.5, 0.11), (1.0, 0.06)], 0.0),
        ],
        eye: EyeSpec { u: 0.105, y: 0.05, r: 0.023 },
        swim: SwimSpec { mode: SwimMode::Lateral, wavelength: 1.0, tail_amp: 0.095, env: CARANGIFORM, pivot: 0.3, stride: 0.6, fin_ripple: 0.006, caudal_lag: 0.8, pect_amp: 0.35 },
        mat: MaterialSpec { silver: 0.85, rough: 0.3, irid: 0.35, scale_bump: 1.0, fin_translucency: 0.6, iris: [0.9, 0.78, 0.35], pupil: 0.56 },
        beh: BehaviorSpec { base_len: 1.25, min_scale: 0.5, max_scale: 2.6, speed_idle: 0.38, speed_max: 2.6, turn_rate: 2.6, y_range: (0.15, 0.8), z_range: (-8.0, 4.5), timid: 0.6, predator: false, schooling: 0.25 },
        scales: ScaleSpec { count: 64.0, start_u: 0.25 },
        gill_u: 0.24,
        tex_size: 1024,
    }
}

fn clown() -> Species {
    Species {
        id: SpeciesId::Clown,
        name_tr: "Palyaço balığı",
        name_en: "Clownfish",
        body: BodySpec {
            dorsal: cv(&[(0.0, 0.0), (0.03, 0.05), (0.10, 0.12), (0.22, 0.18), (0.38, 0.205), (0.55, 0.19), (0.72, 0.14), (0.86, 0.08), (0.95, 0.06), (1.0, 0.058)]),
            ventral: cv(&[(0.0, 0.0), (0.03, 0.035), (0.10, 0.09), (0.22, 0.15), (0.38, 0.185), (0.55, 0.18), (0.72, 0.135), (0.86, 0.078), (0.95, 0.058), (1.0, 0.056)]),
            width: cv(&[(0.0, 0.0), (0.04, 0.04), (0.12, 0.075), (0.28, 0.095), (0.45, 0.095), (0.65, 0.07), (0.85, 0.035), (1.0, 0.014)]),
            pinch: 0.3,
            stations: 40,
            ring: 18,
        },
        median: vec![
            MedianFin { na: 20, ..median(TILE_DORSAL, PART_DORSAL, 0.24, 0.82, false, &[(0.0, 0.03), (0.08, 0.07), (0.3, 0.075), (0.5, 0.05), (0.6, 0.055), (0.75, 0.10), (0.9, 0.09), (1.0, 0.04)], (20.0, 50.0)) },
            median(TILE_ANAL, PART_ANAL, 0.60, 0.82, true, &[(0.0, 0.03), (0.3, 0.09), (0.7, 0.085), (1.0, 0.04)], (25.0, 50.0)),
        ],
        caudal: Some(caudal(&[(0.0, 0.17), (0.2, 0.215), (0.5, 0.23), (0.8, 0.215), (1.0, 0.17)], (32.0, 32.0))),
        paired: vec![
            paired(TILE_PECTORAL, PART_PECT_FAN, 0.29, 108.0, 30.0, 15.0, (-35.0, 40.0), &[(0.0, 0.13), (0.3, 0.19), (0.6, 0.2), (1.0, 0.14)], 0.0),
            paired(TILE_PELVIC, PART_PELVIC, 0.36, 165.0, 15.0, 50.0, (-15.0, 25.0), &[(0.0, 0.13), (0.5, 0.12), (1.0, 0.07)], 0.0),
        ],
        eye: EyeSpec { u: 0.11, y: 0.05, r: 0.023 },
        swim: SwimSpec { mode: SwimMode::Lateral, wavelength: 0.9, tail_amp: 0.12, env: CARANGIFORM, pivot: 0.3, stride: 0.5, fin_ripple: 0.008, caudal_lag: 0.7, pect_amp: 0.6 },
        mat: MaterialSpec { silver: 0.1, rough: 0.42, irid: 0.05, scale_bump: 0.35, fin_translucency: 0.35, iris: [0.75, 0.42, 0.12], pupil: 0.6 },
        beh: BehaviorSpec { base_len: 0.8, min_scale: 0.55, max_scale: 2.4, speed_idle: 0.45, speed_max: 2.4, turn_rate: 3.4, y_range: (0.08, 0.55), z_range: (-6.0, 5.0), timid: 0.8, predator: false, schooling: 0.45 },
        scales: ScaleSpec { count: 70.0, start_u: 0.24 },
        gill_u: 0.235,
        tex_size: 1024,
    }
}

fn blue_tang() -> Species {
    Species {
        id: SpeciesId::BlueTang,
        name_tr: "Mavi cerrah balığı",
        name_en: "Blue tang",
        body: BodySpec {
            dorsal: cv(&[(0.0, 0.0), (0.03, 0.04), (0.10, 0.11), (0.22, 0.175), (0.40, 0.205), (0.58, 0.195), (0.75, 0.15), (0.88, 0.08), (0.96, 0.045), (1.0, 0.04)]),
            ventral: cv(&[(0.0, 0.0), (0.03, 0.03), (0.10, 0.09), (0.22, 0.16), (0.40, 0.20), (0.58, 0.19), (0.75, 0.145), (0.88, 0.078), (0.96, 0.045), (1.0, 0.04)]),
            width: cv(&[(0.0, 0.0), (0.04, 0.03), (0.12, 0.055), (0.3, 0.07), (0.5, 0.068), (0.7, 0.05), (0.88, 0.022), (1.0, 0.009)]),
            pinch: 0.5,
            stations: 40,
            ring: 18,
        },
        median: vec![
            MedianFin { na: 22, ..median(TILE_DORSAL, PART_DORSAL, 0.20, 0.92, false, &[(0.0, 0.025), (0.1, 0.055), (0.5, 0.065), (0.85, 0.07), (1.0, 0.03)], (25.0, 60.0)) },
            MedianFin { na: 18, ..median(TILE_ANAL, PART_ANAL, 0.48, 0.92, true, &[(0.0, 0.02), (0.15, 0.055), (0.8, 0.065), (1.0, 0.03)], (30.0, 60.0)) },
        ],
        caudal: Some(caudal(&[(0.0, 0.21), (0.15, 0.19), (0.5, 0.16), (0.85, 0.19), (1.0, 0.21)], (30.0, 30.0))),
        paired: vec![
            paired(TILE_PECTORAL, PART_PECT_FAN, 0.27, 100.0, 30.0, 10.0, (-25.0, 35.0), &[(0.0, 0.1), (0.35, 0.2), (1.0, 0.1)], 0.0),
            paired(TILE_PELVIC, PART_PELVIC, 0.33, 168.0, 12.0, 55.0, (-10.0, 20.0), &[(0.0, 0.1), (1.0, 0.05)], 0.0),
        ],
        eye: EyeSpec { u: 0.115, y: 0.06, r: 0.021 },
        swim: SwimSpec { mode: SwimMode::Lateral, wavelength: 1.05, tail_amp: 0.065, env: CARANGIFORM, pivot: 0.3, stride: 0.55, fin_ripple: 0.007, caudal_lag: 0.7, pect_amp: 0.75 },
        mat: MaterialSpec { silver: 0.12, rough: 0.36, irid: 0.25, scale_bump: 0.25, fin_translucency: 0.3, iris: [0.25, 0.3, 0.45], pupil: 0.55 },
        beh: BehaviorSpec { base_len: 1.0, min_scale: 0.5, max_scale: 2.5, speed_idle: 0.42, speed_max: 2.6, turn_rate: 3.0, y_range: (0.15, 0.75), z_range: (-7.0, 4.5), timid: 0.7, predator: false, schooling: 0.3 },
        scales: ScaleSpec { count: 95.0, start_u: 0.24 },
        gill_u: 0.22,
        tex_size: 1024,
    }
}

fn yellow_tang() -> Species {
    Species {
        id: SpeciesId::YellowTang,
        name_tr: "Sarı cerrah balığı",
        name_en: "Yellow tang",
        body: BodySpec {
            dorsal: cv(&[(0.0, 0.012), (0.04, 0.028), (0.10, 0.07), (0.18, 0.15), (0.30, 0.215), (0.45, 0.24), (0.62, 0.215), (0.78, 0.15), (0.90, 0.07), (0.97, 0.04), (1.0, 0.036)]),
            ventral: cv(&[(0.0, 0.012), (0.04, 0.03), (0.10, 0.075), (0.18, 0.15), (0.30, 0.215), (0.45, 0.235), (0.62, 0.21), (0.78, 0.145), (0.90, 0.068), (0.97, 0.04), (1.0, 0.036)]),
            width: cv(&[(0.0, 0.006), (0.04, 0.022), (0.12, 0.045), (0.3, 0.062), (0.5, 0.06), (0.7, 0.045), (0.88, 0.02), (1.0, 0.008)]),
            pinch: 0.55,
            stations: 40,
            ring: 18,
        },
        median: vec![
            MedianFin { na: 22, nb: 6, ..median(TILE_DORSAL, PART_DORSAL, 0.22, 0.90, false, &[(0.0, 0.04), (0.1, 0.10), (0.35, 0.15), (0.6, 0.175), (0.8, 0.17), (0.93, 0.12), (1.0, 0.04)], (15.0, 55.0)) },
            MedianFin { na: 18, nb: 6, ..median(TILE_ANAL, PART_ANAL, 0.47, 0.90, true, &[(0.0, 0.03), (0.2, 0.11), (0.6, 0.15), (0.85, 0.14), (1.0, 0.04)], (20.0, 55.0)) },
        ],
        caudal: Some(caudal(&[(0.0, 0.2), (0.5, 0.17), (1.0, 0.2)], (30.0, 30.0))),
        paired: vec![
            paired(TILE_PECTORAL, PART_PECT_FAN, 0.28, 100.0, 30.0, 10.0, (-25.0, 35.0), &[(0.0, 0.1), (0.35, 0.19), (1.0, 0.09)], 0.0),
            paired(TILE_PELVIC, PART_PELVIC, 0.34, 168.0, 12.0, 55.0, (-10.0, 20.0), &[(0.0, 0.11), (1.0, 0.05)], 0.0),
        ],
        eye: EyeSpec { u: 0.16, y: 0.085, r: 0.021 },
        swim: SwimSpec { mode: SwimMode::Lateral, wavelength: 1.05, tail_amp: 0.06, env: CARANGIFORM, pivot: 0.3, stride: 0.55, fin_ripple: 0.008, caudal_lag: 0.7, pect_amp: 0.75 },
        mat: MaterialSpec { silver: 0.08, rough: 0.4, irid: 0.05, scale_bump: 0.2, fin_translucency: 0.45, iris: [0.9, 0.75, 0.2], pupil: 0.55 },
        beh: BehaviorSpec { base_len: 0.9, min_scale: 0.5, max_scale: 2.5, speed_idle: 0.4, speed_max: 2.4, turn_rate: 3.0, y_range: (0.12, 0.7), z_range: (-6.0, 4.5), timid: 0.7, predator: false, schooling: 0.35 },
        scales: ScaleSpec { count: 110.0, start_u: 0.26 },
        gill_u: 0.25,
        tex_size: 1024,
    }
}

fn idol() -> Species {
    Species {
        id: SpeciesId::Idol,
        name_tr: "Mağribi idol balığı",
        name_en: "Moorish idol",
        body: BodySpec {
            dorsal: cv(&[(0.0, 0.012), (0.06, 0.025), (0.13, 0.05), (0.20, 0.14), (0.32, 0.25), (0.45, 0.29), (0.6, 0.26), (0.78, 0.16), (0.92, 0.06), (1.0, 0.035)]),
            ventral: cv(&[(0.0, 0.012), (0.06, 0.028), (0.13, 0.06), (0.20, 0.15), (0.32, 0.25), (0.45, 0.28), (0.6, 0.25), (0.78, 0.15), (0.92, 0.055), (1.0, 0.035)]),
            width: cv(&[(0.0, 0.006), (0.06, 0.02), (0.15, 0.04), (0.3, 0.06), (0.5, 0.06), (0.75, 0.035), (1.0, 0.008)]),
            pinch: 0.55,
            stations: 44,
            ring: 18,
        },
        median: vec![
            MedianFin { na: 26, nb: 10, curl: 55.0, ..median(TILE_DORSAL, PART_DORSAL, 0.27, 0.88, false, &[(0.0, 0.06), (0.05, 0.5), (0.09, 0.95), (0.14, 0.55), (0.22, 0.32), (0.45, 0.2), (0.8, 0.13), (1.0, 0.03)], (40.0, 62.0)) },
            MedianFin { na: 18, nb: 6, ..median(TILE_ANAL, PART_ANAL, 0.50, 0.88, true, &[(0.0, 0.04), (0.12, 0.25), (0.3, 0.2), (0.7, 0.1), (1.0, 0.03)], (30.0, 60.0)) },
        ],
        caudal: Some(caudal(&[(0.0, 0.19), (0.5, 0.16), (1.0, 0.19)], (33.0, 33.0))),
        paired: vec![
            paired(TILE_PECTORAL, PART_PECT_FAN, 0.32, 100.0, 30.0, 10.0, (-22.0, 30.0), &[(0.0, 0.08), (0.4, 0.18), (1.0, 0.08)], 0.0),
            paired(TILE_PELVIC, PART_PELVIC, 0.36, 170.0, 10.0, 60.0, (-8.0, 18.0), &[(0.0, 0.14), (1.0, 0.05)], 0.0),
        ],
        eye: EyeSpec { u: 0.2, y: 0.085, r: 0.02 },
        swim: SwimSpec { mode: SwimMode::Lateral, wavelength: 1.05, tail_amp: 0.065, env: CARANGIFORM, pivot: 0.3, stride: 0.55, fin_ripple: 0.012, caudal_lag: 0.7, pect_amp: 0.6 },
        mat: MaterialSpec { silver: 0.1, rough: 0.38, irid: 0.05, scale_bump: 0.2, fin_translucency: 0.35, iris: [0.7, 0.55, 0.2], pupil: 0.55 },
        beh: BehaviorSpec { base_len: 0.9, min_scale: 0.5, max_scale: 2.4, speed_idle: 0.4, speed_max: 2.3, turn_rate: 2.8, y_range: (0.15, 0.7), z_range: (-6.0, 4.5), timid: 0.7, predator: false, schooling: 0.3 },
        scales: ScaleSpec { count: 110.0, start_u: 0.3 },
        gill_u: 0.29,
        tex_size: 1024,
    }
}

fn bonito() -> Species {
    Species {
        id: SpeciesId::Bonito,
        name_tr: "Palamut",
        name_en: "Bonito",
        body: BodySpec {
            dorsal: cv(&[(0.0, 0.0), (0.04, 0.03), (0.12, 0.07), (0.28, 0.10), (0.42, 0.105), (0.6, 0.088), (0.78, 0.052), (0.92, 0.022), (1.0, 0.016)]),
            ventral: cv(&[(0.0, 0.0), (0.04, 0.03), (0.12, 0.07), (0.28, 0.105), (0.42, 0.11), (0.6, 0.09), (0.78, 0.052), (0.92, 0.022), (1.0, 0.016)]),
            width: cv(&[(0.0, 0.0), (0.04, 0.025), (0.12, 0.055), (0.3, 0.075), (0.45, 0.075), (0.65, 0.055), (0.85, 0.022), (1.0, 0.012)]),
            pinch: 0.12,
            stations: 44,
            ring: 18,
        },
        median: vec![
            median(TILE_DORSAL, PART_DORSAL, 0.30, 0.52, false, &[(0.0, 0.04), (0.08, 0.115), (0.4, 0.07), (0.8, 0.03), (1.0, 0.01)], (25.0, 40.0)),
            MedianFin { na: 8, ..median(TILE_DORSAL2, PART_DORSAL, 0.60, 0.70, false, &[(0.0, 0.01), (0.25, 0.065), (0.6, 0.03), (1.0, 0.01)], (40.0, 60.0)) },
            MedianFin { na: 18, nb: 2, curl: 0.0, ..median(TILE_FINLET, PART_DORSAL, 0.70, 0.94, false, &[(0.0, 0.024), (1.0, 0.02)], (50.0, 50.0)) },
            MedianFin { na: 8, ..median(TILE_ANAL, PART_ANAL, 0.63, 0.72, true, &[(0.0, 0.01), (0.25, 0.06), (0.6, 0.03), (1.0, 0.01)], (40.0, 60.0)) },
            MedianFin { na: 18, nb: 2, curl: 0.0, ..median(TILE_FINLET, PART_ANAL, 0.72, 0.94, true, &[(0.0, 0.024), (1.0, 0.02)], (50.0, 50.0)) },
        ],
        caudal: Some(CaudalFin { na: 20, ..caudal(&[(0.0, 0.20), (0.07, 0.19), (0.2, 0.10), (0.35, 0.05), (0.5, 0.035), (0.65, 0.05), (0.8, 0.10), (0.93, 0.19), (1.0, 0.20)], (62.0, 62.0)) }),
        paired: vec![
            paired(TILE_PECTORAL, PART_PECT_FAN, 0.25, 105.0, 25.0, 20.0, (-8.0, 22.0), &[(0.0, 0.06), (0.3, 0.15), (1.0, 0.04)], 0.0),
            paired(TILE_PELVIC, PART_PELVIC, 0.30, 168.0, 10.0, 50.0, (-8.0, 16.0), &[(0.0, 0.07), (1.0, 0.03)], 0.0),
        ],
        eye: EyeSpec { u: 0.09, y: 0.012, r: 0.018 },
        swim: SwimSpec { mode: SwimMode::Lateral, wavelength: 1.25, tail_amp: 0.085, env: [0.05, -0.45, 1.4], pivot: 0.35, stride: 0.75, fin_ripple: 0.0, caudal_lag: 0.5, pect_amp: 0.05 },
        mat: MaterialSpec { silver: 0.95, rough: 0.22, irid: 0.6, scale_bump: 0.12, fin_translucency: 0.25, iris: [0.8, 0.8, 0.7], pupil: 0.58 },
        beh: BehaviorSpec { base_len: 1.7, min_scale: 0.5, max_scale: 2.6, speed_idle: 0.6, speed_max: 3.2, turn_rate: 2.2, y_range: (0.35, 0.9), z_range: (-10.0, 3.5), timid: 0.4, predator: false, schooling: 0.5 },
        scales: ScaleSpec { count: 0.0, start_u: 0.25 },
        gill_u: 0.21,
        tex_size: 1024,
    }
}

fn grouper() -> Species {
    Species {
        id: SpeciesId::Grouper,
        name_tr: "Orfoz",
        name_en: "Grouper",
        body: BodySpec {
            dorsal: cv(&[(0.0, 0.005), (0.03, 0.04), (0.10, 0.095), (0.22, 0.145), (0.38, 0.165), (0.55, 0.155), (0.72, 0.12), (0.86, 0.075), (0.95, 0.058), (1.0, 0.055)]),
            ventral: cv(&[(0.0, 0.01), (0.03, 0.05), (0.10, 0.10), (0.22, 0.145), (0.38, 0.165), (0.55, 0.15), (0.72, 0.11), (0.86, 0.07), (0.95, 0.055), (1.0, 0.053)]),
            width: cv(&[(0.0, 0.0), (0.03, 0.045), (0.10, 0.085), (0.22, 0.105), (0.38, 0.105), (0.55, 0.085), (0.75, 0.05), (0.9, 0.025), (1.0, 0.016)]),
            pinch: 0.2,
            stations: 44,
            ring: 20,
        },
        median: vec![
            MedianFin { na: 22, ..median(TILE_DORSAL, PART_DORSAL, 0.30, 0.84, false, &[(0.0, 0.03), (0.06, 0.075), (0.25, 0.085), (0.5, 0.07), (0.62, 0.075), (0.8, 0.095), (0.93, 0.075), (1.0, 0.03)], (20.0, 50.0)) },
            median(TILE_ANAL, PART_ANAL, 0.62, 0.82, true, &[(0.0, 0.03), (0.35, 0.09), (0.75, 0.08), (1.0, 0.03)], (25.0, 50.0)),
        ],
        caudal: Some(caudal(&[(0.0, 0.17), (0.25, 0.22), (0.5, 0.235), (0.75, 0.22), (1.0, 0.17)], (35.0, 35.0))),
        paired: vec![
            paired(TILE_PECTORAL, PART_PECT_FAN, 0.33, 110.0, 35.0, 15.0, (-35.0, 40.0), &[(0.0, 0.12), (0.35, 0.2), (0.65, 0.2), (1.0, 0.13)], 0.0),
            paired(TILE_PELVIC, PART_PELVIC, 0.36, 165.0, 15.0, 50.0, (-15.0, 25.0), &[(0.0, 0.13), (0.5, 0.12), (1.0, 0.06)], 0.0),
        ],
        eye: EyeSpec { u: 0.115, y: 0.065, r: 0.02 },
        swim: SwimSpec { mode: SwimMode::Lateral, wavelength: 1.0, tail_amp: 0.085, env: CARANGIFORM, pivot: 0.3, stride: 0.55, fin_ripple: 0.006, caudal_lag: 0.8, pect_amp: 0.45 },
        mat: MaterialSpec { silver: 0.12, rough: 0.5, irid: 0.05, scale_bump: 0.7, fin_translucency: 0.3, iris: [0.7, 0.5, 0.2], pupil: 0.56 },
        beh: BehaviorSpec { base_len: 1.6, min_scale: 0.5, max_scale: 2.6, speed_idle: 0.25, speed_max: 1.8, turn_rate: 1.8, y_range: (0.06, 0.45), z_range: (-9.0, 4.0), timid: 0.2, predator: false, schooling: 0.0 },
        scales: ScaleSpec { count: 90.0, start_u: 0.33 },
        gill_u: 0.32,
        tex_size: 1024,
    }
}

fn shark() -> Species {
    Species {
        id: SpeciesId::Shark,
        name_tr: "Köpekbalığı",
        name_en: "Blacktip reef shark",
        body: BodySpec {
            dorsal: cv(&[(0.0, 0.0), (0.03, 0.02), (0.10, 0.045), (0.20, 0.065), (0.35, 0.078), (0.50, 0.072), (0.68, 0.05), (0.85, 0.03), (1.0, 0.02)]),
            ventral: cv(&[(0.0, 0.0), (0.03, 0.012), (0.10, 0.035), (0.20, 0.058), (0.35, 0.072), (0.50, 0.066), (0.68, 0.046), (0.85, 0.028), (1.0, 0.02)]),
            width: cv(&[(0.0, 0.0), (0.03, 0.03), (0.10, 0.055), (0.22, 0.07), (0.38, 0.07), (0.55, 0.055), (0.75, 0.03), (0.9, 0.016), (1.0, 0.01)]),
            pinch: 0.0,
            stations: 52,
            ring: 20,
        },
        median: vec![
            MedianFin { curl: 0.0, ..median(TILE_DORSAL, PART_DORSAL, 0.36, 0.50, false, &[(0.0, 0.165), (0.2, 0.16), (0.5, 0.11), (0.8, 0.06), (1.0, 0.045)], (50.0, 35.0)) },
            MedianFin { na: 6, curl: 0.0, ..median(TILE_DORSAL2, PART_DORSAL, 0.74, 0.80, false, &[(0.0, 0.05), (0.5, 0.035), (1.0, 0.02)], (55.0, 40.0)) },
            MedianFin { na: 6, curl: 0.0, ..median(TILE_ANAL, PART_ANAL, 0.74, 0.80, true, &[(0.0, 0.045), (0.5, 0.032), (1.0, 0.02)], (55.0, 40.0)) },
        ],
        caudal: Some(CaudalFin { na: 20, ..caudal(&[(0.0, 0.30), (0.08, 0.29), (0.2, 0.2), (0.4, 0.1), (0.6, 0.07), (0.8, 0.10), (0.93, 0.135), (1.0, 0.13)], (48.0, 50.0)) }),
        paired: vec![
            PairedFin { na: 10, nb: 6, ..paired(TILE_PECTORAL, PART_PECT_WING, 0.26, 125.0, 55.0, 22.0, (-12.0, 22.0), &[(0.0, 0.21), (0.3, 0.2), (0.65, 0.12), (1.0, 0.07)], 1.0) },
            paired(TILE_PELVIC, PART_PELVIC, 0.60, 160.0, 20.0, 40.0, (-10.0, 20.0), &[(0.0, 0.07), (0.5, 0.06), (1.0, 0.03)], 1.0),
        ],
        eye: EyeSpec { u: 0.085, y: 0.012, r: 0.011 },
        swim: SwimSpec { mode: SwimMode::Lateral, wavelength: 0.85, tail_amp: 0.13, env: [0.25, -0.6, 1.35], pivot: 0.3, stride: 0.55, fin_ripple: 0.0, caudal_lag: 0.9, pect_amp: 0.04 },
        mat: MaterialSpec { silver: 0.1, rough: 0.5, irid: 0.0, scale_bump: 0.1, fin_translucency: 0.05, iris: [0.55, 0.55, 0.45], pupil: 0.45 },
        beh: BehaviorSpec { base_len: 3.0, min_scale: 0.6, max_scale: 2.0, speed_idle: 0.3, speed_max: 1.5, turn_rate: 1.3, y_range: (0.2, 0.8), z_range: (-11.0, 2.0), timid: 0.0, predator: true, schooling: 0.0 },
        scales: ScaleSpec { count: 0.0, start_u: 0.3 },
        gill_u: 0.23,
        tex_size: 1024,
    }
}

fn whale() -> Species {
    Species {
        id: SpeciesId::Whale,
        name_tr: "Kambur balina",
        name_en: "Humpback whale",
        body: BodySpec {
            dorsal: cv(&[(0.0, 0.01), (0.04, 0.04), (0.12, 0.07), (0.25, 0.095), (0.40, 0.10), (0.55, 0.09), (0.70, 0.065), (0.85, 0.035), (0.95, 0.02), (1.0, 0.015)]),
            ventral: cv(&[(0.0, 0.015), (0.04, 0.06), (0.12, 0.10), (0.25, 0.125), (0.40, 0.12), (0.55, 0.095), (0.70, 0.06), (0.85, 0.03), (0.95, 0.018), (1.0, 0.014)]),
            width: cv(&[(0.0, 0.01), (0.04, 0.05), (0.12, 0.085), (0.25, 0.105), (0.40, 0.105), (0.55, 0.085), (0.70, 0.055), (0.85, 0.028), (1.0, 0.02)]),
            pinch: 0.0,
            stations: 56,
            ring: 24,
        },
        median: vec![MedianFin { na: 8, nb: 3, curl: 0.0, ..median(TILE_DORSAL, PART_DORSAL, 0.66, 0.74, false, &[(0.0, 0.012), (0.4, 0.03), (0.8, 0.02), (1.0, 0.008)], (55.0, 45.0)) }],
        caudal: Some(CaudalFin { horizontal: true, na: 24, nb: 6, ..caudal(&[(0.0, 0.20), (0.1, 0.19), (0.3, 0.11), (0.5, 0.065), (0.7, 0.11), (0.9, 0.19), (1.0, 0.20)], (62.0, 62.0)) }),
        paired: vec![PairedFin { na: 10, nb: 10, ..paired(TILE_PECTORAL, PART_PECT_WING, 0.30, 125.0, 50.0, 30.0, (-7.0, 9.0), &[(0.0, 0.29), (0.4, 0.31), (0.8, 0.2), (1.0, 0.12)], 1.0) }],
        eye: EyeSpec { u: 0.17, y: -0.02, r: 0.008 },
        swim: SwimSpec { mode: SwimMode::DorsoVentral, wavelength: 1.7, tail_amp: 0.085, env: [0.0, -0.25, 1.25], pivot: 0.45, stride: 0.85, fin_ripple: 0.0, caudal_lag: 0.6, pect_amp: 0.12 },
        mat: MaterialSpec { silver: 0.04, rough: 0.55, irid: 0.0, scale_bump: 0.0, fin_translucency: 0.0, iris: [0.2, 0.18, 0.15], pupil: 0.6 },
        beh: BehaviorSpec { base_len: 3.0, min_scale: 0.7, max_scale: 2.9, speed_idle: 0.11, speed_max: 0.4, turn_rate: 1.0, y_range: (0.35, 0.8), z_range: (-13.0, -4.5), timid: 0.0, predator: false, schooling: 0.0 },
        scales: ScaleSpec { count: 0.0, start_u: 0.3 },
        gill_u: 0.0,
        tex_size: 1024,
    }
}

/// Vatozun gövdesi ayrı üretilir (bkz. meshgen::manta); buradaki profil yalnızca
/// orta hattı ve boyutları tanımlar.
fn manta() -> Species {
    Species {
        id: SpeciesId::Manta,
        name_tr: "Manta vatozu",
        name_en: "Manta ray",
        body: BodySpec {
            dorsal: cv(&[(0.0, 0.02), (0.15, 0.06), (0.4, 0.075), (0.7, 0.05), (1.0, 0.012)]),
            ventral: cv(&[(0.0, 0.02), (0.15, 0.045), (0.4, 0.05), (0.7, 0.035), (1.0, 0.01)]),
            width: cv(&[(0.0, 0.1), (0.2, 0.16), (0.5, 0.16), (1.0, 0.02)]),
            pinch: 0.0,
            stations: 30,
            ring: 26,
        },
        median: vec![],
        caudal: None,
        paired: vec![],
        eye: EyeSpec { u: 0.09, y: 0.0, r: 0.012 },
        swim: SwimSpec { mode: SwimMode::Ray, wavelength: 2.4, tail_amp: 0.3, env: [0.0, 0.0, 1.0], pivot: 0.4, stride: 0.9, fin_ripple: 0.0, caudal_lag: 0.0, pect_amp: 0.0 },
        mat: MaterialSpec { silver: 0.03, rough: 0.5, irid: 0.0, scale_bump: 0.0, fin_translucency: 0.0, iris: [0.25, 0.22, 0.2], pupil: 0.6 },
        beh: BehaviorSpec { base_len: 2.4, min_scale: 0.6, max_scale: 2.2, speed_idle: 0.2, speed_max: 0.8, turn_rate: 1.2, y_range: (0.3, 0.85), z_range: (-12.0, -1.0), timid: 0.0, predator: false, schooling: 0.0 },
        scales: ScaleSpec { count: 0.0, start_u: 0.3 },
        gill_u: 0.0,
        tex_size: 1024,
    }
}
