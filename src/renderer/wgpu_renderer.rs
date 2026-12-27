use std::{
    collections::BTreeMap,
    mem,
    ops::Range,
    sync::{Arc, Mutex, mpsc},
    time::Instant,
};

use anyhow::Context;
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use wgpu::util::DeviceExt;

use crate::{
    camera::PreparedCamera,
    config::{
        LightingConfig, LightingPreset, MaterialMode, RenderConfig, parse_background_color,
        parse_hex_color,
    },
    renderer::{HardwareFingerprint, RenderBatch, RenderedImage, RenderedTile, Renderer},
    scene::{
        AlphaMode, CompiledScene, SourceMaterial, SourceVertexAttributes, TextureWrap, Vertex,
    },
    timing::Timings,
};

const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const COPY_ALIGNMENT: u32 = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GlobalsRaw {
    view_projection: [[f32; 4]; 4],
    light_directions: [[f32; 4]; 5],
    light_colors: [[f32; 4]; 5],
    base_color: [f32; 4],
    camera_position: [f32; 4],
    ambient: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MaterialRaw {
    base_color_factor: [f32; 4],
    emissive_alpha_cutoff: [f32; 4],
    metallic_roughness_normal_occlusion: [f32; 4],
    tex_coord_sets: [f32; 4],
    occlusion_alpha_mode: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SourceVertex {
    position: [f32; 3],
    normal: [f32; 3],
    tex_coord_0: [f32; 2],
    tex_coord_1: [f32; 2],
    color: [f32; 4],
}

fn source_vertex(vertex: Vertex, attributes: SourceVertexAttributes) -> SourceVertex {
    SourceVertex {
        position: vertex.position,
        normal: vertex.normal,
        tex_coord_0: attributes.tex_coord_0,
        tex_coord_1: attributes.tex_coord_1,
        color: attributes.color,
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct InstanceRaw {
    model: [[f32; 4]; 4],
    normal_0: [f32; 4],
    normal_1: [f32; 4],
    normal_2: [f32; 4],
}

struct Draw {
    indices: Range<u32>,
    instances: Range<u32>,
    material: usize,
}

struct GpuTexture {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    sampler: wgpu::Sampler,
}

/// glTF fixes the color space of each material slot: base color and emissive
/// are sRGB, while metallic-roughness, normal, and occlusion are raw data.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ColorSpace {
    Linear,
    Srgb,
}

impl ColorSpace {
    fn format(self) -> wgpu::TextureFormat {
        match self {
            ColorSpace::Linear => wgpu::TextureFormat::Rgba8Unorm,
            ColorSpace::Srgb => wgpu::TextureFormat::Rgba8UnormSrgb,
        }
    }
}

struct GpuMaterial {
    bind_group: wgpu::BindGroup,
    _uniform: wgpu::Buffer,
    alpha_mode: AlphaMode,
    double_sided: bool,
}

struct GpuScene {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    instance_buffer: wgpu::Buffer,
    draws: Vec<Draw>,
    materials: Vec<GpuMaterial>,
    _textures: Vec<GpuTexture>,
}

struct CachedGpuScene {
    source_hash: String,
    material_mode: MaterialMode,
    scene: Arc<GpuScene>,
}

struct SourcePipelines {
    opaque_culled: wgpu::RenderPipeline,
    opaque_double_sided: wgpu::RenderPipeline,
    blend_culled: wgpu::RenderPipeline,
    blend_double_sided: wgpu::RenderPipeline,
}

impl SourcePipelines {
    fn select(&self, alpha_mode: AlphaMode, double_sided: bool) -> &wgpu::RenderPipeline {
        match (alpha_mode == AlphaMode::Blend, double_sided) {
            (false, false) => &self.opaque_culled,
            (false, true) => &self.opaque_double_sided,
            (true, false) => &self.blend_culled,
            (true, true) => &self.blend_double_sided,
        }
    }
}

struct ViewResources {
    id: String,
    width: u32,
    height: u32,
    sample_count: u32,
    output_texture: wgpu::Texture,
    output_view: wgpu::TextureView,
    _multisample_texture: Option<wgpu::Texture>,
    multisample_view: Option<wgpu::TextureView>,
    _depth_texture: wgpu::Texture,
    depth_view: wgpu::TextureView,
    readback: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    uniform: wgpu::Buffer,
}

pub struct WgpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    fingerprint: HardwareFingerprint,
    bind_group_layout: wgpu::BindGroupLayout,
    material_bind_group_layout: wgpu::BindGroupLayout,
    pipeline_single_sample: Option<wgpu::RenderPipeline>,
    pipeline_multisample: Option<wgpu::RenderPipeline>,
    source_single_sample: Option<SourcePipelines>,
    source_multisample: Option<SourcePipelines>,
    cached_scenes: Vec<CachedGpuScene>,
    view_pool: Vec<ViewResources>,
    timestamp_queries: bool,
    initialization_timings: Timings,
    device_errors: Arc<Mutex<Vec<String>>>,
}

impl WgpuRenderer {
    pub fn new() -> anyhow::Result<Self> {
        let mut timings = Timings::default();
        let adapter_started = Instant::now();
        let mut instance_descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        #[cfg(target_os = "windows")]
        {
            instance_descriptor.backends = wgpu::Backends::DX12;
        }
        instance_descriptor = instance_descriptor.with_env();
        let instance = wgpu::Instance::new(instance_descriptor);
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            apply_limit_buckets: false,
        }))
        .context("no compatible GPU adapter was found")?;
        timings.record("gpu_adapter", adapter_started.elapsed());

        let device_started = Instant::now();
        let memory_hints = match std::env::var("LOOK_MEMORY_HINT")
            .ok()
            .as_deref()
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("performance") => wgpu::MemoryHints::Performance,
            _ => wgpu::MemoryHints::MemoryUsage,
        };
        let timestamp_queries = std::env::var_os("LOOK_GPU_TIMESTAMPS").is_some()
            && adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        let required_features = if timestamp_queries {
            wgpu::Features::TIMESTAMP_QUERY
        } else {
            wgpu::Features::empty()
        };
        // wgpu's portable default is 256 MiB, but large photogrammetry and
        // foliage scenes can legitimately need a larger packed vertex buffer.
        // Request only the adapter's native buffer-size limit; keep every
        // other portable default unchanged.
        let required_limits = wgpu::Limits {
            max_buffer_size: adapter.limits().max_buffer_size,
            ..Default::default()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("look device"),
            required_features,
            required_limits,
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints,
            trace: wgpu::Trace::Off,
        }))
        .context("failed to create GPU device")?;
        // wgpu reports validation failures asynchronously and its default
        // handler panics, which took the session server down with it. Record
        // them instead so a render can fail with a message and a non-zero exit
        // rather than aborting or silently producing a wrong image.
        let device_errors = Arc::new(Mutex::new(Vec::new()));
        {
            let device_errors = Arc::clone(&device_errors);
            device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
                if let Ok(mut errors) = device_errors.lock() {
                    errors.push(error.to_string());
                }
            }));
        }
        timings.record("gpu_device", device_started.elapsed());

        let info = adapter.get_info();
        let fingerprint = HardwareFingerprint {
            backend: format!("{:?}", info.backend).to_ascii_lowercase(),
            adapter: info.name,
            vendor_id: info.vendor,
            device_id: info.device,
            device_type: format!("{:?}", info.device_type).to_ascii_lowercase(),
            driver: info.driver,
            driver_info: info.driver_info,
        };

        let pipeline_started = Instant::now();
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("look globals layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let material_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("look source material layout"),
                entries: &source_material_layout_entries(),
            });
        timings.record("gpu_layout", pipeline_started.elapsed());

        Ok(Self {
            device,
            queue,
            fingerprint,
            bind_group_layout,
            material_bind_group_layout,
            pipeline_single_sample: None,
            pipeline_multisample: None,
            source_single_sample: None,
            source_multisample: None,
            cached_scenes: Vec::new(),
            view_pool: Vec::new(),
            timestamp_queries,
            initialization_timings: timings,
            device_errors,
        })
    }

    pub fn initialization_timings(&self) -> &Timings {
        &self.initialization_timings
    }

    /// Fails if the device reported a validation error since the last check.
    /// Call after work is submitted and awaited, so a backend that cannot run
    /// what look asked for is reported rather than passed off as a good render.
    fn check_device_errors(&self, stage: &str) -> anyhow::Result<()> {
        let mut errors = match self.device_errors.lock() {
            Ok(errors) => errors,
            Err(poisoned) => poisoned.into_inner(),
        };
        if errors.is_empty() {
            return Ok(());
        }
        let joined = mem::take(&mut *errors).join("; ");
        anyhow::bail!("GPU reported an error during {stage}: {joined}");
    }

    fn ensure_pipeline(
        &mut self,
        material_mode: MaterialMode,
        sample_count: u32,
        timings: &mut Timings,
    ) {
        let already_created = match (material_mode, sample_count) {
            (MaterialMode::Technical, 1) => self.pipeline_single_sample.is_some(),
            (MaterialMode::Technical, _) => self.pipeline_multisample.is_some(),
            (MaterialMode::Source, 1) => self.source_single_sample.is_some(),
            (MaterialMode::Source, _) => self.source_multisample.is_some(),
        };
        if already_created {
            return;
        }
        let started = Instant::now();
        match material_mode {
            MaterialMode::Technical => {
                let shader = self
                    .device
                    .create_shader_module(wgpu::ShaderModuleDescriptor {
                        label: Some("look technical shader"),
                        source: wgpu::ShaderSource::Wgsl(include_str!("technical.wgsl").into()),
                    });
                let layout = self
                    .device
                    .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                        label: Some("look technical pipeline layout"),
                        bind_group_layouts: &[Some(&self.bind_group_layout)],
                        immediate_size: 0,
                    });
                let pipeline = create_pipeline(&self.device, &shader, &layout, sample_count);
                if sample_count == 1 {
                    self.pipeline_single_sample = Some(pipeline);
                } else {
                    self.pipeline_multisample = Some(pipeline);
                }
            }
            MaterialMode::Source => {
                let shader = self
                    .device
                    .create_shader_module(wgpu::ShaderModuleDescriptor {
                        label: Some("look source material shader"),
                        source: wgpu::ShaderSource::Wgsl(
                            include_str!("source_material.wgsl").into(),
                        ),
                    });
                let layout = self
                    .device
                    .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                        label: Some("look source material pipeline layout"),
                        bind_group_layouts: &[
                            Some(&self.bind_group_layout),
                            Some(&self.material_bind_group_layout),
                        ],
                        immediate_size: 0,
                    });
                let pipelines =
                    create_source_pipelines(&self.device, &shader, &layout, sample_count);
                if sample_count == 1 {
                    self.source_single_sample = Some(pipelines);
                } else {
                    self.source_multisample = Some(pipelines);
                }
            }
        }
        timings.record("gpu_pipeline", started.elapsed());
    }

    fn upload_scene(
        &self,
        scene: &CompiledScene,
        material_mode: MaterialMode,
        timings: &mut Timings,
    ) -> anyhow::Result<GpuScene> {
        let mut vertices = Vec::<Vertex>::new();
        let mut source_vertices = Vec::<SourceVertex>::new();
        let mut indices = Vec::<u32>::new();
        let mut index_ranges = Vec::<Range<u32>>::with_capacity(scene.geometries.len());
        for geometry in &scene.geometries {
            let vertex_base = match material_mode {
                MaterialMode::Technical => vertices.len() as u32,
                MaterialMode::Source => source_vertices.len() as u32,
            };
            let index_start = indices.len() as u32;
            match material_mode {
                MaterialMode::Technical => vertices.extend_from_slice(&geometry.vertices),
                MaterialMode::Source => {
                    let attributes = geometry
                        .source_attributes
                        .as_deref()
                        .context("source material geometry is missing UV/color attributes")?;
                    source_vertices.extend(
                        geometry
                            .vertices
                            .iter()
                            .zip(attributes)
                            .map(|(vertex, attributes)| source_vertex(*vertex, *attributes)),
                    );
                }
            }
            indices.extend(
                geometry
                    .indices
                    .iter()
                    .map(|index| index.saturating_add(vertex_base)),
            );
            index_ranges.push(index_start..indices.len() as u32);
        }

        let mut instances = Vec::<InstanceRaw>::new();
        let mut draws = Vec::<Draw>::new();
        let mut batches = BTreeMap::<(usize, usize), Vec<&crate::scene::Instance>>::new();
        for instance in &scene.instances {
            batches
                .entry((instance.geometry, instance.material))
                .or_default()
                .push(instance);
        }
        for ((geometry, material), batch) in batches {
            let instance_start = instances.len() as u32;
            for instance in batch {
                let normal = instance.normal_transform.to_cols_array_2d();
                instances.push(InstanceRaw {
                    model: instance.transform.to_cols_array_2d(),
                    normal_0: [normal[0][0], normal[0][1], normal[0][2], 0.0],
                    normal_1: [normal[1][0], normal[1][1], normal[1][2], 0.0],
                    normal_2: [normal[2][0], normal[2][1], normal[2][2], 0.0],
                });
            }
            draws.push(Draw {
                indices: index_ranges[geometry].clone(),
                instances: instance_start..instances.len() as u32,
                material,
            });
        }

        if (vertices.is_empty() && source_vertices.is_empty())
            || indices.is_empty()
            || instances.is_empty()
        {
            anyhow::bail!("compiled scene contains no GPU data");
        }
        let vertex_bytes = match material_mode {
            MaterialMode::Technical => vertices.len() * mem::size_of::<Vertex>(),
            MaterialMode::Source => source_vertices.len() * mem::size_of::<SourceVertex>(),
        };
        for (label, bytes) in [
            ("vertex", vertex_bytes),
            ("index", indices.len() * mem::size_of::<u32>()),
            ("instance", instances.len() * mem::size_of::<InstanceRaw>()),
        ] {
            if bytes as u64 > self.device.limits().max_buffer_size {
                anyhow::bail!(
                    "{label} buffer requires {bytes} bytes, exceeding the adapter limit of {} bytes",
                    self.device.limits().max_buffer_size
                );
            }
        }
        let vertex_buffer = match material_mode {
            MaterialMode::Technical => {
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("look compact technical vertices"),
                        contents: bytemuck::cast_slice(&vertices),
                        usage: wgpu::BufferUsages::VERTEX,
                    })
            }
            MaterialMode::Source => {
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("look source vertices"),
                        contents: bytemuck::cast_slice(&source_vertices),
                        usage: wgpu::BufferUsages::VERTEX,
                    })
            }
        };
        let index_buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("look indices"),
                contents: bytemuck::cast_slice(&indices),
                usage: wgpu::BufferUsages::INDEX,
            });
        let instance_buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("look instances"),
                contents: bytemuck::cast_slice(&instances),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let (materials, textures) = if material_mode == MaterialMode::Source {
            self.upload_materials(scene, timings)?
        } else {
            (Vec::new(), Vec::new())
        };
        Ok(GpuScene {
            vertex_buffer,
            index_buffer,
            instance_buffer,
            draws,
            materials,
            _textures: textures,
        })
    }

    fn upload_materials(
        &self,
        scene: &CompiledScene,
        timings: &mut Timings,
    ) -> anyhow::Result<(Vec<GpuMaterial>, Vec<GpuTexture>)> {
        // A glTF texture can be referenced from an sRGB slot by one material
        // and a linear slot by another, so record which color spaces each one
        // is actually sampled in and upload a copy for each.
        let mut required = vec![[false; 2]; scene.textures.len()];
        for material in &scene.materials {
            let mut require = |reference: Option<crate::scene::TextureReference>, space| {
                if let Some(reference) = reference
                    && let Some(slot) = required.get_mut(reference.texture)
                {
                    slot[space as usize] = true;
                }
            };
            require(material.base_color_texture, ColorSpace::Srgb);
            require(material.emissive_texture, ColorSpace::Srgb);
            require(material.metallic_roughness_texture, ColorSpace::Linear);
            require(material.normal_texture, ColorSpace::Linear);
            require(material.occlusion_texture, ColorSpace::Linear);
        }

        let mut textures = Vec::with_capacity(scene.textures.len() + 4);
        let mut slots: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        for (index, texture) in scene.textures.iter().enumerate() {
            let spaces = [ColorSpace::Linear, ColorSpace::Srgb]
                .into_iter()
                .filter(|space| required[index][*space as usize])
                .collect::<Vec<_>>();
            if spaces.is_empty() {
                continue;
            }
            let fallback = if texture.decoded.is_none() {
                let decode_started = Instant::now();
                let decoded = image::load_from_memory(&texture.encoded)
                    .with_context(|| format!("failed to decode look texture {index}"))?
                    .to_rgba8();
                timings.accumulate("texture_decode", decode_started.elapsed());
                Some(crate::scene::DecodedTexture {
                    width: decoded.width(),
                    height: decoded.height(),
                    rgba: decoded.into_raw(),
                })
            } else {
                None
            };
            let decoded = texture
                .decoded
                .as_ref()
                .or(fallback.as_ref())
                .with_context(|| format!("texture {index} was not decoded"))?;
            let texture_started = Instant::now();
            for space in spaces {
                slots.insert((index, space as usize), textures.len());
                textures.push(self.upload_rgba_texture(
                    decoded.width,
                    decoded.height,
                    &decoded.rgba,
                    texture.sampler,
                    space,
                    &format!("look texture {index}"),
                ));
            }
            timings.accumulate("texture_upload", texture_started.elapsed());
        }

        let fallback_sampler = crate::scene::TextureSampler {
            mag_linear: true,
            min_linear: true,
            mipmap_linear: false,
            wrap_u: TextureWrap::Repeat,
            wrap_v: TextureWrap::Repeat,
        };
        // White stands in for both an sRGB base color and linear
        // metallic-roughness or occlusion, so it needs a copy per color space.
        let white_srgb_index = textures.len();
        textures.push(self.upload_rgba_texture(
            1,
            1,
            &[255, 255, 255, 255],
            fallback_sampler,
            ColorSpace::Srgb,
            "look white fallback",
        ));
        let white_linear_index = textures.len();
        textures.push(self.upload_rgba_texture(
            1,
            1,
            &[255, 255, 255, 255],
            fallback_sampler,
            ColorSpace::Linear,
            "look white linear fallback",
        ));
        let normal_index = textures.len();
        textures.push(self.upload_rgba_texture(
            1,
            1,
            &[128, 128, 255, 255],
            fallback_sampler,
            ColorSpace::Linear,
            "look normal fallback",
        ));
        let black_index = textures.len();
        textures.push(self.upload_rgba_texture(
            1,
            1,
            &[0, 0, 0, 255],
            fallback_sampler,
            ColorSpace::Srgb,
            "look black fallback",
        ));

        let mut materials = Vec::with_capacity(scene.materials.len());
        for material in &scene.materials {
            let slot = |reference: Option<crate::scene::TextureReference>,
                        space: ColorSpace,
                        fallback: usize| {
                reference
                    .and_then(|reference| slots.get(&(reference.texture, space as usize)).copied())
                    .unwrap_or(fallback)
            };
            let base_index = slot(
                material.base_color_texture,
                ColorSpace::Srgb,
                white_srgb_index,
            );
            let metallic_index = slot(
                material.metallic_roughness_texture,
                ColorSpace::Linear,
                white_linear_index,
            );
            let material_normal_index =
                slot(material.normal_texture, ColorSpace::Linear, normal_index);
            let emissive_index = slot(material.emissive_texture, ColorSpace::Srgb, black_index);
            let occlusion_index = slot(
                material.occlusion_texture,
                ColorSpace::Linear,
                white_linear_index,
            );
            let raw = material_raw(material);
            let uniform = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("look source material uniform"),
                    contents: bytemuck::bytes_of(&raw),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let base = &textures[base_index];
            let metallic = &textures[metallic_index];
            let normal = &textures[material_normal_index];
            let emissive = &textures[emissive_index];
            let occlusion = &textures[occlusion_index];
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("look source material bind group"),
                layout: &self.material_bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform.as_entire_binding(),
                    },
                    texture_entry(1, &base.view),
                    sampler_entry(2, &base.sampler),
                    texture_entry(3, &metallic.view),
                    sampler_entry(4, &metallic.sampler),
                    texture_entry(5, &normal.view),
                    sampler_entry(6, &normal.sampler),
                    texture_entry(7, &emissive.view),
                    sampler_entry(8, &emissive.sampler),
                    texture_entry(9, &occlusion.view),
                    sampler_entry(10, &occlusion.sampler),
                ],
            });
            materials.push(GpuMaterial {
                bind_group,
                _uniform: uniform,
                alpha_mode: material.alpha_mode,
                double_sided: material.double_sided,
            });
        }
        Ok((materials, textures))
    }

    fn upload_rgba_texture(
        &self,
        width: u32,
        height: u32,
        rgba: &[u8],
        sampler: crate::scene::TextureSampler,
        color_space: ColorSpace,
        label: &str,
    ) -> GpuTexture {
        // Storing the texture in the color space it will be sampled in keeps a
        // single view per texture. Reinterpreting one texture through both a
        // linear and an sRGB view instead needs the VIEW_FORMATS downlevel
        // flag, which the GL backend does not provide.
        let format = color_space.format();
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("look texture view"),
            format: Some(format),
            ..Default::default()
        });
        let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("look glTF sampler"),
            address_mode_u: address_mode(sampler.wrap_u),
            address_mode_v: address_mode(sampler.wrap_v),
            mag_filter: filter_mode(sampler.mag_linear),
            min_filter: filter_mode(sampler.min_linear),
            mipmap_filter: mipmap_filter_mode(sampler.mipmap_linear),
            ..Default::default()
        });
        GpuTexture {
            _texture: texture,
            view,
            sampler,
        }
    }

    fn render_atlas(
        &self,
        gpu_scene: &GpuScene,
        cameras: &[PreparedCamera],
        render: &RenderConfig,
        lighting: &LightingConfig,
        columns: u32,
        timings: &mut Timings,
    ) -> anyhow::Result<RenderedImage> {
        let tile_width = render.resolution[0];
        let tile_height = render.resolution[1];
        let columns = columns.min(cameras.len() as u32).max(1);
        let rows = (cameras.len() as u32).div_ceil(columns);
        let width = tile_width
            .checked_mul(columns)
            .context("atlas width overflowed")?;
        let height = tile_height
            .checked_mul(rows)
            .context("atlas height overflowed")?;
        let limit = self.device.limits().max_texture_dimension_2d;
        if width > limit || height > limit {
            anyhow::bail!(
                "atlas {}x{} exceeds GPU texture limit {} ({} columns of {}x{} tiles)",
                width,
                height,
                limit,
                columns,
                tile_width,
                tile_height
            );
        }

        let sample_count = if render.antialias { 4 } else { 1 };
        let background = parse_background_color(&render.background)?;
        let base_color = parse_hex_color(&render.base_color)?;
        let light_color = parse_hex_color(&lighting.color)?;
        let target_started = Instant::now();
        let output_texture =
            create_color_texture(&self.device, width, height, 1, "look atlas output");
        let output_view = output_texture.create_view(&Default::default());
        let multisample_texture = (sample_count > 1).then(|| {
            create_color_texture(
                &self.device,
                width,
                height,
                sample_count,
                "look atlas multisample color",
            )
        });
        let multisample_view = multisample_texture
            .as_ref()
            .map(|texture| texture.create_view(&Default::default()));
        let depth_texture = create_depth_texture(&self.device, width, height, sample_count);
        let depth_view = depth_texture.create_view(&Default::default());
        let padded_bytes_per_row = align_to(width * 4, COPY_ALIGNMENT);
        let readback_size = u64::from(padded_bytes_per_row) * u64::from(height);
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("look atlas readback"),
            size: readback_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let uniforms = cameras
            .iter()
            .map(|camera| {
                let globals = globals_raw(camera, lighting, base_color, light_color);
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("look atlas camera and lighting"),
                        contents: bytemuck::bytes_of(&globals),
                        usage: wgpu::BufferUsages::UNIFORM,
                    })
            })
            .collect::<Vec<_>>();
        let bind_groups = uniforms
            .iter()
            .map(|uniform| {
                self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("look atlas camera bind group"),
                    layout: &self.bind_group_layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform.as_entire_binding(),
                    }],
                })
            })
            .collect::<Vec<_>>();
        timings.record("gpu_target_prepare", target_started.elapsed());

        let technical_pipeline = if render.material_mode == MaterialMode::Technical {
            Some(
                if sample_count > 1 {
                    self.pipeline_multisample.as_ref()
                } else {
                    self.pipeline_single_sample.as_ref()
                }
                .context("technical pipeline was not initialized")?,
            )
        } else {
            None
        };
        let source_pipelines = if sample_count > 1 {
            self.source_multisample.as_ref()
        } else {
            self.source_single_sample.as_ref()
        };
        let render_started = Instant::now();
        let timestamp_query_set = self.timestamp_queries.then(|| {
            self.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("look atlas render timestamps"),
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            })
        });
        let timestamp_size = 2 * mem::size_of::<u64>() as u64;
        let timestamp_resolve = timestamp_query_set.as_ref().map(|_| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("look atlas timestamp resolve"),
                size: timestamp_size,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        });
        let timestamp_readback = timestamp_query_set.as_ref().map(|_| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("look atlas timestamp readback"),
                size: timestamp_size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("look atlas render"),
            });
        {
            let color_view = multisample_view.as_ref().unwrap_or(&output_view);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("look atlas render pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color_view,
                    depth_slice: None,
                    resolve_target: multisample_view.as_ref().map(|_| &output_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(background[0]),
                            g: f64::from(background[1]),
                            b: f64::from(background[2]),
                            a: f64::from(background[3]),
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: timestamp_query_set.as_ref().map(|query_set| {
                    wgpu::RenderPassTimestampWrites {
                        query_set,
                        beginning_of_pass_write_index: Some(0),
                        end_of_pass_write_index: Some(1),
                    }
                }),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            for (index, bind_group) in bind_groups.iter().enumerate() {
                let column = index as u32 % columns;
                let row = index as u32 / columns;
                let x = column * tile_width;
                let y = row * tile_height;
                pass.set_viewport(
                    x as f32,
                    y as f32,
                    tile_width as f32,
                    tile_height as f32,
                    0.0,
                    1.0,
                );
                pass.set_scissor_rect(x, y, tile_width, tile_height);
                pass.set_bind_group(0, bind_group, &[]);
                draw_gpu_scene(
                    &mut pass,
                    gpu_scene,
                    render.material_mode,
                    technical_pipeline,
                    source_pipelines,
                )?;
            }
            // The multisample resolve runs when this pass ends. On GL that
            // resolve is a scissor-clipped blit, so a leftover per-tile scissor
            // would resolve only the final tile and leave every other tile
            // unwritten. Restore full coverage before the pass closes.
            if multisample_view.is_some() {
                pass.set_viewport(0.0, 0.0, width as f32, height as f32, 0.0, 1.0);
                pass.set_scissor_rect(0, 0, width, height);
            }
        }
        encoder.copy_texture_to_buffer(
            output_texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        if let (Some(query_set), Some(resolve), Some(timestamp_readback)) = (
            timestamp_query_set.as_ref(),
            timestamp_resolve.as_ref(),
            timestamp_readback.as_ref(),
        ) {
            encoder.resolve_query_set(query_set, 0..2, resolve, 0);
            encoder.copy_buffer_to_buffer(resolve, 0, timestamp_readback, 0, timestamp_size);
        }
        self.queue.submit([encoder.finish()]);
        timings.record("gpu_encode_submit", render_started.elapsed());

        let readback_started = Instant::now();
        let (sender, receiver) = mpsc::sync_channel(1);
        readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        let timestamp_receiver = timestamp_readback.as_ref().map(|timestamp_readback| {
            let (sender, receiver) = mpsc::sync_channel(1);
            timestamp_readback
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |result| {
                    let _ = sender.send(result);
                });
            receiver
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .context("GPU atlas polling failed")?;
        receiver
            .recv()
            .context("GPU atlas readback callback was dropped")?
            .context("GPU atlas readback mapping failed")?;
        if let Some(receiver) = timestamp_receiver {
            receiver
                .recv()
                .context("GPU atlas timestamp callback was dropped")?
                .context("GPU atlas timestamp mapping failed")?;
        }
        let mapped = readback
            .slice(..)
            .get_mapped_range()
            .context("failed to access mapped atlas")?;
        let mut rgba = vec![0_u8; width as usize * height as usize * 4];
        for row in 0..height as usize {
            let source_start = row * padded_bytes_per_row as usize;
            let source_end = source_start + width as usize * 4;
            let target_start = row * width as usize * 4;
            rgba[target_start..target_start + width as usize * 4]
                .copy_from_slice(&mapped[source_start..source_end]);
        }
        drop(mapped);
        readback.unmap();
        if let Some(timestamp_readback) = timestamp_readback {
            let mapped = timestamp_readback
                .slice(..)
                .get_mapped_range()
                .context("failed to access GPU atlas timestamps")?;
            let timestamps = bytemuck::cast_slice::<u8, u64>(&mapped);
            let ticks = timestamps[1].saturating_sub(timestamps[0]);
            let milliseconds = ticks as f64 * f64::from(self.queue.get_timestamp_period()) / 1.0e6;
            timings.set_ms("gpu_render", milliseconds);
            drop(mapped);
            timestamp_readback.unmap();
        }
        timings.record("gpu_readback", readback_started.elapsed());
        self.check_device_errors("atlas render")?;

        let tiles = cameras
            .iter()
            .enumerate()
            .map(|(index, camera)| RenderedTile {
                view: camera.id.clone(),
                x: index as u32 % columns * tile_width,
                y: index as u32 / columns * tile_height,
                width: tile_width,
                height: tile_height,
            })
            .collect();
        Ok(RenderedImage {
            view: "atlas".to_owned(),
            width,
            height,
            rgba,
            tiles,
        })
    }
}

fn globals_raw(
    camera: &PreparedCamera,
    lighting: &LightingConfig,
    base_color: [f32; 4],
    light_color: [f32; 4],
) -> GlobalsRaw {
    let (light_directions, light_colors, ambient) = match lighting.preset {
        LightingPreset::Technical => {
            let mut directions = [[0.0; 4]; 5];
            let mut colors = [[0.0; 4]; 5];
            directions[0] = [
                lighting.direction[0],
                lighting.direction[1],
                lighting.direction[2],
                0.0,
            ];
            colors[0] = [
                light_color[0],
                light_color[1],
                light_color[2],
                lighting.intensity,
            ];
            (directions, colors, lighting.ambient)
        }
        LightingPreset::F3dMatch => f3d_35_light_kit(camera, lighting.intensity),
        LightingPreset::Studio => rig_from_specs(
            camera,
            &STUDIO_LIGHTS,
            light_color,
            lighting.intensity,
            lighting.ambient,
        ),
        LightingPreset::Gallery => rig_from_specs(
            camera,
            &GALLERY_LIGHTS,
            light_color,
            lighting.intensity,
            lighting.ambient,
        ),
        LightingPreset::CadArt => rig_from_specs(
            camera,
            &CAD_ART_LIGHTS,
            light_color,
            lighting.intensity,
            lighting.ambient,
        ),
        LightingPreset::Blueprint => rig_from_specs(
            camera,
            &BLUEPRINT_LIGHTS,
            light_color,
            lighting.intensity,
            lighting.ambient,
        ),
        LightingPreset::Clay => rig_from_specs(
            camera,
            &CLAY_LIGHTS,
            light_color,
            lighting.intensity,
            lighting.ambient,
        ),
        LightingPreset::Anodized => rig_from_specs(
            camera,
            &ANODIZED_LIGHTS,
            light_color,
            lighting.intensity,
            lighting.ambient,
        ),
        LightingPreset::Paper => rig_from_specs(
            camera,
            &PAPER_LIGHTS,
            light_color,
            lighting.intensity,
            lighting.ambient,
        ),
    };
    GlobalsRaw {
        view_projection: camera.view_projection.to_cols_array_2d(),
        light_directions,
        light_colors,
        base_color,
        camera_position: [
            camera.position[0],
            camera.position[1],
            camera.position[2],
            1.0,
        ],
        ambient: [ambient, 0.0, 0.0, 0.0],
    }
}

struct RigLight {
    elevation_deg: f32,
    azimuth_deg: f32,
    rgb: [f32; 3],
    intensity: f32,
}

const STUDIO_LIGHTS: [RigLight; 5] = [
    // Warm key, cool broad fill, crisp rim, subtle contour kicker, gentle bounce.
    RigLight {
        elevation_deg: 38.0,
        azimuth_deg: -32.0,
        rgb: [1.0, 0.96, 0.90],
        intensity: 1.15,
    },
    RigLight {
        elevation_deg: 18.0,
        azimuth_deg: 48.0,
        rgb: [0.84, 0.91, 1.0],
        intensity: 0.50,
    },
    RigLight {
        elevation_deg: 28.0,
        azimuth_deg: 148.0,
        rgb: [0.95, 0.97, 1.0],
        intensity: 0.72,
    },
    RigLight {
        elevation_deg: 12.0,
        azimuth_deg: -135.0,
        rgb: [0.98, 0.95, 0.92],
        intensity: 0.42,
    },
    RigLight {
        elevation_deg: -45.0,
        azimuth_deg: 0.0,
        rgb: [0.88, 0.90, 0.94],
        intensity: 0.22,
    },
];

const GALLERY_LIGHTS: [RigLight; 5] = [
    // High warm spot, restrained cool fill, grazing rear/side rims, soft floor lift.
    RigLight {
        elevation_deg: 62.0,
        azimuth_deg: -22.0,
        rgb: [1.0, 0.93, 0.84],
        intensity: 1.45,
    },
    RigLight {
        elevation_deg: 8.0,
        azimuth_deg: 55.0,
        rgb: [0.78, 0.86, 1.0],
        intensity: 0.30,
    },
    RigLight {
        elevation_deg: 35.0,
        azimuth_deg: 165.0,
        rgb: [0.96, 0.96, 1.0],
        intensity: 0.65,
    },
    RigLight {
        elevation_deg: 22.0,
        azimuth_deg: -155.0,
        rgb: [0.98, 0.93, 0.88],
        intensity: 0.38,
    },
    RigLight {
        elevation_deg: -65.0,
        azimuth_deg: 0.0,
        rgb: [0.80, 0.82, 0.88],
        intensity: 0.14,
    },
];

const CAD_ART_LIGHTS: [RigLight; 5] = [
    // Clean neutral-warm key, bright sky fill, dual edge rims, underface bounce.
    RigLight {
        elevation_deg: 45.0,
        azimuth_deg: 35.0,
        rgb: [1.0, 0.98, 0.95],
        intensity: 1.05,
    },
    RigLight {
        elevation_deg: 25.0,
        azimuth_deg: -50.0,
        rgb: [0.86, 0.92, 1.0],
        intensity: 0.58,
    },
    RigLight {
        elevation_deg: 18.0,
        azimuth_deg: 130.0,
        rgb: [0.92, 0.95, 1.0],
        intensity: 0.52,
    },
    RigLight {
        elevation_deg: 18.0,
        azimuth_deg: -130.0,
        rgb: [0.95, 0.96, 1.0],
        intensity: 0.46,
    },
    RigLight {
        elevation_deg: -55.0,
        azimuth_deg: 15.0,
        rgb: [0.92, 0.94, 0.96],
        intensity: 0.28,
    },
];

const BLUEPRINT_LIGHTS: [RigLight; 5] = [
    // Crisp cool cyan-white key, drafting-blue fill, dual ice rims, slate bounce.
    RigLight {
        elevation_deg: 42.0,
        azimuth_deg: -30.0,
        rgb: [0.88, 0.96, 1.0],
        intensity: 1.12,
    },
    RigLight {
        elevation_deg: 20.0,
        azimuth_deg: 52.0,
        rgb: [0.58, 0.78, 1.0],
        intensity: 0.54,
    },
    RigLight {
        elevation_deg: 24.0,
        azimuth_deg: 142.0,
        rgb: [0.90, 0.97, 1.0],
        intensity: 0.68,
    },
    RigLight {
        elevation_deg: 16.0,
        azimuth_deg: -138.0,
        rgb: [0.76, 0.90, 1.0],
        intensity: 0.46,
    },
    RigLight {
        elevation_deg: -50.0,
        azimuth_deg: 0.0,
        rgb: [0.45, 0.62, 0.88],
        intensity: 0.22,
    },
];

const CLAY_LIGHTS: [RigLight; 5] = [
    // Soft warm matte key, generous neutral-cool fill, subtle rim, wrap kicker, warm bounce.
    RigLight {
        elevation_deg: 40.0,
        azimuth_deg: -36.0,
        rgb: [1.0, 0.95, 0.88],
        intensity: 0.96,
    },
    RigLight {
        elevation_deg: 22.0,
        azimuth_deg: 46.0,
        rgb: [0.90, 0.92, 0.96],
        intensity: 0.62,
    },
    RigLight {
        elevation_deg: 30.0,
        azimuth_deg: 150.0,
        rgb: [0.98, 0.96, 0.92],
        intensity: 0.48,
    },
    RigLight {
        elevation_deg: 10.0,
        azimuth_deg: -125.0,
        rgb: [0.96, 0.92, 0.86],
        intensity: 0.34,
    },
    RigLight {
        elevation_deg: -58.0,
        azimuth_deg: 0.0,
        rgb: [0.95, 0.91, 0.86],
        intensity: 0.30,
    },
];

const ANODIZED_LIGHTS: [RigLight; 5] = [
    // Cool machined-metal key, steel-blue fill, sharp dual grazing rims, cool bounce.
    RigLight {
        elevation_deg: 36.0,
        azimuth_deg: -28.0,
        rgb: [0.92, 0.96, 1.0],
        intensity: 1.20,
    },
    RigLight {
        elevation_deg: 16.0,
        azimuth_deg: 56.0,
        rgb: [0.68, 0.78, 0.94],
        intensity: 0.42,
    },
    RigLight {
        elevation_deg: 32.0,
        azimuth_deg: 145.0,
        rgb: [0.88, 0.94, 1.0],
        intensity: 0.88,
    },
    RigLight {
        elevation_deg: 14.0,
        azimuth_deg: -148.0,
        rgb: [0.76, 0.86, 1.0],
        intensity: 0.62,
    },
    RigLight {
        elevation_deg: -52.0,
        azimuth_deg: 0.0,
        rgb: [0.60, 0.68, 0.80],
        intensity: 0.18,
    },
];

const PAPER_LIGHTS: [RigLight; 5] = [
    // Warm archival drafting key, broad neutral fill, gentle edge rims, paper bounce.
    RigLight {
        elevation_deg: 48.0,
        azimuth_deg: 32.0,
        rgb: [1.0, 0.97, 0.92],
        intensity: 0.92,
    },
    RigLight {
        elevation_deg: 28.0,
        azimuth_deg: -48.0,
        rgb: [0.94, 0.95, 0.97],
        intensity: 0.64,
    },
    RigLight {
        elevation_deg: 22.0,
        azimuth_deg: 138.0,
        rgb: [0.98, 0.97, 0.94],
        intensity: 0.42,
    },
    RigLight {
        elevation_deg: 16.0,
        azimuth_deg: -132.0,
        rgb: [0.97, 0.95, 0.91],
        intensity: 0.36,
    },
    RigLight {
        elevation_deg: -60.0,
        azimuth_deg: 10.0,
        rgb: [0.98, 0.96, 0.92],
        intensity: 0.32,
    },
];

fn camera_basis(camera: &PreparedCamera) -> (Vec3, Vec3, Vec3) {
    let position = Vec3::from_array(camera.position);
    let target = Vec3::from_array(camera.target);
    let back = (position - target).normalize_or_zero();
    let configured_up = Vec3::from_array(camera.up).normalize_or_zero();
    let forward = -back;
    let right = forward.cross(configured_up).normalize_or_zero();
    let up = right.cross(forward).normalize_or_zero();
    (back, right, up)
}

fn camera_light_ray(
    back: Vec3,
    right: Vec3,
    up: Vec3,
    elevation_deg: f32,
    azimuth_deg: f32,
) -> [f32; 4] {
    let elevation = elevation_deg.to_radians();
    let azimuth = azimuth_deg.to_radians();
    let toward_light = back * elevation.cos() * azimuth.cos()
        + right * elevation.cos() * azimuth.sin()
        + up * elevation.sin();
    (-toward_light.normalize_or_zero()).extend(0.0).to_array()
}

fn rig_from_specs(
    camera: &PreparedCamera,
    specs: &[RigLight; 5],
    tint: [f32; 4],
    intensity_scale: f32,
    ambient: f32,
) -> ([[f32; 4]; 5], [[f32; 4]; 5], f32) {
    let (back, right, up) = camera_basis(camera);
    let mut directions = [[0.0; 4]; 5];
    let mut colors = [[0.0; 4]; 5];
    for (index, spec) in specs.iter().enumerate() {
        directions[index] = camera_light_ray(back, right, up, spec.elevation_deg, spec.azimuth_deg);
        colors[index] = [
            spec.rgb[0] * tint[0],
            spec.rgb[1] * tint[1],
            spec.rgb[2] * tint[2],
            spec.intensity * intensity_scale,
        ];
    }
    (directions, colors, ambient)
}

/// Reproduces vtkLightKit's defaults as used by F3D 3.5. Camera-light angles
/// are elevation/azimuth pairs and all five directions are stored as rays
/// traveling from the light toward the model.
fn f3d_35_light_kit(
    camera: &PreparedCamera,
    intensity_scale: f32,
) -> ([[f32; 4]; 5], [[f32; 4]; 5], f32) {
    let (back, right, up) = camera_basis(camera);
    let ray = |elevation: f32, azimuth: f32| camera_light_ray(back, right, up, elevation, azimuth);
    let directions = [
        // vtkLightKit adds the headlight first, followed by key, fill, backs.
        (-back).extend(0.0).to_array(),
        ray(50.0, 10.0),
        ray(-75.0, -10.0),
        ray(0.0, 110.0),
        ray(0.0, -110.0),
    ];
    // Exact linear interpolation of vtkLightKit's 64-entry warmth table at
    // warmth 0.5 (neutral), 0.6 (key), and 0.4 (fill).
    let neutral = [0.9998, 0.9998, 0.9998];
    let warm = [1.0, 0.97232, 0.90222];
    let cool = [0.90824, 0.93314, 1.0];
    let color =
        |rgb: [f32; 3], intensity: f32| [rgb[0], rgb[1], rgb[2], intensity * intensity_scale];
    let colors = [
        color(neutral, 0.75 / 3.0),
        color(warm, 0.75),
        color(cool, 0.75 / 3.0),
        color(neutral, 0.75 / 3.5),
        color(neutral, 0.75 / 3.5),
    ];
    (directions, colors, 0.0)
}

fn draw_gpu_scene<'a>(
    pass: &mut wgpu::RenderPass<'a>,
    gpu_scene: &'a GpuScene,
    material_mode: MaterialMode,
    technical_pipeline: Option<&'a wgpu::RenderPipeline>,
    source_pipelines: Option<&'a SourcePipelines>,
) -> anyhow::Result<()> {
    pass.set_vertex_buffer(0, gpu_scene.vertex_buffer.slice(..));
    pass.set_vertex_buffer(1, gpu_scene.instance_buffer.slice(..));
    pass.set_index_buffer(gpu_scene.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
    if material_mode == MaterialMode::Technical {
        pass.set_pipeline(technical_pipeline.context("technical pipeline was not initialized")?);
        for draw in &gpu_scene.draws {
            pass.draw_indexed(draw.indices.clone(), 0, draw.instances.clone());
        }
    } else {
        let source_pipelines =
            source_pipelines.context("source material pipelines were not initialized")?;
        for blend_phase in [false, true] {
            for draw in &gpu_scene.draws {
                let material = gpu_scene
                    .materials
                    .get(draw.material)
                    .with_context(|| format!("material {} was not uploaded", draw.material))?;
                if (material.alpha_mode == AlphaMode::Blend) != blend_phase {
                    continue;
                }
                pass.set_pipeline(
                    source_pipelines.select(material.alpha_mode, material.double_sided),
                );
                pass.set_bind_group(1, &material.bind_group, &[]);
                pass.draw_indexed(draw.indices.clone(), 0, draw.instances.clone());
            }
        }
    }
    Ok(())
}

impl Renderer for WgpuRenderer {
    fn fingerprint(&self) -> &HardwareFingerprint {
        &self.fingerprint
    }

    fn render_views(
        &mut self,
        scene: &CompiledScene,
        cameras: &[PreparedCamera],
        render: &RenderConfig,
        lighting: &LightingConfig,
    ) -> anyhow::Result<RenderBatch> {
        if cameras.is_empty() {
            anyhow::bail!("render batch contains no cameras");
        }
        let mut timings = Timings::default();

        let width = render.resolution[0];
        let height = render.resolution[1];
        let sample_count = if render.antialias { 4 } else { 1 };
        self.ensure_pipeline(render.material_mode, sample_count, &mut timings);

        let cache_started = Instant::now();
        let cached_scene = self
            .cached_scenes
            .iter()
            .find(|cached| {
                cached.source_hash == scene.source_hash
                    && cached.material_mode == render.material_mode
            })
            .map(|cached| Arc::clone(&cached.scene));
        timings.record("gpu_scene_cache_lookup", cache_started.elapsed());
        let gpu_scene = if let Some(cached_scene) = cached_scene {
            cached_scene
        } else {
            let upload_started = Instant::now();
            let uploaded =
                Arc::new(self.upload_scene(scene, render.material_mode, &mut timings)?);
            timings.record("gpu_upload", upload_started.elapsed());
            // Resource creation validates eagerly, so an unsupported texture or
            // buffer is caught here rather than after a wrong image is written.
            self.check_device_errors("scene upload")?;
            self.cached_scenes.push(CachedGpuScene {
                source_hash: scene.source_hash.clone(),
                material_mode: render.material_mode,
                scene: Arc::clone(&uploaded),
            });
            // The daemon keeps a small multi-session GPU working set. A full
            // byte-aware LRU can replace this bound without changing the
            // renderer/session contract.
            if self.cached_scenes.len() > 4 {
                self.cached_scenes.remove(0);
            }
            uploaded
        };

        if let Some(columns) = render.atlas_columns {
            let image = self.render_atlas(
                gpu_scene.as_ref(),
                cameras,
                render,
                lighting,
                columns,
                &mut timings,
            )?;
            return Ok(RenderBatch {
                images: vec![image],
                timings,
            });
        }

        let padded_bytes_per_row = align_to(width * 4, COPY_ALIGNMENT);
        let readback_size = u64::from(padded_bytes_per_row) * u64::from(height);
        let background = parse_background_color(&render.background)?;
        let base_color = parse_hex_color(&render.base_color)?;
        let light_color = parse_hex_color(&lighting.color)?;
        let target_started = Instant::now();
        let mut available_resources = mem::take(&mut self.view_pool);
        let mut resources = Vec::with_capacity(cameras.len());

        for camera in cameras {
            let globals = globals_raw(camera, lighting, base_color, light_color);
            if let Some(index) = available_resources.iter().position(|resource| {
                resource.width == width
                    && resource.height == height
                    && resource.sample_count == sample_count
            }) {
                let mut resource = available_resources.swap_remove(index);
                resource.id.clone_from(&camera.id);
                self.queue
                    .write_buffer(&resource.uniform, 0, bytemuck::bytes_of(&globals));
                resources.push(resource);
                continue;
            }

            let output_texture =
                create_color_texture(&self.device, width, height, 1, "look output");
            let output_view = output_texture.create_view(&Default::default());
            let multisample_texture = (sample_count > 1).then(|| {
                create_color_texture(
                    &self.device,
                    width,
                    height,
                    sample_count,
                    "look multisample color",
                )
            });
            let multisample_view = multisample_texture
                .as_ref()
                .map(|texture| texture.create_view(&Default::default()));
            let depth_texture = create_depth_texture(&self.device, width, height, sample_count);
            let depth_view = depth_texture.create_view(&Default::default());
            let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("look readback"),
                size: readback_size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let uniform = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("look camera and lighting"),
                    contents: bytemuck::bytes_of(&globals),
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                });
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("look camera and lighting bind group"),
                layout: &self.bind_group_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                }],
            });
            resources.push(ViewResources {
                id: camera.id.clone(),
                width,
                height,
                sample_count,
                output_texture,
                output_view,
                _multisample_texture: multisample_texture,
                multisample_view,
                _depth_texture: depth_texture,
                depth_view,
                readback,
                bind_group,
                uniform,
            });
        }
        timings.record("gpu_target_prepare", target_started.elapsed());

        let render_started = Instant::now();
        let timestamp_count = resources.len() as u32 * 2;
        let timestamp_query_set = self.timestamp_queries.then(|| {
            self.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("look render timestamps"),
                ty: wgpu::QueryType::Timestamp,
                count: timestamp_count,
            })
        });
        let timestamp_size = u64::from(timestamp_count) * mem::size_of::<u64>() as u64;
        let timestamp_resolve = timestamp_query_set.as_ref().map(|_| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("look timestamp resolve"),
                size: timestamp_size,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        });
        let timestamp_readback = timestamp_query_set.as_ref().map(|_| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("look timestamp readback"),
                size: timestamp_size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("look render batch"),
            });
        let technical_pipeline = if render.material_mode == MaterialMode::Technical {
            Some(
                if sample_count > 1 {
                    self.pipeline_multisample.as_ref()
                } else {
                    self.pipeline_single_sample.as_ref()
                }
                .context("technical pipeline was not initialized")?,
            )
        } else {
            None
        };
        let source_pipelines = if sample_count > 1 {
            self.source_multisample.as_ref()
        } else {
            self.source_single_sample.as_ref()
        };
        for (resource_index, resource) in resources.iter().enumerate() {
            let color_view = resource
                .multisample_view
                .as_ref()
                .unwrap_or(&resource.output_view);
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("look render pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: color_view,
                        depth_slice: None,
                        resolve_target: resource
                            .multisample_view
                            .as_ref()
                            .map(|_| &resource.output_view),
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: f64::from(background[0]),
                                g: f64::from(background[1]),
                                b: f64::from(background[2]),
                                a: f64::from(background[3]),
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &resource.depth_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Discard,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: timestamp_query_set.as_ref().map(|query_set| {
                        wgpu::RenderPassTimestampWrites {
                            query_set,
                            beginning_of_pass_write_index: Some(resource_index as u32 * 2),
                            end_of_pass_write_index: Some(resource_index as u32 * 2 + 1),
                        }
                    }),
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_bind_group(0, &resource.bind_group, &[]);
                pass.set_vertex_buffer(0, gpu_scene.vertex_buffer.slice(..));
                pass.set_vertex_buffer(1, gpu_scene.instance_buffer.slice(..));
                pass.set_index_buffer(gpu_scene.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                if render.material_mode == MaterialMode::Technical {
                    pass.set_pipeline(
                        technical_pipeline.context("technical pipeline was not initialized")?,
                    );
                    for draw in &gpu_scene.draws {
                        pass.draw_indexed(draw.indices.clone(), 0, draw.instances.clone());
                    }
                } else {
                    let source_pipelines = source_pipelines
                        .context("source material pipelines were not initialized")?;
                    // Draw opaque and alpha-masked material batches first, then
                    // blended batches. Geometry remains shared between both.
                    for blend_phase in [false, true] {
                        for draw in &gpu_scene.draws {
                            let material =
                                gpu_scene.materials.get(draw.material).with_context(|| {
                                    format!("material {} was not uploaded", draw.material)
                                })?;
                            if (material.alpha_mode == AlphaMode::Blend) != blend_phase {
                                continue;
                            }
                            pass.set_pipeline(
                                source_pipelines.select(material.alpha_mode, material.double_sided),
                            );
                            pass.set_bind_group(1, &material.bind_group, &[]);
                            pass.draw_indexed(draw.indices.clone(), 0, draw.instances.clone());
                        }
                    }
                }
            }
            encoder.copy_texture_to_buffer(
                resource.output_texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &resource.readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(padded_bytes_per_row),
                        rows_per_image: Some(height),
                    },
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
        if let (Some(query_set), Some(resolve), Some(readback)) = (
            timestamp_query_set.as_ref(),
            timestamp_resolve.as_ref(),
            timestamp_readback.as_ref(),
        ) {
            encoder.resolve_query_set(query_set, 0..timestamp_count, resolve, 0);
            encoder.copy_buffer_to_buffer(resolve, 0, readback, 0, timestamp_size);
        }
        self.queue.submit([encoder.finish()]);
        timings.record("gpu_encode_submit", render_started.elapsed());

        let readback_started = Instant::now();
        let mut receivers = Vec::with_capacity(resources.len());
        for resource in &resources {
            let (sender, receiver) = mpsc::sync_channel(1);
            resource
                .readback
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |result| {
                    let _ = sender.send(result);
                });
            receivers.push(receiver);
        }
        let timestamp_receiver = timestamp_readback.as_ref().map(|readback| {
            let (sender, receiver) = mpsc::sync_channel(1);
            readback
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |result| {
                    let _ = sender.send(result);
                });
            receiver
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .context("GPU polling failed")?;
        for receiver in receivers {
            receiver
                .recv()
                .context("GPU readback callback was dropped")?
                .context("GPU readback mapping failed")?;
        }
        if let Some(receiver) = timestamp_receiver {
            receiver
                .recv()
                .context("GPU timestamp callback was dropped")?
                .context("GPU timestamp mapping failed")?;
        }

        let mut images = Vec::with_capacity(resources.len());
        for resource in &resources {
            let mapped = resource
                .readback
                .slice(..)
                .get_mapped_range()
                .context("failed to access mapped GPU readback")?;
            let mut rgba = vec![0_u8; width as usize * height as usize * 4];
            for row in 0..height as usize {
                let source_start = row * padded_bytes_per_row as usize;
                let source_end = source_start + width as usize * 4;
                let target_start = row * width as usize * 4;
                rgba[target_start..target_start + width as usize * 4]
                    .copy_from_slice(&mapped[source_start..source_end]);
            }
            drop(mapped);
            resource.readback.unmap();
            images.push(RenderedImage {
                view: resource.id.clone(),
                width,
                height,
                rgba,
                tiles: Vec::new(),
            });
        }
        self.view_pool = resources;
        if let Some(readback) = timestamp_readback {
            let mapped = readback
                .slice(..)
                .get_mapped_range()
                .context("failed to access GPU timestamps")?;
            let timestamps = bytemuck::cast_slice::<u8, u64>(&mapped);
            let ticks = timestamps
                .chunks_exact(2)
                .map(|pair| pair[1].saturating_sub(pair[0]))
                .sum::<u64>();
            let milliseconds = ticks as f64 * f64::from(self.queue.get_timestamp_period()) / 1.0e6;
            timings.set_ms("gpu_render", milliseconds);
            drop(mapped);
            readback.unmap();
        }
        timings.record("gpu_readback", readback_started.elapsed());
        self.check_device_errors("view render")?;
        Ok(RenderBatch { images, timings })
    }
}

