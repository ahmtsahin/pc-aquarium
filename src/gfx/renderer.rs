//! Kare çizimi: kostik → gölge → sahne (MSAA) → bloom → son işleme → arayüz.

use super::fishdraw::{FishDraw, FishInstance};
use super::ui::{Painter, UiGpu};
use super::*;
use crate::fish::SpeciesAssets;
use crate::scene::env::{SceneVertex, Scenery};
use crate::util::{fbm2_tile, to_u8, Rng};
use wgpu::util::DeviceExt;

pub const FLAG_ATLAS: u32 = 1024;
pub const FLAG_CELL: u32 = 64;
const BLOOM_LEVELS: usize = 5;
const SNOW_COUNT: u32 = 1600;

/// bubbles.wgsl'deki örnek girdisi (32 bayt).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct BubbleInstance {
    /// xyz = konum, w = yarıçap
    pub pos_r: [f32; 4],
    /// Bayrak hücresi, saydamlık, faz, tür (0 baloncuk, 1 yem).
    /// Denizanası için vurgu, bellek oranı, faz, tür (2).
    pub par: [f32; 4],
}

pub struct Frame<'a> {
    pub globals: Globals,
    pub fish: &'a [Vec<FishInstance>],
    pub bubbles: &'a [BubbleInstance],
}

struct Targets {
    w: u32,
    h: u32,
    hdr_ms: wgpu::TextureView,
    depth_ms: wgpu::TextureView,
    hdr: wgpu::TextureView,
    bloom: Vec<wgpu::TextureView>,
    /// [0] = sahne, [i + 1] = bloom[i]
    bloom_src: Vec<wgpu::BindGroup>,
    post_bg: wgpu::BindGroup,
}

pub struct Renderer {
    pub out_format: wgpu::TextureFormat,
    /// Çıktının (pencerenin) piksel boyutu; iç çizim boyutu bundan küçük olabilir.
    out: (u32, u32),
    globals_buf: wgpu::Buffer,
    globals_bg: wgpu::BindGroup,
    scene_bg: wgpu::BindGroup,
    caustic_view: wgpu::TextureView,
    shadow_view: wgpu::TextureView,
    post_bgl: wgpu::BindGroupLayout,
    bloom_bgl: wgpu::BindGroupLayout,
    samp_clamp: wgpu::Sampler,
    targets: Targets,
    caustic_pl: wgpu::RenderPipeline,
    background_pl: wgpu::RenderPipeline,
    scenery_pl: wgpu::RenderPipeline,
    scenery_shadow_pl: wgpu::RenderPipeline,
    surface_pl: wgpu::RenderPipeline,
    snow_pl: wgpu::RenderPipeline,
    bubble_pl: wgpu::RenderPipeline,
    bright_pl: wgpu::RenderPipeline,
    down_pl: wgpu::RenderPipeline,
    up_pl: wgpu::RenderPipeline,
    post_pl: wgpu::RenderPipeline,
    scenery_vb: wgpu::Buffer,
    scenery_ib: wgpu::Buffer,
    scenery_count: u32,
    floor_count: u32,
    surface_vb: wgpu::Buffer,
    snow_vb: wgpu::Buffer,
    bubbles: DynBuffer,
    bubble_count: u32,
    bubble_bg: wgpu::BindGroup,
    flags_tex: wgpu::Texture,
    pub fish: FishDraw,
    pub ui: UiGpu,
}

fn noise_pixels(size: u32) -> Vec<u8> {
    let mut px = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let (u, v) = (x as f32 / size as f32, y as f32 / size as f32);
            let i = ((y * size + x) * 4) as usize;
            px[i] = to_u8(fbm2_tile(u * 8.0, v * 8.0, 8, 5, 11));
            px[i + 1] = to_u8(fbm2_tile(u * 8.0, v * 8.0, 8, 5, 57));
            px[i + 2] = to_u8(fbm2_tile(u * 16.0, v * 16.0, 16, 4, 93));
            px[i + 3] = to_u8(fbm2_tile(u * 4.0, v * 4.0, 4, 4, 131));
        }
    }
    px
}

