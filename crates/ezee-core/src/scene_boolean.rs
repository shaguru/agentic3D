//! Scene-aware Boolean stacks. References and derived meshes remain separate
//! from editable source meshes, history, and serialized project state.
use super::{
    transform_boolean_preview_mesh, valid_frame, validate_name, EvaluationCacheSlot,
    EvaluationInfo, EvaluationTarget, Modifier, ModifierId, ObjectId, Scene,
};
use crate::{
    EzeeError, GeneralBooleanMeshCandidateLimits, GeneralBooleanResultOperation, Mesh, Result,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const MAX_BOOLEAN_REFERENCES: usize = 4096;
const MAX_BOOLEAN_DEPTH: usize = 64;

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BooleanModifier {
    pub id: ModifierId,
    pub name: String,
    pub operand_object_id: ObjectId,
    pub operation: GeneralBooleanResultOperation,
    /// Every operand face uses this slot in the target's material table.
    /// None explicitly uses the target object's fallback material.
    #[serde(default)]
    pub operand_material_slot: Option<u32>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub show_viewport: bool,
    #[serde(default = "default_true")]
    pub show_render: bool,
}

impl BooleanModifier {
    pub(super) fn validate(&self) -> Result<()> {
        validate_name(&self.name)?;
        if self.id.0 == 0 || self.operand_object_id.0 == 0 {
            return Err(EzeeError::InvalidArgument(
                "Boolean modifier and operand IDs must be positive".into(),
            ));
        }
        Ok(())
    }

    pub fn active(&self, target: EvaluationTarget) -> bool {
        self.enabled
            && match target {
                EvaluationTarget::Viewport => self.show_viewport,
                EvaluationTarget::Render => self.show_render,
            }
    }
}

fn has_boolean(modifiers: &[Modifier]) -> bool {
    modifiers
        .iter()
        .any(|modifier| matches!(modifier, Modifier::Boolean(_)))
}

fn path_text(path: &[ObjectId]) -> String {
    path.iter()
        .map(|id| id.0.to_string())
        .collect::<Vec<_>>()
        .join(" -> ")
}

impl Scene {
    /// Evaluate a complete stack against the current immutable scene graph.
    /// Ordinary stacks keep the exact historical Object evaluator and keys.
    pub fn evaluate_object_at(
        &self,
        object_id: ObjectId,
        target: EvaluationTarget,
        frame: f32,
    ) -> Result<Mesh> {
        let object = self.object(object_id)?;
        if !has_boolean(&object.modifiers) {
            return object.evaluate_at(target, frame);
        }
        self.evaluate_object_prefix_at(object_id, object.modifiers.len(), target, frame)
    }

    pub fn evaluation_info_at(&self, object_id: ObjectId, frame: f32) -> Result<EvaluationInfo> {
        let object = self.object(object_id)?;
        if !has_boolean(&object.modifiers) {
            return object.evaluation_info_at(frame);
        }
        valid_frame(frame)?;
        self.validate_boolean_dependencies()?;
        let mut evaluation = Evaluation::new(self, EvaluationTarget::Viewport, frame);
        let evaluated = evaluation.mesh(object_id, object.modifiers.len())?;
        Ok(EvaluationInfo {
            source_mesh: object.mesh.validate_renderable()?,
            evaluated_mesh: evaluated.validate_renderable()?,
            modifier_ids: object.modifiers.iter().map(Modifier::id).collect(),
            dependency_key: evaluation.key(object_id, object.modifiers.len())?,
        })
    }

    pub fn evaluation_key_at(
        &self,
        object_id: ObjectId,
        target: EvaluationTarget,
        frame: f32,
    ) -> Result<String> {
        let object = self.object(object_id)?;
        if !has_boolean(&object.modifiers) {
            return object.evaluation_key_at(target, frame);
        }
        valid_frame(frame)?;
        self.validate_boolean_dependencies()?;
        Evaluation::new(self, target, frame).key(object_id, object.modifiers.len())
    }

    /// Even a prefix ending before the first Boolean validates the entire
    /// authored reference graph. Applying/reordering a prefix cannot hide a
    /// muted cycle or a dangling reference in the remainder of the stack.
    pub(super) fn evaluate_object_prefix_at(
        &self,
        object_id: ObjectId,
        count: usize,
        target: EvaluationTarget,
        frame: f32,
    ) -> Result<Mesh> {
        valid_frame(frame)?;
        let object = self.object(object_id)?;
        if count > object.modifiers.len() {
            return Err(EzeeError::InvalidArgument(
                "modifier evaluation prefix is out of range".into(),
            ));
        }
        if !has_boolean(&object.modifiers) {
            return object.evaluate_prefix_at(count, target, frame);
        }
        self.validate_boolean_dependencies()?;
        Evaluation::new(self, target, frame).mesh(object_id, count)
    }

    /// All authored edges count, including disabled and target-hidden ones.
    /// The deterministic depth and reference budgets bound recursion before
    /// any expensive geometry or scene-derived cache lookup takes place.
    pub(super) fn validate_boolean_dependencies(&self) -> Result<()> {
        let mut graph = BTreeMap::<ObjectId, Vec<ObjectId>>::new();
        let mut references = 0usize;
        for (id, object) in self.objects() {
            for modifier in &object.modifiers {
                let Modifier::Boolean(boolean) = modifier else {
                    continue;
                };
                boolean.validate()?;
                references += 1;
                if references > MAX_BOOLEAN_REFERENCES {
                    return Err(EzeeError::InvalidArgument(format!(
                        "Boolean dependency graph exceeds {MAX_BOOLEAN_REFERENCES} authored references at object {} modifier {}",
                        id.0, boolean.id.0)));
                }
                let operand = boolean.operand_object_id;
                if operand == *id {
                    return Err(EzeeError::InvalidArgument(format!(
                        "Boolean self reference: {} -> {}",
                        id.0, operand.0
                    )));
                }
                if !self.objects().contains_key(&operand) {
                    return Err(EzeeError::InvalidArgument(format!(
                        "Boolean missing operand: {} -> {}",
                        id.0, operand.0
                    )));
                }
                if boolean
                    .operand_material_slot
                    .is_some_and(|slot| slot as usize >= object.material_slots.len())
                {
                    return Err(EzeeError::InvalidArgument(format!(
                        "Boolean modifier {} on object {} names missing target material slot {:?}",
                        boolean.id.0, id.0, boolean.operand_material_slot
                    )));
                }
                graph.entry(*id).or_default().push(operand);
            }
        }
        for operands in graph.values_mut() {
            operands.sort_unstable();
            operands.dedup();
        }
        // Memoized heights avoid exponential traversal through shared DAGs.
        let mut heights = BTreeMap::new();
        for id in graph.keys().copied() {
            graph_height(id, &graph, &mut Vec::new(), &mut heights)?;
        }
        Ok(())
    }
}

fn graph_height(
    id: ObjectId,
    graph: &BTreeMap<ObjectId, Vec<ObjectId>>,
    path: &mut Vec<ObjectId>,
    heights: &mut BTreeMap<ObjectId, usize>,
) -> Result<usize> {
    if let Some(start) = path.iter().position(|visited| *visited == id) {
        let mut cycle = path[start..].to_vec();
        cycle.push(id);
        return Err(EzeeError::InvalidArgument(format!(
            "Boolean dependency cycle: {}",
            path_text(&cycle)
        )));
    }
    if let Some(height) = heights.get(&id).copied() {
        if path.len() + height > MAX_BOOLEAN_DEPTH {
            let mut witness = path.clone();
            witness.push(id);
            return Err(EzeeError::InvalidArgument(format!(
                "Boolean dependency depth exceeds {MAX_BOOLEAN_DEPTH} objects via {} (remaining branch depth {height})", path_text(&witness))));
        }
        return Ok(height);
    }
    path.push(id);
    if path.len() > MAX_BOOLEAN_DEPTH {
        return Err(EzeeError::InvalidArgument(format!(
            "Boolean dependency depth exceeds {MAX_BOOLEAN_DEPTH} objects: {}",
            path_text(path)
        )));
    }
    let mut height = 1;
    if let Some(operands) = graph.get(&id) {
        for operand in operands {
            height = height.max(1 + graph_height(*operand, graph, path, heights)?);
        }
    }
    path.pop();
    heights.insert(id, height);
    Ok(height)
}

/// Each top-level evaluation owns one memo. A shared operand is evaluated
/// once for a given prefix, target and frame, even through a diamond DAG.
struct Evaluation<'a> {
    scene: &'a Scene,
    target: EvaluationTarget,
    frame: f32,
    keys: BTreeMap<(ObjectId, usize), String>,
    meshes: BTreeMap<(ObjectId, usize), Mesh>,
}

