//! Typed, object-local modifier and shared-material property animation.
use super::*;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ModifierProperty {
    SimpleDeformAngle,
    SimpleDeformFactor,
    BevelWidth,
    BevelSegments,
    BevelProfile,
    BevelClampOverlap,
    MirrorMergeDistance,
    ArrayCount,
    SolidifyThickness,
    SolidifyOffset,
    SubdivisionLevels,
    SubdivisionRenderLevels,
    WeightedNormalStrength,
    TransformTranslationX,
    TransformTranslationY,
    TransformTranslationZ,
    TransformRotationX,
    TransformRotationY,
    TransformRotationZ,
    TransformScaleX,
    TransformScaleY,
    TransformScaleZ,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum MaterialProperty {
    BaseColor,
    Metallic,
    Roughness,
    EmissionColor,
    EmissionStrength,
    AmbientOcclusion,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PropertyTarget {
    Modifier {
        object_id: ObjectId,
        modifier_id: ModifierId,
        property: ModifierProperty,
    },
    Material {
        material: String,
        property: MaterialProperty,
    },
}

/// Numbers are scalar channels; RGB colors are scene-linear triples. Boolean
/// and integer channels require Step interpolation and are never rounded.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum PropertyValue {
    Scalar(f32),
    Vector3([f32; 3]),
    Boolean(bool),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PropertyKeyframe {
    #[schemars(range(min = 0.0, max = 1000000.0))]
    pub frame: f32,
    pub value: PropertyValue,
    #[serde(default)]
    pub interpolation: Interpolation,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModifierPropertyTrack {
    pub modifier_id: ModifierId,
    pub property: ModifierProperty,
    #[schemars(length(min = 1, max = 100000))]
    pub keyframes: Vec<PropertyKeyframe>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MaterialPropertyTrack {
    pub material: String,
    pub property: MaterialProperty,
    #[schemars(length(min = 1, max = 100000))]
    pub keyframes: Vec<PropertyKeyframe>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PropertyTrack {
    pub target: PropertyTarget,
    #[schemars(length(min = 1, max = 100000))]
    pub keyframes: Vec<PropertyKeyframe>,
}

fn property_error(message: &str) -> EzeeError {
    EzeeError::InvalidArgument(message.into())
}

fn scalar(value: &PropertyValue) -> Result<f32> {
    match value {
        PropertyValue::Scalar(value) if value.is_finite() => Ok(*value),
        _ => Err(property_error("property requires a finite scalar number")),
    }
}

fn integer(value: &PropertyValue) -> Result<u32> {
    let value = scalar(value)?;
    if value < 0.0 || value > u32::MAX as f32 || value.fract() != 0.0 {
        return Err(property_error(
            "integer property requires a nonnegative whole number",
        ));
    }
    Ok(value as u32)
}

fn boolean(value: &PropertyValue) -> Result<bool> {
    match value {
        PropertyValue::Boolean(value) => Ok(*value),
        _ => Err(property_error("property requires a boolean")),
    }
}

fn color(value: &PropertyValue) -> Result<[f32; 3]> {
    match value {
        PropertyValue::Vector3(value)
            if value
                .iter()
                .all(|v| v.is_finite() && (0.0..=1.0).contains(v)) =>
        {
            Ok(*value)
        }
        _ => Err(property_error(
            "color property requires three scene-linear numbers in [0,1]",
        )),
    }
}

impl ModifierProperty {
    pub fn requires_step(self) -> bool {
        matches!(
            self,
            Self::BevelSegments
                | Self::BevelClampOverlap
                | Self::ArrayCount
                | Self::SubdivisionLevels
                | Self::SubdivisionRenderLevels
        )
    }

    pub fn value(self, modifier: &Modifier) -> Result<PropertyValue> {
        use ModifierProperty as P;
        let value = match (self, modifier) {
            (P::SimpleDeformAngle, Modifier::SimpleDeform(m)) => m.angle_degrees,
            (P::SimpleDeformFactor, Modifier::SimpleDeform(m)) => m.factor,
            (P::BevelWidth, Modifier::Bevel(m)) => m.width,
            (P::BevelSegments, Modifier::Bevel(m)) => m.segments as f32,
            (P::BevelProfile, Modifier::Bevel(m)) => m.profile,
            (P::BevelClampOverlap, Modifier::Bevel(m)) => {
                return Ok(PropertyValue::Boolean(m.clamp_overlap))
            }
            (P::MirrorMergeDistance, Modifier::Mirror(m)) => m.merge_distance,
            (P::ArrayCount, Modifier::Array(m)) => m.count as f32,
            (P::SolidifyThickness, Modifier::Solidify(m)) => m.thickness,
            (P::SolidifyOffset, Modifier::Solidify(m)) => m.offset,
            (P::SubdivisionLevels, Modifier::Subdivision(m)) => m.levels as f32,
            (P::SubdivisionRenderLevels, Modifier::Subdivision(m)) => m.render_levels as f32,
            (P::WeightedNormalStrength, Modifier::WeightedNormal(m)) => m.strength,
            (P::TransformTranslationX, Modifier::Transform(m)) => m.transform.translation[0],
            (P::TransformTranslationY, Modifier::Transform(m)) => m.transform.translation[1],
            (P::TransformTranslationZ, Modifier::Transform(m)) => m.transform.translation[2],
            (P::TransformRotationX, Modifier::Transform(m)) => m.transform.rotation_degrees[0],
            (P::TransformRotationY, Modifier::Transform(m)) => m.transform.rotation_degrees[1],
            (P::TransformRotationZ, Modifier::Transform(m)) => m.transform.rotation_degrees[2],
            (P::TransformScaleX, Modifier::Transform(m)) => m.transform.scale[0],
            (P::TransformScaleY, Modifier::Transform(m)) => m.transform.scale[1],
            (P::TransformScaleZ, Modifier::Transform(m)) => m.transform.scale[2],
            _ => {
                return Err(property_error(
                    "property does not belong to this modifier type",
                ))
            }
        };
        Ok(PropertyValue::Scalar(value))
    }

    fn apply(self, modifier: &mut Modifier, value: &PropertyValue) -> Result<()> {
        use ModifierProperty as P;
        match (self, &mut *modifier) {
            (P::SimpleDeformAngle, Modifier::SimpleDeform(m)) => m.angle_degrees = scalar(value)?,
            (P::SimpleDeformFactor, Modifier::SimpleDeform(m)) => m.factor = scalar(value)?,
            (P::BevelWidth, Modifier::Bevel(m)) => m.width = scalar(value)?,
            (P::BevelSegments, Modifier::Bevel(m)) => m.segments = integer(value)?,
            (P::BevelProfile, Modifier::Bevel(m)) => m.profile = scalar(value)?,
            (P::BevelClampOverlap, Modifier::Bevel(m)) => m.clamp_overlap = boolean(value)?,
            (P::MirrorMergeDistance, Modifier::Mirror(m)) => m.merge_distance = scalar(value)?,
            (P::ArrayCount, Modifier::Array(m)) => m.count = integer(value)?,
            (P::SolidifyThickness, Modifier::Solidify(m)) => m.thickness = scalar(value)?,
            (P::SolidifyOffset, Modifier::Solidify(m)) => m.offset = scalar(value)?,
            (P::SubdivisionLevels, Modifier::Subdivision(m)) => m.levels = integer(value)?,
            (P::SubdivisionRenderLevels, Modifier::Subdivision(m)) => {
                m.render_levels = integer(value)?
            }
            (P::WeightedNormalStrength, Modifier::WeightedNormal(m)) => m.strength = scalar(value)?,
            (P::TransformTranslationX, Modifier::Transform(m)) => {
                m.transform.translation[0] = scalar(value)?
            }
            (P::TransformTranslationY, Modifier::Transform(m)) => {
                m.transform.translation[1] = scalar(value)?
            }
            (P::TransformTranslationZ, Modifier::Transform(m)) => {
                m.transform.translation[2] = scalar(value)?
            }
            (P::TransformRotationX, Modifier::Transform(m)) => {
                m.transform.rotation_degrees[0] = scalar(value)?
            }
            (P::TransformRotationY, Modifier::Transform(m)) => {
                m.transform.rotation_degrees[1] = scalar(value)?
            }
            (P::TransformRotationZ, Modifier::Transform(m)) => {
                m.transform.rotation_degrees[2] = scalar(value)?
            }
            (P::TransformScaleX, Modifier::Transform(m)) => m.transform.scale[0] = scalar(value)?,
            (P::TransformScaleY, Modifier::Transform(m)) => m.transform.scale[1] = scalar(value)?,
            (P::TransformScaleZ, Modifier::Transform(m)) => m.transform.scale[2] = scalar(value)?,
            _ => {
                return Err(property_error(
                    "property does not belong to this modifier type",
                ))
            }
        }
        modifier.validate()
    }
}

impl MaterialProperty {
    pub fn value(self, material: &Material) -> PropertyValue {
        match self {
            Self::BaseColor => {
                PropertyValue::Vector3(material.base_color[..3].try_into().expect("RGB"))
            }
            Self::EmissionColor => PropertyValue::Vector3(material.emission_color),
            Self::Metallic => PropertyValue::Scalar(material.metallic),
            Self::Roughness => PropertyValue::Scalar(material.roughness),
            Self::EmissionStrength => PropertyValue::Scalar(material.emission_strength),
            Self::AmbientOcclusion => PropertyValue::Scalar(material.ambient_occlusion),
        }
    }

    fn apply(self, material: &mut Material, value: &PropertyValue) -> Result<()> {
        match self {
            Self::BaseColor => material.base_color[..3].copy_from_slice(&color(value)?),
            Self::EmissionColor => material.emission_color = color(value)?,
            Self::Metallic => material.metallic = scalar(value)?,
            Self::Roughness => material.roughness = scalar(value)?,
            Self::EmissionStrength => material.emission_strength = scalar(value)?,
            Self::AmbientOcclusion => material.ambient_occlusion = scalar(value)?,
        }
        material.validate()
    }
}

fn sample(keys: &[PropertyKeyframe], frame: f32) -> Option<PropertyValue> {
    let first = keys.first()?;
    if frame <= first.frame {
        return Some(first.value.clone());
    }
    let last = keys.last()?;
    if frame >= last.frame {
        return Some(last.value.clone());
    }
    let right = keys.partition_point(|key| key.frame <= frame);
    let a = &keys[right - 1];
    let b = &keys[right];
    if a.interpolation == Interpolation::Step {
        return Some(a.value.clone());
    }
    let t = (frame - a.frame) / (b.frame - a.frame);
    Some(match (&a.value, &b.value) {
        (PropertyValue::Scalar(a), PropertyValue::Scalar(b)) => {
            PropertyValue::Scalar(a + (b - a) * t)
        }
        (PropertyValue::Vector3(a), PropertyValue::Vector3(b)) => {
            PropertyValue::Vector3(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
        }
        _ => a.value.clone(),
    })
}

fn validate_keys(keys: &[PropertyKeyframe], requires_step: bool) -> Result<()> {
    if keys.is_empty() || keys.len() > 100_000 {
        return Err(property_error("property track needs 1 to 100000 keyframes"));
    }
    for key in keys {
        valid_frame(key.frame)?;
        if requires_step && key.interpolation != Interpolation::Step {
            return Err(property_error(
                "integer and boolean properties require step interpolation",
            ));
        }
    }
    if keys
        .windows(2)
        .any(|pair| pair[1].frame - pair[0].frame <= 1.0e-5)
    {
        return Err(property_error(
            "property keyframes must be sorted and distinct by more than 0.00001 frames",
        ));
    }
    Ok(())
}

impl Object {
    pub fn modifier_at(&self, modifier_id: ModifierId, frame: f32) -> Result<Modifier> {
        valid_frame(frame)?;
        let mut modifier = self
            .modifiers
            .iter()
            .find(|m| m.id() == modifier_id)
            .cloned()
            .ok_or(EzeeError::ModifierNotFound(modifier_id.0))?;
        for track in self
            .modifier_property_tracks
            .iter()
            .filter(|track| track.modifier_id == modifier_id)
        {
            if let Some(value) = sample(&track.keyframes, frame) {
                track.property.apply(&mut modifier, &value)?;
            }
        }
        Ok(modifier)
    }

    pub(super) fn validate_property_tracks(&self) -> Result<()> {
        let mut unique = BTreeSet::new();
        for track in &self.modifier_property_tracks {
            if !unique.insert((track.modifier_id, track.property)) {
                return Err(property_error("modifier property tracks must be unique"));
            }
            validate_keys(&track.keyframes, track.property.requires_step())?;
            let modifier = self
                .modifiers
                .iter()
                .find(|m| m.id() == track.modifier_id)
                .ok_or(EzeeError::ModifierNotFound(track.modifier_id.0))?;
            for key in &track.keyframes {
                let mut candidate = modifier.clone();
                track.property.apply(&mut candidate, &key.value)?;
            }
        }
        Ok(())
    }
}

impl Scene {
    pub fn material_property_tracks(&self) -> &[MaterialPropertyTrack] {
        &self.contents.material_property_tracks
    }

    pub fn property_tracks(&self) -> Vec<PropertyTrack> {
        let mut tracks: Vec<_> = self
            .objects()
            .values()
            .flat_map(|object| {
                object
                    .modifier_property_tracks
                    .iter()
                    .map(move |track| PropertyTrack {
                        target: PropertyTarget::Modifier {
                            object_id: object.id,
                            modifier_id: track.modifier_id,
                            property: track.property,
                        },
                        keyframes: track.keyframes.clone(),
                    })
            })
            .chain(
                self.material_property_tracks()
                    .iter()
                    .map(|track| PropertyTrack {
                        target: PropertyTarget::Material {
                            material: track.material.clone(),
                            property: track.property,
                        },
                        keyframes: track.keyframes.clone(),
                    }),
            )
            .collect();
        tracks.sort_by(|a, b| a.target.cmp(&b.target));
        tracks
    }

    pub fn material_at(&self, name: &str, frame: f32) -> Result<Material> {
        valid_frame(frame)?;
        let mut material = self
            .materials()
            .get(name)
            .cloned()
            .ok_or_else(|| EzeeError::MaterialNotFound(name.into()))?;
        for track in self
            .material_property_tracks()
            .iter()
            .filter(|track| track.material == name)
        {
            if let Some(value) = sample(&track.keyframes, frame) {
                track.property.apply(&mut material, &value)?;
            }
        }
        Ok(material)
    }

    pub fn materials_at(&self, frame: f32) -> Result<BTreeMap<String, Material>> {
        valid_frame(frame)?;
        self.materials()
            .keys()
            .map(|name| {
                self.material_at(name, frame)
                    .map(|material| (name.clone(), material))
            })
            .collect()
    }

    pub fn property_base_value(&self, target: &PropertyTarget) -> Result<PropertyValue> {
        match target {
            PropertyTarget::Modifier {
                object_id,
                modifier_id,
                property,
            } => {
                let modifier = self
                    .object(*object_id)?
                    .modifiers
                    .iter()
                    .find(|m| m.id() == *modifier_id)
                    .ok_or(EzeeError::ModifierNotFound(modifier_id.0))?;
                property.value(modifier)
            }
            PropertyTarget::Material { material, property } => Ok(property.value(
                self.materials()
                    .get(material)
                    .ok_or_else(|| EzeeError::MaterialNotFound(material.clone()))?,
            )),
        }
    }

    pub fn property_value_at(&self, target: &PropertyTarget, frame: f32) -> Result<PropertyValue> {
        match target {
            PropertyTarget::Modifier {
                object_id,
                modifier_id,
                property,
            } => property.value(&self.object(*object_id)?.modifier_at(*modifier_id, frame)?),
            PropertyTarget::Material { material, property } => {
                Ok(property.value(&self.material_at(material, frame)?))
            }
        }
    }

    pub(super) fn validate_material_property_tracks(&self) -> Result<()> {
        let mut unique = BTreeSet::new();
        for track in self.material_property_tracks() {
            if !unique.insert((&track.material, track.property)) {
                return Err(property_error("material property tracks must be unique"));
            }
            validate_keys(&track.keyframes, false)?;
            let material = self
                .materials()
                .get(&track.material)
                .ok_or_else(|| EzeeError::MaterialNotFound(track.material.clone()))?;
            for key in &track.keyframes {
                let mut candidate = material.clone();
                track.property.apply(&mut candidate, &key.value)?;
            }
        }
        Ok(())
    }

    pub(super) fn set_property_keyframe(
        &mut self,
        target: PropertyTarget,
        keyframe: PropertyKeyframe,
    ) -> Result<CommandResult> {
        self.property_base_value(&target)?;
        valid_frame(keyframe.frame)?;
        let keys = match &target {
            PropertyTarget::Modifier {
                object_id,
                modifier_id,
                property,
            } => {
                let object = self.object_mut(*object_id)?;
                if !object
                    .modifier_property_tracks
                    .iter()
                    .any(|t| t.modifier_id == *modifier_id && t.property == *property)
                {
                    object.modifier_property_tracks.push(ModifierPropertyTrack {
                        modifier_id: *modifier_id,
                        property: *property,
                        keyframes: Vec::new(),
                    });
                    object
                        .modifier_property_tracks
                        .sort_by_key(|track| (track.modifier_id, track.property));
                }
                &mut object
                    .modifier_property_tracks
                    .iter_mut()
                    .find(|t| t.modifier_id == *modifier_id && t.property == *property)
                    .expect("inserted")
                    .keyframes
            }
            PropertyTarget::Material { material, property } => {
                let tracks = &mut self.contents.material_property_tracks;
                if !tracks
                    .iter()
                    .any(|t| t.material == *material && t.property == *property)
                {
                    tracks.push(MaterialPropertyTrack {
                        material: material.clone(),
                        property: *property,
                        keyframes: Vec::new(),
                    });
                    tracks
                        .sort_by(|a, b| (&a.material, a.property).cmp(&(&b.material, b.property)));
                }
                &mut tracks
                    .iter_mut()
                    .find(|t| t.material == *material && t.property == *property)
                    .expect("inserted")
                    .keyframes
            }
        };
        keys.retain(|key| (key.frame - keyframe.frame).abs() > 1.0e-5);
        keys.push(keyframe);
        keys.sort_by(|a, b| a.frame.total_cmp(&b.frame));
        let keyframe_count = keys.len();
        Ok(CommandResult::PropertyAnimationChanged {
            target,
            keyframe_count,
        })
    }

    pub(super) fn remove_property_keys(
        &mut self,
        target: PropertyTarget,
        frame: Option<f32>,
    ) -> Result<CommandResult> {
        self.property_base_value(&target)?;
        if let Some(frame) = frame {
            valid_frame(frame)?;
        }
        let remove = |keys: &mut Vec<PropertyKeyframe>| -> Result<usize> {
            let before = keys.len();
            keys.retain(|key| frame.is_some_and(|frame| (key.frame - frame).abs() > 1.0e-5));
            if before == keys.len() {
                return Err(property_error(
                    "property keyframe was not found at that frame",
                ));
            }
            Ok(keys.len())
        };
        let keyframe_count = match &target {
            PropertyTarget::Modifier {
                object_id,
                modifier_id,
                property,
            } => {
                let tracks = &mut self.object_mut(*object_id)?.modifier_property_tracks;
                let track = tracks
                    .iter_mut()
                    .find(|t| t.modifier_id == *modifier_id && t.property == *property)
                    .ok_or_else(|| property_error("property track was not found"))?;
                let count = remove(&mut track.keyframes)?;
                tracks.retain(|track| !track.keyframes.is_empty());
                count
            }
            PropertyTarget::Material { material, property } => {
                let tracks = &mut self.contents.material_property_tracks;
                let track = tracks
                    .iter_mut()
                    .find(|t| t.material == *material && t.property == *property)
                    .ok_or_else(|| property_error("property track was not found"))?;
                let count = remove(&mut track.keyframes)?;
                tracks.retain(|track| !track.keyframes.is_empty());
                count
            }
        };
        Ok(CommandResult::PropertyAnimationChanged {
            target,
            keyframe_count,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{render_scene_at, CommandResult};

    fn fixture() -> (Scene, ObjectId, ModifierId) {
        let mut scene = Scene::default();
        let result = scene
            .execute(Command::CreateCube {
                name: "Animated".into(),
                size: 2.0,
            })
            .unwrap();
        let CommandResult::ObjectCreated { id } = result.results[0] else {
            panic!("cube")
        };
        let result = scene
            .execute(Command::AddTransform {
                object_id: id,
                name: "Motion".into(),
                transform: Transform::default(),
            })
            .unwrap();
        let CommandResult::ModifierChanged { modifier_id, .. } = result.results[0] else {
            panic!("modifier")
        };
        scene
            .execute(Command::CreateMaterial {
                material: Material {
                    name: "Paint".into(),
                    ..Material::default()
                },
            })
            .unwrap();
        scene
            .execute(Command::AssignMaterial {
                object_id: id,
                material: "Paint".into(),
            })
            .unwrap();
        (scene, id, modifier_id)
    }

    fn modifier_target(
        object_id: ObjectId,
        modifier_id: ModifierId,
        property: ModifierProperty,
    ) -> PropertyTarget {
        PropertyTarget::Modifier {
            object_id,
            modifier_id,
            property,
        }
    }

    fn material_target(property: MaterialProperty) -> PropertyTarget {
        PropertyTarget::Material {
            material: "Paint".into(),
            property,
        }
    }

    fn key(
        target: &PropertyTarget,
        frame: f32,
        value: PropertyValue,
        interpolation: Interpolation,
    ) -> Command {
        Command::SetPropertyKeyframe {
            target: target.clone(),
            keyframe: PropertyKeyframe {
                frame,
                value,
                interpolation,
            },
        }
    }

    fn scalar_key(target: &PropertyTarget, frame: f32, value: f32) -> Command {
        key(
            target,
            frame,
            PropertyValue::Scalar(value),
            Interpolation::Linear,
        )
    }

    fn assert_near(a: f32, b: f32) {
        assert!((a - b).abs() < 1.0e-5, "{a} != {b}");
    }

    #[test]
    fn property_scalar_sampling_insert_clear_and_source_preservation() {
        let (mut scene, id, modifier_id) = fixture();
        let target = modifier_target(id, modifier_id, ModifierProperty::TransformTranslationX);
        let source = scene.object(id).unwrap().mesh.clone();
        scene.execute(scalar_key(&target, 2.0, 0.0)).unwrap();
        scene.execute(scalar_key(&target, 12.0, 4.0)).unwrap();
        for (frame, x) in [(0.0, 0.0), (2.0, 0.0), (7.0, 2.0), (12.0, 4.0), (20.0, 4.0)] {
            assert_eq!(
                scene.property_value_at(&target, frame).unwrap(),
                PropertyValue::Scalar(x)
            );
            for (a, b) in scene
                .object(id)
                .unwrap()
                .evaluate_at(EvaluationTarget::Viewport, frame)
                .unwrap()
                .vertices
                .iter()
                .zip(&source.vertices)
            {
                assert_near(a.position[0], b.position[0] + x);
            }
        }
        scene
            .execute(Command::InsertPropertyKeyframe {
                target: target.clone(),
                frame: 7.0,
            })
            .unwrap();
        assert_eq!(
            scene.property_tracks()[0].keyframes[1].value,
            PropertyValue::Scalar(2.0)
        );
        assert_eq!(
            scene.property_base_value(&target).unwrap(),
            PropertyValue::Scalar(0.0)
        );
        assert_eq!(scene.object(id).unwrap().mesh, source);
        scene
            .execute(Command::ClearPropertyTrack {
                target: target.clone(),
            })
            .unwrap();
        assert!(scene.property_tracks().is_empty());
        assert_eq!(
            scene.property_value_at(&target, 7.0).unwrap(),
            PropertyValue::Scalar(0.0)
        );
        scene.undo().unwrap();
        assert_eq!(
            scene.property_value_at(&target, 7.0).unwrap(),
            PropertyValue::Scalar(2.0)
        );
        scene.redo().unwrap();
        assert!(scene.property_tracks().is_empty());
    }

    #[test]
    fn property_integer_boolean_tracks_require_step_and_never_round() {
        let (mut scene, id, _) = fixture();
        let result = scene
            .execute(Command::AddArray {
                object_id: id,
                name: "Copies".into(),
                count: 1,
                offset: [3.0, 0.0, 0.0],
                object_offset: Transform::default(),
            })
            .unwrap();
        let CommandResult::ModifierChanged { modifier_id, .. } = result.results[0] else {
            panic!("array")
        };
        let target = modifier_target(id, modifier_id, ModifierProperty::ArrayCount);
        let before = scene.digest().unwrap();
        assert!(scene.execute(scalar_key(&target, 0.0, 2.0)).is_err());
        assert!(scene
            .execute(key(
                &target,
                0.0,
                PropertyValue::Scalar(2.5),
                Interpolation::Step
            ))
            .is_err());
        assert_eq!(before, scene.digest().unwrap());
        scene
            .execute(key(
                &target,
                0.0,
                PropertyValue::Scalar(1.0),
                Interpolation::Step,
            ))
            .unwrap();
        scene
            .execute(key(
                &target,
                10.0,
                PropertyValue::Scalar(3.0),
                Interpolation::Step,
            ))
            .unwrap();
        assert_eq!(
            scene.property_value_at(&target, 9.99).unwrap(),
            PropertyValue::Scalar(1.0)
        );
        assert_eq!(
            scene.property_value_at(&target, 10.0).unwrap(),
            PropertyValue::Scalar(3.0)
        );
        scene
            .execute(Command::InsertPropertyKeyframe {
                target: target.clone(),
                frame: 5.0,
            })
            .unwrap();
        assert!(scene
            .property_tracks()
            .iter()
            .find(|t| t.target == target)
            .unwrap()
            .keyframes
            .iter()
            .all(|k| k.interpolation == Interpolation::Step));
        let json = serde_json::to_value(Command::SetPropertyKeyframe {
            target,
            keyframe: PropertyKeyframe {
                frame: 0.0,
                value: PropertyValue::Boolean(true),
                interpolation: Interpolation::Step,
            },
        })
        .unwrap();
        assert_eq!(json["args"]["keyframe"]["value"], true);
    }

    #[test]
    fn property_color_sampling_uses_scene_linear_rgb_and_drives_cpu_render() {
        let (mut scene, _, _) = fixture();
        let target = material_target(MaterialProperty::BaseColor);
        scene
            .execute(key(
                &target,
                0.0,
                PropertyValue::Vector3([1.0, 0.0, 0.0]),
                Interpolation::Linear,
            ))
            .unwrap();
        scene
            .execute(key(
                &target,
                10.0,
                PropertyValue::Vector3([0.0, 0.0, 1.0]),
                Interpolation::Linear,
            ))
            .unwrap();
        assert_eq!(
            scene.material_at("Paint", 5.0).unwrap().base_color,
            [0.5, 0.0, 0.5, 1.0]
        );
        assert_eq!(
            scene.materials()["Paint"].base_color,
            Material::default().base_color
        );
        let settings = crate::RenderSettings {
            width: 24,
            height: 24,
            samples: 1,
            ..crate::RenderSettings::default()
        };
        let a = render_scene_at(&scene, &settings, 0.0).unwrap();
        let b = render_scene_at(&scene, &settings, 10.0).unwrap();
        assert_ne!(a.pixels, b.pixels);
        let before = scene.digest().unwrap();
        assert!(scene
            .execute(key(
                &target,
                20.0,
                PropertyValue::Vector3([2.0, 0.0, 0.0]),
                Interpolation::Linear
            ))
            .is_err());
        assert!(scene.execute(scalar_key(&target, 20.0, 0.5)).is_err());
        assert_eq!(before, scene.digest().unwrap());
    }

    #[test]
    fn property_rename_remove_and_modifier_lifecycle_are_undoable() {
        let (mut scene, id, modifier_id) = fixture();
        let target = material_target(MaterialProperty::Roughness);
        scene.execute(scalar_key(&target, 0.0, 0.2)).unwrap();
        let mut renamed = scene.materials()["Paint"].clone();
        renamed.name = "Coat".into();
        scene
            .execute(Command::SetMaterial {
                name: "Paint".into(),
                material: renamed,
            })
            .unwrap();
        assert_eq!(scene.material_at("Coat", 5.0).unwrap().roughness, 0.2);
        assert_eq!(scene.material_property_tracks()[0].material, "Coat");
        scene
            .execute(Command::RemoveMaterial {
                name: "Coat".into(),
                unassign: true,
            })
            .unwrap();
        assert!(scene.material_property_tracks().is_empty());
        scene.undo().unwrap();
        assert_eq!(scene.material_property_tracks()[0].material, "Coat");
        let target = modifier_target(id, modifier_id, ModifierProperty::TransformScaleX);
        scene.execute(scalar_key(&target, 0.0, 2.0)).unwrap();
        let before = scene.digest().unwrap();
        assert!(scene
            .execute(Command::ApplyModifier {
                object_id: id,
                modifier_id,
                target: EvaluationTarget::Viewport
            })
            .is_err());
        assert_eq!(before, scene.digest().unwrap());
        scene
            .execute(Command::RemoveModifier {
                object_id: id,
                modifier_id,
            })
            .unwrap();
        assert!(scene
            .object(id)
            .unwrap()
            .modifier_property_tracks
            .is_empty());
        scene.undo().unwrap();
        assert_eq!(
            scene.property_value_at(&target, 0.0).unwrap(),
            PropertyValue::Scalar(2.0)
        );
    }

    #[test]
    fn property_dry_run_rollback_save_migrate_and_replay() {
        let (mut scene, id, modifier_id) = fixture();
        let target = modifier_target(id, modifier_id, ModifierProperty::TransformScaleZ);
        let before = scene.digest().unwrap();
        let revision = scene.revision;
        scene
            .execute_batch(
                scene.project_id,
                revision,
                vec![scalar_key(&target, 0.0, 2.0)],
                true,
            )
            .unwrap();
        assert_eq!(before, scene.digest().unwrap());
        assert_eq!(revision, scene.revision);
        assert!(scene
            .execute_batch(
                scene.project_id,
                revision,
                vec![
                    scalar_key(&target, 0.0, 2.0),
                    scalar_key(&target, 10.0, -1.0)
                ],
                false
            )
            .is_err());
        assert_eq!(before, scene.digest().unwrap());
        scene.execute(scalar_key(&target, 0.0, 2.0)).unwrap();
        scene.execute(scalar_key(&target, 10.0, 4.0)).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tracks.ezee");
        scene.save(&path).unwrap();
        let opened = Scene::open(&path).unwrap();
        assert_eq!(opened.digest().unwrap(), scene.digest().unwrap());
        assert_eq!(
            opened.property_value_at(&target, 5.0).unwrap(),
            PropertyValue::Scalar(3.0)
        );
        let replay = scene.command_log_file().unwrap().replay().unwrap();
        assert_eq!(replay.digest().unwrap(), scene.digest().unwrap());
        let mut legacy = serde_json::to_value(&scene).unwrap();
        legacy["schema_version"] = serde_json::json!(19);
        legacy["contents"]["objects"][id.0.to_string()]
            .as_object_mut()
            .unwrap()
            .remove("modifier_property_tracks");
        std::fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let migrated = Scene::open(&path).unwrap();
        assert_eq!(migrated.schema_version, CURRENT_SCHEMA_VERSION);
        assert!(migrated.property_tracks().is_empty());
        assert_eq!(bytes, std::fs::read(&path).unwrap());
    }

    #[test]
    fn property_tracks_follow_detach_and_explicit_attach_bake() {
        let (mut scene, id, modifier_id) = fixture();
        let target = modifier_target(id, modifier_id, ModifierProperty::TransformTranslationY);
        scene.execute(scalar_key(&target, 0.0, 1.0)).unwrap();
        let faces = scene
            .object(id)
            .unwrap()
            .mesh
            .faces
            .iter()
            .map(|face| face.id)
            .collect();
        let result = scene
            .execute(Command::DetachFaces {
                object_id: id,
                face_ids: faces,
                name: "Copy".into(),
                copy: true,
            })
            .unwrap();
        let CommandResult::ObjectDetached {
            object_id: copy, ..
        } = result.results[0]
        else {
            panic!("detach")
        };
        assert_eq!(
            scene.object(copy).unwrap().modifier_property_tracks,
            scene.object(id).unwrap().modifier_property_tracks
        );
        let before = scene.digest().unwrap();
        assert!(scene
            .execute(Command::AttachObjects {
                target_object_id: id,
                object_ids: vec![copy],
                bake_evaluated: false,
                evaluation_target: EvaluationTarget::Viewport
            })
            .is_err());
        assert_eq!(before, scene.digest().unwrap());
        scene
            .execute(Command::AttachObjects {
                target_object_id: id,
                object_ids: vec![copy],
                bake_evaluated: true,
                evaluation_target: EvaluationTarget::Viewport,
            })
            .unwrap();
        assert!(scene
            .object(id)
            .unwrap()
            .modifier_property_tracks
            .is_empty());
        assert!(scene.object(copy).is_err());
        scene.undo().unwrap();
        assert_eq!(scene.property_tracks().len(), 2);
    }

    #[test]
    fn property_gl_tf_samples_current_frame_and_warns_about_tracks() {
        let (mut scene, _, _) = fixture();
        let target = material_target(MaterialProperty::Metallic);
        scene.execute(scalar_key(&target, 0.0, 0.0)).unwrap();
        scene.execute(scalar_key(&target, 10.0, 1.0)).unwrap();
        scene.execute(Command::SetFrame { frame: 5.0 }).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("animated.gltf");
        let report = scene.export_gltf(&path).unwrap();
        assert!(report
            .warnings
            .iter()
            .any(|warning| warning.contains("property animation")
                && warning.contains("current frame 5")));
        let document: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(
            document["materials"][0]["pbrMetallicRoughness"]["metallicFactor"],
            0.5
        );
    }

    #[test]
    fn property_invalid_targets_and_key_layouts_reject_atomically() {
        let (mut scene, id, modifier_id) = fixture();
        let before = scene.digest().unwrap();
        for target in [
            modifier_target(id, modifier_id, ModifierProperty::BevelWidth),
            modifier_target(id, ModifierId(999), ModifierProperty::TransformScaleX),
            modifier_target(
                ObjectId(999),
                modifier_id,
                ModifierProperty::TransformScaleX,
            ),
            PropertyTarget::Material {
                material: "Missing".into(),
                property: MaterialProperty::Roughness,
            },
        ] {
            assert!(scene.execute(scalar_key(&target, 0.0, 0.5)).is_err());
            assert_eq!(before, scene.digest().unwrap());
        }
        let target = modifier_target(id, modifier_id, ModifierProperty::TransformScaleX);
        assert!(scene.execute(scalar_key(&target, -1.0, 2.0)).is_err());
        assert!(scene.execute(scalar_key(&target, 0.0, f32::NAN)).is_err());
        scene.execute(scalar_key(&target, 0.0, 2.0)).unwrap();
        let mut value = serde_json::to_value(&scene).unwrap();
        let tracks =
            &mut value["contents"]["objects"][id.0.to_string()]["modifier_property_tracks"];
        let duplicate = tracks[0].clone();
        tracks.as_array_mut().unwrap().push(duplicate);
        let invalid: Scene = serde_json::from_value(value).unwrap();
        assert!(invalid.validate().is_err());
        scene
            .execute(Command::RemovePropertyKeyframe { target, frame: 0.0 })
            .unwrap();
        assert!(scene.property_tracks().is_empty());
    }

    #[test]
    fn property_bevel_masks_and_custom_profiles_keep_coupled_validation() {
        let (mut scene, id, _) = fixture();
        let vertex = scene.object(id).unwrap().mesh.vertices[0].id;
        let result = scene
            .execute(Command::AddBevel {
                object_id: id,
                name: "Vertex bevel".into(),
                width: 0.1,
                segments: 1,
                profile: 0.5,
                edge_mask: vec![],
                vertex_mask: vec![vertex],
            })
            .unwrap();
        let CommandResult::ModifierChanged { modifier_id, .. } = result.results[0] else {
            panic!("bevel")
        };
        let target = modifier_target(id, modifier_id, ModifierProperty::BevelSegments);
        let before = scene.digest().unwrap();
        assert!(scene
            .execute(key(
                &target,
                10.0,
                PropertyValue::Scalar(2.0),
                Interpolation::Step
            ))
            .is_err());
        let target = modifier_target(id, modifier_id, ModifierProperty::BevelProfile);
        assert!(scene.execute(scalar_key(&target, 10.0, 0.7)).is_err());
        assert_eq!(before, scene.digest().unwrap());
        scene
            .execute(Command::RemoveModifier {
                object_id: id,
                modifier_id,
            })
            .unwrap();
        let result = scene
            .execute(Command::AddBevel {
                object_id: id,
                name: "Custom bevel".into(),
                width: 0.1,
                segments: 2,
                profile: 0.5,
                edge_mask: vec![],
                vertex_mask: vec![],
            })
            .unwrap();
        let CommandResult::ModifierChanged { modifier_id, .. } = result.results[0] else {
            panic!("bevel")
        };
        let mut modifier = scene
            .object(id)
            .unwrap()
            .modifiers
            .iter()
            .find(|modifier| modifier.id() == modifier_id)
            .unwrap()
            .clone();
        let Modifier::Bevel(bevel) = &mut modifier else {
            panic!("bevel")
        };
        bevel.profile_curve = Some(vec![[1.0, 0.0], [0.3, 0.3], [0.0, 1.0]]);
        scene
            .execute(Command::SetModifier {
                object_id: id,
                modifier,
            })
            .unwrap();
        let target = modifier_target(id, modifier_id, ModifierProperty::BevelSegments);
        assert!(scene
            .execute(key(
                &target,
                10.0,
                PropertyValue::Scalar(3.0),
                Interpolation::Step
            ))
            .is_err());
        scene
            .execute(key(
                &target,
                10.0,
                PropertyValue::Scalar(2.0),
                Interpolation::Step,
            ))
            .unwrap();
        let target = modifier_target(id, modifier_id, ModifierProperty::BevelWidth);
        scene.execute(scalar_key(&target, 0.0, 0.1)).unwrap();
        scene.execute(scalar_key(&target, 10.0, 0.2)).unwrap();
        for frame in [0.0, 2.5, 5.0, 7.5, 10.0] {
            scene
                .object(id)
                .unwrap()
                .evaluate_at(EvaluationTarget::Viewport, frame)
                .unwrap();
        }
    }

    #[test]
    fn property_future_geometry_failure_is_reported_and_frame_commit_rolls_back() {
        let (mut scene, id, _) = fixture();
        let result = scene
            .execute(Command::AddBevel {
                object_id: id,
                name: "Wide bevel".into(),
                width: 0.1,
                segments: 1,
                profile: 0.5,
                edge_mask: vec![],
                vertex_mask: vec![],
            })
            .unwrap();
        let CommandResult::ModifierChanged { modifier_id, .. } = result.results[0] else {
            panic!("bevel")
        };
        let target = modifier_target(id, modifier_id, ModifierProperty::BevelWidth);
        scene.execute(scalar_key(&target, 0.0, 0.1)).unwrap();
        scene.execute(scalar_key(&target, 10.0, 3.0)).unwrap();
        let error = scene
            .object(id)
            .unwrap()
            .evaluate_at(EvaluationTarget::Viewport, 5.0)
            .unwrap_err();
        assert!(
            matches!(error,EzeeError::ModifierEvaluation {modifier_id:failed,..} if failed==modifier_id.0)
        );
        let before = scene.digest().unwrap();
        let revision = scene.revision;
        assert!(scene.execute(Command::SetFrame { frame: 5.0 }).is_err());
        assert_eq!(scene.current_frame, 0.0);
        assert_eq!(scene.revision, revision);
        assert_eq!(scene.digest().unwrap(), before);
    }

    #[test]
    fn property_cache_invalidation_keeps_earlier_static_prefix() {
        let (mut scene, id, _) = fixture();
        let result = scene
            .execute(Command::AddTransform {
                object_id: id,
                name: "Second".into(),
                transform: Transform::default(),
            })
            .unwrap();
        let CommandResult::ModifierChanged { modifier_id, .. } = result.results[0] else {
            panic!("transform")
        };
        let target = modifier_target(id, modifier_id, ModifierProperty::TransformTranslationZ);
        scene.execute(scalar_key(&target, 0.0, 1.0)).unwrap();
        let object = scene.object(id).unwrap();
        object.evaluate_at(EvaluationTarget::Viewport, 0.0).unwrap();
        let before = object.evaluation_cache_stats();
        scene.execute(scalar_key(&target, 0.0, 2.0)).unwrap();
        let object = scene.object(id).unwrap();
        object.evaluate_at(EvaluationTarget::Viewport, 0.0).unwrap();
        assert!(object.evaluation_cache_stats().prefix_hits > before.prefix_hits);
    }
}