fn fullscreen_pass<'a>(enc: &'a mut wgpu::CommandEncoder, label: &str, target: &wgpu::TextureView, clear: bool) -> wgpu::RenderPass<'a> {
    enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            resolve_target: None,
            ops: wgpu::Operations { load: if clear { wgpu::LoadOp::Clear(wgpu::Color::BLACK) } else { wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
    })
}

impl Renderer {
    #[allow(clippy::too_many_arguments)]
    pub fn new(gpu: &Gpu, out_format: wgpu::TextureFormat, w: u32, h: u32, assets: &[SpeciesAssets], scenery: &Scenery, flags_rgba: &[u8]) -> Renderer {
        let device = &gpu.device;
        let vf = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let f = wgpu::ShaderStages::FRAGMENT;

        // --- Ortak kaynaklar ------------------------------------------------
        let globals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("globals bgl"), entries: &[bgl_uniform(0, vf)] });
        let scene_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scene bgl"),
            entries: &[bgl_uniform(0, vf), bgl_texture(1, f), bgl_sampler(2, f, false), bgl_depth(3, f, false), bgl_sampler(4, f, true), bgl_texture(5, f), bgl_sampler(6, f, false)],
        });
        let caustic_tex = target_texture(device, "caustics", CAUSTIC_SIZE, CAUSTIC_SIZE, wgpu::TextureFormat::Rg16Float, 1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let shadow_tex = target_texture(device, "shadow", SHADOW_SIZE, SHADOW_SIZE, DEPTH_FORMAT, 1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let caustic_view = view(&caustic_tex);
        let shadow_view = view(&shadow_tex);
        let noise_base = noise_pixels(256);
        let noise_mips = crate::fish::texgen::mip_chain(&noise_base, 256, false);
        let noise_tex = texture_rgba8(device, &gpu.queue, "noise", 256, false, &noise_mips);
        let samp_repeat = sampler(device, "repeat", true, gpu.anisotropy(4));
        // Düzeyi açıkça verilen okumalar (`textureSampleLevel`) bu örnekleyiciyle yapılır: `samp_repeat`
        // ile aynıdır, yalnız eşyönsüz süzmesi (anisotropy) kapalıdır. Bu okumalarda türev olmadığı
        // için ekran kartları eşyönsüz süzmeyi zaten uygulamaz. Mesa'nın yazılım çizicisi (llvmpipe)
        // ise 25.0'dan önce uygular; komşu piksellerin koordinatları birbirinden uzaksa (ışık
        // hüzmelerinde hep öyledir) tek karenin çizimi bir dakikayı bulur.
        let samp_level = sampler(device, "repeat level", true, 1);
        let samp_clamp = sampler(device, "clamp", false, 1);
        let samp_shadow = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let globals_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals"),
            layout: &globals_bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals_buf.as_entire_binding() }],
        });
        let scene_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("scene"),
            layout: &scene_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&caustic_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&samp_repeat) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&shadow_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&samp_shadow) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&view(&noise_tex)) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(&samp_level) },
            ],
        });

        crate::sys::memory_mark("  çizici: ortak dokular", "  renderer: shared textures");
        // --- Bayrak atlası ve baloncuklar -----------------------------------
        let flags_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flags"),
            size: wgpu::Extent3d { width: FLAG_ATLAS, height: FLAG_ATLAS, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        write_rgba8(&gpu.queue, &flags_tex, 0, 0, 0, FLAG_ATLAS, FLAG_ATLAS, flags_rgba);
        let flags_view = view(&flags_tex);
        let bubble_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("bubble bgl"), entries: &[bgl_texture(0, f), bgl_sampler(1, f, false)] });
        let bubble_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bubbles"),
            layout: &bubble_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&flags_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&samp_clamp) },
            ],
        });

        // --- Boru hatları -----------------------------------------------------
        let layout = |label: &str, groups: &[&wgpu::BindGroupLayout]| device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(label), bind_group_layouts: groups, push_constant_ranges: &[] });
        let globals_layout = layout("globals", &[&globals_bgl]);
        let scene_layout = layout("scene", &[&scene_bgl]);
        let bubble_layout = layout("bubbles", &[&scene_bgl, &bubble_bgl]);

        let caustic_mod = shader(device, "caustics", &[SH_COMMON, SH_CAUSTICS]);
        let env_mod = shader(device, "env", &[SH_COMMON, SH_SCENE, SH_ENV]);
        let bubble_mod = shader(device, "bubbles", &[SH_COMMON, SH_SCENE, SH_BUBBLES]);
        let post_mod = shader(device, "post", &[SH_COMMON, SH_SCENE, SH_POST]);
        let bloom_mod = shader(device, "bloom", &[SH_BLOOM]);

        let caustic_pl = pipeline(
            device,
            PipeDesc {
                label: "caustics",
                layout: &globals_layout,
                module: &caustic_mod,
                vs: "vs_caustics",
                fs: Some("fs_caustics"),
                buffers: &[],
                targets: &[color_target(wgpu::TextureFormat::Rg16Float, None)],
                depth: None,
                samples: 1,
                alpha_to_coverage: false,
            },
        );
        let scene_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32x4];
        let scene_buffers = [wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<SceneVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &scene_attrs }];
        let hdr_opaque = [color_target(HDR_FORMAT, None)];
        let background_pl = pipeline(
            device,
            PipeDesc {
                label: "background",
                layout: &scene_layout,
                module: &env_mod,
                vs: "vs_fullscreen",
                fs: Some("fs_background"),
                buffers: &[],
                targets: &hdr_opaque,
                depth: Some(depth_state(false, wgpu::CompareFunction::Equal)),
                samples: SAMPLES,
                alpha_to_coverage: false,
            },
        );
        let scenery_pl = pipeline(
            device,
            PipeDesc {
                label: "scenery",
                layout: &scene_layout,
                module: &env_mod,
                vs: "vs_scenery",
                fs: Some("fs_scenery"),
                buffers: &scene_buffers,
                targets: &hdr_opaque,
                depth: Some(depth_state(true, wgpu::CompareFunction::Less)),
                samples: SAMPLES,
                alpha_to_coverage: false,
            },
        );
        let scenery_shadow_pl = pipeline(
            device,
            PipeDesc {
                label: "scenery shadow",
                layout: &globals_layout,
                module: &env_mod,
                vs: "vs_scenery_shadow",
                fs: None,
                buffers: &scene_buffers,
                targets: &[],
                depth: Some(shadow_depth_state()),
                samples: 1,
                alpha_to_coverage: false,
            },
        );
        let pos_attrs = wgpu::vertex_attr_array![0 => Float32x3];
        let surface_pl = pipeline(
            device,
            PipeDesc {
                label: "surface",
                layout: &scene_layout,
                module: &env_mod,
                vs: "vs_surface",
                fs: Some("fs_surface"),
                buffers: &[wgpu::VertexBufferLayout { array_stride: 12, step_mode: wgpu::VertexStepMode::Vertex, attributes: &pos_attrs }],
                targets: &hdr_opaque,
                depth: Some(depth_state(true, wgpu::CompareFunction::Less)),
                samples: SAMPLES,
                alpha_to_coverage: false,
            },
        );
        let seed_attrs = wgpu::vertex_attr_array![0 => Float32x4];
        let snow_pl = pipeline(
            device,
            PipeDesc {
                label: "snow",
                layout: &scene_layout,
                module: &env_mod,
                vs: "vs_snow",
                fs: Some("fs_snow"),
                buffers: &[wgpu::VertexBufferLayout { array_stride: 16, step_mode: wgpu::VertexStepMode::Instance, attributes: &seed_attrs }],
                targets: &[color_target(HDR_FORMAT, Some(ADDITIVE))],
                depth: Some(depth_state(false, wgpu::CompareFunction::Less)),
                samples: SAMPLES,
                alpha_to_coverage: false,
            },
        );
        let bubble_attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4];
        let bubble_pl = pipeline(
            device,
            PipeDesc {
                label: "bubbles",
                layout: &bubble_layout,
                module: &bubble_mod,
                vs: "vs_bubble",
                fs: Some("fs_bubble"),
                buffers: &[wgpu::VertexBufferLayout { array_stride: 32, step_mode: wgpu::VertexStepMode::Instance, attributes: &bubble_attrs }],
                targets: &[color_target(HDR_FORMAT, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING))],
                depth: Some(depth_state(false, wgpu::CompareFunction::Less)),
                samples: SAMPLES,
                alpha_to_coverage: false,
            },
        );

        let bloom_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("bloom bgl"), entries: &[bgl_texture(0, f), bgl_sampler(1, f, false)] });
        let bloom_layout = layout("bloom", &[&bloom_bgl]);
        let bloom_pipe = |label: &str, fs: &str, blend: Option<wgpu::BlendState>| {
            pipeline(
                device,
                PipeDesc {
                    label,
                    layout: &bloom_layout,
                    module: &bloom_mod,
                    vs: "vs_bloom",
                    fs: Some(fs),
                    buffers: &[],
                    targets: &[color_target(HDR_FORMAT, blend)],
                    depth: None,
                    samples: 1,
                    alpha_to_coverage: false,
                },
            )
        };
        let bright_pl = bloom_pipe("bloom bright", "fs_bright", None);
        let down_pl = bloom_pipe("bloom down", "fs_down", None);
        let up_pl = bloom_pipe("bloom up", "fs_up", Some(ADDITIVE));

        let post_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post bgl"),
            entries: &[bgl_texture(0, f), bgl_depth(1, f, true), bgl_texture(2, f), bgl_sampler(3, f, false)],
        });
        let post_layout = layout("post", &[&scene_bgl, &post_bgl]);
        let post_pl = pipeline(
            device,
            PipeDesc {
                label: "post",
                layout: &post_layout,
                module: &post_mod,
                vs: "vs_post",
                fs: Some("fs_post"),
                buffers: &[],
                targets: &[color_target(out_format, None)],
                depth: None,
                samples: 1,
                alpha_to_coverage: false,
            },
        );

        crate::sys::memory_mark("  çizici: gölgelendiriciler ve boru hatları", "  renderer: shaders and pipelines");
        // --- Sabit geometri ---------------------------------------------------
        let scenery_vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("scenery vb"), contents: bytemuck::cast_slice(&scenery.verts), usage: wgpu::BufferUsages::VERTEX });
        let scenery_ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("scenery ib"), contents: bytemuck::cast_slice(&scenery.idx), usage: wgpu::BufferUsages::INDEX });
        let sy = crate::scene::SURFACE_Y;
        let surface: [[f32; 3]; 6] = [[-220.0, sy, -260.0], [220.0, sy, -260.0], [220.0, sy, 80.0], [-220.0, sy, -260.0], [220.0, sy, 80.0], [-220.0, sy, 80.0]];
        let surface_vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("surface vb"), contents: bytemuck::cast_slice(&surface), usage: wgpu::BufferUsages::VERTEX });
        let mut rng = Rng::new(4242);
        let seeds: Vec<[f32; 4]> = (0..SNOW_COUNT).map(|_| [rng.f32(), rng.f32(), rng.f32(), rng.f32()]).collect();
        let snow_vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("snow vb"), contents: bytemuck::cast_slice(&seeds), usage: wgpu::BufferUsages::VERTEX });

        gpu.queue.submit(std::iter::empty());
        device.poll(wgpu::Maintain::Wait);
        crate::sys::memory_mark("  çizici: sahne geometrisi", "  renderer: scene geometry");
        let fish = FishDraw::new(gpu, assets, &scene_bgl, &globals_bgl);
        crate::sys::memory_mark("  çizici: balık dokuları", "  renderer: fish textures");
        let ui = UiGpu::new(gpu, out_format, &flags_view);
        let targets = Self::make_targets(device, w, h, &post_bgl, &bloom_bgl, &samp_clamp);
        crate::sys::memory_mark("  çizici: çizim hedefleri", "  renderer: render targets");

        Renderer {
            out_format,
            out: (w.max(8), h.max(8)),
            globals_buf,
            globals_bg,
            scene_bg,
            caustic_view,
            shadow_view,
            post_bgl,
            bloom_bgl,
            samp_clamp,
            targets,
            caustic_pl,
            background_pl,
            scenery_pl,
            scenery_shadow_pl,
            surface_pl,
            snow_pl,
            bubble_pl,
            bright_pl,
            down_pl,
            up_pl,
            post_pl,
            scenery_vb,
            scenery_ib,
            scenery_count: scenery.idx.len() as u32,
            floor_count: scenery.floor_indices,
            surface_vb,
            snow_vb,
            bubbles: DynBuffer::new(device, "bubbles", 32 * 256),
            bubble_count: 0,
            bubble_bg,
            flags_tex,
            fish,
            ui,
        }
    }

    fn make_targets(device: &wgpu::Device, w: u32, h: u32, post_bgl: &wgpu::BindGroupLayout, bloom_bgl: &wgpu::BindGroupLayout, samp: &wgpu::Sampler) -> Targets {
        let (w, h) = (w.max(8), h.max(8));
        let att = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let bind = wgpu::TextureUsages::TEXTURE_BINDING;
        let hdr_ms = view(&target_texture(device, "hdr ms", w, h, HDR_FORMAT, SAMPLES, att));
        let depth_ms = view(&target_texture(device, "depth ms", w, h, DEPTH_FORMAT, SAMPLES, att | bind));
        let hdr = view(&target_texture(device, "hdr", w, h, HDR_FORMAT, 1, att | bind));
        let mut bloom = Vec::new();
        for i in 0..BLOOM_LEVELS {
            let (bw, bh) = ((w >> (i + 1)).max(2), (h >> (i + 1)).max(2));
            bloom.push(view(&target_texture(device, "bloom", bw, bh, HDR_FORMAT, 1, att | bind)));
        }
        let src_bg = |v: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bloom src"),
                layout: bloom_bgl,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(v) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(samp) }],
            })
        };
        let mut bloom_src = vec![src_bg(&hdr)];
        for b in &bloom {
            bloom_src.push(src_bg(b));
        }
        let post_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post"),
            layout: post_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&hdr) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&depth_ms) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&bloom[0]) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(samp) },
            ],
        });
        Targets { w, h, hdr_ms, depth_ms, hdr, bloom, bloom_src, post_bg }
    }

    /// Sahnenin çizildiği iç boyut.
    pub fn size(&self) -> (u32, u32) {
        (self.targets.w, self.targets.h)
    }

    pub fn out_size(&self) -> (u32, u32) {
        self.out
    }

    /// `scale` < 1 ise sahne daha küçük çizilip çıktıya büyütülür (yavaş ekran kartları için);
    /// arayüz her zaman tam çözünürlükte kalır.
    pub fn resize(&mut self, gpu: &Gpu, out_w: u32, out_h: u32, scale: f32) {
        self.out = (out_w.max(8), out_h.max(8));
        let k = scale.clamp(0.3, 1.0);
        let w = (((self.out.0 as f32 * k).round() as u32) & !1).max(8);
        let h = (((self.out.1 as f32 * k).round() as u32) & !1).max(8);
        if (w, h) != (self.targets.w, self.targets.h) {
            self.targets = Self::make_targets(&gpu.device, w, h, &self.post_bgl, &self.bloom_bgl, &self.samp_clamp);
        }
    }

    /// Bayrak atlasındaki tek bir hücreyi günceller (64×64 RGBA).
    pub fn write_flag_cell(&self, gpu: &Gpu, cell: u32, rgba: &[u8]) {
        let cols = FLAG_ATLAS / FLAG_CELL;
        write_rgba8(&gpu.queue, &self.flags_tex, 0, (cell % cols) * FLAG_CELL, (cell / cols) * FLAG_CELL, FLAG_CELL, FLAG_CELL, rgba);
    }

    /// Bütün geçişleri kodlar; çağıran isterse ekleme yapıp gönderir.
    pub fn encode(&mut self, gpu: &Gpu, frame: &Frame, painter: Option<&mut Painter>, out: &wgpu::TextureView) -> wgpu::CommandEncoder {
        gpu.queue.write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(&frame.globals));
        self.fish.upload(gpu, frame.fish);
        self.bubble_count = frame.bubbles.len() as u32;
        self.bubbles.write(&gpu.device, &gpu.queue, bytemuck::cast_slice(frame.bubbles));
        let has_ui = painter.is_some();
        if let Some(p) = painter {
            self.ui.upload(gpu, p, self.out.0, self.out.1);
        }

        let mut enc = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        {
            let mut pass = fullscreen_pass(&mut enc, "caustics", &self.caustic_view, true);
            pass.set_pipeline(&self.caustic_pl);
            pass.set_bind_group(0, &self.globals_bg, &[]);
            pass.draw(0..3, 0..1);
        }
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &self.globals_bg, &[]);
            pass.set_pipeline(&self.scenery_shadow_pl);
            pass.set_vertex_buffer(0, self.scenery_vb.slice(..));
            pass.set_index_buffer(self.scenery_ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(self.floor_count..self.scenery_count, 0, 0..1);
            self.fish.draw(&mut pass, true);
        }
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.hdr_ms,
                    resolve_target: Some(&self.targets.hdr),
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Discard },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.targets.depth_ms,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &self.scene_bg, &[]);
            // Kayaların ve bitkilerin örttüğü kumla arka planı boşuna gölgelendirme.
            pass.set_pipeline(&self.scenery_pl);
            pass.set_vertex_buffer(0, self.scenery_vb.slice(..));
            pass.set_index_buffer(self.scenery_ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(self.floor_count..self.scenery_count, 0, 0..1);
            pass.draw_indexed(0..self.floor_count, 0, 0..1);

            self.fish.draw(&mut pass, false);

            pass.set_pipeline(&self.surface_pl);
            pass.set_vertex_buffer(0, self.surface_vb.slice(..));
            pass.draw(0..6, 0..1);

            // Derinliği hâlâ 1 olan örneklerde su görünür.
            pass.set_pipeline(&self.background_pl);
            pass.draw(0..3, 0..1);

            pass.set_pipeline(&self.snow_pl);
            pass.set_vertex_buffer(0, self.snow_vb.slice(..));
            pass.draw(0..6, 0..SNOW_COUNT);

            if self.bubble_count > 0 {
                pass.set_pipeline(&self.bubble_pl);
                pass.set_bind_group(1, &self.bubble_bg, &[]);
                pass.set_vertex_buffer(0, self.bubbles.buf.slice(..));
                pass.draw(0..6, 0..self.bubble_count);
            }
        }
        // Bloom: küçült, sonra toplayarak büyüt.
        for i in 0..BLOOM_LEVELS {
            let mut pass = fullscreen_pass(&mut enc, "bloom down", &self.targets.bloom[i], true);
            pass.set_pipeline(if i == 0 { &self.bright_pl } else { &self.down_pl });
            pass.set_bind_group(0, &self.targets.bloom_src[i], &[]);
            pass.draw(0..3, 0..1);
        }
        for i in (0..BLOOM_LEVELS - 1).rev() {
            let mut pass = fullscreen_pass(&mut enc, "bloom up", &self.targets.bloom[i], false);
            pass.set_pipeline(&self.up_pl);
            pass.set_bind_group(0, &self.targets.bloom_src[i + 2], &[]);
            pass.draw(0..3, 0..1);
        }
        {
            let mut pass = fullscreen_pass(&mut enc, "post", out, true);
            pass.set_pipeline(&self.post_pl);
            pass.set_bind_group(0, &self.scene_bg, &[]);
            pass.set_bind_group(1, &self.targets.post_bg, &[]);
            pass.draw(0..3, 0..1);
            if has_ui {
                self.ui.draw(&mut pass);
            }
        }
        enc
    }

    pub fn render(&mut self, gpu: &Gpu, frame: &Frame, painter: Option<&mut Painter>, out: &wgpu::TextureView) {
        let enc = self.encode(gpu, frame, painter, out);
        gpu.queue.submit(Some(enc.finish()));
    }

    /// Ekran dışı bir dokuya çizip RGBA8 (sRGB) piksel olarak geri okur.
    pub fn render_to_image(&mut self, gpu: &Gpu, frame: &Frame, painter: Option<&mut Painter>) -> Vec<u8> {
        let (w, h) = self.out;
        let tex = target_texture(&gpu.device, "shot", w, h, self.out_format, 1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
        let mut enc = self.encode(gpu, frame, painter, &view(&tex));
        let row = (w * 4).div_ceil(256) * 256;
        let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shot readback"),
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        gpu.queue.submit(Some(enc.finish()));
        let slice = buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        gpu.device.poll(wgpu::Maintain::Wait);
        let data = slice.get_mapped_range();
        let bgra = matches!(self.out_format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let line = &data[(y * row) as usize..(y * row + w * 4) as usize];
            if bgra {
                for p in line.chunks_exact(4) {
                    out.extend_from_slice(&[p[2], p[1], p[0], 255]);
                }
            } else {
                for p in line.chunks_exact(4) {
                    out.extend_from_slice(&[p[0], p[1], p[2], 255]);
                }
            }
        }
        out
    }
}

pub fn save_png(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())
}