fn source_material_layout_entries() -> Vec<wgpu::BindGroupLayoutEntry> {
    let mut entries = vec![wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }];
    for (texture_binding, sampler_binding) in [(1, 2), (3, 4), (5, 6), (7, 8), (9, 10)] {
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: texture_binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: sampler_binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        });
    }
    entries
}

fn material_raw(material: &SourceMaterial) -> MaterialRaw {
    let texture_set = |reference: Option<crate::scene::TextureReference>| {
        reference
            .map(|reference| reference.tex_coord as f32)
            .unwrap_or(0.0)
    };
    let alpha_mode = match material.alpha_mode {
        AlphaMode::Opaque => 0.0,
        AlphaMode::Mask => 1.0,
        AlphaMode::Blend => 2.0,
    };
    MaterialRaw {
        base_color_factor: material.base_color_factor,
        emissive_alpha_cutoff: [
            material.emissive_factor[0],
            material.emissive_factor[1],
            material.emissive_factor[2],
            material.alpha_cutoff,
        ],
        metallic_roughness_normal_occlusion: [
            material.metallic_factor,
            material.roughness_factor,
            material.normal_scale,
            material.occlusion_strength,
        ],
        tex_coord_sets: [
            texture_set(material.base_color_texture),
            texture_set(material.metallic_roughness_texture),
            texture_set(material.normal_texture),
            texture_set(material.emissive_texture),
        ],
        occlusion_alpha_mode: [
            texture_set(material.occlusion_texture),
            alpha_mode,
            if material.unlit { 1.0 } else { 0.0 },
            0.0,
        ],
    }
}

