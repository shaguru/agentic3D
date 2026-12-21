//! Non-destructive object transform freeze/reset and stack-position XForm.
use super::{
    CommandResult, EvaluationTarget, Modifier, ModifierId, ObjectId, Scene, Transform,
    TransformModifier,
};
use crate::{EzeeError, Mesh, Result};
use glam::{DMat4, DVec3, EulerRot, Quat, Vec3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Object transform groups selected by a selective freeze or reset.
///
/// Omitted groups default to selected, matching the full-transform operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct TransformChannels {
    pub translation: bool,
    pub rotation: bool,
    pub scale: bool,
}

impl Default for TransformChannels {
    fn default() -> Self {
        Self {
            translation: true,
            rotation: true,
            scale: true,
        }
    }
}

impl TransformChannels {
    pub fn is_empty(self) -> bool {
        !self.translation && !self.rotation && !self.scale
    }

    pub fn is_all(self) -> bool {
        self.translation && self.rotation && self.scale
    }

    pub fn validate(self) -> Result<()> {
        if self.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "select at least one transform channel".into(),
            ));
        }
        Ok(())
    }

    fn reset(self, mut transform: Transform) -> Transform {
        if self.translation {
            transform.translation = [0.0; 3];
        }
        if self.rotation {
            transform.rotation_degrees = [0.0; 3];
        }
        if self.scale {
            transform.scale = [1.0; 3];
        }
        transform
    }
}

impl TransformModifier {
    pub(super) fn evaluate(&self, mesh: &mut Mesh) -> Result<()> {
        self.transform.validate()?;
        let matrix = self.transform.matrix();
        let normal_matrix = matrix.inverse().transpose();
        if !matrix.is_finite() || !normal_matrix.is_finite() {
            return Err(EzeeError::InvalidArgument(
                "Transform modifier exceeds finite matrix limits".into(),
            ));
        }
        for vertex in &mut mesh.vertices {
            let position = matrix.transform_point3(Vec3::from(vertex.position));
            if !position.is_finite() {
                return Err(EzeeError::InvalidArgument(
                    "Transform modifier produced a non-finite vertex".into(),
                ));
            }
            vertex.position = position.to_array();
        }
        for normals in mesh.corner_normals.values_mut() {
            for normal in normals {
                let value = normal_matrix
                    .transform_vector3(Vec3::from(*normal))
                    .normalize_or_zero();
                if !value.is_finite() || value.length_squared() < 1.0e-10 {
                    return Err(EzeeError::InvalidArgument(
                        "Transform modifier produced an invalid corner normal".into(),
                    ));
                }
                *normal = value.to_array();
            }
        }
        mesh.validate_renderable()?;
        Ok(())
    }
}

impl Scene {
    pub(super) fn add_transform_modifier(
        &mut self,
        object_id: ObjectId,
        name: String,
        transform: Transform,
    ) -> Result<ModifierId> {
        super::validate_name(&name)?;
        transform.validate()?;
        let id = self.allocate_modifier_id(object_id)?;
        let modifier = Modifier::Transform(TransformModifier {
            id,
            name,
            transform,
            enabled: true,
            show_viewport: true,
            show_render: true,
        });
        modifier.validate()?;
        self.object_mut(object_id)?.modifiers.push(modifier);
        self.validate_transform_targets(object_id)?;
        Ok(id)
    }

