use crate::shadows::AlphaImage;
use eframe::egui_wgpu::wgpu;
use ezee_core::{AssetDiagnostic, Material, Scene, TextureColorSpace, TextureImage, TextureRef};
use std::sync::Arc;
use std::{collections::BTreeMap, path::PathBuf};

type MaterialContext = (
    String,
    Option<TextureRef>,
    Option<TextureRef>,
    Option<TextureRef>,
);
type Context = (Option<PathBuf>, Vec<MaterialContext>);

/// Explicitly reloadable material texture bindings. Disk reads/decode/upload
/// happen on asset-context changes, never once per draw or scene revision.
/// Normal and height maps use the same deterministic repeat/bilinear sampler as
/// base color, with linear color-space validation owned by `Material`.
pub struct TextureCache {
    pub layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    fallback: wgpu::BindGroup,
    bindings: BTreeMap<String, wgpu::BindGroup>,
    context: Option<Context>,
    pub diagnostics: Vec<AssetDiagnostic>,
    /// Sorted material order, matching MeshCache's transient material indices.
    pub(crate) shadow_alpha: Vec<Option<Arc<AlphaImage>>>,
}

impl TextureCache {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("material PBR texture layout"),
            entries: &[
                texture_entry(0),
                texture_entry(1),
                texture_entry(2),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("PBR repeat bilinear"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let fallback = upload_binding(device, queue, &layout, &sampler, None, None, None);
        Self {
            layout,
            sampler,
            fallback,
            bindings: BTreeMap::new(),
            context: None,
            diagnostics: Vec::new(),
            shadow_alpha: Vec::new(),
        }
    }

    pub fn reload(&mut self) {
        self.context = None;
    }

    pub fn update(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene) -> bool {
        let refs = scene
            .materials()
            .values()
            .map(|m| {
                (
                    m.name.clone(),
                    m.base_color_texture.clone(),
                    m.normal_texture.clone(),
                    m.height_texture.clone(),
                )
            })
            .collect();
        let context = (scene.project_path().map(PathBuf::from), refs);
        if self.context.as_ref() == Some(&context) {
            return false;
        }
        let assets = scene.load_assets();
        self.bindings.clear();
        self.shadow_alpha.clear();
        let mut alpha_images = BTreeMap::new();
        for material in scene.materials().values() {
            let image = |texture: Option<&TextureRef>| {
                texture.and_then(|texture| {
                    assets
                        .images
                        .get(&(texture.path.clone(), texture.color_space))
                        .map(AsRef::as_ref)
                })
            };
            self.bindings.insert(
                material.name.clone(),
                upload_binding(
                    device,
                    queue,
                    &self.layout,
                    &self.sampler,
                    image(material.base_color_texture.as_ref()),
                    image(material.normal_texture.as_ref()),
                    image(material.height_texture.as_ref()),
                ),
            );
            let alpha = material.base_color_texture.as_ref().and_then(|texture| {
                assets
                    .images
                    .get(&(texture.path.clone(), texture.color_space))
                    .and_then(|image| {
                        alpha_images
                            .entry(image.digest.clone())
                            .or_insert_with(|| AlphaImage::from_image(image).map(Arc::new))
                            .clone()
                    })
            });
            self.shadow_alpha.push(alpha);
        }
        self.diagnostics = assets.diagnostics;
        self.context = Some(context);
        true
    }

    pub fn binding(&self, material: Option<&Material>) -> &wgpu::BindGroup {
        material
            .and_then(|material| self.bindings.get(&material.name))
            .unwrap_or(&self.fallback)
    }
}

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn upload_binding(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    base: Option<&TextureImage>,
    normal: Option<&TextureImage>,
    height: Option<&TextureImage>,
) -> wgpu::BindGroup {
    let base = upload_view(
        device,
        queue,
        base,
        "base color map",
        &[255; 4],
        TextureColorSpace::Linear,
    );
    let normal = upload_view(
        device,
        queue,
        normal,
        "normal map",
        &[128, 128, 255, 255],
        TextureColorSpace::Linear,
    );
    let height = upload_view(
        device,
        queue,
        height,
        "height map",
        &[128, 128, 128, 255],
        TextureColorSpace::Linear,
    );
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("material PBR textures"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&base),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&normal),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&height),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn upload_view(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    image: Option<&TextureImage>,
    label: &str,
    fallback: &[u8; 4],
    fallback_color_space: TextureColorSpace,
) -> wgpu::TextureView {
    let (size, bytes, color_space) = image.map_or(
        ([1, 1], fallback.as_slice(), fallback_color_space),
        |image| {
            (
                [image.width, image.height],
                image.rgba.as_slice(),
                image.color_space,
            )
        },
    );
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: match color_space {
            TextureColorSpace::Srgb => wgpu::TextureFormat::Rgba8UnormSrgb,
            TextureColorSpace::Linear => wgpu::TextureFormat::Rgba8Unorm,
        },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * size[0]),
            rows_per_image: Some(size[1]),
        },
        wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
    );
    texture.create_view(&Default::default())
}
