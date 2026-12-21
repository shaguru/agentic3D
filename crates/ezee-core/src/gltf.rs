//! Small, dependency-light glTF 2.0 interchange for the supported scene subset.
//!
//! The native `.ezee` file remains the lossless format. glTF export is an
//! interchange artifact: it writes evaluated render geometry, node transforms,
//! PBR materials and embedded base-color images, one perspective camera, point lights through
//! `KHR_lights_punctual`, transform tracks, and compatible shape-key morph
//! targets and weight tracks. Unsupported authored
//! data is reported in the export result instead of being silently presented as
//! lossless.

use crate::{
    ComponentId, EvaluationTarget, EzeeError, Face, Interpolation, ManagedImage, Material, Mesh,
    ObjectId, PointLight, RenderCamera, Result, Scene, TextureColorSpace, TextureImage, TextureRef,
    Transform, TransformKeyframe, Vertex,
};
use glam::{EulerRot, Mat3, Mat4, Quat, Vec3};
use image::{codecs::png::PngEncoder, ImageEncoder};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Write},
    path::Path,
};

const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;
const FLOAT: u32 = 5126;
const UNSIGNED_INT: u32 = 5125;
const EMISSIVE_STRENGTH_EXTENSION: &str = "KHR_materials_emissive_strength";
const GLB_MAGIC: u32 = 0x4654_6c67;
const GLB_JSON: u32 = 0x4e4f_534a;
const GLB_BIN: u32 = 0x004e_4942;
const MAX_GLTF_JSON_BYTES: usize = 128 * 1024 * 1024;
// One maximum-size JSON chunk, the existing total buffer budget, and framing.
// Unknown chunks count against this same bound rather than adding a budget.
const MAX_GLB_BYTES: usize = MAX_GLTF_JSON_BYTES + 256 * 1024 * 1024 + 28;

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct GltfExportReport {
    pub path: String,
    pub object_count: usize,
    pub mesh_count: usize,
    pub material_count: usize,
    pub animation_count: usize,
    pub camera_count: usize,
    pub light_count: usize,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct GltfImportReport {
    pub path: String,
    pub object_ids: Vec<ObjectId>,
    pub object_count: usize,
    pub mesh_count: usize,
    pub material_count: usize,
    pub animation_count: usize,
    pub camera_count: usize,
    pub light_count: usize,
    pub warnings: Vec<String>,
}

/// Resolved scene data. Command journals embed this payload so replay never
/// depends on the original interchange file still being present.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportedGltf {
    pub objects: Vec<ImportedObject>,
    pub materials: Vec<Material>,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "crate::assets::deserialize_managed_images"
    )]
    pub managed_images: BTreeMap<String, crate::ManagedImage>,
    pub render_camera: Option<RenderCamera>,
    pub lights: Vec<PointLight>,
    pub frame_rate: Option<f32>,
    pub current_frame: Option<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportedObject {
    pub name: String,
    pub mesh: Mesh,
    pub transform: Transform,
    pub material: Option<String>,
    #[serde(default)]
    pub material_slots: Vec<String>,
    pub transform_keyframes: Vec<TransformKeyframe>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shape_keys: Vec<crate::ShapeKey>,
}

struct Builder {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Builder {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            views: Vec::new(),
            accessors: Vec::new(),
        }
    }

    fn align(&mut self) {
        while self.bytes.len() % 4 != 0 {
            self.bytes.push(0);
        }
    }

    fn view(&mut self, bytes: &[u8], target: Option<u32>) -> usize {
        self.align();
        let offset = self.bytes.len();
        self.bytes.extend_from_slice(bytes);
        let mut value = json!({
            "buffer": 0,
            "byteOffset": offset,
            "byteLength": bytes.len(),
        });
        if let Some(target) = target {
            value["target"] = json!(target);
        }
        let index = self.views.len();
        self.views.push(value);
        index
    }

    #[allow(clippy::too_many_arguments)]
    fn accessor(
        &mut self,
        bytes: &[u8],
        component_type: u32,
        count: usize,
        kind: &str,
        target: Option<u32>,
        min: Option<Vec<f32>>,
        max: Option<Vec<f32>>,
    ) -> usize {
        let view = self.view(bytes, target);
        let mut value = json!({
            "bufferView": view,
            "componentType": component_type,
            "count": count,
            "type": kind,
        });
        if let Some(min) = min {
            value["min"] = json!(min);
        }
        if let Some(max) = max {
            value["max"] = json!(max);
        }
        let index = self.accessors.len();
        self.accessors.push(value);
        index
    }

    fn f32(&mut self, values: &[f32], components: usize, target: Option<u32>) -> usize {
        let mut bytes = Vec::with_capacity(values.len() * 4);
        for value in values {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        let (min, max) = if components > 0 && !values.is_empty() {
            let mut min = vec![f32::INFINITY; components];
            let mut max = vec![f32::NEG_INFINITY; components];
            for chunk in values.chunks_exact(components) {
                for (axis, value) in chunk.iter().enumerate() {
                    min[axis] = min[axis].min(*value);
                    max[axis] = max[axis].max(*value);
                }
            }
            (Some(min), Some(max))
        } else {
            (None, None)
        };
        self.accessor(
            &bytes,
            FLOAT,
            values.len() / components.max(1),
            match components {
                1 => "SCALAR",
                2 => "VEC2",
                3 => "VEC3",
                4 => "VEC4",
                _ => "SCALAR",
            },
            target,
            min,
            max,
        )
    }

    fn u32(&mut self, values: &[u32]) -> usize {
        let mut bytes = Vec::with_capacity(values.len() * 4);
        for value in values {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        self.accessor(
            &bytes,
            UNSIGNED_INT,
            values.len(),
            "SCALAR",
            Some(ELEMENT_ARRAY_BUFFER),
            None,
            None,
        )
    }
}

/// glTF base-color images are sRGB with an upper-left UV origin; EZEE permits
/// linear images and uses a bottom-left UV origin. Bake both conventions into
/// the PNG texels so authored UV coordinates can stay unchanged.
fn encode_gltf_texture(source: &TextureImage) -> Result<Vec<u8>> {
    let mut rgba = source.rgba.clone();
    if source.color_space == TextureColorSpace::Linear {
        for pixel in rgba.chunks_exact_mut(4) {
            for channel in &mut pixel[..3] {
                *channel = (crate::linear_to_srgb(f32::from(*channel) / 255.0).clamp(0.0, 1.0)
                    * 255.0)
                    .round() as u8;
            }
        }
    }
    let mut image = image::RgbaImage::from_raw(source.width, source.height, rgba)
        .ok_or_else(|| EzeeError::InvalidArgument("invalid texture pixel dimensions".into()))?;
    image::imageops::flip_vertical_in_place(&mut image);
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|error| {
            EzeeError::InvalidArgument(format!("glTF texture encoding failed: {error}"))
        })?;
    Ok(bytes)
}

struct MorphExport {
    basis: Mesh,
    targets: Vec<Vec<crate::Triangle>>,
    weights: Vec<f32>,
}

struct MorphAnimation {
    frames: Vec<f32>,
    values: Vec<f32>,
    interpolation: &'static str,
}

type TriangleGroups<'a> = BTreeMap<(Option<usize>, bool), Vec<(usize, &'a crate::Triangle)>>;

/// Shape targets must use the same evaluated vertex/corner order as the basis.
/// Only stacks whose positions are affine in the source positions are safe:
/// sampling Bevel or Solidify at weight one cannot describe their intermediate
/// geometry with a glTF displacement. Mirror seam operations can change topology.
fn prepare_morph_export(
    object: &crate::Object,
    frame: f32,
) -> std::result::Result<MorphExport, String> {
    if !object
        .shape_keys
        .iter()
        .all(|shape| shape.blend_mode == crate::ShapeKeyBlendMode::Additive)
    {
        let mut authored_vertices = BTreeSet::new();
        for shape in &object.shape_keys {
            for vertex in &shape.vertices {
                if !authored_vertices.insert(vertex.vertex_id) {
                    return Err("shape targets have overlapping authored vertices; native target precedence cannot be represented by additive glTF weights".into());
                }
            }
        }
    }
    for modifier in &object.modifiers {
        use crate::Modifier;
        let unsupported = match modifier {
            Modifier::Boolean(value) if value.active(EvaluationTarget::Render) => Some("Boolean"),
            Modifier::SimpleDeform(value) if value.enabled && value.show_render => {
                Some("Simple Deform")
            }
            Modifier::Bevel(value) if value.enabled && value.show_render => Some("Bevel"),
            Modifier::Solidify(value) if value.enabled && value.show_render => Some("Solidify"),
            Modifier::Mirror(value)
                if value.enabled
                    && value.show_render
                    && (value.merge || value.clipping || value.bisect) =>
            {
                Some("Mirror with merge, clipping, or bisect")
            }
            _ => None,
        };
        if let Some(name) = unsupported {
            return Err(format!(
                "render-visible {name} cannot preserve linear morph geometry"
            ));
        }
    }
    let mut basis_object = object.clone();
    basis_object.shape_keys.clear();
    let basis = basis_object
        .evaluate_at(EvaluationTarget::Render, frame)
        .map_err(|error| format!("morph basis evaluation failed: {error}"))?;
    let mut targets = Vec::with_capacity(object.shape_keys.len());
    for shape in &object.shape_keys {
        let mut target_object = basis_object.clone();
        let mut target = shape.clone();
        target.keyframes = vec![crate::ShapeKeyKeyframe {
            frame: 0.0,
            weight: 1.0,
            interpolation: Interpolation::Linear,
        }];
        target_object.shape_keys.push(target);
        let target_mesh = target_object
            .evaluate_at(EvaluationTarget::Render, frame)
            .map_err(|error| format!("morph target {:?} evaluation failed: {error}", shape.name))?;
        if basis.faces != target_mesh.faces
            || basis.uv0 != target_mesh.uv0
            || !basis
                .vertices
                .iter()
                .map(|vertex| vertex.id)
                .eq(target_mesh.vertices.iter().map(|vertex| vertex.id))
        {
            return Err(format!(
                "morph target {:?} changes evaluated topology or UV layout",
                shape.name
            ));
        }
        targets.push(target_mesh.triangles_renderable().map_err(|error| {
            format!(
                "morph target {:?} triangulation failed: {error}",
                shape.name
            )
        })?);
    }
    let preserve_defaults = morph_animation_mode(object).is_ok_and(|mode| mode.is_some());
    Ok(MorphExport {
        basis,
        targets,
        weights: object
            .shape_keys
            .iter()
            .map(|shape| {
                if shape.blend_mode == crate::ShapeKeyBlendMode::Additive && preserve_defaults {
                    shape.default_weight
                } else {
                    shape.weight_at(frame)
                }
            })
            .collect(),
    })
}

/// A glTF weights sampler has one interpolation mode for every target and
/// segment. Constant segments are compatible with either mode; changing mixed
/// modes cannot be represented exactly and retain only the current weights.
fn morph_animation_mode(
    object: &crate::Object,
) -> std::result::Result<Option<&'static str>, &'static str> {
    let mut has_linear = false;
    let mut has_step = false;
    let mut has_keys = false;
    for shape in &object.shape_keys {
        has_keys |= !shape.keyframes.is_empty();
        for segment in shape.keyframes.windows(2) {
            if segment[0].weight == segment[1].weight {
                continue;
            }
            match segment[0].interpolation {
                Interpolation::Linear => has_linear = true,
                Interpolation::Step => has_step = true,
            }
        }
    }
    if !has_keys {
        return Ok(None);
    }
    if has_linear && has_step {
        return Err("shape-weight tracks mix LINEAR and STEP segments; glTF retains morph targets and current weights but omits weight animation");
    }
    Ok(Some(if has_step { "STEP" } else { "LINEAR" }))
}

fn morph_animation_samples(
    object: &crate::Object,
) -> std::result::Result<Option<MorphAnimation>, &'static str> {
    let Some(interpolation) = morph_animation_mode(object)? else {
        return Ok(None);
    };
    let mut frames = object
        .shape_keys
        .iter()
        .flat_map(|shape| shape.keyframes.iter().map(|key| key.frame))
        .collect::<Vec<_>>();
    frames.sort_by(f32::total_cmp);
    frames.dedup();
    let values = frames
        .iter()
        .flat_map(|frame| {
            object
                .shape_keys
                .iter()
                .map(|shape| shape.weight_at(*frame))
        })
        .collect();
    Ok(Some(MorphAnimation {
        frames,
        values,
        interpolation,
    }))
}

impl Scene {
    /// Import a self-contained or file-backed glTF 2.0 JSON/GLB document into the
    /// current scene. The supported subset is deliberately explicit: triangle
    /// primitives, POSITION/NORMAL/TEXCOORD_0 accessors, scalar PBR factors,
    /// node transforms, one perspective camera, point lights, and basic
    /// translation/rotation/scale animation. Unsupported extensions are
    /// reported as warnings or rejected when they would change geometry.
    pub fn import_gltf(&mut self, path: impl AsRef<Path>) -> Result<GltfImportReport> {
        let path = path.as_ref();
        let (imported, mut report) = parse_gltf(path)?;
        let execution = self.execute(crate::Command::ImportSceneData { data: imported })?;
        if let crate::CommandResult::SceneImported { object_ids } = &execution.results[0] {
            report.object_ids = object_ids.clone();
        }
        Ok(report)
    }

    /// Build a new scene from a glTF document. This is used by the CLI import
    /// command so the output project starts with a fresh project identity.
    pub fn from_gltf(path: impl AsRef<Path>) -> Result<(Self, GltfImportReport)> {
        let mut scene = Self::default();
        let report = scene.import_gltf(path)?;
        Ok((scene, report))
    }