impl<'a> Evaluation<'a> {
    fn new(scene: &'a Scene, target: EvaluationTarget, frame: f32) -> Self {
        Self {
            scene,
            target,
            frame,
            keys: BTreeMap::new(),
            meshes: BTreeMap::new(),
        }
    }

    fn key(&mut self, id: ObjectId, count: usize) -> Result<String> {
        if let Some(key) = self.keys.get(&(id, count)) {
            return Ok(key.clone());
        }
        let scene = self.scene;
        let object = scene.object(id)?;
        let own_key = object.evaluation_key_at_prefix(count, self.target, self.frame)?;
        if !has_boolean(&object.modifiers[..count]) {
            self.keys.insert((id, count), own_key.clone());
            return Ok(own_key);
        }
        let mut dependencies = Vec::new();
        for modifier in &object.modifiers[..count] {
            if let Modifier::Boolean(boolean) = modifier {
                let operand = scene.object(boolean.operand_object_id)?;
                dependencies.push((
                    boolean.id,
                    boolean.operand_object_id,
                    self.key(boolean.operand_object_id, operand.modifiers.len())?,
                    operand.transform_at(self.frame)?,
                ));
            }
        }
        // Domain separation forbids an Object-only cache key from authorizing
        // geometry with scene dependencies. Both relative-transform inputs and
        // the entire transitive stack graph participate in this key.
        let key = blake3::hash(&serde_json::to_vec(&(
            "ezee_scene_boolean_v1",
            own_key,
            object.transform_at(self.frame)?,
            &object.material_slots,
            dependencies,
            self.target,
            self.frame.to_bits(),
        ))?)
        .to_hex()
        .to_string();
        self.keys.insert((id, count), key.clone());
        Ok(key)
    }

