// Bloom: parlak bölgeleri küçülterek bulanıklaştırır, sonra geri büyütüp toplar.

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

struct BOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_bloom(@builtin(vertex_index) i: u32) -> BOut {
    var o: BOut;
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    o.pos = vec4<f32>(p * 2.0 - vec2<f32>(1.0, 1.0), 0.0, 1.0);
    o.uv = vec2<f32>(p.x, 1.0 - p.y);
    return o;
}

fn box4(uv: vec2<f32>, texel: vec2<f32>) -> vec3<f32> {
    let a = textureSampleLevel(src, samp, uv + texel * vec2<f32>(-1.0, -1.0), 0.0).rgb;
    let b = textureSampleLevel(src, samp, uv + texel * vec2<f32>(1.0, -1.0), 0.0).rgb;
    let c = textureSampleLevel(src, samp, uv + texel * vec2<f32>(-1.0, 1.0), 0.0).rgb;
    let d = textureSampleLevel(src, samp, uv + texel * vec2<f32>(1.0, 1.0), 0.0).rgb;
    return (a + b + c + d) * 0.25;
}

// İlk küçültme: yalnızca gerçekten parlak olan kısımlar geçer.
@fragment
fn fs_bright(in: BOut) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(src));
    let c = box4(in.uv, texel);
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    let k = smoothstep(0.85, 2.2, l);
    return vec4<f32>(min(c * k, vec3<f32>(12.0)), 1.0);
}

@fragment
fn fs_down(in: BOut) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(src));
    let c = textureSampleLevel(src, samp, in.uv, 0.0).rgb;
    return vec4<f32>(box4(in.uv, texel) * 0.5 + c * 0.5, 1.0);
}

// Büyütme: çadır süzgeci; hedefe toplanarak yazılır.
@fragment
fn fs_up(in: BOut) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(src));
    var c = textureSampleLevel(src, samp, in.uv, 0.0).rgb * 4.0;
    c = c + textureSampleLevel(src, samp, in.uv + texel * vec2<f32>(-1.0, 0.0), 0.0).rgb * 2.0;
    c = c + textureSampleLevel(src, samp, in.uv + texel * vec2<f32>(1.0, 0.0), 0.0).rgb * 2.0;
    c = c + textureSampleLevel(src, samp, in.uv + texel * vec2<f32>(0.0, -1.0), 0.0).rgb * 2.0;
    c = c + textureSampleLevel(src, samp, in.uv + texel * vec2<f32>(0.0, 1.0), 0.0).rgb * 2.0;
    c = c + box4(in.uv, texel) * 4.0;
    return vec4<f32>(c / 16.0, 1.0);
}
