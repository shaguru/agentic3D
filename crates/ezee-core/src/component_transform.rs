//! Source-component transforms retain topology, selection, UVs and shape-key IDs.
use crate::{ComponentId, EdgeRef, EzeeError, Mesh, Object, Result, Transform};
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ComponentTargets {
    pub vertices: Vec<ComponentId>,
    pub edges: Vec<EdgeRef>,
    pub faces: Vec<ComponentId>,
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum TransformSpace {
    #[default]
    Local,
    World,
}

impl ComponentTargets {
    /// Union shared endpoints/corners once, independent of list order or winding.
    pub fn vertex_ids(&self, mesh: &Mesh) -> Result<BTreeSet<ComponentId>> {
        let mut ids = BTreeSet::new();
        let mut seen = BTreeSet::new();
        for id in &self.vertices {
            mesh.vertex(*id)?;
            if !seen.insert(*id) {
                return Err(duplicate_target());
            }
            ids.insert(*id);
        }
        if !self.edges.is_empty() {
            let inventory: BTreeSet<_> =
                mesh.edges()?.into_iter().map(|entry| entry.edge).collect();
            let mut seen = BTreeSet::new();
            for edge in &self.edges {
                let edge = EdgeRef::new(edge.from, edge.to)?;
                if !inventory.contains(&edge) {
                    return Err(EzeeError::EdgeNotFound {
                        from: edge.from.0,
                        to: edge.to.0,
                    });
                }
                if !seen.insert(edge) {
                    return Err(duplicate_target());
                }
                ids.extend([edge.from, edge.to]);
            }
        }
        let mut seen = BTreeSet::new();
        for id in &self.faces {
            let face = mesh.face(*id)?;
            if !seen.insert(*id) {
                return Err(duplicate_target());
            }
            ids.extend(&face.vertices);
        }
        if ids.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "select at least one source vertex, edge or face to transform".into(),
            ));
        }
        Ok(ids)
    }
}

fn duplicate_target() -> EzeeError {
    EzeeError::InvalidArgument(
        "component transform targets must not contain duplicate vertices, edges or faces".into(),
    )
}

impl Object {
    /// Full, isolated source cage for one shape target, with sparse entries
    /// falling back to the basis. This query never samples animated weights.
    pub fn shape_key_cage_mesh(&self, shape_key_id: crate::ShapeKeyId) -> Result<Mesh> {
        let shape = self
            .shape_keys
            .iter()
            .find(|shape| shape.id == shape_key_id)
            .ok_or_else(|| EzeeError::InvalidArgument("shape key was not found".into()))?;
        let positions: std::collections::BTreeMap<_, _> = shape
            .vertices
            .iter()
            .map(|vertex| (vertex.vertex_id, vertex.position))
            .collect();
        let mut mesh = self.mesh.clone();
        for vertex in &mut mesh.vertices {
            if let Some(position) = positions.get(&vertex.id) {
                vertex.position = *position;
            }
        }
        mesh.clear_corner_normals();
        mesh.validate_renderable()?;
        Ok(mesh)
    }

    /// Compute one target-only component edit for SetShapeKeyVertices. Uses the
    /// same affine/pivot policy as basis editing and returns complete targets.
    /// Basis geometry, other targets, keyed weights and modifiers are untouched.
    pub fn transformed_shape_key_vertices(
        &self,
        shape_key_id: crate::ShapeKeyId,
        targets: &ComponentTargets,
        transform: &Transform,
        space: TransformSpace,
        pivot: Option<[f32; 3]>,
        frame: f32,
    ) -> Result<Vec<crate::ShapeKeyVertex>> {
        let mut cage = self.clone();
        cage.mesh = self.shape_key_cage_mesh(shape_key_id)?;
        cage.shape_keys.clear();
        cage.transform_components(targets, transform, space, pivot, frame)?;
        Ok(cage
            .mesh
            .vertices
            .into_iter()
            .map(|vertex| crate::ShapeKeyVertex {
                vertex_id: vertex.id,
                position: vertex.position,
            })
            .collect())
    }

