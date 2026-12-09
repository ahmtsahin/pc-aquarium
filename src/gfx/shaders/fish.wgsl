// Balıklar: köşe gölgelendiricisinde yüzme hareketi, parça gölgelendiricisinde
// pullu, ıslak, gümüşi deri.

struct Species {
    swim: vec4<f32>,   // x = kip (0 yanal, 1 dikey, 2 kanat), y = dalga sayısı, z = kuyruk genliği
    env: vec4<f32>,    // genlik zarfı c0, c1, c2; w = dönüş ekseni (vatozda yarı kanat açıklığı)
    fin: vec4<f32>,    // x = yüzgeç dalgası, y = kuyruk gecikmesi, z = göğüs yüzgeci genliği, w = ışık geçirgenliği
    mat: vec4<f32>,    // x = gümüş, y = pürüz, z = yanardönerlik, w = pul kabartısı
    eye: vec4<f32>,    // iris rgb, w = göz bebeği yarıçapı
};

@group(1) @binding(0) var<uniform> S: Species;
@group(1) @binding(1) var albedo_tex: texture_2d<f32>;
@group(1) @binding(2) var detail_tex: texture_2d<f32>;
@group(1) @binding(3) var samp_fish: sampler;

struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) pf: vec2<f32>,     // parça, esneklik
    @location(4) aux: vec3<f32>,
    @location(5) m0: vec4<f32>,     // model matrisinin satırları (3x4)
    @location(6) m1: vec4<f32>,
    @location(7) m2: vec4<f32>,
    @location(8) swim: vec4<f32>,   // faz, efor, bükülme, göğüs yüzgeci fazı
    @location(9) tint: vec4<f32>,   // rgb çarpan, w = vurgu
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) wpos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) part: f32,
    @location(4) aux: vec3<f32>,
    @location(5) tint: vec4<f32>,
};

struct Deformed {
    pos: vec3<f32>,
    nrm: vec3<f32>,
};

fn rot_y(v: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec3<f32>(c * v.x + s * v.z, v.y, -s * v.x + c * v.z);
}

fn rot_x(v: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec3<f32>(v.x, c * v.y - s * v.z, s * v.y + c * v.z);
}

fn deform(p0: vec3<f32>, n0: vec3<f32>, part: f32, flex: f32, aux: vec3<f32>, swim: vec4<f32>) -> Deformed {
    var p = p0;
    var n = n0;
    let phase = swim.x;
    let effort = swim.y;
    let bend = swim.z;
    let pect = swim.w;
    let mode = S.swim.x;

    // Çift yüzgeçler menteşelerinin çevresinde döner.
    if (part > 3.5 && part < 6.5) {
        let side = select(-1.0, 1.0, aux.z >= 0.0);
        let rel = p - aux;
        if (part < 4.5) {
            let a = 0.14 * sin(pect * 0.7 + 1.0) * side;
            p = aux + rot_y(rel, a);
            n = rot_y(n, a);
        } else if (part < 5.5) {
            // Kürek hareketi: uçlar kökü gecikmeyle izler.
            let a = S.fin.z * (0.5 + 0.5 * sin(pect - flex * 1.4)) * side;
            p = aux + rot_y(rel, a);
            n = rot_y(n, a);
        } else {
            let a = S.fin.z * sin(pect - flex * 1.2) * side;
            p = aux + rot_x(rel, a);
            n = rot_x(n, a);
        }
    }

    let s = 0.5 - p.x;
    if (mode < 0.5) {
        // Yanal dalga: genlik baştan kuyruğa büyür.
        let k = S.swim.y;
        let amp = S.swim.z * effort;
        let e = max(S.env.x + S.env.y * s + S.env.z * s * s, 0.0);
        let de = S.env.y + 2.0 * S.env.z * s;
        var ph = k * s - phase;
        if (part > 0.5 && part < 1.5) {
            ph = ph - S.fin.y * flex * flex;
        }
        let sb = s - S.env.w;
        var off = amp * e * sin(ph) + 0.5 * bend * sb * sb;
        let slope = amp * (de * sin(ph) + e * k * cos(ph)) + bend * sb;
        if (part > 1.5 && part < 3.5) {
            off = off + S.fin.x * flex * sin(ph * 1.7 + 1.3) * (0.4 + effort);
        }
        let m = -slope;
        let inv = inverseSqrt(1.0 + m * m);
        let z = p.z;
        p = vec3<f32>(p.x - z * m * inv, p.y, off + z * inv);
        n = vec3<f32>((n.x - n.z * m) * inv, n.y, (n.x * m + n.z) * inv);
    } else if (mode < 1.5) {
        // Balina: kuyruk yukarı aşağı vurur.
        let k = S.swim.y;
        let amp = S.swim.z * effort;
        let e = max(S.env.x + S.env.y * s + S.env.z * s * s, 0.0);
        let de = select(0.0, S.env.y + 2.0 * S.env.z * s, e > 0.0);
        var ph = k * s - phase;
        if (part > 0.5 && part < 1.5) {
            ph = ph - S.fin.y * flex * flex;
        }
        let sb = s - S.env.w;
        // Dönüş bükülmesi yine yanaldır.
        let zoff = 0.5 * bend * sb * sb;
        let off = amp * e * sin(ph);
        let slope = amp * (de * sin(ph) + e * k * cos(ph));
        let m = -slope;
        let inv = inverseSqrt(1.0 + m * m);
        let y = p.y;
        p = vec3<f32>(p.x - y * m * inv, off + y * inv, p.z + zoff);
        n = vec3<f32>((n.x - n.y * m) * inv, (n.x * m + n.y) * inv, n.z);
    } else {
        // Vatoz: kanat çırpma dalgası kökten uca ilerler.
        let half = S.env.w;
        let span = abs(p.z) / half;
        let w = pow(saturate(span), 1.4);
        let ph = phase - span * S.swim.y - s * 0.9;
        let amp = S.swim.z * effort;
        let off = amp * w * sin(ph);
        let dw = 1.4 * pow(max(saturate(span), 0.001), 0.4) / half;
        let dz = amp * (dw * sin(ph) - w * cos(ph) * S.swim.y / half) * sign(p.z);
        p = vec3<f32>(p.x, p.y + off, p.z * (1.0 - 0.1 * w * (0.5 + 0.5 * sin(ph))));
        n = normalize(n - vec3<f32>(0.0, 0.0, dz) * n.y);
    }
    return Deformed(p, n);
}

