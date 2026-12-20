//! The GPU side of a theme on one device: a pipeline per pass, two canvases the passes take turns
//! drawing into, and the blit that paints the result inside Rune's frame.

use std::collections::HashMap;

use crate::assets::{Atlas, Frames};
use crate::layers::{BLIT, Pass};
use crate::theme::{AsciiColor, Fit};
use crate::uniforms::{self, LgSource, Lychgate, Place, rgba};
use bytemuck::{Pod, Zeroable};
use rune::compose::Frame;
use rune::wgpu;
use rune::wgpu::util::DeviceExt;

const CANVAS: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

pub struct Engine {
    sampler: wgpu::Sampler,
    base_layout: wgpu::BindGroupLayout,
    source_layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    layers: Vec<GpuPass>,
    canvas: Option<Canvas>,
    blit_module: wgpu::ShaderModule,
    blit_layout: wgpu::BindGroupLayout,
    blit: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    place: wgpu::Buffer,
}

struct Canvas {
    size: [u32; 2],
    views: [wgpu::TextureView; 2],
    /// Group 0 of pass `i`, reading `views[i % 2]`.
    groups: Vec<wgpu::BindGroup>,
    blit_groups: [wgpu::BindGroup; 2],
}

struct GpuPass {
    /// Kept, with the constants its pipeline was built with, so new ones take a new pipeline only.
    module: wgpu::ShaderModule,
    constants: Vec<(String, f64)>,
    pipeline: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    source: wgpu::TextureView,
    source_size: [u32; 2],
    source_params: wgpu::Buffer,
    ascii_params: wgpu::Buffer,
    /// The glyph atlas and the cell height it was drawn at; a blank one for other shaders.
    atlas: (u32, wgpu::TextureView),
    group: wgpu::BindGroup,
}

fn entry(binding: u32, ty: wgpu::BindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty,
        count: None,
    }
}

fn uniform() -> wgpu::BindingType {
    wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    }
}

fn sampled(view_dimension: wgpu::TextureViewDimension) -> wgpu::BindingType {
    wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension,
        multisampled: false,
    }
}

fn uniform_buffer<T: Pod>(device: &wgpu::Device, value: &T) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::bytes_of(value),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    })
}

fn texture_desc(
    size: [u32; 3],
    mips: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some("lychgate"),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: size[2],
        },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    }
}

/// A source's frames, with their mipmaps if `mipmapped`, as a texture array.
fn upload_frames(device: &wgpu::Device, queue: &wgpu::Queue, frames: &Frames, mipmapped: bool) -> wgpu::TextureView {
    let (levels, data) = if mipmapped {
        let mips = frames.mips();
        let levels = mips[0].len() as u32;
        (
            levels,
            mips.into_iter().flatten().flat_map(|(_, _, pixels)| pixels).collect(),
        )
    } else {
        (1, frames.frames.concat())
    };
    let desc = texture_desc(
        [frames.width, frames.height, frames.frames.len() as u32],
        levels,
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureUsages::TEXTURE_BINDING,
    );
    with_data(device, queue, &desc, &data).create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

fn upload_atlas(device: &wgpu::Device, queue: &wgpu::Queue, atlas: &Atlas) -> wgpu::TextureView {
    let desc = texture_desc(
        [atlas.cell[0] * atlas.glyphs, atlas.cell[1], 1],
        1,
        wgpu::TextureFormat::R8Unorm,
        wgpu::TextureUsages::TEXTURE_BINDING,
    );
    with_data(device, queue, &desc, &atlas.pixels).create_view(&Default::default())
}

/// A texture filled from `data`, layer by layer and each layer's mips in turn.
fn with_data(device: &wgpu::Device, queue: &wgpu::Queue, desc: &wgpu::TextureDescriptor, data: &[u8]) -> wgpu::Texture {
    let usage = desc.usage | wgpu::TextureUsages::COPY_DST;
    let texture = device.create_texture(&wgpu::TextureDescriptor { usage, ..desc.clone() });
    let texel = desc.format.block_copy_size(None).unwrap_or(4);
    let mut at = 0;
    for z in 0..desc.size.depth_or_array_layers {
        for mip_level in 0..desc.mip_level_count {
            let size = desc.size.mip_level_size(mip_level, desc.dimension);
            let len = (size.width * size.height * texel) as usize;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level,
                    origin: wgpu::Origin3d { x: 0, y: 0, z },
                    aspect: wgpu::TextureAspect::All,
                },
                &data[at..at + len],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size.width * texel),
                    rows_per_image: Some(size.height),
                },
                wgpu::Extent3d {
                    depth_or_array_layers: 1,
                    ..size
                },
            );
            at += len;
        }
    }
    texture
}

