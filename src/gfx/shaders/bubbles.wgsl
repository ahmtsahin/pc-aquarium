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
    @location(2) par: vec4<f32>,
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
    let wp = in.pos_r.xyz + (G.cam_right.xyz * c.x * sx + G.cam_up.xyz * c.y * sy) * in.pos_r.w;
    var o: BOut;
    o.clip = G.view_proj * vec4<f32>(wp, 1.0);
    o.uv = c;
    o.wpos = in.pos_r.xyz;
    o.par = in.par;
    return o;
}

@fragment
fn fs_bubble(in: BOut) -> @location(0) vec4<f32> {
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