fn to_world(in: VIn, p: vec3<f32>) -> vec3<f32> {
    let v = vec4<f32>(p, 1.0);
    return vec3<f32>(dot(in.m0, v), dot(in.m1, v), dot(in.m2, v));
}

@vertex
fn vs_main(in: VIn) -> VOut {
    let d = deform(in.pos, in.nrm, in.pf.x, in.pf.y, in.aux, in.swim);
    let wp = to_world(in, d.pos);
    var out: VOut;
    out.clip = G.view_proj * vec4<f32>(wp, 1.0);
    out.wpos = wp;
    out.nrm = normalize(vec3<f32>(dot(in.m0.xyz, d.nrm), dot(in.m1.xyz, d.nrm), dot(in.m2.xyz, d.nrm)));
    out.uv = in.uv;
    out.part = in.pf.x;
    out.aux = in.aux;
    out.tint = in.tint;
    return out;
}

@vertex
fn vs_shadow(in: VIn) -> @builtin(position) vec4<f32> {
    let d = deform(in.pos, in.nrm, in.pf.x, in.pf.y, in.aux, in.swim);
    return G.light_vp * vec4<f32>(to_world(in, d.pos), 1.0);
}

// Teğet uzayı normalini, ekran türevlerinden kurulan çatıyla dünya uzayına taşır.
fn perturb(n: vec3<f32>, dp1: vec3<f32>, dp2: vec3<f32>, duv1: vec2<f32>, duv2: vec2<f32>, tn: vec3<f32>) -> vec3<f32> {
    let dp2perp = cross(dp2, n);
    let dp1perp = cross(n, dp1);
    let t = dp2perp * duv1.x + dp1perp * duv2.x;
    let b = dp2perp * duv1.y + dp1perp * duv2.y;
    let m = max(dot(t, t), dot(b, b));
    if (m < 1e-20) {
        return n;
    }
    let inv = inverseSqrt(m);
    return normalize(t * (inv * tn.x) + b * (inv * tn.y) + n * tn.z);
}

