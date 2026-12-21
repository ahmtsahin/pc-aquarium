// Son işleme: hacimsel ışık hüzmeleri, bloom, ton eşleme, hafif mercek etkileri.

@group(1) @binding(0) var hdr_tex: texture_2d<f32>;
@group(1) @binding(1) var depth_tex: texture_depth_multisampled_2d;
@group(1) @binding(2) var bloom_tex: texture_2d<f32>;
@group(1) @binding(3) var samp_lin: sampler;

struct PostOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_post(@builtin(vertex_index) i: u32) -> PostOut {
    var o: PostOut;
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    o.pos = vec4<f32>(p * 2.0 - vec2<f32>(1.0, 1.0), 0.0, 1.0);
    o.uv = vec2<f32>(p.x, 1.0 - p.y);
    return o;
}

fn tonemap(x: vec3<f32>) -> vec3<f32> {
    // Filmsel eğri: parlak bölgeler yumuşakça doyar.
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return saturate((x * (a * x + vec3<f32>(b))) / (x * (c * x + vec3<f32>(d)) + vec3<f32>(e)));
}

@fragment
fn fs_post(in: PostOut) -> @location(0) vec4<f32> {
    let t = G.cam_pos.w;
    // Suyun kırılmasından gelen çok hafif dalgalanma.
    let wob = vec2<f32>(sin(in.uv.y * 9.0 + t * 0.7), cos(in.uv.x * 7.0 + t * 0.6)) * 0.0007;
    let uv = in.uv + wob;
    let c = in.uv - vec2<f32>(0.5, 0.5);
    let ca = c * dot(c, c) * 0.0035;
    var col = textureSampleLevel(hdr_tex, samp_lin, uv, 0.0).rgb;
    col.r = textureSampleLevel(hdr_tex, samp_lin, uv + ca, 0.0).r;
    col.b = textureSampleLevel(hdr_tex, samp_lin, uv - ca, 0.0).b;

    // Hacimsel ışık hüzmeleri: bakış ışını boyunca yürüyüp hüzme maskesini topla.
    // Renkle aynı kırılmayı uygula; siluetlerde dört MSAA örneğinin de payını koru.
    let px = vec2<i32>(clamp(uv * G.screen.xy, vec2<f32>(0.0), G.screen.xy - 1.0));
    let depth = vec4<f32>(textureLoad(depth_tex, px, 0), textureLoad(depth_tex, px, 1),
                          textureLoad(depth_tex, px, 2), textureLoad(depth_tex, px, 3));
    let near = G.inv_view_proj * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    let ro = G.cam_pos.xyz;
    let ray = near.xyz - ro * near.w;
    let rd = normalize(ray);
    let dist = length(ray) / (near.w + G.inv_view_proj[2].w * depth);

    // Aralıkları kameraya sabitle. Derinlik değişince yalnızca görünür uzunluk
    // değişir; her ışının örnekleri baştan sona kayıp çizgi ve kumlanma üretmez.
    var acc = 0.0;
    var start = 0.0;
    for (var i = 1; i <= 16; i = i + 1) {
        let u = f32(i) / 16.0;
        let end = u * (24.0 + 51.0 * u);
        let span = end - start;
        let visible = clamp(dist - start, vec4<f32>(0.0), vec4<f32>(span));
        let weight = dot(visible, vec4<f32>(0.25));
        if (weight <= 0.0) { break; }
        let d = start + 0.5 * span;
        let p = ro + rd * d;
        let below = max(G.amb_up.w - p.y, 0.0);
        let sh = shaft(p);
        let fog = max(d - G.water_mid.w, 0.0) * G.absorb.g;
        acc += weight * sh * sh * exp(-below * 0.085 - fog);
        start = end;
    }
    let toward_sun = pow(max(dot(rd, -G.sun_dir.xyz), 0.0), 3.0);
    col = col + G.sun_col.rgb * vec3<f32>(0.5, 0.92, 1.0) * G.sun_dir.w * acc * G.misc.z * 0.011 * (0.55 + 0.9 * toward_sun);

    col = col + textureSampleLevel(bloom_tex, samp_lin, in.uv, 0.0).rgb * 0.1;

    col = tonemap(col * G.misc.w);
    col = col * (1.0 - dot(c, c) * 0.5);
    return vec4<f32>(col, 1.0);
}