    fn mesh(&mut self, id: ObjectId, count: usize) -> Result<Mesh> {
        if let Some(mesh) = self.meshes.get(&(id, count)) {
            return Ok(mesh.clone());
        }
        let scene = self.scene;
        let object = scene.object(id)?;
        let Some(first_boolean) = object.modifiers[..count]
            .iter()
            .position(|modifier| matches!(modifier, Modifier::Boolean(_)))
        else {
            let mesh = object.evaluate_prefix_at(count, self.target, self.frame)?;
            self.meshes.insert((id, count), mesh.clone());
            return Ok(mesh);
        };
        let keys = (first_boolean + 1..=count)
            .map(|prefix| self.key(id, prefix))
            .collect::<Result<Vec<_>>>()?;
        let mut best = None;
        {
            let mut cache = object.evaluation_cache.borrow_mut();
            for (index, key) in keys.iter().enumerate() {
                let prefix = first_boolean + 1 + index;
                let slot = EvaluationCacheSlot {
                    prefix_len: prefix,
                    target: self.target,
                    frame_bits: self.frame.to_bits(),
                };
                if let Some((cached_key, mesh)) = cache.entries.get(&slot) {
                    if cached_key == key {
                        best = Some((prefix, mesh.clone()));
                    }
                }
            }
            if best.as_ref().is_some_and(|(prefix, _)| *prefix == count) {
                cache.hits = cache.hits.saturating_add(1);
            } else {
                cache.misses = cache.misses.saturating_add(1);
                if best.is_some() {
                    cache.prefix_hits = cache.prefix_hits.saturating_add(1);
                }
            }
        }
        let (start, mut mesh) = match best {
            Some(cached) => cached,
            None => (
                first_boolean,
                object.evaluate_prefix_at(first_boolean, self.target, self.frame)?,
            ),
        };
        for index in start..count {
            match &object.modifiers[index] {
                Modifier::Boolean(boolean) if boolean.active(self.target) => {
                    mesh = self.apply_boolean(id, &mesh, boolean).map_err(|error| {
                        EzeeError::ModifierEvaluation {
                            modifier_id: boolean.id.0,
                            message: format!(
                                "object {} -> operand {}: {error}",
                                id.0, boolean.operand_object_id.0
                            ),
                        }
                    })?;
                }
                Modifier::Boolean(_) => {}
                _ => object.evaluate_modifier(&mut mesh, index, self.target, self.frame)?,
            }
            mesh.validate_renderable()?;
            object.store_evaluation_cache(
                index + 1,
                self.target,
                self.frame,
                &keys[index - first_boolean],
                &mesh,
            );
        }
        self.meshes.insert((id, count), mesh.clone());
        Ok(mesh)
    }

    fn apply_boolean(
        &mut self,
        id: ObjectId,
        mesh: &Mesh,
        boolean: &BooleanModifier,
    ) -> Result<Mesh> {
        let scene = self.scene;
        let object = scene.object(id)?;
        let operand = scene.object(boolean.operand_object_id)?;
        let target_transform = object.transform_at(self.frame)?;
        let operand_transform = operand.transform_at(self.frame)?;
        target_transform.validate()?;
        operand_transform.validate()?;
        let target_matrix = target_transform.matrix();
        let operand_matrix = operand_transform.matrix();
        for matrix in [target_matrix, operand_matrix] {
            if !matrix.is_finite()
                || !matrix.determinant().is_finite()
                || matrix.determinant().abs() <= 1.0e-12
            {
                return Err(EzeeError::InvalidArgument(
                    "Boolean requires finite nonsingular object transforms".into(),
                ));
            }
        }
        let operand_mesh = self.mesh(boolean.operand_object_id, operand.modifiers.len())?;
        let relative = target_matrix.inverse() * operand_matrix;
        let mut operand_mesh =
            transform_boolean_preview_mesh(&operand_mesh, relative, relative.determinant() < 0.0)?;
        if boolean
            .operand_material_slot
            .is_some_and(|slot| slot as usize >= object.material_slots.len())
        {
            return Err(EzeeError::InvalidArgument(
                "Boolean operand material slot is absent from target".into(),
            ));
        }
        for face in &mut operand_mesh.faces {
            face.material_slot = boolean.operand_material_slot;
        }
        crate::boolean_general_mesh(
            mesh,
            &operand_mesh,
            boolean.operation,
            GeneralBooleanMeshCandidateLimits::default(),
        )
    }
}