@fragment
fn fs_main(in: VOut) -> @location(0) vec4<f32> {
    let tex = textureSample(albedo_tex, samp_fish, in.uv);
    let det = textureSample(detail_tex, samp_fish, in.uv);
    let micro = textureSample(noise_tex, samp_repeat, in.uv * 11.0);
    let dp1 = dpdx(in.wpos);
    let dp2 = dpdy(in.wpos);
    let duv1 = dpdx(in.uv);
    let duv2 = dpdy(in.uv);

    var n = normalize(in.nrm);
    let v = normalize(G.cam_pos.xyz - in.wpos);
    let l = -G.sun_dir.xyz;
    let is_eye = in.part > 6.5;
    let is_fin = in.part > 0.5 && !is_eye;
    let is_median = in.part > 0.5 && in.part < 3.5;
    // Yüzgeçler ince zarlardır: hangi yüzüne bakılıyorsa normal o yana döner.
    if (is_fin && dot(n, v) < 0.0) {
        n = -n;
    }

    // İnce doku: deri hiçbir yerde tam düzgün değildir.
    var albedo = tex.rgb * in.tint.rgb * (0.93 + 0.14 * micro.r);
    var cover = 1.0;
    var see = 0.0;
    var silver = det.b * S.mat.x;
    var rough = det.a * (0.88 + 0.24 * micro.g);

    if (is_eye) {
        let r = length(in.aux.xy);
        let ang = atan2(in.aux.y, in.aux.x);
        let pupil = S.eye.w;
        let fibre = 0.82 + 0.18 * sin(ang * 41.0 + sin(ang * 9.0) * 1.7);
        let ring = smoothstep(pupil - 0.02, pupil + 0.05, r);
        // İrisin üst yarısı kaş gölgesinde kalır, alt yarısı ışık alır.
        let lid = 0.55 + 0.45 * smoothstep(0.65, -0.5, in.aux.y);
        var e = S.eye.rgb * fibre * lid * mix(0.22, 0.55, smoothstep(pupil, 0.85, r));
        e = mix(vec3<f32>(0.003, 0.003, 0.005), e, ring);
        e = mix(e, vec3<f32>(0.01, 0.009, 0.008), smoothstep(0.76, 0.97, r));
        albedo = e;
        silver = 0.32 * ring * (1.0 - smoothstep(0.74, 0.95, r));
        rough = 0.055;
    } else {
        var tn = vec3<f32>(det.rg * 2.0 - vec2<f32>(1.0, 1.0), 0.0);
        tn.z = sqrt(max(1.0 - dot(tn.xy, tn.xy), 0.04));
        n = perturb(n, dp1, dp2, duv1, duv2, tn);
    }
    if (is_fin) {
        // Zar gerçekten saydamdır; delik delik çizmek yerine arkadaki suyun rengi karıştırılır.
        cover = smoothstep(0.08, 0.3, tex.a);
        see = (1.0 - tex.a) * select(0.3, 0.92, is_median);
    }

    let sun = sun_light(in.wpos);
    let amb = ambient_light(n, in.wpos);
    let ndl = dot(n, l);
    let ndv = saturate(dot(n, v));
    let wrap = saturate((ndl + 0.4) / 1.4);
    var diffuse = albedo * (sun * wrap + amb);
    if (is_fin) {
        // İnce yüzgeçlerin arkasından gelen ışık içinden süzülür.
        diffuse = diffuse + albedo * sun * saturate(-ndl * 0.8 + 0.2) * S.fin.w;
    }

    // Islak deri: keskin bir ıslaklık parlaması ile geniş, yumuşak bir mukus parıltısı.
    let h = normalize(l + v);
    let ndh = saturate(dot(n, h));
    let a = max(rough * rough, 0.003);
    let e1 = min(2.0 / (a * a) - 2.0, 6000.0);
    let e2 = e1 * 0.05 + 6.0;
    let f0 = mix(0.04, 0.62, silver);
    let fres = f0 + (1.0 - f0) * pow(1.0 - saturate(dot(v, h)), 5.0);
    let lobe = ((e1 + 8.0) / (8.0 * PI)) * pow(ndh, e1) * 0.55 + ((e2 + 8.0) / (8.0 * PI)) * pow(ndh, e2) * 0.6;
    let spec = sun * lobe * fres * saturate(ndl * 1.2 + 0.1) * 1.3;

    // Pulların altındaki ayna tabakası çevreyi yansıtır: yukarıya bakan yüzeyler
    // parlak su yüzeyini, aşağıya bakanlar karanlık dibi gösterir.
    let r = reflect(-v, n);
    let env = water_radiance(r) * (0.8 + 0.4 * shaft(in.wpos));
    let fenv = f0 + (1.0 - f0) * pow(1.0 - ndv, 5.0) * 0.4;
    let hue = 0.5 + 0.5 * cos(vec3<f32>(0.0, 2.1, 4.2) + vec3<f32>(ndv * 5.5 + in.uv.x * 8.0 + micro.b * 2.0));
    let irid = mix(vec3<f32>(1.0), 0.6 + 0.8 * hue, S.mat.z * 0.6 * silver);
    let refl = env * fenv * irid * mix(1.0, 1.35, silver);

    var col = diffuse * (1.0 - silver * 0.55) + spec + refl;

    // Fareyle üzerine gelinen balığın çevresi ışıldar.
    col = col + (vec3<f32>(0.45, 0.85, 1.0) * pow(1.0 - ndv, 3.0) * 0.75 + vec3<f32>(0.018, 0.045, 0.06)) * in.tint.w;

    col = apply_fog(col, in.wpos);
    col = mix(col, water_radiance(-v), see);
    return vec4<f32>(col, cover);
}
