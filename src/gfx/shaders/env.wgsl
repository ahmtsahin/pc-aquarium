// Ortam: arka plan suyu, kum taban, kayalar, bitkiler, su yüzeyi, kar taneleri.

struct FullOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) i: u32) -> FullOut {
    var o: FullOut;
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    o.pos = vec4<f32>(p * 2.0 - vec2<f32>(1.0, 1.0), 1.0, 1.0);
    o.uv = vec2<f32>(p.x, 1.0 - p.y);
    return o;
}

fn view_dir(uv: vec2<f32>) -> vec3<f32> {
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1.0, 1.0);
    let wp = G.inv_view_proj * ndc;
    return normalize(wp.xyz / wp.w - G.cam_pos.xyz);
}

@fragment
fn fs_background(in: FullOut) -> @location(0) vec4<f32> {
    let dir = view_dir(in.uv);
    var c = water_radiance(dir);
    // Uzaktaki bulanık su kütlesine hafif bir doku.
    let n = textureSampleLevel(noise_tex, samp_level, in.uv * vec2<f32>(1.6, 0.9) + vec2<f32>(G.cam_pos.w * 0.004, 0.0), 0.0).r;
    c = c * (0.93 + 0.14 * n);
    return vec4<f32>(c, 1.0);
}

// --- Sabit sahne öğeleri -----------------------------------------------------

struct SIn {
    @location(0) pos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) col: vec4<f32>,    // rgb = renk, a = malzeme (0 kum, 1 kaya, 2 bitki, 3 mercan)
    @location(3) sway: vec4<f32>,   // x = salınım ağırlığı, y = faz, z = hız
};

struct SOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) wpos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) col: vec4<f32>,
    @location(3) local: vec3<f32>,
};

fn sway_pos(p: vec3<f32>, sway: vec4<f32>) -> vec3<f32> {
    let t = G.cam_pos.w;
    let w = sway.x;
    let a = sin(t * sway.z + sway.y + p.x * 0.35 - p.y * 0.5) + 0.5 * sin(t * sway.z * 1.9 + sway.y * 2.3 + p.z * 0.6);
    let b = cos(t * sway.z * 0.8 + sway.y * 1.7 + p.z * 0.4 - p.y * 0.4);
    let cur = G.misc.y;
    return p + vec3<f32>((a * 0.45 + cur * 1.4) * w, -abs(a) * 0.1 * w, b * 0.3 * w);
}

@vertex
fn vs_scenery(in: SIn) -> SOut {
    let wp = sway_pos(in.pos, in.sway);
    var o: SOut;
    o.clip = G.view_proj * vec4<f32>(wp, 1.0);
    o.wpos = wp;
    o.nrm = in.nrm;
    o.col = in.col;
    o.local = in.pos;
    return o;
}

@vertex
fn vs_scenery_shadow(in: SIn) -> @builtin(position) vec4<f32> {
    return G.light_vp * vec4<f32>(sway_pos(in.pos, in.sway), 1.0);
}

@fragment
fn fs_scenery(in: SOut) -> @location(0) vec4<f32> {
    // Kum dokularını kaya ve mercanlarda okumamak için türevleri dallanmadan önce al.
    let dx = dpdx(in.local.xz);
    let dy = dpdy(in.local.xz);
    var n = normalize(in.nrm);
    let mat = in.col.a;
    var albedo = in.col.rgb;
    let wp = in.wpos;
    let lp = in.local;
    // Yapraklar ince şeritlerdir: bakılan yüz aydınlanır.
    if (mat > 1.5 && mat < 2.5 && dot(n, G.cam_pos.xyz - wp) < 0.0) {
        n = -n;
    }
    var sparkle = 0.0;
    var trans = 0.0;
    if (mat < 0.5) {
        // Kum: akıntının bıraktığı dalgacıklar ve ince tane dokusu.
        let n1 = textureSampleGrad(noise_tex, samp_repeat, lp.xz * 0.045, dx * 0.045, dy * 0.045);
        let n2 = textureSampleGrad(noise_tex, samp_repeat, lp.xz * 0.37 + vec2<f32>(0.3, 0.7), dx * 0.37, dy * 0.37);
        let ph = lp.x * 1.9 + lp.z * 0.45 + n1.r * 9.0;
        let ph2 = lp.x * 0.6 - lp.z * 1.4 + n1.g * 7.0;
        albedo = albedo * (0.84 + 0.1 * sin(ph) + 0.06 * sin(ph2) + 0.12 * (n2.g - 0.5));
        n = normalize(n + vec3<f32>(cos(ph) * 0.17, 0.0, cos(ph2) * 0.06 + (n2.r - 0.5) * 0.22));
        sparkle = pow(n2.b, 14.0) * 2.5;
    } else if (mat < 1.5) {
        // Kaya: çatlaklar koyu, üst yüzeyler yosunlu.
        let tri = textureSampleLevel(noise_tex, samp_level, lp.xy * 0.19 + lp.zz * vec2<f32>(0.13, 0.17), 0.0);
        let fine = textureSampleLevel(noise_tex, samp_level, lp.xy * 0.9 + lp.zx * 0.7, 0.0);
        albedo = albedo * (0.55 + 0.8 * tri.r) * (0.8 + 0.4 * fine.g);
        albedo = albedo * (0.5 + 0.5 * smoothstep(0.2, 0.6, tri.b));
        let algae = smoothstep(0.3, 0.9, n.y) * smoothstep(0.35, 0.65, tri.g);
        albedo = mix(albedo, vec3<f32>(0.11, 0.19, 0.06), algae * 0.75);
    } else if (mat < 2.5) {
        let n2 = textureSampleGrad(noise_tex, samp_repeat, lp.xz * 0.37 + vec2<f32>(0.3, 0.7), dx * 0.37, dy * 0.37);
        trans = 0.7;
        albedo = albedo * (0.8 + 0.4 * n2.r);
    } else {
        trans = 0.3;
        let fine = textureSampleLevel(noise_tex, samp_level, lp.xy * 1.3 + lp.zx * 0.9, 0.0);
        albedo = albedo * (0.75 + 0.5 * fine.r);
    }
    let sun = sun_light(wp);
    let amb = ambient_light(n, wp);
    let ndl = dot(n, -G.sun_dir.xyz);
    var col = albedo * (sun * saturate(ndl) + amb);
    col = col + albedo * sun * saturate(-ndl) * trans;
    col = col + sun * sparkle * saturate(ndl) * 0.12;
    col = apply_fog(col, wp);
    return vec4<f32>(col, 1.0);
}