    /// Export the supported scene subset as self-contained glTF 2.0 JSON or GLB.
    ///
    /// Geometry is evaluated for the Render target at the current frame. This
    /// makes the interchange artifact match the render visibility of modifiers,
    /// while the source `.ezee` project retains the editable stack and shape
    /// authoring data.
    pub fn export_gltf(&self, path: impl AsRef<Path>) -> Result<GltfExportReport> {
        let path = path.as_ref();
        let extension = path.extension();
        let is_glb = extension.is_some_and(|extension| extension.eq_ignore_ascii_case("glb"));
        if !is_glb && !extension.is_some_and(|extension| extension.eq_ignore_ascii_case("gltf")) {
            return Err(EzeeError::InvalidArgument(
                "glTF export requires a .gltf or .glb output path".into(),
            ));
        }
        self.validate()?;

        let mut builder = Builder::new();
        let mut meshes = Vec::new();
        let mut nodes = Vec::new();
        let mut scene_nodes = Vec::new();
        let mut warnings = Vec::new();
        let loaded_assets = self.load_assets();
        if !self.property_tracks().is_empty() {
            warnings.push(format!("modifier/material property animation is sampled at current frame {}; glTF property tracks are not exported", self.current_frame));
        }
        if self.objects().values().any(|object| {
            object.modifiers.iter().any(|modifier| {
                matches!(modifier, crate::Modifier::SimpleDeform(value) if value.enabled && value.show_render)
            })
        }) {
            warnings.push(format!(
                "Simple Deform is baked into glTF geometry at current frame {}; nonlinear deformer tracks are not exported",
                self.current_frame
            ));
        }

        let mut materials = Vec::new();
        let mut uses_emissive_strength = false;
        let mut material_indices = BTreeMap::new();
        let mut images = Vec::new();
        let mut textures = Vec::new();
        let mut exported_textures = BTreeMap::<(String, TextureColorSpace), usize>::new();
        for (name, material) in &self.materials_at(self.current_frame)? {
            let mut pbr = json!({
                "baseColorFactor": material.base_color,
                "metallicFactor": material.metallic,
                "roughnessFactor": material.roughness,
            });
            if let Some(texture) = &material.base_color_texture {
                let key = (texture.path.clone(), texture.color_space);
                if let Some(index) = exported_textures.get(&key) {
                    pbr["baseColorTexture"] = json!({"index": index});
                } else {
                    match loaded_assets.images.get(&key) {
                    Some(source) => match encode_gltf_texture(source) {
                        Ok(bytes) => {
                            let image_index = images.len();
                            let mut image = json!({
                                "name": texture.path,
                                "mimeType": "image/png",
                            });
                            if is_glb {
                                image["bufferView"] = json!(builder.view(&bytes, None));
                            } else {
                                image["uri"] = json!(format!("data:image/png;base64,{}", base64(&bytes)));
                            }
                            images.push(image);
                            let texture_index = textures.len();
                            textures.push(json!({"source": image_index, "sampler": 0}));
                            exported_textures.insert(key, texture_index);
                            pbr["baseColorTexture"] = json!({"index": texture_index});
                        }
                        Err(error) => warnings.push(format!(
                            "material {name:?} base-color texture {:?} was not embedded: {error}; factor-only glTF export was written",
                            texture.path
                        )),
                    },
                    None => {
                        let detail = loaded_assets
                            .diagnostics
                            .iter()
                            .find(|diagnostic| {
                                diagnostic.material == *name && diagnostic.path == texture.path
                            })
                            .and_then(|diagnostic| diagnostic.message.clone())
                            .unwrap_or_else(|| "asset was not resolved".into());
                        warnings.push(format!(
                            "material {name:?} base-color texture {:?} was not embedded: {detail}; factor-only glTF export was written",
                            texture.path
                        ));
                    }
                }
                }
            }
            let mut value = json!({
                "name": name,
                "pbrMetallicRoughness": pbr,
                "alphaMode": "OPAQUE",
            });
            if material.emission_strength > 0.0 {
                let emission = material
                    .emission_color
                    .map(|channel| channel * material.emission_strength);
                let peak = emission.into_iter().fold(0.0_f32, f32::max);
                if peak > 1.0 {
                    // Core glTF factors are bounded to [0,1]. Keep the same
                    // scene-linear radiance using its standard HDR extension.
                    value["emissiveFactor"] = json!(emission.map(|channel| channel / peak));
                    value["extensions"] = json!({
                        (EMISSIVE_STRENGTH_EXTENSION): {"emissiveStrength": peak}
                    });
                    uses_emissive_strength = true;
                } else {
                    // Preserve the established JSON bytes for ordinary scenes.
                    value["emissiveFactor"] = json!(emission);
                }
            }
            // Keep the authored AO available to a consumer without pretending
            // it is a core glTF PBR channel.
            value["extras"] = json!({"ezee_ambient_occlusion": material.ambient_occlusion});
            let index = materials.len();
            materials.push(value);
            material_indices.insert(name.clone(), index);
        }

        let mut untextured_materials = BTreeMap::new();
        let mut morph_objects = BTreeSet::new();
        for object in self.objects().values().filter(|object| !object.hidden) {
            let morph_export = if object.shape_keys.is_empty() {
                None
            } else {
                match prepare_morph_export(object, self.current_frame) {
                    Ok(export) => {
                        morph_objects.insert(object.id);
                        Some(export)
                    }
                    Err(reason) => {
                        warnings.push(format!(
                            "object {} shape keys were baked at frame {}: {reason}",
                            object.name, self.current_frame
                        ));
                        None
                    }
                }
            };
            let mesh = match &morph_export {
                Some(export) => export.basis.clone(),
                None => self.evaluate_object_at(
                    object.id,
                    EvaluationTarget::Render,
                    self.current_frame,
                )?,
            };
            let triangles = mesh.triangles_renderable()?;
            if triangles.is_empty() {
                return Err(EzeeError::InvalidMesh(format!(
                    "object {} has no renderable triangles",
                    object.id.0
                )));
            }
            if morph_export.as_ref().is_some_and(|export| {
                export.targets.iter().any(|target| {
                    target.iter().zip(&triangles).any(|(target, basis)| {
                        target
                            .normals
                            .iter()
                            .zip(&basis.normals)
                            .any(|(a, b)| a.iter().zip(b).any(|(a, b)| (a - b).abs() > 1.0e-6))
                    })
                })
            }) {
                warnings.push(if object.shape_keys.iter().all(|shape| shape.blend_mode == crate::ShapeKeyBlendMode::Additive) {
                    format!("object {} POSITION-only morph targets retain basis normals; intermediate shading may differ from native recomputed normals", object.name)
                } else {
                    format!("object {} morph normals use glTF interpolation; intermediate shading may differ from native recomputed normals", object.name)
                });
            }
            // One glTF primitive has one material. Group evaluated triangles
            // by their resolved object slot (or legacy object fallback) so
            // face assignments survive interchange without changing the
            // native source mesh.
            let mut groups = TriangleGroups::new();
            for (triangle_index, triangle) in triangles.iter().enumerate() {
                let material_index = triangle
                    .material_slot
                    .and_then(|slot| object.material_slots.get(slot as usize))
                    .or(object.material.as_ref())
                    .and_then(|name| material_indices.get(name))
                    .copied();
                groups
                    .entry((material_index, triangle.uv0.is_some()))
                    .or_default()
                    .push((triangle_index, triangle));
            }
            let mut primitives = Vec::with_capacity(groups.len());
            for ((mut material_index, _), group) in groups {
                let mut positions = Vec::with_capacity(group.len() * 9);
                let mut normals = Vec::with_capacity(group.len() * 9);
                let mut uvs = Vec::with_capacity(group.len() * 6);
                let mut indices = Vec::with_capacity(group.len() * 3);
                let mut has_uv = true;
                for (local_triangle_index, (_, triangle)) in group.iter().enumerate() {
                    for (corner, position) in triangle.positions.iter().enumerate() {
                        positions.extend_from_slice(position);
                        normals.extend_from_slice(&triangle.normals[corner]);
                        if let Some(uv) = triangle.uv0 {
                            uvs.extend_from_slice(&uv[corner]);
                        } else {
                            has_uv = false;
                        }
                        indices.push((local_triangle_index * 3 + corner) as u32);
                    }
                }
                let position_accessor = builder.f32(&positions, 3, Some(ARRAY_BUFFER));
                let normal_accessor = builder.f32(&normals, 3, Some(ARRAY_BUFFER));
                let uv_accessor = has_uv.then(|| builder.f32(&uvs, 2, Some(ARRAY_BUFFER)));
                let index_accessor = builder.u32(&indices);
                let mut attributes = Map::new();
                attributes.insert("POSITION".into(), json!(position_accessor));
                attributes.insert("NORMAL".into(), json!(normal_accessor));
                if let Some(uv_accessor) = uv_accessor {
                    attributes.insert("TEXCOORD_0".into(), json!(uv_accessor));
                }
                if !has_uv {
                    if let Some(index) = material_index.filter(|index| {
                        materials[*index]
                            .pointer("/pbrMetallicRoughness/baseColorTexture")
                            .is_some()
                    }) {
                        let fallback = *untextured_materials.entry(index).or_insert_with(|| {
                            let mut fallback = materials[index].clone();
                            fallback["pbrMetallicRoughness"]
                                .as_object_mut()
                                .expect("exported PBR material")
                                .remove("baseColorTexture");
                            fallback["name"] = json!(format!(
                                "{} (without UV0)",
                                fallback["name"].as_str().unwrap_or("Material")
                            ));
                            let fallback_index = materials.len();
                            materials.push(fallback);
                            fallback_index
                        });
                        material_index = Some(fallback);
                        warnings.push(format!(
                            "object {:?} has faces without UV0; those faces use scalar material factors in glTF",
                            object.name
                        ));
                    }
                }
                let mut primitive = json!({
                    "attributes": Value::Object(attributes),
                    "indices": index_accessor,
                    "mode": 4,
                });
                if let Some(morph_export) = &morph_export {
                    let mut morph_targets = Vec::with_capacity(morph_export.targets.len());
                    for target_triangles in &morph_export.targets {
                        let mut position_deltas = Vec::with_capacity(group.len() * 9);
                        let mut normal_deltas = Vec::with_capacity(group.len() * 9);
                        for (triangle_index, triangle) in &group {
                            let target =
                                target_triangles.get(*triangle_index).ok_or_else(|| {
                                    EzeeError::InvalidMesh(format!(
                                    "shape target for object {} has a different triangle layout",
                                    object.name
                                ))
                                })?;
                            for corner in 0..3 {
                                for axis in 0..3 {
                                    position_deltas.push(
                                        target.positions[corner][axis]
                                            - triangle.positions[corner][axis],
                                    );
                                    normal_deltas.push(
                                        target.normals[corner][axis]
                                            - triangle.normals[corner][axis],
                                    );
                                }
                            }
                        }
                        let position_accessor =
                            builder.f32(&position_deltas, 3, Some(ARRAY_BUFFER));
                        if object
                            .shape_keys
                            .iter()
                            .all(|shape| shape.blend_mode == crate::ShapeKeyBlendMode::Additive)
                        {
                            morph_targets.push(json!({"POSITION": position_accessor}));
                        } else {
                            let normal_accessor =
                                builder.f32(&normal_deltas, 3, Some(ARRAY_BUFFER));
                            morph_targets.push(json!({
                                "POSITION": position_accessor,
                                "NORMAL": normal_accessor,
                            }));
                        }
                    }
                    if !morph_targets.is_empty() {
                        primitive["targets"] = Value::Array(morph_targets);
                    }
                }
                if let Some(index) = material_index {
                    primitive["material"] = json!(index);
                }
                primitives.push(primitive);
            }
            let mesh_index = meshes.len();
            let mut mesh_json = json!({
                "name": object.name,
                "primitives": primitives,
            });
            if let Some(morph_export) = morph_export {
                mesh_json["weights"] = json!(morph_export.weights);
                mesh_json["extras"] = json!({
                    "targetNames": object.shape_keys.iter().map(|shape| shape.name.clone()).collect::<Vec<_>>(),
                });
            }
            meshes.push(mesh_json);

            let node_index = nodes.len();
            nodes.push(node_json(object, mesh_index));
            scene_nodes.push(node_index);
            if !object.modifiers.is_empty() {
                warnings.push(format!(
                    "object {} modifiers were baked into exported render geometry",
                    object.name
                ));
            }
        }

        let mut animations = Vec::new();
        for (node_index, object) in self
            .objects()
            .values()
            .filter(|object| !object.hidden)
            .enumerate()
        {
            let fps = self.animation_settings.frame_rate.max(1.0);
            let mut samplers = Vec::new();
            let mut channels = Vec::new();
            if !object.transform_keyframes.is_empty() {
                let keyframes = &object.transform_keyframes;
                let interpolation = if keyframes
                    .iter()
                    .all(|keyframe| matches!(keyframe.interpolation, crate::Interpolation::Step))
                {
                    "STEP"
                } else {
                    if keyframes.iter().any(|keyframe| {
                        matches!(keyframe.interpolation, crate::Interpolation::Step)
                    }) {
                        warnings.push(format!(
                            "object {} mixes linear and stepped keys; glTF animation uses LINEAR",
                            object.name
                        ));
                    }
                    "LINEAR"
                };
                let times: Vec<f32> = keyframes
                    .iter()
                    .map(|keyframe| keyframe.frame / fps)
                    .collect();
                let time_accessor = builder.f32(&times, 1, None);
                let tracks = [
                    (
                        "translation",
                        keyframes
                            .iter()
                            .flat_map(|keyframe| keyframe.transform.translation)
                            .collect::<Vec<_>>(),
                    ),
                    (
                        "rotation",
                        keyframes
                            .iter()
                            .flat_map(|keyframe| quat(&keyframe.transform))
                            .collect::<Vec<_>>(),
                    ),
                    (
                        "scale",
                        keyframes
                            .iter()
                            .flat_map(|keyframe| keyframe.transform.scale)
                            .collect::<Vec<_>>(),
                    ),
                ];
                for (path_name, values) in tracks {
                    let components = if path_name == "rotation" { 4 } else { 3 };
                    let output_accessor = builder.f32(&values, components, None);
                    let sampler_index = samplers.len();
                    samplers.push(json!({
                        "input": time_accessor,
                        "output": output_accessor,
                        "interpolation": interpolation,
                    }));
                    channels.push(json!({
                        "sampler": sampler_index,
                        "target": {"node": node_index, "path": path_name},
                    }));
                }
            }
            if morph_objects.contains(&object.id) {
                match morph_animation_samples(object) {
                    Ok(Some(animation)) => {
                        let times: Vec<f32> =
                            animation.frames.iter().map(|frame| *frame / fps).collect();
                        let time_accessor = builder.f32(&times, 1, None);
                        let output_accessor = builder.f32(&animation.values, 1, None);
                        let sampler_index = samplers.len();
                        samplers.push(json!({
                            "input": time_accessor,
                            "output": output_accessor,
                            "interpolation": animation.interpolation,
                        }));
                        channels.push(json!({
                            "sampler": sampler_index,
                            "target": {"node": node_index, "path": "weights"},
                        }));
                    }
                    Ok(None) => {}
                    Err(reason) => warnings.push(format!(
                        "object {} shape-weight animation was omitted: {reason}",
                        object.name
                    )),
                }
            }
            if !samplers.is_empty() {
                animations.push(json!({
                    "name": format!("{} Action", object.name),
                    "samplers": samplers,
                    "channels": channels,
                }));
            }
        }

        let mut cameras = Vec::new();
        let camera = &self.render_settings.camera;
        cameras.push(json!({
            "name": "EZEE Camera",
            "type": "perspective",
            "perspective": {
                "yfov": camera.fov_degrees.to_radians(),
                "znear": 0.01,
                "zfar": 10000.0,
                "aspectRatio": self.render_settings.width as f32 / self.render_settings.height.max(1) as f32,
            },
        }));
        let camera_node = nodes.len();
        nodes.push(json!({
            "name": "EZEE Camera",
            "camera": 0,
            "translation": camera.position,
            "rotation": camera_rotation(camera),
        }));
        scene_nodes.push(camera_node);

        let mut lights = Vec::new();
        for light in &self.render_settings.lights {
            let light_index = lights.len();
            lights.push(json!({
                "name": light.name,
                "type": "point",
                "color": light.color,
                "intensity": light.intensity,
            }));
            let node_index = nodes.len();
            nodes.push(json!({
                "name": light.name,
                "translation": light.position,
                "extensions": {"KHR_lights_punctual": {"light": light_index}},
            }));
            scene_nodes.push(node_index);
        }

        let conversion_root = nodes.len();
        let rotation = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        nodes.push(json!({"name":"EZEE Z-up to glTF Y-up", "rotation": rotation.to_array(), "children":scene_nodes}));
        let scene_nodes = vec![conversion_root];
        let mut buffer = json!({"byteLength": builder.bytes.len()});
        if !is_glb {
            buffer["uri"] = json!(format!(
                "data:application/octet-stream;base64,{}",
                base64(&builder.bytes)
            ));
        }
        let mut root = json!({
            "asset": {
                "version": "2.0",
                "generator": format!("EZEE 3D {}", env!("CARGO_PKG_VERSION")),
            },
            "scene": 0,
            "scenes": [{"name": "EZEE Scene", "nodes": scene_nodes}],
            "nodes": nodes,
            "meshes": meshes,
            "materials": materials,
            "cameras": cameras,
            "buffers": [buffer],
            "bufferViews": builder.views,
            "accessors": builder.accessors,
        });
        if !animations.is_empty() {
            root["animations"] = json!(animations);
        }
        let mut extensions_used = Vec::new();
        if !lights.is_empty() {
            extensions_used.push("KHR_lights_punctual");
            root["extensions"] = json!({"KHR_lights_punctual": {"lights": lights}});
        }
        if uses_emissive_strength {
            extensions_used.push(EMISSIVE_STRENGTH_EXTENSION);
        }
        if !extensions_used.is_empty() {
            root["extensionsUsed"] = json!(extensions_used);
        }
        if !images.is_empty() {
            root["images"] = Value::Array(images);
            root["textures"] = Value::Array(textures);
            root["samplers"] = json!([{
                "magFilter": 9729,
                "minFilter": 9729,
                "wrapS": 10497,
                "wrapT": 10497,
            }]);
        }
        root["extras"] = json!({
            "ezee_coordinate_system": "gltf-y-up",
            "ezee_schema_version": self.schema_version,
            "ezee_current_frame": self.current_frame,
            "ezee_frame_rate": self.animation_settings.frame_rate,
        });

        let glb = if is_glb {
            // A camera/light-only document has no binary buffer. glTF optional
            // arrays cannot be present but empty, and buffer byteLength is >0.
            for key in ["meshes", "materials", "bufferViews", "accessors"] {
                if root[key].as_array().is_some_and(Vec::is_empty) {
                    root.as_object_mut().expect("export root").remove(key);
                }
            }
            if builder.bytes.is_empty() {
                root.as_object_mut().expect("export root").remove("buffers");
            }
            Some(prepare_glb_export(&root, builder.bytes.len())?)
        } else {
            None
        };

        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        if let Some(glb) = glb {
            glb.write(&mut temp, &builder.bytes)?;
        } else {
            serde_json::to_writer_pretty(temp.as_file_mut(), &root)?;
            temp.write_all(b"\n")?;
        }
        temp.as_file().sync_all()?;
        temp.persist(path).map_err(|error| error.error)?;
        Ok(GltfExportReport {
            path: path.to_string_lossy().into_owned(),
            object_count: meshes.len(),
            mesh_count: root["meshes"].as_array().map_or(0, Vec::len),
            material_count: root["materials"].as_array().map_or(0, Vec::len),
            animation_count: root["animations"].as_array().map_or(0, Vec::len),
            camera_count: root["cameras"].as_array().map_or(0, Vec::len),
            light_count: self.render_settings.lights.len(),
            warnings,
        })
    }
}

struct GlbExport {
    json: Vec<u8>,
    length: u32,
    json_length: u32,
    bin_length: u32,
}

impl GlbExport {
    fn write(&self, output: &mut impl Write, binary: &[u8]) -> Result<()> {
        output.write_all(&GLB_MAGIC.to_le_bytes())?;
        output.write_all(&2_u32.to_le_bytes())?;
        output.write_all(&self.length.to_le_bytes())?;
        output.write_all(&self.json_length.to_le_bytes())?;
        output.write_all(&GLB_JSON.to_le_bytes())?;
        output.write_all(&self.json)?;
        output.write_all(&[b' '; 3][..self.json_length as usize - self.json.len()])?;
        if self.bin_length > 0 {
            output.write_all(&self.bin_length.to_le_bytes())?;
            output.write_all(&GLB_BIN.to_le_bytes())?;
            output.write_all(binary)?;
            output.write_all(&[0; 3][..self.bin_length as usize - binary.len()])?;
        }
        Ok(())
    }
}

