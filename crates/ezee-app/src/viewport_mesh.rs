//! One local geometry snapshot and one uploaded draw per visible object.
//! Exact inputs, rather than scene revision or address, identify disposable previews.
use super::{
    object_matrix, PreselectionElement, PreselectionTarget, Preview, ShadowTriangle, Vertex,
    ViewportNormalDiagnostics, ViewportOverlays,
};
use crate::shadows::Coverage;
use bytemuck::Zeroable;
use eframe::egui_wgpu::wgpu;
use ezee_core::{
    EdgeRef, Material, Mesh, Modifier, ModifierPropertyTrack, Object, ObjectId, Scene, Selection,
    ShapeKey,
};
use glam::{Mat4, Vec3};
use std::collections::BTreeMap;
use wgpu::util::DeviceExt;

/// Infer a session-local active member from selection deltas. A uniquely added
/// member becomes active and remains active while it stays selected. Bulk or
/// ambiguous replacements use a deterministic final member; removing the
/// active member falls back to the remaining final member.
fn infer_active<T: Copy + PartialEq>(
    previous: &[T],
    current: &[T],
    previous_active: Option<T>,
) -> Option<T> {
    if current.is_empty() {
        return None;
    }
    if previous == current {
        return previous_active.or_else(|| current.last().copied());
    }
    if let Some(active) = previous_active.filter(|active| current.contains(active)) {
        let added: Vec<_> = current
            .iter()
            .copied()
            .filter(|member| !previous.contains(member))
            .collect();
        if added.is_empty() {
            return Some(active);
        }
        if added.len() == 1 {
            return added.into_iter().next();
        }
        return current.last().copied();
    }
    let added: Vec<_> = current
        .iter()
        .copied()
        .filter(|member| !previous.contains(member))
        .collect();
    if added.len() == 1 {
        return added.into_iter().next();
    }
    current.last().copied()
}

struct Source {
    boolean_dependency_key: Option<String>,
    mesh: Mesh,
    modifiers: Vec<Modifier>,
    shape_keys: Vec<ShapeKey>,
    modifier_tracks: Vec<ModifierPropertyTrack>,
    frame: f32,
    source_cage: bool,
}

impl Source {
    fn matches(
        &self,
        object: &Object,
        frame: f32,
        source_cage: bool,
        boolean_dependency_key: Option<&str>,
    ) -> bool {
        self.source_cage == source_cage
            && self.boolean_dependency_key.as_deref() == boolean_dependency_key
            && self.mesh == object.mesh
            && (source_cage
                || (self.modifiers == object.modifiers
                    && self.shape_keys == object.shape_keys
                    && self.modifier_tracks == object.modifier_property_tracks
                    && ((object.shape_keys.is_empty()
                        && object.modifier_property_tracks.is_empty())
                        || self.frame == frame)))
    }
}

struct LocalMesh {
    source: Source,
    triangles: Vec<ezee_core::Triangle>,
    edges: Vec<(EdgeRef, [Vec3; 2], Vec<ezee_core::ComponentId>)>,
    normal_face_count: usize,
    normal_corner_count: usize,
}

impl LocalMesh {
    fn build(
        scene: &Scene,
        object: &Object,
        frame: f32,
        source_cage: bool,
        boolean_dependency_key: Option<String>,
    ) -> ezee_core::Result<Self> {
        let mesh = if source_cage {
            object.mesh.clone()
        } else {
            scene.evaluate_object_at(object.id, ezee_core::EvaluationTarget::Viewport, frame)?
        };
        let triangles = mesh.triangles_renderable()?;
        // Resolve edge endpoints once rather than scanning the vertex array per edge.
        let positions: BTreeMap<_, _> = mesh
            .vertices
            .iter()
            .map(|v| (v.id, Vec3::from(v.position)))
            .collect();
        let edges = mesh
            .edges()?
            .into_iter()
            .map(|entry| {
                let edge = entry.edge;
                (
                    edge,
                    [positions[&edge.from], positions[&edge.to]],
                    entry.faces,
                )
            })
            .collect();
        Ok(Self {
            source: Source {
                boolean_dependency_key,
                mesh: object.mesh.clone(),
                modifiers: if source_cage {
                    Vec::new()
                } else {
                    object.modifiers.clone()
                },
                shape_keys: if source_cage {
                    Vec::new()
                } else {
                    object.shape_keys.clone()
                },
                modifier_tracks: if source_cage {
                    Vec::new()
                } else {
                    object.modifier_property_tracks.clone()
                },
                frame,
                source_cage,
            },
            triangles,
            edges,
            normal_face_count: mesh.faces.len(),
            normal_corner_count: mesh.faces.iter().map(|face| face.vertices.len()).sum(),
        })
    }
}

struct DrawInput {
    model: Mat4,
    materials: Vec<Option<Material>>,
    active: bool,
    selected_object: bool,
    faces: Vec<ezee_core::ComponentId>,
    edges: Vec<EdgeRef>,
    active_face: Option<ezee_core::ComponentId>,
    active_edge: Option<EdgeRef>,
    preselection: Option<PreselectionTarget>,
}

struct DrawSelection<'a> {
    active: bool,
    selected_object: bool,
    selection: &'a Selection,
    preselection: Option<PreselectionTarget>,
}

impl DrawInput {
    fn matches(
        &self,
        model: Mat4,
        triangles: &[ezee_core::Triangle],
        object: &Object,
        materials: &BTreeMap<String, Material>,
        draw_selection: DrawSelection<'_>,
    ) -> bool {
        let DrawSelection {
            active,
            selected_object,
            selection,
            preselection,
        } = draw_selection;
        self.model == model
            && self.materials_match(triangles, object, materials)
            && self.active == active
            && self.selected_object == selected_object
            && self.preselection == preselection
            && (!active || (self.faces == selection.faces && self.edges == selection.edges))
    }

