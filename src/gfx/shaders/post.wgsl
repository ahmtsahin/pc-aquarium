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
    let px = vec2<i32>(in.uv * G.screen.xy);
    let depth = textureLoad(depth_tex, px, 0);
    let ndc = vec4<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0, depth, 1.0);
    let wp4 = G.inv_view_proj * ndc;
    let wp = wp4.xyz / wp4.w;
    let ro = G.cam_pos.xyz;
    let full = wp - ro;
    let dist = min(length(full), 75.0);
    let rd = normalize(full);
    // Adım kaydırması her pikselde ve her karede farklıdır: az adımın izi, düzenli çizgiler
    // yerine gözün ortalamasını aldığı ince bir kumlanmaya dönüşür.
    let frame = floor(t * 60.0);
    let jitter = pixel_noise(in.pos.xy, frame);
    var acc = 0.0;
    let steps = 16;
    for (var i = 0; i < steps; i = i + 1) {
        let s = (f32(i) + jitter) / f32(steps);
        let p = ro + rd * (dist * s);
        let below = max(G.amb_up.w - p.y, 0.0);
        let sh = shaft(p);
        let fog = exp(-max(dist * s - G.water_mid.w, 0.0) * G.absorb.g);
        acc = acc + sh * sh * exp(-below * 0.085) * fog * step(p.y, G.amb_up.w);
    }
    acc = acc * dist / f32(steps);
    let toward_sun = pow(max(dot(rd, -G.sun_dir.xyz), 0.0), 3.0);
    col = col + G.sun_col.rgb * vec3<f32>(0.5, 0.92, 1.0) * G.sun_dir.w * acc * G.misc.z * 0.011 * (0.55 + 0.9 * toward_sun);

    col = col + textureSampleLevel(bloom_tex, samp_lin, in.uv, 0.0).rgb * 0.1;

    col = tonemap(col * G.misc.w);
    col = col * (1.0 - dot(c, c) * 0.5);
    // Çok hafif kumlanma, ekranın gördüğü (gama) uzayda eklenir: koyu tonlarda da açık tonlarda
    // da aynı incelikte kalır ve yumuşak geçişlerdeki basamaklanmayı örter.
    let grain = pixel_noise(in.pos.xy, frame + 7.0) - 0.5;
    let shown = pow(max(col, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2)) + vec3<f32>(grain * 0.011);
    col = pow(max(shown, vec3<f32>(0.0)), vec3<f32>(2.2));
    return vec4<f32>(col, 1.0);
}