fn texture_entry(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

fn sampler_entry(binding: u32, sampler: &wgpu::Sampler) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::Sampler(sampler),
    }
}

fn address_mode(wrap: TextureWrap) -> wgpu::AddressMode {
    match wrap {
        TextureWrap::ClampToEdge => wgpu::AddressMode::ClampToEdge,
        TextureWrap::MirroredRepeat => wgpu::AddressMode::MirrorRepeat,
        TextureWrap::Repeat => wgpu::AddressMode::Repeat,
    }
}

fn filter_mode(linear: bool) -> wgpu::FilterMode {
    if linear {
        wgpu::FilterMode::Linear
    } else {
        wgpu::FilterMode::Nearest
    }
}

fn mipmap_filter_mode(linear: bool) -> wgpu::MipmapFilterMode {
    if linear {
        wgpu::MipmapFilterMode::Linear
    } else {
        wgpu::MipmapFilterMode::Nearest
    }
}

fn create_source_pipelines(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    sample_count: u32,
) -> SourcePipelines {
    SourcePipelines {
        opaque_culled: create_source_pipeline(device, shader, layout, sample_count, false, false),
        opaque_double_sided: create_source_pipeline(
            device,
            shader,
            layout,
            sample_count,
            false,
            true,
        ),
        blend_culled: create_source_pipeline(device, shader, layout, sample_count, true, false),
        blend_double_sided: create_source_pipeline(
            device,
            shader,
            layout,
            sample_count,
            true,
            true,
        ),
    }
}