impl Engine {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, passes: &[Pass]) -> Engine {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let base_layout = layout(
            "lychgate base",
            &[
                entry(0, uniform()),
                entry(1, sampled(wgpu::TextureViewDimension::D2)),
                entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        );
        let source_layout = layout(
            "lychgate source",
            &[
                entry(0, sampled(wgpu::TextureViewDimension::D2Array)),
                entry(1, uniform()),
                entry(2, sampled(wgpu::TextureViewDimension::D2)),
                entry(3, uniform()),
            ],
        );
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&base_layout), Some(&source_layout)],
            immediate_size: 0,
        });
        let layers = passes
            .iter()
            .map(|p| GpuPass::new(device, queue, &pipeline_layout, &source_layout, p))
            .collect();
        let blit_layout = layout(
            "lychgate blit",
            &[
                entry(0, sampled(wgpu::TextureViewDimension::D2)),
                entry(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(2, uniform()),
            ],
        );
        let blit_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("lychgate blit"),
            source: wgpu::ShaderSource::Wgsl(BLIT.into()),
        });
        Engine {
            sampler,
            base_layout,
            source_layout,
            pipeline_layout,
            layers,
            canvas: None,
            blit_module,
            blit_layout,
            blit: HashMap::new(),
            place: uniform_buffer(device, &Place::zeroed()),
        }
    }

    fn resize(&mut self, device: &wgpu::Device, size: [u32; 2]) {
        if self.canvas.as_ref().is_some_and(|c| c.size == size) {
            return;
        }
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let view = || {
            device
                .create_texture(&texture_desc([size[0], size[1], 1], 1, CANVAS, usage))
                .create_view(&Default::default())
        };
        let views = [view(), view()];
        let groups = self
            .layers
            .iter()
            .enumerate()
            .map(|(i, l)| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &self.base_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: l.globals.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&views[i % 2]),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::Sampler(&self.sampler),
                        },
                    ],
                })
            })
            .collect();
        let blit_group = |v: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.blit_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(v),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.place.as_entire_binding(),
                    },
                ],
            })
        };
        let blit_groups = [blit_group(&views[0]), blit_group(&views[1])];
        self.canvas = Some(Canvas {
            size,
            views,
            groups,
            blit_groups,
        });
    }

    /// Draws every pass into the canvases, then the frame with the result at the `mark` slot.
    pub fn draw<S: 'static>(&mut self, f: &mut Frame<'_, S>, mark: u32, passes: &[Pass], globals: Lychgate) {
        let size = globals.resolution.map(|v| v as u32);
        self.resize(f.device, size);
        for (gpu, pass) in self.layers.iter_mut().zip(passes) {
            if gpu.constants != pass.constants {
                gpu.pipeline = pass_pipeline(f.device, &self.pipeline_layout, &gpu.module, pass);
                gpu.constants = pass.constants.clone();
            }
            f.write_buffer(
                &gpu.globals,
                0,
                bytemuck::bytes_of(&Lychgate {
                    opacity: pass.opacity,
                    ..globals
                }),
            );
            gpu.update(f, &self.source_layout, pass, size, globals.scale, globals.time);
        }
        let canvas = self.canvas.as_ref().expect("resized above");
        let [r, g, b, _] = globals.background.map(f64::from);
        drop(render_pass(
            f.encoder,
            &canvas.views[0],
            wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
        ));
        for (i, layer) in self.layers.iter().enumerate() {
            let mut p = render_pass(f.encoder, &canvas.views[(i + 1) % 2], wgpu::LoadOp::Load);
            p.set_pipeline(&layer.pipeline);
            p.set_bind_group(0, &canvas.groups[i], &[]);
            p.set_bind_group(1, &layer.group, &[]);
            p.draw(0..4, 0..1);
        }
        let result = &canvas.blit_groups[self.layers.len() % 2];
        let (device, queue, clear) = (f.device, f.queue, f.rt.clear_color());
        f.ui.set_fade_stops(f.rt.fade_stops());
        f.ui.prepare(device, queue, &mut f.rt.text.atlas, &f.rt.instances, f.size);
        let (module, layout, blit, place_buffer) = (&self.blit_module, &self.blit_layout, &mut self.blit, &self.place);
        f.ui.draw_with(f.encoder, f.target, clear, &mut |pass, site| {
            if site.mark != mark {
                return;
            }
            let [x, y, w, h] = site.instance.rect;
            let place = Place {
                rect: [x - site.origin[0], y - site.origin[1], w, h],
                viewport: site.size.map(|v| v as f32),
                encoded: if site.srgb_blend { 1.0 } else { 0.0 },
                _pad: 0.0,
                radii: site.instance.radii,
            };
            pass.set_pipeline(
                blit.entry(site.format)
                    .or_insert_with(|| blit_pipeline(device, module, layout, site.format)),
            );
            // There's one slot, so one place a frame.
            queue.write_buffer(place_buffer, 0, bytemuck::bytes_of(&place));
            pass.set_bind_group(0, result, &[]);
            pass.draw(0..4, 0..1);
        });
    }
}

