// Sahne geçişindeki ortak dokular ve su altı ışıklandırması.

@group(0) @binding(1) var caustic_tex: texture_2d<f32>;
@group(0) @binding(2) var samp_repeat: sampler;
@group(0) @binding(3) var shadow_tex: texture_depth_2d;
@group(0) @binding(4) var samp_shadow: sampler_comparison;
@group(0) @binding(5) var noise_tex: texture_2d<f32>;
// `samp_repeat` ile aynı, ama eşyönsüz süzmesiz: düzeyi açıkça verilen okumalar (textureSampleLevel)
// bununla yapılır (nedeni için bkz. renderer.rs, `samp_level`).
@group(0) @binding(6) var samp_level: sampler;

// Noktadan güneşe doğru gidip su yüzeyine çarpılan yer: kostik ve hüzme desenleri
// yüzeyde tanımlıdır, böylece her derinlikte aynı ışın aynı deseni taşır.
fn surface_hit(wp: vec3<f32>) -> vec2<f32> {
    let t = (G.amb_up.w - wp.y) / max(-G.sun_dir.y, 0.2);
    return wp.xz - G.sun_dir.xz * t;
}

fn caustics(wp: vec3<f32>) -> f32 {
    let q = surface_hit(wp);
    let depth = max(G.amb_up.w - wp.y, 0.0);
    let c = textureSampleLevel(caustic_tex, samp_level, q * 0.083, 0.0).r;
    let focus = smoothstep(0.0, 2.5, depth);
    return mix(1.0, c, focus * G.sun_col.w);
}

// Geniş, yumuşak ışık hüzmeleri (0..1).
fn shaft(wp: vec3<f32>) -> f32 {
    let q = surface_hit(wp);
    return textureSampleLevel(caustic_tex, samp_level, q * 0.027, 0.0).g;
}

fn sun_shadow(wp: vec3<f32>) -> f32 {
    let lp = G.light_vp * vec4<f32>(wp, 1.0);
    let uv = lp.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5, 0.5);
    let d = lp.z - 0.0018;
    // Doğrusal karşılaştırma süzgeci her okumada dört komşuyu birleştirir.
    let texel = 1.25 / f32(textureDimensions(shadow_tex).x);
    var s = 0.0;
    for (var y = -1; y <= 1; y += 2) {
        for (var x = -1; x <= 1; x += 2) {
            s = s + textureSampleCompareLevel(shadow_tex, samp_shadow, uv + vec2<f32>(f32(x), f32(y)) * texel, d);
        }
    }
    s = s * 0.25;
    let inside = step(0.0, uv.x) * step(uv.x, 1.0) * step(0.0, uv.y) * step(uv.y, 1.0);
    // Su ışığı saçtığı için gölgeler hiçbir zaman tam karanlık olmaz.
    return mix(1.0, mix(0.32, 1.0, s), inside);
}

fn sun_light(wp: vec3<f32>) -> vec3<f32> {
    let depth = max(G.amb_up.w - wp.y, 0.0);
    let atten = exp(-depth * G.absorb.rgb * 0.55);
    return G.sun_col.rgb * G.sun_dir.w * atten * caustics(wp) * mix(0.6, 1.3, shaft(wp)) * sun_shadow(wp);
}

fn ambient_light(n: vec3<f32>, wp: vec3<f32>) -> vec3<f32> {
    let k = n.y * 0.5 + 0.5;
    let depth = max(G.amb_up.w - wp.y, 0.0);
    return mix(G.amb_dn.rgb, G.amb_up.rgb, k * k) * exp(-depth * 0.03);
}

// Uzaklaştıkça renkler suyun rengine karışır; kırmızı en önce kaybolur.
fn apply_fog(col: vec3<f32>, wp: vec3<f32>) -> vec3<f32> {
    let v = wp - G.cam_pos.xyz;
    let dist = length(v);
    let d = max(dist - G.water_mid.w, 0.0);
    let trans = exp(-d * G.absorb.rgb);
    return col * trans + water_radiance(v / dist) * (vec3<f32>(1.0) - trans);
}

fn fog_transmittance(wp: vec3<f32>) -> f32 {
    let d = max(length(wp - G.cam_pos.xyz) - G.water_mid.w, 0.0);
    return exp(-d * G.absorb.g);
}