fn create_source_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    sample_count: u32,
    blend: bool,
    double_sided: bool,
) -> wgpu::RenderPipeline {
    const VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 5] = [
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x3,
            offset: 0,
            shader_location: 0,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x3,
            offset: 12,
            shader_location: 1,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x2,
            offset: 24,
            shader_location: 9,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x2,
            offset: 32,
            shader_location: 10,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 40,
            shader_location: 11,
        },
    ];
    const INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 7] = [
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 0,
            shader_location: 2,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 16,
            shader_location: 3,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 32,
            shader_location: 4,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 48,
            shader_location: 5,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 64,
            shader_location: 6,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 80,
            shader_location: 7,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 96,
            shader_location: 8,
        },
    ];
    let buffers = [
        Some(wgpu::VertexBufferLayout {
            array_stride: mem::size_of::<SourceVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &VERTEX_ATTRIBUTES,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: mem::size_of::<InstanceRaw>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &INSTANCE_ATTRIBUTES,
        }),
    ];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("look source material pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vertex_main"),
            compilation_options: Default::default(),
            buffers: &buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: if double_sided {
                None
            } else {
                Some(wgpu::Face::Back)
            },
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(!blend),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: sample_count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fragment_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: COLOR_FORMAT,
                blend: blend.then_some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn create_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    sample_count: u32,
) -> wgpu::RenderPipeline {
    const VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 2] = [
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x3,
            offset: 0,
            shader_location: 0,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x3,
            offset: 12,
            shader_location: 1,
        },
    ];
    const INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 7] = [
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 0,
            shader_location: 2,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 16,
            shader_location: 3,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 32,
            shader_location: 4,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 48,
            shader_location: 5,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 64,
            shader_location: 6,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 80,
            shader_location: 7,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 96,
            shader_location: 8,
        },
    ];
    let vertex_buffers = [
        Some(wgpu::VertexBufferLayout {
            array_stride: mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &VERTEX_ATTRIBUTES,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: mem::size_of::<InstanceRaw>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &INSTANCE_ATTRIBUTES,
        }),
    ];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("look technical pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vertex_main"),
            compilation_options: Default::default(),
            buffers: &vertex_buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: Some(wgpu::Face::Back),
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: sample_count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fragment_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: COLOR_FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn create_color_texture(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    sample_count: u32,
    label: &str,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format: COLOR_FORMAT,
        usage: if sample_count == 1 {
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC
        } else {
            wgpu::TextureUsages::RENDER_ATTACHMENT
        },
        view_formats: &[],
    })
}