    pub(super) fn freeze_transforms(
        &mut self,
        object_id: ObjectId,
        bake_animation: bool,
    ) -> Result<CommandResult> {
        let object = self.object(object_id)?;
        let animation_baked = !object.transform_keyframes.is_empty();
        if animation_baked && !bake_animation {
            return Err(EzeeError::InvalidArgument(
                "freeze transforms would replace transform animation; use bake_animation=true to freeze the current-frame pose".into(),
            ));
        }
        let transform = object.transform_at(self.current_frame)?;
        let has_boolean = object
            .modifiers
            .iter()
            .any(|modifier| matches!(modifier, Modifier::Boolean(_)));
        if transform != Transform::default() {
            self.validate_boolean_freeze_continuations(object_id)?;
        }
        let modifier_id = if transform == Transform::default() {
            None
        } else if has_boolean {
            // Changing object TRS also changes every live operand's relative
            // coordinates. Install a coordinate sandwich around each Boolean
            // before publishing the new object transform and validating.
            let (_, final_ids) =
                self.install_boolean_freeze(object_id, &[transform], "Frozen transforms")?;
            final_ids.last().copied()
        } else {
            Some(self.add_transform_modifier(object_id, "Frozen transforms".into(), transform)?)
        };
        let object = self.object_mut(object_id)?;
        object.transform = Transform::default();
        if animation_baked {
            object.transform_keyframes.clear();
        }
        self.validate_transform_targets(object_id)?;
        Ok(CommandResult::TransformsFrozen {
            object_id,
            modifier_id,
            animation_baked,
        })
    }

    pub(super) fn reset_transforms(
        &mut self,
        object_id: ObjectId,
        clear_animation: bool,
    ) -> Result<CommandResult> {
        let animation_cleared = !self.object(object_id)?.transform_keyframes.is_empty();
        if animation_cleared && !clear_animation {
            return Err(EzeeError::InvalidArgument(
                "reset transforms would remove transform animation; use clear_animation=true explicitly".into(),
            ));
        }
        let object = self.object_mut(object_id)?;
        object.transform = Transform::default();
        if animation_cleared {
            object.transform_keyframes.clear();
        }
        self.validate_transform_targets(object_id)?;
        Ok(CommandResult::TransformsReset {
            object_id,
            animation_cleared,
        })
    }

    pub(super) fn freeze_transform_channels(
        &mut self,
        object_id: ObjectId,
        channels: TransformChannels,
        bake_animation: bool,
    ) -> Result<CommandResult> {
        channels.validate()?;
        // Preserve the legacy stack contents, allocation and identity handling.
        if channels.is_all() {
            let CommandResult::TransformsFrozen {
                modifier_id,
                animation_baked,
                ..
            } = self.freeze_transforms(object_id, bake_animation)?
            else {
                unreachable!("legacy freeze result")
            };
            return Ok(CommandResult::TransformChannelsFrozen {
                object_id,
                channels,
                modifier_ids: modifier_id.into_iter().collect(),
                animation_baked,
            });
        }

        let object = self.object(object_id)?;
        let animation_baked = !object.transform_keyframes.is_empty();
        if animation_baked && !bake_animation {
            return Err(EzeeError::InvalidArgument(
                "freeze transform channels would replace transform animation; use bake_animation=true to freeze the current-frame pose".into(),
            ));
        }
        let previous = object.transform_at(self.current_frame)?;
        let retained = channels.reset(previous.clone());
        let compensation = freeze_compensation(&previous, &retained, channels)?;
        let has_boolean = object
            .modifiers
            .iter()
            .any(|modifier| matches!(modifier, Modifier::Boolean(_)));
        if !compensation.is_empty() {
            self.validate_boolean_freeze_continuations(object_id)?;
        }
        let mut modifier_ids = Vec::with_capacity(compensation.len());
        if has_boolean && !compensation.is_empty() {
            (modifier_ids, _) =
                self.install_boolean_freeze(object_id, &compensation, "Frozen transform channels")?;
        } else {
            for (index, transform) in compensation.into_iter().enumerate() {
                let id = self.allocate_modifier_id(object_id)?;
                let name = if index == 0 {
                    "Frozen transform channels".into()
                } else {
                    "Frozen transform channels compensation".into()
                };
                let modifier = Modifier::Transform(TransformModifier {
                    id,
                    name,
                    transform,
                    enabled: true,
                    show_viewport: true,
                    show_render: true,
                });
                modifier.validate()?;
                self.object_mut(object_id)?.modifiers.push(modifier);
                modifier_ids.push(id);
            }
        }
        let object = self.object_mut(object_id)?;
        object.transform = retained;
        if animation_baked {
            object.transform_keyframes.clear();
        }
        self.validate_transform_targets(object_id)?;
        Ok(CommandResult::TransformChannelsFrozen {
            object_id,
            channels,
            modifier_ids,
            animation_baked,
        })
    }

