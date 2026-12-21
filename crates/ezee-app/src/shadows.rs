//! World-space BVH used by the viewport fragment shader for hard shadows.
use bytemuck::{Pod, Zeroable};
use eframe::egui_wgpu::wgpu;
use glam::Vec3;
use std::{collections::BTreeMap, sync::Arc};
use wgpu::util::DeviceExt;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Coverage {
    pub opacity: f32,
    pub transmission: f32,
    pub mode: u32,
    pub textured: bool,
}
impl Coverage {
    pub fn from_material(material: Option<&ezee_core::Material>) -> Self {
        material.map_or(
            Self {
                opacity: 1.0,
                transmission: 0.0,
                mode: 1,
                textured: false,
            },
            |m| Self {
                opacity: m.base_color[3],
                transmission: m.transmission,
                mode: match m.blend_mode {
                    ezee_core::MaterialBlendMode::AlphaMask => 0,
                    ezee_core::MaterialBlendMode::Opaque => 1,
                    ezee_core::MaterialBlendMode::Blend => 2,
                },
                textured: m.base_color_texture.is_some(),
            },
        )
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct Triangle {
    a: [f32; 4],
    b: [f32; 4],
    c: [f32; 4],
    uv01: [f32; 4],
    uv2_coverage: [f32; 4],
    // Source: material index + 1; uploaded: alpha word offset, width, height.
    // Last word is mode (0 mask, 1 opaque, 2 blend).
    alpha: [u32; 4],
}

impl Triangle {
    pub(crate) fn new(positions: [[f32; 3]; 3]) -> Self {
        let [a, b, c] = positions.map(|p| Vec3::from(p).extend(0.0).to_array());
        Self {
            a,
            b,
            c,
            uv01: [0.0; 4],
            uv2_coverage: [0.0, 0.0, 1.0, 0.0],
            alpha: [0, 0, 0, 1],
        }
    }

    pub(crate) fn with_material(
        mut self,
        uv: Option<[[f32; 2]; 3]>,
        material: Coverage,
        material_index: u32,
    ) -> Self {
        self.uv2_coverage[2] = material.opacity;
        self.uv2_coverage[3] = material.transmission;
        self.alpha[3] = material.mode;
        if material.mode == 1 {
            self.uv2_coverage = [0.0, 0.0, 1.0, 0.0];
            return self;
        }
        if let Some([a, b, c]) = uv {
            self.uv01 = [a[0], a[1], b[0], b[1]];
            self.uv2_coverage[..2].copy_from_slice(&c);
            if material.textured && self.alpha[3] != 1 {
                self.alpha[0] = material_index + 1;
            }
        }
        self
    }

    pub(crate) fn positions(&self) -> [[f32; 3]; 3] {
        [self.a, self.b, self.c].map(|p| [p[0], p[1], p[2]])
    }

    fn bounds(&self) -> (Vec3, Vec3) {
        let [a, b, c] = self.positions().map(Vec3::from);
        (a.min(b).min(c), a.max(b).max(c))
    }

    fn center(&self, axis: usize) -> f32 {
        self.a[axis] / 3.0 + self.b[axis] / 3.0 + self.c[axis] / 3.0
    }
}

/// Lossless 8-bit linear alpha, four pixels per word. RGB images are not
/// retained after upload. Opaque images need no additional CPU/GPU payload.
pub(crate) struct AlphaImage {
    pub width: u32,
    pub height: u32,
    pub digest: String,
    pub words: Vec<u32>,
}

impl AlphaImage {
    pub fn from_image(image: &ezee_core::TextureImage) -> Option<Self> {
        if image.rgba.chunks_exact(4).all(|p| p[3] == 255) {
            return None;
        }
        let mut words = vec![0; (image.width as usize * image.height as usize).div_ceil(4)];
        for (index, pixel) in image.rgba.chunks_exact(4).enumerate() {
            words[index / 4] |= u32::from(pixel[3]) << ((index % 4) * 8);
        }
        Some(Self {
            width: image.width,
            height: image.height,
            digest: image.digest.clone(),
            words,
        })
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Node {
    min: [f32; 4],
    max: [f32; 4],
    // Preorder: [subtree escape index, first triangle, leaf count, unused].
    links: [u32; 4],
}

fn build_node(triangles: &mut [Triangle], start: usize, nodes: &mut Vec<Node>) {
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for triangle in triangles.iter() {
        let (lo, hi) = triangle.bounds();
        min = min.min(lo);
        max = max.max(hi);
    }
    let index = nodes.len();
    nodes.push(Node {
        min: min.extend(0.0).to_array(),
        max: max.extend(0.0).to_array(),
        links: [0, start as u32, triangles.len() as u32, 0],
    });
    if triangles.len() > 4 {
        let extent = max - min;
        let axis = if extent.x >= extent.y && extent.x >= extent.z {
            0
        } else if extent.y >= extent.z {
            1
        } else {
            2
        };
        let mid = triangles.len() / 2;
        triangles.select_nth_unstable_by(mid, |a, b| a.center(axis).total_cmp(&b.center(axis)));
        let (a, b) = triangles.split_at_mut(mid);
        build_node(a, start, nodes);
        build_node(b, start + mid, nodes);
        nodes[index].links[2] = 0;
    }
    nodes[index].links[0] = nodes.len() as u32;
}

/// Source-cage visibility queries share the viewport shadow BVH builder.
/// Built once per batch, rather than triangulating every object for each point.
pub(crate) struct CpuOcclusion {
    triangles: Vec<Triangle>,
    nodes: Vec<Node>,
}

impl CpuOcclusion {
    pub fn new(mut triangles: Vec<Triangle>) -> Self {
        let mut nodes = Vec::new();
        if !triangles.is_empty() {
            build_node(&mut triangles, 0, &mut nodes);
        }
        Self { triangles, nodes }
    }

    pub fn occluded(&self, origin: Vec3, direction: Vec3, limit: f32) -> bool {
        let mut index = 0;
        while let Some(node) = self.nodes.get(index) {
            let mut lo = 0.0_f32;
            let mut hi = limit;
            for axis in 0..3 {
                let padding = 1.0e-5 * (node.max[axis] - node.min[axis]).abs().max(1.0);
                if direction[axis].abs() < 1.0e-12 {
                    if origin[axis] < node.min[axis] - padding
                        || origin[axis] > node.max[axis] + padding
                    {
                        hi = -1.0;
                        break;
                    }
                } else {
                    let a = (node.min[axis] - padding - origin[axis]) / direction[axis];
                    let b = (node.max[axis] + padding - origin[axis]) / direction[axis];
                    lo = lo.max(a.min(b));
                    hi = hi.min(a.max(b));
                }
            }
            if lo > hi {
                index = node.links[0] as usize;
                continue;
            }
            for triangle in self
                .triangles
                .iter()
                .skip(node.links[1] as usize)
                .take(node.links[2] as usize)
            {
                let [a, b, c] =
                    [triangle.a, triangle.b, triangle.c].map(|p| Vec3::new(p[0], p[1], p[2]));
                let e1 = b - a;
                let e2 = c - a;
                let h = direction.cross(e2);
                let det = e1.dot(h);
                if det.abs() < 1.0e-8 {
                    continue;
                }
                let s = origin - a;
                let u = s.dot(h) / det;
                let q = s.cross(e1);
                let v = direction.dot(q) / det;
                let t = e2.dot(q) / det;
                // Project/unproject at silhouettes can move a few ULPs
                // outside a triangle. Keep rear vertices occluded in axis views.
                if (-1.0e-5..=1.00001).contains(&u)
                    && v >= -1.0e-5
                    && u + v <= 1.00001
                    && t > 0.0
                    && t < limit
                {
                    return true;
                }
            }
            index += 1;
        }
        false
    }
}

pub(crate) struct Shadows {
    // Preserve source ordering as the key; partition only a separate copy.
    source: Option<Vec<Triangle>>,
    alpha_key: Vec<Option<String>>,
    byte_limit: u64,
    nodes: Option<wgpu::Buffer>,
    triangles: Option<wgpu::Buffer>,
    pub node_count: u32,
    pub fallback_reason: Option<String>,
    #[cfg(test)]
    pub builds: usize,
    #[cfg(test)]
    pub last_cpu_build_ms: f64,
}

impl Shadows {
    pub fn new(device: &wgpu::Device, supported: bool) -> Self {
        Self {
            source: None,
            alpha_key: Vec::new(),
            byte_limit: 0,
            nodes: supported.then(|| buffer(device, "empty shadow BVH", &[Node::zeroed()])),
            triangles: supported
                .then(|| buffer(device, "empty shadow triangles", &[Triangle::zeroed()])),
            node_count: 0,
            fallback_reason: None,
            #[cfg(test)]
            builds: 0,
            #[cfg(test)]
            last_cpu_build_ms: 0.0,
        }
    }

    pub fn entries(&self) -> Vec<wgpu::BindGroupEntry<'_>> {
        match (&self.nodes, &self.triangles) {
            (Some(nodes), Some(triangles)) => vec![
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: nodes.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: triangles.as_entire_binding(),
                },
            ],
            _ => Vec::new(),
        }
    }

    /// Positions, rather than scene revision, invalidate the BVH. A disposable
    /// modeling preview can have the same revision as different committed data.
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        source: Vec<Triangle>,
        images: &[Option<Arc<AlphaImage>>],
    ) -> ezee_core::Result<bool> {
        let limit = u64::from(device.limits().max_storage_buffer_binding_size)
            .min(device.limits().max_buffer_size);
        self.update_bounded(device, source, images, limit)
    }

    pub(crate) fn update_bounded(
        &mut self,
        device: &wgpu::Device,
        mut source: Vec<Triangle>,
        images: &[Option<Arc<AlphaImage>>],
        limit: u64,
    ) -> ezee_core::Result<bool> {
        let limit = limit
            .min(u64::from(device.limits().max_storage_buffer_binding_size))
            .min(device.limits().max_buffer_size);
        let alpha_key: Vec<_> = images
            .iter()
            .map(|image| image.as_ref().map(|i| i.digest.clone()))
            .collect();
        // No alpha plane means opaque texels (or the opaque fallback). UV
        // edits cannot alter coverage in that case, so normalize unused
        // metadata before comparing the warm shadow key.
        for triangle in &mut source {
            let mapped = triangle.alpha[0]
                .checked_sub(1)
                .and_then(|i| images.get(i as usize))
                .and_then(Option::as_ref)
                .is_some();
            if !mapped {
                triangle.uv01 = [0.0; 4];
                triangle.uv2_coverage[..2].fill(0.0);
                triangle.alpha[..3].fill(0);
            }
        }
        if self.nodes.is_none()
            || (self.source.as_ref() == Some(&source)
                && self.alpha_key == alpha_key
                && self.byte_limit == limit)
        {
            return Ok(false);
        }
        self.byte_limit = limit;
        // Conservative bound of two nodes per triangle, checked before copying.
        if source.len() as u64 * (2 * std::mem::size_of::<Node>()) as u64 > limit {
            self.fallback_reason = Some(
                "GPU shadows disabled: geometry exceeds the adapter's storage-buffer limit".into(),
            );
            self.node_count = 0;
            self.source = Some(source);
            self.alpha_key = alpha_key;
            return Ok(true);
        }
        if source
            .iter()
            .any(|t| [t.a, t.b, t.c].iter().flatten().any(|v| !v.is_finite()))
        {
            return Err(ezee_core::EzeeError::InvalidArgument(
                "viewport shadow geometry is not finite".into(),
            ));
        }
        #[cfg(test)]
        let started = std::time::Instant::now();
        if alpha_layout(&source, images, limit).is_none() {
            self.fallback_reason = Some("GPU shadows disabled: geometry and texture alpha exceed the adapter's storage-buffer limit".into());
            self.node_count = 0;
            self.source = Some(source);
            self.alpha_key = alpha_key;
            return Ok(true);
        }
        let mut triangles = source.clone();
        let mut nodes = Vec::new();
        if !triangles.is_empty() {
            build_node(&mut triangles, 0, &mut nodes);
        }
        #[cfg(test)]
        {
            self.last_cpu_build_ms = started.elapsed().as_secs_f64() * 1000.0;
        }
        let empty_node = [Node::zeroed()];
        self.nodes = Some(buffer(
            device,
            "shadow BVH",
            if nodes.is_empty() {
                &empty_node
            } else {
                &nodes
            },
        ));
        // BVH partitioning changes triangle order, so pack the final order.
        // The metadata-only preflight has already verified the byte budget.
        let words = pack_alpha_data(&triangles, images, limit)
            .expect("same bounded payload after BVH partition");
        self.triangles = Some(buffer(device, "shadow triangles and linear alpha", &words));
        self.node_count = nodes.len() as u32;
        self.source = Some(source);
        self.alpha_key = alpha_key;
        self.fallback_reason = None;
        #[cfg(test)]
        {
            self.builds += 1;
        }
        Ok(true)
    }
}

struct AlphaLayout<'a> {
    count: usize,
    offsets: BTreeMap<&'a str, [u32; 3]>,
    unique: Vec<&'a AlphaImage>,
}

