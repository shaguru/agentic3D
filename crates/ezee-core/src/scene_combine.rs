//! Transactional source-face detach and object attach helpers.
//!
//! This module deliberately keeps the operations in the scene layer: component
//! IDs are object-local, while transforms, materials, modifiers, animation,
//! selection sets, and object allocation belong to the document transaction.

use super::{
    default_evaluation_cache, valid_frame, EvaluationTarget, Modifier, Object, ObjectId, Scene,
};
use crate::{
    ComponentId, ComponentRemap, EzeeError, Face, Mesh, ObjectComponentRemap, Result, ShapeKey,
    Vertex,
};
use glam::{Mat4, Vec3};
use std::collections::{BTreeMap, BTreeSet};

fn transform_mesh(mesh: &Mesh, matrix: Mat4) -> Result<Mesh> {
    let mut result = mesh.clone();
    for vertex in &mut result.vertices {
        vertex.position = matrix
            .transform_point3(Vec3::from(vertex.position))
            .to_array();
    }
    let normal_matrix = matrix.inverse().transpose();
    for normals in result.corner_normals.values_mut() {
        for normal in normals {
            let value = normal_matrix
                .transform_vector3(Vec3::from(*normal))
                .normalize_or_zero();
            if value.length_squared() < 1.0e-10 || !value.is_finite() {
                return Err(EzeeError::InvalidArgument(
                    "attach produced an invalid transformed corner normal".into(),
                ));
            }
            *normal = value.to_array();
        }
    }
    result.validate_renderable()?;
    Ok(result)
}

fn face_subset(
    source: &Mesh,
    selected: &BTreeSet<ComponentId>,
) -> Result<(Mesh, BTreeMap<ComponentId, ComponentId>)> {
    let mut mesh = source.clone();
    mesh.faces.retain(|face| selected.contains(&face.id));
    mesh.uv0.retain(|id, _| selected.contains(id));
    mesh.corner_normals.retain(|id, _| selected.contains(id));
    mesh.remove_unused_vertices();
    // Selecting separated patches can leave several fans touching only at one
    // vertex. Split those fans instead of turning a valid source into a bow tie.
    let original_vertices = mesh.vertices.clone();
    let mut duplicated = BTreeMap::new();
    for vertex in original_vertices {
        let incident: BTreeSet<_> = mesh
            .faces
            .iter()
            .filter(|face| face.vertices.contains(&vertex.id))
            .map(|face| face.id)
            .collect();
        let mut remaining = incident.clone();
        let mut first = true;
        while let Some(seed) = remaining.first().copied() {
            let mut fan = BTreeSet::new();
            let mut pending = vec![seed];
            while let Some(id) = pending.pop() {
                if !fan.insert(id) {
                    continue;
                }
                let face = mesh.face(id)?;
                let index = face
                    .vertices
                    .iter()
                    .position(|id| *id == vertex.id)
                    .expect("incident vertex");
                let neighbors = [
                    face.vertices[(index + face.vertices.len() - 1) % face.vertices.len()],
                    face.vertices[(index + 1) % face.vertices.len()],
                ];
                for other in &remaining {
                    let other_face = mesh.face(*other)?;
                    let index = other_face
                        .vertices
                        .iter()
                        .position(|id| *id == vertex.id)
                        .expect("remaining incident vertex");
                    let other_neighbors = [
                        other_face.vertices
                            [(index + other_face.vertices.len() - 1) % other_face.vertices.len()],
                        other_face.vertices[(index + 1) % other_face.vertices.len()],
                    ];
                    if other_neighbors.iter().any(|id| neighbors.contains(id)) {
                        pending.push(*other);
                    }
                }
            }
            for id in &fan {
                remaining.remove(id);
            }
            if first {
                first = false;
                continue;
            }
            let id = mesh.allocate()?;
            mesh.vertices.push(Vertex {
                id,
                position: vertex.position,
            });
            duplicated.insert(id, vertex.id);
            for face in mesh.faces.iter_mut().filter(|face| fan.contains(&face.id)) {
                for corner in &mut face.vertices {
                    if *corner == vertex.id {
                        *corner = id;
                    }
                }
            }
        }
    }
    mesh.validate_renderable()?;
    Ok((mesh, duplicated))
}

