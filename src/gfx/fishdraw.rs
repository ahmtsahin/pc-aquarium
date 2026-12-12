//! Balıkların GPU kaynakları: tür başına ağ, doku ve örnek arabelleği.

use super::*;
use crate::fish::meshgen::{FishVertex, MANTA_HALF_SPAN};
use crate::fish::species::SwimMode;
use crate::fish::SpeciesAssets;
use wgpu::util::DeviceExt;

/// fish.wgsl'deki örnek girdileriyle aynı düzen (80 bayt).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct FishInstance {
    pub m0: [f32; 4],
    pub m1: [f32; 4],
    pub m2: [f32; 4],
    /// faz, efor, bükülme, göğüs yüzgeci fazı
    pub swim: [f32; 4],
    /// rgb çarpan, w = vurgu
    pub tint: [f32; 4],
}

impl FishInstance {
    /// `fwd`: burnun baktığı yön, `up`: sırt yönü (yaklaşık), `len`: boy (dünya birimi).
    pub fn new(pos: glam::Vec3, fwd: glam::Vec3, up: glam::Vec3, len: f32, swim: [f32; 4], tint: [f32; 4]) -> FishInstance {
        let f = fwd.normalize_or_zero();
        let mut r = f.cross(up).normalize_or_zero();
        if r == glam::Vec3::ZERO {
            r = f.any_orthonormal_vector();
        }
        let u = r.cross(f);
        FishInstance {
            m0: [f.x * len, u.x * len, r.x * len, pos.x],
            m1: [f.y * len, u.y * len, r.y * len, pos.y],
            m2: [f.z * len, u.z * len, r.z * len, pos.z],
            swim,
            tint,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SpeciesUniform {
    swim: [f32; 4],
    env: [f32; 4],
    fin: [f32; 4],
    mat: [f32; 4],
    eye: [f32; 4],
}

struct SpeciesGpu {
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    index_count: u32,
    bind_group: wgpu::BindGroup,
    inst: DynBuffer,
    count: u32,
}

pub struct FishDraw {
    species: Vec<SpeciesGpu>,
    pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
}

impl FishDraw {
    pub fn new(gpu: &Gpu, assets: &[SpeciesAssets], scene_bgl: &wgpu::BindGroupLayout, globals_bgl: &wgpu::BindGroupLayout) -> FishDraw {
        let device = &gpu.device;
        let vf = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let f = wgpu::ShaderStages::FRAGMENT;
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fish bgl"),
            entries: &[bgl_uniform(0, vf), bgl_texture(1, f), bgl_texture(2, f), bgl_sampler(3, f, false)],
        });
        let samp = sampler(device, "fish sampler", false, gpu.anisotropy(8));
        let module = shader(device, "fish", &[SH_COMMON, SH_SCENE, SH_FISH]);

        let vattrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x2, 4 => Float32x3];
        let iattrs = wgpu::vertex_attr_array![5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Float32x4];
        let buffers = [
            wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<FishVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &vattrs },
            wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<FishInstance>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &iattrs },
        ];
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("fish layout"), bind_group_layouts: &[scene_bgl, &bgl], push_constant_ranges: &[] });
        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("fish shadow layout"), bind_group_layouts: &[globals_bgl, &bgl], push_constant_ranges: &[] });
        let pipeline = super::pipeline(
            device,
            PipeDesc {
                label: "fish",
                layout: &layout,
                module: &module,
                vs: "vs_main",
                fs: Some("fs_main"),
                buffers: &buffers,
                targets: &[color_target(HDR_FORMAT, None)],
                depth: Some(depth_state(true, wgpu::CompareFunction::Less)),
                samples: SAMPLES,
                alpha_to_coverage: true,
            },
        );
        let shadow_pipeline = super::pipeline(
            device,
            PipeDesc {
                label: "fish shadow",
                layout: &shadow_layout,
                module: &module,
                vs: "vs_shadow",
                fs: None,
                buffers: &buffers,
                targets: &[],
                depth: Some(shadow_depth_state()),
                samples: 1,
                alpha_to_coverage: false,
            },
        );

        let species = assets
            .iter()
            .map(|a| {
                let sp = &a.species;
                let name = crate::lang::in_lang(sp.id.name(), crate::lang::Lang::En);
                let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(name), contents: bytemuck::cast_slice(&a.mesh.verts), usage: wgpu::BufferUsages::VERTEX });
                let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(name), contents: bytemuck::cast_slice(&a.mesh.idx), usage: wgpu::BufferUsages::INDEX });
                let albedo = texture_rgba8(device, &gpu.queue, name, a.tex.size, true, &a.albedo_mips);
                // Ayrıntı haritası (pul kabartması, parlaklık) yarı çözünürlükte yüklenir: gözle
                // ayırt edilmez, ama sürekli açık duran bir uygulamada bellek ayak izini küçültür.
                let detail = if a.detail_mips.len() > 2 { texture_rgba8(device, &gpu.queue, name, a.tex.size / 2, false, &a.detail_mips[1..]) } else { texture_rgba8(device, &gpu.queue, name, a.tex.size, false, &a.detail_mips) };
                let k = crate::util::TAU / sp.swim.wavelength;
                let pivot = if sp.swim.mode == SwimMode::Ray { MANTA_HALF_SPAN } else { sp.swim.pivot };
                let uni = SpeciesUniform {
                    swim: [sp.swim.mode as u32 as f32, k, sp.swim.tail_amp, 0.0],
                    env: [sp.swim.env[0], sp.swim.env[1], sp.swim.env[2], pivot],
                    fin: [sp.swim.fin_ripple, sp.swim.caudal_lag, sp.swim.pect_amp, sp.mat.fin_translucency],
                    mat: [sp.mat.silver, sp.mat.rough, sp.mat.irid, sp.mat.scale_bump],
                    eye: [sp.mat.iris[0], sp.mat.iris[1], sp.mat.iris[2], sp.mat.pupil],
                };
                let ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(name), contents: bytemuck::bytes_of(&uni), usage: wgpu::BufferUsages::UNIFORM });
                let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(name),
                    layout: &bgl,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view(&albedo)) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&view(&detail)) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&samp) },
                    ],
                });
                SpeciesGpu { vb, ib, index_count: a.mesh.idx.len() as u32, bind_group, inst: DynBuffer::new(device, "fish instances", 80 * 64), count: 0 }
            })
            .collect();
        FishDraw { species, pipeline, shadow_pipeline }
    }

    /// `lists[i]`: i. türün bu karede çizilecek örnekleri.
    pub fn upload(&mut self, gpu: &Gpu, lists: &[Vec<FishInstance>]) {
        for (i, sp) in self.species.iter_mut().enumerate() {
            let list: &[FishInstance] = lists.get(i).map(|v| v.as_slice()).unwrap_or(&[]);
            sp.count = list.len() as u32;
            sp.inst.write(&gpu.device, &gpu.queue, bytemuck::cast_slice(list));
        }
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, shadow: bool) {
        pass.set_pipeline(if shadow { &self.shadow_pipeline } else { &self.pipeline });
        for sp in &self.species {
            if sp.count == 0 {
                continue;
            }
            pass.set_bind_group(1, &sp.bind_group, &[]);
            pass.set_vertex_buffer(0, sp.vb.slice(..));
            pass.set_vertex_buffer(1, sp.inst.buf.slice(..));
            pass.set_index_buffer(sp.ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..sp.index_count, 0, 0..sp.count);
        }
    }
}