fn alpha_layout<'a>(
    triangles: &[Triangle],
    images: &'a [Option<Arc<AlphaImage>>],
    limit: u64,
) -> Option<AlphaLayout<'a>> {
    let mut count = triangles
        .len()
        .checked_mul(std::mem::size_of::<Triangle>() / 4)?
        .max(24);
    let mut offsets = BTreeMap::new();
    let mut unique = Vec::new();
    for triangle in triangles {
        let image = triangle.alpha[0]
            .checked_sub(1)
            .and_then(|index| images.get(index as usize))
            .and_then(Option::as_ref);
        if let Some(image) = image {
            if !offsets.contains_key(image.digest.as_str()) {
                let offset = u32::try_from(count).ok()?;
                count = count.checked_add(image.words.len())?;
                offsets.insert(image.digest.as_str(), [offset, image.width, image.height]);
                unique.push(image.as_ref());
            }
        }
    }
    if count as u64 * 4 > limit {
        return None;
    }
    Some(AlphaLayout {
        count,
        offsets,
        unique,
    })
}

fn pack_alpha_data(
    triangles: &[Triangle],
    images: &[Option<Arc<AlphaImage>>],
    limit: u64,
) -> Option<Vec<u32>> {
    let AlphaLayout {
        count,
        offsets,
        unique,
    } = alpha_layout(triangles, images, limit)?;
    let mut words = Vec::with_capacity(count);
    for triangle in triangles {
        let mut uploaded = *triangle;
        let image = triangle.alpha[0]
            .checked_sub(1)
            .and_then(|index| images.get(index as usize))
            .and_then(Option::as_ref);
        uploaded.alpha[..3].copy_from_slice(
            &image
                .and_then(|i| offsets.get(i.digest.as_str()))
                .copied()
                .unwrap_or([0; 3]),
        );
        words.extend_from_slice(bytemuck::cast_slice::<Triangle, u32>(&[uploaded]));
    }
    words.resize(words.len().max(24), 0);
    for image in unique {
        words.extend_from_slice(&image.words);
    }
    Some(words)
}