fn selected_face_mesh(
    source: &Mesh,
    face_ids: &[ComponentId],
) -> Result<(Mesh, BTreeMap<ComponentId, ComponentId>)> {
    if face_ids.is_empty() {
        return Err(EzeeError::InvalidArgument(
            "detach requires at least one source face".into(),
        ));
    }
    let selected: BTreeSet<_> = face_ids.iter().copied().collect();
    if selected.len() != face_ids.len() {
        return Err(EzeeError::InvalidArgument(
            "detach face IDs must be unique".into(),
        ));
    }
    for id in &selected {
        source.face(*id)?;
    }
    face_subset(source, &selected)
}

fn partition_shape_keys(
    keys: &[ShapeKey],
    vertices: &BTreeSet<ComponentId>,
    duplicated: &BTreeMap<ComponentId, ComponentId>,
) -> Vec<ShapeKey> {
    keys.iter()
        .cloned()
        .map(|mut key| {
            let positions: BTreeMap<_, _> = key
                .vertices
                .iter()
                .map(|vertex| (vertex.vertex_id, vertex.position))
                .collect();
            key.vertices
                .retain(|vertex| vertices.contains(&vertex.vertex_id));
            for (id, original) in duplicated {
                if let Some(position) = positions.get(original) {
                    key.vertices.push(super::ShapeKeyVertex {
                        vertex_id: *id,
                        position: *position,
                    });
                }
            }
            key.vertices.sort_by_key(|vertex| vertex.vertex_id);
            key
        })
        .collect()
}

fn detach_change(source: &Mesh, remaining: &Mesh) -> Result<crate::TopologyChange> {
    let source_vertices: BTreeSet<_> = source.vertices.iter().map(|v| v.id).collect();
    let current_vertices: BTreeSet<_> = remaining.vertices.iter().map(|v| v.id).collect();
    let source_faces: BTreeSet<_> = source.faces.iter().map(|f| f.id).collect();
    let current_faces: BTreeSet<_> = remaining.faces.iter().map(|f| f.id).collect();
    let source_edges: BTreeSet<_> = source.edges()?.into_iter().map(|e| e.edge).collect();
    let current_edges: BTreeSet<_> = remaining.edges()?.into_iter().map(|e| e.edge).collect();
    Ok(crate::TopologyChange {
        created_vertices: current_vertices
            .difference(&source_vertices)
            .copied()
            .collect(),
        removed_vertices: source_vertices
            .difference(&current_vertices)
            .copied()
            .collect(),
        removed_faces: source_faces.difference(&current_faces).copied().collect(),
        removed_edges: source_edges.difference(&current_edges).copied().collect(),
        ..crate::TopologyChange::default()
    })
}

/// A topology operation allocates fresh base IDs that an explicit bevel mask
/// might already use for an earlier modifier's output. Reject this concrete
/// rebinding case; other masks stay explicit and keep their original-ID
/// ownership.
fn mask_references_ids(modifiers: &[Modifier], new_ids: &BTreeSet<ComponentId>) -> bool {
    if new_ids.is_empty() {
        return false;
    }
    modifiers.iter().any(|modifier| match modifier {
        Modifier::Bevel(settings) => {
            settings.vertex_mask.iter().any(|id| new_ids.contains(id))
                || settings
                    .edge_mask
                    .iter()
                    .any(|edge| new_ids.contains(&edge.from) || new_ids.contains(&edge.to))
        }
        _ => false,
    })
}

impl Scene {
    fn validate_combined_targets(&self, object_id: ObjectId) -> Result<()> {
        for target in [EvaluationTarget::Viewport, EvaluationTarget::Render] {
            self.evaluate_object_at(object_id, target, self.current_frame)?;
        }
        let object = self.object(object_id)?;
        for key in &object.shape_keys {
            object.shape_key_cage_mesh(key.id)?.validate_renderable()?;
        }
        Ok(())
    }