fn serialize_glb_json(root: &Value, limit: usize) -> Result<Vec<u8>> {
    // Reject oversized JSON during serialization without allocating beyond the
    // limit. All layout checks precede creation/replacement of the output file.
    struct JsonBytes {
        bytes: Vec<u8>,
        limit: usize,
    }
    impl Write for JsonBytes {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if bytes.len() > self.limit - self.bytes.len() {
                return Err(std::io::Error::other(
                    "GLB export JSON exceeds the 128 MiB budget",
                ));
            }
            self.bytes.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut json = JsonBytes {
        bytes: Vec::new(),
        limit,
    };
    serde_json::to_writer(&mut json, root)?;
    Ok(json.bytes)
}

fn glb_aligned_length(length: usize) -> Result<u32> {
    length
        .checked_add(3)
        .map(|length| length & !3)
        .and_then(|length| u32::try_from(length).ok())
        .ok_or_else(|| EzeeError::InvalidArgument("GLB chunk exceeds u32 framing limits".into()))
}

fn prepare_glb_export(root: &Value, binary_length: usize) -> Result<GlbExport> {
    if binary_length > 256 * 1024 * 1024 {
        return Err(EzeeError::InvalidArgument(
            "GLB export binary data exceeds the 256 MiB buffer budget".into(),
        ));
    }
    let json = serialize_glb_json(root, MAX_GLTF_JSON_BYTES)?;
    let json_length = glb_aligned_length(json.len())?;
    let bin_length = glb_aligned_length(binary_length)?;
    let length = 20_usize
        .checked_add(json_length as usize)
        .and_then(|length| {
            if bin_length > 0 {
                length.checked_add(8 + bin_length as usize)
            } else {
                Some(length)
            }
        })
        .filter(|length| *length <= MAX_GLB_BYTES)
        .and_then(|length| u32::try_from(length).ok())
        .ok_or_else(|| {
            EzeeError::InvalidArgument("GLB export exceeds container/u32 framing budgets".into())
        })?;
    Ok(GlbExport {
        json,
        length,
        json_length,
        bin_length,
    })
}

fn validate_gltf_extensions(root: &Value, warnings: &mut Vec<String>) -> Result<()> {
    let mut used = BTreeSet::new();
    let mut required = BTreeSet::new();
    for (key, names) in [
        ("extensionsUsed", &mut used),
        ("extensionsRequired", &mut required),
    ] {
        if let Some(value) = root.get(key) {
            let entries = value.as_array().ok_or_else(|| {
                EzeeError::InvalidArgument(format!(
                    "glTF {key} must be an array of extension names"
                ))
            })?;
            for value in entries {
                let name = value
                    .as_str()
                    .filter(|name| !name.is_empty())
                    .ok_or_else(|| {
                        EzeeError::InvalidArgument(format!(
                            "glTF {key} must contain nonempty extension names"
                        ))
                    })?;
                if !names.insert(name) {
                    return Err(EzeeError::InvalidArgument(format!(
                        "glTF {key} repeats extension {name:?}"
                    )));
                }
            }
        }
    }
    for name in &required {
        if !used.contains(name) {
            return Err(EzeeError::InvalidArgument(format!(
                "required glTF extension {name:?} must also appear in extensionsUsed"
            )));
        }
        if !matches!(*name, "KHR_lights_punctual" | EMISSIVE_STRENGTH_EXTENSION) {
            return Err(EzeeError::InvalidArgument(format!(
                "unsupported required glTF extension {name:?}"
            )));
        }
    }
    for name in used {
        if !matches!(name, "KHR_lights_punctual" | EMISSIVE_STRENGTH_EXTENSION) {
            warnings.push(format!("unsupported glTF extension {name:?} was ignored"));
        }
    }
    Ok(())
}

const MAX_MORPH_TARGETS: usize = 64;
const MAX_MORPH_VERTICES: usize = 4_000_000;
const MAX_MORPH_KEYS: usize = 1_000_000;

#[derive(Default)]
struct MorphImportBudget {
    vertices: usize,
    keys: usize,
}

fn morph_target_count(mesh: &Value) -> Result<usize> {
    let primitives = mesh
        .get("primitives")
        .and_then(Value::as_array)
        .ok_or_else(|| EzeeError::InvalidArgument("morph mesh requires primitives".into()))?;
    let mut count = None;
    for primitive in primitives {
        let current = match primitive.get("targets") {
            None => 0,
            Some(value) => value
                .as_array()
                .filter(|values| !values.is_empty())
                .ok_or_else(|| {
                    EzeeError::InvalidArgument("morph targets must be a nonempty array".into())
                })?
                .len(),
        };
        if current > MAX_MORPH_TARGETS || count.is_some_and(|count| count != current) {
            return Err(EzeeError::InvalidArgument(
                "all mesh primitives must have the same morph target count, at most 64".into(),
            ));
        }
        count = Some(current);
    }
    Ok(count.unwrap_or(0))
}

fn morph_default_weights(value: Option<&Value>, count: usize) -> Result<Vec<f32>> {
    let Some(value) = value else {
        return Ok(vec![0.0; count]);
    };
    let values = value
        .as_array()
        .filter(|values| count > 0 && values.len() == count)
        .ok_or_else(|| {
            EzeeError::InvalidArgument(
                "mesh/node weights must match a nonempty morph target list".into(),
            )
        })?;
    values
        .iter()
        .map(|value| {
            value
                .as_f64()
                .map(|weight| weight as f32)
                .filter(|weight| weight.is_finite())
                .ok_or_else(|| {
                    EzeeError::InvalidArgument(
                        "morph weights must be representable finite float32 values".into(),
                    )
                })
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn parse_morph_shapes(
    root: &Value,
    buffers: &[Vec<u8>],
    mesh: &Value,
    primitive: &Value,
    positions: &AccessorData,
    defaults: &[f32],
    track: Option<&ImportWeightTrack>,
    budget: &mut MorphImportBudget,
) -> Result<Vec<crate::ShapeKey>> {
    if defaults.is_empty() {
        return Ok(Vec::new());
    }
    let targets = primitive["targets"]
        .as_array()
        .ok_or_else(|| EzeeError::InvalidArgument("morph targets require an array".into()))?;
    let vertices = targets
        .len()
        .checked_mul(positions.count)
        .and_then(|count| budget.vertices.checked_add(count))
        .filter(|count| *count <= MAX_MORPH_VERTICES)
        .ok_or_else(|| {
            EzeeError::InvalidArgument(
                "morph import is limited to 4000000 target vertex entries across all objects"
                    .into(),
            )
        })?;
    let keys = targets
        .len()
        .checked_mul(track.map_or(0, |track| track.times.len()))
        .and_then(|count| budget.keys.checked_add(count))
        .filter(|count| *count <= MAX_MORPH_KEYS)
        .ok_or_else(|| {
            EzeeError::InvalidArgument(
                "morph import is limited to 1000000 weight key entries across all objects".into(),
            )
        })?;
    budget.vertices = vertices;
    budget.keys = keys;
    let names = mesh
        .pointer("/extras/targetNames")
        .map(|value| {
            value
                .as_array()
                .filter(|names| names.len() == targets.len() && names.iter().all(Value::is_string))
                .ok_or_else(|| {
                    EzeeError::InvalidArgument(
                        "morph targetNames must contain one string for each target".into(),
                    )
                })
        })
        .transpose()?;
    let mut shapes = Vec::with_capacity(targets.len());
    for (index, target) in targets.iter().enumerate() {
        let attributes = target.as_object().filter(|attributes| attributes.len() == 1 && attributes.contains_key("POSITION"))
            .ok_or_else(|| EzeeError::InvalidArgument("morph import supports POSITION targets only; NORMAL, TANGENT and other target attributes are unsupported".into()))?;
        let accessor = attributes["POSITION"].as_u64().ok_or_else(|| {
            EzeeError::InvalidArgument("morph POSITION requires an accessor index".into())
        })?;
        let deltas = read_accessor(root, buffers, accessor as usize)?;
        if deltas.components != 3
            || deltas.count != positions.count
            || deltas.component_type != FLOAT
            || deltas.normalized
            || deltas.values.iter().any(|value| !value.is_finite())
        {
            return Err(EzeeError::InvalidArgument("morph POSITION must be finite unnormalized FLOAT VEC3 with the same count as basis POSITION".into()));
        }
        let mut vertices = Vec::new();
        let mut weight_extrema = [defaults[index], defaults[index]];
        if let Some(track) = track {
            for weight in track.values.iter().skip(index).step_by(targets.len()) {
                weight_extrema[0] = weight_extrema[0].min(*weight);
                weight_extrema[1] = weight_extrema[1].max(*weight);
            }
        }
        for (vertex_index, (base, delta)) in positions
            .values
            .chunks_exact(3)
            .zip(deltas.values.chunks_exact(3))
            .enumerate()
        {
            if delta.iter().all(|value| *value == 0.0) {
                continue;
            }
            let position =
                std::array::from_fn(|axis| (f64::from(base[axis]) + f64::from(delta[axis])) as f32);
            if position.iter().any(|value| !value.is_finite()) {
                return Err(EzeeError::InvalidArgument(
                    "morph target positions must remain representable as finite float32 values"
                        .into(),
                ));
            }
            for axis in 0..3 {
                let recovered = f64::from(position[axis]) - f64::from(base[axis]);
                if delta[axis] != 0.0 && recovered == 0.0 {
                    return Err(EzeeError::InvalidArgument("morph POSITION delta is too small for the absolute float32 target cage; rescale/rebase the source before import".into()));
                }
                for weight in weight_extrema {
                    let expected =
                        f64::from(base[axis]) + f64::from(delta[axis]) * f64::from(weight);
                    let actual = f64::from(base[axis]) + recovered * f64::from(weight);
                    let tolerance = 8.0
                        * f64::from(f32::EPSILON)
                        * expected.abs().max(f64::from(base[axis]).abs()).max(1.0e-30);
                    if (actual - expected).abs() > tolerance {
                        return Err(EzeeError::InvalidArgument("morph POSITION delta loses significant weighted precision in an absolute float32 target cage; rescale/rebase the source before import".into()));
                    }
                }
            }
            vertices.push(crate::ShapeKeyVertex {
                vertex_id: ComponentId(vertex_index as u64 + 1),
                position,
            });
        }
        shapes.push(crate::ShapeKey {
            id: crate::ShapeKeyId(index as u64 + 1),
            name: names
                .map(|names| names[index].as_str().unwrap().to_owned())
                .unwrap_or_else(|| format!("Target {}", index + 1)),
            vertices,
            keyframes: track.map_or_else(Vec::new, |track| {
                track
                    .times
                    .iter()
                    .enumerate()
                    .map(|(key, frame)| crate::ShapeKeyKeyframe {
                        frame: *frame,
                        weight: track.values[key * targets.len() + index],
                        interpolation: track.interpolation,
                    })
                    .collect()
            }),
            blend_mode: crate::ShapeKeyBlendMode::Additive,
            default_weight: defaults[index],
        });
    }
    Ok(shapes)
}

fn parse_gltf(path: &Path) -> Result<(ImportedGltf, GltfImportReport)> {
    let extension = path.extension();
    let is_glb = extension.is_some_and(|extension| extension.eq_ignore_ascii_case("glb"));
    if !is_glb && !extension.is_some_and(|extension| extension.eq_ignore_ascii_case("gltf")) {
        return Err(EzeeError::InvalidArgument(
            "glTF import requires a .gltf JSON or .glb binary input path".into(),
        ));
    }
    let bytes = if is_glb {
        if fs::metadata(path)?.len() > MAX_GLB_BYTES as u64 {
            return Err(EzeeError::InvalidArgument(
                "GLB container exceeds the 384 MiB plus framing import budget".into(),
            ));
        }
        let mut bytes = Vec::new();
        fs::File::open(path)?
            .take(MAX_GLB_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_GLB_BYTES {
            return Err(EzeeError::InvalidArgument(
                "GLB container exceeds the 384 MiB plus framing import budget".into(),
            ));
        }
        bytes
    } else {
        // Keep the established JSON path and its validation behavior unchanged.
        if fs::metadata(path)?.len() > MAX_GLTF_JSON_BYTES as u64 {
            return Err(EzeeError::InvalidArgument(
                "glTF JSON exceeds the 128 MiB import budget".into(),
            ));
        }
        fs::read(path)?
    };
    let (root, bin): (Value, _) = if is_glb {
        parse_glb(&bytes)?
    } else {
        (serde_json::from_slice(&bytes)?, None)
    };
    if root.pointer("/asset/version").and_then(Value::as_str) != Some("2.0") {
        return Err(EzeeError::InvalidArgument(
            "glTF asset.version must be \"2.0\"".into(),
        ));
    }
    let mut warnings = Vec::new();
    validate_gltf_extensions(&root, &mut warnings)?;
    let base = path.parent().unwrap_or(Path::new("."));
    let buffers = load_buffers(&root, base, bin)?;

    let images = parse_images(&root, base, &buffers, &mut warnings)?;
    let (materials, managed_images) = parse_materials(&root, &images, &mut warnings)?;
    let material_names: Vec<String> = materials
        .iter()
        .map(|material| material.name.clone())
        .collect();
    let meshes = root
        .get("meshes")
        .and_then(Value::as_array)
        .ok_or_else(|| EzeeError::InvalidArgument("glTF requires a meshes array".into()))?;
    let nodes = root
        .get("nodes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if nodes.len() > 4096 {
        return Err(EzeeError::InvalidArgument(
            "glTF import supports at most 4096 nodes".into(),
        ));
    }
    let parents = node_parents(&nodes)?;
    let active = active_scene_nodes(&root, &nodes, &parents)?;
    let basis = if root
        .pointer("/asset/generator")
        .and_then(Value::as_str)
        .is_some_and(|value| value.starts_with("EZEE 3D"))
        && root.pointer("/extras/ezee_coordinate_system").is_none()
    {
        warnings.push("Legacy EZEE glTF coordinates retained as Z-up".into());
        Mat4::IDENTITY
    } else {
        Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2)
    };
    let node_worlds = node_world_transforms(&nodes)?
        .into_iter()
        .map(|world| basis * world)
        .collect::<Vec<_>>();
    let animations = root
        .get("animations")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let (node_keyframes, node_weights) = parse_animations(
        &animations,
        &root,
        &buffers,
        &nodes,
        &active,
        basis,
        &mut warnings,
    )?;
    let mut objects = Vec::new();
    let mut morph_budget = MorphImportBudget::default();
    for (node_index, node) in nodes.iter().enumerate() {
        if !active.contains(&node_index) {
            continue;
        }
        if node.get("skin").is_some() {
            return Err(EzeeError::InvalidArgument(
                "skinned glTF meshes are not supported yet".into(),
            ));
        }
        let Some(mesh_index) = node.get("mesh").and_then(Value::as_u64) else {
            if node.get("weights").is_some() {
                return Err(EzeeError::InvalidArgument(
                    "node weights require a mesh with morph targets".into(),
                ));
            }
            continue;
        };
        let mesh_value = meshes.get(mesh_index as usize).ok_or_else(|| {
            EzeeError::InvalidArgument(format!(
                "node {node_index} references missing mesh {mesh_index}"
            ))
        })?;
        let mesh_name = mesh_value
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Mesh");
        let primitives = mesh_value
            .get("primitives")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                EzeeError::InvalidArgument(format!("mesh {mesh_index} requires primitives"))
            })?;
        let transform = matrix_to_transform(node_worlds[node_index])?;
        let keyframes = node_keyframes.get(&node_index).cloned().unwrap_or_default();
        let target_count = morph_target_count(mesh_value)?;
        let mesh_weights = morph_default_weights(mesh_value.get("weights"), target_count)?;
        let default_weights = match node.get("weights") {
            Some(weights) => morph_default_weights(Some(weights), target_count)?,
            None => mesh_weights,
        };
        for (primitive_index, primitive) in primitives.iter().enumerate() {
            let mode = primitive.get("mode").and_then(Value::as_u64).unwrap_or(4);
            if mode != 4 && mode != 5 && mode != 6 {
                return Err(EzeeError::InvalidArgument(format!(
                    "mesh {mesh_index} primitive {primitive_index} uses unsupported mode {mode}; expected TRIANGLES, TRIANGLE_STRIP, or TRIANGLE_FAN"
                )));
            }
            let attributes = primitive
                .get("attributes")
                .and_then(Value::as_object)
                .ok_or_else(|| {
                    EzeeError::InvalidArgument("glTF primitive requires attributes".into())
                })?;
            let position_accessor = attributes
                .get("POSITION")
                .and_then(Value::as_u64)
                .ok_or_else(|| {
                    EzeeError::InvalidArgument("glTF primitive requires POSITION".into())
                })?;
            let positions = read_accessor(&root, &buffers, position_accessor as usize)?;
            if positions.components != 3
                || positions.component_type != FLOAT
                || positions.normalized
            {
                return Err(EzeeError::InvalidArgument(
                    "POSITION accessor must be VEC3".into(),
                ));
            }
            let normals = attributes
                .get("NORMAL")
                .and_then(Value::as_u64)
                .map(|index| read_accessor(&root, &buffers, index as usize))
                .transpose()?;
            if let Some(normals) = &normals {
                if normals.components != 3
                    || normals.count != positions.count
                    || normals.component_type != FLOAT
                    || normals.normalized
                {
                    return Err(EzeeError::InvalidArgument(
                        "NORMAL accessor must be a VEC3 for every POSITION".into(),
                    ));
                }
            }
            let uvs = attributes
                .get("TEXCOORD_0")
                .and_then(Value::as_u64)
                .map(|index| read_accessor(&root, &buffers, index as usize))
                .transpose()?;
            if let Some(uvs) = &uvs {
                if uvs.components != 2 || uvs.count != positions.count {
                    return Err(EzeeError::InvalidArgument(
                        "TEXCOORD_0 accessor must be a VEC2 for every POSITION".into(),
                    ));
                }
            }
            let indices = if let Some(index) = primitive.get("indices").and_then(Value::as_u64) {
                read_index_accessor(&root, &buffers, index as usize)?
            } else {
                (0..positions.count as u32).collect()
            };
            let shape_keys = parse_morph_shapes(
                &root,
                &buffers,
                mesh_value,
                primitive,
                &positions,
                &default_weights,
                node_weights.get(&node_index),
                &mut morph_budget,
            )?;
            let triangles = primitive_triangles(&indices, mode)?;
            if triangles.is_empty() {
                return Err(EzeeError::InvalidMesh(format!(
                    "mesh {mesh_index} primitive {primitive_index} has no triangles"
                )));
            }
            for index in &indices {
                if *index as usize >= positions.count {
                    return Err(EzeeError::InvalidMesh(format!(
                        "mesh {mesh_index} primitive {primitive_index} index {index} is outside POSITION"
                    )));
                }
            }
            let face_start = positions.count as u64 + 1;
            let faces = triangles
                .iter()
                .enumerate()
                .map(|(index, triangle)| Face {
                    id: ComponentId(face_start + index as u64),
                    vertices: triangle
                        .iter()
                        .map(|vertex| ComponentId(*vertex as u64 + 1))
                        .collect(),
                    material_slot: None,
                })
                .collect::<Vec<_>>();
            let material = primitive
                .get("material")
                .and_then(Value::as_u64)
                .map(|index| {
                    material_names.get(index as usize).cloned().ok_or_else(|| {
                        EzeeError::InvalidArgument(format!(
                            "primitive references missing material {index}"
                        ))
                    })
                })
                .transpose()?;
            let material_slots = material.clone().into_iter().collect::<Vec<_>>();
            let mut faces = faces;
            if material.is_some() {
                for face in &mut faces {
                    face.material_slot = Some(0);
                }
            }
            let mut uv0 = BTreeMap::new();
            let mut corner_normals = BTreeMap::new();
            for (face_index, triangle) in triangles.iter().enumerate() {
                let face_id = ComponentId(face_start + face_index as u64);
                if let Some(uvs) = &uvs {
                    uv0.insert(
                        face_id,
                        triangle
                            .iter()
                            .map(|vertex| {
                                [
                                    uvs.values[*vertex as usize * 2],
                                    uvs.values[*vertex as usize * 2 + 1],
                                ]
                            })
                            .collect(),
                    );
                }
                if let Some(normals) = &normals {
                    corner_normals.insert(
                        face_id,
                        triangle
                            .iter()
                            .map(|vertex| {
                                [
                                    normals.values[*vertex as usize * 3],
                                    normals.values[*vertex as usize * 3 + 1],
                                    normals.values[*vertex as usize * 3 + 2],
                                ]
                            })
                            .collect(),
                    );
                }
            }
            let mesh = Mesh {
                name: format!("{mesh_name} {primitive_index}"),
                vertices: positions
                    .values
                    .chunks_exact(3)
                    .enumerate()
                    .map(|(index, position)| Vertex {
                        id: ComponentId(index as u64 + 1),
                        position: [position[0], position[1], position[2]],
                    })
                    .collect(),
                faces,
                uv0,
                uv0_seams: std::collections::BTreeSet::new(),
                uv_sets: BTreeMap::new(),
                corner_normals,
                next_component_id: face_start + triangles.len() as u64,
            };
            mesh.validate_renderable()?;
            let object_name = node
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Node {node_index}"));
            objects.push(ImportedObject {
                name: if primitives.len() == 1 {
                    object_name
                } else {
                    format!("{object_name} / {mesh_name} {primitive_index}")
                },
                mesh,
                transform: transform.clone(),
                material,
                material_slots,
                transform_keyframes: keyframes.clone(),
                shape_keys,
            });
        }
    }
    if objects.is_empty() {
        return Err(EzeeError::InvalidArgument(
            "glTF document contains no mesh nodes".into(),
        ));
    }
    let (render_camera, camera_count) = parse_camera(&root, &nodes, &node_worlds, &active)?;
    let (lights, light_count) = parse_lights(&root, &nodes, &node_worlds, &active, &mut warnings)?;
    let (frame_rate, current_frame) = parse_timing(&root)?;
    let animation_count = animations.len();
    let report = GltfImportReport {
        path: path.to_string_lossy().into_owned(),
        object_ids: Vec::new(),
        object_count: objects.len(),
        mesh_count: meshes.len(),
        material_count: materials.len(),
        animation_count,
        camera_count,
        light_count,
        warnings,
    };
    Ok((
        ImportedGltf {
            objects,
            materials,
            managed_images,
            render_camera,
            lights,
            frame_rate,
            current_frame,
        },
        report,
    ))
}

/// Decode GLB framing without copying chunk payloads. glTF JSON/scene semantics
/// continue through exactly the same importer as a JSON .gltf document.
fn parse_glb(bytes: &[u8]) -> Result<(Value, Option<&[u8]>)> {
    let invalid = |message: &str| EzeeError::InvalidArgument(format!("GLB {message}"));
    if bytes.len() < 12 {
        return Err(invalid("requires a complete 12-byte header"));
    }
    let word = |offset: usize| {
        u32::from_le_bytes(
            bytes[offset..offset + 4]
                .try_into()
                .expect("checked header"),
        )
    };
    if word(0) != GLB_MAGIC {
        return Err(invalid("header magic must be glTF"));
    }
    if word(4) != 2 {
        return Err(invalid("header version must be 2"));
    }
    if word(8) as usize != bytes.len() {
        return Err(invalid(
            "declared length must equal the complete file length",
        ));
    }
    let mut offset = 12_usize;
    let mut chunk_index = 0;
    let mut root = None;
    let mut bin = None;
    while offset < bytes.len() {
        if bytes.len() - offset < 8 {
            return Err(invalid("contains an incomplete chunk header"));
        }
        let length = word(offset) as usize;
        let kind = word(offset + 4);
        if length % 4 != 0 {
            return Err(invalid("chunk lengths must be aligned to four bytes"));
        }
        let start = offset + 8;
        let end = start
            .checked_add(length)
            .filter(|end| *end <= bytes.len())
            .ok_or_else(|| invalid("chunk exceeds the declared container length"))?;
        let chunk = &bytes[start..end];
        if chunk_index == 0 && kind != GLB_JSON {
            return Err(invalid("first chunk must be JSON"));
        }
        match kind {
            GLB_JSON => {
                if root.is_some() {
                    return Err(invalid("must contain exactly one JSON chunk"));
                }
                if length > MAX_GLTF_JSON_BYTES {
                    return Err(invalid("JSON exceeds the 128 MiB import budget"));
                }
                // serde accepts JSON whitespace and the required space padding,
                // and rejects NUL padding, invalid UTF-8, or a second value.
                root = Some(serde_json::from_slice(chunk)?);
            }
            GLB_BIN => {
                if bin.is_some() {
                    return Err(invalid("supports at most one BIN chunk"));
                }
                if chunk_index != 1 {
                    return Err(invalid("BIN chunk must immediately follow JSON"));
                }
                bin = Some(chunk);
            }
            // GLB v2 requires clients to ignore unrecognized chunk types. Their
            // framing is still bounded/aligned and they cannot precede JSON or
            // displace the optional second BIN chunk.
            _ => {}
        }
        chunk_index += 1;
        offset = end;
    }
    let root = root.ok_or_else(|| invalid("requires a JSON chunk"))?;
    Ok((root, bin))
}

#[derive(Clone, Debug)]
struct AccessorData {
    count: usize,
    components: usize,
    values: Vec<f32>,
    component_type: u32,
    normalized: bool,
    unsigned: Vec<u32>,
}

fn load_buffers(root: &Value, base: &Path, bin: Option<&[u8]>) -> Result<Vec<Vec<u8>>> {
    let buffers = root
        .get("buffers")
        .and_then(Value::as_array)
        .ok_or_else(|| EzeeError::InvalidArgument("glTF requires a buffers array".into()))?;
    if bin.is_some()
        && buffers
            .first()
            .is_none_or(|buffer| buffer.get("uri").is_some())
    {
        return Err(EzeeError::InvalidArgument(
            "GLB BIN chunk requires a URI-less buffer 0".into(),
        ));
    }
    let mut total = 0_usize;
    buffers
        .iter()
        .enumerate()
        .map(|(index, buffer)| {
            let declared = buffer
                .get("byteLength")
                .and_then(Value::as_u64)
                .filter(|length| *length <= 256 * 1024 * 1024)
                .ok_or_else(|| {
                    EzeeError::InvalidArgument(format!(
                        "buffer {index}: byteLength must fit the 256 MiB import budget"
                    ))
                })? as usize;
            total = total
                .checked_add(declared)
                .ok_or_else(|| EzeeError::InvalidArgument("buffer budget overflow".into()))?;
            if total > 256 * 1024 * 1024 {
                return Err(EzeeError::InvalidArgument(
                    "glTF buffers exceed the 256 MiB import budget".into(),
                ));
            }
            if let Some(bin) = bin.filter(|_| index == 0) {
                if declared == 0
                    || bin.len() < declared
                    || bin.len() > declared + 3
                    || bin[declared..].iter().any(|byte| *byte != 0)
                {
                    return Err(EzeeError::InvalidArgument(
                        "GLB BIN size must match buffer 0 byteLength with at most three zero padding bytes".into(),
                    ));
                }
                return Ok(bin[..declared].to_vec());
            }
            let uri = buffer.get("uri").and_then(Value::as_str).ok_or_else(|| {
                EzeeError::InvalidArgument(format!("buffer {index} requires a URI"))
            })?;
            let bytes = if uri.starts_with("data:") {
                let (header, encoded) = uri.split_once(',').ok_or_else(|| {
                    EzeeError::InvalidArgument("buffer data URI requires a comma".into())
                })?;
                if !matches!(
                    header,
                    "data:application/octet-stream;base64" | "data:application/gltf-buffer;base64"
                ) {
                    return Err(EzeeError::InvalidArgument(
                        "unsupported buffer data URI type".into(),
                    ));
                }
                if encoded.len() > declared.div_ceil(3) * 4 + 8 {
                    return Err(EzeeError::InvalidArgument(
                        "buffer data URI exceeds byteLength".into(),
                    ));
                }
                decode_base64(encoded)?
            } else {
                let relative = decode_uri_path(uri)?;
                let canonical_base = base.canonicalize()?;
                let path = canonical_base.join(&relative).canonicalize()?;
                if !path.starts_with(&canonical_base) {
                    return Err(EzeeError::InvalidArgument(format!(
                        "buffer {index} URI escapes the glTF directory"
                    )));
                }
                if fs::metadata(&path)?.len() > declared as u64 + 3 {
                    return Err(EzeeError::InvalidArgument(
                        "external buffer exceeds byteLength".into(),
                    ));
                }
                fs::read(path)?
            };
            if bytes.len() < declared || bytes.len() > declared + 3 {
                return Err(EzeeError::InvalidArgument(format!(
                    "buffer {index} size disagrees with byteLength"
                )));
            }
            Ok(bytes[..declared].to_vec())
        })
        .collect()
}

fn decode_uri_path(uri: &str) -> Result<String> {
    let mut bytes = Vec::new();
    let mut input = uri.bytes();
    while let Some(byte) = input.next() {
        if byte == b'%' {
            let hi = input.next().and_then(|byte| (byte as char).to_digit(16));
            let lo = input.next().and_then(|byte| (byte as char).to_digit(16));
            let (Some(hi), Some(lo)) = (hi, lo) else {
                return Err(EzeeError::InvalidArgument(
                    "buffer URI has invalid percent encoding".into(),
                ));
            };
            bytes.push((hi * 16 + lo) as u8);
        } else {
            bytes.push(byte);
        }
    }
    let path = String::from_utf8(bytes)
        .map_err(|_| EzeeError::InvalidArgument("buffer URI must be UTF-8".into()))?;
    if path.is_empty()
        || path.contains(['\\', ':', '?', '#'])
        || path.chars().any(char::is_control)
        || path
            .split('/')
            .any(|part| part.is_empty() || part == ".." || part == ".")
    {
        return Err(EzeeError::InvalidArgument(
            "buffer URI must be a relative path within the glTF directory".into(),
        ));
    }
    Ok(path)
}

fn read_accessor(root: &Value, buffers: &[Vec<u8>], index: usize) -> Result<AccessorData> {
    let accessors = root
        .get("accessors")
        .and_then(Value::as_array)
        .ok_or_else(|| EzeeError::InvalidArgument("glTF requires an accessors array".into()))?;
    let accessor = accessors
        .get(index)
        .ok_or_else(|| EzeeError::InvalidArgument(format!("missing accessor {index}")))?;
    if accessor.get("sparse").is_some() {
        return Err(EzeeError::InvalidArgument(format!(
            "accessor {index}: sparse accessors are not supported yet"
        )));
    }
    let view_index = accessor
        .get("bufferView")
        .and_then(Value::as_u64)
        .ok_or_else(|| {
            EzeeError::InvalidArgument(format!("accessor {index} requires bufferView"))
        })? as usize;
    let views = root
        .get("bufferViews")
        .and_then(Value::as_array)
        .ok_or_else(|| EzeeError::InvalidArgument("glTF requires bufferViews".into()))?;
    let view = views
        .get(view_index)
        .ok_or_else(|| EzeeError::InvalidArgument(format!("missing bufferView {view_index}")))?;
    let buffer_index = view
        .get("buffer")
        .and_then(Value::as_u64)
        .ok_or_else(|| EzeeError::InvalidArgument("bufferView requires buffer".into()))?
        as usize;
    let bytes = buffers
        .get(buffer_index)
        .ok_or_else(|| EzeeError::InvalidArgument(format!("missing buffer {buffer_index}")))?;
    let component_type = accessor
        .get("componentType")
        .and_then(Value::as_u64)
        .ok_or_else(|| {
            EzeeError::InvalidArgument(format!("accessor {index} requires componentType"))
        })? as u32;
    let components = match accessor.get("type").and_then(Value::as_str) {
        Some("SCALAR") => 1,
        Some("VEC2") => 2,
        Some("VEC3") => 3,
        Some("VEC4") => 4,
        Some(kind) => {
            return Err(EzeeError::InvalidArgument(format!(
                "accessor {index} type {kind} is unsupported"
            )))
        }
        None => {
            return Err(EzeeError::InvalidArgument(format!(
                "accessor {index} requires type"
            )))
        }
    };
    let count = accessor
        .get("count")
        .and_then(Value::as_u64)
        .ok_or_else(|| EzeeError::InvalidArgument(format!("accessor {index} requires count")))?
        as usize;
    if count == 0 || count > 2_000_000 {
        return Err(EzeeError::InvalidArgument(format!(
            "accessor {index}: count must be 1..=2000000"
        )));
    }
    let component_size = match component_type {
        5120 | 5121 => 1,
        5122 | 5123 => 2,
        5125 | 5126 => 4,
        _ => {
            return Err(EzeeError::InvalidArgument(format!(
                "accessor {index} component type {component_type} is unsupported"
            )))
        }
    };
    let element_size = component_size * components;
    let stride = view
        .get("byteStride")
        .and_then(Value::as_u64)
        .map(|value| value as usize)
        .unwrap_or(element_size);
    if stride < element_size {
        return Err(EzeeError::InvalidArgument(format!(
            "accessor {index} byteStride is too small"
        )));
    }
    let view_offset = view.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let accessor_offset = accessor
        .get("byteOffset")
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    let start = view_offset
        .checked_add(accessor_offset)
        .ok_or_else(|| EzeeError::InvalidArgument("accessor offset overflow".into()))?;
    let required = count
        .saturating_sub(1)
        .checked_mul(stride)
        .and_then(|value| value.checked_add(element_size))
        .unwrap_or(usize::MAX);
    let end = start
        .checked_add(required)
        .ok_or_else(|| EzeeError::InvalidArgument("accessor range overflow".into()))?;
    let view_length = view
        .get("byteLength")
        .and_then(Value::as_u64)
        .ok_or_else(|| EzeeError::InvalidArgument("bufferView requires byteLength".into()))?
        as usize;
    let view_end = view_offset
        .checked_add(view_length)
        .ok_or_else(|| EzeeError::InvalidArgument("bufferView range overflow".into()))?;
    if end > bytes.len() || end > view_end || view_end > bytes.len() {
        return Err(EzeeError::InvalidArgument(format!(
            "accessor {index} exceeds its buffer"
        )));
    }
    let normalized = accessor
        .get("normalized")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut values = Vec::with_capacity(count * components);
    let mut unsigned = Vec::new();
    if components == 1 && matches!(component_type, 5121 | 5123 | 5125) {
        unsigned.reserve(count);
    }
    for item in 0..count {
        let offset = start + item * stride;
        for component in 0..components {
            let offset = offset + component * component_size;
            if components == 1 && matches!(component_type, 5121 | 5123 | 5125) {
                unsigned.push(match component_type {
                    5121 => u32::from(bytes[offset]),
                    5123 => u32::from(u16::from_le_bytes([bytes[offset], bytes[offset + 1]])),
                    _ => u32::from_le_bytes(
                        bytes[offset..offset + 4].try_into().expect("four bytes"),
                    ),
                });
            }
            values.push(read_component(
                &bytes[offset..offset + component_size],
                component_type,
                normalized,
            ));
        }
    }
    Ok(AccessorData {
        count,
        components,
        values,
        component_type,
        normalized,
        unsigned,
    })
}

fn read_index_accessor(root: &Value, buffers: &[Vec<u8>], index: usize) -> Result<Vec<u32>> {
    let data = read_accessor(root, buffers, index)?;
    if data.components != 1 || !matches!(data.component_type, 5121 | 5123 | 5125) || data.normalized
    {
        return Err(EzeeError::InvalidArgument(
            "indices require a non-normalized unsigned byte/short/int SCALAR accessor".into(),
        ));
    }
    Ok(data.unsigned)
}

fn read_component(bytes: &[u8], component_type: u32, normalized: bool) -> f32 {
    match component_type {
        5120 => {
            let value = bytes[0] as i8 as f32;
            if normalized {
                (value / 127.0).max(-1.0)
            } else {
                value
            }
        }
        5121 => {
            let value = bytes[0] as f32;
            if normalized {
                value / 255.0
            } else {
                value
            }
        }
        5122 => {
            let value = i16::from_le_bytes([bytes[0], bytes[1]]) as f32;
            if normalized {
                (value / 32767.0).max(-1.0)
            } else {
                value
            }
        }
        5123 => {
            let value = u16::from_le_bytes([bytes[0], bytes[1]]) as f32;
            if normalized {
                value / 65535.0
            } else {
                value
            }
        }
        5125 => u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f32,
        5126 => f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        _ => 0.0,
    }
}

fn primitive_triangles(indices: &[u32], mode: u64) -> Result<Vec<[u32; 3]>> {
    match mode {
        4 if indices.len() % 3 != 0 => Err(EzeeError::InvalidArgument(
            "TRIANGLES index count must be divisible by three".into(),
        )),
        4 => Ok(indices
            .chunks_exact(3)
            .map(|chunk| [chunk[0], chunk[1], chunk[2]])
            .collect()),
        5 => Ok(indices
            .windows(3)
            .enumerate()
            .map(|(index, chunk)| {
                if index % 2 == 0 {
                    [chunk[0], chunk[1], chunk[2]]
                } else {
                    [chunk[1], chunk[0], chunk[2]]
                }
            })
            .collect()),
        6 => Ok(indices
            .first()
            .into_iter()
            .flat_map(|first| {
                indices[1..]
                    .windows(2)
                    .map(move |chunk| [*first, chunk[0], chunk[1]])
            })
            .collect()),
        _ => Err(EzeeError::InvalidArgument(
            "unsupported primitive mode".into(),
        )),
    }
}

fn parse_images(
    root: &Value,
    base: &Path,
    buffers: &[Vec<u8>],
    warnings: &mut Vec<String>,
) -> Result<Vec<Option<ManagedImage>>> {
    let images = root
        .get("images")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    if images.len() > crate::assets::MAX_MANAGED_IMAGES {
        return Err(EzeeError::InvalidArgument(
            "glTF import supports at most 4096 images".into(),
        ));
    }
    let textures = root
        .get("textures")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let referenced: BTreeSet<_> = root
        .get("materials")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|material| {
            material
                .pointer("/pbrMetallicRoughness/baseColorTexture/index")
                .and_then(Value::as_u64)
        })
        .filter_map(|index| textures.get(index as usize))
        .filter_map(|texture| texture.get("source").and_then(Value::as_u64))
        .map(|index| index as usize)
        .collect();
    let mut imported = Vec::with_capacity(images.len());
    let mut seen = BTreeSet::new();
    let mut source_cache = BTreeMap::<String, ManagedImage>::new();
    let mut canonical_cache = BTreeMap::<String, ManagedImage>::new();
    let mut encoded_bytes = 0_usize;
    let mut decoded_bytes = 0_usize;
    for (index, image) in images.iter().enumerate() {
        if !referenced.contains(&index) {
            imported.push(None);
            continue;
        }
        let result = load_gltf_image(image, root, base, buffers).and_then(|bytes| {
            let source_digest = blake3::hash(&bytes).to_hex().to_string();
            if let Some(image) = source_cache.get(&source_digest) {
                return Ok(image.clone());
            }
            let image = ManagedImage::from_gltf_bytes(&bytes)?;
            let image = canonical_cache.entry(image.key()).or_insert(image).clone();
            source_cache.insert(source_digest, image.clone());
            Ok(image)
        });
        let managed = match result {
            Ok(managed) => {
                if seen.insert(managed.key()) {
                    encoded_bytes = encoded_bytes.saturating_add(managed.encoded_bytes());
                    decoded_bytes = decoded_bytes.saturating_add(managed.decoded_bytes());
                    if encoded_bytes > crate::assets::MAX_TEXTURE_FILE_BYTES as usize
                        || decoded_bytes > crate::assets::MAX_DECODED_ASSET_BYTES
                    {
                        return Err(EzeeError::InvalidArgument(
                            "glTF managed images exceed the 32 MiB PNG or 256 MiB decoded budget"
                                .into(),
                        ));
                    }
                }
                Some(managed)
            }
            Err(error) => {
                warnings.push(format!("image {index} was not imported: {error}; affected materials use factor-only shading"));
                None
            }
        };
        imported.push(managed);
    }
    Ok(imported)
}

fn load_gltf_image(
    image: &Value,
    root: &Value,
    base: &Path,
    buffers: &[Vec<u8>],
) -> Result<Vec<u8>> {
    let error = |message: &str| EzeeError::InvalidArgument(message.into());
    let mut mime = image.get("mimeType").and_then(Value::as_str);
    if mime.is_some_and(|mime| !matches!(mime, "image/png" | "image/jpeg")) {
        return Err(error("only PNG/JPEG image MIME types are supported"));
    }
    let uri = image.get("uri").and_then(Value::as_str);
    let view = image.get("bufferView").and_then(Value::as_u64);
    let bytes = match (uri, view) {
        (Some(uri), None) if uri.starts_with("data:") => {
            let (header, encoded) = uri
                .split_once(',')
                .ok_or_else(|| error("image data URI requires a comma"))?;
            if !matches!(header, "data:image/png;base64" | "data:image/jpeg;base64") {
                return Err(error("only base64 PNG/JPEG image data URIs are supported"));
            }
            let data_mime = if header == "data:image/png;base64" {
                "image/png"
            } else {
                "image/jpeg"
            };
            if mime.is_some_and(|mime| mime != data_mime) {
                return Err(error("image data URI and declared MIME type disagree"));
            }
            mime = Some(data_mime);
            if encoded.len() > (crate::assets::MAX_TEXTURE_FILE_BYTES as usize).div_ceil(3) * 4 {
                return Err(error(
                    "image data URI exceeds the 32 MiB compressed-image budget",
                ));
            }
            decode_base64(encoded)?
        }
        (Some(uri), None) => {
            let relative = decode_uri_path(uri)?;
            let canonical_base = base.canonicalize()?;
            let path = canonical_base.join(relative).canonicalize()?;
            if !path.starts_with(&canonical_base) {
                return Err(error("image URI escapes the glTF directory"));
            }
            let mut bytes = Vec::new();
            fs::File::open(path)?
                .take(crate::assets::MAX_TEXTURE_FILE_BYTES + 1)
                .read_to_end(&mut bytes)?;
            bytes
        }
        (None, Some(index)) => {
            if mime.is_none() {
                return Err(error("buffer-view images require a PNG/JPEG mimeType"));
            }
            let view = root
                .get("bufferViews")
                .and_then(Value::as_array)
                .and_then(|views| views.get(index as usize))
                .ok_or_else(|| error("image references a missing bufferView"))?;
            let buffer = view
                .get("buffer")
                .and_then(Value::as_u64)
                .and_then(|index| buffers.get(index as usize))
                .ok_or_else(|| error("image bufferView references a missing buffer"))?;
            let offset = view.get("byteOffset").and_then(Value::as_u64).unwrap_or(0);
            let length = view
                .get("byteLength")
                .and_then(Value::as_u64)
                .ok_or_else(|| error("image bufferView requires byteLength"))?;
            let end = offset
                .checked_add(length)
                .ok_or_else(|| error("image bufferView range overflow"))?;
            if length > crate::assets::MAX_TEXTURE_FILE_BYTES
                || end > buffer.len() as u64
                || view.get("byteStride").is_some()
            {
                return Err(error(
                    "image bufferView exceeds its buffer/image budget or contains byteStride",
                ));
            }
            buffer[offset as usize..end as usize].to_vec()
        }
        _ => return Err(error("image requires exactly one URI or bufferView source")),
    };
    if bytes.len() as u64 > crate::assets::MAX_TEXTURE_FILE_BYTES {
        return Err(error("image exceeds the 32 MiB compressed-image budget"));
    }
    let actual = image::guess_format(&bytes).ok();
    if mime.is_some_and(|mime| {
        matches!(
            (mime, actual),
            ("image/png", Some(image::ImageFormat::Jpeg))
                | ("image/jpeg", Some(image::ImageFormat::Png))
        )
    }) {
        return Err(error("image MIME type disagrees with the encoded format"));
    }
    Ok(bytes)
}

fn material_texture(
    root: &Value,
    material: &Value,
    images: &[Option<ManagedImage>],
) -> std::result::Result<Option<ManagedImage>, &'static str> {
    let Some(info) = material.pointer("/pbrMetallicRoughness/baseColorTexture") else {
        return Ok(None);
    };
    if info.get("texCoord").and_then(Value::as_u64).unwrap_or(0) != 0
        || info.get("extensions").is_some()
    {
        return Err("only UV0 without texture transforms is supported");
    }
    let index = info
        .get("index")
        .and_then(Value::as_u64)
        .ok_or("baseColorTexture requires an integer index")?;
    let texture = root
        .get("textures")
        .and_then(Value::as_array)
        .and_then(|textures| textures.get(index as usize))
        .ok_or("baseColorTexture references a missing texture")?;
    if let Some(sampler_index) = texture.get("sampler").and_then(Value::as_u64) {
        let sampler = root
            .get("samplers")
            .and_then(Value::as_array)
            .and_then(|samplers| samplers.get(sampler_index as usize))
            .ok_or("texture references a missing sampler")?;
        let wrap_s = sampler
            .get("wrapS")
            .and_then(Value::as_u64)
            .unwrap_or(10497);
        let wrap_t = sampler
            .get("wrapT")
            .and_then(Value::as_u64)
            .unwrap_or(10497);
        let mag = sampler
            .get("magFilter")
            .and_then(Value::as_u64)
            .unwrap_or(9729);
        let min = sampler
            .get("minFilter")
            .and_then(Value::as_u64)
            .unwrap_or(9729);
        if wrap_s != 10497 || wrap_t != 10497 || mag != 9729 || !matches!(min, 9729 | 9985 | 9987) {
            return Err("native textures support repeat wrapping and bilinear filtering only");
        }
    }
    let image = texture
        .get("source")
        .and_then(Value::as_u64)
        .and_then(|index| images.get(index as usize))
        .and_then(Option::as_ref)
        .ok_or("texture has no supported, readable image")?;
    Ok(Some(image.clone()))
}

