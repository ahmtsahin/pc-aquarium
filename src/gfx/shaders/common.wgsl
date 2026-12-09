// Bütün sahne gölgelendiricilerinin paylaştığı genel veriler.

struct Globals {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    cam_pos: vec4<f32>,     // xyz, w = zaman (sn)
    sun_dir: vec4<f32>,     // xyz = ışığın gittiği yön, w = güneş şiddeti
    sun_col: vec4<f32>,     // rgb, w = kostik gücü
    amb_up: vec4<f32>,      // rgb, w = su yüzeyi y
    amb_dn: vec4<f32>,      // rgb, w = taban y
    water_deep: vec4<f32>,  // rgb, w = kullanılmıyor
    water_mid: vec4<f32>,   // rgb, w = sisin başladığı uzaklık
    water_top: vec4<f32>,   // rgb, w = bulanıklık (0..1)
    screen: vec4<f32>,      // genişlik, yükseklik, 1/g, 1/y
    misc: vec4<f32>,        // x = gece (0..1), y = akıntı, z = ışık hüzmesi gücü, w = pozlama
    absorb: vec4<f32>,      // rgb = birim uzaklıkta sönüm, w = ışıltı (biyolüminesans)
    cam_right: vec4<f32>,   // xyz = kameranın sağ ekseni
    cam_up: vec4<f32>,      // xyz = kameranın yukarı ekseni
};

@group(0) @binding(0) var<uniform> G: Globals;

const PI: f32 = 3.14159265;
const TAU: f32 = 6.2831853;

fn hash11(p: f32) -> f32 {
    var x = fract(p * 0.1031);
    x = x * (x + 33.33);
    x = x * (x + x);
    return fract(x);
}

fn hash21(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    p3 = p3 + dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

// Su altında bir yöne bakınca görülen ışıma: yukarı aydınlık, aşağı karanlık.
fn water_radiance(dir: vec3<f32>) -> vec3<f32> {
    let up = dir.y;
    var c = mix(G.water_deep.rgb, G.water_mid.rgb, smoothstep(-0.55, 0.12, up));
    c = mix(c, G.water_top.rgb, pow(smoothstep(0.02, 0.85, up), 1.6));
    let s = max(dot(dir, -G.sun_dir.xyz), 0.0);
    c = c + G.sun_col.rgb * G.sun_dir.w * (0.035 * pow(s, 5.0) + 0.2 * pow(s, 48.0)) * smoothstep(-0.1, 0.4, up);
    return c;
}

// Piksel ve kare numarasından 0..1 arası gürültü. Tam sayılarla çalışır: sin() tabanlı
// gürültü büyük sayılarda duyarlığını yitirip düzenli çizgiler üretir, bu üretmez.
fn pixel_noise(px: vec2<f32>, frame: f32) -> f32 {
    let p = vec2<u32>(px);
    var x = p.x * 1664525u + p.y * 1013904223u + u32(frame) * 747796405u + 2891336453u;
    x = ((x >> ((x >> 28u) + 4u)) ^ x) * 277803737u;
    x = (x >> 22u) ^ x;
    return f32(x >> 8u) * (1.0 / 16777216.0);
}
