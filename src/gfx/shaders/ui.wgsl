// Arayüz katmanı: yuvarlak köşeli paneller, yazı ve bayrak simgeleri.

struct UiGlobals {
    screen: vec4<f32>,   // genişlik, yükseklik, 1/g, 1/y
};

@group(0) @binding(0) var<uniform> U: UiGlobals;
@group(0) @binding(1) var glyph_tex: texture_2d<f32>;
@group(0) @binding(2) var image_tex: texture_2d<f32>;
@group(0) @binding(3) var samp_ui: sampler;

struct UIn {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) col: vec4<f32>,
    @location(3) par: vec4<f32>,   // x = kip (0 panel, 1 yazı, 2 resim, 3 yuvarlak resim), y = köşe yarıçapı, zw = yarı boyut / yerel konum
};

struct UOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) col: vec4<f32>,
    @location(2) par: vec4<f32>,
};

@vertex
fn vs_ui(in: UIn) -> UOut {
    var o: UOut;
    o.clip = vec4<f32>(in.pos.x * U.screen.z * 2.0 - 1.0, 1.0 - in.pos.y * U.screen.w * 2.0, 0.0, 1.0);
    o.uv = in.uv;
    o.col = in.col;
    o.par = in.par;
    return o;
}

@fragment
fn fs_ui(in: UOut) -> @location(0) vec4<f32> {
    let glyph = textureSampleLevel(glyph_tex, samp_ui, in.uv, 0.0).r;
    let img = textureSampleLevel(image_tex, samp_ui, in.uv, 0.0);
    let mode = in.par.x;
    if (mode < 0.5) {
        let half = in.par.zw;
        let r = min(in.par.y, min(half.x, half.y));
        let q = abs(in.uv) - (half - vec2<f32>(r, r));
        let d = length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
        let a = 1.0 - smoothstep(-0.7, 0.7, d);
        return vec4<f32>(in.col.rgb, in.col.a * a);
    } else if (mode < 1.5) {
        return vec4<f32>(in.col.rgb, in.col.a * glyph);
    } else if (mode < 2.5) {
        return vec4<f32>(img.rgb * in.col.rgb, img.a * in.col.a);
    }
    let a = 1.0 - smoothstep(0.88, 1.0, length(in.par.zw));
    return vec4<f32>(img.rgb * in.col.rgb, img.a * in.col.a * a);
}