fn parse_material_emission(
    root: &Value,
    material: &Value,
    index: usize,
) -> Result<([f32; 3], f32)> {
    let invalid = |detail: &str| EzeeError::InvalidArgument(format!("material {index} {detail}"));
    let mut factor = [0.0_f64; 3];
    if let Some(value) = material.get("emissiveFactor") {
        let values = value
            .as_array()
            .filter(|values| values.len() == 3)
            .ok_or_else(|| invalid("emissiveFactor must have three numeric values in [0,1]"))?;
        for (output, value) in factor.iter_mut().zip(values) {
            *output = value
                .as_f64()
                .filter(|value| value.is_finite() && (0.0..=1.0).contains(value))
                .ok_or_else(|| {
                    invalid("emissiveFactor must have three finite numeric values in [0,1]")
                })?;
        }
    }
    let mut strength = 1.0_f64;
    if let Some(extensions) = material.get("extensions") {
        let extensions = extensions
            .as_object()
            .ok_or_else(|| invalid("extensions must be an object"))?;
        if let Some(extension) = extensions.get(EMISSIVE_STRENGTH_EXTENSION) {
            let declared = root
                .get("extensionsUsed")
                .and_then(Value::as_array)
                .is_some_and(|names| {
                    names
                        .iter()
                        .any(|name| name.as_str() == Some(EMISSIVE_STRENGTH_EXTENSION))
                });
            if !declared {
                return Err(invalid(
                    "KHR_materials_emissive_strength must be declared in extensionsUsed",
                ));
            }
            let extension = extension
                .as_object()
                .ok_or_else(|| invalid("KHR_materials_emissive_strength must be an object"))?;
            if extension
                .keys()
                .any(|name| !matches!(name.as_str(), "emissiveStrength" | "extras" | "extensions"))
            {
                return Err(invalid(
                    "KHR_materials_emissive_strength contains an unknown property",
                ));
            }
            if let Some(value) = extension.get("emissiveStrength") {
                strength = value
                    .as_f64()
                    .filter(|value| value.is_finite() && *value >= 0.0)
                    .ok_or_else(|| {
                        invalid("emissiveStrength must be a finite nonnegative number")
                    })?;
            }
        }
    }
    let radiance = factor.map(|value| value * strength);
    let peak = radiance.into_iter().fold(0.0_f64, f64::max);
    if !peak.is_finite() || peak > 100_000.0 {
        return Err(invalid(
            "emissive radiance exceeds the native [0,100000] channel range",
        ));
    }
    if strength <= 100_000.0 {
        Ok((factor.map(|value| value as f32), strength as f32))
    } else if peak == 0.0 {
        Ok(([0.0; 3], 0.0))
    } else {
        // glTF has no strength upper bound. A large strength with small factors
        // can still fit the native material; preserve radiance by normalizing.
        Ok((radiance.map(|value| (value / peak) as f32), peak as f32))
    }
}