    pub(super) fn detach_faces(
        &mut self,
        object_id: ObjectId,
        face_ids: &[ComponentId],
        name: String,
        copy: bool,
    ) -> Result<crate::CommandResult> {
        super::validate_name(&name)?;
        let source = self.object(object_id)?.clone();
        let (detached_mesh, detached_duplicates) = selected_face_mesh(&source.mesh, face_ids)?;
        let detached_new_ids: BTreeSet<_> = detached_duplicates.keys().copied().collect();
        if mask_references_ids(&source.modifiers, &detached_new_ids) {
            return Err(EzeeError::InvalidArgument(
                "detach would rebind a bevel mask to a newly split component; edit or apply the masked modifier first".into(),
            ));
        }
        let used_vertices: Vec<_> = detached_mesh
            .vertices
            .iter()
            .map(|vertex| vertex.id)
            .collect();
        let selected: BTreeSet<_> = face_ids.iter().copied().collect();
        let detached_id = ObjectId(self.next_object_id);
        let next_object_id = self
            .next_object_id
            .checked_add(1)
            .ok_or_else(|| EzeeError::InvalidArgument("object ID space exhausted".into()))?;
        let used: BTreeSet<_> = used_vertices.iter().copied().collect();
        let detached = Object {
            id: detached_id,
            name,
            mesh: detached_mesh,
            transform: source.transform.clone(),
            hidden: source.hidden,
            material: source.material.clone(),
            material_slots: source.material_slots.clone(),
            modifiers: source.modifiers.clone(),
            transform_keyframes: source.transform_keyframes.clone(),
            modifier_property_tracks: source.modifier_property_tracks.clone(),
            shape_keys: partition_shape_keys(&source.shape_keys, &used, &detached_duplicates),
            next_modifier_id: source.next_modifier_id,
            next_shape_key_id: source.next_shape_key_id,
            evaluation_cache: default_evaluation_cache(),
        };
        let mut source_change = None;
        let mut source_removed = false;
        let mut source_vertex_splits = Vec::new();
        if !copy {
            let mut remaining = source.clone();
            let remaining_faces = source
                .mesh
                .faces
                .iter()
                .map(|face| face.id)
                .filter(|id| !selected.contains(id))
                .collect();
            let (mesh, duplicates) = face_subset(&source.mesh, &remaining_faces)?;
            let remaining_new_ids: BTreeSet<_> = duplicates.keys().copied().collect();
            if mask_references_ids(&source.modifiers, &remaining_new_ids) {
                return Err(EzeeError::InvalidArgument(
                    "detach would rebind a bevel mask to a newly split component; edit or apply the masked modifier first".into(),
                ));
            }
            let change = detach_change(&source.mesh, &mesh)?;
            source_vertex_splits = duplicates
                .iter()
                .map(|(target_id, source_id)| ComponentRemap {
                    source_id: *source_id,
                    target_id: *target_id,
                })
                .collect();
            remaining.mesh = mesh;
            let retained = remaining.mesh.vertices.iter().map(|v| v.id).collect();
            remaining.shape_keys = partition_shape_keys(&source.shape_keys, &retained, &duplicates);
            source_removed = remaining.mesh.faces.is_empty();
            if source_removed {
                self.contents.objects.remove(&object_id);
                self.contents
                    .selection_sets
                    .retain(|_, set| set.object_id != object_id);
            } else {
                self.contents.objects.insert(object_id, remaining);
            }
            source_change = Some(change);
        }
        self.next_object_id = next_object_id;
        self.contents.objects.insert(detached_id, detached);
        // Evaluate the complete proposed scene, including the detached copy's
        // live references and any dependencies on the changed original. The
        // enclosing command transaction discards this candidate on failure.
        self.validate_boolean_dependencies()?;
        self.validate_combined_targets(detached_id)?;
        if !copy && !source_removed {
            self.validate_combined_targets(object_id)?;
        }
        self.contents.selection = super::Selection {
            active_object: Some(detached_id),
            faces: selected.iter().copied().collect(),
            ..super::Selection::default()
        };
        Ok(crate::CommandResult::ObjectDetached {
            source_object_id: object_id,
            object_id: detached_id,
            copied: copy,
            source_removed,
            face_ids: selected.into_iter().collect(),
            vertex_ids: used_vertices,
            source_vertex_splits,
            detached_vertex_splits: detached_duplicates
                .iter()
                .map(|(target_id, source_id)| ComponentRemap {
                    source_id: *source_id,
                    target_id: *target_id,
                })
                .collect(),
            source_change,
        })
    }