fn render_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("lychgate layer"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    (vs, fs): (&str, &str),
    target: wgpu::ColorTargetState,
    constants: &[(&str, f64)],
) -> wgpu::RenderPipeline {
    let compilation_options = wgpu::PipelineCompilationOptions {
        constants,
        ..Default::default()
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("lychgate"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vs),
            compilation_options: compilation_options.clone(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs),
            compilation_options: compilation_options.clone(),
            targets: &[Some(target)],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn pass_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    pass: &Pass,
) -> wgpu::RenderPipeline {
    let constants: Vec<_> = pass.constants.iter().map(|(n, v)| (n.as_str(), *v)).collect();
    pipeline(device, layout, module, ("lg_vs", "lg_fs"), CANVAS.into(), &constants)
}

fn blit_pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    // Blended, for the rounded corners' antialiasing over what Rune drew under the slot.
    let target = wgpu::ColorTargetState {
        format,
        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        write_mask: wgpu::ColorWrites::ALL,
    };
    pipeline(device, &layout, module, ("vs", "fs"), target, &[])
}

impl GpuPass {
    fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::PipelineLayout,
        source_layout: &wgpu::BindGroupLayout,
        pass: &Pass,
    ) -> GpuPass {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(&pass.label),
            source: wgpu::ShaderSource::Wgsl(pass.wgsl().into()),
        });
        let blank = Frames::blank();
        let frames = pass.source.as_ref().unwrap_or(&blank);
        let atlas = Atlas {
            cell: [1, 1],
            glyphs: 1,
            pixels: vec![0],
        };
        let source = upload_frames(device, queue, frames, pass.mipmapped);
        let source_params = uniform_buffer(
            device,
            &LgSource {
                uv_scale: [1.0; 2],
                frame: 0,
                present: pass.source.is_some() as u32,
            },
        );
        let ascii_params = uniform_buffer(device, &uniforms::Ascii::zeroed());
        let atlas = (0, upload_atlas(device, queue, &atlas));
        let group = bind_source(device, source_layout, &source, &source_params, &atlas.1, &ascii_params);
        GpuPass {
            pipeline: pass_pipeline(device, layout, &module, pass),
            module,
            constants: pass.constants.clone(),
            globals: uniform_buffer(device, &Lychgate::default()),
            source,
            source_size: [frames.width, frames.height],
            source_params,
            ascii_params,
            atlas,
            group,
        }
    }

    fn update<S: 'static>(
        &mut self,
        f: &mut Frame<'_, S>,
        layout: &wgpu::BindGroupLayout,
        pass: &Pass,
        canvas: [u32; 2],
        scale: f32,
        time: f32,
    ) {
        if let Some(frames) = &pass.source {
            let params = LgSource {
                uv_scale: fit_scale(pass.fit, canvas, self.source_size),
                frame: frames.frame_at(time as f64),
                present: 1,
            };
            f.write_buffer(&self.source_params, 0, bytemuck::bytes_of(&params));
        }
        let Some(ascii) = &pass.ascii else { return };
        // Glyphs are drawn at the screen's pixel size, again if it changes.
        let height = (ascii.cell * scale).round().max(4.0) as u32;
        if self.atlas.0 != height {
            let max_width = f.device.limits().max_texture_dimension_2d;
            let atlas = Atlas::render(&ascii.font, &ascii.chars, height, max_width);
            if atlas.cell[1] < height {
                log::warn!(
                    "{} glyphs at {height}px don't fit the GPU: drawn at {}px",
                    ascii.chars.len(),
                    atlas.cell[1]
                );
            }
            self.atlas = (height, upload_atlas(f.device, f.queue, &atlas));
            self.group = bind_source(
                f.device,
                layout,
                &self.source,
                &self.source_params,
                &self.atlas.1,
                &self.ascii_params,
            );
            let mut p = uniforms::Ascii {
                cell: atlas.cell.map(|v| v as f32),
                glyphs: ascii.glyphs,
                edges: ascii.edges as u32,
                below_src: ascii.below as u32,
                under: ascii.under,
                ..Zeroable::zeroed()
            };
            match &ascii.color {
                None => p.mode = uniforms::Ascii::SOURCE_COLORS,
                Some(AsciiColor::One(c)) => (p.mode, p.color) = (uniforms::Ascii::ONE_COLOR, rgba(c)),
                Some(AsciiColor::Palette(colors)) => {
                    p.mode = uniforms::Ascii::PALETTE;
                    p.palette_len = colors.len() as u32;
                    for (slot, c) in p.palette.iter_mut().zip(colors) {
                        *slot = rgba(c);
                    }
                }
            }
            f.write_buffer(&self.ascii_params, 0, bytemuck::bytes_of(&p));
        }
    }
}

fn bind_source(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    source: &wgpu::TextureView,
    params: &wgpu::Buffer,
    atlas: &wgpu::TextureView,
    ascii: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(source),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(atlas),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: ascii.as_entire_binding(),
            },
        ],
    })
}

/// Canvas uv around the centre to source uv, for `fit`.
fn fit_scale(fit: Fit, canvas: [u32; 2], source: [u32; 2]) -> [f32; 2] {
    let ca = canvas[0] as f32 / canvas[1] as f32;
    let ia = source[0] as f32 / source[1] as f32;
    match fit {
        Fit::Stretch => [1.0, 1.0],
        Fit::Cover if ca > ia => [1.0, ia / ca],
        Fit::Cover => [ca / ia, 1.0],
        Fit::Contain if ca > ia => [ca / ia, 1.0],
        Fit::Contain => [1.0, ia / ca],
    }
}