fn create_depth_texture(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    sample_count: u32,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("look depth"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
}

fn align_to(value: u32, alignment: u32) -> u32 {
    value.div_ceil(alignment) * alignment
}

#[cfg(test)]
mod tests {
    use glam::Mat4;

    use super::*;

    fn test_camera() -> PreparedCamera {
        PreparedCamera {
            id: "iso".to_owned(),
            view_projection: Mat4::IDENTITY,
            position: [3.0, 3.0, 3.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
        }
    }

    #[test]
    fn light_rigs_are_deterministic() {
        let camera = test_camera();
        let base_color = [0.7, 0.75, 0.8, 1.0];
        let light_color = [1.0, 1.0, 1.0, 1.0];
        for preset in [
            LightingPreset::Technical,
            LightingPreset::F3dMatch,
            LightingPreset::Studio,
            LightingPreset::Gallery,
            LightingPreset::CadArt,
            LightingPreset::Blueprint,
            LightingPreset::Clay,
            LightingPreset::Anodized,
            LightingPreset::Paper,
        ] {
            let lighting = LightingConfig {
                preset,
                ambient: preset.default_ambient(),
                intensity: preset.default_intensity(),
                ..LightingConfig::default()
            };
            let first = globals_raw(&camera, &lighting, base_color, light_color);
            let second = globals_raw(&camera, &lighting, base_color, light_color);
            assert_eq!(first.light_directions, second.light_directions);
            assert_eq!(first.light_colors, second.light_colors);
            assert_eq!(first.ambient, second.ambient);
        }
    }

    #[test]
    fn art_presets_populate_five_normalized_lights() {
        let camera = test_camera();
        let base_color = [0.7, 0.75, 0.8, 1.0];
        let light_color = [1.0, 1.0, 1.0, 1.0];
        for preset in [
            LightingPreset::Studio,
            LightingPreset::Gallery,
            LightingPreset::CadArt,
            LightingPreset::Blueprint,
            LightingPreset::Clay,
            LightingPreset::Anodized,
            LightingPreset::Paper,
        ] {
            let lighting = LightingConfig {
                preset,
                ambient: preset.default_ambient(),
                intensity: preset.default_intensity(),
                ..LightingConfig::default()
            };
            let globals = globals_raw(&camera, &lighting, base_color, light_color);
            for index in 0..5 {
                let d = Vec3::new(
                    globals.light_directions[index][0],
                    globals.light_directions[index][1],
                    globals.light_directions[index][2],
                );
                assert!(d.is_finite());
                assert!((d.length() - 1.0).abs() < 1.0e-4);
                let c = globals.light_colors[index];
                assert!(c[0].is_finite() && c[0] >= 0.0);
                assert!(c[1].is_finite() && c[1] >= 0.0);
                assert!(c[2].is_finite() && c[2] >= 0.0);
                assert!(c[3].is_finite() && c[3] > 0.0);
            }
            assert_eq!(globals.ambient[0], preset.default_ambient());
        }
    }

    #[test]
    fn art_presets_respect_tint_intensity_and_ambient() {
        let camera = test_camera();
        let base_color = [1.0, 1.0, 1.0, 1.0];
        let neutral = [1.0, 1.0, 1.0, 1.0];
        let tinted = [0.5, 0.8, 0.9, 1.0];
        let base_cfg = LightingConfig {
            preset: LightingPreset::Studio,
            ambient: 0.11,
            intensity: 1.0,
            ..LightingConfig::default()
        };
        let scaled_cfg = LightingConfig {
            intensity: 2.0,
            ..base_cfg.clone()
        };
        let g_base = globals_raw(&camera, &base_cfg, base_color, neutral);
        let g_tinted = globals_raw(&camera, &base_cfg, base_color, tinted);
        let g_scaled = globals_raw(&camera, &scaled_cfg, base_color, neutral);
        assert_eq!(g_base.ambient[0], 0.11);
        for index in 0..5 {
            assert!(
                (g_scaled.light_colors[index][3] - 2.0 * g_base.light_colors[index][3]).abs()
                    < 1.0e-6
            );
            for channel in 0..3 {
                assert!(
                    (g_tinted.light_colors[index][channel]
                        - g_base.light_colors[index][channel] * tinted[channel])
                        .abs()
                        < 1.0e-6
                );
            }
        }
    }

    #[test]
    fn technical_and_f3d_match_preserve_layouts() {
        let camera = test_camera();
        let base_color = [0.7, 0.75, 0.8, 1.0];
        let light_color = [0.2, 0.4, 0.6, 1.0];

        let tech_cfg = LightingConfig {
            preset: LightingPreset::Technical,
            ambient: 0.35,
            intensity: 0.85,
            ..LightingConfig::default()
        };
        let tech = globals_raw(&camera, &tech_cfg, base_color, light_color);
        assert_eq!(tech.ambient[0], 0.35);
        assert_eq!(tech.light_colors[0][3], 0.85);
        for index in 1..5 {
            assert_eq!(tech.light_colors[index][3], 0.0);
        }

        let f3d_cfg = LightingConfig {
            preset: LightingPreset::F3dMatch,
            ambient: 0.99,
            intensity: 1.0,
            ..LightingConfig::default()
        };
        let f3d = globals_raw(&camera, &f3d_cfg, base_color, light_color);
        assert_eq!(f3d.ambient[0], 0.0);
        for index in 0..5 {
            assert!(f3d.light_colors[index][3] > 0.0);
        }
    }

    #[test]
    fn degenerate_camera_basis_remains_finite_for_all_presets() {
        let camera = PreparedCamera {
            id: "degenerate".to_owned(),
            view_projection: Mat4::IDENTITY,
            position: [0.0, 0.0, 0.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
        };
        let base_color = [0.7, 0.75, 0.8, 1.0];
        let light_color = [1.0, 1.0, 1.0, 1.0];
        for preset in [
            LightingPreset::Technical,
            LightingPreset::F3dMatch,
            LightingPreset::Studio,
            LightingPreset::Gallery,
            LightingPreset::CadArt,
            LightingPreset::Blueprint,
            LightingPreset::Clay,
            LightingPreset::Anodized,
            LightingPreset::Paper,
        ] {
            let lighting = LightingConfig {
                preset,
                ambient: preset.default_ambient(),
                intensity: preset.default_intensity(),
                ..LightingConfig::default()
            };
            let globals = globals_raw(&camera, &lighting, base_color, light_color);
            for index in 0..5 {
                for component in globals.light_directions[index] {
                    assert!(component.is_finite());
                }
                for component in globals.light_colors[index] {
                    assert!(component.is_finite());
                }
            }
            assert!(globals.ambient[0].is_finite());
        }
    }

    #[test]
    fn zero_intensity_mutes_all_lights_on_art_presets() {
        let camera = test_camera();
        let base_color = [1.0, 1.0, 1.0, 1.0];
        let light_color = [1.0, 1.0, 1.0, 1.0];
        for preset in [
            LightingPreset::Studio,
            LightingPreset::Gallery,
            LightingPreset::CadArt,
            LightingPreset::Blueprint,
            LightingPreset::Clay,
            LightingPreset::Anodized,
            LightingPreset::Paper,
        ] {
            let lighting = LightingConfig {
                preset,
                ambient: preset.default_ambient(),
                intensity: 0.0,
                ..LightingConfig::default()
            };
            let globals = globals_raw(&camera, &lighting, base_color, light_color);
            assert_eq!(globals.ambient[0], preset.default_ambient());
            for index in 0..5 {
                assert_eq!(globals.light_colors[index][3], 0.0);
            }
        }
    }
}