    pub(super) fn reset_transform_channels(
        &mut self,
        object_id: ObjectId,
        channels: TransformChannels,
        clear_animation: bool,
    ) -> Result<CommandResult> {
        channels.validate()?;
        if channels.is_all() {
            let CommandResult::TransformsReset {
                animation_cleared, ..
            } = self.reset_transforms(object_id, clear_animation)?
            else {
                unreachable!("legacy reset result")
            };
            return Ok(CommandResult::TransformChannelsReset {
                object_id,
                channels,
                animation_cleared,
            });
        }

        let object = self.object(object_id)?;
        let animation_cleared = !object.transform_keyframes.is_empty();
        if animation_cleared && !clear_animation {
            return Err(EzeeError::InvalidArgument(
                "reset transform channels would remove transform animation; use clear_animation=true explicitly".into(),
            ));
        }
        // Keys store combined TRS poses. Retain the unselected sampled groups
        // before explicitly removing that whole track.
        let transform = channels.reset(object.transform_at(self.current_frame)?);
        let object = self.object_mut(object_id)?;
        object.transform = transform;
        if animation_cleared {
            object.transform_keyframes.clear();
        }
        self.validate_transform_targets(object_id)?;
        Ok(CommandResult::TransformChannelsReset {
            object_id,
            channels,
            animation_cleared,
        })
    }

    fn validate_transform_targets(&self, object_id: ObjectId) -> Result<()> {
        let object = self.object(object_id)?;
        for target in [EvaluationTarget::Viewport, EvaluationTarget::Render] {
            self.evaluate_object_at(object_id, target, self.current_frame)?;
        }
        for key in &object.shape_keys {
            object.shape_key_cage_mesh(key.id)?.validate_renderable()?;
        }
        Ok(())
    }