fn parse_materials(
    root: &Value,
    images: &[Option<ManagedImage>],
    warnings: &mut Vec<String>,
) -> Result<(Vec<Material>, BTreeMap<String, ManagedImage>)> {
    let mut names = BTreeSet::new();
    let mut managed_images = BTreeMap::new();
    let materials = root
        .get("materials")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let materials = materials
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let base = value
                .pointer("/pbrMetallicRoughness/baseColorFactor")
                .and_then(Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .map(|v| v.as_f64().unwrap_or(1.0) as f32)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_else(|| vec![1.0, 1.0, 1.0, 1.0]);
            if base.len() != 4 {
                return Err(EzeeError::InvalidArgument(format!(
                    "material {index} baseColorFactor must have four values"
                )));
            }
            let mut name = value
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Material {index}"));
            let original = name.clone();
            let mut suffix = 2_u32;
            while !names.insert(name.clone()) {
                name = format!("{original} ({suffix})");
                suffix += 1;
            }
            let (emission_color, emission_strength) = parse_material_emission(root, value, index)?;
            let ambient_occlusion = value
                .pointer("/extras/ezee_ambient_occlusion")
                .and_then(Value::as_f64)
                .unwrap_or(1.0) as f32;
            let base_color_texture = match material_texture(root, value, images) {
                Ok(Some(image)) => {
                    let key = image.key();
                    managed_images.entry(key.clone()).or_insert(image);
                    Some(TextureRef { path: key, color_space: TextureColorSpace::Srgb })
                }
                Ok(None) => None,
                Err(message) => {
                    warnings.push(format!("material {index} base-color texture was ignored: {message}; factor-only shading is retained"));
                    None
                }
            };
            Ok(Material {
                name,
                base_color: [base[0], base[1], base[2], base[3]],
                metallic: value
                    .pointer("/pbrMetallicRoughness/metallicFactor")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0) as f32,
                roughness: value
                    .pointer("/pbrMetallicRoughness/roughnessFactor")
                    .and_then(Value::as_f64)
                    .unwrap_or(1.0) as f32,
                emission_color,
                emission_strength,
                ambient_occlusion,
                base_color_texture,
                normal_texture: None,
                height_texture: None,
                normal_scale: 1.0,
                height_scale: 0.05,
                blend_mode: Default::default(),
                transmission: 0.0,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((materials, managed_images))
}

fn node_parents(nodes: &[Value]) -> Result<Vec<Option<usize>>> {
    let mut parents = vec![None; nodes.len()];
    for (index, node) in nodes.iter().enumerate() {
        if let Some(children) = node.get("children").and_then(Value::as_array) {
            for child in children {
                let child = child.as_u64().ok_or_else(|| {
                    EzeeError::InvalidArgument("node child index must be an integer".into())
                })? as usize;
                if child >= nodes.len() || parents[child].replace(index).is_some() {
                    return Err(EzeeError::InvalidArgument(
                        "glTF node hierarchy has an invalid or multiple parent".into(),
                    ));
                }
            }
        }
    }
    Ok(parents)
}

fn active_scene_nodes(
    root: &Value,
    nodes: &[Value],
    parents: &[Option<usize>],
) -> Result<BTreeSet<usize>> {
    let mut pending = if let Some(scenes) = root.get("scenes").and_then(Value::as_array) {
        let index = root.get("scene").and_then(Value::as_u64).unwrap_or(0) as usize;
        let scene = scenes
            .get(index)
            .ok_or_else(|| EzeeError::InvalidArgument("default scene is out of range".into()))?;
        scene
            .get("nodes")
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .map(|value| {
                        value.as_u64().map(|value| value as usize).ok_or_else(|| {
                            EzeeError::InvalidArgument("scene node index must be unsigned".into())
                        })
                    })
                    .collect::<Result<Vec<_>>>()
            })
            .transpose()?
            .unwrap_or_default()
    } else {
        parents
            .iter()
            .enumerate()
            .filter_map(|(index, parent)| parent.is_none().then_some(index))
            .collect()
    };
    let mut active = BTreeSet::new();
    while let Some(index) = pending.pop() {
        if index >= nodes.len() {
            return Err(EzeeError::InvalidArgument(
                "scene node is out of range".into(),
            ));
        }
        if !active.insert(index) {
            continue;
        }
        if let Some(children) = nodes[index].get("children").and_then(Value::as_array) {
            for child in children {
                pending.push(child.as_u64().ok_or_else(|| {
                    EzeeError::InvalidArgument("child node index must be unsigned".into())
                })? as usize);
            }
        }
    }
    Ok(active)
}

fn node_world_transforms(nodes: &[Value]) -> Result<Vec<Mat4>> {
    let parents = node_parents(nodes)?;
    let locals = nodes
        .iter()
        .map(node_local_transform)
        .collect::<Result<Vec<_>>>()?;
    (0..nodes.len())
        .map(|index| world_from_locals(index, &parents, &locals))
        .collect()
}

fn world_from_locals(mut index: usize, parents: &[Option<usize>], locals: &[Mat4]) -> Result<Mat4> {
    let mut world = Mat4::IDENTITY;
    let mut seen = BTreeSet::new();
    loop {
        if !seen.insert(index) {
            return Err(EzeeError::InvalidArgument(
                "glTF node hierarchy contains a cycle".into(),
            ));
        }
        world = locals[index] * world;
        match parents[index] {
            Some(parent) => index = parent,
            None => return Ok(world),
        }
    }
}

fn node_local_transform(node: &Value) -> Result<Mat4> {
    if let Some(values) = node.get("matrix").and_then(Value::as_array) {
        if values.len() != 16 {
            return Err(EzeeError::InvalidArgument(
                "node matrix must have 16 values".into(),
            ));
        }
        let values = values
            .iter()
            .map(|value| value.as_f64().unwrap_or(f64::NAN) as f32)
            .collect::<Vec<_>>();
        if values.iter().any(|value| !value.is_finite()) {
            return Err(EzeeError::InvalidArgument(
                "node matrix must be finite".into(),
            ));
        }
        return Ok(Mat4::from_cols_array(
            values.as_slice().try_into().expect("16 values"),
        ));
    }
    let translation = array3(node.get("translation"), [0.0; 3], "node translation")?;
    let scale = array3(node.get("scale"), [1.0; 3], "node scale")?;
    let rotation = array4(node.get("rotation"), [0.0, 0.0, 0.0, 1.0], "node rotation")?;
    let quaternion = Quat::from_xyzw(rotation[0], rotation[1], rotation[2], rotation[3]);
    if quaternion.length_squared() < 1.0e-8 {
        return Err(EzeeError::InvalidArgument(
            "node rotation quaternion must be nonzero".into(),
        ));
    }
    Ok(Mat4::from_scale_rotation_translation(
        Vec3::from(scale),
        quaternion.normalize(),
        Vec3::from(translation),
    ))
}

fn matrix_to_transform(matrix: Mat4) -> Result<Transform> {
    let (scale, rotation, translation) = matrix.to_scale_rotation_translation();
    if [scale.x, scale.y, scale.z]
        .iter()
        .any(|value| !value.is_finite() || *value <= 1.0e-6)
    {
        return Err(EzeeError::InvalidArgument(
            "glTF transform has unsupported non-positive scale".into(),
        ));
    }
    let rebuilt = Mat4::from_scale_rotation_translation(scale, rotation, translation);
    if !matrix.is_finite()
        || matrix
            .to_cols_array()
            .iter()
            .zip(rebuilt.to_cols_array())
            .any(|(a, b)| (*a - b).abs() > 1.0e-4 * a.abs().max(1.0))
    {
        return Err(EzeeError::InvalidArgument(
            "glTF transform contains shear or non-affine matrix; cannot preserve it as native TRS"
                .into(),
        ));
    }
    let (x, y, z) = rotation.to_euler(EulerRot::XYZ);
    Ok(Transform {
        translation: translation.to_array(),
        rotation_degrees: [x.to_degrees(), y.to_degrees(), z.to_degrees()],
        scale: scale.to_array(),
    })
}

fn array3(value: Option<&Value>, default: [f32; 3], label: &str) -> Result<[f32; 3]> {
    let Some(values) = value else {
        return Ok(default);
    };
    let values = values
        .as_array()
        .ok_or_else(|| EzeeError::InvalidArgument(format!("{label} must be an array")))?;
    if values.len() != 3 {
        return Err(EzeeError::InvalidArgument(format!(
            "{label} must have three values"
        )));
    }
    let result = values
        .iter()
        .map(|value| value.as_f64().unwrap_or(f64::NAN) as f32)
        .collect::<Vec<_>>();
    if result.iter().any(|value| !value.is_finite()) {
        return Err(EzeeError::InvalidArgument(format!(
            "{label} must be finite"
        )));
    }
    Ok([result[0], result[1], result[2]])
}

fn array4(value: Option<&Value>, default: [f32; 4], label: &str) -> Result<[f32; 4]> {
    let Some(values) = value else {
        return Ok(default);
    };
    let values = values
        .as_array()
        .ok_or_else(|| EzeeError::InvalidArgument(format!("{label} must be an array")))?;
    if values.len() != 4 {
        return Err(EzeeError::InvalidArgument(format!(
            "{label} must have four values"
        )));
    }
    let result = values
        .iter()
        .map(|value| value.as_f64().unwrap_or(f64::NAN) as f32)
        .collect::<Vec<_>>();
    if result.iter().any(|value| !value.is_finite()) {
        return Err(EzeeError::InvalidArgument(format!(
            "{label} must be finite"
        )));
    }
    Ok([result[0], result[1], result[2], result[3]])
}

fn parse_camera(
    root: &Value,
    nodes: &[Value],
    worlds: &[Mat4],
    active: &BTreeSet<usize>,
) -> Result<(Option<RenderCamera>, usize)> {
    let cameras = root
        .get("cameras")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for (node_index, node) in nodes.iter().enumerate() {
        if !active.contains(&node_index) {
            continue;
        }
        let Some(camera_index) = node.get("camera").and_then(Value::as_u64) else {
            continue;
        };
        let camera = cameras.get(camera_index as usize).ok_or_else(|| {
            EzeeError::InvalidArgument(format!("node references missing camera {camera_index}"))
        })?;
        let perspective = camera.get("perspective").ok_or_else(|| {
            EzeeError::InvalidArgument("only perspective glTF cameras are supported".into())
        })?;
        let yfov = perspective
            .get("yfov")
            .and_then(Value::as_f64)
            .unwrap_or(45.0_f64.to_radians()) as f32;
        let (scale, rotation, position) = worlds[node_index].to_scale_rotation_translation();
        if [scale.x, scale.y, scale.z]
            .iter()
            .any(|value| (*value - 1.0).abs() > 1.0e-4)
        {
            return Err(EzeeError::InvalidArgument(
                "camera node scale is unsupported".into(),
            ));
        }
        let forward = rotation * Vec3::new(0.0, 0.0, -1.0);
        let up = rotation * Vec3::Y;
        return Ok((
            Some(RenderCamera {
                position: position.to_array(),
                target: (position + forward.normalize_or_zero() * 10.0).to_array(),
                up: up.normalize_or_zero().to_array(),
                fov_degrees: yfov.to_degrees(),
                ..RenderCamera::default()
            }),
            cameras.len(),
        ));
    }
    Ok((None, cameras.len()))
}

fn parse_lights(
    root: &Value,
    nodes: &[Value],
    worlds: &[Mat4],
    active: &BTreeSet<usize>,
    warnings: &mut Vec<String>,
) -> Result<(Vec<PointLight>, usize)> {
    let lights = root
        .pointer("/extensions/KHR_lights_punctual/lights")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut result = Vec::new();
    for (node_index, node) in nodes.iter().enumerate() {
        if !active.contains(&node_index) {
            continue;
        }
        let Some(light_index) = node
            .pointer("/extensions/KHR_lights_punctual/light")
            .and_then(Value::as_u64)
        else {
            continue;
        };
        let light = lights.get(light_index as usize).ok_or_else(|| {
            EzeeError::InvalidArgument(format!("node references missing light {light_index}"))
        })?;
        let kind = light.get("type").and_then(Value::as_str).unwrap_or("point");
        if kind != "point" {
            warnings.push(format!(
                "glTF {kind} light {light_index} was ignored; only point lights are supported"
            ));
            continue;
        }
        let (_, _, position) = worlds[node_index].to_scale_rotation_translation();
        let color = array3(light.get("color"), [1.0; 3], "light color")?;
        let intensity = light
            .get("intensity")
            .and_then(Value::as_f64)
            .unwrap_or(1.0) as f32;
        let name = node
            .get("name")
            .and_then(Value::as_str)
            .or_else(|| light.get("name").and_then(Value::as_str))
            .unwrap_or("Point");
        result.push(PointLight {
            name: name.to_owned(),
            position: position.to_array(),
            color,
            intensity,
        });
    }
    Ok((result, lights.len()))
}

fn parse_timing(root: &Value) -> Result<(Option<f32>, Option<f32>)> {
    let fps = root
        .pointer("/extras/ezee_frame_rate")
        .map(|value| {
            value
                .as_f64()
                .map(|value| value as f32)
                .filter(|value| value.is_finite() && (1.0..=240.0).contains(value))
                .ok_or_else(|| EzeeError::InvalidArgument("frame rate must be 1..=240".into()))
        })
        .transpose()?;
    let frame = root
        .pointer("/extras/ezee_current_frame")
        .map(|value| {
            value
                .as_f64()
                .map(|value| value as f32)
                .filter(|value| value.is_finite() && (0.0..=1_000_000.0).contains(value))
                .ok_or_else(|| {
                    EzeeError::InvalidArgument("current frame must be 0..=1000000".into())
                })
        })
        .transpose()?;
    Ok((Some(fps.unwrap_or(24.0)), frame))
}

struct ImportTrack {
    times: Vec<f32>,
    values: Vec<f32>,
    path: String,
    interpolation: Interpolation,
    components: usize,
}

struct ImportWeightTrack {
    /// Native frame numbers, already converted from seconds.
    times: Vec<f32>,
    values: Vec<f32>,
    interpolation: Interpolation,
}

type ImportAnimations = (
    BTreeMap<usize, Vec<TransformKeyframe>>,
    BTreeMap<usize, ImportWeightTrack>,
);