    /// Compare the resolved materials without allocating/cloning one material
    /// per triangle. The owned material vector is built only when a draw must
    /// be uploaded; warm viewport updates can reuse the existing GPU buffers.
    fn materials_match(
        &self,
        triangles: &[ezee_core::Triangle],
        object: &Object,
        materials: &BTreeMap<String, Material>,
    ) -> bool {
        self.materials.len() == triangles.len()
            && triangles
                .iter()
                .zip(&self.materials)
                .all(|(triangle, cached)| {
                    let resolved = triangle
                        .material_slot
                        .and_then(|slot| object.material_slots.get(slot as usize))
                        .or(object.material.as_ref())
                        .and_then(|name| materials.get(name));
                    resolved == cached.as_ref()
                })
    }
}

struct Draw {
    input: DrawInput,
    hover_face: Option<ezee_core::ComponentId>,
    hover_edge: Option<EdgeRef>,
    solid: wgpu::Buffer,
    lines: wgpu::Buffer,
    line_count: u32,
    /// Source triangle index and world-space centroid for the blended pass.
    /// Camera changes only reorder these ranges; the vertex buffer stays warm.
    blended_triangles: Vec<(usize, Vec3)>,
}

struct CachedObject {
    local: LocalMesh,
    model: Option<Mat4>,
    shadows: Vec<ShadowTriangle>,
    shadow_materials: Vec<Coverage>,
    shadow_material_indices: Vec<u32>,
    draw: Option<Draw>,
    normals: Option<NormalDraw>,
}

pub(super) const NORMAL_VECTOR_LIMIT: usize = 50_000;
const FACE_NORMAL_COLOR: [f32; 3] = [0.0, 0.9, 1.0];
const CORNER_NORMAL_COLOR: [f32; 3] = [1.0, 0.08, 0.8];

#[derive(Clone, Copy, PartialEq)]
struct NormalInput {
    model: Mat4,
    faces: bool,
    corners: bool,
    length: f32,
    allowance: usize,
}

struct NormalDraw {
    input: NormalInput,
    buffer: wgpu::Buffer,
    count: u32,
}

/// Normal directions are normalized *after* the inverse transpose. A winding
/// vector also needs determinant sign; an authored shading normal does not.
fn transformed_normal(normal_matrix: Mat4, mirrored: bool, normal: Vec3, winding: bool) -> Vec3 {
    let transformed = normal_matrix.transform_vector3(normal);
    let direction = transformed.normalize_or_zero();
    if winding && mirrored {
        -direction
    } else {
        direction
    }
}

