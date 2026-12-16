// Baloncuklar (içlerinde bağlantının gittiği ülkenin bayrağı) ve yem taneleri.

@group(1) @binding(0) var flag_tex: texture_2d<f32>;
@group(1) @binding(1) var samp_flag: sampler;

struct BIn {
    @builtin(vertex_index) vi: u32,
    @location(0) pos_r: vec4<f32>,   // xyz = dünya konumu, w = yarıçap
    @location(1) par: vec4<f32>,     // x = bayrak hücresi (-1 yok), y = saydamlık, z = faz, w = tür (0 baloncuk, 1 yem)
};

struct BOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) wpos: vec3<f32>,
    // Tür ve diğer örnek verileri üçgenin tamamında sabit kalmalı.
    // Perspektif enterpolasyonu 2.0 değerini eşik altına yuvarlayabilir.
    @location(2) @interpolate(flat) par: vec4<f32>,
};

@vertex
fn vs_bubble(in: BIn) -> BOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
    let c = corners[in.vi];
    let t = G.cam_pos.w;
    // Yükselen baloncuk hafifçe yassılaşıp titrer.
    let wob = 0.07 * sin(t * 7.0 + in.par.z) * (1.0 - in.par.w);
    let sx = 1.0 + wob;
    let sy = 1.0 - wob;
    let jelly = in.par.w >= 2.0;
    let uv = select(c, c * vec2<f32>(1.44, 2.18) - vec2<f32>(0.0, 1.06), jelly);
    let offset = select(c * vec2<f32>(sx, sy), uv, jelly);
    let wp = in.pos_r.xyz + (G.cam_right.xyz * offset.x + G.cam_up.xyz * offset.y) * in.pos_r.w;
    var o: BOut;
    o.clip = G.view_proj * vec4<f32>(wp, 1.0);
    o.uv = uv;
    o.wpos = in.pos_r.xyz;
    o.par = in.par;
    return o;
}

// Denizanası: çan kasıldıkça gerideki kollar gecikmeli bir dalgayla onu izler.
// par = vurgu, dolu bellek oranı, kasılma evresi, tür.
fn jellyfish(in: BOut) -> vec4<f32> {
    let t = G.cam_pos.w;
    let phase = in.par.z;
    let pulse = sin(phase);
    let width = 0.91 - 0.052 * pulse;
    let height = 0.94 + 0.060 * pulse;
    let tilt = 0.12 * sin(t * 0.68);
    let x = in.uv.x + tilt * in.uv.y;
    let y = in.uv.y - tilt * in.uv.x;
    let u = x / width;
    let v = (y + 0.32) / height;
    let rose = vec3<f32>(1.15, 0.21, 0.78);
    let ice = vec3<f32>(0.32, 1.24, 1.62);
    let light = 0.70 + 0.10 * in.par.x;
    let aa = max(fwidth(u), 0.009);
    var col = vec3<f32>(0.0);
    var alpha = 0.0;

    // İnce dış iplikler ve kıvrımlı, yarı saydam iç kollar.
    let d = 0.20 - y;
    if (d > 0.0) {
        let current = 0.12 * d * sin(2.5 * d - t * 1.3);
        for (var i = 0; i < 13; i++) {
            let k = f32(i) - 6.0;
            let seed = k * 7.8;
            let len = 2.65 + 0.44 * sin(seed) - abs(k) * 0.13;
            let along = d / len;
            let wave = 5.5 * d - t * 2.0 + seed;
            let strand = k * (0.127 - 0.012 * sin(phase - 2.2 * d)) * (1.0 - 0.28 * along)
                + current + (0.04 + 0.06 * along) * sin(wave);
            let arm = abs(k) < 2.5;
            let lace = sin(15.0 * d - t * 2.5 + seed);
            let thick = select(0.011, 0.064 + 0.033 * lace, arm) * (1.0 - saturate(along));
            let dist = abs(x - strand);
            let fade = smoothstep(0.12, 0.5, d) * (1.0 - smoothstep(0.52, 1.0, along));
            let a = (1.0 - smoothstep(thick, thick + aa * 1.4, dist)) * fade;
            let tint = mix(ice, rose, 0.45 + 0.38 * sin(seed + wave * 0.28));
            col += tint * (a * (0.52 + 0.22 * lace) + 0.14 * fade * exp(-dist * 14.0));
            alpha = max(alpha, a * 0.74);
        }
    }

    // Kaburgalar küresel yüzeyi izler. Bellek seviyesi çanı alttan yukarı doldurur.
    let radial = length(vec2<f32>(u, max(v, 0.0)));
    let sc = sqrt(max(0.0, 1.0 - u * u));
    let rim = v + 0.14 * sc + 0.038 * cos(26.0 * u + 0.4 * pulse);
    let edge = min(1.0 - radial, rim);
    let mask = smoothstep(-aa, aa, edge);
    let nz = sqrt(max(0.0, 1.0 - radial * radial));
    let ribs = pow(0.5 + 0.5 * cos(14.0 * atan2(u, nz + 0.001)), 7.0);
    let fill = 1.0 - smoothstep(-0.035, 0.035, v + 0.14 - in.par.y * 1.14 + 0.024 * sin(6.0 * u + t * 2.0));
    let frill = exp(-abs(rim) * 20.0);
    let rimlight = exp(-abs(1.0 - radial) * 21.0);
    let spec = exp(-32.0 * (pow(abs(u + 0.34), 2.0) + pow(abs(v - 0.69), 2.0)));
    let bell = mix(vec3<f32>(0.31, 0.36, 1.12), rose, fill);
    let tissue = bell * (0.45 + 0.40 * fill + 0.2 * ribs) + ice * (0.15 * ribs + 0.78 * rimlight + 0.64 * frill + 0.55 * spec);
    let opacity = mask * (0.54 + 0.22 * fill + 0.20 * (1.0 - nz));
    col = col * (1.0 - opacity) + tissue * opacity + 0.12 * ice * exp(-abs(edge) * 9.0);
    alpha = opacity + alpha * (1.0 - opacity);
    return vec4<f32>(col * light, alpha);
}