impl ImportTrack {
    fn apply(&self, time: f32, translation: &mut Vec3, rotation: &mut Quat, scale: &mut Vec3) {
        let right = self
            .times
            .partition_point(|value| *value <= time)
            .min(self.times.len() - 1);
        let left = if self.times[right] <= time {
            right
        } else {
            right.saturating_sub(1)
        };
        let blend = if left == right || self.interpolation == Interpolation::Step {
            0.0
        } else {
            ((time - self.times[left]) / (self.times[right] - self.times[left])).clamp(0.0, 1.0)
        };
        let a = &self.values[left * self.components..(left + 1) * self.components];
        let b = &self.values[right * self.components..(right + 1) * self.components];
        match self.path.as_str() {
            "translation" => {
                *translation = Vec3::new(a[0], a[1], a[2]).lerp(Vec3::new(b[0], b[1], b[2]), blend)
            }
            "scale" => {
                *scale = Vec3::new(a[0], a[1], a[2]).lerp(Vec3::new(b[0], b[1], b[2]), blend)
            }
            "rotation" => {
                *rotation = Quat::from_slice(a)
                    .normalize()
                    .slerp(Quat::from_slice(b).normalize(), blend)
            }
            _ => unreachable!(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn parse_animations(
    animations: &[Value],
    root: &Value,
    buffers: &[Vec<u8>],
    nodes: &[Value],
    active: &BTreeSet<usize>,
    basis: Mat4,
    warnings: &mut Vec<String>,
) -> Result<ImportAnimations> {
    let fps = parse_timing(root)?.0.unwrap_or(24.0);
    let parents = node_parents(nodes)?;
    let locals = nodes
        .iter()
        .map(node_local_transform)
        .collect::<Result<Vec<_>>>()?;
    let mut tracks: BTreeMap<usize, Vec<ImportTrack>> = BTreeMap::new();
    let mut weight_tracks = BTreeMap::new();
    let mut weight_track_entries = 0_usize;
    let mut paths = BTreeSet::new();
    for animation in animations {
        let samplers = animation
            .get("samplers")
            .and_then(Value::as_array)
            .ok_or_else(|| EzeeError::InvalidArgument("animation requires samplers".into()))?;
        let channels = animation
            .get("channels")
            .and_then(Value::as_array)
            .ok_or_else(|| EzeeError::InvalidArgument("animation requires channels".into()))?;
        for channel in channels {
            let node = channel
                .pointer("/target/node")
                .and_then(Value::as_u64)
                .ok_or_else(|| {
                    EzeeError::InvalidArgument("animation requires target.node".into())
                })? as usize;
            if node >= nodes.len() {
                return Err(EzeeError::InvalidArgument(
                    "animation node is out of range".into(),
                ));
            }
            if !active.contains(&node) {
                continue;
            }
            let path = channel
                .pointer("/target/path")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    EzeeError::InvalidArgument("animation requires target.path".into())
                })?;
            let components = match path {
                "translation" | "scale" => 3,
                "rotation" => 4,
                "weights" => 1,
                _ => {
                    return Err(EzeeError::InvalidArgument(format!(
                        "animation path {path} is unsupported"
                    )))
                }
            };
            if !paths.insert((node, path.to_owned())) {
                return Err(EzeeError::InvalidArgument("multiple animation tracks target the same node property; select one clip before import".into()));
            }
            let sampler_index = channel
                .get("sampler")
                .and_then(Value::as_u64)
                .ok_or_else(|| {
                    EzeeError::InvalidArgument("animation requires sampler index".into())
                })? as usize;
            let sampler = samplers.get(sampler_index).ok_or_else(|| {
                EzeeError::InvalidArgument("animation sampler is out of range".into())
            })?;
            let input = sampler
                .get("input")
                .and_then(Value::as_u64)
                .ok_or_else(|| EzeeError::InvalidArgument("sampler requires input".into()))?
                as usize;
            let output = sampler
                .get("output")
                .and_then(Value::as_u64)
                .ok_or_else(|| EzeeError::InvalidArgument("sampler requires output".into()))?
                as usize;
            // Count expanded per-node weight storage before decoding a shared
            // accessor again. A small buffer may otherwise fan out into GBs.
            if path == "weights" {
                let count = root
                    .get("accessors")
                    .and_then(Value::as_array)
                    .and_then(|accessors| accessors.get(output))
                    .and_then(|accessor| accessor.get("count"))
                    .and_then(Value::as_u64)
                    .and_then(|count| usize::try_from(count).ok())
                    .ok_or_else(|| {
                        EzeeError::InvalidArgument(
                            "morph weights output requires a valid accessor count".into(),
                        )
                    })?;
                weight_track_entries = weight_track_entries.checked_add(count)
                    .filter(|count| *count <= MAX_MORPH_KEYS)
                    .ok_or_else(|| EzeeError::InvalidArgument("aggregate morph weight-track budget exceeds 1000000 entries across nodes".into()))?;
            }
            let times = read_accessor(root, buffers, input)?;
            let values = read_accessor(root, buffers, output)?;
            let target_count = if path == "weights" {
                let mesh = nodes[node]
                    .get("mesh")
                    .and_then(Value::as_u64)
                    .and_then(|mesh| root.get("meshes")?.as_array()?.get(mesh as usize))
                    .ok_or_else(|| {
                        EzeeError::InvalidArgument("weights animation requires a mesh node".into())
                    })?;
                let count = morph_target_count(mesh)?;
                if count == 0 {
                    return Err(EzeeError::InvalidArgument(
                        "weights animation requires POSITION morph targets".into(),
                    ));
                }
                count
            } else {
                1
            };
            if times.component_type != FLOAT
                || times.components != 1
                || values.component_type != FLOAT
                || values.components != components
                || times.count.checked_mul(target_count) != Some(values.count)
                || times.normalized
                || values.normalized
                || times.count > 10000
                || times
                    .values
                    .iter()
                    .any(|value| !value.is_finite() || *value < 0.0 || *value * fps > 1_000_000.0)
                || times.values.windows(2).any(|pair| pair[0] >= pair[1])
                || values.values.iter().any(|value| !value.is_finite())
            {
                return Err(EzeeError::InvalidArgument("animation accessors require finite FLOAT data, increasing nonnegative times and matching counts (at most 10000 keys)".into()));
            }
            let interpolation = match sampler
                .get("interpolation")
                .and_then(Value::as_str)
                .unwrap_or("LINEAR")
            {
                "LINEAR" => Interpolation::Linear,
                "STEP" => Interpolation::Step,
                value => {
                    return Err(EzeeError::InvalidArgument(format!(
                        "animation interpolation {value} is unsupported"
                    )))
                }
            };
            if path == "weights" {
                weight_tracks.insert(
                    node,
                    ImportWeightTrack {
                        times: times.values.into_iter().map(|time| time * fps).collect(),
                        values: values.values,
                        interpolation,
                    },
                );
                continue;
            }
            if path == "rotation"
                && values
                    .values
                    .chunks_exact(4)
                    .any(|value| Quat::from_slice(value).length_squared() < 1.0e-8)
            {
                return Err(EzeeError::InvalidArgument(
                    "animation rotation quaternion must be nonzero".into(),
                ));
            }
            tracks.entry(node).or_default().push(ImportTrack {
                times: times.values,
                values: values.values,
                path: path.to_owned(),
                interpolation,
                components,
            });
        }
    }
    let mut result = BTreeMap::new();
    for node in active {
        let mut lineage = vec![*node];
        let mut parent = parents[*node];
        while let Some(index) = parent {
            lineage.push(index);
            parent = parents[index];
        }
        let relevant = lineage
            .iter()
            .flat_map(|index| tracks.get(index).into_iter().flatten())
            .collect::<Vec<_>>();
        if relevant.is_empty() {
            continue;
        }
        if nodes[*node].get("camera").is_some()
            || nodes[*node]
                .pointer("/extensions/KHR_lights_punctual/light")
                .is_some()
        {
            return Err(EzeeError::InvalidArgument(
                "animated cameras/lights are not supported by the native scene yet".into(),
            ));
        }
        if nodes[*node].get("mesh").is_none() {
            continue;
        }
        let interpolation = relevant[0].interpolation;
        if relevant
            .iter()
            .any(|track| track.interpolation != interpolation)
        {
            return Err(EzeeError::InvalidArgument("mixed STEP/LINEAR channels on one object require separate property tracks; not supported yet".into()));
        }
        let mut times = relevant
            .iter()
            .flat_map(|track| track.times.iter().copied())
            .collect::<Vec<_>>();
        times.sort_by(f32::total_cmp);
        times.dedup();
        if times.len() > 10000 {
            return Err(EzeeError::InvalidArgument(
                "combined animation exceeds 10000 keys".into(),
            ));
        }
        let mut frames = Vec::new();
        for time in times {
            let mut world = Mat4::IDENTITY;
            for index in &lineage {
                let (mut scale, mut rotation, mut translation) =
                    locals[*index].to_scale_rotation_translation();
                if let Some(tracks) = tracks.get(index) {
                    for track in tracks {
                        track.apply(time, &mut translation, &mut rotation, &mut scale);
                    }
                }
                world = Mat4::from_scale_rotation_translation(scale, rotation, translation) * world;
            }
            let mut transform = matrix_to_transform(basis * world)?;
            // Choose the equivalent Euler branch nearest the previous key.
            if let Some(previous) = frames.last().map(|key: &TransformKeyframe| &key.transform) {
                for axis in 0..3 {
                    let delta = transform.rotation_degrees[axis] - previous.rotation_degrees[axis];
                    transform.rotation_degrees[axis] -= (delta / 360.0).round() * 360.0;
                }
            }
            frames.push(TransformKeyframe {
                frame: time * fps,
                transform,
                interpolation,
            });
        }
        if interpolation == Interpolation::Linear
            && relevant.iter().any(|track| track.path == "rotation")
        {
            warnings.push(format!("node {node}: rotation keys retained; native Euler interpolation between keys can differ from glTF quaternion interpolation"));
        }
        if lineage
            .iter()
            .skip(1)
            .any(|index| tracks.contains_key(index))
        {
            warnings.push(format!("node {node}: parent animation flattened at the union of key times; intermediate motion can differ"));
        }
        result.insert(*node, frames);
    }
    Ok((result, weight_tracks))
}

pub(crate) fn decode_base64(value: &str) -> Result<Vec<u8>> {
    let error =
        || EzeeError::InvalidArgument("invalid base64 buffer URI padding or alphabet".into());
    if value.len() % 4 != 0 {
        return Err(error());
    }
    let mut output = Vec::with_capacity(value.len() / 4 * 3);
    let chunks = value.as_bytes().chunks_exact(4);
    let count = chunks.len();
    for (index, chunk) in chunks.enumerate() {
        let mut data = [0_u8; 4];
        for (slot, byte) in chunk.iter().enumerate() {
            data[slot] = match *byte {
                b'A'..=b'Z' => byte - b'A',
                b'a'..=b'z' => byte - b'a' + 26,
                b'0'..=b'9' => byte - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                b'=' if slot >= 2 && index + 1 == count => 64,
                _ => return Err(error()),
            };
        }
        if data[2] == 64 && (data[3] != 64 || data[1] & 15 != 0)
            || data[3] == 64 && data[2] != 64 && data[2] & 3 != 0
        {
            return Err(error());
        }
        output.push((data[0] << 2) | (data[1] >> 4));
        if data[2] != 64 {
            output.push((data[1] << 4) | (data[2] >> 2));
        }
        if data[3] != 64 {
            output.push((data[2] << 6) | data[3]);
        }
    }
    Ok(output)
}

fn node_json(object: &crate::Object, mesh: usize) -> Value {
    json!({
        "name": object.name,
        "mesh": mesh,
        "translation": object.transform.translation,
        "rotation": quat(&object.transform),
        "scale": object.transform.scale,
    })
}

fn quat(transform: &Transform) -> [f32; 4] {
    let radians = transform.rotation_degrees.map(f32::to_radians);
    let q = Quat::from_euler(glam::EulerRot::XYZ, radians[0], radians[1], radians[2]);
    [q.x, q.y, q.z, q.w]
}

fn camera_rotation(camera: &crate::RenderCamera) -> [f32; 4] {
    let position = Vec3::from(camera.position);
    let target = Vec3::from(camera.target);
    let forward = (target - position).normalize_or_zero();
    let up = Vec3::from(camera.up).normalize_or_zero();
    let right = forward.cross(up).normalize_or_zero();
    let corrected_up = right.cross(forward).normalize_or_zero();
    if right.length_squared() < 1.0e-8 || corrected_up.length_squared() < 1.0e-8 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let rotation = Quat::from_mat3(&Mat3::from_cols(right, corrected_up, -forward));
    [rotation.x, rotation.y, rotation.z, rotation.w]
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk[0] as usize;
        output.push(TABLE[first >> 2] as char);
        let second = if chunk.len() > 1 {
            chunk[1] as usize
        } else {
            0
        };
        output.push(TABLE[((first & 0x03) << 4) | (second >> 4)] as char);
        if chunk.len() > 1 {
            if chunk.len() > 2 {
                let third = chunk[2] as usize;
                output.push(TABLE[((second & 0x0f) << 2) | (third >> 6)] as char);
                output.push(TABLE[third & 0x3f] as char);
            } else {
                output.push(TABLE[(second & 0x0f) << 2] as char);
                output.push('=');
            }
        } else {
            output.push_str("==");
            continue;
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, FaceUv, Interpolation, TextureColorSpace, TextureRef};

    #[test]
    fn glb_export_budget_and_framing_guards_do_not_require_large_allocations() {
        let root = json!({"asset":{"version":"2.0"}});
        assert!(prepare_glb_export(&root, 256 * 1024 * 1024 + 1).is_err());
        assert!(prepare_glb_export(&root, usize::MAX).is_err());
        assert!(glb_aligned_length(usize::MAX).is_err());
        assert!(glb_aligned_length(u32::MAX as usize).is_err());
        assert_eq!(
            glb_aligned_length(u32::MAX as usize - 3).unwrap(),
            u32::MAX - 3
        );
        let expected = serde_json::to_vec(&root).unwrap();
        assert_eq!(serialize_glb_json(&root, expected.len()).unwrap(), expected);
        assert!(serialize_glb_json(&root, expected.len() - 1).is_err());
        assert!(serialize_glb_json(&root, 0).is_err());
    }

    #[test]
    fn glb_export_writes_exact_json_spaces_and_each_binary_padding_length() {
        for remainder in 0..4 {
            let binary = vec![0x41; 4 + remainder];
            let root = json!({"asset":{"version":"2.0"},"buffers":[{"byteLength":binary.len()}]});
            let prepared = prepare_glb_export(&root, binary.len()).unwrap();
            let mut bytes = Vec::new();
            prepared.write(&mut bytes, &binary).unwrap();
            assert_eq!(prepared.length as usize, bytes.len());
            assert_eq!(prepared.json_length % 4, 0);
            assert_eq!(prepared.bin_length % 4, 0);
            let json_end = 20 + prepared.json_length as usize;
            assert!(bytes[20 + prepared.json.len()..json_end]
                .iter()
                .all(|byte| *byte == b' '));
            assert_eq!(&bytes[json_end + 8..json_end + 8 + binary.len()], &binary);
            assert!(bytes[json_end + 8 + binary.len()..]
                .iter()
                .all(|byte| *byte == 0));
            assert_eq!(
                bytes.len() - json_end - 8 - binary.len(),
                (4 - remainder) % 4
            );
            let (decoded, bin) = parse_glb(&bytes).unwrap();
            assert_eq!(decoded, root);
            assert_eq!(&bin.unwrap()[..binary.len()], &binary);
        }
    }

    #[test]
    fn exports_self_contained_geometry_material_camera_light_and_animation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fixture.gltf");
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Export cube".into(),
                size: 2.0,
            })
            .unwrap();
        scene
            .execute(Command::CreateMaterial {
                material: crate::Material {
                    name: "Paint".into(),
                    base_color: [0.1, 0.3, 0.8, 1.0],
                    metallic: 0.4,
                    roughness: 0.25,
                    ..Default::default()
                },
            })
            .unwrap();
        scene
            .execute(Command::AssignMaterial {
                object_id: crate::ObjectId(1),
                material: "Paint".into(),
            })
            .unwrap();
        scene
            .execute(Command::SetTransformKeyframe {
                object_id: crate::ObjectId(1),
                keyframe: crate::TransformKeyframe {
                    frame: 24.0,
                    transform: crate::Transform {
                        translation: [1.0, 2.0, 3.0],
                        rotation_degrees: [0.0, 45.0, 0.0],
                        scale: [1.2, 1.2, 1.2],
                    },
                    interpolation: Interpolation::Step,
                },
            })
            .unwrap();
        let report = scene.export_gltf(&path).unwrap();
        assert_eq!(report.object_count, 1);
        assert_eq!(report.mesh_count, 1);
        assert_eq!(report.material_count, 1);
        assert_eq!(report.animation_count, 1);
        assert_eq!(report.camera_count, 1);
        assert_eq!(report.light_count, 1);
        let root: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(root["asset"]["version"], "2.0");
        assert!(root["buffers"][0]["uri"]
            .as_str()
            .unwrap()
            .starts_with("data:application/octet-stream;base64,"));
        assert_eq!(root["meshes"].as_array().unwrap().len(), 1);
        assert_eq!(root["nodes"].as_array().unwrap().len(), 4);
        assert_eq!(root["extensionsUsed"][0], "KHR_lights_punctual");
        assert_eq!(
            root["animations"][0]["channels"].as_array().unwrap().len(),
            3
        );
        assert!(root["accessors"].as_array().unwrap().len() >= 7);
    }

    #[test]
    fn base64_encoder_uses_standard_padding() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
    }

    #[test]
    fn export_embeds_project_relative_base_color_png_and_deduplicates() {
        let dir = tempfile::tempdir().unwrap();
        let texture_path = dir.path().join("albedo.png");
        let bytes = vec![
            255, 0, 0, 255, // red
            0, 255, 0, 255, // green
        ];
        image::RgbaImage::from_raw(2, 1, bytes)
            .unwrap()
            .save(&texture_path)
            .unwrap();
        let project = dir.path().join("scene.ezee");
        let output = dir.path().join("textured.gltf");
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Textured cube".into(),
                size: 2.0,
            })
            .unwrap();
        let texture = TextureRef {
            path: "albedo.png".into(),
            color_space: TextureColorSpace::Srgb,
        };
        scene
            .execute(Command::CreateMaterial {
                material: crate::Material {
                    name: "Textured".into(),
                    base_color_texture: Some(texture.clone()),
                    ..Default::default()
                },
            })
            .unwrap();
        scene
            .execute(Command::CreateMaterial {
                material: crate::Material {
                    name: "Textured duplicate".into(),
                    base_color_texture: Some(texture),
                    ..Default::default()
                },
            })
            .unwrap();
        scene
            .execute(Command::AssignMaterial {
                object_id: ObjectId(1),
                material: "Textured".into(),
            })
            .unwrap();
        scene
            .execute(Command::UvBoxProject {
                object_id: ObjectId(1),
                tiles_per_meter: 1.0,
            })
            .unwrap();
        scene.save_as(&project).unwrap();
        let digest = scene.digest().unwrap();
        let report = scene.export_gltf(&output).unwrap();
        assert!(
            report.warnings.is_empty(),
            "unexpected warnings: {:?}",
            report.warnings
        );
        assert_eq!(scene.digest().unwrap(), digest);
        let root: Value = serde_json::from_slice(&fs::read(&output).unwrap()).unwrap();
        assert_eq!(root["images"].as_array().unwrap().len(), 1);
        assert_eq!(root["textures"].as_array().unwrap().len(), 1);
        let uri = root["images"][0]["uri"].as_str().unwrap();
        assert!(uri.starts_with("data:image/png;base64,"));
        let encoded = uri.split_once(',').unwrap().1;
        let image = image::load_from_memory(&decode_base64(encoded).unwrap())
            .unwrap()
            .into_rgba8();
        assert_eq!(image.dimensions(), (2, 1));
        assert_eq!(image.as_raw(), &[255, 0, 0, 255, 0, 255, 0, 255]);
        assert_eq!(
            root["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["index"],
            0
        );
        assert!(root["meshes"][0]["primitives"][0]["attributes"]
            .get("TEXCOORD_0")
            .is_some());
        let output_again = dir.path().join("textured-again.gltf");
        scene.export_gltf(&output_again).unwrap();
        assert_eq!(fs::read(output).unwrap(), fs::read(output_again).unwrap());

        image::RgbImage::from_pixel(2, 1, image::Rgb([128, 64, 32]))
            .save(dir.path().join("albedo.jpg"))
            .unwrap();
        let mut edited = scene.materials()["Textured"].clone();
        edited.base_color_texture.as_mut().unwrap().path = "albedo.jpg".into();
        scene
            .execute(Command::SetMaterial {
                name: "Textured".into(),
                material: edited,
            })
            .unwrap();
        scene.save_as(&project).unwrap();
        let jpeg_output = dir.path().join("textured-jpeg.gltf");
        let jpeg_report = scene.export_gltf(&jpeg_output).unwrap();
        assert!(jpeg_report.warnings.is_empty());
        let jpeg_root: Value = serde_json::from_slice(&fs::read(jpeg_output).unwrap()).unwrap();
        assert_eq!(jpeg_root["images"].as_array().unwrap().len(), 2);
        assert!(jpeg_root["images"].as_array().unwrap().iter().all(|image| {
            image["uri"]
                .as_str()
                .unwrap()
                .starts_with("data:image/png;base64,")
        }));
        let jpeg_image = jpeg_root["images"]
            .as_array()
            .unwrap()
            .iter()
            .find(|image| image["name"] == "albedo.jpg")
            .unwrap();
        let encoded = jpeg_image["uri"]
            .as_str()
            .unwrap()
            .split_once(',')
            .unwrap()
            .1;
        let decoded = image::load_from_memory(&decode_base64(encoded).unwrap())
            .unwrap()
            .into_rgba8();
        assert_eq!(
            decoded,
            image::open(dir.path().join("albedo.jpg"))
                .unwrap()
                .into_rgba8()
        );
    }

    #[test]
    fn image_export_converts_linear_color_and_uv_origin_without_changing_alpha() {
        let source = TextureImage {
            width: 1,
            height: 2,
            rgba: vec![64, 128, 255, 32, 0, 16, 192, 224],
            color_space: TextureColorSpace::Linear,
            digest: "test".into(),
        };
        let png = encode_gltf_texture(&source).unwrap();
        let encoded = image::load_from_memory(&png).unwrap().into_rgba8();
        let bottom = encoded.get_pixel(0, 0).0;
        let top = encoded.get_pixel(0, 1).0;
        assert_eq!(bottom[3], 224);
        assert_eq!(top[3], 32);
        for (pixel, original) in [(top, [64_u8, 128, 255]), (bottom, [0_u8, 16, 192])] {
            for channel in 0..3 {
                let actual = crate::srgb_to_linear(f32::from(pixel[channel]) / 255.0);
                assert!((actual - f32::from(original[channel]) / 255.0).abs() < 0.005);
            }
        }
        assert_eq!(source.rgba, [64, 128, 255, 32, 0, 16, 192, 224]);
    }

    #[test]
    fn mixed_uv_face_slots_use_a_factor_fallback_for_unmapped_corners() {
        let dir = tempfile::tempdir().unwrap();
        image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 128, 0, 255]))
            .save(dir.path().join("albedo.png"))
            .unwrap();
        let project = dir.path().join("mixed.ezee");
        let output = dir.path().join("mixed.gltf");
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Mixed UV cube".into(),
                size: 2.0,
            })
            .unwrap();
        scene
            .execute(Command::CreateMaterial {
                material: crate::Material {
                    name: "Textured".into(),
                    base_color_texture: Some(TextureRef {
                        path: "albedo.png".into(),
                        color_space: TextureColorSpace::Srgb,
                    }),
                    ..Default::default()
                },
            })
            .unwrap();
        scene
            .execute(Command::CreateMaterial {
                material: crate::Material {
                    name: "Plain".into(),
                    base_color: [0.1, 0.2, 0.3, 1.0],
                    ..Default::default()
                },
            })
            .unwrap();
        scene
            .execute(Command::AddMaterialSlot {
                object_id: ObjectId(1),
                material: "Textured".into(),
            })
            .unwrap();
        scene
            .execute(Command::AddMaterialSlot {
                object_id: ObjectId(1),
                material: "Plain".into(),
            })
            .unwrap();
        scene
            .execute(Command::AssignMaterial {
                object_id: ObjectId(1),
                material: "Textured".into(),
            })
            .unwrap();
        scene
            .execute(Command::AssignFaceMaterial {
                object_id: ObjectId(1),
                face_ids: vec![ComponentId(10)],
                slot: 1,
            })
            .unwrap();
        scene
            .execute(Command::UvClear {
                object_id: ObjectId(1),
            })
            .unwrap();
        scene
            .execute(Command::UvSet {
                object_id: ObjectId(1),
                faces: vec![FaceUv {
                    face_id: ComponentId(9),
                    corners: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                }],
            })
            .unwrap();
        scene.save_as(&project).unwrap();
        let report = scene.export_gltf(&output).unwrap();
        assert!(report
            .warnings
            .iter()
            .any(|warning| warning.contains("without UV0")));
        let root: Value = serde_json::from_slice(&fs::read(output).unwrap()).unwrap();
        let materials = root["materials"].as_array().unwrap();
        assert!(materials.iter().any(|material| {
            material["pbrMetallicRoughness"]
                .get("baseColorTexture")
                .is_some()
        }));
        let fallback_index = materials
            .iter()
            .position(|material| {
                material["name"]
                    .as_str()
                    .is_some_and(|name| name.ends_with("(without UV0)"))
            })
            .expect("textured factor fallback material");
        let primitives = root["meshes"][0]["primitives"].as_array().unwrap();
        assert_eq!(primitives.len(), 3);
        assert!(materials[fallback_index]["pbrMetallicRoughness"]
            .get("baseColorTexture")
            .is_none());
        assert_eq!(
            materials[fallback_index]["pbrMetallicRoughness"]["baseColorFactor"],
            json!(crate::Material::default().base_color)
        );
        assert!(primitives.iter().any(|primitive| {
            primitive["material"].as_u64() == Some(fallback_index as u64)
                && primitive["attributes"].get("TEXCOORD_0").is_none()
        }));
        assert!(primitives.iter().any(|primitive| {
            primitive["attributes"].get("TEXCOORD_0").is_some()
                && primitive["material"].as_u64().is_some_and(|index| {
                    materials[index as usize]["pbrMetallicRoughness"]
                        .get("baseColorTexture")
                        .is_some()
                })
        }));
    }

    #[test]
    fn export_reports_missing_texture_and_keeps_factor_material() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("scene.ezee");
        let output = dir.path().join("missing.gltf");
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Missing texture cube".into(),
                size: 2.0,
            })
            .unwrap();
        scene
            .execute(Command::CreateMaterial {
                material: crate::Material {
                    name: "Missing".into(),
                    base_color_texture: Some(TextureRef {
                        path: "missing.png".into(),
                        color_space: TextureColorSpace::Srgb,
                    }),
                    ..Default::default()
                },
            })
            .unwrap();
        scene
            .execute(Command::AssignMaterial {
                object_id: ObjectId(1),
                material: "Missing".into(),
            })
            .unwrap();
        scene.save_as(&project).unwrap();
        let report = scene.export_gltf(&output).unwrap();
        assert_eq!(report.warnings.len(), 1);
        assert!(report.warnings[0].contains("was not embedded"));
        let root: Value = serde_json::from_slice(&fs::read(&output).unwrap()).unwrap();
        assert!(root.get("images").is_none());
        assert!(root["materials"][0]["pbrMetallicRoughness"]
            .get("baseColorTexture")
            .is_none());
    }

    #[test]
    fn import_reports_unsupported_base_color_image() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("textured-input.gltf");
        let mut source = Scene::default();
        source
            .execute(Command::CreateCube {
                name: "Import texture warning".into(),
                size: 2.0,
            })
            .unwrap();
        source
            .execute(Command::CreateMaterial {
                material: crate::Material {
                    name: "Paint".into(),
                    ..Default::default()
                },
            })
            .unwrap();
        source
            .execute(Command::AssignMaterial {
                object_id: ObjectId(1),
                material: "Paint".into(),
            })
            .unwrap();
        source.export_gltf(&path).unwrap();
        let mut root: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        root["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"] = json!({"index": 0});
        root["textures"] = json!([{"source": 0}]);
        root["images"] = json!([{"uri": "data:image/png;base64,Zm9v"}]);
        fs::write(&path, serde_json::to_vec_pretty(&root).unwrap()).unwrap();
        let mut imported = Scene::default();
        let report = imported.import_gltf(&path).unwrap();
        assert!(report
            .warnings
            .iter()
            .any(|warning| warning.contains("base-color texture was ignored")));
        assert_eq!(imported.materials().len(), 1);
    }

    #[test]
    fn import_embeds_base_color_image_for_unsaved_assets_save_as_and_journal_replay() {
        let dir = tempfile::tempdir().unwrap();
        let source_texture = dir.path().join("source.png");
        image::RgbaImage::from_raw(
            2,
            2,
            vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ],
        )
        .unwrap()
        .save(&source_texture)
        .unwrap();
        let source_project = dir.path().join("source.ezee");
        let gltf_path = dir.path().join("source.gltf");
        let mut source = Scene::default();
        source
            .execute(Command::CreateCube {
                name: "Image cube".into(),
                size: 2.0,
            })
            .unwrap();
        source
            .execute(Command::CreateMaterial {
                material: crate::Material {
                    name: "Image paint".into(),
                    base_color_texture: Some(TextureRef {
                        path: "source.png".into(),
                        color_space: TextureColorSpace::Srgb,
                    }),
                    ..Default::default()
                },
            })
            .unwrap();
        source
            .execute(Command::AssignMaterial {
                object_id: ObjectId(1),
                material: "Image paint".into(),
            })
            .unwrap();
        source
            .execute(Command::UvBoxProject {
                object_id: ObjectId(1),
                tiles_per_meter: 1.0,
            })
            .unwrap();
        source.save_as(&source_project).unwrap();
        source.export_gltf(&gltf_path).unwrap();

        let mut imported = Scene::default();
        let empty_digest = imported.digest().unwrap();
        let (payload, _) = parse_gltf(&gltf_path).unwrap();
        let before = serde_json::to_value(&imported).unwrap();
        assert!(imported
            .execute_batch(
                imported.project_id,
                imported.revision,
                vec![
                    Command::ImportSceneData {
                        data: payload.clone()
                    },
                    Command::Rename {
                        object_id: ObjectId(999),
                        name: "Unreachable".into()
                    },
                ],
                false
            )
            .is_err());
        assert_eq!(serde_json::to_value(&imported).unwrap(), before);
        assert!(!imported.can_undo());
        imported
            .execute_batch(
                imported.project_id,
                imported.revision,
                vec![Command::ImportSceneData { data: payload }],
                true,
            )
            .unwrap();
        assert!(imported.managed_images().is_empty());
        assert_eq!(imported.digest().unwrap(), empty_digest);
        let report = imported.import_gltf(&gltf_path).unwrap();
        assert!(
            report.warnings.is_empty(),
            "unexpected warnings: {:?}",
            report.warnings
        );
        assert_eq!(imported.managed_images().len(), 1);
        let texture = imported.materials()["Image paint"]
            .base_color_texture
            .as_ref()
            .unwrap();
        assert!(texture.path.starts_with(crate::MANAGED_IMAGE_PREFIX));
        let loaded = imported.load_assets();
        assert_eq!(loaded.diagnostics[0].status, "ready");
        assert_eq!(
            loaded.images.values().next().unwrap().rgba,
            image::open(&source_texture)
                .unwrap()
                .into_rgba8()
                .as_raw()
                .clone()
        );
        let asset_digest = loaded.diagnostics[0].content_digest.clone();
        let digest = imported.digest().unwrap();
        imported.undo().unwrap();
        assert_eq!(imported.digest().unwrap(), empty_digest);
        assert!(imported.managed_images().is_empty());
        imported.redo().unwrap();
        assert_eq!(imported.digest().unwrap(), digest);
        assert_eq!(
            imported.load_assets().diagnostics[0].content_digest,
            asset_digest
        );
        imported.import_gltf(&gltf_path).unwrap();
        assert_eq!(imported.managed_images().len(), 1);
        assert_eq!(
            imported.object(ObjectId(2)).unwrap().material.as_deref(),
            Some("Image paint (2)")
        );
        let digest = imported.digest().unwrap();
        let moved = dir.path().join("moved");
        fs::create_dir_all(&moved).unwrap();
        let destination = moved.join("image.ezee");
        fs::remove_file(&gltf_path).unwrap();
        fs::remove_file(&source_texture).unwrap();
        imported.save_as(&destination).unwrap();
        let reopened = Scene::open(&destination).unwrap();
        assert_eq!(reopened.digest().unwrap(), digest);
        assert_eq!(reopened.load_assets().diagnostics[0].status, "ready");

        let journal = imported.command_log_file().unwrap();
        let mut replay = Scene::default();
        replay.project_id = imported.project_id;
        replay.replay_command_log(&journal, false).unwrap();
        assert_eq!(replay.digest().unwrap(), digest);
        assert_eq!(replay.load_assets().diagnostics[0].status, "ready");
        for name in ["Image paint", "Image paint (2)"] {
            replay
                .execute(Command::RemoveMaterial {
                    name: name.into(),
                    unassign: true,
                })
                .unwrap();
        }
        assert!(replay.managed_images().is_empty());
        replay.undo().unwrap();
        assert_eq!(replay.managed_images().len(), 1);
    }

    #[test]
    fn image_import_supports_data_buffer_view_and_external_png_jpeg_sources() {
        let dir = tempfile::tempdir().unwrap();
        let png_path = dir.path().join("albedo paint.png");
        image::RgbaImage::from_raw(1, 2, vec![255, 0, 0, 91, 0, 0, 255, 211])
            .unwrap()
            .save(&png_path)
            .unwrap();
        let png = fs::read(&png_path).unwrap();
        let mut root = json!({
            "materials": [{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}],
            "textures": [{"source": 0}],
            "images": [{"uri": format!("data:image/png;base64,{}", base64(&png))}],
        });
        let mut warnings = Vec::new();
        let data = parse_images(&root, dir.path(), &[], &mut warnings).unwrap();
        let first = data[0].as_ref().unwrap();
        let decoded: ManagedImage =
            serde_json::from_value(serde_json::to_value(first).unwrap()).unwrap();
        assert_eq!(first.key(), decoded.key());
        root["images"] = json!([{"bufferView": 0, "mimeType": "image/png"}]);
        root["bufferViews"] = json!([{"buffer": 0, "byteOffset": 3, "byteLength": png.len()}]);
        let mut buffer = vec![0, 0, 0];
        buffer.extend_from_slice(&png);
        let view = parse_images(&root, dir.path(), &[buffer], &mut warnings).unwrap();
        assert_eq!(first.key(), view[0].as_ref().unwrap().key());
        root["images"] = json!([{"uri": "albedo%20paint.png"}]);
        let external = parse_images(&root, dir.path(), &[], &mut warnings).unwrap();
        assert_eq!(first.key(), external[0].as_ref().unwrap().key());
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

        let mut scene = Scene::default();
        let (materials, managed_images) = parse_materials(&root, &external, &mut warnings).unwrap();
        scene
            .execute(Command::ImportSceneData {
                data: ImportedGltf {
                    objects: Vec::new(),
                    materials,
                    managed_images,
                    render_camera: None,
                    lights: Vec::new(),
                    frame_rate: None,
                    current_frame: None,
                },
            })
            .unwrap();
        let assets = scene.load_assets();
        let image = assets.images.values().next().unwrap();
        assert_eq!(image.rgba, vec![0, 0, 255, 211, 255, 0, 0, 91]);
        // The glTF top row at v=.25 is sampled identically after the row flip.
        let top = image.sample([0.5, 0.25]);
        assert_eq!(top[0], 1.0);
        assert_eq!(top[2], 0.0);

        image::RgbImage::from_pixel(2, 1, image::Rgb([123, 45, 67]))
            .save(dir.path().join("albedo.jpg"))
            .unwrap();
        root["images"] = json!([{"uri": "albedo.jpg", "mimeType": "image/jpeg"}]);
        let jpeg = parse_images(&root, dir.path(), &[], &mut warnings).unwrap();
        assert!(jpeg[0].is_some());
        assert!(warnings.is_empty());
    }

    #[test]
    fn image_import_rejects_unsafe_sources_and_unsupported_sampling_with_factor_warnings() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("image.png");
        image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 255]))
            .save(&png)
            .unwrap();
        let mut root = json!({
            "materials": [{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}],
            "textures": [{"source": 0}],
            "images": [{"uri": "image.png"}],
        });
        let mut warnings = Vec::new();
        let images = parse_images(&root, dir.path(), &[], &mut warnings).unwrap();
        for info in [
            json!({"index": 0, "texCoord": 1}),
            json!({"index": 0, "extensions": {"KHR_texture_transform": {}}}),
        ] {
            root["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"] = info;
            let (materials, managed) = parse_materials(&root, &images, &mut warnings).unwrap();
            assert!(materials[0].base_color_texture.is_none());
            assert!(managed.is_empty());
        }
        root["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"] = json!({"index": 0});
        root["textures"][0]["sampler"] = json!(0);
        root["samplers"] = json!([{"wrapS": 33071}]);
        let (materials, managed) = parse_materials(&root, &images, &mut warnings).unwrap();
        assert!(materials[0].base_color_texture.is_none());
        assert!(managed.is_empty());

        for uri in [
            "../image.png",
            "/image.png",
            "https://example.com/image.png",
            "%2e%2e/image.png",
            "data:image/webp;base64,Zm9v",
            "data:image/png;base64,Zm9v",
        ] {
            root["images"] = json!([{"uri": uri}]);
            let loaded = parse_images(&root, dir.path(), &[], &mut warnings).unwrap();
            assert!(loaded[0].is_none(), "unexpected accepted URI: {uri}");
        }
        assert!(warnings
            .iter()
            .all(|warning| warning.contains("factor-only")));
        root["images"] = json!([{"bufferView": 0, "mimeType": "image/png"}]);
        root["bufferViews"] = json!([{"buffer": 0, "byteOffset": u64::MAX, "byteLength": 1}]);
        assert!(parse_images(&root, dir.path(), &[vec![]], &mut warnings).unwrap()[0].is_none());
    }

    #[test]
    fn managed_image_payloads_require_matching_keys_bounds_and_present_references() {
        let dir = tempfile::tempdir().unwrap();
        let png_path = dir.path().join("small.png");
        image::RgbaImage::from_pixel(1, 1, image::Rgba([1, 2, 3, 255]))
            .save(&png_path)
            .unwrap();
        let image = ManagedImage::from_gltf_bytes(&fs::read(png_path).unwrap()).unwrap();
        let payload = serde_json::to_value(&image).unwrap();
        let invalid_key = json!({"objects":[], "materials":[], "managed_images": {"ezee-managed://wrong.png": payload},
            "render_camera":null, "lights":[], "frame_rate":null, "current_frame":null});
        assert!(serde_json::from_value::<ImportedGltf>(invalid_key).is_err());
        assert!(
            serde_json::from_value::<ManagedImage>(json!({"png_base64":"not-base64"})).is_err()
        );
        let oversized = dir.path().join("too-wide.png");
        image::RgbaImage::from_pixel(4097, 1, image::Rgba([0, 0, 0, 255]))
            .save(&oversized)
            .unwrap();
        assert!(ManagedImage::from_gltf_bytes(&fs::read(oversized).unwrap()).is_err());

        let mut scene = Scene::default();
        let unchanged = serde_json::to_value(&scene).unwrap();
        let result = scene.execute(Command::CreateMaterial {
            material: crate::Material {
                name: "Missing managed image".into(),
                base_color_texture: Some(TextureRef {
                    path: image.key(),
                    color_space: TextureColorSpace::Srgb,
                }),
                ..Default::default()
            },
        });
        assert!(result.is_err());
        assert_eq!(serde_json::to_value(&scene).unwrap(), unchanged);
        assert!(!scene.can_undo());
        for uri in [
            "ezee-managed://short.png".to_owned(),
            format!("ezee-managed://{}.png", "Z".repeat(64)),
            format!("ezee-managed://{}é.png", "a".repeat(63)),
        ] {
            assert!(TextureRef {
                path: uri,
                color_space: TextureColorSpace::Srgb
            }
            .validate()
            .is_err());
        }
    }

    #[test]
    fn schema_fourteen_external_managed_directory_remains_a_portable_external_path() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("ezee-managed")).unwrap();
        image::RgbaImage::from_pixel(1, 1, image::Rgba([50, 100, 150, 255]))
            .save(dir.path().join("ezee-managed/foo.png"))
            .unwrap();
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateMaterial {
                material: crate::Material {
                    name: "Legacy directory".into(),
                    base_color_texture: Some(TextureRef {
                        path: "ezee-managed/foo.png".into(),
                        color_space: TextureColorSpace::Srgb,
                    }),
                    ..Default::default()
                },
            })
            .unwrap();
        let digest = scene.digest().unwrap();
        let mut legacy = serde_json::to_value(&scene).unwrap();
        legacy["schema_version"] = json!(14);
        let path = dir.path().join("legacy.ezee");
        let bytes = serde_json::to_vec_pretty(&legacy).unwrap();
        fs::write(&path, &bytes).unwrap();
        let migrated = Scene::open(&path).unwrap();
        assert_eq!(migrated.schema_version, crate::CURRENT_SCHEMA_VERSION);
        assert_eq!(migrated.digest().unwrap(), digest);
        assert!(migrated.managed_images().is_empty());
        assert_eq!(migrated.load_assets().diagnostics[0].status, "ready");
        assert_eq!(fs::read(path).unwrap(), bytes);
    }

    #[test]
    fn imports_its_exported_mesh_material_camera_light_and_animation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("roundtrip.gltf");
        let mut source = Scene::default();
        source
            .execute(Command::CreateCube {
                name: "Roundtrip cube".into(),
                size: 2.0,
            })
            .unwrap();
        source
            .execute(Command::CreateMaterial {
                material: crate::Material {
                    name: "Roundtrip paint".into(),
                    base_color: [0.2, 0.4, 0.8, 1.0],
                    metallic: 0.35,
                    roughness: 0.3,
                    ..Default::default()
                },
            })
            .unwrap();
        source
            .execute(Command::AssignMaterial {
                object_id: ObjectId(1),
                material: "Roundtrip paint".into(),
            })
            .unwrap();
        source
            .execute(Command::SetTransformKeyframe {
                object_id: ObjectId(1),
                keyframe: TransformKeyframe {
                    frame: 24.0,
                    transform: Transform {
                        translation: [1.0, 2.0, 3.0],
                        rotation_degrees: [0.0, 30.0, 0.0],
                        scale: [1.1, 1.1, 1.1],
                    },
                    interpolation: Interpolation::Step,
                },
            })
            .unwrap();
        source.export_gltf(&path).unwrap();

        let mut imported = Scene::default();
        let report = imported.import_gltf(&path).unwrap();
        assert_eq!(report.object_count, 1);
        assert_eq!(report.object_ids, vec![ObjectId(1)]);
        assert_eq!(report.material_count, 1);
        assert_eq!(report.animation_count, 1);
        assert_eq!(report.camera_count, 1);
        assert_eq!(report.light_count, 1);
        let object = imported.object(ObjectId(1)).unwrap();
        assert_eq!(object.mesh.vertices.len(), 36);
        assert_eq!(object.mesh.faces.len(), 12);
        assert_eq!(object.mesh.uv0.len(), 0);
        assert_eq!(object.transform_keyframes.len(), 1);
        assert_eq!(object.material.as_deref(), Some("Roundtrip paint"));
        assert_eq!(imported.materials().len(), 1);
        imported.validate().unwrap();
    }

    #[test]
    fn export_groups_face_material_slots_into_gltf_primitives() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("slots.gltf");
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Slot cube".into(),
                size: 2.0,
            })
            .unwrap();
        for name in ["Red", "Blue"] {
            scene
                .execute(Command::CreateMaterial {
                    material: crate::Material {
                        name: name.into(),
                        ..Default::default()
                    },
                })
                .unwrap();
            scene
                .execute(Command::AddMaterialSlot {
                    object_id: ObjectId(1),
                    material: name.into(),
                })
                .unwrap();
        }
        scene
            .execute(Command::AssignMaterial {
                object_id: ObjectId(1),
                material: "Red".into(),
            })
            .unwrap();
        scene
            .execute(Command::AssignFaceMaterial {
                object_id: ObjectId(1),
                face_ids: vec![ComponentId(9), ComponentId(10)],
                slot: 1,
            })
            .unwrap();
        scene.export_gltf(&path).unwrap();
        let root: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let primitives = root["meshes"][0]["primitives"].as_array().unwrap();
        assert_eq!(primitives.len(), 2);
        let materials: BTreeSet<_> = primitives
            .iter()
            .filter_map(|primitive| primitive["material"].as_u64())
            .collect();
        assert_eq!(materials.len(), 2);
    }

    fn morph_fixture(interpolation: Interpolation) -> Scene {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Morph cube".into(),
                size: 2.0,
            })
            .unwrap();
        for (name, ids, offset, frames) in [
            ("Lift", vec![5, 6, 7, 8], 0.6, [0.0, 24.0]),
            ("Lower", vec![1, 2, 3, 4], -0.4, [6.0, 18.0]),
        ] {
            scene
                .execute(Command::AddShapeKey {
                    object_id: ObjectId(1),
                    name: name.into(),
                })
                .unwrap();
            let object = scene.object(ObjectId(1)).unwrap();
            let shape_key_id = object.shape_keys.last().unwrap().id;
            let vertices = ids
                .into_iter()
                .map(|id| {
                    let mut position = object.mesh.vertex(ComponentId(id)).unwrap().position;
                    position[2] += offset;
                    crate::ShapeKeyVertex {
                        vertex_id: ComponentId(id),
                        position,
                    }
                })
                .collect();
            scene
                .execute(Command::SetShapeKeyVertices {
                    object_id: ObjectId(1),
                    shape_key_id,
                    vertices,
                })
                .unwrap();
            for (frame, weight) in [(frames[0], 0.0), (frames[1], 1.0)] {
                scene
                    .execute(Command::SetShapeKeyKeyframe {
                        object_id: ObjectId(1),
                        shape_key_id,
                        frame,
                        weight,
                        interpolation,
                    })
                    .unwrap();
            }
        }
        scene.execute(Command::SetFrame { frame: 12.0 }).unwrap();
        scene
    }

    fn exported_morph_fixture(scene: &Scene) -> (GltfExportReport, Value, Vec<Vec<u8>>) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("morph.gltf");
        let report = scene.export_gltf(&path).unwrap();
        let root = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let buffers = load_buffers(&root, dir.path(), None).unwrap();
        (report, root, buffers)
    }

    fn weights_channel(root: &Value) -> Option<(&Value, &Value)> {
        root.get("animations")?
            .as_array()?
            .iter()
            .find_map(|animation| {
                animation["channels"]
                    .as_array()?
                    .iter()
                    .find(|channel| channel["target"]["path"] == "weights")
                    .map(|channel| {
                        (
                            channel,
                            &animation["samplers"][channel["sampler"].as_u64().unwrap() as usize],
                        )
                    })
            })
    }

    fn exported_weights_at(root: &Value, buffers: &[Vec<u8>], frame: f32, fps: f32) -> Vec<f32> {
        let target_count = root["meshes"][0]["weights"].as_array().unwrap().len();
        let (_, sampler) = weights_channel(root).unwrap();
        let times = read_accessor(root, buffers, sampler["input"].as_u64().unwrap() as usize)
            .unwrap()
            .values;
        let values = read_accessor(root, buffers, sampler["output"].as_u64().unwrap() as usize)
            .unwrap()
            .values;
        let seconds = frame / fps;
        let right = times.partition_point(|time| *time <= seconds);
        if right == 0 {
            return values[..target_count].to_vec();
        }
        let left = right - 1;
        let a = &values[left * target_count..(left + 1) * target_count];
        if right == times.len() || sampler["interpolation"] == "STEP" {
            return a.to_vec();
        }
        let b = &values[right * target_count..(right + 1) * target_count];
        let t = (seconds - times[left]) / (times[right] - times[left]);
        a.iter().zip(b).map(|(a, b)| a + (b - a) * t).collect()
    }

    fn assert_morph_positions_match_native(
        scene: &Scene,
        root: &Value,
        buffers: &[Vec<u8>],
        frame: f32,
        weights: &[f32],
    ) {
        let object = scene.object(ObjectId(1)).unwrap();
        let native = object
            .evaluate_at(EvaluationTarget::Render, frame)
            .unwrap()
            .triangles_renderable()
            .unwrap();
        for primitive in root["meshes"][0]["primitives"].as_array().unwrap() {
            let values = read_accessor(
                root,
                buffers,
                primitive["attributes"]["POSITION"].as_u64().unwrap() as usize,
            )
            .unwrap();
            let mut positions = values.values;
            for (target, weight) in primitive["targets"].as_array().unwrap().iter().zip(weights) {
                for attribute in ["POSITION", "NORMAL"] {
                    let index = target[attribute].as_u64().unwrap() as usize;
                    let delta = read_accessor(root, buffers, index).unwrap();
                    assert_eq!(delta.count, values.count);
                    assert_eq!(delta.components, 3);
                    assert_eq!(delta.component_type, FLOAT);
                    if attribute == "POSITION" {
                        for (position, delta) in positions.iter_mut().zip(delta.values) {
                            *position += delta * weight;
                        }
                    }
                }
            }
            let expected: Vec<_> = native
                .iter()
                .filter(|triangle| {
                    let native_material = triangle
                        .material_slot
                        .and_then(|slot| object.material_slots.get(slot as usize))
                        .or(object.material.as_ref());
                    let exported_material = primitive["material"]
                        .as_u64()
                        .and_then(|index| root["materials"][index as usize]["name"].as_str());
                    native_material.map(String::as_str) == exported_material
                        && triangle.uv0.is_some()
                            == primitive["attributes"].get("TEXCOORD_0").is_some()
                })
                .flat_map(|triangle| triangle.positions.into_iter().flatten())
                .collect();
            assert_eq!(positions.len(), expected.len());
            for (actual, expected) in positions.iter().zip(expected) {
                assert!(
                    (actual - expected).abs() <= 2.0e-5,
                    "{actual} != {expected}"
                );
            }
        }
    }

    #[test]
    fn morph_export_preserves_targets_weights_uv_and_material_splits() {
        let mut scene = morph_fixture(Interpolation::Linear);
        for name in ["Red", "Blue"] {
            scene
                .execute(Command::CreateMaterial {
                    material: Material {
                        name: name.into(),
                        ..Default::default()
                    },
                })
                .unwrap();
            scene
                .execute(Command::AddMaterialSlot {
                    object_id: ObjectId(1),
                    material: name.into(),
                })
                .unwrap();
        }
        scene
            .execute(Command::AssignMaterial {
                object_id: ObjectId(1),
                material: "Red".into(),
            })
            .unwrap();
        scene
            .execute(Command::AssignFaceMaterial {
                object_id: ObjectId(1),
                face_ids: vec![ComponentId(10)],
                slot: 1,
            })
            .unwrap();
        scene
            .execute(Command::UvSet {
                object_id: ObjectId(1),
                faces: vec![FaceUv {
                    face_id: ComponentId(9),
                    corners: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                }],
            })
            .unwrap();
        let before = scene.digest().unwrap();
        let (report, root, buffers) = exported_morph_fixture(&scene);
        assert_eq!(scene.digest().unwrap(), before);
        assert_eq!(report.animation_count, 1);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        assert_eq!(root["meshes"][0]["primitives"].as_array().unwrap().len(), 3);
        assert_eq!(
            root["meshes"][0]["extras"]["targetNames"],
            json!(["Lift", "Lower"])
        );
        assert_eq!(root["meshes"][0]["weights"], json!([0.5, 0.5]));
        let (channel, sampler) = weights_channel(&root).unwrap();
        assert_eq!(channel["target"]["node"], 0);
        assert_eq!(sampler["interpolation"], "LINEAR");
        let input =
            read_accessor(&root, &buffers, sampler["input"].as_u64().unwrap() as usize).unwrap();
        let output = read_accessor(
            &root,
            &buffers,
            sampler["output"].as_u64().unwrap() as usize,
        )
        .unwrap();
        assert_eq!(input.values, vec![0.0, 0.25, 0.75, 1.0]);
        assert_eq!(output.components, 1);
        assert_eq!(output.count, input.count * 2);
        assert_eq!(
            output.values,
            vec![0.0, 0.0, 0.25, 0.0, 0.75, 1.0, 1.0, 1.0]
        );
        assert_morph_positions_match_native(&scene, &root, &buffers, 12.0, &[0.5, 0.5]);
        for frame in [0.0, 3.0, 6.0, 12.0, 18.0, 21.0, 24.0, 48.0] {
            let weights = exported_weights_at(&root, &buffers, frame, 24.0);
            assert_morph_positions_match_native(&scene, &root, &buffers, frame, &weights);
        }
    }

    #[test]
    fn morph_export_preserves_step_weights_and_transform_channels_in_one_action() {
        let mut scene = morph_fixture(Interpolation::Step);
        // Interpolation on the final key has no outgoing segment.
        scene
            .execute(Command::SetShapeKeyKeyframe {
                object_id: ObjectId(1),
                shape_key_id: crate::ShapeKeyId(1),
                frame: 24.0,
                weight: 1.0,
                interpolation: Interpolation::Linear,
            })
            .unwrap();
        scene
            .execute(Command::SetTransformKeyframe {
                object_id: ObjectId(1),
                keyframe: TransformKeyframe {
                    frame: 24.0,
                    transform: Transform::default(),
                    interpolation: Interpolation::Linear,
                },
            })
            .unwrap();
        let (report, root, buffers) = exported_morph_fixture(&scene);
        assert_eq!(report.animation_count, 1);
        assert_eq!(
            root["animations"][0]["channels"].as_array().unwrap().len(),
            4
        );
        assert_eq!(weights_channel(&root).unwrap().1["interpolation"], "STEP");
        for frame in [0.0, 5.0, 6.0, 12.0, 17.5, 18.0, 23.5, 24.0] {
            let weights = exported_weights_at(&root, &buffers, frame, 24.0);
            assert_morph_positions_match_native(&scene, &root, &buffers, frame, &weights);
        }
    }

    #[test]
    fn morph_export_bakes_affine_modifier_stack_into_all_targets() {
        let mut scene = morph_fixture(Interpolation::Linear);
        scene
            .execute(Command::AddArray {
                object_id: ObjectId(1),
                name: "Copies".into(),
                count: 2,
                offset: [3.0, 0.0, 0.0],
                object_offset: Transform::default(),
            })
            .unwrap();
        scene
            .execute(Command::AddMirror {
                object_id: ObjectId(1),
                name: "Reflection".into(),
                axis: crate::MirrorAxis::X,
                merge: false,
                clipping: false,
                bisect: false,
                merge_distance: 0.001,
            })
            .unwrap();
        scene
            .execute(Command::AddSubdivision {
                object_id: ObjectId(1),
                name: "Smooth".into(),
                levels: 0,
                render_levels: 1,
            })
            .unwrap();
        scene
            .execute(Command::AddWeightedNormal {
                object_id: ObjectId(1),
                name: "Normals".into(),
                strength: 1.0,
            })
            .unwrap();
        let (report, root, buffers) = exported_morph_fixture(&scene);
        assert_eq!(report.animation_count, 1);
        assert!(report
            .warnings
            .iter()
            .any(|warning| warning.contains("modifiers were baked")));
        assert!(!report
            .warnings
            .iter()
            .any(|warning| warning.contains("shape keys were baked")));
        for frame in [0.0, 6.0, 12.0, 18.0, 24.0] {
            let weights = exported_weights_at(&root, &buffers, frame, 24.0);
            assert_morph_positions_match_native(&scene, &root, &buffers, frame, &weights);
        }
    }

    #[test]
    fn morph_export_reports_mixed_weight_interpolation_without_losing_current_shape() {
        let mut scene = morph_fixture(Interpolation::Linear);
        scene
            .execute(Command::SetShapeKeyKeyframe {
                object_id: ObjectId(1),
                shape_key_id: crate::ShapeKeyId(2),
                frame: 6.0,
                weight: 0.0,
                interpolation: Interpolation::Step,
            })
            .unwrap();
        let (report, root, buffers) = exported_morph_fixture(&scene);
        assert_eq!(report.animation_count, 0);
        assert!(weights_channel(&root).is_none());
        assert!(report
            .warnings
            .iter()
            .any(|warning| warning.contains("mix LINEAR and STEP")));
        assert_eq!(root["meshes"][0]["weights"], json!([0.5, 0.0]));
        assert_morph_positions_match_native(&scene, &root, &buffers, 12.0, &[0.5, 0.0]);
    }

    #[test]
    fn morph_export_bakes_overlapping_targets_and_preserves_node_motion() {
        let mut scene = morph_fixture(Interpolation::Linear);
        scene
            .execute(Command::SetShapeKeyVertices {
                object_id: ObjectId(1),
                shape_key_id: crate::ShapeKeyId(2),
                vertices: vec![crate::ShapeKeyVertex {
                    vertex_id: ComponentId(5),
                    position: [-1.0, -1.0, 1.1],
                }],
            })
            .unwrap();
        scene
            .execute(Command::SetTransformKeyframe {
                object_id: ObjectId(1),
                keyframe: TransformKeyframe {
                    frame: 24.0,
                    transform: Transform {
                        translation: [3.0, 0.0, 0.0],
                        ..Default::default()
                    },
                    interpolation: Interpolation::Linear,
                },
            })
            .unwrap();
        let (report, root, buffers) = exported_morph_fixture(&scene);
        assert_eq!(report.animation_count, 1);
        assert_eq!(
            root["animations"][0]["channels"].as_array().unwrap().len(),
            3
        );
        assert!(report
            .warnings
            .iter()
            .any(|warning| warning.contains("overlapping authored vertices")));
        assert!(root["meshes"][0].get("weights").is_none());
        assert!(root["meshes"][0]["primitives"][0].get("targets").is_none());
        let positions = read_accessor(
            &root,
            &buffers,
            root["meshes"][0]["primitives"][0]["attributes"]["POSITION"]
                .as_u64()
                .unwrap() as usize,
        )
        .unwrap()
        .values;
        let expected: Vec<_> = scene
            .object(ObjectId(1))
            .unwrap()
            .evaluate_at(EvaluationTarget::Render, 12.0)
            .unwrap()
            .triangles_renderable()
            .unwrap()
            .iter()
            .flat_map(|triangle| triangle.positions.into_iter().flatten())
            .collect();
        assert_eq!(positions, expected);
    }

    #[test]
    fn morph_export_bakes_non_affine_modifiers_but_respects_render_visibility() {
        let mut scene = morph_fixture(Interpolation::Linear);
        scene
            .execute(Command::AddBevel {
                object_id: ObjectId(1),
                name: "Bevel".into(),
                width: 0.1,
                segments: 1,
                profile: 0.5,
                edge_mask: Vec::new(),
                vertex_mask: Vec::new(),
            })
            .unwrap();
        let (report, root, _) = exported_morph_fixture(&scene);
        assert!(report
            .warnings
            .iter()
            .any(|warning| warning.contains("render-visible Bevel")));
        assert!(root["meshes"][0]["primitives"][0].get("targets").is_none());
        let mut modifier = scene.object(ObjectId(1)).unwrap().modifiers[0].clone();
        if let crate::Modifier::Bevel(value) = &mut modifier {
            value.show_render = false;
        }
        scene
            .execute(Command::SetModifier {
                object_id: ObjectId(1),
                modifier,
            })
            .unwrap();
        let (_, root, buffers) = exported_morph_fixture(&scene);
        assert!(weights_channel(&root).is_some());
        assert_morph_positions_match_native(&scene, &root, &buffers, 12.0, &[0.5, 0.5]);
    }
}
