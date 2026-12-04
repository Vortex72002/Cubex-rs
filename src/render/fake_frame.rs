use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct FakeFrameUniform {
    pub inv_curr_vp: [[f32; 4]; 4],
    pub prev_vp: [[f32; 4]; 4],
    pub params: [f32; 4], // x = mode (0=blit, 1=reproject), y = interp_t, z = inv_w, w = inv_h
}

pub struct FakeFrameTargets {
    pub width: u32,
    pub height: u32,
    pub curr_color: wgpu::Texture,
    pub curr_color_view: wgpu::TextureView,
    pub prev_color: wgpu::Texture,
    pub prev_color_view: wgpu::TextureView,
    pub curr_depth: wgpu::Texture,
    pub curr_depth_view: wgpu::TextureView,
    pub prev_depth: wgpu::Texture,
    pub prev_depth_view: wgpu::TextureView,
    pub bind_group: wgpu::BindGroup,
}

/// Depth-reprojection frame interpolation & scaled 3D-to-native composite pass.
/// Runs pure WGSL shaders on any Vulkan / Metal / DX12 / GL GPU without tensor hardware.
pub struct FakeFramePass {
    pub surface_format: wgpu::TextureFormat,
    uniform_buffer: wgpu::Buffer,
    bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    pipeline: wgpu::RenderPipeline,
}

impl FakeFramePass {
    pub fn new(device: &wgpu::Device, surface_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("OptimusFakeFrameShader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("fake_frame.wgsl").into()),
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("FakeFrameLinearSampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let init_u = FakeFrameUniform {
            inv_curr_vp: Mat4::IDENTITY.to_cols_array_2d(),
            prev_vp: Mat4::IDENTITY.to_cols_array_2d(),
            params: [0.0, 0.5, 1.0 / 1280.0, 1.0 / 720.0],
        };
        let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("FakeFrameUniformBuffer"),
            contents: bytemuck::bytes_of(&init_u),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("FakeFrameBGL"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("FakeFramePipelineLayout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("FakeFrameRenderPipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_fullscreen"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_fake_frame"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        Self {
            surface_format,
            uniform_buffer,
            bgl,
            sampler,
            pipeline,
        }
    }

    pub fn ensure_targets<'a>(
        &self,
        device: &wgpu::Device,
        slot: &'a mut Option<FakeFrameTargets>,
        width: u32,
        height: u32,
    ) -> (&'a FakeFrameTargets, bool) {
        let w = width.max(1);
        let h = height.max(1);
        let recreated = !matches!(slot, Some(t) if t.width == w && t.height == h);
        if recreated {
            let mk_color = |label: &str, extra_usage: wgpu::TextureUsages| {
                let tex = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: self.surface_format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING
                        | extra_usage,
                    view_formats: &[],
                });
                let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
                (tex, view)
            };

            let (curr_color, curr_color_view) =
                mk_color("FakeFrameCurrColor", wgpu::TextureUsages::COPY_SRC);
            let (prev_color, prev_color_view) =
                mk_color("FakeFramePrevColor", wgpu::TextureUsages::COPY_DST);

            let curr_depth = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("FakeFrameCurrDepth"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let curr_depth_view = curr_depth.create_view(&wgpu::TextureViewDescriptor::default());

            let prev_depth = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("FakeFramePrevDepth"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let prev_depth_view = prev_depth.create_view(&wgpu::TextureViewDescriptor::default());

            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("FakeFrameBG"),
                layout: &self.bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.uniform_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&curr_color_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&prev_color_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&curr_depth_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::TextureView(&prev_depth_view),
                    },
                ],
            });