@fragment
fn fs_bubble(in: BOut) -> @location(0) vec4<f32> {
    if (in.par.w >= 2.0) {
        return jellyfish(in);
    }
    let d2 = dot(in.uv, in.uv);
    if (d2 > 1.0) {
        discard;
    }
    let d = sqrt(d2);
    let z = sqrt(max(1.0 - d2, 0.0));
    let fwd = cross(G.cam_right.xyz, G.cam_up.xyz);
    let n = normalize(G.cam_right.xyz * in.uv.x + G.cam_up.xyz * in.uv.y + fwd * z);
    let v = normalize(G.cam_pos.xyz - in.wpos);
    let l = -G.sun_dir.xyz;
    let sun = sun_light(in.wpos);
    let amb = ambient_light(n, in.wpos);
    let edge = 1.0 - smoothstep(0.93, 1.0, d);

    if (in.par.w > 0.5) {
        // Yem tanesi: mat, kahverengi bir küre.
        let base = vec3<f32>(0.52, 0.27, 0.09);
        let lit = base * (sun * saturate(dot(n, l) * 0.6 + 0.4) + amb * 1.5);
        let col = apply_fog(lit, in.wpos);
        let a = edge * in.par.y;
        return vec4<f32>(col * a, a);
    }

    // Hava kabarcığı: ortası saydam, kenarı çevreyi yansıtan parlak bir halka.
    let fres = pow(d, 5.0);
    let refl = water_radiance(reflect(-v, n)) * 1.6;
    let h = normalize(l + v);
    let spec = pow(saturate(dot(n, h)), 180.0) * 5.0 + pow(saturate(dot(n, h)), 20.0) * 0.25;
    // Alt kenarda içten yansıyan ikinci, sönük parıltı.
    let inner = pow(saturate(dot(n, normalize(vec3<f32>(-l.x, -l.y, l.z) + v))), 40.0) * 0.5;
    var col = refl * (0.25 + fres) + sun * (spec + inner) * 0.6 + amb * 0.25;
    var a = saturate(0.1 + 0.7 * fres + spec * 0.4 + inner * 0.3);

    if (in.par.x >= 0.0) {
        // Bayrak: kabarcığın içinde, küre yüzeyine hafifçe sarılmış bir disk.
        let fr = 0.76;
        let q = in.uv / fr;
        let qd = length(q);
        let bulge = q * (0.82 + 0.18 * qd * qd);
        let cell = floor(in.par.x + 0.5);
        let cx = cell % 16.0;
        let cy = floor(cell / 16.0);
        let fuv = (vec2<f32>(cx, cy) + vec2<f32>(0.5, 0.5) + vec2<f32>(bulge.x, -bulge.y) * 0.47) / 16.0;
        let ft = textureSampleLevel(flag_tex, samp_flag, fuv, 0.0);
        let fa = (1.0 - smoothstep(0.93, 1.0, qd)) * 0.94 * ft.a;
        let shade = 0.5 + 0.5 * sqrt(max(1.0 - qd * qd * 0.7, 0.0));
        let flit = ft.rgb * (sun * 0.55 + amb * 2.2 + vec3<f32>(0.1)) * shade;
        col = mix(col, flit + sun * spec * 0.6, fa);
        a = max(a, fa);
    }
    col = apply_fog(col, in.wpos);
    a = a * edge * in.par.y;
    return vec4<f32>(col * a, a);
}