/// Triangles preserve each polygon's fan order: the first triangle supplies
/// corners 0..2 and every later triangle supplies exactly its final corner.
/// This retains split corner normals and avoids duplicating fan diagonals.
/// Triangle.normal comes from core's whole-polygon double-precision Newell
/// sum, including nonplanar evaluated faces; it is not a fan-triangle normal.
fn normal_vertices(triangles: &[ezee_core::Triangle], input: NormalInput) -> Vec<Vertex> {
    let mut vertices = Vec::with_capacity(input.allowance * 2);
    let normal_matrix = input.model.inverse().transpose();
    let mirrored = input.model.determinant() < 0.0;
    let mut emit = |origin: Vec3, normal: Vec3, winding: bool, color| {
        if vertices.len() / 2 >= input.allowance {
            return;
        }
        let origin = input.model.transform_point3(origin);
        let direction = transformed_normal(normal_matrix, mirrored, normal, winding);
        if origin.is_finite() && direction.is_finite() && direction.length_squared() > 0.0 {
            vertices.extend([
                line_vertex(origin, color),
                line_vertex(origin + direction * input.length, color),
            ]);
        }
    };
    let mut face_count = 0;
    if input.faces {
        let mut first = 0;
        while first < triangles.len() && face_count < input.allowance {
            let triangle = &triangles[first];
            let mut end = first + 1;
            let mut center = triangle
                .positions
                .iter()
                .map(|p| Vec3::from(*p))
                .sum::<Vec3>();
            while end < triangles.len() && triangles[end].face == triangle.face {
                center += Vec3::from(triangles[end].positions[2]);
                end += 1;
            }
            emit(
                center / (end - first + 2) as f32,
                Vec3::from(triangle.normal),
                true,
                FACE_NORMAL_COLOR,
            );
            first = end;
            face_count += 1;
        }
    }
    if input.corners {
        let mut previous = None;
        // Only the first bounded prefix is inspected when the corner budget
        // is exhausted; large scenes never allocate an unbounded diagnostic.
        let mut count = face_count;
        for triangle in triangles {
            if count >= input.allowance {
                break;
            }
            let first = if previous == Some(triangle.face) {
                2
            } else {
                0
            };
            for corner in first..3 {
                if count >= input.allowance {
                    break;
                }
                emit(
                    Vec3::from(triangle.positions[corner]),
                    Vec3::from(triangle.normals[corner]),
                    false,
                    CORNER_NORMAL_COLOR,
                );
                count += 1;
            }
            previous = Some(triangle.face);
        }
    }
    vertices
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub(super) struct CacheStats {
    pub local_builds: usize,
    pub draw_uploads: usize,
    pub world_updates: usize,
    pub normal_uploads: usize,
}

pub(super) struct MeshCache {
    objects: BTreeMap<ObjectId, CachedObject>,
    project: Option<uuid::Uuid>,
    selected_vertices: BTreeMap<ObjectId, Vec<ezee_core::ComponentId>>,
    selected_faces: BTreeMap<ObjectId, Vec<ezee_core::ComponentId>>,
    selected_edges: BTreeMap<ObjectId, Vec<EdgeRef>>,
    active_vertices: BTreeMap<ObjectId, Option<ezee_core::ComponentId>>,
    active_faces: BTreeMap<ObjectId, Option<ezee_core::ComponentId>>,
    active_edges: BTreeMap<ObjectId, Option<EdgeRef>>,
    grid: wgpu::Buffer,
    grid_count: u32,
    axes: wgpu::Buffer,
    axes_count: u32,
    floor: wgpu::Buffer,
    floor_count: u32,
    pub shadows_dirty: bool,
    pub normal_status: String,
    #[cfg(test)]
    pub stats: CacheStats,
}

impl MeshCache {
    pub fn new(device: &wgpu::Device) -> Self {
        let mut grid = Vec::new();
        let mut axes = Vec::new();
        for i in -20..=20 {
            let x = i as f32;
            if i == 0 {
                axes.extend([
                    line_vertex(Vec3::new(-20.0, 0.0, 0.0), [0.24, 0.09, 0.08]),
                    line_vertex(Vec3::new(20.0, 0.0, 0.0), [0.24, 0.09, 0.08]),
                    line_vertex(Vec3::new(0.0, -20.0, 0.0), [0.08, 0.21, 0.12]),
                    line_vertex(Vec3::new(0.0, 20.0, 0.0), [0.08, 0.21, 0.12]),
                ]);
            } else {
                let color = [0.045, 0.052, 0.065];
                grid.extend([
                    line_vertex(Vec3::new(-20.0, x, 0.0), color),
                    line_vertex(Vec3::new(20.0, x, 0.0), color),
                    line_vertex(Vec3::new(x, -20.0, 0.0), color),
                    line_vertex(Vec3::new(x, 20.0, 0.0), color),
                ]);
            }
        }
        let floor_color = [0.065, 0.075, 0.09];
        let corners = [
            Vec3::new(-20.0, -20.0, 0.0),
            Vec3::new(20.0, -20.0, 0.0),
            Vec3::new(20.0, 20.0, 0.0),
            Vec3::new(-20.0, 20.0, 0.0),
        ];
        let mut floor = Vec::with_capacity(8);
        for (a, b) in corners
            .iter()
            .copied()
            .zip(corners.iter().copied().cycle().skip(1))
            .take(4)
        {
            floor.extend([line_vertex(a, floor_color), line_vertex(b, floor_color)]);
        }
        Self {
            objects: BTreeMap::new(),
            project: None,
            selected_vertices: BTreeMap::new(),
            selected_faces: BTreeMap::new(),
            selected_edges: BTreeMap::new(),
            active_vertices: BTreeMap::new(),
            active_faces: BTreeMap::new(),
            active_edges: BTreeMap::new(),
            grid: vertex_buffer(device, "viewport grid", &grid)
                .expect("fixed grid fits GPU buffer"),
            grid_count: grid.len() as u32,
            axes: vertex_buffer(device, "viewport axes", &axes).expect("fixed axes fit GPU buffer"),
            axes_count: axes.len() as u32,
            floor: vertex_buffer(device, "viewport floor guide", &floor)
                .expect("fixed floor guide fits GPU buffer"),
            floor_count: floor.len() as u32,
            shadows_dirty: true,
            normal_status: String::new(),
            #[cfg(test)]
            stats: CacheStats::default(),
        }
    }

    pub fn update(
        &mut self,
        device: &wgpu::Device,
        scene: &Scene,
        preview: Preview<'_>,
        source_cage: bool,
        shadows_supported: bool,
        preselection: Option<PreselectionTarget>,
    ) -> ezee_core::Result<()> {
        if self.project != Some(scene.project_id) {
            self.objects.clear();
            self.selected_vertices.clear();
            self.selected_faces.clear();
            self.selected_edges.clear();
            self.active_vertices.clear();
            self.active_faces.clear();
            self.active_edges.clear();
            self.project = Some(scene.project_id);
            self.shadows_dirty = true;
        }
        let count = self.objects.len();
        self.objects
            .retain(|id, _| scene.objects().get(id).is_some_and(|o| !o.hidden));
        self.selected_faces
            .retain(|id, _| scene.objects().get(id).is_some_and(|o| !o.hidden));
        self.selected_vertices
            .retain(|id, _| scene.objects().get(id).is_some_and(|o| !o.hidden));
        self.selected_edges
            .retain(|id, _| scene.objects().get(id).is_some_and(|o| !o.hidden));
        self.active_faces
            .retain(|id, _| scene.objects().get(id).is_some_and(|o| !o.hidden));
        self.active_vertices
            .retain(|id, _| scene.objects().get(id).is_some_and(|o| !o.hidden));
        self.active_edges
            .retain(|id, _| scene.objects().get(id).is_some_and(|o| !o.hidden));
        self.shadows_dirty |= count != self.objects.len();
        let materials = scene.materials_at(scene.current_frame)?;
        let material_indices: BTreeMap<_, _> = materials
            .keys()
            .enumerate()
            .map(|(i, name)| (name.as_str(), i as u32))
            .collect();
        for object in scene.objects().values().filter(|o| !o.hidden) {
            let model = object_matrix(object, scene.current_frame, preview)?;
            let boolean_dependency_key = if !source_cage
                && object
                    .modifiers
                    .iter()
                    .any(|modifier| matches!(modifier, Modifier::Boolean(_)))
            {
                Some(scene.evaluation_key_at(
                    object.id,
                    ezee_core::EvaluationTarget::Viewport,
                    scene.current_frame,
                )?)
            } else {
                None
            };
            let entry = match self.objects.entry(object.id) {
                std::collections::btree_map::Entry::Vacant(entry) => {
                    let local = LocalMesh::build(
                        scene,
                        object,
                        scene.current_frame,
                        source_cage,
                        boolean_dependency_key.clone(),
                    )?;
                    #[cfg(test)]
                    {
                        self.stats.local_builds += 1;
                    }
                    entry.insert(CachedObject {
                        local,
                        model: None,
                        shadows: Vec::new(),
                        shadow_materials: Vec::new(),
                        shadow_material_indices: Vec::new(),
                        draw: None,
                        normals: None,
                    })
                }
                std::collections::btree_map::Entry::Occupied(entry) => {
                    let entry = entry.into_mut();
                    if !entry.local.source.matches(
                        object,
                        scene.current_frame,
                        source_cage,
                        boolean_dependency_key.as_deref(),
                    ) {
                        let local = LocalMesh::build(
                            scene,
                            object,
                            scene.current_frame,
                            source_cage,
                            boolean_dependency_key.clone(),
                        )?;
                        entry.local = local;
                        entry.model = None;
                        entry.draw = None;
                        entry.normals = None;
                        #[cfg(test)]
                        {
                            self.stats.local_builds += 1;
                        }
                    }
                    entry
                }
            };
            let shadow_material_indices: Vec<_> = entry
                .local
                .triangles
                .iter()
                .map(|triangle| {
                    triangle
                        .material_slot
                        .and_then(|slot| object.material_slots.get(slot as usize))
                        .or(object.material.as_ref())
                        .and_then(|name| material_indices.get(name.as_str()))
                        .copied()
                        .unwrap_or(u32::MAX)
                })
                .collect();
            let shadow_materials: Vec<_> = entry
                .local
                .triangles
                .iter()
                .map(|triangle| {
                    triangle
                        .material_slot
                        .and_then(|slot| object.material_slots.get(slot as usize))
                        .or(object.material.as_ref())
                        .and_then(|name| materials.get(name))
                        .map(|m| Coverage::from_material(Some(m)))
                        .unwrap_or_else(|| Coverage::from_material(None))
                })
                .collect();
            if entry.model != Some(model)
                || entry.shadow_materials != shadow_materials
                || entry.shadow_material_indices != shadow_material_indices
            {
                entry.shadows = if shadows_supported {
                    entry
                        .local
                        .triangles
                        .iter()
                        .zip(&shadow_materials)
                        .zip(&shadow_material_indices)
                        .filter_map(|((triangle, material), material_index)| {
                            let keep = match material.mode {
                                1 => true,
                                0 => material.opacity >= 0.5,
                                _ => material.opacity > 0.0 && material.transmission < 1.0,
                            };
                            keep.then(|| {
                                ShadowTriangle::new(
                                    triangle
                                        .positions
                                        .map(|p| model.transform_point3(Vec3::from(p)).to_array()),
                                )
                                .with_material(
                                    triangle.uv0,
                                    *material,
                                    *material_index,
                                )
                            })
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                entry.model = Some(model);
                entry.shadow_materials = shadow_materials;
                entry.shadow_material_indices = shadow_material_indices;
                self.shadows_dirty = true;
                #[cfg(test)]
                {
                    self.stats.world_updates += 1;
                }
            }
            let selection = scene.selection();
            let active = selection.active_object == Some(object.id);
            let selected_object = scene.selected_objects().contains(&object.id);
            let current_faces: &[ezee_core::ComponentId] =
                if active { &selection.faces } else { &[] };
            let current_edges: &[EdgeRef] = if active { &selection.edges } else { &[] };
            let current_vertices: &[ezee_core::ComponentId] =
                if active { &selection.vertices } else { &[] };
            let active_vertex = infer_active(
                self.selected_vertices
                    .get(&object.id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
                current_vertices,
                self.active_vertices.get(&object.id).copied().flatten(),
            );
            let active_face = infer_active(
                self.selected_faces
                    .get(&object.id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
                current_faces,
                self.active_faces.get(&object.id).copied().flatten(),
            );
            let active_edge = infer_active(
                self.selected_edges
                    .get(&object.id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
                current_edges,
                self.active_edges.get(&object.id).copied().flatten(),
            );
            self.selected_faces
                .insert(object.id, current_faces.to_vec());
            self.selected_edges
                .insert(object.id, current_edges.to_vec());
            self.selected_vertices
                .insert(object.id, current_vertices.to_vec());
            self.active_vertices.insert(object.id, active_vertex);
            self.active_faces.insert(object.id, active_face);
            self.active_edges.insert(object.id, active_edge);
            let hover_face = preselection
                .and_then(|target| (target.object == object.id).then_some(target.element));
            let hover_face = match hover_face {
                Some(PreselectionElement::Face(face)) => Some(face),
                _ => None,
            };
            let hover_edge = preselection
                .and_then(|target| (target.object == object.id).then_some(target.element));
            let hover_edge = match hover_edge {
                Some(PreselectionElement::Edge(edge)) => Some(edge),
                _ => None,
            };
            if entry.draw.as_ref().is_some_and(|d| {
                d.input.matches(
                    model,
                    &entry.local.triangles,
                    object,
                    &materials,
                    DrawSelection {
                        active,
                        selected_object,
                        selection,
                        preselection,
                    },
                ) && d.input.active_face == active_face
                    && d.input.active_edge == active_edge
                    && d.hover_face == hover_face
                    && d.hover_edge == hover_edge
            }) {
                continue;
            }
            let resolved_materials: Vec<Option<Material>> = entry
                .local
                .triangles
                .iter()
                .map(|triangle| {
                    triangle
                        .material_slot
                        .and_then(|slot| object.material_slots.get(slot as usize))
                        .or(object.material.as_ref())
                        .and_then(|name| materials.get(name))
                        .cloned()
                })
                .collect();
            let normal_matrix = model.inverse().transpose();
            let mut solid = Vec::with_capacity(entry.local.triangles.len() * 3);
            let mut blended_triangles = Vec::new();
            for (triangle_index, (triangle, material)) in entry
                .local
                .triangles
                .iter()
                .zip(&resolved_materials)
                .enumerate()
            {
                let selected = active && selection.faces.contains(&triangle.face);
                let is_active_face = selected && active_face == Some(triangle.face);
                let is_preselected_face = hover_face == Some(triangle.face);
                let is_selected_object = selected_object && !active;
                let color = material.as_ref().map_or([0.28, 0.4, 0.47], |m| {
                    [m.base_color[0], m.base_color[1], m.base_color[2]]
                });
                for (i, p) in triangle.positions.iter().enumerate() {
                    solid.push(Vertex {
                        position: model.transform_point3(Vec3::from(*p)).to_array(),
                        normal: normal_matrix
                            .transform_vector3(Vec3::from(triangle.normals[i]))
                            .normalize()
                            .to_array(),
                        color: if is_active_face {
                            [1.0, 0.78, 0.12]
                        } else if is_preselected_face {
                            [0.18, 0.86, 1.0]
                        } else if selected {
                            [0.85, 0.32, 0.065]
                        } else if is_selected_object {
                            [0.22, 0.65, 0.76]
                        } else {
                            color
                        },
                        metallic: material.as_ref().map_or(0.0, |m| m.metallic),
                        roughness: material.as_ref().map_or(0.45, |m| m.roughness),
                        emission: material.as_ref().map_or([0.0; 3], |m| {
                            m.emission_color.map(|v| v * m.emission_strength)
                        }),
                        ambient_occlusion: material.as_ref().map_or(1.0, |m| m.ambient_occlusion),
                        uv0: triangle.uv0.map_or([0.0; 2], |uv| uv[i]),
                        has_uv0: if selected {
                            if triangle.uv0.is_some() {
                                -1.0
                            } else {
                                -0.25
                            }
                        } else if triangle.uv0.is_some() {
                            1.0
                        } else {
                            0.0
                        },
                        opacity: material.as_ref().map_or(1.0, |m| m.base_color[3]),
                        normal_scale: material.as_ref().map_or(1.0, |m| m.normal_scale),
                        height_scale: material.as_ref().map_or(0.05, |m| m.height_scale),
                        blend_mode: material.as_ref().map_or(0.0, |m| match m.blend_mode {
                            ezee_core::MaterialBlendMode::AlphaMask => 0.0,
                            ezee_core::MaterialBlendMode::Opaque => 1.0,
                            ezee_core::MaterialBlendMode::Blend => 2.0,
                        }),
                        transmission: material.as_ref().map_or(0.0, |m| m.transmission),
                    });
                }
                if material
                    .as_ref()
                    .is_some_and(|m| m.blend_mode == ezee_core::MaterialBlendMode::Blend)
                {
                    let center = solid[solid.len() - 3..]
                        .iter()
                        .map(|v| Vec3::from(v.position) / 3.0)
                        .sum();
                    blended_triangles.push((triangle_index, center));
                }
            }
            let mut lines = Vec::with_capacity(entry.local.edges.len() * 2);
            for (edge, points, faces) in &entry.local.edges {
                let color = if hover_edge == Some(*edge) {
                    [0.18, 0.86, 1.0]
                } else if active && active_edge == Some(*edge) {
                    [1.0, 0.78, 0.12]
                } else if active && selection.edges.contains(edge) {
                    [0.25, 1.0, 0.7]
                } else if active && active_face.is_some_and(|face| faces.contains(&face)) {
                    [1.0, 0.78, 0.12]
                } else if active && faces.iter().any(|face| selection.faces.contains(face)) {
                    [0.85, 0.32, 0.065]
                } else if active {
                    [0.65, 0.23, 0.05]
                } else {
                    [0.015, 0.02, 0.027]
                };
                lines.extend(points.map(|p| line_vertex(model.transform_point3(p), color)));
            }
            entry.draw = Some(Draw {
                input: DrawInput {
                    model,
                    materials: resolved_materials,
                    active,
                    selected_object,
                    faces: if active {
                        selection.faces.clone()
                    } else {
                        Vec::new()
                    },
                    edges: if active {
                        selection.edges.clone()
                    } else {
                        Vec::new()
                    },
                    active_face,
                    active_edge,
                    preselection,
                },
                hover_face,
                hover_edge,
                solid: vertex_buffer(device, "cached scene triangles", &solid)?,
                lines: vertex_buffer(device, "cached scene edges", &lines)?,
                line_count: lines.len() as u32,
                blended_triangles,
            });
            #[cfg(test)]
            {
                self.stats.draw_uploads += 1;
            }
        }
        Ok(())
    }

    pub fn shadow_triangles(&self) -> Vec<ShadowTriangle> {
        self.objects
            .values()
            .flat_map(|o| o.shadows.iter().copied())
            .collect()
    }

    /// Diagnostics allocate only on local-geometry, transform, length, toggle,
    /// or deterministic budget changes. Camera/material/selection are absent
    /// from the key. Disabled diagnostics do no vector work or uploads.
    pub fn update_normals(
        &mut self,
        device: &wgpu::Device,
        settings: ViewportNormalDiagnostics,
    ) -> ezee_core::Result<()> {
        if !settings.enabled() {
            return Ok(());
        }
        let budget = NORMAL_VECTOR_LIMIT.min(
            (device.limits().max_buffer_size / (2 * std::mem::size_of::<Vertex>()) as u64) as usize,
        );
        let mut remaining = budget;
        let mut total = 0usize;
        let mut shown = 0usize;
        for object in self.objects.values_mut() {
            let wanted = if settings.faces {
                object.local.normal_face_count
            } else {
                0
            } + if settings.corners {
                object.local.normal_corner_count
            } else {
                0
            };
            total = total.saturating_add(wanted);
            let allowance = wanted.min(remaining);
            remaining -= allowance;
            if allowance == 0 {
                object.normals = None;
                continue;
            }
            let input = NormalInput {
                model: object.model.unwrap_or(Mat4::IDENTITY),
                faces: settings.faces,
                corners: settings.corners,
                length: settings.world_length(),
                allowance,
            };
            if object
                .normals
                .as_ref()
                .is_none_or(|draw| draw.input != input)
            {
                let vertices = normal_vertices(&object.local.triangles, input);
                object.normals = Some(NormalDraw {
                    input,
                    buffer: vertex_buffer(device, "cached viewport normals", &vertices)?,
                    count: vertices.len() as u32,
                });
                #[cfg(test)]
                {
                    self.stats.normal_uploads += 1;
                }
            }
            shown += object
                .normals
                .as_ref()
                .map_or(0, |draw| draw.count as usize / 2);
        }
        self.normal_status = if total > budget {
            format!("Normals: {shown} of {total} vectors · display limited to {budget}; hide objects or disable a normal type")
        } else {
            format!(
                "Normals: {shown} vectors · cyan faces / magenta corners · length in world units"
            )
        };
        Ok(())
    }

    pub fn normal_draws(&self) -> impl Iterator<Item = (&wgpu::Buffer, u32)> {
        self.objects.values().filter_map(|object| {
            object
                .normals
                .as_ref()
                .map(|draw| (&draw.buffer, draw.count))
        })
    }

    pub(super) fn active_vertex_for(&self, object: ObjectId) -> Option<ezee_core::ComponentId> {
        self.active_vertices.get(&object).copied().flatten()
    }

    /// Bind each contiguous face-material run, including alpha textures on
    /// meshes with several slots. Existing vertex buffers remain unchanged.
    pub fn material_draws(
        &self,
    ) -> impl Iterator<Item = (&wgpu::Buffer, std::ops::Range<u32>, Option<&Material>)> {
        let mut draws = Vec::new();
        for object in self.objects.values() {
            if let Some(draw) = &object.draw {
                let mut first = 0;
                while first < draw.input.materials.len() {
                    let material = draw.input.materials[first].as_ref();
                    let mut end = first + 1;
                    while end < draw.input.materials.len()
                        && draw.input.materials[end].as_ref() == material
                    {
                        end += 1;
                    }
                    draws.push((&draw.solid, first as u32 * 3..end as u32 * 3, material));
                    first = end;
                }
            }
        }
        draws.into_iter()
    }

    /// Sort blended triangles globally back-to-front in camera space. Stable
    /// object/source-index tie breaks keep coplanar draws deterministic. This
    /// is a centroid approximation; intersecting polygons need a more general
    /// order-independent transparency path.
    pub fn blended_draws(
        &self,
        eye: Vec3,
        forward: Vec3,
    ) -> impl Iterator<Item = (&wgpu::Buffer, std::ops::Range<u32>, Option<&Material>)> {
        let mut draws = Vec::new();
        for (id, object) in &self.objects {
            if let Some(draw) = &object.draw {
                for (index, center) in &draw.blended_triangles {
                    draws.push((
                        (*center - eye).dot(forward),
                        *id,
                        *index,
                        &draw.solid,
                        draw.input.materials[*index].as_ref(),
                    ));
                }
            }
        }
        draws.sort_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
        });
        draws.into_iter().map(|(_, _, index, buffer, material)| {
            let first = index as u32 * 3;
            (buffer, first..first + 3, material)
        })
    }

    pub fn line_draws(
        &self,
        overlays: ViewportOverlays,
    ) -> impl Iterator<Item = (&wgpu::Buffer, u32)> {
        let mut draws = Vec::with_capacity(4 + self.objects.len());
        if overlays.floor {
            draws.push((&self.floor, self.floor_count));
        }
        if overlays.grid {
            draws.push((&self.grid, self.grid_count));
        }
        if overlays.axes {
            draws.push((&self.axes, self.axes_count));
        }
        draws.extend(
            self.objects
                .values()
                .filter_map(|o| o.draw.as_ref().map(|d| (&d.lines, d.line_count))),
        );
        draws.into_iter()
    }

    /// Return only object topology lines for optional session-local effects.
    /// Guides remain controlled by [`ViewportOverlays`] and are never
    /// duplicated by the cavity/outline pass.
    pub fn object_line_draws(&self) -> impl Iterator<Item = (&wgpu::Buffer, u32)> {
        self.objects
            .values()
            .filter_map(|o| o.draw.as_ref().map(|d| (&d.lines, d.line_count)))
    }
}

fn line_vertex(position: Vec3, color: [f32; 3]) -> Vertex {
    Vertex {
        position: position.to_array(),
        normal: [0.0, 0.0, 1.0],
        color,
        metallic: 0.0,
        roughness: 0.5,
        emission: [0.0; 3],
        ambient_occlusion: 1.0,
        uv0: [0.0; 2],
        has_uv0: 0.0,
        opacity: 1.0,
        normal_scale: 1.0,
        height_scale: 0.05,
        blend_mode: 1.0,
        transmission: 0.0,
    }
}

fn vertex_buffer(
    device: &wgpu::Device,
    label: &str,
    vertices: &[Vertex],
) -> ezee_core::Result<wgpu::Buffer> {
    let bytes = std::mem::size_of_val(vertices).max(std::mem::size_of::<Vertex>()) as u64;
    if bytes > device.limits().max_buffer_size || vertices.len() > u32::MAX as usize {
        return Err(ezee_core::EzeeError::InvalidArgument(
            "viewport geometry exceeds this GPU's vertex-buffer limit".into(),
        ));
    }
    let empty = Vertex::zeroed();
    Ok(
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: if vertices.is_empty() {
                bytemuck::bytes_of(&empty)
            } else {
                bytemuck::cast_slice(vertices)
            },
            usage: wgpu::BufferUsages::VERTEX,
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ezee_core::{Command, ComponentId, ObjectId};

    fn diagnostic_triangle() -> ezee_core::Triangle {
        ezee_core::Triangle {
            positions: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            normal: Vec3::ONE.normalize().to_array(),
            normals: [Vec3::new(1.0, 0.0, 1.0).normalize().to_array(); 3],
            face: ComponentId(4),
            material_slot: None,
            uv0: None,
        }
    }

    fn ray(vertices: &[Vertex], index: usize) -> (Vec3, Vec3) {
        let origin = Vec3::from(vertices[index * 2].position);
        (
            origin,
            Vec3::from(vertices[index * 2 + 1].position) - origin,
        )
    }

    #[test]
    fn normal_diagnostics_transform_winding_and_authored_corners_independently() {
        let triangle = diagnostic_triangle();
        let model = Mat4::from_scale(Vec3::new(-2.0, 3.0, 4.0));
        let vertices = normal_vertices(
            std::slice::from_ref(&triangle),
            NormalInput {
                model,
                faces: true,
                corners: true,
                length: 0.7,
                allowance: 20,
            },
        );
        assert_eq!(vertices.len(), 8);
        let [a, b, c] = triangle
            .positions
            .map(|p| model.transform_point3(Vec3::from(p)));
        let (center, face_ray) = ray(&vertices, 0);
        assert!(center.abs_diff_eq((a + b + c) / 3.0, 1e-6));
        assert!(face_ray
            .normalize()
            .abs_diff_eq((b - a).cross(c - a).normalize(), 1e-6));
        let (corner, corner_ray) = ray(&vertices, 1);
        assert_eq!(corner, a);
        let expected_corner = Vec3::new(-0.5, 0.0, 0.25).normalize();
        assert!(corner_ray.normalize().abs_diff_eq(expected_corner, 1e-6));
        for index in 0..4 {
            assert!((ray(&vertices, index).1.length() - 0.7).abs() < 1e-6);
        }
        assert_ne!(face_ray.normalize(), corner_ray.normalize());
    }

    #[test]
    fn normal_diagnostics_keep_polygon_centers_split_corners_and_bounded_prefix() {
        let mut a = diagnostic_triangle();
        a.positions = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0]];
        a.normal = [0.0, 0.0, 1.0];
        a.normals = [[0.0, 0.0, 1.0]; 3];
        let mut b = a.clone();
        b.positions = [a.positions[0], a.positions[2], [0.0, 2.0, 0.0]];
        b.normals[2] = [1.0, 0.0, 0.0];
        let input = NormalInput {
            model: Mat4::IDENTITY,
            faces: true,
            corners: true,
            length: 0.5,
            allowance: 20,
        };
        let triangles = [a, b];
        let vertices = normal_vertices(&triangles, input);
        assert_eq!(
            vertices.len(),
            10,
            "one face and four unique polygon corners"
        );
        assert_eq!(ray(&vertices, 0).0, Vec3::new(1.0, 1.0, 0.0));
        assert_eq!(
            ray(&vertices, 4),
            (Vec3::new(0.0, 2.0, 0.0), Vec3::new(0.5, 0.0, 0.0))
        );
        assert_eq!(
            normal_vertices(
                &triangles,
                NormalInput {
                    allowance: 2,
                    ..input
                }
            )
            .len(),
            4
        );
        assert!(normal_vertices(
            &triangles,
            NormalInput {
                allowance: 0,
                ..input
            }
        )
        .is_empty());
    }

    #[test]
    fn normal_diagnostics_nonplanar_face_uses_whole_polygon_winding() {
        let mut mesh = cube().mesh;
        mesh.vertices[0].position[2] += 0.3;
        let triangles = mesh.triangles_renderable().unwrap();
        let input = NormalInput {
            model: Mat4::IDENTITY,
            faces: true,
            corners: false,
            length: 1.0,
            allowance: 50,
        };
        let vertices = normal_vertices(&triangles, input);
        for (index, face) in mesh.faces.iter().enumerate() {
            let points: Vec<_> = face
                .vertices
                .iter()
                .map(|id| Vec3::from(mesh.vertices.iter().find(|v| v.id == *id).unwrap().position))
                .collect();
            let origin = points[0];
            let area = (1..points.len() - 1)
                .map(|i| (points[i] - origin).cross(points[i + 1] - origin))
                .sum::<Vec3>()
                .normalize();
            assert!(ray(&vertices, index).1.normalize().abs_diff_eq(area, 1e-6));
        }
    }

    fn cube() -> Object {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Material cache".into(),
                size: 2.0,
            })
            .unwrap();
        scene.object(ObjectId(1)).unwrap().clone()
    }

    #[test]
    fn draw_input_reuses_materials_and_detects_changed_material_properties() {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Material cache".into(),
                size: 2.0,
            })
            .unwrap();
        scene
            .execute(Command::CreateMaterial {
                material: Material {
                    name: "Warm material".into(),
                    metallic: 0.37,
                    ..Material::default()
                },
            })
            .unwrap();
        scene
            .execute(Command::AssignMaterial {
                object_id: ObjectId(1),
                material: "Warm material".into(),
            })
            .unwrap();
        let object = scene.object(ObjectId(1)).unwrap();
        let triangles = object.mesh.triangles_renderable().unwrap();
        let materials = scene.materials_at(scene.current_frame).unwrap();
        let cached = materials.get("Warm material").cloned();
        let input = DrawInput {
            model: Mat4::IDENTITY,
            materials: vec![cached; triangles.len()],
            active: false,
            selected_object: false,
            faces: Vec::new(),
            edges: Vec::new(),
            active_face: None,
            active_edge: None,
            preselection: None,
        };
        let selection = Selection::default();
        assert!(input.matches(
            Mat4::IDENTITY,
            &triangles,
            object,
            &materials,
            DrawSelection {
                active: false,
                selected_object: false,
                selection: &selection,
                preselection: None
            },
        ));
        let mut changed = materials.clone();
        changed.get_mut("Warm material").unwrap().metallic = 0.38;
        assert!(!input.matches(
            Mat4::IDENTITY,
            &triangles,
            object,
            &changed,
            DrawSelection {
                active: false,
                selected_object: false,
                selection: &selection,
                preselection: None
            },
        ));
    }

    #[test]
    fn draw_input_preserves_face_slot_and_fallback_resolution() {
        let mut object = cube();
        object.material = Some("Fallback".into());
        object.material_slots = vec!["Slotted".into(), "Missing".into(), "Fallback".into()];
        let fallback = Material {
            name: "Fallback".into(),
            roughness: 0.71,
            ..Material::default()
        };
        let slotted = Material {
            name: "Slotted".into(),
            roughness: 0.29,
            ..Material::default()
        };
        let mut materials = BTreeMap::from([
            (fallback.name.clone(), fallback.clone()),
            (slotted.name.clone(), slotted.clone()),
        ]);
        let mut triangles = object.mesh.triangles_renderable().unwrap();
        triangles.truncate(5);
        for (triangle, slot) in
            triangles
                .iter_mut()
                .zip([None, Some(0), Some(1), Some(u32::MAX), Some(2)])
        {
            triangle.material_slot = slot;
        }
        let input = DrawInput {
            model: Mat4::IDENTITY,
            materials: vec![
                Some(fallback.clone()),
                Some(slotted),
                None,
                Some(fallback.clone()),
                Some(fallback),
            ],
            active: false,
            selected_object: false,
            faces: Vec::new(),
            edges: Vec::new(),
            active_face: None,
            active_edge: None,
            preselection: None,
        };
        assert!(input.matches(
            Mat4::IDENTITY,
            &triangles,
            &object,
            &materials,
            DrawSelection {
                active: false,
                selected_object: false,
                selection: &Selection::default(),
                preselection: None
            },
        ));
        // A slot whose name is unresolved stays clay; an out-of-range slot
        // falls back to the object's material before the map lookup.
        materials.insert(
            "Missing".into(),
            Material {
                name: "Missing".into(),
                ..Material::default()
            },
        );
        assert!(!input.materials_match(&triangles, &object, &materials));
        materials.remove("Missing");
        object.material_slots[0] = "Fallback".into();
        assert!(!input.materials_match(&triangles, &object, &materials));
    }

    #[test]
    fn draw_input_preserves_clay_for_absent_materials_and_checks_triangle_count() {
        let mut object = cube();
        let triangles = object.mesh.triangles_renderable().unwrap();
        let mut materials = BTreeMap::new();
        let input = DrawInput {
            model: Mat4::IDENTITY,
            materials: vec![None; triangles.len()],
            active: false,
            selected_object: false,
            faces: Vec::new(),
            edges: Vec::new(),
            active_face: None,
            active_edge: None,
            preselection: None,
        };
        assert!(input.materials_match(&triangles, &object, &materials));
        object.material = Some("Not yet present".into());
        assert!(input.materials_match(&triangles, &object, &materials));
        assert!(!input.materials_match(&triangles[..triangles.len() - 1], &object, &materials));
        materials.insert(
            "Not yet present".into(),
            Material {
                name: "Not yet present".into(),
                ..Material::default()
            },
        );
        assert!(!input.materials_match(&triangles, &object, &materials));
    }

    #[test]
    fn draw_input_invalidates_transforms_and_active_face_or_edge_selection() {
        let object = cube();
        let triangles = object.mesh.triangles_renderable().unwrap();
        let materials = BTreeMap::new();
        let selection = Selection {
            active_object: Some(object.id),
            vertices: vec![ComponentId(1)],
            faces: vec![triangles[0].face],
            edges: vec![EdgeRef::new(ComponentId(1), ComponentId(2)).unwrap()],
        };
        let mut input = DrawInput {
            model: Mat4::IDENTITY,
            materials: vec![None; triangles.len()],
            active: true,
            selected_object: true,
            faces: selection.faces.clone(),
            edges: selection.edges.clone(),
            active_face: selection.faces.last().copied(),
            active_edge: selection.edges.last().copied(),
            preselection: None,
        };
        let matches = |input: &DrawInput, model, active, selection: &Selection| {
            input.matches(
                model,
                &triangles,
                &object,
                &materials,
                DrawSelection {
                    active,
                    selected_object: true,
                    selection,
                    preselection: None,
                },
            )
        };
        assert!(matches(&input, Mat4::IDENTITY, true, &selection));
        assert!(!matches(
            &input,
            Mat4::from_translation(Vec3::X),
            true,
            &selection,
        ));
        assert!(!matches(&input, Mat4::IDENTITY, false, &selection));
        let mut changed = selection.clone();
        changed.faces.clear();
        assert!(!matches(&input, Mat4::IDENTITY, true, &changed));
        changed = selection.clone();
        changed.edges.clear();
        assert!(!matches(&input, Mat4::IDENTITY, true, &changed));
        changed = selection.clone();
        changed.vertices.clear();
        assert!(matches(&input, Mat4::IDENTITY, true, &changed));
        input.active = false;
        input.faces.clear();
        input.edges.clear();
        assert!(matches(&input, Mat4::IDENTITY, false, &selection));
        assert!(matches(
            &input,
            Mat4::IDENTITY,
            false,
            &Selection::default(),
        ));
    }

    #[test]
    fn active_component_representatives_are_stable_and_distinct_from_selection_sets() {
        let first = EdgeRef::new(ComponentId(2), ComponentId(5)).unwrap();
        let second = EdgeRef::new(ComponentId(3), ComponentId(8)).unwrap();
        let selection = Selection {
            vertices: vec![ComponentId(1), ComponentId(4)],
            edges: vec![first, second],
            faces: vec![ComponentId(10), ComponentId(22)],
            ..Selection::default()
        };
        assert_eq!(
            infer_active::<ComponentId>(&[], &selection.faces, None),
            Some(ComponentId(22))
        );
        assert_eq!(
            infer_active::<EdgeRef>(&[], &selection.edges, None),
            Some(second)
        );
        let mut changed = selection.clone();
        changed.faces.pop();
        changed.edges.pop();
        assert_eq!(
            infer_active(&selection.faces, &changed.faces, Some(ComponentId(22))),
            Some(ComponentId(10))
        );
        assert_eq!(
            infer_active(&selection.edges, &changed.edges, Some(second)),
            Some(first)
        );
        let added = vec![ComponentId(10), ComponentId(22), ComponentId(30)];
        assert_eq!(
            infer_active(&changed.faces, &added, Some(ComponentId(10))),
            Some(ComponentId(30))
        );
        let one_added = vec![ComponentId(10), ComponentId(22), ComponentId(31)];
        assert_eq!(
            infer_active(&changed.faces, &one_added, Some(ComponentId(10))),
            Some(ComponentId(31))
        );
        let unchanged = vec![ComponentId(10), ComponentId(31)];
        assert_eq!(
            infer_active(&one_added, &unchanged, Some(ComponentId(31))),
            Some(ComponentId(31))
        );
        let unique_added = vec![ComponentId(10), ComponentId(31), ComponentId(40)];
        assert_eq!(
            infer_active(&unchanged, &unique_added, Some(ComponentId(31))),
            Some(ComponentId(40))
        );
    }

    #[test]
    fn active_element_tracks_new_lower_ids_retains_and_falls_back_on_removal() {
        // Core canonicalizes selections as sorted sets. A newly Shift-added
        // low ID must become active even though it is not the final member.
        let old = [ComponentId(22), ComponentId(31)];
        let new = [ComponentId(10), ComponentId(22), ComponentId(31)];
        let active = infer_active(&old, &new, Some(ComponentId(31)));
        assert_eq!(active, Some(ComponentId(10)));
        assert_eq!(infer_active(&new, &new, active), Some(ComponentId(10)));
        let unrelated_removed = [ComponentId(10), ComponentId(31)];
        assert_eq!(
            infer_active(&new, &unrelated_removed, active),
            Some(ComponentId(10))
        );
        assert_eq!(infer_active(&new, &old, active), Some(ComponentId(31)));
        assert_eq!(infer_active(&new, &[], active), None);
    }
}