    /// Apply S then intrinsic XYZ rotation about the pivot, then translation.
    /// World space uses the displayed object transform at the explicit frame.
    /// Sparse shape-key targets receive the same affine edit as their basis.
    pub fn transform_components(
        &mut self,
        targets: &ComponentTargets,
        transform: &Transform,
        space: TransformSpace,
        pivot: Option<[f32; 3]>,
        frame: f32,
    ) -> Result<(Vec<ComponentId>, Vec<ComponentId>, [f32; 3])> {
        // Keep the public Object API atomic for callers that do not already
        // own a disposable Scene candidate. Scene transactions call the
        // in-place variant below after cloning the whole candidate once.
        let mesh_before = self.mesh.clone();
        let shape_keys_before = self.shape_keys.clone();
        let result = self
            .transform_components_with_validation(targets, transform, space, pivot, frame, true);
        if result.is_err() {
            self.mesh = mesh_before;
            self.shape_keys = shape_keys_before;
        }
        result
    }

    /// Apply a component transform to an already-disposable object candidate.
    /// The Scene transaction owns rollback, so this avoids cloning a large mesh
    /// and shape-key payload for a second time. Untrusted source meshes retain
    /// full validation; validated Scene sources may validate changed positions.
    pub(crate) fn transform_components_in_place(
        &mut self,
        targets: &ComponentTargets,
        transform: &Transform,
        space: TransformSpace,
        pivot: Option<[f32; 3]>,
        frame: f32,
        full_validation: bool,
    ) -> Result<(Vec<ComponentId>, Vec<ComponentId>, [f32; 3])> {
        self.transform_components_with_validation(
            targets,
            transform,
            space,
            pivot,
            frame,
            full_validation,
        )
    }

    fn transform_components_with_validation(
        &mut self,
        targets: &ComponentTargets,
        transform: &Transform,
        space: TransformSpace,
        pivot: Option<[f32; 3]>,
        frame: f32,
        full_validation: bool,
    ) -> Result<(Vec<ComponentId>, Vec<ComponentId>, [f32; 3])> {
        transform.validate()?;
        let ids = targets.vertex_ids(&self.mesh)?;
        let to_space = match space {
            TransformSpace::Local => Mat4::IDENTITY,
            TransformSpace::World => self.transform_at(frame)?.matrix(),
        };
        if !to_space.is_finite() || !to_space.inverse().is_finite() {
            return Err(EzeeError::InvalidArgument(
                "object transform cannot resolve finite component coordinates".into(),
            ));
        }
        let pivot = pivot.map(Vec3::from).unwrap_or_else(|| {
            // Accumulate in f64 so large, finite coordinates do not overflow.
            let sum = self
                .mesh
                .vertices
                .iter()
                .filter(|v| ids.contains(&v.id))
                .fold(glam::DVec3::ZERO, |sum, v| {
                    sum + to_space.transform_point3(Vec3::from(v.position)).as_dvec3()
                });
            (sum / ids.len() as f64).as_vec3()
        });
        if !pivot.is_finite() {
            return Err(EzeeError::InvalidArgument(
                "component pivot must be finite".into(),
            ));
        }
        let matrix = to_space.inverse()
            * Mat4::from_translation(pivot)
            * transform.matrix()
            * Mat4::from_translation(-pivot)
            * to_space;
        if !matrix.is_finite() {
            return Err(EzeeError::InvalidArgument(
                "component transform exceeds finite coordinate limits".into(),
            ));
        }
        for vertex in &mut self.mesh.vertices {
            if ids.contains(&vertex.id) {
                vertex.position = matrix
                    .transform_point3(Vec3::from(vertex.position))
                    .to_array();
            }
        }
        for key in &mut self.shape_keys {
            for vertex in &mut key.vertices {
                if ids.contains(&vertex.vertex_id) {
                    let position = matrix.transform_point3(Vec3::from(vertex.position));
                    if !position.is_finite() {
                        return Err(EzeeError::InvalidArgument(
                            "component transform produced a non-finite shape-key target".into(),
                        ));
                    }
                    vertex.position = position.to_array();
                }
            }
        }
        self.mesh.clear_corner_normals();
        let affected = self
            .mesh
            .faces
            .iter()
            .filter(|face| face.vertices.iter().any(|id| ids.contains(id)))
            .map(|face| face.id)
            .collect();
        if full_validation {
            self.mesh.validate_renderable()?;
        } else {
            self.mesh
                .validate_renderable_after_positions(&ids.iter().copied().collect::<Vec<_>>())?;
        }
        Ok((ids.into_iter().collect(), affected, pivot.to_array()))
    }
}