    pub(super) fn attach_objects(
        &mut self,
        target_object_id: ObjectId,
        object_ids: &[ObjectId],
        bake_evaluated: bool,
        evaluation_target: EvaluationTarget,
    ) -> Result<crate::CommandResult> {
        valid_frame(self.current_frame)?;
        if object_ids.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "attach requires at least one source object".into(),
            ));
        }
        let unique: BTreeSet<_> = object_ids.iter().copied().collect();
        if unique.len() != object_ids.len() {
            return Err(EzeeError::InvalidArgument(
                "attach object IDs must be unique".into(),
            ));
        }
        if unique.contains(&target_object_id) {
            return Err(EzeeError::InvalidArgument(
                "attach sources cannot include the target object".into(),
            ));
        }
        let target_source = self.object(target_object_id)?.clone();
        let sources: Vec<_> = unique
            .iter()
            .map(|id| self.object(*id).cloned())
            .collect::<Result<_>>()?;
        if !bake_evaluated {
            for source in &sources {
                if !source.modifiers.is_empty()
                    || !source.shape_keys.is_empty()
                    || !source.transform_keyframes.is_empty()
                {
                    return Err(EzeeError::InvalidArgument(format!(
                        "attach source {} has modifiers, shape keys, or transform animation; use bake_evaluated",
                        source.id.0
                    )));
                }
            }
        }

        let target_transform = target_source.transform_at(self.current_frame)?;
        let target_matrix = target_transform.matrix();
        let target_inverse = target_matrix.inverse();
        let mut target = target_source.clone();
        if bake_evaluated {
            target.mesh =
                self.evaluate_object_at(target_source.id, evaluation_target, self.current_frame)?;
            target.transform = target_transform.clone();
            target.transform_keyframes.clear();
            target.shape_keys.clear();
            target.modifiers.clear();
            target.modifier_property_tracks.clear();
        }
        let mut remaps = Vec::new();
        for source in &sources {
            let source_mesh = if bake_evaluated {
                self.evaluate_object_at(source.id, evaluation_target, self.current_frame)?
            } else {
                source.mesh.clone()
            };
            let source_transform = source.transform_at(self.current_frame)?.matrix();
            let local = target_inverse * source_transform;
            let transformed = transform_mesh(&source_mesh, local)?;
            let mut vertex_map = BTreeMap::new();
            for vertex in &transformed.vertices {
                let id = target.mesh.allocate()?;
                vertex_map.insert(vertex.id, id);
                target.mesh.vertices.push(Vertex {
                    id,
                    position: vertex.position,
                });
            }
            if !bake_evaluated {
                let imported_ids: BTreeSet<_> = vertex_map.values().copied().collect();
                if mask_references_ids(&target_source.modifiers, &imported_ids) {
                    return Err(EzeeError::InvalidArgument(
                        "attach would rebind a bevel mask to an imported component; edit or apply the masked modifier, or use bake_evaluated"
                            .into(),
                    ));
                }
            }
            let mut face_map = BTreeMap::new();
            let mut source_material_slots = Vec::new();
            for name in &source.material_slots {
                let slot = if let Some(index) = target.material_slots.iter().position(|x| x == name)
                {
                    index as u32
                } else {
                    if !self.contents.materials.contains_key(name) {
                        return Err(EzeeError::MaterialNotFound(name.clone()));
                    }
                    target.material_slots.push(name.clone());
                    (target.material_slots.len() - 1) as u32
                };
                source_material_slots.push(slot);
            }
            let fallback_name = if let Some(name) = &source.material {
                Some(name.clone())
            } else if target.material.is_some() {
                Some(self.attach_default_material()?)
            } else {
                None
            };
            let fallback_slot = if let Some(name) = &fallback_name {
                let slot = if let Some(index) = target.material_slots.iter().position(|x| x == name)
                {
                    index as u32
                } else {
                    if !self.contents.materials.contains_key(name) {
                        return Err(EzeeError::MaterialNotFound(name.clone()));
                    }
                    target.material_slots.push(name.clone());
                    (target.material_slots.len() - 1) as u32
                };
                Some(slot)
            } else {
                None
            };
            for face in &transformed.faces {
                let id = target.mesh.allocate()?;
                face_map.insert(face.id, id);
                let material_slot = if let Some(slot) = face.material_slot {
                    Some(*source_material_slots.get(slot as usize).ok_or_else(|| {
                        EzeeError::InvalidArgument(
                            "attached face references a missing material slot".into(),
                        )
                    })?)
                } else {
                    fallback_slot
                };
                target.mesh.faces.push(Face {
                    id,
                    vertices: face
                        .vertices
                        .iter()
                        .map(|vertex| vertex_map[vertex])
                        .collect(),
                    material_slot,
                });
                if let Some(uv) = transformed.uv0.get(&face.id) {
                    target.mesh.uv0.insert(id, uv.clone());
                }
                if let Some(normals) = transformed.corner_normals.get(&face.id) {
                    target.mesh.corner_normals.insert(id, normals.clone());
                }
            }
            remaps.push(ObjectComponentRemap {
                source_object_id: source.id,
                vertices: vertex_map
                    .into_iter()
                    .map(|(source_id, target_id)| ComponentRemap {
                        source_id,
                        target_id,
                    })
                    .collect(),
                faces: face_map
                    .into_iter()
                    .map(|(source_id, target_id)| ComponentRemap {
                        source_id,
                        target_id,
                    })
                    .collect(),
            });
        }
        // Attachment creates a fresh component-ID space and may combine UV0
        // charts from several objects. Re-derive the persisted seam table
        // from the resulting corner coordinates so it cannot retain source
        // edge IDs or omit seams on imported faces.
        target.mesh.rebuild_uv0_seams()?;
        target.mesh.validate_renderable()?;
        self.contents.objects.insert(target_object_id, target);
        let removed_object_ids: Vec<_> = unique.iter().copied().collect();
        for id in &removed_object_ids {
            self.contents.objects.remove(id);
            self.contents
                .selection_sets
                .retain(|_, set| set.object_id != *id);
        }
        self.validate_boolean_dependencies()?;
        self.validate_combined_targets(target_object_id)?;
        self.contents.selection = super::Selection {
            active_object: Some(target_object_id),
            ..super::Selection::default()
        };
        Ok(crate::CommandResult::ObjectsAttached {
            object_id: target_object_id,
            removed_object_ids,
            remaps,
            baked: bake_evaluated,
        })
    }

    fn attach_default_material(&mut self) -> Result<String> {
        let mut material = super::Material {
            name: "EZEE Default Surface".into(),
            base_color: [0.28, 0.4, 0.47, 1.0],
            ..super::Material::default()
        };
        for (name, existing) in &self.contents.materials {
            material.name = name.clone();
            if existing == &material
                && !self
                    .contents
                    .material_property_tracks
                    .iter()
                    .any(|track| track.material == *name)
            {
                return Ok(name.clone());
            }
        }
        let base = "EZEE Default Surface";
        let mut name = base.to_string();
        let mut suffix = 2_u64;
        while self.contents.materials.contains_key(&name) {
            name = format!("{base} ({suffix})");
            suffix = suffix.checked_add(1).ok_or_else(|| {
                EzeeError::InvalidArgument("attach material names exhausted".into())
            })?;
        }
        material.name = name.clone();
        self.contents.materials.insert(name.clone(), material);
        Ok(name)
    }
}