            *slot = Some(FakeFrameTargets {
                width: w,
                height: h,
                curr_color,
                curr_color_view,
                prev_color,
                prev_color_view,
                curr_depth,
                curr_depth_view,
                prev_depth,
                prev_depth_view,
                bind_group,
            });
        }
        (slot.as_ref().unwrap(), recreated)
    }

    pub fn encode_copy_curr_to_prev(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &FakeFrameTargets,
    ) {
        let size = wgpu::Extent3d {
            width: targets.width,
            height: targets.height,
            depth_or_array_layers: 1,
        };
        encoder.copy_texture_to_texture(
            targets.curr_color.as_image_copy(),
            targets.prev_color.as_image_copy(),
            size,
        );
        encoder.copy_texture_to_texture(
            targets.curr_depth.as_image_copy(),
            targets.prev_depth.as_image_copy(),
            size,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn encode_present_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        queue: &wgpu::Queue,
        targets: &FakeFrameTargets,
        target_view: &wgpu::TextureView,
        curr_vp: Mat4,
        prev_vp: Mat4,
        interp_t: f32,
        reproject: bool,
    ) {
        self.encode_present_pass_mode(
            encoder,
            queue,
            targets,
            target_view,
            curr_vp,
            prev_vp,
            interp_t,
            if reproject { 1.0 } else { 0.0 },
        );
    }

    /// `mode`: `-1.0` = blit `prev_color`, `0.0` = blit `curr_color`, `1.0` = depth reprojection blend.
    #[allow(clippy::too_many_arguments)]
    pub fn encode_present_pass_mode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        queue: &wgpu::Queue,
        targets: &FakeFrameTargets,
        target_view: &wgpu::TextureView,
        curr_vp: Mat4,
        prev_vp: Mat4,
        interp_t: f32,
        mode: f32,
    ) {
        let u = FakeFrameUniform {
            inv_curr_vp: curr_vp.inverse().to_cols_array_2d(),
            prev_vp: prev_vp.to_cols_array_2d(),
            params: [
                mode,
                interp_t.clamp(0.0, 1.0),
                1.0 / targets.width.max(1) as f32,
                1.0 / targets.height.max(1) as f32,
            ],
        };
        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&u));

        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("OptimusFakeFramePresentPass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        rpass.set_pipeline(&self.pipeline);
        rpass.set_bind_group(0, &targets.bind_group, &[]);
        rpass.draw(0..3, 0..1);
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn headless_fake_frame_depth_reprojection_renders_cleanly() {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }));
        let Some(adapter) = adapter else {
            return;
        };
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default(), None))
                .expect("device creation");

        let fmt = wgpu::TextureFormat::Rgba8UnormSrgb;
        let pass = FakeFramePass::new(&device, fmt);
        let mut targets: Option<FakeFrameTargets> = None;
        let (t, recreated) = pass.ensure_targets(&device, &mut targets, 128, 72);
        assert!(recreated);

        let out_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("FakeFrameTestOut"),
            size: wgpu::Extent3d {
                width: 160,
                height: 90,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: fmt,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let out_view = out_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        // Clear curr_color + curr_depth and copy to prev_color
        {
            let _rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("FakeFrameSeedClear"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.curr_color_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.25,
                            g: 0.55,
                            b: 0.85,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.curr_depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.65),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
        }
        pass.encode_copy_curr_to_prev(&mut enc, t);

        let proj = Mat4::perspective_rh(70f32.to_radians(), 16.0 / 9.0, 0.1, 256.0);
        let prev_vp = proj * Mat4::look_at_rh(Vec3::new(0.0, 2.0, 4.0), Vec3::ZERO, Vec3::Y);
        let curr_vp = proj * Mat4::look_at_rh(Vec3::new(0.3, 2.0, 4.0), Vec3::ZERO, Vec3::Y);
        pass.encode_present_pass(&mut enc, &queue, t, &out_view, curr_vp, prev_vp, 0.5, true);
        queue.submit(std::iter::once(enc.finish()));
        device.poll(wgpu::Maintain::Wait);
    }
}

#[cfg(test)]
mod unit_tests {
    use super::FakeFrameUniform;

    #[test]
    fn fake_frame_uniform_and_wgsl_guards() {
        assert_eq!(std::mem::size_of::<FakeFrameUniform>(), 144);
        assert_eq!(std::mem::align_of::<FakeFrameUniform>(), 4);
        let wgsl = include_str!("fake_frame.wgsl");
        assert!(wgsl.contains("raw_depth >= 0.9998"));
        assert!(wgsl.contains("abs(prev_ndc.z - prev_d) > depth_eps"));
        assert!(wgsl.contains("clamp(uv_curr + vec2<f32>(f32(ox), f32(oy)) * texel"));
        assert!(wgsl.contains("in.uv + mv * t"));
        assert!(wgsl.contains("in.uv - mv * (1.0 - t)"));
    }
}