// --- Su yüzeyi (alttan bakış) ---------------------------------------------------

struct WOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) wpos: vec3<f32>,
};

@vertex
fn vs_surface(@location(0) pos: vec3<f32>) -> WOut {
    var o: WOut;
    o.clip = G.view_proj * vec4<f32>(pos, 1.0);
    o.wpos = pos;
    return o;
}

@fragment
fn fs_surface(in: WOut) -> @location(0) vec4<f32> {
    let wp = in.wpos;
    let t = G.cam_pos.w;
    let a = textureSampleLevel(noise_tex, samp_level, wp.xz * 0.031 + vec2<f32>(t * 0.012, t * 0.007), 0.0).rg;
    let b = textureSampleLevel(noise_tex, samp_level, wp.xz * 0.083 - vec2<f32>(t * 0.019, -t * 0.012), 0.0).gb;
    let slope = (a - vec2<f32>(0.5, 0.5)) * 1.1 + (b - vec2<f32>(0.5, 0.5)) * 0.55;
    let n = normalize(vec3<f32>(slope.x, -1.0, slope.y));
    let v = normalize(wp - G.cam_pos.xyz);
    let cosi = saturate(dot(-v, n));
    // Kritik açının ötesinde yüzey ayna gibidir (tam iç yansıma); içinde gökyüzü görünür.
    let tir = 1.0 - smoothstep(0.6, 0.72, cosi);
    let below = water_radiance(reflect(v, n)) * 1.15;
    let day = 1.0 - G.misc.x;
    let sun_up = pow(saturate(dot(v, -G.sun_dir.xyz)), 90.0);
    let sky = (mix(vec3<f32>(0.3, 0.6, 0.85), vec3<f32>(0.8, 0.93, 1.0), cosi) * (0.15 + 2.2 * day) + G.sun_col.rgb * sun_up * 6.0) * G.sun_dir.w * 0.5;
    var col = mix(sky, below, tir);
    // Dalga tepelerinde ışık sızıntısı.
    col = col + G.sun_col.rgb * G.sun_dir.w * pow(saturate(1.0 - abs(cosi - 0.66) * 9.0), 3.0) * 0.2;
    col = apply_fog(col, wp);
    return vec4<f32>(col, 1.0);
}

// --- Deniz karı: suda asılı ince parçacıklar ---------------------------------------

struct POut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) wpos: vec3<f32>,
    @location(2) bright: f32,
};

@vertex
fn vs_snow(@builtin(vertex_index) vi: u32, @location(0) seed: vec4<f32>) -> POut {
    let t = G.cam_pos.w;
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
    let c = corners[vi];
    let box = vec3<f32>(52.0, G.amb_up.w - G.amb_dn.w + 1.0, 34.0);
    let origin = vec3<f32>(-26.0, G.amb_dn.w, -22.0);
    var p = seed.xyz;
    // Akıntıyla sürüklenme işlemci tarafında toplanır (water_deep.w): akıntı değişince
    // parçacıklar sıçramaz, yalnızca hızlanır ya da yavaşlar.
    p.x = fract(p.x + G.water_deep.w * (0.5 + seed.w));
    p.y = fract(p.y - t * 0.003 * (0.4 + seed.w));
    p.z = fract(p.z + 0.01 * sin(t * 0.2 + seed.y * 30.0));
    let wob = vec3<f32>(sin(t * 0.5 + seed.z * 50.0), cos(t * 0.4 + seed.x * 50.0), sin(t * 0.3 + seed.y * 50.0)) * 0.18;
    let wp = origin + p * box + wob;
    let size = mix(0.012, 0.05, seed.w * seed.w);
    let pos = wp + (G.cam_right.xyz * c.x + G.cam_up.xyz * c.y) * size;
    var o: POut;
    o.clip = G.view_proj * vec4<f32>(pos, 1.0);
    o.uv = c;
    o.wpos = wp;
    o.bright = 0.35 + 0.65 * fract(seed.w * 7.31);
    return o;
}

@fragment
fn fs_snow(in: POut) -> @location(0) vec4<f32> {
    let r = length(in.uv);
    let a = 1.0 - smoothstep(0.0, 1.0, r);
    let lit = sun_light(in.wpos) * 0.6 + ambient_light(vec3<f32>(0.0, 1.0, 0.0), in.wpos) * 0.5;
    // Gece: plankton kendi ışığını saçar.
    let glow = vec3<f32>(0.1, 0.9, 0.75) * G.absorb.w * (0.5 + 0.5 * sin(G.cam_pos.w * 1.3 + in.bright * 40.0));
    let col = (lit * vec3<f32>(0.85, 0.95, 1.0) * 0.55 + glow) * a * a * in.bright * fog_transmittance(in.wpos);
    return vec4<f32>(col, 0.0);
}
