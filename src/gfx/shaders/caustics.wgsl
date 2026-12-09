// Kostik deseni: dalgalı su yüzeyinin ışığı odaklaması.
//
// Yüzey yüksekliği döşenebilir sinüs dalgalarının toplamıdır. Yüzeyden x_s noktasından
// giren ışın tabana x = x_s - d·∇h(x_s) noktasında düşer; bu eşlemenin Jacobian'ı
// (I - d·H) küçüldükçe ışık yoğunlaşır: parlaklık = 1 / |det(I - d·H)|.
// Çıktı: R = keskin kostik, G = geniş ışık hüzmesi maskesi.

struct COut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_caustics(@builtin(vertex_index) i: u32) -> COut {
    var o: COut;
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    o.pos = vec4<f32>(p * 2.0 - vec2<f32>(1.0, 1.0), 0.0, 1.0);
    o.uv = p;
    return o;
}

struct Waves {
    g: vec2<f32>,
    hxx: f32,
    hzz: f32,
    hxz: f32,
};

fn waves(p: vec2<f32>, t: f32, count: i32) -> Waves {
    // Tam sayı dalga vektörleri: desen [0,1]² üzerinde kusursuz döşenir.
    var ks = array<vec3<f32>, 10>(
        vec3<f32>(1.0, 2.0, 0.3), vec3<f32>(2.0, -1.0, 1.7), vec3<f32>(3.0, 1.0, 4.1),
        vec3<f32>(-1.0, 3.0, 2.2), vec3<f32>(2.0, 3.0, 5.3), vec3<f32>(4.0, -1.0, 0.9),
        vec3<f32>(1.0, -4.0, 3.6), vec3<f32>(3.0, -3.0, 1.1), vec3<f32>(5.0, 2.0, 2.9),
        vec3<f32>(-2.0, 5.0, 4.7));
    var w: Waves;
    w.g = vec2<f32>(0.0, 0.0);
    w.hxx = 0.0;
    w.hzz = 0.0;
    w.hxz = 0.0;
    for (var i = 0; i < count; i = i + 1) {
        let kk = ks[i];
        let m = length(kk.xy);
        let k = kk.xy * TAU;
        let amp = 0.0105 / pow(m, 1.35);
        let om = 0.85 * sqrt(m) + 0.2;
        let th = dot(k, p) + om * t + kk.z;
        let c = cos(th);
        let s = sin(th);
        w.g = w.g + amp * k * c;
        w.hxx = w.hxx - amp * k.x * k.x * s;
        w.hzz = w.hzz - amp * k.y * k.y * s;
        w.hxz = w.hxz - amp * k.x * k.y * s;
    }
    return w;
}

fn intensity(p: vec2<f32>, t: f32, d: f32, count: i32) -> f32 {
    var q = p + d * waves(p, t, count).g;
    q = p + d * waves(q, t, count).g;
    let w = waves(q, t, count);
    let det = (1.0 - d * w.hxx) * (1.0 - d * w.hzz) - d * d * w.hxz * w.hxz;
    return 1.0 / max(abs(det), 0.08);
}

@fragment
fn fs_caustics(in: COut) -> @location(0) vec4<f32> {
    let t = G.cam_pos.w;
    let sharp = min(intensity(in.uv, t, 0.42, 10), 7.0);
    let soft = intensity(in.uv + vec2<f32>(0.37, 0.11), t * 0.55, 0.9, 4);
    return vec4<f32>(0.35 + 0.65 * sharp, smoothstep(0.55, 2.4, soft), 0.0, 1.0);
}