    fn validate_boolean_freeze_continuations(&self, object_id: ObjectId) -> Result<()> {
        // Follow authored reverse edges, including muted/hidden references.
        // Even an ordinary cutter can change its consumers' triangulation
        // when Freeze changes the operand's coordinate representation.
        let mut consumers: BTreeMap<ObjectId, BTreeSet<ObjectId>> = BTreeMap::new();
        for (&consumer_id, object) in self.objects() {
            for modifier in &object.modifiers {
                if let Modifier::Boolean(boolean) = modifier {
                    consumers
                        .entry(boolean.operand_object_id)
                        .or_default()
                        .insert(consumer_id);
                }
            }
        }
        let mut affected = BTreeSet::from([object_id]);
        let mut pending = vec![object_id];
        while let Some(changed) = pending.pop() {
            if let Some(dependents) = consumers.get(&changed) {
                for &dependent in dependents {
                    if affected.insert(dependent) {
                        pending.push(dependent);
                    }
                }
            }
        }
        for affected_id in affected {
            let mut after_boolean = false;
            for modifier in &self.object(affected_id)?.modifiers {
                match modifier {
                    Modifier::Boolean(_) => after_boolean = true,
                    Modifier::Transform(_) => {}
                    _ if after_boolean => {
                        // Surface equivalence permits a changed diagonal;
                        // these suffixes can turn that into a visible change.
                        return Err(EzeeError::InvalidArgument(format!(
                            "Freeze of object {} cannot preserve modifier {} on Boolean-dependent object {}: Boolean re-triangulation can change topology-sensitive suffix results. Apply the stack through that modifier first, or place it before the first Boolean. Only Boolean and XForm modifiers may follow a Boolean during Freeze, including muted or hidden entries and transitive consumers",
                            object_id.0, modifier.id().0, affected_id.0,
                        )));
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// If C = retained^-1 * previous, each Boolean evaluates C*left and
    /// retained^-1*operand = C*old_operand. Its inverse wrapper returns the
    /// result to the old stack coordinates for subsequent XForms/Booleans.
    /// The final C preserves world space. All wrappers are ordinary editable
    /// XForms; no source or cutter is baked.
    fn install_boolean_freeze(
        &mut self,
        object_id: ObjectId,
        compensation: &[Transform],
        name: &str,
    ) -> Result<(Vec<ModifierId>, Vec<ModifierId>)> {
        let inverse = inverse_freeze_compensation(compensation)?;
        let original = self.object(object_id)?.modifiers.clone();
        let mut rebuilt = Vec::new();
        let mut allocated = Vec::new();
        for modifier in original {
            let boolean_id = match &modifier {
                Modifier::Boolean(boolean) => Some(boolean.id),
                _ => None,
            };
            if let Some(id) = boolean_id {
                for transform in compensation {
                    let wrapper = self.frozen_boolean_xform(
                        object_id,
                        format!("Frozen Boolean {} coordinates", id.0),
                        transform.clone(),
                    )?;
                    allocated.push(wrapper.id());
                    rebuilt.push(wrapper);
                }
            }
            rebuilt.push(modifier);
            if let Some(id) = boolean_id {
                for transform in &inverse {
                    let wrapper = self.frozen_boolean_xform(
                        object_id,
                        format!("Restore Boolean {} coordinates", id.0),
                        transform.clone(),
                    )?;
                    allocated.push(wrapper.id());
                    rebuilt.push(wrapper);
                }
            }
        }
        let mut final_ids = Vec::new();
        for (index, transform) in compensation.iter().enumerate() {
            let name = if index == 0 {
                name.into()
            } else {
                format!("{name} compensation")
            };
            let wrapper = self.frozen_boolean_xform(object_id, name, transform.clone())?;
            final_ids.push(wrapper.id());
            allocated.push(wrapper.id());
            rebuilt.push(wrapper);
        }
        self.object_mut(object_id)?.modifiers = rebuilt;
        Ok((allocated, final_ids))
    }

    fn frozen_boolean_xform(
        &mut self,
        object_id: ObjectId,
        name: String,
        transform: Transform,
    ) -> Result<Modifier> {
        let modifier = Modifier::Transform(TransformModifier {
            id: self.allocate_modifier_id(object_id)?,
            name,
            transform,
            enabled: true,
            show_viewport: true,
            show_render: true,
        });
        modifier.validate()?;
        Ok(modifier)
    }
}

fn inverse_freeze_compensation(compensation: &[Transform]) -> Result<Vec<Transform>> {
    let mut inverse = Vec::new();
    // A TRS inverse is S^-1 R^-1 T^-1. Separate factors preserve a nonuniform
    // scale/rotation combination without incorrectly decomposing shear.
    for transform in compensation.iter().rev() {
        if transform.translation != [0.0; 3] {
            inverse.push(Transform {
                translation: transform.translation.map(|value| -value),
                ..Default::default()
            });
        }
        if transform.rotation_degrees != [0.0; 3] {
            let r = transform.rotation_degrees.map(f32::to_radians);
            let (x, y, z) = Quat::from_euler(EulerRot::XYZ, r[0], r[1], r[2])
                .inverse()
                .to_euler(EulerRot::XYZ);
            inverse.push(Transform {
                rotation_degrees: [x, y, z].map(f32::to_degrees),
                ..Default::default()
            });
        }
        if transform.scale != [1.0; 3] {
            inverse.push(Transform {
                scale: transform.scale.map(f32::recip),
                ..Default::default()
            });
        }
    }
    let combined = compensation
        .iter()
        .chain(inverse.iter())
        .cloned()
        .collect::<Vec<_>>();
    validate_compensation(&Transform::default(),&Transform::default(),&combined).map_err(|_| {
        EzeeError::InvalidArgument("Boolean Freeze cannot represent finite inverse coordinate compensation within existing XForm bounds; every inverse scale must exceed 1e-6 and world/normal matrices must remain stable".into())
    })?;
    Ok(inverse)
}

/// Return TRS factors in modifier application order for C = M_retained^-1 M_old.
/// Clearing R while keeping nonuniform S needs S^-1 R S, which contains shear.
/// Two existing XForms express it exactly without decomposing it into one TRS.
fn freeze_compensation(
    previous: &Transform,
    retained: &Transform,
    channels: TransformChannels,
) -> Result<Vec<Transform>> {
    if previous == retained {
        return Ok(Vec::new());
    }
    previous.validate()?;
    retained.validate()?;
    let retained_matrix = retained.matrix().as_dmat4();
    let inverse_retained = retained_matrix.inverse();
    if !retained_matrix.is_finite() || !inverse_retained.is_finite() {
        return Err(compensation_bounds_error());
    }
    let translation = if channels.translation {
        inverse_retained
            .transform_vector3(DVec3::from_array(previous.translation.map(f64::from)))
            .as_vec3()
            .to_array()
    } else {
        [0.0; 3]
    };
    let rotation = if channels.rotation {
        previous.rotation_degrees
    } else {
        [0.0; 3]
    };
    let needs_rotation = rotation != [0.0; 3];
    let uniform_retained_scale =
        retained.scale[0] == retained.scale[1] && retained.scale[1] == retained.scale[2];
    let factors = if !needs_rotation || uniform_retained_scale {
        vec![Transform {
            translation,
            rotation_degrees: rotation,
            scale: std::array::from_fn(|axis| previous.scale[axis] / retained.scale[axis]),
        }]
    } else {
        // A = R S_old / k; B = T(t_C) k / S_retained. The scalar k commutes
        // with R. Prefer readable factors, then balance when reciprocal scale
        // would fall outside the existing positive-scale XForm bounds.
        let reciprocal_valid = retained.scale.iter().all(|scale| {
            let inverse = scale.recip();
            inverse.is_finite() && inverse > 1.0e-6
        });
        let k = if reciprocal_valid {
            1.0
        } else {
            let minimum = previous.scale.iter().copied().fold(f32::INFINITY, f32::min);
            let maximum = retained.scale.iter().copied().fold(0.0, f32::max);
            (f64::from(minimum) * f64::from(maximum)).sqrt()
        };
        vec![
            Transform {
                translation: [0.0; 3],
                rotation_degrees: rotation,
                scale: previous.scale.map(|scale| (f64::from(scale) / k) as f32),
            },
            Transform {
                translation,
                rotation_degrees: [0.0; 3],
                scale: retained.scale.map(|scale| (k / f64::from(scale)) as f32),
            },
        ]
    };
    validate_compensation(previous, retained, &factors)?;
    Ok(factors)
}

fn compensation_bounds_error() -> EzeeError {
    EzeeError::InvalidArgument(
        "selective freeze cannot represent this pose within finite existing XForm bounds; each factor needs scale > 1e-6 and stable world and normal matrices".into(),
    )
}

fn validate_compensation(
    previous: &Transform,
    retained: &Transform,
    factors: &[Transform],
) -> Result<()> {
    let mut compensation = DMat4::IDENTITY;
    for transform in factors {
        transform
            .validate()
            .map_err(|_| compensation_bounds_error())?;
        let matrix = transform.matrix();
        if !matrix.is_finite() || !matrix.inverse().transpose().is_finite() {
            return Err(compensation_bounds_error());
        }
        compensation = matrix.as_dmat4() * compensation;
    }
    let expected = previous.matrix().as_dmat4();
    let actual = retained.matrix().as_dmat4() * compensation;
    if !expected.is_finite() || !actual.is_finite() {
        return Err(compensation_bounds_error());
    }
    let matches_linear = |a: DMat4, b: DMat4| {
        [a.x_axis, a.y_axis, a.z_axis]
            .into_iter()
            .zip([b.x_axis, b.y_axis, b.z_axis])
            .all(|(a, b)| {
                let a = a.truncate();
                let b = b.truncate();
                a.is_finite()
                    && b.is_finite()
                    && a.distance(b) <= 2.0e-5 * a.length().max(f64::MIN_POSITIVE)
            })
    };
    let expected_normal = expected.inverse().transpose();
    let actual_normal = actual.inverse().transpose();
    if !matches_linear(expected, actual)
        || !matches_linear(expected_normal, actual_normal)
        || expected
            .w_axis
            .truncate()
            .distance(actual.w_axis.truncate())
            > 2.0e-5 * expected.w_axis.truncate().length().max(1.0)
    {
        return Err(compensation_bounds_error());
    }
    Ok(())
}