fn buffer<T: Pod>(device: &wgpu::Device, label: &str, values: &[T]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::cast_slice(values),
        usage: wgpu::BufferUsages::STORAGE,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_shadow_alpha_is_lossless_deduplicated_and_budget_checked() {
        let image = ezee_core::TextureImage {
            width: 2,
            height: 2,
            rgba: vec![
                128, 128, 128, 0, 128, 128, 128, 128, 128, 128, 128, 255, 128, 128, 128, 64,
            ],
            color_space: ezee_core::TextureColorSpace::Srgb,
            digest: "test-alpha".into(),
        };
        let alpha = Arc::new(AlphaImage::from_image(&image).unwrap());
        assert_eq!(alpha.words, vec![0x40ff8000]);
        let material = Coverage {
            opacity: 0.75,
            transmission: 0.25,
            mode: 2,
            textured: true,
        };
        let triangle = Triangle::new([[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]])
            .with_material(Some([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]), material, 0);
        let images = [Some(Arc::clone(&alpha)), Some(alpha)];
        let mut other = triangle;
        other.alpha[0] = 2;
        let packed = pack_alpha_data(&[triangle, other], &images, 196).unwrap();
        assert_eq!(packed.len(), 49, "two 24-word records share one alpha word");
        assert_eq!(&packed[20..24], &[48, 2, 2, 2]);
        assert_eq!(&packed[44..48], &[48, 2, 2, 2]);
        assert_eq!(packed[48], 0x40ff8000);
        assert_eq!(f32::from_bits(packed[18]), 0.75);
        assert!(pack_alpha_data(&[triangle, other], &images, 195).is_none());
        let mut opaque = image;
        opaque.rgba.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        assert!(AlphaImage::from_image(&opaque).is_none());
    }

    #[test]
    fn preorder_bvh_escape_links_cover_every_triangle_exactly_once() {
        for count in [1, 4, 5, 4097] {
            let mut triangles: Vec<_> = (0..count)
                .map(|i| {
                    let x = i as f32;
                    Triangle::new([[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x, 1.0, 0.0]])
                })
                .collect();
            let mut nodes = Vec::new();
            build_node(&mut triangles, 0, &mut nodes);
            let mut visited = vec![false; triangles.len()];
            for (index, node) in nodes.iter().enumerate() {
                assert!(node.links[0] as usize > index && node.links[0] as usize <= nodes.len());
                if node.links[2] == 0 {
                    let left = index + 1;
                    let right = nodes[left].links[0] as usize;
                    assert_eq!(nodes[right].links[0], node.links[0]);
                    for child in [left, right] {
                        for axis in 0..3 {
                            assert!(nodes[child].min[axis] >= node.min[axis]);
                            assert!(nodes[child].max[axis] <= node.max[axis]);
                        }
                    }
                } else {
                    assert!(node.links[2] <= 4);
                    assert_eq!(node.links[0] as usize, index + 1);
                    for i in node.links[1]..node.links[1] + node.links[2] {
                        let i = i as usize;
                        assert!(!visited[i]);
                        visited[i] = true;
                        let (min, max) = triangles[i].bounds();
                        for axis in 0..3 {
                            assert!(min[axis] >= node.min[axis]);
                            assert!(max[axis] <= node.max[axis]);
                        }
                    }
                }
            }
            assert!(visited.into_iter().all(|v| v));
        }
    }
}
