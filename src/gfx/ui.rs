//! Arayüz katmanı: yazı, yuvarlak köşeli paneller ve bayrak simgeleri.
//!
//! `Painter` işlemci tarafında çizim listesini ve harf atlasını hazırlar; `UiGpu` bunları
//! ekran kartına yükleyip çizer. Yazı tipi Windows'un kendi yazı tiplerinden okunur; Linux'ta
//! sistemin yazı tipi kataloğuna (fontconfig) sorulur.

use super::*;
use crate::util::srgb_to_linear;
use std::collections::HashMap;
use wgpu::util::DeviceExt;

pub const GLYPH_ATLAS: u32 = 1024;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct UiVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub col: [f32; 4],
    pub par: [f32; 4],
}

#[derive(Clone, Copy)]
struct Glyph {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    xmin: f32,
    ymin: f32,
    advance: f32,
}

/// sRGB renk (0..1) ve saydamlık.
pub type Color = [f32; 4];

pub fn rgba(hex: u32, a: f32) -> Color {
    [((hex >> 16) & 255) as f32 / 255.0, ((hex >> 8) & 255) as f32 / 255.0, (hex & 255) as f32 / 255.0, a]
}

fn lin(c: Color) -> [f32; 4] {
    [srgb_to_linear(c[0]), srgb_to_linear(c[1]), srgb_to_linear(c[2]), c[3]]
}

#[cfg(windows)]
const REGULAR_FONTS: [(&str, u32); 4] = [("segoeui.ttf", 0), ("arial.ttf", 0), ("tahoma.ttf", 0), ("verdana.ttf", 0)];
#[cfg(windows)]
const BOLD_FONTS: [(&str, u32); 4] = [("seguisb.ttf", 0), ("segoeuib.ttf", 0), ("arialbd.ttf", 0), ("tahomabd.ttf", 0)];

#[cfg(target_os = "macos")]
const REGULAR_FONTS: [(&str, u32); 4] = [
    ("/System/Library/Fonts/Supplemental/Arial.ttf", 0),
    ("/System/Library/Fonts/Supplemental/Verdana.ttf", 0),
    ("/System/Library/Fonts/Supplemental/Tahoma.ttf", 0),
    ("/System/Library/Fonts/LucidaGrande.ttc", 0),
];
#[cfg(target_os = "macos")]
const BOLD_FONTS: [(&str, u32); 4] = [
    ("/System/Library/Fonts/Supplemental/Arial Bold.ttf", 0),
    ("/System/Library/Fonts/Supplemental/Verdana Bold.ttf", 0),
    ("/System/Library/Fonts/Supplemental/Tahoma Bold.ttf", 0),
    ("/System/Library/Fonts/LucidaGrande.ttc", 1),
];

// Linux'ta önce yazı tipi kataloğuna sorulur (bkz. `load_regular`); bunlar, katalog yanıt vermezse
// bakılan bilinen yerlerdir (sırasıyla Debian/Ubuntu, Fedora, Arch, openSUSE).
#[cfg(not(any(windows, target_os = "macos")))]
const REGULAR_FONTS: [(&str, u32); 8] = [
    ("/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", 0),
    ("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 0),
    ("/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf", 0),
    ("/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf", 0),
    ("/usr/share/fonts/liberation-sans-fonts/LiberationSans-Regular.ttf", 0),
    ("/usr/share/fonts/noto/NotoSans-Regular.ttf", 0),
    ("/usr/share/fonts/TTF/DejaVuSans.ttf", 0),
    ("/usr/share/fonts/truetype/DejaVuSans.ttf", 0),
];
#[cfg(not(any(windows, target_os = "macos")))]
const BOLD_FONTS: [(&str, u32); 8] = [
    ("/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf", 0),
    ("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 0),
    ("/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf", 0),
    ("/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf", 0),
    ("/usr/share/fonts/liberation-sans-fonts/LiberationSans-Bold.ttf", 0),
    ("/usr/share/fonts/noto/NotoSans-Bold.ttf", 0),
    ("/usr/share/fonts/TTF/DejaVuSans-Bold.ttf", 0),
    ("/usr/share/fonts/truetype/DejaVuSans-Bold.ttf", 0),
];
/// Bu kadar kare boyunca yeni harf gerekmezse yazı tipleri bellekten atılır.
const FONT_IDLE_FRAMES: u32 = 900;

/// Arka planda yüklenen yazı tipleri: (normal, kalın, kalın da istenmiş miydi).
type Loaded = (Option<fontdue::Font>, Option<fontdue::Font>, bool);

pub struct Painter {
    /// Yazı tipleri yalnızca yeni bir harf çizilecekken bellekte durur. Çizilmiş harfler
    /// atlasta kaldığı için olağan çalışmada yazı tipine yeniden gerek olmaz; her biri
    /// onlarca megabayt tutan yazı tipleri bir süre sonra bırakılır.
    regular: Option<fontdue::Font>,
    bold: Option<fontdue::Font>,
    available: bool,
    idle: u32,
    /// Kalın yazı tipi hiç istendi mi (yeniden yüklenirken o da yüklensin diye) ve var mı?
    wants_bold: bool,
    no_bold: bool,
    /// Yazı tipleri en az bir kez bırakıldı mı? İlk yükleme (açılışta) beklenir; sonrakiler arka
    /// planda yapılır, çünkü diskten yazı tipi okumak kareyi 20-30 ms geciktirir ve balıklar bir
    /// an takılır. Yazı tipi gelene kadar (bir iki kare) yeni harfler çizilmez.
    dropped: bool,
    loading: Option<std::sync::mpsc::Receiver<Loaded>>,
    /// Kaç kare boyunca yeni harf gerekmezse yazı tipleri bırakılır (tanılama için değiştirilebilir).
    idle_limit: u32,
    /// Tanılama: yazı tipleri kaç kez arka planda yeniden yüklendi.
    pub reloads: u32,
    /// (boyut, kalın) → satırın taban çizgisi yüksekliği.
    ascents: HashMap<(u32, bool), f32>,
    glyphs: HashMap<(char, u32, bool), Glyph>,
    atlas: Vec<u8>,
    pub atlas_dirty: bool,
    pen_x: u32,
    pen_y: u32,
    row_h: u32,
    pub verts: Vec<UiVertex>,
}

pub fn load_font(specs: &[(&str, u32)]) -> Option<fontdue::Font> {
    #[cfg(windows)]
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_string());
    for &(name, collection_index) in specs {
        #[cfg(windows)]
        let path = std::path::Path::new(&windir).join("Fonts").join(name);
        #[cfg(not(windows))]
        let path = std::path::Path::new(name);
        if let Ok(bytes) = std::fs::read(path) {
            let settings = fontdue::FontSettings { collection_index, ..fontdue::FontSettings::default() };
            if let Ok(font) = fontdue::Font::from_bytes(bytes, settings) {
                return Some(font);
            }
        }
    }
    None
}

/// Linux: sistemin genel amaçlı yazı tipi (bkz. `sys::linux::system_font`).
#[cfg(target_os = "linux")]
fn load_system(bold: bool) -> Option<fontdue::Font> {
    let (path, collection_index) = crate::sys::linux::system_font(bold)?;
    let bytes = std::fs::read(path).ok()?;
    fontdue::Font::from_bytes(bytes, fontdue::FontSettings { collection_index, ..fontdue::FontSettings::default() }).ok()
}

/// Arayüzün olağan yazı tipi.
fn load_regular() -> Option<fontdue::Font> {
    #[cfg(target_os = "linux")]
    if let Some(font) = load_system(false) {
        return Some(font);
    }
    load_font(&REGULAR_FONTS)
}

/// Arayüzün kalın yazı tipi; yoksa `None` (kalın yerine de olağanı kullanılır).
fn load_bold() -> Option<fontdue::Font> {
    // Linux'ta olağan yazı tipi katalogdan geldiyse kalını da oradan gelir: iki ayrı ailenin
    // harfleri yan yana durmasın.
    #[cfg(target_os = "linux")]
    if crate::sys::linux::system_font(false).is_some() {
        return load_system(true);
    }
    load_font(&BOLD_FONTS)
}

/// Yazı tipinde bulunmayan yukarı ve aşağı ok: (ölçüler, kapsama resmi). Noto Sans ve Ubuntu gibi
/// yazı tiplerinde bu iki işaret yoktur; yazı tipi yerlerine boş kutu verir. Çizilen ok taban
/// çizgisine oturur ve aşağı yukarı rakamların boyundadır.
fn drawn_arrow(ch: char, px: u32, bold: bool) -> Option<(fontdue::Metrics, Vec<u8>)> {
    let down = match ch {
        '↑' => false,
        '↓' => true,
        _ => return None,
    };
    let em = px as f32;
    let stroke = (em * if bold { 0.14 } else { 0.09 }).round().max(1.0);
    let height = (em * 0.76).round() as usize;
    // Gövde piksellere tam otursun diye genişlik, çizginin kalınlığı tekse tek, çiftse çifttir.
    let mut width = (em * 0.58).round() as usize;
    width += (width + stroke as usize) % 2;
    // Kollar gövdeden incedir; yoksa küçük boylarda okun başı gövdeyi yutar.
    let (half, arm) = (stroke * 0.5, (stroke * 0.35).max(0.5));
    let mut bitmap = Vec::with_capacity(width * height);
    for row in 0..height {
        // Okun ucuna uzaklık: aşağı ok, yukarı okun baş aşağı duranıdır.
        let y = if down { height - 1 - row } else { row } as f32 + 0.5;
        for col in 0..width {
            let x = (col as f32 + 0.5 - width as f32 * 0.5).abs();
            let stem = half - x;
            // Uçtan iki yana 45 derece inen kollar.
            let arms = arm - (y - x - arm * std::f32::consts::SQRT_2).abs() * std::f32::consts::FRAC_1_SQRT_2;
            bitmap.push(((stem.max(arms) + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    let side = (em * 0.06).round().max(1.0);
    let metrics = fontdue::Metrics { xmin: side as i32, width, height, advance_width: width as f32 + side * 2.0, ..Default::default() };
    Some((metrics, bitmap))
}

/// Loads the bold font (or regular fallback) used for flag badges.
pub fn load_badge_font() -> Option<fontdue::Font> {
    load_bold().or_else(load_regular)
}

impl Default for Painter {
    fn default() -> Self {
        Self::new()
    }
}

impl Painter {
    pub fn new() -> Painter {
        let regular = load_regular();
        Painter {
            available: regular.is_some(),
            regular,
            bold: None,
            idle: 0,
            wants_bold: false,
            no_bold: false,
            dropped: false,
            loading: None,
            idle_limit: std::env::var("PC_AQUARIUM_FONT_IDLE").ok().and_then(|v| v.parse().ok()).unwrap_or(FONT_IDLE_FRAMES),
            reloads: 0,
            ascents: HashMap::new(),
            glyphs: HashMap::new(),
            atlas: vec![0; (GLYPH_ATLAS * GLYPH_ATLAS) as usize],
            atlas_dirty: true,
            pen_x: 1,
            pen_y: 1,
            row_h: 0,
            verts: Vec::new(),
        }
    }

    pub fn has_font(&self) -> bool {
        self.available
    }

    pub fn atlas(&self) -> &[u8] {
        &self.atlas
    }

    pub fn begin(&mut self) {
        self.verts.clear();
        // Arka planda yüklenen yazı tipleri geldiyse yerine konur.
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Ok((regular, bold, asked_bold)) => {
                    self.loading = None;
                    self.idle = 0;
                    self.reloads += 1;
                    if regular.is_some() {
                        self.regular = regular;
                    }
                    if asked_bold {
                        self.no_bold = bold.is_none();
                        self.bold = bold;
                    }
                    // Yazı tipi dosyası ortadan kalktıysa her karede yeniden denenmez.
                    self.available = self.regular.is_some();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.loading = None,
            }
        }
        self.idle += 1;
        if self.idle > self.idle_limit && self.loading.is_none() && (self.regular.is_some() || self.bold.is_some()) {
            self.regular = None;
            self.bold = None;
            self.dropped = true;
        }
    }

    /// Yazı tipini verir. Açılışta diskten yüklenmesi beklenir; sonradan bırakılmışsa arka planda
    /// yüklenir ve gelene kadar `None` döner (o harf bir iki kare sonra çizilir).
    fn font(&mut self, bold: bool) -> Option<&fontdue::Font> {
        if !self.available {
            return None;
        }
        self.idle = 0;
        self.wants_bold |= bold;
        let need_regular = self.regular.is_none();
        let need_bold = bold && self.bold.is_none() && !self.no_bold;
        if need_regular || need_bold {
            if self.dropped {
                if self.loading.is_none() {
                    let (tx, rx) = std::sync::mpsc::channel::<Loaded>();
                    let with_bold = self.wants_bold && self.bold.is_none() && !self.no_bold;
                    let spawned = std::thread::Builder::new().name("fonts".into()).spawn(move || {
                        let regular = if need_regular { load_regular() } else { None };
                        let bold = if with_bold { load_bold() } else { None };
                        let _ = tx.send((regular, bold, with_bold));
                    });
                    if spawned.is_ok() {
                        self.loading = Some(rx);
                    } else {
                        // İş parçacığı açılamadıysa eskisi gibi burada yüklenir.
                        self.dropped = false;
                    }
                }
                if self.dropped {
                    return None;
                }
            }
            if need_regular {
                self.regular = load_regular();
            }
            if need_bold {
                self.bold = load_bold();
                self.no_bold = self.bold.is_none();
            }
        }
        if bold && self.bold.is_some() {
            return self.bold.as_ref();
        }
        self.regular.as_ref()
    }

    fn ascent(&mut self, size: u32, bold: bool) -> Option<f32> {
        if let Some(a) = self.ascents.get(&(size, bold)) {
            return Some(*a);
        }
        let a = self.font(bold)?.horizontal_line_metrics(size as f32)?.ascent;
        self.ascents.insert((size, bold), a);
        Some(a)
    }

    fn glyph(&mut self, ch: char, px: u32, bold: bool) -> Option<Glyph> {
        if let Some(g) = self.glyphs.get(&(ch, px, bold)) {
            return Some(*g);
        }
        let font = self.font(bold)?;
        let own = if font.has_glyph(ch) { None } else { drawn_arrow(ch, px, bold) };
        let (metrics, bitmap) = own.unwrap_or_else(|| font.rasterize(ch, px as f32));
        let (w, h) = (metrics.width as u32, metrics.height as u32);
        if self.pen_x + w + 1 > GLYPH_ATLAS {
            self.pen_x = 1;
            self.pen_y += self.row_h + 1;
            self.row_h = 0;
        }
        if self.pen_y + h + 1 > GLYPH_ATLAS {
            // Atlas doldu: baştan başla (olağan kullanımda olmaz).
            self.glyphs.clear();
            self.atlas.iter_mut().for_each(|p| *p = 0);
            self.pen_x = 1;
            self.pen_y = 1;
            self.row_h = 0;
        }
        let g = Glyph { x: self.pen_x, y: self.pen_y, w, h, xmin: metrics.xmin as f32, ymin: metrics.ymin as f32, advance: metrics.advance_width };
        for row in 0..h {
            let dst = ((self.pen_y + row) * GLYPH_ATLAS + self.pen_x) as usize;
            let src = (row * w) as usize;
            self.atlas[dst..dst + w as usize].copy_from_slice(&bitmap[src..src + w as usize]);
        }
        self.pen_x += w + 1;
        self.row_h = self.row_h.max(h);
        self.atlas_dirty = true;
        self.glyphs.insert((ch, px, bold), g);
        Some(g)
    }

    pub fn measure(&mut self, px: f32, bold: bool, text: &str) -> f32 {
        let size = px.round().max(6.0) as u32;
        let mut w = 0.0;
        for ch in text.chars() {
            if let Some(g) = self.glyph(ch, size, bold) {
                w += g.advance;
            }
        }
        w
    }

    /// Satır yüksekliği (piksel).
    pub fn line_height(&self, px: f32) -> f32 {
        (px * 1.32).round()
    }

    /// (x, y) satır kutusunun sol üst köşesidir. Yazının genişliğini döndürür.
    pub fn text(&mut self, x: f32, y: f32, px: f32, bold: bool, color: Color, text: &str) -> f32 {
        let size = px.round().max(6.0) as u32;
        let Some(ascent) = self.ascent(size, bold) else { return 0.0 };
        let baseline = (y + (self.line_height(px) - size as f32 * 1.18) * 0.5 + ascent).round();
        let col = lin(color);
        let mut pen = x.round();
        let inv = 1.0 / GLYPH_ATLAS as f32;
        for ch in text.chars() {
            let Some(g) = self.glyph(ch, size, bold) else { continue };
            if g.w > 0 && g.h > 0 {
                let x0 = (pen + g.xmin).round();
                let y0 = baseline - g.ymin - g.h as f32;
                let (x1, y1) = (x0 + g.w as f32, y0 + g.h as f32);
                let (u0, v0) = (g.x as f32 * inv, g.y as f32 * inv);
                let (u1, v1) = ((g.x + g.w) as f32 * inv, (g.y + g.h) as f32 * inv);
                self.quad([x0, y0, x1, y1], [u0, v0, u1, v1], col, [1.0, 0.0, 0.0, 0.0], None);
            }
            pen += g.advance;
        }
        pen - x.round()
    }

    /// Gölgeli yazı: açık renkli su üstünde de okunur.
    pub fn text_shadow(&mut self, x: f32, y: f32, px: f32, bold: bool, color: Color, text: &str) -> f32 {
        let shadow = [0.0, 0.02, 0.05, 0.6 * color[3]];
        self.text(x + 1.0, y + 1.5, px, bold, shadow, text);
        self.text(x, y, px, bold, color, text)
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
        let (hw, hh) = (w * 0.5, h * 0.5);
        // Kenar yumuşatması için bir piksel dışa taşır.
        let p = 1.0;
        self.quad([x - p, y - p, x + w + p, y + h + p], [-hw - p, -hh - p, hw + p, hh + p], lin(color), [0.0, radius, hw, hh], None);
    }

    /// Atlastaki bir hücreyi çizer; `round` ise daire biçiminde kırpar.
    pub fn image(&mut self, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], color: Color, round: bool) {
        if round {
            self.quad([x, y, x + w, y + h], uv, color, [3.0, 0.0, 0.0, 0.0], Some([-1.0, -1.0, 1.0, 1.0]));
        } else {
            self.quad([x, y, x + w, y + h], uv, color, [2.0, 0.0, 0.0, 0.0], None);
        }
    }

    fn quad(&mut self, r: [f32; 4], uv: [f32; 4], col: [f32; 4], par: [f32; 4], local: Option<[f32; 4]>) {
        let corner = |cx: usize, cy: usize| -> UiVertex {
            let mut p = par;
            if let Some(l) = local {
                p[2] = l[cx * 2];
                p[3] = l[cy * 2 + 1];
            }
            UiVertex { pos: [r[cx * 2], r[cy * 2 + 1]], uv: [uv[cx * 2], uv[cy * 2 + 1]], col, par: p }
        };
        let (a, b, c, d) = (corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1));
        self.verts.extend_from_slice(&[a, b, c, a, c, d]);
    }
}

pub struct UiGpu {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    glyph_tex: wgpu::Texture,
    vbuf: DynBuffer,
    count: u32,
}

impl UiGpu {
    pub fn new(gpu: &Gpu, out_format: wgpu::TextureFormat, image_view: &wgpu::TextureView) -> UiGpu {
        let device = &gpu.device;
        let f = wgpu::ShaderStages::FRAGMENT;
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui bgl"),
            entries: &[bgl_uniform(0, wgpu::ShaderStages::VERTEX | f), bgl_texture(1, f), bgl_texture(2, f), bgl_sampler(3, f, false)],
        });
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ui uniform"),
            contents: bytemuck::cast_slice(&[1.0f32, 1.0, 1.0, 1.0]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let glyph_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glyph atlas"),
            size: wgpu::Extent3d { width: GLYPH_ATLAS, height: GLYPH_ATLAS, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let samp = sampler(device, "ui sampler", false, 1);
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui"),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view(&glyph_tex)) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(image_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&samp) },
            ],
        });
        let module = shader(device, "ui", &[SH_UI]);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("ui layout"), bind_group_layouts: &[&bgl], push_constant_ranges: &[] });
        let attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4];
        let pipeline = super::pipeline(
            device,
            PipeDesc {
                label: "ui",
                layout: &layout,
                module: &module,
                vs: "vs_ui",
                fs: Some("fs_ui"),
                buffers: &[wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<UiVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &attrs }],
                targets: &[color_target(out_format, Some(wgpu::BlendState::ALPHA_BLENDING))],
                depth: None,
                samples: 1,
                alpha_to_coverage: false,
            },
        );
        UiGpu { pipeline, bind_group, uniform, glyph_tex, vbuf: DynBuffer::new(device, "ui verts", 48 * 6 * 256), count: 0 }
    }

    pub fn upload(&mut self, gpu: &Gpu, painter: &mut Painter, w: u32, h: u32) {
        if painter.atlas_dirty {
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &self.glyph_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                painter.atlas(),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(GLYPH_ATLAS), rows_per_image: Some(GLYPH_ATLAS) },
                wgpu::Extent3d { width: GLYPH_ATLAS, height: GLYPH_ATLAS, depth_or_array_layers: 1 },
            );
            painter.atlas_dirty = false;
        }
        let (wf, hf) = (w.max(1) as f32, h.max(1) as f32);
        gpu.queue.write_buffer(&self.uniform, 0, bytemuck::cast_slice(&[wf, hf, 1.0 / wf, 1.0 / hf]));
        self.count = painter.verts.len() as u32;
        self.vbuf.write(&gpu.device, &gpu.queue, bytemuck::cast_slice(&painter.verts));
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.count == 0 {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, self.vbuf.buf.slice(..));
        pass.draw(0..self.count, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_fonts_come_back_without_blocking_a_frame() {
        let mut painter = Painter::new();
        if !painter.has_font() {
            return;
        }
        // Açılışta yazı tipi beklenir: ilk karede yazı eksiksiz çizilir.
        painter.begin();
        assert!(painter.measure(16.0, false, "Abc") > 10.0);
        assert!(painter.measure(16.0, true, "Abc") > 10.0);
        // Uzun süre yeni harf gerekmezse yazı tipleri bırakılır; çizilmiş harfler atlasta kalır.
        for _ in 0..FONT_IDLE_FRAMES + 2 {
            painter.begin();
        }
        assert!(painter.regular.is_none() && painter.bold.is_none() && painter.dropped);
        assert!(painter.measure(16.0, false, "Abc") > 10.0, "atlastaki harfler yazı tipi olmadan da ölçülmeli");
        assert!(painter.regular.is_none(), "atlastaki harfler için yazı tipi yüklenmemeli");
        // Yeni bir harf istenince yükleme arka planda başlar; o kare beklemez.
        assert_eq!(painter.measure(16.0, false, "Q"), 0.0);
        assert!(painter.loading.is_some());
        let started = std::time::Instant::now();
        let mut width = 0.0;
        while width == 0.0 && started.elapsed() < std::time::Duration::from_secs(5) {
            std::thread::sleep(std::time::Duration::from_millis(5));
            painter.begin();
            width = painter.measure(16.0, false, "Q");
        }
        assert!(width > 5.0, "yazı tipi arka planda yüklenip yerine konmalıydı");
        assert!(painter.loading.is_none() && painter.regular.is_some());
        // Kalın yazı tipi de daha önce istendiği için onunla birlikte yüklenmiştir.
        assert!(painter.bold.is_some() || painter.no_bold);
    }

    #[test]
    fn a_drawn_arrow_points_its_way_at_every_size() {
        for px in 6..=60 {
            for bold in [false, true] {
                let (up, picture) = drawn_arrow('↑', px, bold).unwrap();
                let (down, flipped) = drawn_arrow('↓', px, bold).unwrap();
                assert_eq!(up, down);
                assert_eq!(picture.len(), up.width * up.height);
                // Taban çizgisine oturur ve kendi genişliğine sığar.
                assert_eq!(up.ymin, 0);
                assert!(up.xmin as f32 + up.width as f32 <= up.advance_width);
                let rows: Vec<&[u8]> = picture.chunks(up.width).collect();
                // Sağı solunun, aşağı ok da yukarı okun aynasıdır.
                assert!(rows.iter().all(|row| row.iter().eq(row.iter().rev())));
                assert!(rows.iter().rev().copied().flatten().eq(flipped.iter()));
                // Gövde boydan boya tam renktir; kollar üst yarıda gövdeden geniştir.
                assert!(rows.iter().all(|row| row[up.width / 2] == 255), "{px} {bold}");
                let ink = |row: &[u8]| row.iter().map(|v| *v as u32).sum::<u32>();
                assert!(rows[1..up.height / 2 + 1].iter().any(|row| ink(row) > ink(rows[up.height - 1])), "{px} {bold}");
            }
        }
        assert!(drawn_arrow('A', 13, true).is_none());
    }

    #[test]
    fn arrows_missing_in_the_font_are_drawn_instead_of_empty_boxes() {
        // Okları olmayan bir yazı tipi (ilk kurulu olan). Hiçbiri yoksa denenecek bir şey de yoktur.
        #[cfg(windows)]
        let without = [("verdana.ttf", 0), ("wingding.ttf", 0)];
        #[cfg(target_os = "macos")]
        let without = [("/System/Library/Fonts/Supplemental/Verdana.ttf", 0), ("/System/Library/Fonts/Supplemental/Wingdings.ttf", 0)];
        #[cfg(not(any(windows, target_os = "macos")))]
        let without = [("/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", 0), ("/usr/share/fonts/truetype/ubuntu/Ubuntu[wdth,wght].ttf", 0)];
        let Some(font) = load_font(&without).filter(|f| !f.has_glyph('↑') && !f.has_glyph('↓')) else { return };
        let letter = font.metrics('A', 20.0);
        let mut painter = Painter { regular: Some(font), bold: None, no_bold: true, available: true, ..Painter::new() };
        for ch in ['↑', '↓'] {
            let g = painter.glyph(ch, 20, false).unwrap();
            let (metrics, picture) = drawn_arrow(ch, 20, false).unwrap();
            assert_eq!((g.w as usize, g.h as usize, g.advance), (metrics.width, metrics.height, metrics.advance_width));
            let row = |y: u32| &painter.atlas[((g.y + y) * GLYPH_ATLAS + g.x) as usize..][..g.w as usize];
            assert!((0..g.h).flat_map(|y| row(y).iter()).eq(picture.iter()));
        }
        // Öteki harfler yazı tipinden gelir.
        let g = painter.glyph('A', 20, false).unwrap();
        assert_eq!((g.w as usize, g.h as usize), (letter.width, letter.height));
    }
}
