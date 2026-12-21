use crate::{
    Command, CommandLogEntry, CommandLogOperation, CommandOrigin, CommandResult, ComponentId,
    EdgeRef, Execution, EzeeError, GeneralBooleanResult, GeneralBooleanResultLimits,
    GeneralBooleanResultOperation, Mesh, Result,
};
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

/// Internal timing output used only by the opt-in dense-mesh benchmark.
/// The feature-gated entry point keeps this instrumentation out of normal
/// adapter behavior and avoids production logging.
#[doc(hidden)]
#[derive(Clone, Debug, Default)]
pub struct ExecutionStageTimings {
    pub candidate_clone_ms: f64,
    pub candidate_apply_ms: f64,
    pub candidate_validate_ms: f64,
    pub pre_content_digest_ms: f64,
    pub pre_state_digest_ms: f64,
    pub post_content_digest_ms: f64,
    pub post_state_digest_ms: f64,
    pub journal_base_capture_ms: f64,
    pub history_swap_ms: f64,
    pub journal_append_ms: f64,
    pub transaction_id_ms: f64,
    pub execution_response_ms: f64,
}

#[cfg(feature = "bench-internals")]
macro_rules! measure_execution_stage {
    ($stages:ident, $field:ident, $body:expr) => {{
        let started = if $stages.is_some() {
            Some(std::time::Instant::now())
        } else {
            None
        };
        let value = $body;
        if let (Some(stages), Some(started)) = ($stages.as_deref_mut(), started) {
            stages.$field = started.elapsed().as_secs_f64() * 1000.0;
        }
        value
    }};
}

#[cfg(not(feature = "bench-internals"))]
macro_rules! measure_execution_stage {
    ($stages:ident, $field:ident, $body:expr) => {{
        let _ = &$stages;
        $body
    }};
}
use uuid::Uuid;

pub const CURRENT_SCHEMA_VERSION: u32 = 22;

#[path = "scene_boolean.rs"]
mod scene_boolean;
pub use scene_boolean::BooleanModifier;

#[path = "scene_property.rs"]
mod property_animation;
pub use property_animation::*;

#[path = "scene_combine.rs"]
mod object_combine;

#[path = "scene_transform.rs"]
mod object_transform;
pub use object_transform::TransformChannels;

#[path = "scene_simple_deform.rs"]
mod simple_deform;
pub use simple_deform::{SimpleDeformAxis, SimpleDeformMode, SimpleDeformModifier};

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(transparent)]
pub struct ObjectId(pub u64);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Transform {
    pub translation: [f32; 3],
    /// Intrinsic XYZ Euler angles, in degrees. Internal evaluation uses radians.
    pub rotation_degrees: [f32; 3],
    pub scale: [f32; 3],
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            translation: [0.0; 3],
            rotation_degrees: [0.0; 3],
            scale: [1.0; 3],
        }
    }
}

impl Transform {
    pub fn matrix(&self) -> Mat4 {
        let r = self.rotation_degrees.map(f32::to_radians);
        Mat4::from_scale_rotation_translation(
            Vec3::from(self.scale),
            Quat::from_euler(EulerRot::XYZ, r[0], r[1], r[2]),
            Vec3::from(self.translation),
        )
    }
    pub(crate) fn validate(&self) -> Result<()> {
        if self
            .translation
            .iter()
            .chain(&self.rotation_degrees)
            .chain(&self.scale)
            .any(|v| !v.is_finite())
            || self.scale.iter().any(|s| *s <= 1.0e-6)
        {
            return Err(EzeeError::InvalidArgument(
                "transform values must be finite; scale must be positive".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TransformKeyframe {
    pub frame: f32,
    pub transform: Transform,
    #[serde(default)]
    pub interpolation: Interpolation,
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Interpolation {
    #[default]
    Linear,
    Step,
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(transparent)]
pub struct ShapeKeyId(pub u64);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShapeKeyVertex {
    pub vertex_id: ComponentId,
    pub position: [f32; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShapeKeyKeyframe {
    pub frame: f32,
    pub weight: f32,
    #[serde(default)]
    pub interpolation: Interpolation,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct AnimationSettings {
    pub frame_start: f32,
    pub frame_end: f32,
    pub frame_rate: f32,
}

impl Default for AnimationSettings {
    fn default() -> Self {
        Self {
            frame_start: 0.0,
            frame_end: 120.0,
            frame_rate: 24.0,
        }
    }
}

impl AnimationSettings {
    fn validate(&self) -> Result<()> {
        if !self.frame_start.is_finite()
            || !self.frame_end.is_finite()
            || !self.frame_rate.is_finite()
            || !(0.0..=1_000_000.0).contains(&self.frame_start)
            || !(0.0..=1_000_000.0).contains(&self.frame_end)
            || self.frame_end <= self.frame_start
            || !(1.0..=240.0).contains(&self.frame_rate)
        {
            return Err(EzeeError::InvalidArgument(
                "animation range must have finite frames with 0 <= start < end <= 1000000 and frame rate in [1,240]".into(),
            ));
        }
        Ok(())
    }
}

/// A named, reusable transform and shape-key action.  Actions intentionally
/// stay independent of the live object tracks: an action can be authored,
/// duplicated, and evaluated against an object without mutating that object.
/// Property and constraint tracks remain outside this bounded first slice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnimationAction {
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transform_tracks: Vec<AnimationTransformTrack>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shape_key_tracks: Vec<AnimationShapeKeyTrack>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnimationTransformTrack {
    pub object_id: ObjectId,
    pub keyframes: Vec<TransformKeyframe>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnimationShapeKeyTrack {
    pub object_id: ObjectId,
    pub shape_key_id: ShapeKeyId,
    pub keyframes: Vec<ShapeKeyKeyframe>,
}

impl AnimationAction {
    fn validate(&self) -> Result<()> {
        validate_name(&self.name)?;
        let mut objects = BTreeSet::new();
        for track in &self.transform_tracks {
            if !objects.insert(track.object_id) || track.keyframes.is_empty() {
                return Err(EzeeError::InvalidArgument(
                    "animation action transform tracks must be non-empty and unique by object"
                        .into(),
                ));
            }
            validate_transform_keyframes(&track.keyframes)?;
        }
        let mut shape_tracks = BTreeSet::new();
        for track in &self.shape_key_tracks {
            if !shape_tracks.insert((track.object_id, track.shape_key_id))
                || track.keyframes.is_empty()
            {
                return Err(EzeeError::InvalidArgument(
                    "animation action shape-key tracks must be non-empty and unique by object and shape key".into(),
                ));
            }
            validate_shape_key_keyframes(&track.keyframes)?;
        }
        if self.transform_tracks.is_empty() && self.shape_key_tracks.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "animation action must contain at least one track".into(),
            ));
        }
        Ok(())
    }

    fn transform_track(&self, object_id: ObjectId) -> Option<&AnimationTransformTrack> {
        self.transform_tracks
            .iter()
            .find(|track| track.object_id == object_id)
    }

    fn shape_key_track(
        &self,
        object_id: ObjectId,
        shape_key_id: ShapeKeyId,
    ) -> Option<&AnimationShapeKeyTrack> {
        self.shape_key_tracks
            .iter()
            .find(|track| track.object_id == object_id && track.shape_key_id == shape_key_id)
    }
}

/// A timeline strip that maps a clip-local range onto a named action range.
/// When `loop` is true, frames outside the clip range wrap deterministically.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnimationClip {
    pub name: String,
    pub action: String,
    pub frame_start: f32,
    pub frame_end: f32,
    pub action_frame_start: f32,
    pub action_frame_end: f32,
    #[serde(default)]
    pub looped: bool,
}

impl AnimationClip {
    fn validate(&self) -> Result<()> {
        validate_name(&self.name)?;
        validate_name(&self.action)?;
        for frame in [
            self.frame_start,
            self.frame_end,
            self.action_frame_start,
            self.action_frame_end,
        ] {
            valid_frame(frame)?;
        }
        if self.frame_end <= self.frame_start || self.action_frame_end <= self.action_frame_start {
            return Err(EzeeError::InvalidArgument(
                "animation clip ranges must have finite increasing endpoints".into(),
            ));
        }
        Ok(())
    }

    /// Map a scene frame to the referenced action frame, clamping or looping
    /// according to the strip settings.
    pub fn map_frame(&self, frame: f32) -> Result<f32> {
        self.validate()?;
        valid_frame(frame)?;
        let clip_length = self.frame_end - self.frame_start;
        let local = if self.looped {
            (frame - self.frame_start).rem_euclid(clip_length)
        } else {
            (frame - self.frame_start).clamp(0.0, clip_length)
        };
        let fraction = local / clip_length;
        Ok(self.action_frame_start + (self.action_frame_end - self.action_frame_start) * fraction)
    }
}

fn validate_transform_keyframes(keyframes: &[TransformKeyframe]) -> Result<()> {
    let mut frames = BTreeSet::new();
    for keyframe in keyframes {
        valid_frame(keyframe.frame)?;
        keyframe.transform.validate()?;
        if !frames.insert(keyframe.frame.to_bits()) {
            return Err(EzeeError::InvalidArgument(
                "animation transform keyframe frames must be unique".into(),
            ));
        }
    }
    if keyframes
        .windows(2)
        .any(|pair| pair[0].frame >= pair[1].frame)
    {
        return Err(EzeeError::InvalidArgument(
            "animation transform keyframes must be sorted by increasing frame".into(),
        ));
    }
    Ok(())
}

fn validate_shape_key_keyframes(keyframes: &[ShapeKeyKeyframe]) -> Result<()> {
    let mut frames = BTreeSet::new();
    for keyframe in keyframes {
        valid_frame(keyframe.frame)?;
        if !keyframe.weight.is_finite() || !frames.insert(keyframe.frame.to_bits()) {
            return Err(EzeeError::InvalidArgument(
                "animation shape-key keyframes must have finite, unique frames and weights".into(),
            ));
        }
    }
    if keyframes
        .windows(2)
        .any(|pair| pair[0].frame >= pair[1].frame)
    {
        return Err(EzeeError::InvalidArgument(
            "animation shape-key keyframes must be sorted by increasing frame".into(),
        ));
    }
    Ok(())
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKeyBlendMode {
    /// Preserve historical ordered replacement of each authored vertex.
    #[default]
    LegacyOverride,
    /// Add weight * (target - basis) to the result of previous targets.
    Additive,
}

impl ShapeKeyBlendMode {
    fn is_legacy(&self) -> bool {
        *self == Self::LegacyOverride
    }

    pub fn valid_weight(self, weight: f32) -> bool {
        weight.is_finite()
            && match self {
                Self::LegacyOverride => (0.0..=1.0).contains(&weight),
                Self::Additive => true,
            }
    }
}

fn is_zero_weight(weight: &f32) -> bool {
    *weight == 0.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShapeKey {
    pub id: ShapeKeyId,
    pub name: String,
    /// Object-local positions for vertices that differ from the basis.
    pub vertices: Vec<ShapeKeyVertex>,
    pub keyframes: Vec<ShapeKeyKeyframe>,
    #[serde(default, skip_serializing_if = "ShapeKeyBlendMode::is_legacy")]
    pub blend_mode: ShapeKeyBlendMode,
    #[serde(default, skip_serializing_if = "is_zero_weight")]
    pub default_weight: f32,
}

impl ShapeKey {
    pub fn weight_at(&self, frame: f32) -> f32 {
        if self.keyframes.is_empty() {
            self.default_weight
        } else if self.blend_mode == ShapeKeyBlendMode::Additive {
            let right = self
                .keyframes
                .partition_point(|key| key.frame <= frame)
                .min(self.keyframes.len() - 1);
            let left = if self.keyframes[right].frame <= frame {
                right
            } else {
                right.saturating_sub(1)
            };
            let a = &self.keyframes[left];
            let b = &self.keyframes[right];
            if left == right || a.interpolation == Interpolation::Step {
                a.weight
            } else {
                let blend = ((f64::from(frame) - f64::from(a.frame))
                    / (f64::from(b.frame) - f64::from(a.frame)))
                .clamp(0.0, 1.0);
                (f64::from(a.weight) + (f64::from(b.weight) - f64::from(a.weight)) * blend) as f32
            }
        } else {
            sample_shape_key_weight(&self.keyframes, frame)
        }
    }
}

fn valid_frame(frame: f32) -> Result<()> {
    if !frame.is_finite() || !(0.0..=1_000_000.0).contains(&frame) {
        return Err(EzeeError::InvalidArgument(
            "animation frame must be finite and in [0,1000000]".into(),
        ));
    }
    Ok(())
}

/// How a material contributes to the visible surface.
///
/// `AlphaMask` is the compatibility default used by projects created before
/// blended materials existed: base-color alpha below 0.5 discards the hit and
/// values at or above 0.5 remain opaque. `Blend` keeps the authored surface
/// colour while compositing the remaining ray/transparency through it. The
/// renderer deliberately keeps refraction and texture-alpha sampling out of
/// this bounded first pass.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum MaterialBlendMode {
    /// Backward-compatible cutout behavior driven by base-color alpha.
    #[default]
    AlphaMask,
    /// Always shade the surface as opaque; base-color alpha is ignored.
    Opaque,
    /// Alpha/transmission composite with straight-through rays.
    Blend,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Material {
    pub name: String,
    /// Scene-linear RGB; alpha below 0.5 is an opaque cutout mask in the
    /// viewport and CPU renderer. Blended transparency/transmission remains
    /// future work.
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    #[serde(default)]
    pub emission_color: [f32; 3],
    #[serde(default)]
    pub emission_strength: f32,
    #[serde(default = "default_ambient_occlusion")]
    pub ambient_occlusion: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_color_texture: Option<crate::TextureRef>,
    /// Tangent-space normal map. Normal maps must be declared linear.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal_texture: Option<crate::TextureRef>,
    /// Grayscale height map used for a bounded normal perturbation. Height
    /// maps must be declared linear; geometry displacement remains future work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_texture: Option<crate::TextureRef>,
    /// Tangent-space normal map strength, bounded to [0, 2].
    #[serde(default = "default_normal_scale")]
    pub normal_scale: f32,
    /// Height-derived normal strength, bounded to [0, 0.25].
    #[serde(default = "default_height_scale")]
    pub height_scale: f32,
    /// Explicit surface compositing mode. Missing values retain the legacy
    /// alpha-mask contract.
    #[serde(default, skip_serializing_if = "is_default_blend_mode")]
    pub blend_mode: MaterialBlendMode,
    /// Straight-through transmission fraction for `Blend`, bounded to [0, 1].
    /// Refraction is intentionally not part of this first bounded path.
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub transmission: f32,
}

fn default_ambient_occlusion() -> f32 {
    1.0
}

fn default_normal_scale() -> f32 {
    1.0
}

fn default_height_scale() -> f32 {
    0.05
}

fn is_default_blend_mode(mode: &MaterialBlendMode) -> bool {
    *mode == MaterialBlendMode::default()
}

fn is_zero_f32(value: &f32) -> bool {
    *value == 0.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TextureRef {
    /// Project-relative path. Absolute paths and parent traversal are rejected.
    pub path: String,
    #[serde(default)]
    pub color_space: crate::TextureColorSpace,
}

impl TextureRef {
    pub fn validate(&self) -> Result<()> {
        if self.path.starts_with(crate::MANAGED_IMAGE_PREFIX) {
            let digest = self
                .path
                .strip_prefix(crate::MANAGED_IMAGE_PREFIX)
                .unwrap_or_default();
            if digest.len() == 68
                && digest.ends_with(".png")
                && digest.as_bytes()[..64]
                    .iter()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte))
            {
                return Ok(());
            }
            return Err(EzeeError::InvalidArgument(
                "managed texture URI must be ezee-managed://<64-hex-digest>.png".into(),
            ));
        }
        if self.path.is_empty()
            || self.path.len() > 1024
            || self.path.contains(['\\', ':'])
            || self.path.chars().any(char::is_control)
            || self
                .path
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..")
        {
            return Err(EzeeError::InvalidArgument(
                "texture path must use project-relative '/' components without roots, drives, '.', '..', or control characters".into(),
            ));
        }
        Ok(())
    }
}

impl Default for Material {
    fn default() -> Self {
        Self {
            name: "Material".into(),
            base_color: [0.5, 0.5, 0.5, 1.0],
            metallic: 0.0,
            roughness: 0.45,
            emission_color: [0.0; 3],
            emission_strength: 0.0,
            ambient_occlusion: 1.0,
            base_color_texture: None,
            normal_texture: None,
            height_texture: None,
            normal_scale: default_normal_scale(),
            height_scale: default_height_scale(),
            blend_mode: MaterialBlendMode::default(),
            transmission: 0.0,
        }
    }
}

/// Convert an sRGB display channel to scene-linear RGB (IEC 61966-2-1).
pub fn srgb_to_linear(channel: f32) -> f32 {
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

/// Convert a scene-linear channel to sRGB; callers clamp for display controls.
pub fn linear_to_srgb(channel: f32) -> f32 {
    if channel <= 0.0031308 {
        channel * 12.92
    } else {
        1.055 * channel.powf(1.0 / 2.4) - 0.055
    }
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(transparent)]
pub struct ModifierId(pub u64);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BevelModifier {
    pub id: ModifierId,
    pub name: String,
    pub width: f32,
    #[schemars(range(min = 1, max = 16))]
    pub segments: u32,
    #[schemars(range(min = 0.05, max = 0.95))]
    pub profile: f32,
    #[serde(default)]
    pub miter: crate::MiterMode,
    #[serde(default)]
    pub clamp_overlap: bool,
    /// Optional normalized sampled edge profile. Scalar profile is used when
    /// absent; vertex-mask bevel intentionally has no custom curve.
    #[serde(default)]
    #[schemars(length(min = 2, max = 17))]
    pub profile_curve: Option<Vec<[f32; 2]>>,
    /// Empty masks preserve the original all-edge behavior. Exactly one mask
    /// may be populated; IDs are resolved against the current stack input.
    #[serde(default)]
    pub edge_mask: Vec<EdgeRef>,
    #[serde(default)]
    pub vertex_mask: Vec<ComponentId>,
    /// Missing values preserve the original closed-source behavior.
    #[serde(default)]
    pub boundary_mode: crate::BevelBoundaryMode,
    pub enabled: bool,
    pub show_viewport: bool,
    pub show_render: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MirrorAxis {
    X,
    Y,
    Z,
}

impl Default for MirrorAxis {
    fn default() -> Self {
        Self::X
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MirrorModifier {
    pub id: ModifierId,
    pub name: String,
    #[serde(default)]
    pub axis: MirrorAxis,
    #[serde(default)]
    pub merge: bool,
    #[serde(default)]
    pub clipping: bool,
    #[serde(default)]
    pub bisect: bool,
    #[serde(default = "default_mirror_merge_distance")]
    pub merge_distance: f32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub show_viewport: bool,
    #[serde(default = "default_true")]
    pub show_render: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArrayModifier {
    pub id: ModifierId,
    pub name: String,
    #[schemars(range(min = 1, max = 1000))]
    pub count: u32,
    /// Constant object-local translation added for each successive copy.
    #[serde(default)]
    pub offset: [f32; 3],
    /// Object-space transform repeatedly applied for each successive copy.
    #[serde(default)]
    pub object_offset: Transform,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub show_viewport: bool,
    #[serde(default = "default_true")]
    pub show_render: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SolidifyModifier {
    pub id: ModifierId,
    pub name: String,
    #[schemars(range(min = 0.000001, max = 1000.0))]
    pub thickness: f32,
    #[schemars(range(min = -1.0, max = 1.0))]
    #[serde(default)]
    pub offset: f32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub show_viewport: bool,
    #[serde(default = "default_true")]
    pub show_render: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SubdivisionModifier {
    pub id: ModifierId,
    pub name: String,
    /// Catmull-Clark levels evaluated in the interactive viewport.
    #[schemars(range(min = 0, max = 4))]
    #[serde(default)]
    pub levels: u32,
    /// Catmull-Clark levels used for final/render evaluation.
    #[schemars(range(min = 0, max = 4))]
    #[serde(default)]
    pub render_levels: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub show_viewport: bool,
    #[serde(default = "default_true")]
    pub show_render: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WeightedNormalModifier {
    pub id: ModifierId,
    pub name: String,
    /// Blend between the original face normal (0) and the area-weighted
    /// corner normal (1).
    #[schemars(range(min = 0.0, max = 1.0))]
    #[serde(default = "default_weighted_normal_strength")]
    pub strength: f32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub show_viewport: bool,
    #[serde(default = "default_true")]
    pub show_render: bool,
}

/// Non-destructive object-local affine transform at an explicit stack position.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TransformModifier {
    pub id: ModifierId,
    pub name: String,
    pub transform: Transform,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub show_viewport: bool,
    #[serde(default = "default_true")]
    pub show_render: bool,
}

pub(crate) fn default_mirror_merge_distance() -> f32 {
    0.001
}

fn default_true() -> bool {
    true
}

pub(crate) fn default_weighted_normal_strength() -> f32 {
    1.0
}

impl MirrorModifier {
    fn evaluate(&self, mesh: &mut Mesh) -> Result<()> {
        *mesh = mesh.mirror(
            self.axis,
            self.merge,
            self.clipping,
            self.bisect,
            self.merge_distance,
        )?;
        Ok(())
    }
}

impl ArrayModifier {
    fn evaluate(&self, mesh: &mut Mesh) -> Result<()> {
        *mesh = mesh.array(self.count, self.offset, &self.object_offset)?;
        Ok(())
    }
}

impl SolidifyModifier {
    fn evaluate(&self, mesh: &mut Mesh) -> Result<()> {
        *mesh = mesh.solidify(self.thickness, self.offset)?;
        Ok(())
    }
}

impl SubdivisionModifier {
    fn evaluate(&self, mesh: &mut Mesh, target: EvaluationTarget) -> Result<()> {
        let levels = match target {
            EvaluationTarget::Viewport => self.levels,
            EvaluationTarget::Render => self.render_levels,
        };
        *mesh = mesh.subdivide(levels)?;
        Ok(())
    }
}

impl WeightedNormalModifier {
    fn evaluate(&self, mesh: &mut Mesh) -> Result<()> {
        mesh.weighted_normals()?;
        if self.strength < 1.0 - 1.0e-6 {
            let mut blended = mesh.corner_normals.clone();
            for face in &mesh.faces {
                let face_normal = mesh.normal(face)?.to_array();
                if let Some(normals) = blended.get_mut(&face.id) {
                    for normal in normals {
                        let value = Vec3::from(face_normal)
                            .lerp(Vec3::from(*normal), self.strength)
                            .normalize_or_zero();
                        *normal = value.to_array();
                    }
                }
            }
            mesh.corner_normals = blended;
        }
        Ok(())
    }
}

fn validate_bevel_masks(
    edges: &[EdgeRef],
    vertices: &[ComponentId],
    segments: u32,
    profile: f32,
    boundary_mode: crate::BevelBoundaryMode,
) -> Result<()> {
    if !edges.is_empty() && !vertices.is_empty() {
        return Err(EzeeError::InvalidArgument(
            "bevel accepts either an edge mask or a vertex mask, not both".into(),
        ));
    }
    let mut unique = BTreeSet::new();
    for edge in edges {
        if edge.from.0 == 0
            || edge.to.0 == 0
            || EdgeRef::new(edge.from, edge.to)? != *edge
            || !unique.insert(*edge)
        {
            return Err(EzeeError::InvalidArgument(
                "bevel edge mask must have unique canonical edges with positive IDs".into(),
            ));
        }
    }
    if edges.windows(2).any(|pair| pair[0] >= pair[1])
        || vertices.windows(2).any(|pair| pair[0] >= pair[1])
    {
        return Err(EzeeError::InvalidArgument(
            "bevel masks must be sorted by component ID".into(),
        ));
    }
    if vertices.iter().any(|id| id.0 == 0)
        || vertices.iter().copied().collect::<BTreeSet<_>>().len() != vertices.len()
    {
        return Err(EzeeError::InvalidArgument(
            "bevel vertex mask must have unique positive IDs".into(),
        ));
    }
    if boundary_mode == crate::BevelBoundaryMode::OpenInteriorEdges && edges.is_empty() {
        return Err(EzeeError::InvalidArgument(
            "open_interior_edges bevel requires an explicit edge mask".into(),
        ));
    }
    if boundary_mode == crate::BevelBoundaryMode::BoundaryVertices && vertices.is_empty() {
        return Err(EzeeError::InvalidArgument(
            "boundary_vertices bevel requires an explicit vertex mask".into(),
        ));
    }
    if boundary_mode == crate::BevelBoundaryMode::ClosedOnly
        && !vertices.is_empty()
        && (segments != 1 || (profile - 0.5).abs() > 1e-6)
    {
        return Err(EzeeError::InvalidArgument(
            "vertex-mask bevel requires segments=1 and profile=0.5".into(),
        ));
    }
    Ok(())
}

impl BevelModifier {
    fn normalize_masks(&mut self) -> Result<()> {
        for edge in &mut self.edge_mask {
            *edge = EdgeRef::new(edge.from, edge.to)?;
        }
        self.edge_mask.sort();
        self.vertex_mask.sort();
        Ok(())
    }

    fn evaluate(&self, mesh: &mut Mesh) -> Result<()> {
        if self.boundary_mode == crate::BevelBoundaryMode::BoundaryVertices {
            mesh.bevel_boundary_vertices(
                &self.vertex_mask,
                self.width,
                self.segments,
                self.profile,
                self.clamp_overlap,
                self.profile_curve.as_deref(),
            )?;
            return Ok(());
        }
        if self.boundary_mode == crate::BevelBoundaryMode::OpenInteriorEdges {
            mesh.bevel_edges_open(
                &self.edge_mask,
                self.width,
                self.segments,
                self.profile,
                self.miter,
                self.clamp_overlap,
                self.profile_curve.as_deref(),
            )?;
            return Ok(());
        }
        if !self.edge_mask.is_empty() {
            mesh.bevel_edges_with_profile_curve(
                &self.edge_mask,
                self.width,
                self.segments,
                self.profile,
                self.miter,
                self.clamp_overlap,
                self.profile_curve.as_deref(),
            )?;
        } else if !self.vertex_mask.is_empty() {
            mesh.bevel_vertices(&self.vertex_mask, self.width, self.segments, self.profile)?;
        } else {
            *mesh = mesh
                .bevel_all_edges_with_profile_curve(
                    self.width,
                    self.segments,
                    self.profile,
                    self.miter,
                    self.clamp_overlap,
                    self.profile_curve.as_deref(),
                )?
                .0;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", content = "data", deny_unknown_fields)]
pub enum Modifier {
    #[serde(rename = "boolean")]
    Boolean(BooleanModifier),
    #[serde(rename = "simple_deform")]
    SimpleDeform(SimpleDeformModifier),
    #[serde(rename = "transform")]
    Transform(TransformModifier),
    #[serde(rename = "bevel")]
    Bevel(BevelModifier),
    #[serde(rename = "mirror")]
    Mirror(MirrorModifier),
    #[serde(rename = "array")]
    Array(ArrayModifier),
    #[serde(rename = "solidify")]
    Solidify(SolidifyModifier),
    #[serde(rename = "subdivision")]
    Subdivision(SubdivisionModifier),
    #[serde(rename = "weighted_normal")]
    WeightedNormal(WeightedNormalModifier),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct EvaluationCacheSlot {
    prefix_len: usize,
    target: EvaluationTarget,
    frame_bits: u32,
}

#[derive(Clone, Debug, Default)]
struct EvaluationCache {
    /// One entry is retained for each target/frame/prefix slot. Replacing a
    /// slot when its dependency key changes invalidates only that branch of
    /// the stack; earlier prefixes remain reusable after a later edit.
    entries: BTreeMap<EvaluationCacheSlot, (String, Mesh)>,
    hits: u64,
    misses: u64,
    prefix_hits: u64,
}

const MAX_EVALUATION_CACHE_ENTRIES: usize = 64;

/// Session-only memoization for the read-only generalized Boolean preview.
///
/// The key is derived from the canonical dependency graph, evaluated object
/// keys, sampled transforms, operation, frame, and result limits. Keeping the
/// complete diagnostic result here avoids re-running the expensive Boolean
/// pipeline when an agent or viewport asks for the same qualified preview
/// repeatedly. Entries are bounded and are never serialized or included in a
/// document digest.
#[derive(Clone, Debug, Default)]
struct GeneralBooleanPreviewCache {
    entries: BTreeMap<String, GeneralBooleanResult>,
    hits: u64,
    misses: u64,
}

const MAX_GENERAL_BOOLEAN_PREVIEW_CACHE_ENTRIES: usize = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GeneralBooleanPreviewCacheStats {
    pub entries: usize,
    pub hits: u64,
    pub misses: u64,
}

fn default_general_boolean_preview_cache() -> RefCell<GeneralBooleanPreviewCache> {
    RefCell::new(GeneralBooleanPreviewCache::default())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EvaluationCacheStats {
    pub entries: usize,
    pub hits: u64,
    pub misses: u64,
    /// Number of evaluations that resumed from an unchanged earlier prefix.
    pub prefix_hits: u64,
}

fn default_evaluation_cache() -> RefCell<EvaluationCache> {
    RefCell::new(EvaluationCache::default())
}

impl Modifier {
    pub fn id(&self) -> ModifierId {
        match self {
            Self::Boolean(modifier) => modifier.id,
            Self::SimpleDeform(modifier) => modifier.id,
            Self::Transform(modifier) => modifier.id,
            Self::Bevel(modifier) => modifier.id,
            Self::Mirror(modifier) => modifier.id,
            Self::Array(modifier) => modifier.id,
            Self::Solidify(modifier) => modifier.id,
            Self::Subdivision(modifier) => modifier.id,
            Self::WeightedNormal(modifier) => modifier.id,
        }
    }

    fn validate(&self) -> Result<()> {
        match self {
            Self::Boolean(modifier) => modifier.validate(),
            Self::SimpleDeform(modifier) => modifier.validate(),
            Self::Transform(modifier) => {
                validate_name(&modifier.name)?;
                if modifier.id.0 == 0 {
                    return Err(EzeeError::InvalidArgument(
                        "modifier ID must be positive".into(),
                    ));
                }
                modifier.transform.validate()
            }
            Self::Bevel(modifier) => {
                validate_name(&modifier.name)?;
                if modifier.id.0 == 0 {
                    return Err(EzeeError::InvalidArgument(
                        "modifier ID must be positive".into(),
                    ));
                }
                crate::bevel::validate_edge_bevel(
                    modifier.width,
                    modifier.segments,
                    modifier.profile,
                )?;
                crate::bevel::validate_profile_curve(
                    modifier.segments,
                    modifier.profile_curve.as_deref(),
                )?;
                validate_bevel_masks(
                    &modifier.edge_mask,
                    &modifier.vertex_mask,
                    modifier.segments,
                    modifier.profile,
                    modifier.boundary_mode,
                )?;
                if !modifier.vertex_mask.is_empty()
                    && (modifier.miter != crate::MiterMode::Auto
                        || (modifier.boundary_mode == crate::BevelBoundaryMode::ClosedOnly
                            && (modifier.clamp_overlap || modifier.profile_curve.is_some())))
                {
                    return Err(EzeeError::InvalidArgument(
                        "vertex-mask bevel requires miter=auto, clamp_overlap=false and no profile_curve".into(),
                    ));
                }
                Ok(())
            }
            Self::Mirror(modifier) => {
                validate_name(&modifier.name)?;
                if modifier.id.0 == 0 {
                    return Err(EzeeError::InvalidArgument(
                        "modifier ID must be positive".into(),
                    ));
                }
                if !modifier.merge_distance.is_finite()
                    || !(0.0..=1000.0).contains(&modifier.merge_distance)
                {
                    return Err(EzeeError::InvalidArgument(
                        "mirror merge_distance must be finite and in [0,1000]".into(),
                    ));
                }
                Ok(())
            }
            Self::Array(modifier) => {
                validate_name(&modifier.name)?;
                if modifier.id.0 == 0 {
                    return Err(EzeeError::InvalidArgument(
                        "modifier ID must be positive".into(),
                    ));
                }
                if !(1..=1000).contains(&modifier.count) {
                    return Err(EzeeError::InvalidArgument(
                        "array count must be in [1,1000]".into(),
                    ));
                }
                if modifier.offset.iter().any(|value| !value.is_finite()) {
                    return Err(EzeeError::InvalidArgument(
                        "array offset must contain finite values".into(),
                    ));
                }
                modifier.object_offset.validate()?;
                Ok(())
            }
            Self::Solidify(modifier) => {
                validate_name(&modifier.name)?;
                if modifier.id.0 == 0 {
                    return Err(EzeeError::InvalidArgument(
                        "modifier ID must be positive".into(),
                    ));
                }
                if !modifier.thickness.is_finite()
                    || !(1.0e-6..=1000.0).contains(&modifier.thickness)
                    || !modifier.offset.is_finite()
                    || !(-1.0..=1.0).contains(&modifier.offset)
                {
                    return Err(EzeeError::InvalidArgument(
                        "solidify thickness must be finite and in (0,1000], offset must be finite and in [-1,1]".into(),
                    ));
                }
                Ok(())
            }
            Self::Subdivision(modifier) => {
                validate_name(&modifier.name)?;
                if modifier.id.0 == 0 {
                    return Err(EzeeError::InvalidArgument(
                        "modifier ID must be positive".into(),
                    ));
                }
                if modifier.levels > 4 || modifier.render_levels > 4 {
                    return Err(EzeeError::InvalidArgument(
                        "subdivision levels must be in [0,4]".into(),
                    ));
                }
                Ok(())
            }
            Self::WeightedNormal(modifier) => {
                validate_name(&modifier.name)?;
                if modifier.id.0 == 0 {
                    return Err(EzeeError::InvalidArgument(
                        "modifier ID must be positive".into(),
                    ));
                }
                if !modifier.strength.is_finite() || !(0.0..=1.0).contains(&modifier.strength) {
                    return Err(EzeeError::InvalidArgument(
                        "weighted normal strength must be finite and in [0,1]".into(),
                    ));
                }
                Ok(())
            }
        }
    }
}

impl Material {
    fn validate(&self) -> Result<()> {
        validate_name(&self.name)?;
        if let Some(texture) = &self.base_color_texture {
            texture.validate()?;
        }
        for (kind, texture) in [
            ("normal", self.normal_texture.as_ref()),
            ("height", self.height_texture.as_ref()),
        ] {
            if let Some(texture) = texture {
                texture.validate()?;
                if texture.color_space != crate::TextureColorSpace::Linear {
                    return Err(EzeeError::InvalidArgument(format!(
                        "{kind} maps must use linear color space"
                    )));
                }
            }
        }
        if self
            .base_color
            .iter()
            .chain([&self.metallic, &self.roughness, &self.ambient_occlusion])
            .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
            || self
                .emission_color
                .iter()
                .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
            || !self.emission_strength.is_finite()
            || !(0.0..=100_000.0).contains(&self.emission_strength)
            || !self.normal_scale.is_finite()
            || !(0.0..=2.0).contains(&self.normal_scale)
            || !self.height_scale.is_finite()
            || !(0.0..=0.25).contains(&self.height_scale)
            || !self.transmission.is_finite()
            || !(0.0..=1.0).contains(&self.transmission)
        {
            return Err(EzeeError::InvalidArgument(
                "material color/metallic/roughness/AO/transmission must be finite in [0,1] (normal scale [0,2]); height scale must be in [0,0.25]; emission strength must be in [0,100000]".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Object {
    pub id: ObjectId,
    pub name: String,
    pub mesh: Mesh,
    pub transform: Transform,
    pub hidden: bool,
    pub material: Option<String>,
    /// Ordered material names used by per-face material-slot assignments.
    /// Faces without a slot continue to use `material` as a fallback.
    #[serde(default)]
    pub material_slots: Vec<String>,
    #[serde(default)]
    pub modifiers: Vec<Modifier>,
    #[serde(default)]
    pub transform_keyframes: Vec<TransformKeyframe>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modifier_property_tracks: Vec<ModifierPropertyTrack>,
    #[serde(default)]
    pub shape_keys: Vec<ShapeKey>,
    #[serde(default = "default_next_modifier_id")]
    pub(crate) next_modifier_id: u64,
    #[serde(default = "default_next_shape_key_id")]
    pub(crate) next_shape_key_id: u64,
    /// Derived geometry is session-only. It is deliberately excluded from
    /// project serialization and document digests.
    #[serde(skip, default = "default_evaluation_cache")]
    #[schemars(skip)]
    evaluation_cache: RefCell<EvaluationCache>,
}

impl PartialEq for Object {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.name == other.name
            && self.mesh == other.mesh
            && self.transform == other.transform
            && self.hidden == other.hidden
            && self.material == other.material
            && self.material_slots == other.material_slots
            && self.modifiers == other.modifiers
            && self.transform_keyframes == other.transform_keyframes
            && self.modifier_property_tracks == other.modifier_property_tracks
            && self.shape_keys == other.shape_keys
            && self.next_modifier_id == other.next_modifier_id
            && self.next_shape_key_id == other.next_shape_key_id
    }
}

fn default_next_modifier_id() -> u64 {
    1
}

fn default_next_shape_key_id() -> u64 {
    1
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct EvaluationInfo {
    pub source_mesh: crate::MeshStats,
    pub evaluated_mesh: crate::MeshStats,
    pub modifier_ids: Vec<ModifierId>,
    pub dependency_key: String,
}

/// One immutable root in a generalized Boolean preview dependency trace.
///
/// The trace is ordered as target then operand and is intentionally limited to
/// existing object roots until a scene Boolean modifier introduces transitive
/// object references. Keeping the branch key and sampled transform together
/// gives preview caches an auditable invalidation input without allowing the
/// diagnostic path to mutate the scene.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct GeneralBooleanSceneDependency {
    pub object_id: ObjectId,
    pub evaluation_key: String,
    pub transform: Transform,
}

/// Read-only generalized Boolean evaluation over two evaluated object meshes.
///
/// The result remains a disposable diagnostic graph. This boundary deliberately
/// does not add a modifier, allocate scene component IDs, or authorize scene
/// publication while the numerical/output qualification flags remain false.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct GeneralBooleanScenePreview {
    pub target_object_id: ObjectId,
    pub operand_object_id: ObjectId,
    /// Canonical prospective edges used to derive this preview's cache key.
    /// The current diagnostic has one target-to-operand edge; the explicit
    /// list keeps future transitive scene dependencies auditable.
    pub dependency_edges: Vec<(ObjectId, ObjectId)>,
    pub dependencies: Vec<GeneralBooleanSceneDependency>,
    pub target_dependency_key: String,
    pub operand_dependency_key: String,
    pub dependency_key: String,
    pub operation: GeneralBooleanResultOperation,
    pub frame: f32,
    pub result: GeneralBooleanResult,
}

/// Internal request shape for the future scene Boolean modifier boundary.
///
/// This is deliberately `pub(crate)`: it is a diagnostic seam for the scene
/// evaluator and tests, not a serialized modifier or a public mutation
/// command. The request is evaluated through `general_boolean_preview`, so it
/// inherits the same dependency, transform, source, and result guards.
#[derive(Clone, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct GeneralBooleanModifierRequest {
    pub target_object_id: ObjectId,
    pub operand_object_id: ObjectId,
    pub operation: GeneralBooleanResultOperation,
    pub limits: GeneralBooleanResultLimits,
    pub target: EvaluationTarget,
    pub frame: f32,
}

/// Gates that must be qualified before a generalized Boolean modifier can
/// publish geometry or participate in a scene transaction. The current
/// boundary remains diagnostic-only, so all publication/transaction gates are
/// false by construction.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct GeneralBooleanModifierGateStatus {
    pub diagnostic_only: bool,
    pub propagated_error_certified: bool,
    pub output_geometry_qualified: bool,
    pub scene_dependency_graph_qualified: bool,
    pub transactional_apply: bool,
}

#[allow(dead_code)]
impl GeneralBooleanModifierGateStatus {
    fn diagnostic_only() -> Self {
        Self {
            diagnostic_only: true,
            propagated_error_certified: false,
            output_geometry_qualified: false,
            scene_dependency_graph_qualified: false,
            transactional_apply: false,
        }
    }

    fn unavailable_gates(&self) -> Vec<&'static str> {
        let mut unavailable = Vec::new();
        if !self.propagated_error_certified {
            unavailable.push("propagated_error_certified");
        }
        if !self.output_geometry_qualified {
            unavailable.push("output_geometry_qualified");
        }
        if !self.scene_dependency_graph_qualified {
            unavailable.push("scene_dependency_graph_qualified");
        }
        if !self.transactional_apply {
            unavailable.push("transactional_apply");
        }
        unavailable
    }

    /// Reject publication or mutation attempts while any qualification gate
    /// is unavailable. This method performs no scene work and allocates no
    /// component IDs.
    pub(crate) fn require_publishable(&self) -> Result<()> {
        let unavailable = self.unavailable_gates();
        if self.diagnostic_only || !unavailable.is_empty() {
            return Err(EzeeError::InvalidArgument(format!(
                "general Boolean modifier is diagnostic-only; unavailable gates: {}",
                unavailable.join(", ")
            )));
        }
        Ok(())
    }
}

/// Internal, disposable evaluation result for the future Boolean modifier.
///
/// It retains the ordinary read-only preview and an explicit gate status so a
/// future modifier can share this evaluator without silently publishing an
/// unqualified mesh. No command, modifier record, history entry, or allocator
/// mutation is performed here.
#[derive(Clone, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct GeneralBooleanModifierEvaluation {
    pub request: GeneralBooleanModifierRequest,
    pub preview: GeneralBooleanScenePreview,
    pub gate_status: GeneralBooleanModifierGateStatus,
}

#[allow(dead_code)]
impl GeneralBooleanModifierEvaluation {
    pub(crate) fn require_publishable(&self) -> Result<()> {
        self.gate_status.require_publishable()
    }
}

/// Read-only guard snapshot for a future transactional Boolean Apply.
///
/// This is intentionally a preflight record rather than an Apply command. It
/// captures every state boundary that a later transaction must recheck: the
/// document revision/digests, source-mesh digests, and all allocator
/// watermarks used by object, modifier, and shape-key IDs. The current gate
/// status keeps `can_apply` false, so this type cannot publish geometry.
#[derive(Clone, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct GeneralBooleanApplyPreflight {
    pub evaluation: GeneralBooleanModifierEvaluation,
    pub expected_revision: u64,
    pub content_digest: String,
    pub state_digest: String,
    pub source_digests: Vec<(ObjectId, String)>,
    pub allocator_watermarks: Vec<(ObjectId, u64, u64, u64)>,
    pub guards_valid: bool,
    pub can_apply: bool,
}

#[allow(dead_code)]
impl GeneralBooleanApplyPreflight {
    /// Recheck the captured guards without mutating the scene. A future Apply
    /// transaction must call this immediately before cloning its candidate;
    /// this method deliberately refuses while the diagnostic gates are false.
    pub(crate) fn validate(&self, scene: &Scene) -> Result<()> {
        if self.expected_revision != scene.revision {
            return Err(EzeeError::RevisionConflict {
                expected: self.expected_revision,
                actual: scene.revision,
            });
        }
        if self.content_digest != scene.digest()? {
            return Err(EzeeError::InvalidArgument(
                "general Boolean Apply preflight content digest changed".into(),
            ));
        }
        if self.state_digest != scene.state_digest()? {
            return Err(EzeeError::InvalidArgument(
                "general Boolean Apply preflight state digest changed".into(),
            ));
        }
        let current_source_digests = scene.general_boolean_source_digests(
            self.evaluation.request.target_object_id,
            self.evaluation.request.operand_object_id,
        )?;
        if self.source_digests != current_source_digests {
            return Err(EzeeError::InvalidArgument(
                "general Boolean Apply preflight source mesh changed".into(),
            ));
        }
        let current_watermarks = scene.general_boolean_allocator_watermarks(
            self.evaluation.request.target_object_id,
            self.evaluation.request.operand_object_id,
        )?;
        if self.allocator_watermarks != current_watermarks {
            return Err(EzeeError::InvalidArgument(
                "general Boolean Apply preflight allocator watermark changed".into(),
            ));
        }
        if !self.guards_valid || self.can_apply {
            return Err(EzeeError::InvalidArgument(
                "general Boolean Apply preflight has invalid publication state".into(),
            ));
        }
        self.evaluation.require_publishable()
    }
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum EvaluationTarget {
    #[default]
    Viewport,
    Render,
}

impl Object {
    /// Evaluate enabled viewport modifiers without changing the editable
    /// source mesh. Derived geometry is memoized per object and evaluation
    /// branch; the cache is session-only and never changes document content.
    pub fn evaluated_mesh(&self) -> Result<Mesh> {
        self.evaluate(EvaluationTarget::Viewport)
    }

    pub fn evaluate(&self, target: EvaluationTarget) -> Result<Mesh> {
        self.evaluate_at(target, 0.0)
    }

    pub fn evaluate_at(&self, target: EvaluationTarget, frame: f32) -> Result<Mesh> {
        valid_frame(frame)?;
        self.evaluate_prefix_at(self.modifiers.len(), target, frame)
    }

    /// Return session-only cache counters for diagnostics and performance
    /// tests. The counters are excluded from summaries, serialization, and
    /// document digests.
    pub fn evaluation_cache_stats(&self) -> EvaluationCacheStats {
        let cache = self.evaluation_cache.borrow();
        EvaluationCacheStats {
            entries: cache.entries.len(),
            hits: cache.hits,
            misses: cache.misses,
            prefix_hits: cache.prefix_hits,
        }
    }

    fn evaluate_prefix_at(
        &self,
        count: usize,
        target: EvaluationTarget,
        frame: f32,
    ) -> Result<Mesh> {
        if count > self.modifiers.len() {
            return Err(EzeeError::InvalidArgument(
                "modifier evaluation prefix is out of range".into(),
            ));
        }
        let keys = (0..=count)
            .map(|prefix_len| self.evaluation_key_at_prefix(prefix_len, target, frame))
            .collect::<Result<Vec<_>>>()?;
        let mut best_prefix = None;
        let mut best_mesh = None;
        {
            let mut cache = self.evaluation_cache.borrow_mut();
            for (prefix_len, key) in keys.iter().enumerate() {
                let slot = EvaluationCacheSlot {
                    prefix_len,
                    target,
                    frame_bits: frame.to_bits(),
                };
                let cached_mesh = cache
                    .entries
                    .get(&slot)
                    .and_then(|(cached_key, mesh)| (cached_key == key).then(|| mesh.clone()));
                if cached_mesh.is_some() {
                    best_prefix = Some(prefix_len);
                    best_mesh = cached_mesh;
                }
            }
            if best_prefix == Some(count) {
                cache.hits = cache.hits.saturating_add(1);
            } else {
                cache.misses = cache.misses.saturating_add(1);
                if best_prefix.is_some() {
                    cache.prefix_hits = cache.prefix_hits.saturating_add(1);
                }
            }
        }

        let start = best_prefix.unwrap_or(0);
        let mut mesh = if let Some(mesh) = best_mesh {
            mesh
        } else {
            let mut mesh = self.mesh.clone();
            self.apply_shape_keys(&mut mesh, frame)?;
            mesh.validate_renderable()?;
            self.store_evaluation_cache(0, target, frame, &keys[0], &mesh);
            mesh
        };
        for (prefix_len, key) in keys.iter().enumerate().skip(start + 1) {
            self.evaluate_modifier(&mut mesh, prefix_len - 1, target, frame)?;
            // Evaluated subdivision can intentionally produce non-planar quads;
            // validate_renderable is the common final geometry contract.
            mesh.validate_renderable()?;
            self.store_evaluation_cache(prefix_len, target, frame, key, &mesh);
        }
        Ok(mesh)
    }

    fn store_evaluation_cache(
        &self,
        prefix_len: usize,
        target: EvaluationTarget,
        frame: f32,
        key: &str,
        mesh: &Mesh,
    ) {
        let slot = EvaluationCacheSlot {
            prefix_len,
            target,
            frame_bits: frame.to_bits(),
        };
        let mut cache = self.evaluation_cache.borrow_mut();
        if !cache.entries.contains_key(&slot) && cache.entries.len() >= MAX_EVALUATION_CACHE_ENTRIES
        {
            if let Some(oldest) = cache.entries.keys().next().copied() {
                cache.entries.remove(&oldest);
            }
        }
        cache.entries.insert(slot, (key.to_owned(), mesh.clone()));
    }

    fn evaluate_modifier(
        &self,
        mesh: &mut Mesh,
        index: usize,
        target: EvaluationTarget,
        frame: f32,
    ) -> Result<()> {
        let modifier = self.modifiers.get(index).ok_or_else(|| {
            EzeeError::InvalidArgument("modifier evaluation index is out of range".into())
        })?;
        let sampled = self.modifier_at(modifier.id(), frame).map_err(|error| {
            EzeeError::ModifierEvaluation {
                modifier_id: modifier.id().0,
                message: error.to_string(),
            }
        })?;
        let modifier = &sampled;
        let keeps_normals = matches!(
            modifier,
            Modifier::WeightedNormal(weighted)
                if weighted.enabled
                    && match target {
                        EvaluationTarget::Viewport => weighted.show_viewport,
                        EvaluationTarget::Render => weighted.show_render,
                    }
        );
        // XForm transforms authored normals itself and must also preserve them
        // when muted or hidden. Other existing modifiers keep their policy.
        if !keeps_normals
            && !matches!(
                modifier,
                Modifier::Transform(_) | Modifier::SimpleDeform(_) | Modifier::Boolean(_)
            )
        {
            mesh.clear_corner_normals();
        }
        match modifier {
            Modifier::Boolean(boolean) if boolean.active(target) => {
                return Err(EzeeError::ModifierEvaluation {
                    modifier_id: boolean.id.0,
                    message: "Boolean modifiers require scene-aware evaluation; use Scene::evaluate_object_at".into(),
                });
            }
            Modifier::Boolean(_) => {}
            Modifier::SimpleDeform(simple)
                if simple.enabled
                    && match target {
                        EvaluationTarget::Viewport => simple.show_viewport,
                        EvaluationTarget::Render => simple.show_render,
                    } =>
            {
                simple
                    .evaluate(mesh)
                    .map_err(|error| EzeeError::ModifierEvaluation {
                        modifier_id: simple.id.0,
                        message: error.to_string(),
                    })?;
            }
            Modifier::SimpleDeform(_) => {}
            Modifier::Transform(transform)
                if transform.enabled
                    && match target {
                        EvaluationTarget::Viewport => transform.show_viewport,
                        EvaluationTarget::Render => transform.show_render,
                    } =>
            {
                transform
                    .evaluate(mesh)
                    .map_err(|error| EzeeError::ModifierEvaluation {
                        modifier_id: transform.id.0,
                        message: error.to_string(),
                    })?;
            }
            Modifier::Transform(_) => {}
            Modifier::Bevel(bevel)
                if bevel.enabled
                    && match target {
                        EvaluationTarget::Viewport => bevel.show_viewport,
                        EvaluationTarget::Render => bevel.show_render,
                    } =>
            {
                bevel
                    .evaluate(mesh)
                    .map_err(|error| EzeeError::ModifierEvaluation {
                        modifier_id: bevel.id.0,
                        message: error.to_string(),
                    })?;
            }
            Modifier::Bevel(_) => {}
            Modifier::Mirror(mirror)
                if mirror.enabled
                    && match target {
                        EvaluationTarget::Viewport => mirror.show_viewport,
                        EvaluationTarget::Render => mirror.show_render,
                    } =>
            {
                mirror
                    .evaluate(mesh)
                    .map_err(|error| EzeeError::ModifierEvaluation {
                        modifier_id: mirror.id.0,
                        message: error.to_string(),
                    })?;
            }
            Modifier::Mirror(_) => {}
            Modifier::Array(array)
                if array.enabled
                    && match target {
                        EvaluationTarget::Viewport => array.show_viewport,
                        EvaluationTarget::Render => array.show_render,
                    } =>
            {
                array
                    .evaluate(mesh)
                    .map_err(|error| EzeeError::ModifierEvaluation {
                        modifier_id: array.id.0,
                        message: error.to_string(),
                    })?;
            }
            Modifier::Array(_) => {}
            Modifier::Solidify(solidify)
                if solidify.enabled
                    && match target {
                        EvaluationTarget::Viewport => solidify.show_viewport,
                        EvaluationTarget::Render => solidify.show_render,
                    } =>
            {
                solidify
                    .evaluate(mesh)
                    .map_err(|error| EzeeError::ModifierEvaluation {
                        modifier_id: solidify.id.0,
                        message: error.to_string(),
                    })?;
            }
            Modifier::Solidify(_) => {}
            Modifier::Subdivision(subdivision)
                if subdivision.enabled
                    && match target {
                        EvaluationTarget::Viewport => subdivision.show_viewport,
                        EvaluationTarget::Render => subdivision.show_render,
                    } =>
            {
                subdivision.evaluate(mesh, target).map_err(|error| {
                    EzeeError::ModifierEvaluation {
                        modifier_id: subdivision.id.0,
                        message: error.to_string(),
                    }
                })?;
            }
            Modifier::Subdivision(_) => {}
            Modifier::WeightedNormal(weighted)
                if weighted.enabled
                    && match target {
                        EvaluationTarget::Viewport => weighted.show_viewport,
                        EvaluationTarget::Render => weighted.show_render,
                    } =>
            {
                weighted
                    .evaluate(mesh)
                    .map_err(|error| EzeeError::ModifierEvaluation {
                        modifier_id: weighted.id.0,
                        message: error.to_string(),
                    })?;
            }
            Modifier::WeightedNormal(_) => {}
        }
        Ok(())
    }

    fn apply_shape_keys(&self, mesh: &mut Mesh, frame: f32) -> Result<()> {
        if self.shape_keys.is_empty() {
            return Ok(());
        }
        if self
            .shape_keys
            .iter()
            .any(|shape| shape.blend_mode == ShapeKeyBlendMode::Additive)
        {
            return self.apply_additive_shape_keys(mesh, frame);
        }
        let basis: BTreeMap<_, _> = self
            .mesh
            .vertices
            .iter()
            .map(|vertex| (vertex.id, glam::Vec3::from(vertex.position)))
            .collect();
        for shape_key in &self.shape_keys {
            let weight = shape_key.weight_at(frame);
            if (shape_key.blend_mode == ShapeKeyBlendMode::LegacyOverride && weight.abs() <= 1.0e-6)
                || (shape_key.blend_mode == ShapeKeyBlendMode::Additive && weight == 0.0)
            {
                continue;
            }
            let positions: BTreeMap<_, _> = shape_key
                .vertices
                .iter()
                .map(|vertex| (vertex.vertex_id, glam::Vec3::from(vertex.position)))
                .collect();
            for vertex in &mut mesh.vertices {
                let Some(target) = positions.get(&vertex.id) else {
                    continue;
                };
                let Some(base) = basis.get(&vertex.id) else {
                    return Err(EzeeError::InvalidArgument(
                        "shape key references a vertex missing from the basis mesh".into(),
                    ));
                };
                vertex.position = match shape_key.blend_mode {
                    ShapeKeyBlendMode::LegacyOverride => *base + (*target - *base) * weight,
                    ShapeKeyBlendMode::Additive => {
                        glam::Vec3::from(vertex.position) + (*target - *base) * weight
                    }
                }
                .to_array();
            }
        }
        Ok(())
    }

    fn apply_additive_shape_keys(&self, mesh: &mut Mesh, frame: f32) -> Result<()> {
        let basis: BTreeMap<_, _> = self
            .mesh
            .vertices
            .iter()
            .map(|vertex| (vertex.id, vertex.position))
            .collect();
        let indices: BTreeMap<_, _> = mesh
            .vertices
            .iter()
            .enumerate()
            .map(|(index, vertex)| (vertex.id, index))
            .collect();
        let mut positions = mesh
            .vertices
            .iter()
            .map(|vertex| vertex.position.map(f64::from))
            .collect::<Vec<_>>();
        for shape in &self.shape_keys {
            let weight = shape.weight_at(frame);
            if (shape.blend_mode == ShapeKeyBlendMode::LegacyOverride && weight.abs() <= 1.0e-6)
                || weight == 0.0
            {
                continue;
            }
            for target in &shape.vertices {
                let base = basis.get(&target.vertex_id).ok_or_else(|| {
                    EzeeError::InvalidArgument(
                        "shape key references a vertex missing from the basis mesh".into(),
                    )
                })?;
                let index = *indices.get(&target.vertex_id).ok_or_else(|| {
                    EzeeError::InvalidArgument(
                        "shape key references a vertex missing from the evaluated mesh".into(),
                    )
                })?;
                for ((position, &origin), &target_axis) in
                    positions[index].iter_mut().zip(base).zip(&target.position)
                {
                    let origin = f64::from(origin);
                    let delta = (f64::from(target_axis) - origin) * f64::from(weight);
                    *position = match shape.blend_mode {
                        ShapeKeyBlendMode::LegacyOverride => origin + delta,
                        ShapeKeyBlendMode::Additive => *position + delta,
                    };
                }
            }
        }
        for (vertex, position) in mesh.vertices.iter_mut().zip(positions) {
            let converted = position.map(|value| value as f32);
            if converted.iter().any(|value| !value.is_finite()) {
                return Err(EzeeError::InvalidArgument(
                    "additive shape positions must remain representable as finite float32 values"
                        .into(),
                ));
            }
            vertex.position = converted;
        }
        Ok(())
    }

    pub fn transform_at(&self, frame: f32) -> Result<Transform> {
        valid_frame(frame)?;
        Ok(sample_transform(
            &self.transform,
            &self.transform_keyframes,
            frame,
        ))
    }

    pub fn evaluation_info(&self) -> Result<EvaluationInfo> {
        self.evaluation_info_at(0.0)
    }

    pub fn evaluation_info_at(&self, frame: f32) -> Result<EvaluationInfo> {
        let evaluated = self.evaluate_at(EvaluationTarget::Viewport, frame)?;
        Ok(EvaluationInfo {
            source_mesh: self.mesh.validate_renderable()?,
            evaluated_mesh: evaluated.validate_renderable()?,
            modifier_ids: self.modifiers.iter().map(Modifier::id).collect(),
            dependency_key: self.evaluation_key_at(EvaluationTarget::Viewport, frame)?,
        })
    }

    /// Geometry dependency keys deliberately exclude transform and material:
    /// the stack evaluates in object-local coordinates. Include the allocator
    /// watermark because generated component IDs depend on it.
    pub fn evaluation_key(&self, target: EvaluationTarget) -> Result<String> {
        self.evaluation_key_at(target, 0.0)
    }

    pub fn evaluation_key_at(&self, target: EvaluationTarget, frame: f32) -> Result<String> {
        valid_frame(frame)?;
        self.evaluation_key_at_prefix(self.modifiers.len(), target, frame)
    }

    fn evaluation_key_at_prefix(
        &self,
        count: usize,
        target: EvaluationTarget,
        frame: f32,
    ) -> Result<String> {
        if count > self.modifiers.len() {
            return Err(EzeeError::InvalidArgument(
                "modifier evaluation prefix is out of range".into(),
            ));
        }
        Ok(blake3::hash(&serde_json::to_vec(&(
            &self.mesh,
            &self.modifiers[..count],
            self.modifier_property_tracks
                .iter()
                .filter(|track| {
                    self.modifiers[..count]
                        .iter()
                        .any(|modifier| modifier.id() == track.modifier_id)
                })
                .collect::<Vec<_>>(),
            &self.shape_keys,
            target,
            frame,
        ))?)
        .to_hex()
        .to_string())
    }
}

fn sample_transform(
    fallback: &Transform,
    keyframes: &[TransformKeyframe],
    frame: f32,
) -> Transform {
    if keyframes.is_empty() {
        return fallback.clone();
    }
    if let Some(keyframe) = keyframes
        .iter()
        .find(|keyframe| (keyframe.frame - frame).abs() <= 1.0e-5)
    {
        return keyframe.transform.clone();
    }
    if frame <= keyframes[0].frame {
        return keyframes[0].transform.clone();
    }
    if frame >= keyframes[keyframes.len() - 1].frame {
        return keyframes[keyframes.len() - 1].transform.clone();
    }
    let right = keyframes
        .partition_point(|keyframe| keyframe.frame < frame)
        .min(keyframes.len() - 1);
    let left = right - 1;
    let a = &keyframes[left];
    let b = &keyframes[right];
    if a.interpolation == Interpolation::Step {
        return a.transform.clone();
    }
    let t = (frame - a.frame) / (b.frame - a.frame);
    Transform {
        translation: lerp3(a.transform.translation, b.transform.translation, t),
        rotation_degrees: lerp3(
            a.transform.rotation_degrees,
            b.transform.rotation_degrees,
            t,
        ),
        scale: lerp3(a.transform.scale, b.transform.scale, t),
    }
}

/// Transform a disposable evaluated mesh into the target object's local space.
/// This is private to the diagnostic preview boundary; it never consumes
/// component IDs or changes an editable scene mesh.
fn transform_boolean_preview_mesh(
    mesh: &Mesh,
    matrix: Mat4,
    reverse_winding: bool,
) -> Result<Mesh> {
    if !matrix.is_finite() {
        return Err(EzeeError::InvalidArgument(
            "general Boolean preview transform is not finite".into(),
        ));
    }
    let determinant = matrix.determinant();
    if !determinant.is_finite() || determinant.abs() <= 1.0e-12 {
        return Err(EzeeError::InvalidArgument(
            "general Boolean preview transform is singular".into(),
        ));
    }
    let mut result = mesh.clone();
    for vertex in &mut result.vertices {
        let position = matrix.transform_point3(Vec3::from(vertex.position));
        if !position.is_finite() {
            return Err(EzeeError::InvalidArgument(
                "general Boolean preview transformed position is not finite".into(),
            ));
        }
        vertex.position = position.to_array();
    }
    if reverse_winding {
        for face in &mut result.faces {
            face.vertices.reverse();
            if let Some(uv) = result.uv0.get_mut(&face.id) {
                uv.reverse();
            }
            if let Some(normals) = result.corner_normals.get_mut(&face.id) {
                normals.reverse();
            }
        }
    }
    result.validate_renderable()?;
    Ok(result)
}

fn sample_shape_key_weight(keyframes: &[ShapeKeyKeyframe], frame: f32) -> f32 {
    if keyframes.is_empty() {
        return 0.0;
    }
    if let Some(keyframe) = keyframes
        .iter()
        .find(|keyframe| (keyframe.frame - frame).abs() <= 1.0e-5)
    {
        return keyframe.weight;
    }
    if frame <= keyframes[0].frame {
        return keyframes[0].weight;
    }
    if frame >= keyframes[keyframes.len() - 1].frame {
        return keyframes[keyframes.len() - 1].weight;
    }
    let right = keyframes
        .partition_point(|keyframe| keyframe.frame < frame)
        .min(keyframes.len() - 1);
    let left = right - 1;
    let a = &keyframes[left];
    let b = &keyframes[right];
    if a.interpolation == Interpolation::Step {
        return a.weight;
    }
    a.weight + (b.weight - a.weight) * ((frame - a.frame) / (b.frame - a.frame))
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub active_object: Option<ObjectId>,
    #[serde(default)]
    pub vertices: Vec<ComponentId>,
    #[serde(default)]
    pub edges: Vec<EdgeRef>,
    #[serde(default)]
    pub faces: Vec<ComponentId>,
}

/// A persistent, named source-component selection. IDs remain object-local;
/// topology edits that retire one of the stored IDs invalidate the whole set
/// atomically so applying a set can never silently select a different part.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SelectionSet {
    pub object_id: ObjectId,
    #[serde(default)]
    pub vertices: Vec<ComponentId>,
    #[serde(default)]
    pub edges: Vec<EdgeRef>,
    #[serde(default)]
    pub faces: Vec<ComponentId>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Contents {
    objects: BTreeMap<ObjectId, Object>,
    materials: BTreeMap<String, Material>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    animation_actions: Vec<AnimationAction>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    animation_clips: Vec<AnimationClip>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    material_property_tracks: Vec<MaterialPropertyTrack>,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "crate::assets::deserialize_managed_images"
    )]
    managed_images: BTreeMap<String, crate::ManagedImage>,
    selection: Selection,
    /// Object-mode selection is separate from component selection so several
    /// objects can remain selected while one object stays active for editing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    selected_objects: Vec<ObjectId>,
    #[serde(default)]
    selection_sets: BTreeMap<String, SelectionSet>,
}

#[derive(Clone, Debug)]
struct Snapshot {
    contents: Contents,
    render_settings: crate::RenderSettings,
    animation_settings: AnimationSettings,
    current_frame: f32,
    label: String,
    meshes_validated: bool,
}

#[derive(Clone, Debug)]
struct DigestCache {
    revision: u64,
    digest: Option<String>,
    content: Arc<serde_json::Value>,
    settings_key: Vec<u8>,
}

/// Hash of the exact typed project serialization. Contents are private and can
/// change only through a transaction or history transition; both advance the
/// revision. The small metadata key also covers every publicly mutable root
/// field and allocator map, with JSON bytes preserving signed floating zero.
#[derive(Clone, Debug)]
struct StateDigestCache {
    metadata_key: Vec<u8>,
    digest: String,
}

/// One writer owns a Scene. Adapters never share mutable topology or bypass
/// execute_batch. Allocation watermarks and revision deliberately survive undo.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub schema_version: u32,
    pub project_id: Uuid,
    pub revision: u64,
    #[serde(default)]
    pub render_settings: crate::RenderSettings,
    #[serde(default)]
    pub animation_settings: AnimationSettings,
    #[serde(default)]
    pub current_frame: f32,
    next_object_id: u64,
    component_watermarks: BTreeMap<ObjectId, u64>,
    #[serde(default)]
    modifier_watermarks: BTreeMap<ObjectId, u64>,
    #[serde(default)]
    shape_key_watermarks: BTreeMap<ObjectId, u64>,
    contents: Contents,
    #[serde(skip)]
    undo: Vec<Snapshot>,
    #[serde(skip)]
    redo: Vec<Snapshot>,
    #[serde(skip)]
    pub(crate) command_log: Vec<CommandLogEntry>,
    #[serde(skip)]
    pub(crate) command_log_base: Option<serde_json::Value>,
    /// Lazily materialized starting snapshot for the session journal. Keeping
    /// the typed snapshot avoids serializing a large scene on the first edit;
    /// the JSON value is produced only when a journal is requested.
    #[serde(skip, default)]
    pub(crate) command_log_base_scene: Option<Box<Scene>>,
    #[serde(skip, default)]
    digest_cache: RefCell<Option<DigestCache>>,
    #[serde(skip, default)]
    state_digest_cache: RefCell<Option<StateDigestCache>>,
    /// Disposable generalized Boolean results are cached per scene branch.
    /// The cache is session-only and deliberately excluded from project
    /// serialization, history snapshots, and document digests.
    #[serde(skip, default = "default_general_boolean_preview_cache")]
    general_boolean_preview_cache: RefCell<GeneralBooleanPreviewCache>,
    /// Deserialization is untrusted. Only successful full scene validation or
    /// validation of every changed mesh may establish this session provenance.
    #[serde(skip, default)]
    meshes_validated: Cell<bool>,
    /// Session context; never serialized or included in document digests/history.
    #[serde(skip)]
    project_path: Option<PathBuf>,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            project_id: Uuid::new_v4(),
            revision: 0,
            render_settings: crate::RenderSettings::default(),
            animation_settings: AnimationSettings::default(),
            current_frame: 0.0,
            next_object_id: 1,
            component_watermarks: BTreeMap::new(),
            modifier_watermarks: BTreeMap::new(),
            shape_key_watermarks: BTreeMap::new(),
            contents: Contents {
                objects: BTreeMap::new(),
                materials: BTreeMap::new(),
                animation_actions: Vec::new(),
                animation_clips: Vec::new(),
                material_property_tracks: Vec::new(),
                managed_images: BTreeMap::new(),
                selection: Selection::default(),
                selected_objects: Vec::new(),
                selection_sets: BTreeMap::new(),
            },
            undo: Vec::new(),
            redo: Vec::new(),
            command_log: Vec::new(),
            command_log_base: None,
            command_log_base_scene: None,
            digest_cache: RefCell::new(None),
            state_digest_cache: RefCell::new(None),
            meshes_validated: Cell::new(false),
            project_path: None,
            general_boolean_preview_cache: default_general_boolean_preview_cache(),
        }
    }
}

impl Scene {
    pub fn project_path(&self) -> Option<&Path> {
        self.project_path.as_deref()
    }

    pub(crate) fn set_replay_path(&mut self, path: Option<&Path>) {
        self.project_path = path.map(Path::to_path_buf);
    }

    /// Save and update the session's asset directory only after a successful write.
    pub fn save_as(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let absolute = std::path::absolute(path.as_ref())?;
        self.save(&absolute)?;
        self.project_path = Some(absolute);
        Ok(())
    }
    pub fn objects(&self) -> &BTreeMap<ObjectId, Object> {
        &self.contents.objects
    }
    pub fn materials(&self) -> &BTreeMap<String, Material> {
        &self.contents.materials
    }

    /// Persisted reusable animation actions. The returned slice is ordered by
    /// authoring order; callers that need stable lookup should use the name.
    pub fn animation_actions(&self) -> &[AnimationAction] {
        &self.contents.animation_actions
    }

    /// Persisted timeline clips that reference named actions.
    pub fn animation_clips(&self) -> &[AnimationClip] {
        &self.contents.animation_clips
    }

    pub fn animation_action(&self, name: &str) -> Result<&AnimationAction> {
        self.contents
            .animation_actions
            .iter()
            .find(|action| action.name == name)
            .ok_or_else(|| {
                EzeeError::InvalidArgument(format!("animation action not found: {name}"))
            })
    }

    pub fn animation_clip(&self, name: &str) -> Result<&AnimationClip> {
        self.contents
            .animation_clips
            .iter()
            .find(|clip| clip.name == name)
            .ok_or_else(|| EzeeError::InvalidArgument(format!("animation clip not found: {name}")))
    }

    /// Move an object's local origin to `pivot` while preserving its authored
    /// world-space geometry. Modifiers are rejected because their local-space
    /// behavior can intentionally depend on the origin.
    pub fn set_object_origin(&mut self, object_id: ObjectId, pivot: [f32; 3]) -> Result<()> {
        if pivot.iter().any(|value| !value.is_finite()) {
            return Err(EzeeError::InvalidArgument(
                "origin pivot must contain finite coordinates".into(),
            ));
        }
        let source = self.object(object_id)?.clone();
        if !source.modifiers.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "set origin requires an object without modifiers; apply or remove the stack first"
                    .into(),
            ));
        }
        let pivot = Vec3::from(pivot);
        let mut candidate = self.clone();
        let object = candidate.object_mut(object_id)?;
        for vertex in &mut object.mesh.vertices {
            vertex.position = (Vec3::from(vertex.position) - pivot).to_array();
        }
        for shape in &mut object.shape_keys {
            for vertex in &mut shape.vertices {
                vertex.position = (Vec3::from(vertex.position) - pivot).to_array();
            }
        }
        let adjust_translation = |transform: &mut Transform| {
            let linear_offset = transform.matrix().transform_vector3(pivot);
            transform.translation = (Vec3::from(transform.translation) + linear_offset).to_array();
        };
        adjust_translation(&mut object.transform);
        for keyframe in &mut object.transform_keyframes {
            adjust_translation(&mut keyframe.transform);
        }
        candidate.validate()?;
        *self.object_mut(object_id)? = candidate.object(object_id)?.clone();
        Ok(())
    }

    /// Add an action to the persisted animation library. This bounded API is
    /// intentionally separate from `Command`; command/registry exposure can
    /// layer on top without changing the action representation.
    pub fn add_animation_action(&mut self, action: AnimationAction) -> Result<()> {
        action.validate()?;
        if self
            .contents
            .animation_actions
            .iter()
            .any(|existing| existing.name == action.name)
        {
            return Err(EzeeError::InvalidArgument(format!(
                "animation action already exists: {}",
                action.name
            )));
        }
        for track in action
            .transform_tracks
            .iter()
            .map(|track| track.object_id)
            .chain(action.shape_key_tracks.iter().map(|track| track.object_id))
        {
            self.object(track)?;
        }
        for track in &action.shape_key_tracks {
            self.object(track.object_id)?
                .shape_keys
                .iter()
                .find(|shape| shape.id == track.shape_key_id)
                .ok_or_else(|| {
                    EzeeError::InvalidArgument(format!(
                        "shape key {} not found on object {}",
                        track.shape_key_id.0, track.object_id.0
                    ))
                })?;
        }
        let mut candidate = self.clone();
        candidate.contents.animation_actions.push(action);
        candidate.validate()?;
        self.contents.animation_actions = candidate.contents.animation_actions;
        self.invalidate_animation_library_caches();
        Ok(())
    }

    /// Duplicate an action under a new stable name.
    pub fn duplicate_animation_action(&mut self, source: &str, name: String) -> Result<()> {
        let mut action = self.animation_action(source)?.clone();
        action.name = name;
        self.add_animation_action(action)
    }

    /// Materialize a reusable action onto one object. The action must contain
    /// tracks for exactly one source object; those tracks are remapped onto the
    /// requested target object. Assignment replaces the target transform track
    /// and all shape-key weight tracks atomically, while the action itself stays
    /// unchanged in the library.
    pub fn assign_animation_action(&mut self, object_id: ObjectId, action: &str) -> Result<()> {
        let action_data = self.animation_action(action)?.clone();
        let source_ids: BTreeSet<_> = action_data
            .transform_tracks
            .iter()
            .map(|track| track.object_id)
            .chain(
                action_data
                    .shape_key_tracks
                    .iter()
                    .map(|track| track.object_id),
            )
            .collect();
        if source_ids.len() != 1 {
            return Err(EzeeError::InvalidArgument(
                "animation action assignment requires tracks for exactly one source object".into(),
            ));
        }
        let source_id = *source_ids.iter().next().expect("validated source object");
        let source = self.object(source_id)?.clone();
        let target = self.object(object_id)?.clone();

        let transform_keyframes = action_data
            .transform_tracks
            .iter()
            .find(|track| track.object_id == source_id)
            .map(|track| track.keyframes.clone())
            .unwrap_or_default();

        let mut shape_keyframes = Vec::new();
        for track in action_data
            .shape_key_tracks
            .iter()
            .filter(|track| track.object_id == source_id)
        {
            let source_shape = source
                .shape_keys
                .iter()
                .find(|shape| shape.id == track.shape_key_id)
                .ok_or_else(|| {
                    EzeeError::InvalidArgument(format!(
                        "shape key {} is missing from action source object {}",
                        track.shape_key_id.0, source_id.0
                    ))
                })?;
            let target_matches: Vec<_> = target
                .shape_keys
                .iter()
                .filter(|shape| shape.id == track.shape_key_id || shape.name == source_shape.name)
                .collect();
            let target_shape = match target_matches.as_slice() {
                [shape] => *shape,
                [] => {
                    return Err(EzeeError::InvalidArgument(format!(
                        "target object {} has no shape key matching {}",
                        object_id.0, source_shape.name
                    )))
                }
                _ => {
                    return Err(EzeeError::InvalidArgument(format!(
                        "target object {} has ambiguous shape-key mapping for {}",
                        object_id.0, source_shape.name
                    )))
                }
            };
            if shape_keyframes
                .iter()
                .any(|(id, _): &(ShapeKeyId, _)| *id == target_shape.id)
            {
                return Err(EzeeError::InvalidArgument(
                    "animation action shape-key tracks map to the same target shape key".into(),
                ));
            }
            shape_keyframes.push((target_shape.id, track.keyframes.clone()));
        }

        let mut candidate = self.clone();
        let target_object = candidate.object_mut(object_id)?;
        target_object.transform_keyframes = transform_keyframes;
        for shape in &mut target_object.shape_keys {
            shape.keyframes.clear();
        }
        for (shape_key_id, keyframes) in shape_keyframes {
            let shape = target_object
                .shape_keys
                .iter_mut()
                .find(|shape| shape.id == shape_key_id)
                .expect("validated target shape key");
            shape.keyframes = keyframes;
        }
        candidate.validate()?;
        *self.object_mut(object_id)? = candidate.object(object_id)?.clone();
        Ok(())
    }

    /// Add a timeline clip referencing an existing action.
    pub fn add_animation_clip(&mut self, clip: AnimationClip) -> Result<()> {
        clip.validate()?;
        self.animation_action(&clip.action)?;
        if self
            .contents
            .animation_clips
            .iter()
            .any(|existing| existing.name == clip.name)
        {
            return Err(EzeeError::InvalidArgument(format!(
                "animation clip already exists: {}",
                clip.name
            )));
        }
        let mut candidate = self.clone();
        candidate.contents.animation_clips.push(clip);
        candidate.validate()?;
        self.contents.animation_clips = candidate.contents.animation_clips;
        self.invalidate_animation_library_caches();
        Ok(())
    }

    /// Evaluate an object using an action's tracks without changing the live
    /// object or its authored tracks.
    pub fn evaluate_object_in_action_at(
        &self,
        object_id: ObjectId,
        action: &str,
        target: EvaluationTarget,
        frame: f32,
    ) -> Result<Mesh> {
        valid_frame(frame)?;
        let action = self.animation_action(action)?;
        let mut object = self.object(object_id)?.clone();
        if let Some(track) = action.transform_track(object_id) {
            object.transform_keyframes = track.keyframes.clone();
        }
        for shape in &mut object.shape_keys {
            if let Some(track) = action.shape_key_track(object_id, shape.id) {
                shape.keyframes = track.keyframes.clone();
            } else {
                shape.keyframes.clear();
            }
        }
        object.evaluate_at(target, frame)
    }

    /// Sample an action's transform track for an object without mutating the
    /// object's authored transform or live keyframes.
    pub fn transform_in_action_at(
        &self,
        object_id: ObjectId,
        action: &str,
        frame: f32,
    ) -> Result<Transform> {
        valid_frame(frame)?;
        let object = self.object(object_id)?;
        let action = self.animation_action(action)?;
        Ok(action
            .transform_track(object_id)
            .map(|track| sample_transform(&object.transform, &track.keyframes, frame))
            .unwrap_or(object.transform_at(frame)?))
    }

    /// Evaluate an object through a clip's local-to-action time mapping.
    pub fn evaluate_object_in_clip_at(
        &self,
        object_id: ObjectId,
        clip: &str,
        target: EvaluationTarget,
        frame: f32,
    ) -> Result<Mesh> {
        let clip = self.animation_clip(clip)?;
        let action_frame = clip.map_frame(frame)?;
        self.evaluate_object_in_action_at(object_id, &clip.action, target, action_frame)
    }

    pub fn transform_in_clip_at(
        &self,
        object_id: ObjectId,
        clip: &str,
        frame: f32,
    ) -> Result<Transform> {
        let clip = self.animation_clip(clip)?;
        self.transform_in_action_at(object_id, &clip.action, clip.map_frame(frame)?)
    }

    fn invalidate_animation_library_caches(&mut self) {
        self.revision = self.revision.saturating_add(1);
        self.digest_cache.borrow_mut().take();
        self.state_digest_cache.borrow_mut().take();
    }

    pub fn managed_images(&self) -> &BTreeMap<String, crate::ManagedImage> {
        &self.contents.managed_images
    }

    /// Return session-only counters for the disposable generalized Boolean
    /// preview cache. Cache state is excluded from project serialization and
    /// document digests; callers can use these counters to verify reuse
    /// without making any publication or mutation claim.
    pub fn general_boolean_preview_cache_stats(&self) -> GeneralBooleanPreviewCacheStats {
        let cache = self.general_boolean_preview_cache.borrow();
        GeneralBooleanPreviewCacheStats {
            entries: cache.entries.len(),
            hits: cache.hits,
            misses: cache.misses,
        }
    }

    /// Validate a prospective cross-object dependency graph without evaluating
    /// any object. Edges are interpreted as `source -> dependency`; object
    /// existence, direct cycles, and indirect cycles are rejected. Sorting and
    /// deduplicating adjacency makes the result independent of input edge
    /// order, which is required for deterministic preview cache keys.
    fn validate_general_boolean_dependency_graph(
        &self,
        edges: &[(ObjectId, ObjectId)],
    ) -> Result<Vec<(ObjectId, ObjectId)>> {
        let mut adjacency: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
        for &(source, dependency) in edges {
            self.object(source)?;
            self.object(dependency)?;
            adjacency.entry(source).or_default().push(dependency);
        }
        for dependencies in adjacency.values_mut() {
            dependencies.sort();
            dependencies.dedup();
        }

        fn visit(
            node: ObjectId,
            adjacency: &BTreeMap<ObjectId, Vec<ObjectId>>,
            state: &mut BTreeMap<ObjectId, u8>,
            path: &mut Vec<ObjectId>,
        ) -> Result<()> {
            match state.get(&node).copied() {
                Some(2) => return Ok(()),
                Some(1) => {
                    let start = path.iter().position(|entry| *entry == node).unwrap_or(0);
                    let mut cycle: Vec<String> = path[start..]
                        .iter()
                        .map(|entry| entry.0.to_string())
                        .collect();
                    cycle.push(node.0.to_string());
                    return Err(EzeeError::InvalidArgument(format!(
                        "general Boolean dependency graph contains a cycle: {}",
                        cycle.join(" -> ")
                    )));
                }
                _ => {}
            }
            state.insert(node, 1);
            path.push(node);
            if let Some(dependencies) = adjacency.get(&node) {
                for &dependency in dependencies {
                    visit(dependency, adjacency, state, path)?;
                }
            }
            path.pop();
            state.insert(node, 2);
            Ok(())
        }

        let mut state = BTreeMap::new();
        let mut path = Vec::new();
        for &node in adjacency.keys() {
            visit(node, &adjacency, &mut state, &mut path)?;
        }

        let canonical = adjacency
            .into_iter()
            .flat_map(|(source, dependencies)| {
                dependencies
                    .into_iter()
                    .map(move |dependency| (source, dependency))
            })
            .collect();
        Ok(canonical)
    }

    /// Return the deterministic transitive closure of a prospective Boolean
    /// dependency graph. The existing validator deliberately returns only
    /// canonical direct edges for callers that need to preserve the authored
    /// graph. Preview/cache keys use this closure so a future modifier chain
    /// cannot hide an indirect dependency from invalidation.
    fn canonical_general_boolean_dependency_closure(
        &self,
        edges: &[(ObjectId, ObjectId)],
    ) -> Result<Vec<(ObjectId, ObjectId)>> {
        let canonical = self.validate_general_boolean_dependency_graph(edges)?;
        let mut adjacency: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
        for (source, dependency) in canonical {
            adjacency.entry(source).or_default().push(dependency);
        }

        let mut closure = BTreeSet::new();
        for &source in adjacency.keys() {
            let mut pending = adjacency.get(&source).cloned().unwrap_or_default();
            while let Some(dependency) = pending.pop() {
                if !closure.insert((source, dependency)) {
                    continue;
                }
                if let Some(next) = adjacency.get(&dependency) {
                    pending.extend(next.iter().copied());
                }
            }
        }
        Ok(closure.into_iter().collect())
    }

    /// Evaluate a disposable generalized Boolean diagnostic from two object
    /// dependency branches. Both modifier stacks are evaluated in object-local
    /// coordinates, then the operand is transformed into target-local space;
    /// materials remain outside this pure geometry boundary. The returned key is suitable for a caller-owned
    /// preview cache and changes whenever either evaluated branch, frame,
    /// operand ordering, or operation changes.
    pub fn general_boolean_preview(
        &self,
        target_object_id: ObjectId,
        operand_object_id: ObjectId,
        operation: GeneralBooleanResultOperation,
        limits: GeneralBooleanResultLimits,
        target: EvaluationTarget,
        frame: f32,
    ) -> Result<GeneralBooleanScenePreview> {
        if target_object_id == operand_object_id {
            return Err(EzeeError::InvalidArgument(
                "general Boolean preview requires distinct target and operand objects".into(),
            ));
        }
        valid_frame(frame)?;
        let target_object = self.object(target_object_id)?;
        let operand_object = self.object(operand_object_id)?;
        let dependency_edges = self.canonical_general_boolean_dependency_closure(&[(
            target_object_id,
            operand_object_id,
        )])?;
        let target_dependency_key = self.evaluation_key_at(target_object_id, target, frame)?;
        let operand_dependency_key = self.evaluation_key_at(operand_object_id, target, frame)?;
        let target_transform = target_object.transform_at(frame)?;
        let operand_transform = operand_object.transform_at(frame)?;
        // Keep the preview boundary aligned with the scene transform contract:
        // negative/zero scales are malformed states today. The determinant
        // handling below remains explicit for a future signed-scale policy.
        target_transform.validate()?;
        operand_transform.validate()?;
        let target_matrix = target_transform.matrix();
        let operand_matrix = operand_transform.matrix();
        let target_determinant = target_matrix.determinant();
        let operand_determinant = operand_matrix.determinant();
        if !target_matrix.is_finite()
            || !operand_matrix.is_finite()
            || !target_determinant.is_finite()
            || !operand_determinant.is_finite()
            || target_determinant.abs() <= 1.0e-12
            || operand_determinant.abs() <= 1.0e-12
        {
            return Err(EzeeError::InvalidArgument(
                "general Boolean preview requires finite nonsingular object transforms".into(),
            ));
        }
        let dependency_key = blake3::hash(&serde_json::to_vec(&(
            target_object_id,
            operand_object_id,
            &target_dependency_key,
            &operand_dependency_key,
            &dependency_edges,
            &target_transform,
            &operand_transform,
            operation,
            frame.to_bits(),
            limits,
        ))?)
        .to_hex()
        .to_string();
        let cached_result = {
            let mut cache = self.general_boolean_preview_cache.borrow_mut();
            if let Some(result) = cache.entries.get(&dependency_key).cloned() {
                cache.hits = cache.hits.saturating_add(1);
                Some(result)
            } else {
                cache.misses = cache.misses.saturating_add(1);
                None
            }
        };
        if let Some(result) = cached_result {
            return Ok(GeneralBooleanScenePreview {
                target_object_id,
                operand_object_id,
                dependency_edges,
                dependencies: vec![
                    GeneralBooleanSceneDependency {
                        object_id: target_object_id,
                        evaluation_key: target_dependency_key.clone(),
                        transform: target_transform,
                    },
                    GeneralBooleanSceneDependency {
                        object_id: operand_object_id,
                        evaluation_key: operand_dependency_key.clone(),
                        transform: operand_transform,
                    },
                ],
                target_dependency_key,
                operand_dependency_key,
                dependency_key,
                operation,
                frame,
                result,
            });
        }
        let target_mesh = self.evaluate_object_at(target_object_id, target, frame)?;
        let operand_mesh = self.evaluate_object_at(operand_object_id, target, frame)?;
        let operand_to_target = target_matrix.inverse() * operand_matrix;
        let operand_mesh = transform_boolean_preview_mesh(
            &operand_mesh,
            operand_to_target,
            operand_to_target.determinant() < 0.0,
        )?;
        let result = crate::general_boolean_result(&target_mesh, &operand_mesh, operation, limits)?;
        {
            let mut cache = self.general_boolean_preview_cache.borrow_mut();
            if !cache.entries.contains_key(&dependency_key)
                && cache.entries.len() >= MAX_GENERAL_BOOLEAN_PREVIEW_CACHE_ENTRIES
            {
                if let Some(oldest) = cache.entries.keys().next().cloned() {
                    cache.entries.remove(&oldest);
                }
            }
            cache.entries.insert(dependency_key.clone(), result.clone());
        }
        Ok(GeneralBooleanScenePreview {
            target_object_id,
            operand_object_id,
            dependency_edges,
            dependencies: vec![
                GeneralBooleanSceneDependency {
                    object_id: target_object_id,
                    evaluation_key: target_dependency_key.clone(),
                    transform: target_transform.clone(),
                },
                GeneralBooleanSceneDependency {
                    object_id: operand_object_id,
                    evaluation_key: operand_dependency_key.clone(),
                    transform: operand_transform.clone(),
                },
            ],
            target_dependency_key,
            operand_dependency_key,
            dependency_key,
            operation,
            frame,
            result,
        })
    }

    /// Evaluate the future scene Boolean modifier boundary without creating a
    /// modifier record or publishing geometry. The returned gate status is
    /// intentionally diagnostic-only until the complete numerical, output,
    /// dependency, and Apply qualifications are satisfied.
    #[allow(dead_code)]
    pub(crate) fn evaluate_general_boolean_modifier(
        &self,
        request: GeneralBooleanModifierRequest,
    ) -> Result<GeneralBooleanModifierEvaluation> {
        let preview = self.general_boolean_preview(
            request.target_object_id,
            request.operand_object_id,
            request.operation,
            request.limits,
            request.target,
            request.frame,
        )?;
        Ok(GeneralBooleanModifierEvaluation {
            request,
            preview,
            gate_status: GeneralBooleanModifierGateStatus::diagnostic_only(),
        })
    }

    /// Capture the guard set required by a future transactional Boolean Apply.
    /// The returned plan is disposable and never changes scene state.
    #[allow(dead_code)]
    pub(crate) fn general_boolean_apply_preflight(
        &self,
        request: GeneralBooleanModifierRequest,
    ) -> Result<GeneralBooleanApplyPreflight> {
        let evaluation = self.evaluate_general_boolean_modifier(request)?;
        let source_digests = self.general_boolean_source_digests(
            evaluation.request.target_object_id,
            evaluation.request.operand_object_id,
        )?;
        let allocator_watermarks = self.general_boolean_allocator_watermarks(
            evaluation.request.target_object_id,
            evaluation.request.operand_object_id,
        )?;
        Ok(GeneralBooleanApplyPreflight {
            evaluation,
            expected_revision: self.revision,
            content_digest: self.digest()?,
            state_digest: self.state_digest()?,
            source_digests,
            allocator_watermarks,
            guards_valid: true,
            can_apply: false,
        })
    }

    fn general_boolean_source_digests(
        &self,
        target_object_id: ObjectId,
        operand_object_id: ObjectId,
    ) -> Result<Vec<(ObjectId, String)>> {
        let mut ids = vec![target_object_id, operand_object_id];
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter()
            .map(|id| {
                let object = self.object(id)?;
                let bytes = serde_json::to_vec(&object.mesh)?;
                Ok((id, blake3::hash(&bytes).to_hex().to_string()))
            })
            .collect()
    }

    fn general_boolean_allocator_watermarks(
        &self,
        target_object_id: ObjectId,
        operand_object_id: ObjectId,
    ) -> Result<Vec<(ObjectId, u64, u64, u64)>> {
        let mut ids = vec![target_object_id, operand_object_id];
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter()
            .map(|id| {
                let object = self.object(id)?;
                Ok((
                    id,
                    self.component_watermarks
                        .get(&id)
                        .copied()
                        .unwrap_or(object.mesh.next_component_id),
                    self.modifier_watermarks
                        .get(&id)
                        .copied()
                        .unwrap_or(object.next_modifier_id),
                    self.shape_key_watermarks
                        .get(&id)
                        .copied()
                        .unwrap_or(object.next_shape_key_id),
                ))
            })
            .collect()
    }

    fn prune_managed_images(&mut self) {
        let referenced: BTreeSet<_> = self
            .contents
            .materials
            .values()
            .flat_map(|material| {
                [
                    material.base_color_texture.as_ref(),
                    material.normal_texture.as_ref(),
                    material.height_texture.as_ref(),
                ]
                .into_iter()
                .flatten()
                .map(|texture| texture.path.clone())
            })
            .collect();
        self.contents
            .managed_images
            .retain(|key, _| referenced.contains(key));
    }

    fn apply_imported_gltf(&mut self, imported: crate::ImportedGltf) -> Result<Vec<ObjectId>> {
        let crate::ImportedGltf {
            objects,
            materials,
            managed_images,
            render_camera,
            lights,
            frame_rate,
            current_frame,
        } = imported;
        crate::assets::validate_managed_images(&managed_images)?;
        for (key, image) in managed_images {
            self.contents.managed_images.entry(key).or_insert(image);
        }
        let mut material_names = BTreeMap::new();
        for material in materials {
            let original = material.name.clone();
            if material_names.contains_key(&original) {
                return Err(EzeeError::InvalidArgument(
                    "imported material names must be unique".into(),
                ));
            }
            let mut name = original.clone();
            let mut suffix = 2_u32;
            while self.contents.materials.contains_key(&name) {
                name = format!("{original} ({suffix})");
                suffix = suffix.checked_add(1).ok_or_else(|| {
                    EzeeError::InvalidArgument("imported material names exhausted".into())
                })?;
            }
            let mut material = material;
            material.name = name.clone();
            material.validate()?;
            material_names.insert(original, name.clone());
            self.contents.materials.insert(name, material);
        }
        let mut object_ids = Vec::with_capacity(objects.len());
        for imported in objects {
            let id = ObjectId(self.next_object_id);
            self.next_object_id = self
                .next_object_id
                .checked_add(1)
                .ok_or_else(|| EzeeError::InvalidArgument("object ID space exhausted".into()))?;
            let material = imported
                .material
                .as_ref()
                .and_then(|name| material_names.get(name).cloned())
                .or(imported.material);
            let material_slots: Vec<_> = imported
                .material_slots
                .iter()
                .map(|name| {
                    material_names
                        .get(name)
                        .cloned()
                        .or_else(|| {
                            self.contents
                                .materials
                                .contains_key(name)
                                .then(|| name.clone())
                        })
                        .ok_or_else(|| EzeeError::MaterialNotFound(name.clone()))
                })
                .collect::<Result<_>>()?;
            let mut mesh = imported.mesh;
            for face in &mut mesh.faces {
                if let Some(slot) = face.material_slot {
                    if slot as usize >= material_slots.len() {
                        return Err(EzeeError::InvalidArgument(
                            "imported face references a missing material slot".into(),
                        ));
                    }
                }
            }
            if material
                .as_ref()
                .is_some_and(|name| !self.contents.materials.contains_key(name))
            {
                return Err(EzeeError::MaterialNotFound(material.unwrap_or_default()));
            }
            mesh.validate_renderable()?;
            imported.transform.validate()?;
            self.contents.objects.insert(
                id,
                Object {
                    id,
                    name: imported.name,
                    mesh,
                    transform: imported.transform,
                    hidden: false,
                    material,
                    material_slots,
                    modifiers: Vec::new(),
                    transform_keyframes: imported.transform_keyframes,
                    modifier_property_tracks: Vec::new(),
                    next_shape_key_id: imported
                        .shape_keys
                        .iter()
                        .map(|key| key.id.0)
                        .max()
                        .unwrap_or(0)
                        .checked_add(1)
                        .ok_or_else(|| {
                            EzeeError::InvalidArgument("imported shape key IDs exhausted".into())
                        })?,
                    shape_keys: imported.shape_keys,
                    next_modifier_id: 1,
                    evaluation_cache: default_evaluation_cache(),
                },
            );
            object_ids.push(id);
        }
        if let Some(camera) = render_camera {
            self.render_settings.camera = camera;
        }
        if !lights.is_empty() {
            self.render_settings.lights = lights;
        }
        if let Some(frame_rate) = frame_rate {
            self.animation_settings.frame_rate = frame_rate;
        }
        let imported_end = self
            .contents
            .objects
            .values()
            .flat_map(|object| {
                object
                    .transform_keyframes
                    .iter()
                    .map(|keyframe| keyframe.frame)
                    .chain(
                        object
                            .shape_keys
                            .iter()
                            .flat_map(|shape| shape.keyframes.iter().map(|key| key.frame)),
                    )
            })
            .fold(self.animation_settings.frame_start, f32::max);
        if imported_end > self.animation_settings.frame_start {
            self.animation_settings.frame_end = imported_end.max(self.animation_settings.frame_end);
        }
        if let Some(current_frame) = current_frame {
            self.current_frame = current_frame;
        }
        self.current_frame = self.current_frame.clamp(
            self.animation_settings.frame_start,
            self.animation_settings.frame_end,
        );
        self.contents.selection = Selection {
            active_object: object_ids.last().copied(),
            ..Selection::default()
        };
        self.contents.selected_objects = object_ids.last().copied().into_iter().collect();
        Ok(object_ids)
    }

    pub fn render(&self) -> Result<crate::RenderImage> {
        crate::render_scene_at(self, &self.render_settings, self.current_frame)
    }

    pub fn selection(&self) -> &Selection {
        &self.contents.selection
    }

    /// Return the persisted object-mode selection in ascending stable-ID order.
    /// Component selection remains scoped to `selection().active_object`.
    pub fn selected_objects(&self) -> &[ObjectId] {
        &self.contents.selected_objects
    }

    fn normalize_object_selection(&mut self) -> Result<()> {
        let mut selected = self.contents.selected_objects.clone();
        selected.sort_unstable();
        selected.dedup();
        for id in &selected {
            self.object(*id)?;
        }
        if let Some(active) = self.contents.selection.active_object {
            self.object(active)?;
            if !selected.contains(&active) {
                selected.push(active);
                selected.sort_unstable();
            }
        } else if let Some(active) = selected.last().copied() {
            self.contents.selection.active_object = Some(active);
        }
        self.contents.selected_objects = selected;
        Ok(())
    }

    fn prune_object_selection(&mut self) {
        self.contents
            .selected_objects
            .retain(|id| self.contents.objects.contains_key(id));
        if let Some(active) = self.contents.selection.active_object {
            if !self.contents.objects.contains_key(&active) {
                self.contents.selection.active_object =
                    self.contents.selected_objects.last().copied();
            }
        } else {
            self.contents.selection.active_object = self.contents.selected_objects.last().copied();
        }
        if self.contents.selection.active_object.is_none() {
            self.contents.selection.vertices.clear();
            self.contents.selection.edges.clear();
            self.contents.selection.faces.clear();
        }
    }

    fn set_object_selection(
        &mut self,
        object_ids: &[ObjectId],
        operation: crate::ObjectSelectionOperation,
        active_object: Option<ObjectId>,
    ) -> Result<Vec<ObjectId>> {
        use crate::ObjectSelectionOperation as Op;
        let mut requested = object_ids.to_vec();
        requested.sort_unstable();
        requested.dedup();
        if requested.len() != object_ids.len() {
            return Err(EzeeError::InvalidArgument(
                "object selection IDs must be unique".into(),
            ));
        }
        for id in &requested {
            self.object(*id)?;
        }
        if let Some(active) = active_object {
            if !requested.contains(&active) && matches!(operation, Op::Replace | Op::Add) {
                return Err(EzeeError::InvalidArgument(
                    "active_object must be included in object_ids".into(),
                ));
            }
            self.object(active)?;
        }
        let mut selected = match operation {
            Op::Replace => requested,
            Op::Add => self
                .contents
                .selected_objects
                .iter()
                .copied()
                .chain(requested)
                .collect(),
            Op::Subtract => self
                .contents
                .selected_objects
                .iter()
                .copied()
                .filter(|id| !requested.contains(id))
                .collect(),
        };
        selected.sort_unstable();
        selected.dedup();
        self.contents.selected_objects = selected.clone();
        self.contents.selection.vertices.clear();
        self.contents.selection.edges.clear();
        self.contents.selection.faces.clear();
        self.contents.selection.active_object = match active_object {
            Some(active) if selected.contains(&active) => Some(active),
            _ => selected.last().copied(),
        };
        Ok(selected)
    }

    /// Return persistent component sets in deterministic name order.
    pub fn selection_sets(&self) -> &BTreeMap<String, SelectionSet> {
        &self.contents.selection_sets
    }
    pub fn object(&self, id: ObjectId) -> Result<&Object> {
        self.contents
            .objects
            .get(&id)
            .ok_or(EzeeError::ObjectNotFound(id.0))
    }
    fn object_mut(&mut self, id: ObjectId) -> Result<&mut Object> {
        self.meshes_validated.set(false);
        self.contents
            .objects
            .get_mut(&id)
            .ok_or(EzeeError::ObjectNotFound(id.0))
    }

    fn validate_selection_set(&self, name: &str, set: &SelectionSet) -> Result<()> {
        validate_name(name)?;
        let object = self.object(set.object_id)?;
        let modes = [
            !set.vertices.is_empty(),
            !set.edges.is_empty(),
            !set.faces.is_empty(),
        ];
        if modes.iter().filter(|selected| **selected).count() != 1 {
            return Err(EzeeError::InvalidArgument(
                "selection set must contain exactly one non-empty component type".into(),
            ));
        }
        if set.vertices.iter().collect::<BTreeSet<_>>().len() != set.vertices.len() {
            return Err(EzeeError::InvalidArgument(
                "selection set vertices must be unique".into(),
            ));
        }
        for vertex in &set.vertices {
            object.mesh.vertex(*vertex)?;
        }
        for face in &set.faces {
            object.mesh.face(*face)?;
        }
        let mut edges = BTreeSet::new();
        for edge in &set.edges {
            let canonical = EdgeRef::new(edge.from, edge.to)?;
            if *edge != canonical || !edges.insert(canonical) {
                return Err(EzeeError::InvalidArgument(
                    "selection set edges must be canonical and unique".into(),
                ));
            }
            object.mesh.edge_half_edge(*edge)?;
        }
        Ok(())
    }

    /// Retire sets whose source IDs disappeared during a topology edit. A set
    /// is removed as soon as any member disappears so a later Apply cannot
    /// silently operate on a partial region.
    fn prune_selection_sets(&mut self, object_id: ObjectId) {
        if !self
            .contents
            .selection_sets
            .values()
            .any(|set| set.object_id == object_id)
        {
            return;
        }
        let Some((vertices, faces, edges)) = self.object(object_id).ok().and_then(|object| {
            let vertices: BTreeSet<ComponentId> = object
                .mesh
                .vertices
                .iter()
                .map(|vertex| vertex.id)
                .collect();
            let faces: BTreeSet<ComponentId> =
                object.mesh.faces.iter().map(|face| face.id).collect();
            let edges: BTreeSet<EdgeRef> = object
                .mesh
                .edges()
                .ok()?
                .into_iter()
                .map(|entry| entry.edge)
                .collect();
            Some((vertices, faces, edges))
        }) else {
            self.contents
                .selection_sets
                .retain(|_, set| set.object_id != object_id);
            return;
        };
        self.contents.selection_sets.retain(|_, set| {
            if set.object_id != object_id {
                return true;
            }
            set.vertices.iter().all(|id| vertices.contains(id))
                && set.faces.iter().all(|id| faces.contains(id))
                && set.edges.iter().all(|edge| edges.contains(edge))
        });
    }

    fn current_selection_set(&self, name: String) -> Result<(String, SelectionSet)> {
        validate_name(&name)?;
        let selection = self.selection();
        let object_id = selection.active_object.ok_or_else(|| {
            EzeeError::InvalidArgument("a component selection is required".into())
        })?;
        let set = SelectionSet {
            object_id,
            vertices: selection.vertices.clone(),
            edges: selection.edges.clone(),
            faces: selection.faces.clone(),
        };
        self.validate_selection_set(&name, &set)?;
        Ok((name, set))
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|s| s.label.as_str())
    }

    /// Return the committed operation labels in undo order, newest first.
    ///
    /// History is session-only and is deliberately exposed as labels rather
    /// than snapshots so native UI clients can explain the next actions
    /// without gaining access to mutable document internals.
    pub fn undo_labels(&self) -> impl ExactSizeIterator<Item = &str> {
        self.undo
            .iter()
            .rev()
            .map(|snapshot| snapshot.label.as_str())
    }

    /// Return the redoable operation labels in execution order, next first.
    pub fn redo_labels(&self) -> impl ExactSizeIterator<Item = &str> {
        self.redo
            .iter()
            .rev()
            .map(|snapshot| snapshot.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|s| s.label.as_str())
    }

    pub fn execute(&mut self, command: Command) -> Result<Execution> {
        self.execute_batch_from(
            self.project_id,
            self.revision,
            vec![command],
            false,
            CommandOrigin::new("core", "scene.execute"),
        )
    }

    pub fn execute_batch(
        &mut self,
        project_id: Uuid,
        expected_revision: u64,
        commands: Vec<Command>,
        dry_run: bool,
    ) -> Result<Execution> {
        self.execute_batch_from(
            project_id,
            expected_revision,
            commands,
            dry_run,
            CommandOrigin::new("core", "command.execute"),
        )
    }

    /// Execute a transaction while recording the adapter and action that
    /// originated it. Public clients should use this when they can identify
    /// their transport; the legacy execute methods retain a `core` origin.
    pub fn execute_batch_from(
        &mut self,
        project_id: Uuid,
        expected_revision: u64,
        commands: Vec<Command>,
        dry_run: bool,
        origin: CommandOrigin,
    ) -> Result<Execution> {
        self.execute_batch_from_inner(
            project_id,
            expected_revision,
            commands,
            dry_run,
            origin,
            None,
        )
    }

    #[cfg(feature = "bench-internals")]
    #[doc(hidden)]
    pub fn execute_benchmark_stages(
        &mut self,
        command: Command,
    ) -> Result<(Execution, ExecutionStageTimings)> {
        let mut stages = ExecutionStageTimings::default();
        let execution = self.execute_batch_from_inner(
            self.project_id,
            self.revision,
            vec![command],
            false,
            CommandOrigin::new("benchmark", "scene.execute"),
            Some(&mut stages),
        )?;
        Ok((execution, stages))
    }

    #[allow(unused_mut)]
    fn execute_batch_from_inner(
        &mut self,
        project_id: Uuid,
        expected_revision: u64,
        commands: Vec<Command>,
        dry_run: bool,
        origin: CommandOrigin,
        mut stages: Option<&mut ExecutionStageTimings>,
    ) -> Result<Execution> {
        origin.validate()?;
        if project_id != self.project_id {
            return Err(EzeeError::ProjectConflict);
        }
        if expected_revision != self.revision {
            return Err(EzeeError::RevisionConflict {
                expected: expected_revision,
                actual: self.revision,
            });
        }
        if commands.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "transaction needs at least one command".into(),
            ));
        }
        // One candidate per transaction. Failed commands cannot partially change
        // the live document, its IDs, history, or selection.
        let next_revision = self
            .revision
            .checked_add(1)
            .ok_or_else(|| EzeeError::InvalidArgument("revision space exhausted".into()))?;
        let mut candidate =
            measure_execution_stage!(stages, candidate_clone_ms, self.transaction_candidate());
        let mut results = Vec::new();
        for command in &commands {
            let result = measure_execution_stage!(stages, candidate_apply_ms, {
                candidate.apply(command.clone())
            })?;
            candidate.prune_object_selection();
            candidate.normalize_object_selection()?;
            for object_id in changed_object_ids(std::slice::from_ref(&result)) {
                candidate.prune_selection_sets(object_id);
                if candidate.contents.objects.contains_key(&object_id) {
                    let mesh = &mut candidate.object_mut(object_id)?.mesh;
                    mesh.prune_uv0_seams()?;
                    mesh.prune_named_uv_sets()?;
                }
            }
            results.push(result);
            candidate.capture_watermarks();
        }
        candidate.prune_managed_images();
        // Component transforms validate their changed object before
        // returning from `apply`.  Keep the full scene-wide validation pass,
        // but avoid walking that same large source mesh a second time.  The
        // narrow shape check below only applies to a single successful
        // transform command; topology and multi-command transactions retain
        // the ordinary full validation path.
        let already_validated_mesh = match commands.as_slice() {
            // `candidate.apply` has already returned successfully here, and
            // the TransformComponents branch validates the changed positions
            // before producing its GeometryChanged result. Match the command
            // directly so cleanup or future result metadata cannot accidentally
            // disable the mesh-validation skip for this fast path.
            [Command::TransformComponents { object_id, .. }] => Some(*object_id),
            _ => None,
        };
        measure_execution_stage!(stages, candidate_validate_ms, {
            candidate.validate_with_mesh_skip(already_validated_mesh)
        })?;
        let mut committed_digest = None;
        if !dry_run {
            let digest_before =
                measure_execution_stage!(stages, pre_content_digest_ms, self.digest())?;
            let revision_before = self.revision;
            let state_before =
                measure_execution_stage!(stages, pre_state_digest_ms, self.state_digest())?;
            candidate.revision = next_revision;
            let digest_after = measure_execution_stage!(
                stages,
                post_content_digest_ms,
                match candidate
                    .try_transform_digest_from_cached_content(self, &commands, &results)?
                {
                    Some(digest) => Ok(digest),
                    None => candidate.digest(),
                }
            )?;
            let state_after =
                measure_execution_stage!(stages, post_state_digest_ms, candidate.state_digest())?;
            committed_digest = Some(digest_after.clone());
            if self.command_log_base.is_none() && self.command_log_base_scene.is_none() {
                measure_execution_stage!(stages, journal_base_capture_ms, {
                    self.command_log_base_scene = Some(Box::new(self.clone()));
                });
            }
            measure_execution_stage!(stages, history_swap_ms, {
                let new_contents = candidate.contents;
                let old_contents = std::mem::replace(&mut self.contents, new_contents);
                self.undo.push(Snapshot {
                    contents: old_contents,
                    render_settings: self.render_settings.clone(),
                    animation_settings: self.animation_settings.clone(),
                    current_frame: self.current_frame,
                    label: commands[0].name().into(),
                    meshes_validated: self.meshes_validated.get(),
                });
                if self.undo.len() > 200 {
                    self.undo.remove(0);
                }
                self.redo.clear();
                self.render_settings = candidate.render_settings;
                self.animation_settings = candidate.animation_settings;
                self.current_frame = candidate.current_frame;
                self.component_watermarks = candidate.component_watermarks;
                self.modifier_watermarks = candidate.modifier_watermarks;
                self.shape_key_watermarks = candidate.shape_key_watermarks;
                self.next_object_id = candidate.next_object_id;
                self.revision = next_revision;
                self.digest_cache = candidate.digest_cache;
                self.state_digest_cache = candidate.state_digest_cache;
                self.meshes_validated.set(candidate.meshes_validated.get());
            });
            measure_execution_stage!(stages, journal_append_ms, {
                self.command_log.push(CommandLogEntry {
                    sequence: self.command_log.len() as u64,
                    origin: origin.clone(),
                    revision_before,
                    revision_after: next_revision,
                    digest_before,
                    digest_after,
                    state_before,
                    state_after,
                    operation: CommandLogOperation::Execute { commands },
                });
            });
        }
        let (transaction_id, changed_ids, digest) =
            measure_execution_stage!(stages, execution_response_ms, {
                let transaction_id = measure_execution_stage!(stages, transaction_id_ms, {
                    transaction_id(self.project_id, self.revision, &results, dry_run, &origin)
                })?;
                let changed_ids = changed_object_ids(&results);
                let digest = match committed_digest {
                    Some(digest) => digest,
                    None => self.digest()?,
                };
                Ok::<_, EzeeError>((transaction_id, changed_ids, digest))
            })?;
        Ok(Execution {
            transaction_id,
            project_id: self.project_id,
            revision: self.revision,
            dry_run,
            results,
            digest,
            changed_ids,
            warnings: Vec::new(),
        })
    }

    /// A validated disposable preview: no live history, journal or revision changes.
    pub fn preview_commands(&self, commands: Vec<Command>) -> Result<Self> {
        self.preview_commands_with_results(commands)
            .map(|(scene, _)| scene)
    }

    /// Build one validated disposable scene and retain its typed results, so
    /// a UI can display effective bevel widths without evaluating a second time.
    pub fn preview_commands_with_results(
        &self,
        commands: Vec<Command>,
    ) -> Result<(Self, Vec<CommandResult>)> {
        let mut candidate = self.transaction_candidate();
        let mut results = Vec::new();
        for command in commands {
            let result = candidate.apply(command)?;
            candidate.prune_object_selection();
            candidate.normalize_object_selection()?;
            for object_id in changed_object_ids(std::slice::from_ref(&result)) {
                candidate.prune_selection_sets(object_id);
                if candidate.contents.objects.contains_key(&object_id) {
                    let mesh = &mut candidate.object_mut(object_id)?.mesh;
                    mesh.prune_uv0_seams()?;
                    mesh.prune_named_uv_sets()?;
                }
            }
            candidate.capture_watermarks();
            results.push(result);
        }
        candidate.prune_managed_images();
        candidate.validate()?;
        Ok((candidate, results))
    }

    /// Disposable target-edit cage. Only this object's mesh is substituted;
    /// its weights and modifier stack are omitted in the derived view so the
    /// source component IDs remain pickable. Never save this derived scene.
    pub fn shape_key_cage_preview(
        &self,
        object_id: ObjectId,
        shape_key_id: ShapeKeyId,
    ) -> Result<Self> {
        let mesh = self.object(object_id)?.shape_key_cage_mesh(shape_key_id)?;
        let mut candidate = self.transaction_candidate();
        let object = candidate.object_mut(object_id)?;
        object.mesh = mesh;
        object.shape_keys.clear();
        object.modifiers.clear();
        object.modifier_property_tracks.clear();
        Ok(candidate)
    }

    fn transaction_candidate(&self) -> Self {
        Self {
            contents: self.contents.clone(),
            component_watermarks: self.component_watermarks.clone(),
            modifier_watermarks: self.modifier_watermarks.clone(),
            shape_key_watermarks: self.shape_key_watermarks.clone(),
            next_object_id: self.next_object_id,
            project_id: self.project_id,
            revision: self.revision,
            render_settings: self.render_settings.clone(),
            animation_settings: self.animation_settings.clone(),
            current_frame: self.current_frame,
            project_path: self.project_path.clone(),
            command_log_base_scene: None,
            // Candidate contents change before revision advances. Its digest
            // cache must begin empty even when the live scene has a cache.
            digest_cache: RefCell::new(None),
            state_digest_cache: RefCell::new(None),
            meshes_validated: Cell::new(self.meshes_validated.get()),
            ..Self::default()
        }
    }

    /// Reuse the previous canonical digest tree for a narrow transform
    /// transaction. Transfer a uniquely owned tree, or clone a shared one, and
    /// patch through the same JSON values used by `digest`, so key ordering and
    /// number formatting stay byte-compatible. Unsupported shapes fall back.
    fn try_transform_digest_from_cached_content(
        &mut self,
        before: &Scene,
        commands: &[Command],
        results: &[CommandResult],
    ) -> Result<Option<String>> {
        let settings_key = self.digest_settings_key()?;
        if settings_key != before.digest_settings_key()? {
            return Ok(None);
        }
        // The transaction cleanup pass may remove unreferenced managed images
        // or selection sets after a topology edit. The fast path only patches
        // geometry fields, so a changed cleanup cardinality must use the full
        // canonical digest builder instead of carrying stale entries forward.
        if self.contents.managed_images.len() != before.contents.managed_images.len()
            || self.contents.selection_sets.len() != before.contents.selection_sets.len()
        {
            return Ok(None);
        }
        #[derive(Clone, Copy)]
        enum DigestPatch<'a> {
            Components {
                object_id: ObjectId,
                vertex_ids: &'a [ComponentId],
            },
            ObjectTransform {
                object_id: ObjectId,
            },
        }
        let patch = match (commands, results) {
            (
                [Command::TransformComponents { object_id, .. }],
                [CommandResult::GeometryChanged {
                    object_id: result_object_id,
                    vertex_ids,
                    ..
                }],
            ) if object_id == result_object_id && !vertex_ids.is_empty() => {
                DigestPatch::Components {
                    object_id: *object_id,
                    vertex_ids,
                }
            }
            ([Command::Transform { object_id, .. }], [CommandResult::Changed { ids }])
                if ids.len() == 1 && ids[0] == *object_id =>
            {
                DigestPatch::ObjectTransform {
                    object_id: *object_id,
                }
            }
            _ => return Ok(None),
        };
        let base_content = {
            let mut cached = before.digest_cache.borrow_mut();
            let Some(cache) = cached.as_ref() else {
                return Ok(None);
            };
            if cache.revision != before.revision || cache.settings_key != settings_key {
                return Ok(None);
            }
            // The document has already passed validation, and its pre-commit
            // digest was captured above. Transfer this disposable cache instead
            // of cloning its large JSON tree only to discard the old one during
            // history swap. If a later step fails, the live typed document is
            // unchanged and can lazily rebuild its cache. A cloned Scene may
            // still share the tree; unwrap_or_clone preserves that isolation.
            cached.take().unwrap().content
        };
        let object_id = match patch {
            DigestPatch::Components { object_id, .. }
            | DigestPatch::ObjectTransform { object_id, .. } => object_id,
        };
        let Ok(object) = self.object(object_id) else {
            return Ok(None);
        };
        let mut content = Arc::unwrap_or_clone(base_content);
        let Some(objects) = content
            .get_mut("contents")
            .and_then(|value| value.get_mut("objects"))
            .and_then(serde_json::Value::as_object_mut)
        else {
            return Ok(None);
        };
        let Some(object_value) = objects
            .get_mut(&object_id.0.to_string())
            .and_then(serde_json::Value::as_object_mut)
        else {
            return Ok(None);
        };
        if let DigestPatch::ObjectTransform { .. } = patch {
            object_value.insert("transform".into(), serde_json::to_value(&object.transform)?);
            let digest = blake3::hash(&serde_json::to_vec(&content)?)
                .to_hex()
                .to_string();
            *self.digest_cache.borrow_mut() = Some(DigestCache {
                revision: self.revision,
                digest: Some(digest.clone()),
                content: Arc::new(content),
                settings_key,
            });
            return Ok(Some(digest));
        }
        let DigestPatch::Components { vertex_ids, .. } = patch else {
            return Ok(None);
        };
        let Some(mesh_value) = object_value
            .get_mut("mesh")
            .and_then(serde_json::Value::as_object_mut)
        else {
            return Ok(None);
        };
        let wanted: BTreeSet<_> = vertex_ids.iter().copied().collect();
        let positions: BTreeMap<_, _> = object
            .mesh
            .vertices
            .iter()
            .filter(|vertex| wanted.contains(&vertex.id))
            .map(|vertex| (vertex.id, vertex.position))
            .collect();
        if positions.len() != wanted.len() {
            return Ok(None);
        }
        let Some(vertices) = mesh_value
            .get_mut("vertices")
            .and_then(serde_json::Value::as_array_mut)
        else {
            return Ok(None);
        };
        let mut seen = BTreeSet::new();
        for value in vertices {
            let Some(value_object) = value.as_object_mut() else {
                return Ok(None);
            };
            let Some(id) = value_object
                .get("id")
                .and_then(serde_json::Value::as_u64)
                .map(ComponentId)
            else {
                return Ok(None);
            };
            if let Some(position) = positions.get(&id) {
                value_object.insert("position".into(), serde_json::json!(position));
                seen.insert(id);
            }
        }
        if seen.len() != wanted.len() {
            return Ok(None);
        }
        // Component transforms clear authored corner normals. The persisted
        // canonical tree must follow the same skip-if-empty behavior.
        mesh_value.remove("corner_normals");

        if let Some(shape_keys) = object_value
            .get_mut("shape_keys")
            .and_then(serde_json::Value::as_array_mut)
        {
            let shape_positions: BTreeMap<_, _> = object
                .shape_keys
                .iter()
                .flat_map(|shape| {
                    shape
                        .vertices
                        .iter()
                        .filter(|vertex| wanted.contains(&vertex.vertex_id))
                        .map(|vertex| ((shape.id, vertex.vertex_id), vertex.position))
                })
                .collect();
            for shape in shape_keys {
                let Some(shape_object) = shape.as_object_mut() else {
                    return Ok(None);
                };
                let Some(shape_id) = shape_object
                    .get("id")
                    .and_then(serde_json::Value::as_u64)
                    .map(ShapeKeyId)
                else {
                    return Ok(None);
                };
                let Some(shape_vertices) = shape_object
                    .get_mut("vertices")
                    .and_then(serde_json::Value::as_array_mut)
                else {
                    return Ok(None);
                };
                for vertex in shape_vertices {
                    let Some(vertex_object) = vertex.as_object_mut() else {
                        return Ok(None);
                    };
                    let Some(vertex_id) = vertex_object
                        .get("vertex_id")
                        .and_then(serde_json::Value::as_u64)
                        .map(ComponentId)
                    else {
                        return Ok(None);
                    };
                    if let Some(position) = shape_positions.get(&(shape_id, vertex_id)) {
                        vertex_object.insert("position".into(), serde_json::json!(position));
                    }
                }
            }
        }
        let digest = blake3::hash(&serde_json::to_vec(&content)?)
            .to_hex()
            .to_string();
        *self.digest_cache.borrow_mut() = Some(DigestCache {
            revision: self.revision,
            digest: Some(digest.clone()),
            content: Arc::new(content),
            settings_key,
        });
        Ok(Some(digest))
    }

    fn capture_watermarks(&mut self) {
        for (id, object) in &self.contents.objects {
            let high = self.component_watermarks.entry(*id).or_insert(1);
            *high = (*high).max(object.mesh.next_component_id);
            let modifier_high = self.modifier_watermarks.entry(*id).or_insert(1);
            *modifier_high = (*modifier_high).max(object.next_modifier_id);
            let shape_key_high = self.shape_key_watermarks.entry(*id).or_insert(1);
            *shape_key_high = (*shape_key_high).max(object.next_shape_key_id);
        }
    }

    fn allocate_modifier_id(&mut self, object_id: ObjectId) -> Result<ModifierId> {
        let object = self.object_mut(object_id)?;
        let id = ModifierId(object.next_modifier_id);
        object.next_modifier_id = object
            .next_modifier_id
            .checked_add(1)
            .ok_or_else(|| EzeeError::InvalidArgument("modifier ID space exhausted".into()))?;
        Ok(id)
    }

    fn allocate_shape_key_id(&mut self, object_id: ObjectId) -> Result<ShapeKeyId> {
        let object = self.object_mut(object_id)?;
        let id = ShapeKeyId(object.next_shape_key_id);
        object.next_shape_key_id = object
            .next_shape_key_id
            .checked_add(1)
            .ok_or_else(|| EzeeError::InvalidArgument("shape key ID space exhausted".into()))?;
        Ok(id)
    }

    pub fn undo(&mut self) -> Result<String> {
        self.undo_from(CommandOrigin::new("core", "history.undo"))
    }

    pub fn undo_from(&mut self, origin: CommandOrigin) -> Result<String> {
        origin.validate()?;
        let digest_before = self.digest()?;
        let state_before = self.state_digest()?;
        let revision_before = self.revision;
        let revision = self
            .revision
            .checked_add(1)
            .ok_or_else(|| EzeeError::InvalidArgument("revision space exhausted".into()))?;
        let snapshot = self
            .undo
            .pop()
            .ok_or_else(|| EzeeError::History("nothing to undo".into()))?;
        let Snapshot {
            contents,
            render_settings,
            animation_settings,
            current_frame,
            label,
            meshes_validated,
        } = snapshot;
        let previous_contents = std::mem::replace(&mut self.contents, contents);
        let previous_meshes_validated = self.meshes_validated.replace(meshes_validated);
        self.state_digest_cache.borrow_mut().take();
        self.digest_cache.borrow_mut().take();
        self.redo.push(Snapshot {
            contents: previous_contents,
            render_settings: self.render_settings.clone(),
            animation_settings: self.animation_settings.clone(),
            current_frame: self.current_frame,
            label: label.clone(),
            meshes_validated: previous_meshes_validated,
        });
        self.render_settings = render_settings;
        self.animation_settings = animation_settings;
        self.current_frame = current_frame;
        for (id, object) in &mut self.contents.objects {
            object.mesh.next_component_id = object
                .mesh
                .next_component_id
                .max(self.component_watermarks.get(id).copied().unwrap_or(1));
            object.next_modifier_id = object
                .next_modifier_id
                .max(self.modifier_watermarks.get(id).copied().unwrap_or(1));
            object.next_shape_key_id = object
                .next_shape_key_id
                .max(self.shape_key_watermarks.get(id).copied().unwrap_or(1));
        }
        self.revision = revision;
        self.command_log.push(CommandLogEntry {
            sequence: self.command_log.len() as u64,
            origin,
            revision_before,
            revision_after: revision,
            digest_before,
            digest_after: self.digest()?,
            state_before,
            state_after: self.state_digest()?,
            operation: CommandLogOperation::Undo,
        });
        Ok(label)
    }

    pub fn redo(&mut self) -> Result<String> {
        self.redo_from(CommandOrigin::new("core", "history.redo"))
    }

    pub fn redo_from(&mut self, origin: CommandOrigin) -> Result<String> {
        origin.validate()?;
        let digest_before = self.digest()?;
        let state_before = self.state_digest()?;
        let revision_before = self.revision;
        let revision = self
            .revision
            .checked_add(1)
            .ok_or_else(|| EzeeError::InvalidArgument("revision space exhausted".into()))?;
        let snapshot = self
            .redo
            .pop()
            .ok_or_else(|| EzeeError::History("nothing to redo".into()))?;
        let Snapshot {
            contents,
            render_settings,
            animation_settings,
            current_frame,
            label,
            meshes_validated,
        } = snapshot;
        let previous_contents = std::mem::replace(&mut self.contents, contents);
        let previous_meshes_validated = self.meshes_validated.replace(meshes_validated);
        self.state_digest_cache.borrow_mut().take();
        self.digest_cache.borrow_mut().take();
        self.undo.push(Snapshot {
            contents: previous_contents,
            render_settings: self.render_settings.clone(),
            animation_settings: self.animation_settings.clone(),
            current_frame: self.current_frame,
            label: label.clone(),
            meshes_validated: previous_meshes_validated,
        });
        self.render_settings = render_settings;
        self.animation_settings = animation_settings;
        self.current_frame = current_frame;
        for (id, object) in &mut self.contents.objects {
            object.mesh.next_component_id = object
                .mesh
                .next_component_id
                .max(self.component_watermarks.get(id).copied().unwrap_or(1));
            object.next_modifier_id = object
                .next_modifier_id
                .max(self.modifier_watermarks.get(id).copied().unwrap_or(1));
            object.next_shape_key_id = object
                .next_shape_key_id
                .max(self.shape_key_watermarks.get(id).copied().unwrap_or(1));
        }
        self.revision = revision;
        self.command_log.push(CommandLogEntry {
            sequence: self.command_log.len() as u64,
            origin,
            revision_before,
            revision_after: revision,
            digest_before,
            digest_after: self.digest()?,
            state_before,
            state_after: self.state_digest()?,
            operation: CommandLogOperation::Redo,
        });
        Ok(label)
    }

    pub fn validate(&self) -> Result<()> {
        self.validate_with_mesh_skip(None)
    }

    /// Validate all scene invariants, optionally skipping the renderable-mesh
    /// walk for one object whose command implementation already validated the
    /// resulting mesh. This is used only by the committed transform fast path;
    /// callers that did not just validate a mesh must use `validate`.
    fn validate_with_mesh_skip(&self, skip_mesh_object: Option<ObjectId>) -> Result<()> {
        self.meshes_validated.set(false);
        self.render_settings.validate()?;
        self.animation_settings.validate()?;
        valid_frame(self.current_frame)?;
        if !(self.animation_settings.frame_start..=self.animation_settings.frame_end)
            .contains(&self.current_frame)
        {
            return Err(EzeeError::InvalidArgument(
                "current frame must be inside the playback range".into(),
            ));
        }
        if self.schema_version != CURRENT_SCHEMA_VERSION {
            return Err(EzeeError::UnsupportedSchema(self.schema_version));
        }
        if self.project_id.is_nil() {
            return Err(EzeeError::InvalidArgument(
                "project ID cannot be nil".into(),
            ));
        }
        crate::assets::validate_managed_images(self.managed_images())?;
        self.validate_boolean_dependencies()?;
        for (id, object) in self.objects() {
            if id != &object.id || id.0 == 0 || id.0 >= self.next_object_id {
                return Err(EzeeError::InvalidArgument(
                    "invalid object ID or allocator".into(),
                ));
            }
            validate_name(&object.name)?;
            if skip_mesh_object != Some(*id) {
                object.mesh.validate_renderable()?;
            }
            object.transform.validate()?;
            let mut slot_names = BTreeSet::new();
            for slot in &object.material_slots {
                if !self.materials().contains_key(slot) || !slot_names.insert(slot) {
                    return Err(EzeeError::InvalidArgument(
                        "material slots must reference existing, unique materials".into(),
                    ));
                }
            }
            for face in &object.mesh.faces {
                if face
                    .material_slot
                    .is_some_and(|slot| slot as usize >= object.material_slots.len())
                {
                    return Err(EzeeError::InvalidArgument(format!(
                        "face {} references a missing material slot",
                        face.id.0
                    )));
                }
            }
            if object.next_modifier_id == 0 {
                return Err(EzeeError::InvalidArgument(
                    "modifier allocator must be positive".into(),
                ));
            }
            if object.next_shape_key_id == 0 {
                return Err(EzeeError::InvalidArgument(
                    "shape key allocator must be positive".into(),
                ));
            }
            let mut shape_key_ids = BTreeSet::new();
            // This membership index is used only by authored shape targets.
            // Mesh validation above already checks the ordinary source IDs;
            // avoid building another large index when no target references it.
            let mesh_vertices: BTreeSet<_> = if object
                .shape_keys
                .iter()
                .any(|shape| !shape.vertices.is_empty())
            {
                object.mesh.vertices.iter().map(|v| v.id).collect()
            } else {
                BTreeSet::new()
            };
            let mut keyframe_frames = BTreeSet::new();
            for keyframe in &object.transform_keyframes {
                valid_frame(keyframe.frame)?;
                keyframe.transform.validate()?;
                if !keyframe_frames.insert(keyframe.frame.to_bits()) {
                    return Err(EzeeError::InvalidArgument(
                        "transform keyframe frames must be unique".into(),
                    ));
                }
            }
            if object
                .transform_keyframes
                .windows(2)
                .any(|pair| pair[0].frame >= pair[1].frame)
            {
                return Err(EzeeError::InvalidArgument(
                    "transform keyframes must be sorted by increasing frame".into(),
                ));
            }
            for shape_key in &object.shape_keys {
                if shape_key.id.0 == 0
                    || shape_key.id.0 >= object.next_shape_key_id
                    || !shape_key_ids.insert(shape_key.id)
                {
                    return Err(EzeeError::InvalidArgument(
                        "invalid shape key ID or allocator".into(),
                    ));
                }
                validate_name(&shape_key.name)?;
                if !shape_key.blend_mode.valid_weight(shape_key.default_weight) {
                    return Err(EzeeError::InvalidArgument(
                        "shape key default weight is outside its blend mode range".into(),
                    ));
                }
                let mut vertex_ids = BTreeSet::new();
                for vertex in &shape_key.vertices {
                    if !vertex_ids.insert(vertex.vertex_id)
                        || !mesh_vertices.contains(&vertex.vertex_id)
                        || vertex.position.iter().any(|value| !value.is_finite())
                    {
                        return Err(EzeeError::InvalidArgument(
                            "shape key vertices must be unique, finite, and belong to the mesh"
                                .into(),
                        ));
                    }
                }
                let mut frames = BTreeSet::new();
                for keyframe in &shape_key.keyframes {
                    valid_frame(keyframe.frame)?;
                    if !shape_key.blend_mode.valid_weight(keyframe.weight)
                        || !frames.insert(keyframe.frame.to_bits())
                    {
                        return Err(EzeeError::InvalidArgument(
                            "shape key weights must be finite, in the blend mode range, and keyframe frames unique".into(),
                        ));
                    }
                }
                if shape_key
                    .keyframes
                    .windows(2)
                    .any(|pair| pair[0].frame >= pair[1].frame)
                {
                    return Err(EzeeError::InvalidArgument(
                        "shape key keyframes must be sorted by increasing frame".into(),
                    ));
                }
            }
            let mut modifier_ids = BTreeSet::new();
            for modifier in &object.modifiers {
                modifier.validate()?;
                if modifier.id().0 >= object.next_modifier_id || !modifier_ids.insert(modifier.id())
                {
                    return Err(EzeeError::InvalidArgument(
                        "invalid modifier ID or allocator".into(),
                    ));
                }
            }
            object.validate_property_tracks()?;
            // With no modifiers or shape keys, evaluated geometry is exactly
            // the already validated source mesh. Avoid cloning and validating
            // that large mesh twice just to populate equivalent cache entries.
            // Public `Object::evaluate` still performs the full operation when
            // a caller explicitly requests the evaluated branch.
            if !object.modifiers.is_empty() || !object.shape_keys.is_empty() {
                self.evaluate_object_at(*id, EvaluationTarget::Viewport, 0.0)?;
                self.evaluate_object_at(*id, EvaluationTarget::Render, 0.0)?;
            }
            if (!object.modifier_property_tracks.is_empty()
                || object
                    .modifiers
                    .iter()
                    .any(|modifier| matches!(modifier, Modifier::Boolean(_)))
                || object
                    .shape_keys
                    .iter()
                    .any(|shape| shape.blend_mode == ShapeKeyBlendMode::Additive))
                && self.current_frame != 0.0
            {
                self.evaluate_object_at(*id, EvaluationTarget::Viewport, self.current_frame)?;
                self.evaluate_object_at(*id, EvaluationTarget::Render, self.current_frame)?;
            }
            if object
                .material
                .as_ref()
                .is_some_and(|name| !self.materials().contains_key(name))
            {
                return Err(EzeeError::InvalidArgument(
                    "missing assigned material".into(),
                ));
            }
        }
        let mut action_names = BTreeSet::new();
        for action in &self.contents.animation_actions {
            action.validate()?;
            if !action_names.insert(action.name.as_str()) {
                return Err(EzeeError::InvalidArgument(
                    "animation action names must be unique".into(),
                ));
            }
            for track in &action.transform_tracks {
                self.object(track.object_id)?;
            }
            for track in &action.shape_key_tracks {
                let object = self.object(track.object_id)?;
                let shape = object
                    .shape_keys
                    .iter()
                    .find(|shape| shape.id == track.shape_key_id)
                    .ok_or_else(|| {
                        EzeeError::InvalidArgument(format!(
                            "animation action shape key {} is missing from object {}",
                            track.shape_key_id.0, track.object_id.0
                        ))
                    })?;
                if track
                    .keyframes
                    .iter()
                    .any(|keyframe| !shape.blend_mode.valid_weight(keyframe.weight))
                {
                    return Err(EzeeError::InvalidArgument(
                        "animation action shape-key weights are outside the blend mode range"
                            .into(),
                    ));
                }
            }
        }
        let mut clip_names = BTreeSet::new();
        for clip in &self.contents.animation_clips {
            clip.validate()?;
            if !clip_names.insert(clip.name.as_str()) {
                return Err(EzeeError::InvalidArgument(
                    "animation clip names must be unique".into(),
                ));
            }
            if !action_names.contains(clip.action.as_str()) {
                return Err(EzeeError::InvalidArgument(format!(
                    "animation clip references missing action: {}",
                    clip.action
                )));
            }
        }
        for (name, material) in self.materials() {
            if name != &material.name {
                return Err(EzeeError::InvalidArgument(
                    "material name does not match key".into(),
                ));
            }
            material.validate()?;
            for texture in [
                material.base_color_texture.as_ref(),
                material.normal_texture.as_ref(),
                material.height_texture.as_ref(),
            ]
            .into_iter()
            .flatten()
            {
                if texture.path.starts_with(crate::MANAGED_IMAGE_PREFIX)
                    && !self.managed_images().contains_key(&texture.path)
                {
                    return Err(EzeeError::InvalidArgument(format!(
                        "managed texture reference has no embedded PNG payload: {}",
                        texture.path
                    )));
                }
            }
        }
        self.validate_material_property_tracks()?;
        let mut selected_objects = BTreeSet::new();
        for id in &self.contents.selected_objects {
            self.object(*id)?;
            if !selected_objects.insert(*id) {
                return Err(EzeeError::InvalidArgument(
                    "object selection must be sorted and unique".into(),
                ));
            }
        }
        if self
            .contents
            .selected_objects
            .windows(2)
            .any(|pair| pair[0] >= pair[1])
        {
            return Err(EzeeError::InvalidArgument(
                "object selection must be sorted and unique".into(),
            ));
        }
        if let Some(id) = self.selection().active_object {
            let object = self.object(id)?;
            if !selected_objects.is_empty() && !selected_objects.contains(&id) {
                return Err(EzeeError::InvalidArgument(
                    "active object must be in object selection".into(),
                ));
            }
            for vertex in &self.selection().vertices {
                object.mesh.vertex(*vertex)?;
            }
            if self
                .selection()
                .vertices
                .iter()
                .collect::<BTreeSet<_>>()
                .len()
                != self.selection().vertices.len()
            {
                return Err(EzeeError::InvalidArgument(
                    "vertex selection must be unique".into(),
                ));
            }
            for face in &self.selection().faces {
                object.mesh.face(*face)?;
            }
            let mut unique = BTreeSet::new();
            for edge in &self.selection().edges {
                let canonical = EdgeRef::new(edge.from, edge.to)?;
                if *edge != canonical || !unique.insert(canonical) {
                    return Err(EzeeError::InvalidArgument(
                        "edge selection must be canonical and unique".into(),
                    ));
                }
                object.mesh.edge_half_edge(*edge)?;
            }
            let component_modes = [
                !self.selection().vertices.is_empty(),
                !self.selection().edges.is_empty(),
                !self.selection().faces.is_empty(),
            ];
            if component_modes.iter().filter(|selected| **selected).count() > 1 {
                return Err(EzeeError::InvalidArgument(
                    "selection must use exactly one component type".into(),
                ));
            }
        } else if !self.selection().vertices.is_empty()
            || !self.selection().faces.is_empty()
            || !self.selection().edges.is_empty()
        {
            return Err(EzeeError::InvalidArgument(
                "component selection needs active object".into(),
            ));
        }
        for (name, set) in &self.contents.selection_sets {
            self.validate_selection_set(name, set)?;
        }
        self.meshes_validated.set(true);
        Ok(())
    }

    /// Digest excludes session history, revision and allocation high-water marks:
    /// undoing an edit restores the same document content digest.
    fn digest_settings_key(&self) -> Result<Vec<u8>> {
        Ok(serde_json::to_vec(&(
            &self.render_settings,
            &self.animation_settings,
            self.current_frame.to_bits(),
        ))?)
    }

    /// Allocation state matters for subsequent ID generation, unlike content
    /// digests. Preserve the exact original typed serialization, caching only
    /// its hash for the immutable state between transactions.
    pub(crate) fn state_digest(&self) -> Result<String> {
        let metadata_key = serde_json::to_vec(&(
            self.schema_version,
            self.project_id,
            self.revision,
            &self.render_settings,
            &self.animation_settings,
            self.current_frame.to_bits(),
            self.next_object_id,
            &self.component_watermarks,
            &self.modifier_watermarks,
            &self.shape_key_watermarks,
        ))?;
        if let Some(cache) = self.state_digest_cache.borrow().as_ref() {
            if cache.metadata_key == metadata_key {
                return Ok(cache.digest.clone());
            }
        }
        let digest = blake3::hash(&serde_json::to_vec(self)?)
            .to_hex()
            .to_string();
        *self.state_digest_cache.borrow_mut() = Some(StateDigestCache {
            metadata_key,
            digest: digest.clone(),
        });
        Ok(digest)
    }

    pub fn digest(&self) -> Result<String> {
        let settings_key = self.digest_settings_key()?;
        let mut cached_content = None;
        {
            let cache = self.digest_cache.borrow();
            if let Some(cache) = cache.as_ref() {
                if cache.revision == self.revision && cache.settings_key == settings_key {
                    if let Some(digest) = &cache.digest {
                        return Ok(digest.clone());
                    }
                    cached_content = Some(cache.content.clone());
                }
            }
        }
        if let Some(content) = cached_content {
            let digest = blake3::hash(&serde_json::to_vec(content.as_ref())?)
                .to_hex()
                .to_string();
            if let Some(cache) = self.digest_cache.borrow_mut().as_mut() {
                cache.digest = Some(digest.clone());
            }
            return Ok(digest);
        }
        let mut content = serde_json::json!({
            "contents": serde_json::to_value(&self.contents)?,
            "render_settings": self.render_settings,
            "animation_settings": self.animation_settings,
            "current_frame": self.current_frame,
        });
        if let Some(objects) = content
            .get_mut("contents")
            .and_then(|v| v.get_mut("objects"))
            .and_then(|v| v.as_object_mut())
        {
            for object in objects.values_mut() {
                if let Some(object) = object.as_object_mut() {
                    object.remove("next_modifier_id");
                }
                if let Some(mesh) = object.get_mut("mesh").and_then(|v| v.as_object_mut()) {
                    mesh.remove("next_component_id");
                }
            }
        }
        let digest = blake3::hash(&serde_json::to_vec(&content)?)
            .to_hex()
            .to_string();
        *self.digest_cache.borrow_mut() = Some(DigestCache {
            revision: self.revision,
            digest: Some(digest.clone()),
            content: Arc::new(content),
            settings_key,
        });
        Ok(digest)
    }

    /// Replace via a synced temporary file in the same directory. Keep a backup
    /// of an existing target; a failed serialization never truncates the project.
    /// This serializes only; use save_as to also update the session's asset root.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        self.save_file(path.as_ref(), true)
    }

    /// Create a new project atomically; never replace an existing target.
    pub fn save_new(&self, path: impl AsRef<Path>) -> Result<()> {
        self.save_file(path.as_ref(), false)
    }

    fn save_file(&self, path: &Path, overwrite: bool) -> Result<()> {
        self.validate()?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        {
            // Bound staging memory while batching the pretty serializer's
            // small writes. Flush before syncing the temporary file.
            let mut writer = BufWriter::with_capacity(64 * 1024, tmp.as_file_mut());
            serde_json::to_writer_pretty(&mut writer, self)?;
            writer.flush()?;
            writer
                .into_inner()
                .map_err(|error| EzeeError::Io(error.into_error()))?;
        }
        tmp.as_file().sync_all()?;
        if overwrite && path.exists() {
            let mut backup = path.as_os_str().to_os_string();
            backup.push(".bak");
            fs::copy(path, Path::new(&backup))?;
        }
        if overwrite {
            tmp.persist(path)
        } else {
            tmp.persist_noclobber(path)
        }
        .map_err(|e| EzeeError::Io(e.error))?;
        Ok(())
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let absolute = std::path::absolute(path.as_ref())?;
        let bytes = fs::read(&absolute)?;
        let mut value: serde_json::Value = serde_json::from_slice(&bytes)?;
        if let Some(version) = value.get("schema_version").and_then(|v| v.as_u64()) {
            if !(1..=u64::from(CURRENT_SCHEMA_VERSION)).contains(&version) {
                return Err(EzeeError::UnsupportedSchema(version as u32));
            }
            if version == 1 {
                value["schema_version"] = serde_json::json!(2);
                // Schema 2 adds edge selection; schema 1 had faces only.
                if let Some(selection) = value
                    .pointer_mut("/contents/selection")
                    .and_then(|v| v.as_object_mut())
                {
                    selection.insert("edges".into(), serde_json::json!([]));
                }
            }
            if version <= 2 {
                value["schema_version"] = serde_json::json!(3);
                value["modifier_watermarks"] = serde_json::json!({});
                if let Some(objects) = value
                    .pointer_mut("/contents/objects")
                    .and_then(|v| v.as_object_mut())
                {
                    for object in objects.values_mut() {
                        object["modifiers"] = serde_json::json!([]);
                        object["next_modifier_id"] = serde_json::json!(1);
                    }
                }
            }
            if version <= 3 {
                value["schema_version"] = serde_json::json!(4);
                if let Some(materials) = value
                    .pointer_mut("/contents/materials")
                    .and_then(|v| v.as_object_mut())
                {
                    for material in materials.values_mut() {
                        material["emission_color"] = serde_json::json!([0.0, 0.0, 0.0]);
                        material["emission_strength"] = serde_json::json!(0.0);
                        material["ambient_occlusion"] = serde_json::json!(1.0);
                        material["blend_mode"] = serde_json::json!("alpha_mask");
                        material["transmission"] = serde_json::json!(0.0);
                    }
                }
            }
            if version <= 4 {
                // UV0 and texture references default to absent; never invent UVs
                // or alter the appearance of an existing project during migration.
                if let Some(materials) = value
                    .pointer_mut("/contents/materials")
                    .and_then(|v| v.as_object_mut())
                {
                    for material in materials.values_mut() {
                        let material = material.as_object_mut().ok_or_else(|| {
                            EzeeError::InvalidArgument(
                                "legacy contents.materials values must be objects".into(),
                            )
                        })?;
                        material
                            .entry("blend_mode")
                            .or_insert_with(|| serde_json::json!("alpha_mask"));
                        material
                            .entry("transmission")
                            .or_insert_with(|| serde_json::json!(0.0));
                    }
                }
                value["schema_version"] = serde_json::json!(CURRENT_SCHEMA_VERSION);
            }
            if version <= 5 {
                value["schema_version"] = serde_json::json!(CURRENT_SCHEMA_VERSION);
                let project = value.as_object_mut().ok_or_else(|| {
                    EzeeError::InvalidArgument("legacy project root must be an object".into())
                })?;
                project
                    .entry("current_frame")
                    .or_insert_with(|| serde_json::json!(0.0));
                project
                    .entry("shape_key_watermarks")
                    .or_insert_with(|| serde_json::json!({}));
            }
            if version <= 6 {
                value["schema_version"] = serde_json::json!(CURRENT_SCHEMA_VERSION);
                value
                    .as_object_mut()
                    .ok_or_else(|| {
                        EzeeError::InvalidArgument("legacy project root must be an object".into())
                    })?
                    .entry("animation_settings")
                    .or_insert_with(|| serde_json::json!(AnimationSettings::default()));
            }
            if version <= 7 {
                value["schema_version"] = serde_json::json!(CURRENT_SCHEMA_VERSION);
                if let Some(selection) = value
                    .pointer_mut("/contents/selection")
                    .and_then(|v| v.as_object_mut())
                {
                    selection
                        .entry("vertices")
                        .or_insert_with(|| serde_json::json!([]));
                }
            }
        }
        if value.get("schema_version").and_then(|v| v.as_u64()) == Some(8) {
            value["schema_version"] = serde_json::json!(CURRENT_SCHEMA_VERSION);
        }
        if value.get("schema_version").and_then(|v| v.as_u64()) == Some(9) {
            // Schema 10 adds the typed Array modifier. Existing schema 9
            // projects contain no Array values, so the migration is a version
            // bump only and preserves the source bytes until an explicit save.
            value["schema_version"] = serde_json::json!(CURRENT_SCHEMA_VERSION);
        }
        if value.get("schema_version").and_then(|v| v.as_u64()) == Some(10) {
            // Schema 11 adds the typed Subdivision modifier. Existing schema
            // 10 projects contain no such values, so this is a version bump
            // only and preserves the source bytes until an explicit save.
            value["schema_version"] = serde_json::json!(CURRENT_SCHEMA_VERSION);
        }
        if value.get("schema_version").and_then(|v| v.as_u64()) == Some(11) {
            // Schema 12 adds the typed Weighted Normal modifier and optional
            // evaluated corner normals. Existing schema 11 projects contain
            // neither value, so serde defaults preserve their geometry.
            value["schema_version"] = serde_json::json!(CURRENT_SCHEMA_VERSION);
        }
        if value.get("schema_version").and_then(|v| v.as_u64()) == Some(12) {
            // Schema 13 adds ordered object material slots and optional face
            // slot indices. Existing object-wide assignments become the
            // first slot so their appearance is preserved on save.
            if let Some(objects) = value
                .pointer_mut("/contents/objects")
                .and_then(|v| v.as_object_mut())
            {
                for object in objects.values_mut() {
                    let slots = object
                        .get("material")
                        .and_then(|material| material.as_str())
                        .map(|material| serde_json::json!([material]))
                        .unwrap_or_else(|| serde_json::json!([]));
                    object
                        .as_object_mut()
                        .ok_or_else(|| {
                            EzeeError::InvalidArgument(
                                "legacy contents.objects values must be objects".into(),
                            )
                        })?
                        .entry("material_slots")
                        .or_insert(slots);
                }
            }
            value["schema_version"] = serde_json::json!(CURRENT_SCHEMA_VERSION);
        }
        if value.get("schema_version").and_then(|v| v.as_u64()) == Some(13) {
            // Schema 14 adds persistent named component selections. Existing
            // projects have no sets, so migration is an empty map insertion.
            if let Some(contents) = value
                .pointer_mut("/contents")
                .and_then(|v| v.as_object_mut())
            {
                contents
                    .entry("selection_sets")
                    .or_insert_with(|| serde_json::json!({}));
            }
            value["schema_version"] = serde_json::json!(CURRENT_SCHEMA_VERSION);
        }
        if value.get("schema_version").and_then(|v| v.as_u64()) == Some(14) {
            // Schema 15 adds optional embedded managed PNGs. No external
            // dependencies are read or copied while migrating older projects.
            value["schema_version"] = serde_json::json!(CURRENT_SCHEMA_VERSION);
        }
        if value.get("schema_version").and_then(|v| v.as_u64()) == Some(15) {
            // Schema 16 adds explicit Bevel miter and clamp settings. Serde
            // defaults retain prior geometry; disk bytes remain untouched
            // until an explicit Save writes the new project version.
            value["schema_version"] = serde_json::json!(CURRENT_SCHEMA_VERSION);
        }
        if value.get("schema_version").and_then(|v| v.as_u64()) == Some(16) {
            // Schema 17 adds optional sampled Bevel profile curves. Missing
            // curves use the exact scalar-profile solver through serde's None
            // default; preserve the original file until an explicit Save.
            value["schema_version"] = serde_json::json!(CURRENT_SCHEMA_VERSION);
        }
        if value.get("schema_version").and_then(|v| v.as_u64()) == Some(17) {
            // Schema 18 adds explicit open-surface bevel modes. Serde's
            // ClosedOnly default preserves legacy geometry without disk writes.
            value["schema_version"] = serde_json::json!(CURRENT_SCHEMA_VERSION);
        }
        if value.get("schema_version").and_then(|v| v.as_u64()) == Some(18) {
            // Schema 19 adds the typed Transform modifier. Older files have
            // no such values, so migration changes only the in-memory version.
            value["schema_version"] = serde_json::json!(CURRENT_SCHEMA_VERSION);
        }
        if value.get("schema_version").and_then(|v| v.as_u64()) == Some(19) {
            // Schema 20 adds optional property tracks; empty tracks retain base values.
            value["schema_version"] = serde_json::json!(CURRENT_SCHEMA_VERSION);
        }
        if value.get("schema_version").and_then(|v| v.as_u64()) == Some(20) {
            // Schema 21 adds the typed Simple Deform modifier. Legacy files
            // contain no such modifier; existing property tracks stay intact.
            value["schema_version"] = serde_json::json!(CURRENT_SCHEMA_VERSION);
        }
        if value.get("schema_version").and_then(|v| v.as_u64()) == Some(21) {
            // Schema 22 adds camera lens settings. Missing fields default to
            // the original pinhole path; opening never rewrites disk bytes.
            value["schema_version"] = serde_json::json!(CURRENT_SCHEMA_VERSION);
        }
        if value.get("schema_version").and_then(|v| v.as_u64())
            == Some(u64::from(CURRENT_SCHEMA_VERSION))
        {
            // Older migration branches may already have bumped the root
            // version to the current value. Fill the new field in that case
            // as well, while leaving explicit schema-13 slots untouched.
            if let Some(objects) = value
                .pointer_mut("/contents/objects")
                .and_then(|v| v.as_object_mut())
            {
                for object in objects.values_mut() {
                    if object.get("material_slots").is_none() {
                        let slots = object
                            .get("material")
                            .and_then(|material| material.as_str())
                            .map(|material| serde_json::json!([material]))
                            .unwrap_or_else(|| serde_json::json!([]));
                        object
                            .as_object_mut()
                            .ok_or_else(|| {
                                EzeeError::InvalidArgument(
                                    "legacy contents.objects values must be objects".into(),
                                )
                            })?
                            .insert("material_slots".into(), slots);
                    }
                }
            }
            if let Some(contents) = value
                .pointer_mut("/contents")
                .and_then(|v| v.as_object_mut())
            {
                contents
                    .entry("selection_sets")
                    .or_insert_with(|| serde_json::json!({}));
            }
        }
        // Schema-22 projects predate the persisted UV0 seam table. Record
        // which mesh records actually omit the field before deserializing;
        // an explicit empty table in a newly saved document must remain empty
        // so save/reopen preserves the scene digest.
        let legacy_uv0_seams: BTreeSet<ObjectId> = value
            .pointer("/contents/objects")
            .and_then(|objects| objects.as_object())
            .into_iter()
            .flat_map(|objects| objects.iter())
            .filter_map(|(key, object)| {
                let id = key.parse::<u64>().ok().map(ObjectId)?;
                let mesh = object.get("mesh")?.as_object()?;
                mesh.get("uv0_seams").is_none().then_some(id)
            })
            .collect();
        let mut scene: Self = serde_json::from_value(value)?;
        // Reconstruct only omitted legacy fields. Empty UV0 remains empty.
        for object_id in legacy_uv0_seams {
            if let Some(object) = scene.contents.objects.get_mut(&object_id) {
                if !object.mesh.uv0.is_empty() {
                    object.mesh.rebuild_uv0_seams()?;
                }
            }
        }
        // Projects written before multi-object selection only persisted one
        // active object. Promote that legacy focus to a singleton set.
        scene.normalize_object_selection()?;
        scene.validate()?;
        scene.capture_watermarks();
        scene.project_path = Some(absolute);
        Ok(scene)
    }

    pub fn summary(&self) -> Result<serde_json::Value> {
        let objects: Vec<_> = self.objects().values().map(|object| {
            let stats = object.mesh.validate_renderable()?;
            Ok(serde_json::json!({"id":object.id, "name":object.name, "mesh":stats, "uv0_seams":object.mesh.uv0_seams, "uv_sets":object.mesh.uv_sets, "evaluation":self.evaluation_info_at(object.id, self.current_frame)?, "modifiers":object.modifiers, "evaluated_modifiers":object.modifiers.iter().map(|modifier| object.modifier_at(modifier.id(),self.current_frame)).collect::<Result<Vec<_>>>()?, "modifier_property_tracks":object.modifier_property_tracks, "hidden":object.hidden, "material":object.material, "material_slots":object.material_slots, "face_material_slots":object.mesh.faces.iter().filter_map(|face| face.material_slot.map(|slot| serde_json::json!({"face_id":face.id,"slot":slot}))).collect::<Vec<_>>(), "transform":object.transform, "transform_keyframes":object.transform_keyframes, "shape_keys":object.shape_keys}))
        }).collect::<Result<_>>()?;
        Ok(
            serde_json::json!({"project_id":self.project_id,"schema_version":self.schema_version,"revision":self.revision,"current_frame":self.current_frame,"animation_settings":self.animation_settings,"animation_actions":self.animation_actions(),"animation_clips":self.animation_clips(),"object_count":objects.len(),"objects":objects,"selection":self.selection(),"selected_objects":self.selected_objects(),"selection_sets":self.selection_sets(),"materials":self.materials(),"evaluated_materials":self.materials_at(self.current_frame)?,"property_tracks":self.property_tracks(),"render_settings":self.render_settings,"digest":self.digest()?}),
        )
    }

    fn create_primitive(&mut self, name: String, mesh: Mesh) -> Result<CommandResult> {
        validate_name(&name)?;
        let id = ObjectId(self.next_object_id);
        self.next_object_id = self
            .next_object_id
            .checked_add(1)
            .ok_or_else(|| EzeeError::InvalidArgument("object ID space exhausted".into()))?;
        self.contents.objects.insert(
            id,
            Object {
                id,
                name,
                mesh,
                transform: Transform::default(),
                hidden: false,
                material: None,
                material_slots: Vec::new(),
                modifiers: Vec::new(),
                transform_keyframes: Vec::new(),
                modifier_property_tracks: Vec::new(),
                shape_keys: Vec::new(),
                next_modifier_id: 1,
                next_shape_key_id: 1,
                evaluation_cache: default_evaluation_cache(),
            },
        );
        self.contents.selection = Selection {
            active_object: Some(id),
            ..Selection::default()
        };
        self.contents.selected_objects = vec![id];
        Ok(CommandResult::ObjectCreated { id })
    }

    fn boolean_union_disjoint(
        &mut self,
        target_object_id: ObjectId,
        operand_object_id: ObjectId,
    ) -> Result<CommandResult> {
        if target_object_id == operand_object_id {
            return Err(EzeeError::InvalidArgument(
                "boolean union target and operand must be distinct objects".into(),
            ));
        }
        let target = self.object(target_object_id)?.clone();
        let operand = self.object(operand_object_id)?.clone();
        for (label, object) in [("target", &target), ("operand", &operand)] {
            if object.transform != Transform::default()
                || !object.transform_keyframes.is_empty()
                || !object.modifier_property_tracks.is_empty()
                || !object.modifiers.is_empty()
                || !object.shape_keys.is_empty()
            {
                return Err(EzeeError::InvalidArgument(format!(
                    "boolean union {label} must have identity transforms and no modifiers, shape keys, or animation"
                )));
            }
        }
        if target.material_slots != operand.material_slots || target.material != operand.material {
            return Err(EzeeError::InvalidArgument(
                "boolean union operands must use matching material assignments".into(),
            ));
        }
        let union = target.mesh.boolean_union_disjoint(&operand.mesh)?;
        let target = self.object_mut(target_object_id)?;
        target.mesh = union;
        self.contents.objects.remove(&operand_object_id);
        self.contents
            .selection_sets
            .retain(|_, set| set.object_id != operand_object_id);
        self.contents.selection = Selection {
            active_object: Some(target_object_id),
            ..Selection::default()
        };
        Ok(CommandResult::BooleanUnionApplied {
            target_object_id,
            removed_object_id: operand_object_id,
        })
    }

    fn boolean_boxes(
        &mut self,
        target_object_id: ObjectId,
        operand_object_id: ObjectId,
        operation: crate::BooleanBoxOperation,
    ) -> Result<CommandResult> {
        if target_object_id == operand_object_id {
            return Err(EzeeError::InvalidArgument(
                "box Boolean target and operand must be distinct objects".into(),
            ));
        }
        let target = self.object(target_object_id)?;
        let operand = self.object(operand_object_id)?;
        for (label, object) in [("target", target), ("operand", operand)] {
            if object.transform != Transform::default()
                || !object.transform_keyframes.is_empty()
                || !object.modifier_property_tracks.is_empty()
                || !object.modifiers.is_empty()
                || !object.shape_keys.is_empty()
            {
                return Err(EzeeError::InvalidArgument(format!(
                    "box Boolean {label} must have identity transforms and no modifiers, shape keys, or animation"
                )));
            }
        }
        if target.material_slots != operand.material_slots || target.material != operand.material {
            return Err(EzeeError::InvalidArgument(
                "box Boolean operands must use matching material assignments".into(),
            ));
        }
        let result = crate::boolean_axis_aligned_boxes(&target.mesh, &operand.mesh, operation)?;
        let summary = crate::boolean_mesh_summary(&result.mesh)?;
        self.object_mut(target_object_id)?.mesh = result.mesh;
        self.contents.objects.remove(&operand_object_id);
        self.contents
            .selection_sets
            .retain(|_, set| set.object_id != operand_object_id);
        self.contents.selection = Selection {
            active_object: Some(target_object_id),
            ..Selection::default()
        };
        Ok(CommandResult::BooleanBoxesApplied {
            target_object_id,
            removed_object_id: operand_object_id,
            operation,
            mesh: summary,
            tolerance: result.tolerance,
            face_sources: result.face_sources,
            corner_normals_cleared: result.corner_normals_cleared,
        })
    }

    fn apply(&mut self, command: Command) -> Result<CommandResult> {
        let source_meshes_validated = self.meshes_validated.replace(false);
        self.state_digest_cache.borrow_mut().take();
        match command {
            Command::DetachFaces {
                object_id,
                face_ids,
                name,
                copy,
            } => self.detach_faces(object_id, &face_ids, name, copy),
            Command::AttachObjects {
                target_object_id,
                object_ids,
                bake_evaluated,
                evaluation_target,
            } => self.attach_objects(
                target_object_id,
                &object_ids,
                bake_evaluated,
                evaluation_target,
            ),
            Command::BooleanUnionDisjoint {
                target_object_id,
                operand_object_id,
            } => self.boolean_union_disjoint(target_object_id, operand_object_id),
            Command::BooleanBoxes {
                target_object_id,
                operand_object_id,
                operation,
            } => self.boolean_boxes(target_object_id, operand_object_id, operation),
            Command::DissolveEdges { object_id, edges } => {
                let change = dissolve_object(self.object_mut(object_id)?, |mesh| {
                    mesh.dissolve_edges(&edges)
                })?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: change.selected_faces.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::DissolveVertices {
                object_id,
                vertex_ids,
            } => {
                let change = dissolve_object(self.object_mut(object_id)?, |mesh| {
                    mesh.dissolve_vertices(&vertex_ids)
                })?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: change.selected_faces.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::FillHoles {
                object_id,
                edges,
                triangulate,
                material_slot,
            } => {
                let object = self.object(object_id)?;
                ensure_topology_editable(object)?;
                if material_slot.is_some_and(|slot| slot as usize >= object.material_slots.len()) {
                    return Err(EzeeError::InvalidArgument(
                        "fill material_slot must name an existing object material slot".into(),
                    ));
                }
                let change = self.object_mut(object_id)?.mesh.fill_holes(
                    &edges,
                    triangulate,
                    material_slot,
                )?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: change.selected_faces.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::TriangulateFaces {
                object_id,
                face_ids,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self
                    .object_mut(object_id)?
                    .mesh
                    .triangulate_faces(&face_ids)?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: change.selected_faces.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::QuadrangulateFaces {
                object_id,
                face_ids,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self
                    .object_mut(object_id)?
                    .mesh
                    .quadrangulate_faces(&face_ids)?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: change.selected_faces.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::Knife { object_id, cuts } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self.object_mut(object_id)?.mesh.knife(&cuts)?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    edges: change.selected_edges.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::ImportSceneData { data } => {
                let object_ids = self.apply_imported_gltf(data)?;
                Ok(CommandResult::SceneImported { object_ids })
            }
            Command::CreateCube { name, size } => {
                let mesh = Mesh::cube(name.clone(), size)?;
                self.create_primitive(name, mesh)
            }
            Command::CreatePlane {
                name,
                width,
                length,
                segments_x,
                segments_y,
            } => {
                let mesh = Mesh::plane(name.clone(), width, length, segments_x, segments_y)?;
                self.create_primitive(name, mesh)
            }
            Command::CreateCylinder {
                name,
                radius,
                depth,
                segments,
                height_segments,
                capped,
            } => {
                let mesh = Mesh::cylinder(
                    name.clone(),
                    radius,
                    depth,
                    segments,
                    height_segments,
                    capped,
                )?;
                self.create_primitive(name, mesh)
            }
            Command::CreateUvSphere {
                name,
                radius,
                segments,
                rings,
            } => {
                let mesh = Mesh::uv_sphere(name.clone(), radius, segments, rings)?;
                self.create_primitive(name, mesh)
            }
            Command::SelectObject { id } => {
                self.object(id)?;
                self.contents.selection = Selection {
                    vertices: Vec::new(),
                    active_object: Some(id),
                    edges: Vec::new(),
                    faces: Vec::new(),
                };
                self.contents.selected_objects = vec![id];
                Ok(CommandResult::Changed { ids: vec![id] })
            }
            Command::SelectObjects {
                object_ids,
                operation,
                active_object,
            } => {
                let selected = self.set_object_selection(&object_ids, operation, active_object)?;
                Ok(CommandResult::Changed { ids: selected })
            }
            Command::ClearSelection => {
                self.contents.selection = Selection::default();
                self.contents.selected_objects.clear();
                Ok(CommandResult::Changed { ids: Vec::new() })
            }
            Command::SaveSelectionSet { name } => {
                let (name, set) = self.current_selection_set(name)?;
                let object_id = set.object_id;
                self.contents.selection_sets.insert(name, set);
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::ApplySelectionSet { name } => {
                let set = self
                    .contents
                    .selection_sets
                    .get(&name)
                    .cloned()
                    .ok_or_else(|| EzeeError::SelectionSetNotFound(name.clone()))?;
                self.validate_selection_set(&name, &set)?;
                let object_id = set.object_id;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    vertices: set.vertices,
                    edges: set.edges,
                    faces: set.faces,
                };
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::DeleteSelectionSet { name } => {
                let set = self
                    .contents
                    .selection_sets
                    .remove(&name)
                    .ok_or_else(|| EzeeError::SelectionSetNotFound(name.clone()))?;
                Ok(CommandResult::Changed {
                    ids: vec![set.object_id],
                })
            }
            Command::ModifyComponentSelection {
                object_id,
                mode,
                operation,
                seeds,
            } => {
                let targets = self
                    .object(object_id)?
                    .mesh
                    .modified_selection(mode, operation, &seeds)?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    vertices: targets.vertices,
                    edges: targets.edges,
                    faces: targets.faces,
                };
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::ShortestPath {
                object_id,
                endpoints,
            } => {
                let object = self.object(object_id)?;
                let (vertices, edges) = match endpoints {
                    crate::ShortestPathEndpoints::Vertices { start, end } => {
                        (object.mesh.shortest_vertex_path(start, end)?, Vec::new())
                    }
                    crate::ShortestPathEndpoints::Edges { start, end } => {
                        (Vec::new(), object.mesh.shortest_edge_path(start, end)?)
                    }
                };
                let mut vertices = vertices;
                let mut edges = edges;
                vertices.sort();
                edges.sort();
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    vertices,
                    edges,
                    faces: Vec::new(),
                };
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::SelectFaces {
                object_id,
                face_ids,
            } => {
                let mesh = &self.object(object_id)?.mesh;
                let unique: BTreeSet<_> = face_ids.into_iter().collect();
                for id in &unique {
                    mesh.face(*id)?;
                }
                self.contents.selection = Selection {
                    vertices: Vec::new(),
                    active_object: Some(object_id),
                    edges: Vec::new(),
                    faces: unique.into_iter().collect(),
                };
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::SelectVertices {
                object_id,
                vertex_ids,
            } => {
                let mesh = &self.object(object_id)?.mesh;
                let unique: BTreeSet<_> = vertex_ids.into_iter().collect();
                for id in &unique {
                    mesh.vertex(*id)?;
                }
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    vertices: unique.into_iter().collect(),
                    ..Selection::default()
                };
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::SelectEdges { object_id, edges } => {
                let mesh = &self.object(object_id)?.mesh;
                let mut unique = BTreeSet::new();
                for edge in edges {
                    let canonical = EdgeRef::new(edge.from, edge.to)?;
                    mesh.edge_half_edge(canonical)?;
                    unique.insert(canonical);
                }
                self.contents.selection = Selection {
                    vertices: Vec::new(),
                    active_object: Some(object_id),
                    edges: unique.into_iter().collect(),
                    faces: Vec::new(),
                };
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::Transform {
                object_id,
                transform,
            } => {
                transform.validate()?;
                self.object_mut(object_id)?.transform = transform;
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::SetOrigin { object_id, pivot } => {
                self.set_object_origin(object_id, pivot)?;
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::TransformObjects { updates } => {
                if updates.is_empty() {
                    return Err(EzeeError::InvalidArgument(
                        "multi-object transform requires at least one update".into(),
                    ));
                }
                let mut updates = updates;
                updates.sort_by_key(|update| update.object_id);
                if updates
                    .windows(2)
                    .any(|pair| pair[0].object_id == pair[1].object_id)
                {
                    return Err(EzeeError::InvalidArgument(
                        "multi-object transform IDs must be unique".into(),
                    ));
                }
                for update in &updates {
                    update.transform.validate()?;
                    self.object(update.object_id)?;
                }
                let ids = updates.iter().map(|update| update.object_id).collect();
                for update in updates {
                    self.object_mut(update.object_id)?.transform = update.transform;
                }
                Ok(CommandResult::Changed { ids })
            }
            Command::FreezeTransforms {
                object_id,
                bake_animation,
            } => self.freeze_transforms(object_id, bake_animation),
            Command::ResetTransforms {
                object_id,
                clear_animation,
            } => self.reset_transforms(object_id, clear_animation),
            Command::FreezeTransformChannels {
                object_id,
                channels,
                bake_animation,
            } => self.freeze_transform_channels(object_id, channels, bake_animation),
            Command::ResetTransformChannels {
                object_id,
                channels,
                clear_animation,
            } => self.reset_transform_channels(object_id, channels, clear_animation),
            Command::Rename { object_id, name } => {
                validate_name(&name)?;
                self.object_mut(object_id)?.name = name;
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::TransformComponents {
                object_id,
                targets,
                transform,
                space,
                pivot,
            } => {
                let frame = self.current_frame;
                let (vertex_ids, face_ids, pivot) =
                    self.object_mut(object_id)?.transform_components_in_place(
                        &targets,
                        &transform,
                        space,
                        pivot,
                        frame,
                        !source_meshes_validated,
                    )?;
                Ok(CommandResult::GeometryChanged {
                    object_id,
                    vertex_ids,
                    face_ids,
                    pivot,
                })
            }
            Command::MergeVertices {
                object_id,
                vertex_ids,
                distance,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self
                    .object_mut(object_id)?
                    .mesh
                    .merge_vertices(&vertex_ids, distance)?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    vertices: change.selected_vertices.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::SlideEdges {
                object_id,
                edges,
                factor,
            } => {
                let (vertex_ids, face_ids, pivot) =
                    self.object_mut(object_id)?.slide_edges(&edges, factor)?;
                Ok(CommandResult::GeometryChanged {
                    object_id,
                    vertex_ids,
                    face_ids,
                    pivot,
                })
            }
            Command::Hide { object_id, hidden } => {
                self.object_mut(object_id)?.hidden = hidden;
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::Delete { object_id } => {
                self.object(object_id)?;
                self.contents.objects.remove(&object_id);
                if self.selection().active_object == Some(object_id) {
                    self.contents.selection = Selection::default();
                }
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::Duplicate { object_id } => {
                let mut object = self.object(object_id)?.clone();
                let id = ObjectId(self.next_object_id);
                self.next_object_id = self.next_object_id.checked_add(1).ok_or_else(|| {
                    EzeeError::InvalidArgument("object ID space exhausted".into())
                })?;
                object.id = id;
                object.name.push_str(" Copy");
                self.contents.objects.insert(id, object);
                self.contents.selection = Selection {
                    vertices: Vec::new(),
                    active_object: Some(id),
                    edges: Vec::new(),
                    faces: Vec::new(),
                };
                Ok(CommandResult::ObjectCreated { id })
            }
            Command::Extrude {
                object_id,
                face_ids,
                distance,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self
                    .object_mut(object_id)?
                    .mesh
                    .extrude_faces(&face_ids, distance)?;
                self.contents.selection = Selection {
                    vertices: Vec::new(),
                    active_object: Some(object_id),
                    edges: Vec::new(),
                    faces: change.selected_faces.clone(),
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::ExtrudeOptions {
                object_id,
                face_ids,
                distance,
                individual,
                direction,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self
                    .object_mut(object_id)?
                    .mesh
                    .extrude_faces_with_options(&face_ids, distance, individual, direction)?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: change.selected_faces.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::ExtrudeToTarget {
                object_id,
                face_id,
                target,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self
                    .object_mut(object_id)?
                    .mesh
                    .extrude_face_to_target(face_id, target)?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: change.selected_faces.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::FlipNormals {
                object_id,
                face_ids,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let face_ids = self.object_mut(object_id)?.mesh.flip_normals(&face_ids)?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: face_ids.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::GeometryChanged {
                    object_id,
                    vertex_ids: Vec::new(),
                    face_ids,
                    pivot: [0.0; 3],
                })
            }
            Command::RecalculateNormals { object_id } => {
                let face_ids = self.object_mut(object_id)?.mesh.recalculate_normals()?;
                Ok(CommandResult::GeometryChanged {
                    object_id,
                    vertex_ids: Vec::new(),
                    face_ids,
                    pivot: [0.0; 3],
                })
            }
            Command::AlignNormals {
                object_id,
                face_ids,
                reference_face_id,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let face_ids = self
                    .object_mut(object_id)?
                    .mesh
                    .align_normals(&face_ids, reference_face_id)?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: face_ids.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::GeometryChanged {
                    object_id,
                    vertex_ids: Vec::new(),
                    face_ids,
                    pivot: [0.0; 3],
                })
            }
            Command::Mirror {
                object_id,
                axis,
                merge,
                clipping,
                bisect,
                merge_distance,
            } => {
                let object = self.object(object_id)?;
                ensure_topology_editable(object)?;
                if !object.modifiers.is_empty() {
                    return Err(EzeeError::InvalidArgument(
                        "destructive mirror requires removing modifiers first; use modifier.add_mirror for a non-destructive stack edit".into(),
                    ));
                }
                let source = object.mesh.clone();
                let mirrored = source.mirror(axis, merge, clipping, bisect, merge_distance)?;
                let change = mirror_topology_change(&source, &mirrored)?;
                self.object_mut(object_id)?.mesh = mirrored;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: change.selected_faces.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::Inset {
                object_id,
                face_ids,
                amount,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self
                    .object_mut(object_id)?
                    .mesh
                    .inset_faces(&face_ids, amount)?;
                self.contents.selection = Selection {
                    vertices: Vec::new(),
                    active_object: Some(object_id),
                    edges: Vec::new(),
                    faces: change.selected_faces.clone(),
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::InsetOptions {
                object_id,
                face_ids,
                amount,
                percentage,
                individual,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self
                    .object_mut(object_id)?
                    .mesh
                    .inset_faces_with_options(&face_ids, amount, percentage, individual)?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: change.selected_faces.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::BridgeEdgeLoops {
                object_id,
                edges,
                spans,
                twist,
                taper,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self
                    .object_mut(object_id)?
                    .mesh
                    .bridge_edge_loops(&edges, spans, twist, taper)?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: change.selected_faces.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::ConnectBoundaryEdges { object_id, edges } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self
                    .object_mut(object_id)?
                    .mesh
                    .connect_boundary_edges(&edges)?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: change.selected_faces.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::ConnectEdges {
                object_id,
                edges,
                segments,
                slide,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self
                    .object_mut(object_id)?
                    .mesh
                    .connect_edges(&edges, segments, slide)?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    edges: change.selected_edges.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::LoopCut {
                object_id,
                edge,
                position,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self.object_mut(object_id)?.mesh.loop_cut(edge, position)?;
                self.contents.selection = Selection {
                    vertices: Vec::new(),
                    active_object: Some(object_id),
                    edges: change.selected_edges.clone(),
                    faces: change.selected_faces.clone(),
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::LoopCutMultiple {
                object_id,
                edge,
                count,
                slide,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self
                    .object_mut(object_id)?
                    .mesh
                    .loop_cut_multiple(edge, count, slide)?;
                self.contents.selection = Selection {
                    vertices: Vec::new(),
                    active_object: Some(object_id),
                    edges: change.selected_edges.clone(),
                    faces: change.selected_faces.clone(),
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::LoopCutOffset {
                object_id,
                edge,
                count,
                offset,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self
                    .object_mut(object_id)?
                    .mesh
                    .loop_cut_offset(edge, count, offset)?;
                self.contents.selection = Selection {
                    vertices: Vec::new(),
                    active_object: Some(object_id),
                    edges: change.selected_edges.clone(),
                    faces: change.selected_faces.clone(),
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::DeleteFaces {
                object_id,
                face_ids,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self.object_mut(object_id)?.mesh.delete_faces(&face_ids)?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::DeleteEdges { object_id, edges } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self.object_mut(object_id)?.mesh.delete_edges(&edges)?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::DeleteVertices {
                object_id,
                vertex_ids,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self
                    .object_mut(object_id)?
                    .mesh
                    .delete_vertices(&vertex_ids)?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::UvBoxProject {
                object_id,
                tiles_per_meter,
            } => {
                self.object_mut(object_id)?
                    .mesh
                    .project_uv0_box(tiles_per_meter)?;
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::UvSet { object_id, faces } => {
                self.object_mut(object_id)?.mesh.set_uv0(&faces)?;
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::UvTransform {
                object_id,
                face_ids,
                translation,
                rotation_degrees,
                scale,
                pivot,
            } => {
                self.object_mut(object_id)?.mesh.transform_uv0(
                    &face_ids,
                    translation,
                    rotation_degrees,
                    scale,
                    pivot,
                )?;
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::UvPackGrid {
                object_id,
                face_ids,
                padding,
            } => {
                self.object_mut(object_id)?
                    .mesh
                    .pack_uv0_grid(&face_ids, padding)?;
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::UvPackIslands {
                object_id,
                face_ids,
                padding,
            } => {
                self.object_mut(object_id)?
                    .mesh
                    .pack_uv0_islands(&face_ids, padding)?;
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::UvUnwrapConformal {
                object_id,
                face_ids,
            } => {
                self.object_mut(object_id)?
                    .mesh
                    .unwrap_uv0_conformal(&face_ids)?;
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::UvClear { object_id } => {
                let mesh = &mut self.object_mut(object_id)?.mesh;
                mesh.uv0.clear();
                mesh.uv0_seams.clear();
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::NamedUvSet {
                object_id,
                name,
                faces,
            } => {
                self.object_mut(object_id)?
                    .mesh
                    .set_named_uv_set(&name, &faces)?;
                Ok(CommandResult::UvSetChanged {
                    object_id,
                    name,
                    removed: false,
                })
            }
            Command::NamedUvClear { object_id, name } => {
                self.object_mut(object_id)?.mesh.clear_named_uv_set(&name)?;
                Ok(CommandResult::UvSetChanged {
                    object_id,
                    name,
                    removed: true,
                })
            }
            Command::NamedUvTransform {
                object_id,
                name,
                face_ids,
                translation,
                rotation_degrees,
                scale,
                pivot,
            } => {
                self.object_mut(object_id)?.mesh.transform_named_uv(
                    &name,
                    &face_ids,
                    translation,
                    rotation_degrees,
                    scale,
                    pivot,
                )?;
                Ok(CommandResult::UvSetChanged {
                    object_id,
                    name,
                    removed: false,
                })
            }
            Command::Bevel {
                object_id,
                width,
                segments,
                profile,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let source = &self.object(object_id)?.mesh;
                let mesh = source.bevel_all_edges(width, segments, profile)?;
                let change = crate::TopologyChange {
                    created_vertices: mesh.vertices.iter().map(|v| v.id).collect(),
                    removed_vertices: source.vertices.iter().map(|v| v.id).collect(),
                    removed_edges: source
                        .edges()?
                        .into_iter()
                        .map(|entry| entry.edge)
                        .collect(),
                    created_faces: mesh.faces.iter().map(|f| f.id).collect(),
                    removed_faces: source.faces.iter().map(|f| f.id).collect(),
                    selected_faces: mesh
                        .faces
                        .iter()
                        .skip(source.faces.len())
                        .map(|f| f.id)
                        .collect(),
                    face_remap: source
                        .faces
                        .iter()
                        .zip(&mesh.faces)
                        .map(|(old, new)| (old.id, vec![new.id]))
                        .collect(),
                    ..crate::TopologyChange::default()
                };
                self.object_mut(object_id)?.mesh = mesh;
                self.contents.selection = Selection {
                    vertices: Vec::new(),
                    active_object: Some(object_id),
                    faces: change.selected_faces.clone(),
                    edges: Vec::new(),
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::BevelEdges {
                object_id,
                edges,
                width,
                segments,
                profile,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let mesh = &mut self.object_mut(object_id)?.mesh;
                let change = mesh.bevel_edges(&edges, width, segments, profile)?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: change.selected_faces.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::BevelOptions {
                object_id,
                width,
                segments,
                profile,
                miter,
                clamp_overlap,
                profile_curve,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let source = &self.object(object_id)?.mesh;
                let (mesh, effective_width) = source.bevel_all_edges_with_profile_curve(
                    width,
                    segments,
                    profile,
                    miter,
                    clamp_overlap,
                    profile_curve.as_deref(),
                )?;
                let change = crate::TopologyChange {
                    created_vertices: mesh.vertices.iter().map(|v| v.id).collect(),
                    removed_vertices: source.vertices.iter().map(|v| v.id).collect(),
                    removed_edges: source
                        .edges()?
                        .into_iter()
                        .map(|entry| entry.edge)
                        .collect(),
                    created_faces: mesh.faces.iter().map(|f| f.id).collect(),
                    removed_faces: source.faces.iter().map(|f| f.id).collect(),
                    selected_faces: mesh
                        .faces
                        .iter()
                        .skip(source.faces.len())
                        .map(|f| f.id)
                        .collect(),
                    face_remap: source
                        .faces
                        .iter()
                        .zip(&mesh.faces)
                        .map(|(old, new)| (old.id, vec![new.id]))
                        .collect(),
                    ..crate::TopologyChange::default()
                };
                self.object_mut(object_id)?.mesh = mesh;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: change.selected_faces.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::BevelApplied {
                    object_id,
                    change,
                    requested_width: width,
                    effective_width,
                    clamped: effective_width != width,
                })
            }
            Command::BevelEdgesOptions {
                object_id,
                edges,
                width,
                segments,
                profile,
                miter,
                clamp_overlap,
                profile_curve,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let (change, effective_width) = self
                    .object_mut(object_id)?
                    .mesh
                    .bevel_edges_with_profile_curve(
                        &edges,
                        width,
                        segments,
                        profile,
                        miter,
                        clamp_overlap,
                        profile_curve.as_deref(),
                    )?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: change.selected_faces.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::BevelApplied {
                    object_id,
                    change,
                    requested_width: width,
                    effective_width,
                    clamped: effective_width != width,
                })
            }
            Command::RollBoundaryEdge {
                object_id,
                edge,
                radius,
                segments,
                side,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self
                    .object_mut(object_id)?
                    .mesh
                    .roll_boundary_edge(edge, radius, segments, side)?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    edges: change.selected_edges.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::BevelEdgesOpen {
                object_id,
                edges,
                width,
                segments,
                profile,
                miter,
                clamp_overlap,
                profile_curve,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let (change, effective_width) = self.object_mut(object_id)?.mesh.bevel_edges_open(
                    &edges,
                    width,
                    segments,
                    profile,
                    miter,
                    clamp_overlap,
                    profile_curve.as_deref(),
                )?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: change.selected_faces.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::BevelApplied {
                    object_id,
                    change,
                    requested_width: width,
                    effective_width,
                    clamped: effective_width != width,
                })
            }
            Command::BevelBoundaryVertices {
                object_id,
                vertex_ids,
                width,
                segments,
                profile,
                clamp_overlap,
                profile_curve,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let (change, effective_width) =
                    self.object_mut(object_id)?.mesh.bevel_boundary_vertices(
                        &vertex_ids,
                        width,
                        segments,
                        profile,
                        clamp_overlap,
                        profile_curve.as_deref(),
                    )?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: change.selected_faces.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::BevelApplied {
                    object_id,
                    change,
                    requested_width: width,
                    effective_width,
                    clamped: effective_width != width,
                })
            }
            Command::BevelVertices {
                object_id,
                vertex_ids,
                width,
                segments,
                profile,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let change = self.object_mut(object_id)?.mesh.bevel_vertices(
                    &vertex_ids,
                    width,
                    segments,
                    profile,
                )?;
                self.contents.selection = Selection {
                    active_object: Some(object_id),
                    faces: change.selected_faces.clone(),
                    ..Selection::default()
                };
                Ok(CommandResult::TopologyChanged { object_id, change })
            }
            Command::AddBevel {
                object_id,
                name,
                width,
                segments,
                profile,
                edge_mask,
                vertex_mask,
            } => {
                validate_name(&name)?;
                let id = self.allocate_modifier_id(object_id)?;
                let mut modifier = BevelModifier {
                    id,
                    name,
                    width,
                    segments,
                    profile,
                    miter: crate::MiterMode::Auto,
                    clamp_overlap: false,
                    profile_curve: None,
                    edge_mask,
                    vertex_mask,
                    boundary_mode: crate::BevelBoundaryMode::ClosedOnly,
                    enabled: true,
                    show_viewport: true,
                    show_render: true,
                };
                modifier.normalize_masks()?;
                let modifier = Modifier::Bevel(modifier);
                modifier.validate()?;
                self.object_mut(object_id)?.modifiers.push(modifier);
                self.evaluate_object_at(object_id, EvaluationTarget::Viewport, self.current_frame)?;
                Ok(CommandResult::ModifierChanged {
                    object_id,
                    modifier_id: id,
                })
            }
            Command::AddBevelOptions {
                object_id,
                name,
                width,
                segments,
                profile,
                miter,
                clamp_overlap,
                profile_curve,
                edge_mask,
                vertex_mask,
                boundary_mode,
            } => {
                validate_name(&name)?;
                let id = self.allocate_modifier_id(object_id)?;
                let mut modifier = BevelModifier {
                    id,
                    name,
                    width,
                    segments,
                    profile,
                    miter,
                    clamp_overlap,
                    profile_curve,
                    edge_mask,
                    vertex_mask,
                    boundary_mode,
                    enabled: true,
                    show_viewport: true,
                    show_render: true,
                };
                modifier.normalize_masks()?;
                let modifier = Modifier::Bevel(modifier);
                modifier.validate()?;
                self.object_mut(object_id)?.modifiers.push(modifier);
                self.evaluate_object_at(object_id, EvaluationTarget::Viewport, self.current_frame)?;
                Ok(CommandResult::ModifierChanged {
                    object_id,
                    modifier_id: id,
                })
            }
            Command::AddMirror {
                object_id,
                name,
                axis,
                merge,
                clipping,
                bisect,
                merge_distance,
            } => {
                validate_name(&name)?;
                let id = self.allocate_modifier_id(object_id)?;
                let modifier = Modifier::Mirror(MirrorModifier {
                    id,
                    name,
                    axis,
                    merge,
                    clipping,
                    bisect,
                    merge_distance,
                    enabled: true,
                    show_viewport: true,
                    show_render: true,
                });
                modifier.validate()?;
                self.object_mut(object_id)?.modifiers.push(modifier);
                self.evaluate_object_at(object_id, EvaluationTarget::Viewport, self.current_frame)?;
                Ok(CommandResult::ModifierChanged {
                    object_id,
                    modifier_id: id,
                })
            }
            Command::AddArray {
                object_id,
                name,
                count,
                offset,
                object_offset,
            } => {
                validate_name(&name)?;
                let id = self.allocate_modifier_id(object_id)?;
                let modifier = Modifier::Array(ArrayModifier {
                    id,
                    name,
                    count,
                    offset,
                    object_offset,
                    enabled: true,
                    show_viewport: true,
                    show_render: true,
                });
                modifier.validate()?;
                self.object_mut(object_id)?.modifiers.push(modifier);
                self.evaluate_object_at(object_id, EvaluationTarget::Viewport, self.current_frame)?;
                Ok(CommandResult::ModifierChanged {
                    object_id,
                    modifier_id: id,
                })
            }
            Command::AddSolidify {
                object_id,
                name,
                thickness,
                offset,
            } => {
                validate_name(&name)?;
                let id = self.allocate_modifier_id(object_id)?;
                let modifier = Modifier::Solidify(SolidifyModifier {
                    id,
                    name,
                    thickness,
                    offset,
                    enabled: true,
                    show_viewport: true,
                    show_render: true,
                });
                modifier.validate()?;
                self.object_mut(object_id)?.modifiers.push(modifier);
                self.evaluate_object_at(object_id, EvaluationTarget::Viewport, self.current_frame)?;
                Ok(CommandResult::ModifierChanged {
                    object_id,
                    modifier_id: id,
                })
            }
            Command::AddSubdivision {
                object_id,
                name,
                levels,
                render_levels,
            } => {
                validate_name(&name)?;
                let id = self.allocate_modifier_id(object_id)?;
                let modifier = Modifier::Subdivision(SubdivisionModifier {
                    id,
                    name,
                    levels,
                    render_levels,
                    enabled: true,
                    show_viewport: true,
                    show_render: true,
                });
                modifier.validate()?;
                self.object_mut(object_id)?.modifiers.push(modifier);
                self.evaluate_object_at(object_id, EvaluationTarget::Viewport, self.current_frame)?;
                Ok(CommandResult::ModifierChanged {
                    object_id,
                    modifier_id: id,
                })
            }
            Command::AddWeightedNormal {
                object_id,
                name,
                strength,
            } => {
                validate_name(&name)?;
                let id = self.allocate_modifier_id(object_id)?;
                let modifier = Modifier::WeightedNormal(WeightedNormalModifier {
                    id,
                    name,
                    strength,
                    enabled: true,
                    show_viewport: true,
                    show_render: true,
                });
                modifier.validate()?;
                self.object_mut(object_id)?.modifiers.push(modifier);
                self.evaluate_object_at(object_id, EvaluationTarget::Viewport, self.current_frame)?;
                Ok(CommandResult::ModifierChanged {
                    object_id,
                    modifier_id: id,
                })
            }
            Command::AddTransform {
                object_id,
                name,
                transform,
            } => {
                let modifier_id = self.add_transform_modifier(object_id, name, transform)?;
                Ok(CommandResult::ModifierChanged {
                    object_id,
                    modifier_id,
                })
            }
            Command::AddSimpleDeform {
                object_id,
                name,
                mode,
                axis,
                angle_degrees,
                factor,
                length,
                origin,
                limits,
                falloff,
            } => {
                validate_name(&name)?;
                let id = self.allocate_modifier_id(object_id)?;
                let modifier = Modifier::SimpleDeform(SimpleDeformModifier {
                    id,
                    name,
                    mode,
                    axis,
                    angle_degrees,
                    factor,
                    length,
                    origin,
                    limits,
                    falloff,
                    enabled: true,
                    show_viewport: true,
                    show_render: true,
                });
                modifier.validate()?;
                self.object_mut(object_id)?.modifiers.push(modifier);
                self.evaluate_object_at(object_id, EvaluationTarget::Viewport, self.current_frame)?;
                Ok(CommandResult::ModifierChanged {
                    object_id,
                    modifier_id: id,
                })
            }
            Command::AddBoolean {
                object_id,
                name,
                operand_object_id,
                operation,
                operand_material_slot,
            } => {
                let id = self.allocate_modifier_id(object_id)?;
                let modifier = Modifier::Boolean(BooleanModifier {
                    id,
                    name,
                    operand_object_id,
                    operation,
                    operand_material_slot,
                    enabled: true,
                    show_viewport: true,
                    show_render: true,
                });
                modifier.validate()?;
                self.object_mut(object_id)?.modifiers.push(modifier);
                self.validate_boolean_dependencies()?;
                self.evaluate_object_at(object_id, EvaluationTarget::Viewport, self.current_frame)?;
                self.evaluate_object_at(object_id, EvaluationTarget::Render, self.current_frame)?;
                Ok(CommandResult::ModifierChanged {
                    object_id,
                    modifier_id: id,
                })
            }
            Command::SetModifier {
                object_id,
                mut modifier,
            } => {
                if let Modifier::Bevel(bevel) = &mut modifier {
                    bevel.normalize_masks()?;
                }
                modifier.validate()?;
                let index = self
                    .object(object_id)?
                    .modifiers
                    .iter()
                    .position(|m| m.id() == modifier.id())
                    .ok_or(EzeeError::ModifierNotFound(modifier.id().0))?;
                self.object_mut(object_id)?.modifiers[index] = modifier;
                self.evaluate_object_at(object_id, EvaluationTarget::Viewport, self.current_frame)?;
                Ok(CommandResult::ModifierChanged {
                    object_id,
                    modifier_id: self.object(object_id)?.modifiers[index].id(),
                })
            }
            Command::RemoveModifier {
                object_id,
                modifier_id,
            } => {
                let object = self.object_mut(object_id)?;
                let index = object
                    .modifiers
                    .iter()
                    .position(|m| m.id() == modifier_id)
                    .ok_or(EzeeError::ModifierNotFound(modifier_id.0))?;
                object.modifiers.remove(index);
                object
                    .modifier_property_tracks
                    .retain(|track| track.modifier_id != modifier_id);
                self.evaluate_object_at(object_id, EvaluationTarget::Viewport, self.current_frame)?;
                Ok(CommandResult::ModifierChanged {
                    object_id,
                    modifier_id,
                })
            }
            Command::MoveModifier {
                object_id,
                modifier_id,
                index,
            } => {
                let object = self.object_mut(object_id)?;
                let current = object
                    .modifiers
                    .iter()
                    .position(|m| m.id() == modifier_id)
                    .ok_or(EzeeError::ModifierNotFound(modifier_id.0))?;
                if index >= object.modifiers.len() {
                    return Err(EzeeError::InvalidArgument(
                        "modifier target index is out of range".into(),
                    ));
                }
                let modifier = object.modifiers.remove(current);
                object.modifiers.insert(index, modifier);
                self.evaluate_object_at(object_id, EvaluationTarget::Viewport, self.current_frame)?;
                Ok(CommandResult::ModifierChanged {
                    object_id,
                    modifier_id,
                })
            }
            Command::ApplyModifier {
                object_id,
                modifier_id,
                target,
            } => {
                ensure_topology_editable(self.object(object_id)?)?;
                let (index, applied_ids) = {
                    let object = self.object(object_id)?;
                    let index = object
                        .modifiers
                        .iter()
                        .position(|m| m.id() == modifier_id)
                        .ok_or(EzeeError::ModifierNotFound(modifier_id.0))?;
                    (
                        index,
                        object.modifiers[..=index]
                            .iter()
                            .map(Modifier::id)
                            .collect::<Vec<_>>(),
                    )
                };
                if self
                    .object(object_id)?
                    .modifier_property_tracks
                    .iter()
                    .any(|track| applied_ids.contains(&track.modifier_id))
                {
                    return Err(EzeeError::InvalidArgument("cannot apply a modifier prefix with property animation; clear its tracks explicitly after copying the desired sampled values to the base modifier".into()));
                }
                let mesh = self.evaluate_object_prefix_at(
                    object_id,
                    index + 1,
                    target,
                    self.current_frame,
                )?;
                let stats = mesh.validate_renderable()?;
                let object = self.object_mut(object_id)?;
                object.mesh = mesh;
                object.modifiers.drain(..=index);
                if self.selection().active_object == Some(object_id) {
                    self.contents.selection = Selection {
                        vertices: Vec::new(),
                        active_object: Some(object_id),
                        ..Selection::default()
                    };
                }
                Ok(CommandResult::ModifierApplied {
                    object_id,
                    applied_ids,
                    mesh: stats,
                })
            }
            Command::CreateMaterial { material } => {
                material.validate()?;
                let name = material.name.clone();
                if self.materials().contains_key(&name) {
                    return Err(EzeeError::InvalidArgument("material already exists".into()));
                }
                self.contents.materials.insert(name.clone(), material);
                Ok(CommandResult::MaterialCreated { name })
            }
            Command::AssignMaterial {
                object_id,
                material,
            } => {
                if !self.materials().contains_key(&material) {
                    return Err(EzeeError::MaterialNotFound(material));
                }
                self.object_mut(object_id)?.material = Some(material);
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::AddMaterialSlot {
                object_id,
                material,
            } => {
                if !self.materials().contains_key(&material) {
                    return Err(EzeeError::MaterialNotFound(material));
                }
                let object = self.object_mut(object_id)?;
                if object.material_slots.iter().any(|name| name == &material) {
                    return Err(EzeeError::InvalidArgument(
                        "material is already present in this object's slots".into(),
                    ));
                }
                object.material_slots.push(material);
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::RemoveMaterialSlot { object_id, slot } => {
                let object = self.object_mut(object_id)?;
                let slot = usize::try_from(slot).map_err(|_| {
                    EzeeError::InvalidArgument("material slot index is out of range".into())
                })?;
                if slot >= object.material_slots.len() {
                    return Err(EzeeError::InvalidArgument(
                        "material slot index is out of range".into(),
                    ));
                }
                object.material_slots.remove(slot);
                for face in &mut object.mesh.faces {
                    face.material_slot = match face.material_slot {
                        Some(index) if index as usize == slot => None,
                        Some(index) if index as usize > slot => Some(index - 1),
                        other => other,
                    };
                }
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::AssignFaceMaterial {
                object_id,
                face_ids,
                slot,
            } => {
                if face_ids.is_empty() {
                    return Err(EzeeError::InvalidArgument(
                        "select at least one face".into(),
                    ));
                }
                let object = self.object_mut(object_id)?;
                if slot as usize >= object.material_slots.len() {
                    return Err(EzeeError::InvalidArgument(
                        "material slot index is out of range".into(),
                    ));
                }
                let unique: BTreeSet<_> = face_ids.iter().copied().collect();
                if unique.len() != face_ids.len() {
                    return Err(EzeeError::InvalidArgument("duplicate face IDs".into()));
                }
                for face_id in &unique {
                    object.mesh.face(*face_id)?;
                }
                for face in &mut object.mesh.faces {
                    if unique.contains(&face.id) {
                        face.material_slot = Some(slot);
                    }
                }
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::ClearFaceMaterial {
                object_id,
                face_ids,
            } => {
                if face_ids.is_empty() {
                    return Err(EzeeError::InvalidArgument(
                        "select at least one face".into(),
                    ));
                }
                let object = self.object_mut(object_id)?;
                let unique: BTreeSet<_> = face_ids.iter().copied().collect();
                if unique.len() != face_ids.len() {
                    return Err(EzeeError::InvalidArgument("duplicate face IDs".into()));
                }
                for face_id in &unique {
                    object.mesh.face(*face_id)?;
                }
                for face in &mut object.mesh.faces {
                    if unique.contains(&face.id) {
                        face.material_slot = None;
                    }
                }
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::SetMaterial { name, material } => {
                material.validate()?;
                if !self.materials().contains_key(&name) {
                    return Err(EzeeError::MaterialNotFound(name));
                }
                if name != material.name && self.materials().contains_key(&material.name) {
                    return Err(EzeeError::InvalidArgument(
                        "material name already exists".into(),
                    ));
                }
                let mut object_ids = Vec::new();
                for object in self.contents.objects.values_mut() {
                    if object.material.as_deref() == Some(&name) {
                        object.material = Some(material.name.clone());
                        object_ids.push(object.id);
                    }
                    for slot in &mut object.material_slots {
                        if slot == &name {
                            *slot = material.name.clone();
                            if !object_ids.contains(&object.id) {
                                object_ids.push(object.id);
                            }
                        }
                    }
                }
                self.contents.materials.remove(&name);
                for track in &mut self.contents.material_property_tracks {
                    if track.material == name {
                        track.material = material.name.clone();
                    }
                }
                self.contents
                    .material_property_tracks
                    .sort_by(|a, b| (&a.material, a.property).cmp(&(&b.material, b.property)));
                let name = material.name.clone();
                self.contents.materials.insert(name.clone(), material);
                Ok(CommandResult::MaterialChanged { name, object_ids })
            }
            Command::RemoveMaterial { name, unassign } => {
                if !self.materials().contains_key(&name) {
                    return Err(EzeeError::MaterialNotFound(name));
                }
                let object_ids: Vec<_> = self
                    .objects()
                    .values()
                    .filter(|o| {
                        o.material.as_deref() == Some(&name)
                            || o.material_slots.iter().any(|slot| slot == &name)
                    })
                    .map(|o| o.id)
                    .collect();
                if !unassign && !object_ids.is_empty() {
                    return Err(EzeeError::InvalidArgument(
                        "material is assigned; unassign its users or pass unassign=true".into(),
                    ));
                }
                for id in &object_ids {
                    let object = self.object_mut(*id)?;
                    if object.material.as_deref() == Some(&name) {
                        object.material = None;
                    }
                    if unassign {
                        let removed: BTreeSet<_> = object
                            .material_slots
                            .iter()
                            .enumerate()
                            .filter_map(|(index, slot)| (slot == &name).then_some(index))
                            .collect();
                        object.material_slots.retain(|slot| slot != &name);
                        for face in &mut object.mesh.faces {
                            face.material_slot = match face.material_slot {
                                Some(index) if removed.contains(&(index as usize)) => None,
                                Some(index) => {
                                    let shift = removed
                                        .iter()
                                        .filter(|removed| **removed < index as usize)
                                        .count();
                                    Some(index - shift as u32)
                                }
                                None => None,
                            };
                        }
                    }
                }
                self.contents.materials.remove(&name);
                self.contents
                    .material_property_tracks
                    .retain(|track| track.material != name);
                Ok(CommandResult::MaterialChanged { name, object_ids })
            }
            Command::UnassignMaterial { object_id } => {
                self.object_mut(object_id)?.material = None;
                Ok(CommandResult::Changed {
                    ids: vec![object_id],
                })
            }
            Command::SetRenderSettings { settings } => {
                settings.validate()?;
                self.render_settings = settings;
                Ok(CommandResult::Changed { ids: Vec::new() })
            }
            Command::ApplyLightPreset { preset } => {
                self.render_settings.apply_light_preset(preset)?;
                Ok(CommandResult::Changed { ids: Vec::new() })
            }
            Command::SetFrame { frame } => {
                valid_frame(frame)?;
                if frame < self.animation_settings.frame_start
                    || frame > self.animation_settings.frame_end
                {
                    return Err(EzeeError::InvalidArgument(format!(
                        "frame {frame} is outside the playback range [{}, {}]",
                        self.animation_settings.frame_start, self.animation_settings.frame_end
                    )));
                }
                self.current_frame = frame;
                Ok(CommandResult::Changed { ids: Vec::new() })
            }
            Command::SetAnimationSettings { settings } => {
                settings.validate()?;
                self.animation_settings = settings;
                self.current_frame = self.current_frame.clamp(
                    self.animation_settings.frame_start,
                    self.animation_settings.frame_end,
                );
                Ok(CommandResult::Changed { ids: Vec::new() })
            }
            Command::InsertTransformKeyframe { object_id, frame } => {
                valid_frame(frame)?;
                let transform = self.object(object_id)?.transform.clone();
                let object = self.object_mut(object_id)?;
                upsert_transform_keyframe(
                    &mut object.transform_keyframes,
                    TransformKeyframe {
                        frame,
                        transform,
                        interpolation: Interpolation::Linear,
                    },
                );
                Ok(CommandResult::AnimationChanged {
                    object_id,
                    shape_key_id: None,
                })
            }
            Command::SetTransformKeyframe {
                object_id,
                keyframe,
            } => {
                valid_frame(keyframe.frame)?;
                keyframe.transform.validate()?;
                let object = self.object_mut(object_id)?;
                upsert_transform_keyframe(&mut object.transform_keyframes, keyframe);
                Ok(CommandResult::AnimationChanged {
                    object_id,
                    shape_key_id: None,
                })
            }
            Command::RemoveTransformKeyframe { object_id, frame } => {
                valid_frame(frame)?;
                let object = self.object_mut(object_id)?;
                let before = object.transform_keyframes.len();
                object
                    .transform_keyframes
                    .retain(|keyframe| (keyframe.frame - frame).abs() > 1.0e-5);
                if object.transform_keyframes.len() == before {
                    return Err(EzeeError::InvalidArgument(
                        "transform keyframe was not found at that frame".into(),
                    ));
                }
                Ok(CommandResult::AnimationChanged {
                    object_id,
                    shape_key_id: None,
                })
            }
            Command::SetPropertyKeyframe { target, keyframe } => {
                self.set_property_keyframe(target, keyframe)
            }
            Command::InsertPropertyKeyframe { target, frame } => {
                let value = self.property_value_at(&target, frame)?;
                let interpolation = self
                    .property_tracks()
                    .iter()
                    .find(|track| track.target == target)
                    .and_then(|track| {
                        track
                            .keyframes
                            .iter()
                            .rev()
                            .find(|key| key.frame <= frame)
                            .or_else(|| track.keyframes.first())
                    })
                    .map(|key| key.interpolation)
                    .unwrap_or_else(|| match &target {
                        PropertyTarget::Modifier { property, .. } if property.requires_step() => {
                            Interpolation::Step
                        }
                        _ => Interpolation::Linear,
                    });
                self.set_property_keyframe(
                    target,
                    PropertyKeyframe {
                        frame,
                        value,
                        interpolation,
                    },
                )
            }
            Command::RemovePropertyKeyframe { target, frame } => {
                self.remove_property_keys(target, Some(frame))
            }
            Command::ClearPropertyTrack { target } => self.remove_property_keys(target, None),
            Command::AddShapeKey { object_id, name } => {
                validate_name(&name)?;
                let id = self.allocate_shape_key_id(object_id)?;
                let vertices = self
                    .object(object_id)?
                    .mesh
                    .vertices
                    .iter()
                    .map(|vertex| ShapeKeyVertex {
                        vertex_id: vertex.id,
                        position: vertex.position,
                    })
                    .collect();
                self.object_mut(object_id)?.shape_keys.push(ShapeKey {
                    id,
                    name,
                    vertices,
                    keyframes: Vec::new(),
                    blend_mode: ShapeKeyBlendMode::LegacyOverride,
                    default_weight: 0.0,
                });
                Ok(CommandResult::AnimationChanged {
                    object_id,
                    shape_key_id: Some(id),
                })
            }
            Command::SetShapeKey {
                object_id,
                shape_key,
            } => {
                validate_name(&shape_key.name)?;
                let object = self.object_mut(object_id)?;
                let index = object
                    .shape_keys
                    .iter()
                    .position(|existing| existing.id == shape_key.id)
                    .ok_or(EzeeError::InvalidArgument("shape key was not found".into()))?;
                object.shape_keys[index] = shape_key.clone();
                Ok(CommandResult::AnimationChanged {
                    object_id,
                    shape_key_id: Some(shape_key.id),
                })
            }
            Command::RemoveShapeKey {
                object_id,
                shape_key_id,
            } => {
                let object = self.object_mut(object_id)?;
                let index = object
                    .shape_keys
                    .iter()
                    .position(|shape_key| shape_key.id == shape_key_id)
                    .ok_or(EzeeError::InvalidArgument("shape key was not found".into()))?;
                object.shape_keys.remove(index);
                Ok(CommandResult::AnimationChanged {
                    object_id,
                    shape_key_id: Some(shape_key_id),
                })
            }
            Command::SetShapeKeyVertices {
                object_id,
                shape_key_id,
                vertices,
            } => {
                let object = self.object_mut(object_id)?;
                let shape_key = object
                    .shape_keys
                    .iter_mut()
                    .find(|shape_key| shape_key.id == shape_key_id)
                    .ok_or(EzeeError::InvalidArgument("shape key was not found".into()))?;
                shape_key.vertices = vertices;
                Ok(CommandResult::AnimationChanged {
                    object_id,
                    shape_key_id: Some(shape_key_id),
                })
            }
            Command::TransformShapeKey {
                object_id,
                shape_key_id,
                targets,
                transform,
                space,
                pivot,
            } => {
                let vertices = self.object(object_id)?.transformed_shape_key_vertices(
                    shape_key_id,
                    &targets,
                    &transform,
                    space,
                    pivot,
                    self.current_frame,
                )?;
                let object = self.object_mut(object_id)?;
                let shape = object
                    .shape_keys
                    .iter_mut()
                    .find(|shape| shape.id == shape_key_id)
                    .ok_or_else(|| EzeeError::InvalidArgument("shape key was not found".into()))?;
                shape.vertices = vertices;
                Ok(CommandResult::AnimationChanged {
                    object_id,
                    shape_key_id: Some(shape_key_id),
                })
            }
            Command::SetShapeKeyKeyframe {
                object_id,
                shape_key_id,
                frame,
                weight,
                interpolation,
            } => {
                valid_frame(frame)?;
                let object = self.object_mut(object_id)?;
                let shape_key = object
                    .shape_keys
                    .iter_mut()
                    .find(|shape_key| shape_key.id == shape_key_id)
                    .ok_or(EzeeError::InvalidArgument("shape key was not found".into()))?;
                if !shape_key.blend_mode.valid_weight(weight) {
                    return Err(EzeeError::InvalidArgument(
                        "shape key weight must be finite and in the blend mode range".into(),
                    ));
                }
                upsert_shape_key_keyframe(
                    &mut shape_key.keyframes,
                    ShapeKeyKeyframe {
                        frame,
                        weight,
                        interpolation,
                    },
                );
                Ok(CommandResult::AnimationChanged {
                    object_id,
                    shape_key_id: Some(shape_key_id),
                })
            }
            Command::RemoveShapeKeyKeyframe {
                object_id,
                shape_key_id,
                frame,
            } => {
                valid_frame(frame)?;
                let object = self.object_mut(object_id)?;
                let shape_key = object
                    .shape_keys
                    .iter_mut()
                    .find(|shape_key| shape_key.id == shape_key_id)
                    .ok_or(EzeeError::InvalidArgument("shape key was not found".into()))?;
                let before = shape_key.keyframes.len();
                shape_key
                    .keyframes
                    .retain(|keyframe| (keyframe.frame - frame).abs() > 1.0e-5);
                if shape_key.keyframes.len() == before {
                    return Err(EzeeError::InvalidArgument(
                        "shape key keyframe was not found at that frame".into(),
                    ));
                }
                Ok(CommandResult::AnimationChanged {
                    object_id,
                    shape_key_id: Some(shape_key_id),
                })
            }
            Command::AddAnimationAction { action } => {
                let name = action.name.clone();
                self.add_animation_action(action)?;
                Ok(CommandResult::AnimationLibraryChanged {
                    action: Some(name),
                    clip: None,
                })
            }
            Command::DuplicateAnimationAction { source, name } => {
                self.duplicate_animation_action(&source, name.clone())?;
                Ok(CommandResult::AnimationLibraryChanged {
                    action: Some(name),
                    clip: None,
                })
            }
            Command::AssignAnimationAction { object_id, action } => {
                self.assign_animation_action(object_id, &action)?;
                Ok(CommandResult::AnimationLibraryChanged {
                    action: Some(action),
                    clip: None,
                })
            }
            Command::AddAnimationClip { clip } => {
                let name = clip.name.clone();
                self.add_animation_clip(clip)?;
                Ok(CommandResult::AnimationLibraryChanged {
                    action: None,
                    clip: Some(name),
                })
            }
        }
    }
}

fn validate_name(name: &str) -> Result<()> {
    if name.trim().is_empty() || name.len() > 256 {
        Err(EzeeError::InvalidArgument(
            "name needs 1 to 256 bytes".into(),
        ))
    } else {
        Ok(())
    }
}

fn transaction_id(
    project_id: Uuid,
    revision: u64,
    results: &[CommandResult],
    dry_run: bool,
    origin: &CommandOrigin,
) -> Result<String> {
    let payload = serde_json::to_vec(&(project_id, revision, results, dry_run, origin))?;
    Ok(blake3::hash(&payload).to_hex().to_string())
}

fn changed_object_ids(results: &[CommandResult]) -> Vec<ObjectId> {
    let mut ids = Vec::new();
    for result in results {
        let id = match result {
            CommandResult::AnimationLibraryChanged { .. } => None,
            CommandResult::UvSetChanged { object_id, .. } => Some(*object_id),
            CommandResult::PropertyAnimationChanged {
                target: PropertyTarget::Modifier { object_id, .. },
                ..
            } => Some(*object_id),
            CommandResult::PropertyAnimationChanged {
                target: PropertyTarget::Material { .. },
                ..
            } => None,
            CommandResult::ObjectDetached {
                source_object_id,
                object_id,
                ..
            } => {
                for object_id in [source_object_id, object_id] {
                    if !ids.contains(object_id) {
                        ids.push(*object_id);
                    }
                }
                None
            }
            CommandResult::ObjectsAttached {
                object_id,
                removed_object_ids,
                ..
            } => {
                for object_id in std::iter::once(object_id).chain(removed_object_ids) {
                    if !ids.contains(object_id) {
                        ids.push(*object_id);
                    }
                }
                None
            }
            CommandResult::BooleanUnionApplied {
                target_object_id,
                removed_object_id,
            }
            | CommandResult::BooleanBoxesApplied {
                target_object_id,
                removed_object_id,
                ..
            } => {
                for object_id in [target_object_id, removed_object_id] {
                    if !ids.contains(object_id) {
                        ids.push(*object_id);
                    }
                }
                None
            }
            CommandResult::GeometryChanged { object_id, .. }
            | CommandResult::TransformsFrozen { object_id, .. }
            | CommandResult::TransformsReset { object_id, .. }
            | CommandResult::TransformChannelsFrozen { object_id, .. }
            | CommandResult::TransformChannelsReset { object_id, .. }
            | CommandResult::TopologyChanged { object_id, .. }
            | CommandResult::BevelApplied { object_id, .. }
            | CommandResult::ModifierChanged { object_id, .. }
            | CommandResult::ModifierApplied { object_id, .. }
            | CommandResult::AnimationChanged { object_id, .. } => Some(*object_id),
            CommandResult::MaterialChanged { object_ids, .. } => {
                for object_id in object_ids {
                    if !ids.contains(object_id) {
                        ids.push(*object_id);
                    }
                }
                None
            }
            CommandResult::SceneImported { object_ids } => {
                for object_id in object_ids {
                    if !ids.contains(object_id) {
                        ids.push(*object_id);
                    }
                }
                None
            }
            CommandResult::ObjectCreated { id } => Some(*id),
            CommandResult::Changed { ids: object_ids } => {
                for object_id in object_ids {
                    if !ids.contains(object_id) {
                        ids.push(*object_id);
                    }
                }
                None
            }
            CommandResult::MaterialCreated { .. } => None,
        };
        if let Some(id) = id {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

/// Dissolve changes topology without inventing positions. Validate each sparse
/// target at full strength against the same operation, then retain its authored
/// positions and animation metadata only for surviving stable vertex IDs.
fn dissolve_object(
    object: &mut Object,
    operation: impl Fn(&mut Mesh) -> Result<crate::TopologyChange>,
) -> Result<crate::TopologyChange> {
    let source = object.mesh.clone();
    let mut candidate = source.clone();
    let change = operation(&mut candidate)?;
    for key in &object.shape_keys {
        let positions: BTreeMap<_, _> = key
            .vertices
            .iter()
            .map(|v| (v.vertex_id, v.position))
            .collect();
        let mut target = source.clone();
        for vertex in &mut target.vertices {
            if let Some(position) = positions.get(&vertex.id) {
                vertex.position = *position;
            }
        }
        operation(&mut target).map_err(|error| {
            EzeeError::InvalidArgument(format!(
                "dissolve is incompatible with shape key {} ({}): {error}",
                key.id.0, key.name
            ))
        })?;
        if target.faces != candidate.faces
            || target.vertices.iter().map(|v| v.id).collect::<Vec<_>>()
                != candidate.vertices.iter().map(|v| v.id).collect::<Vec<_>>()
        {
            return Err(EzeeError::InvalidArgument(format!(
                "dissolve changes triangulation in shape key {}; remove the key or choose a compatible planar region", key.id.0
            )));
        }
    }
    let retained: BTreeSet<_> = candidate.vertices.iter().map(|vertex| vertex.id).collect();
    for key in &mut object.shape_keys {
        key.vertices
            .retain(|vertex| retained.contains(&vertex.vertex_id));
    }
    object.mesh = candidate;
    Ok(change)
}

fn ensure_topology_editable(object: &Object) -> Result<()> {
    if object.shape_keys.is_empty() {
        Ok(())
    } else {
        Err(EzeeError::InvalidArgument(
            "topology edits require removing shape keys first; target vertex IDs must remain stable".into(),
        ))
    }
}

/// Build the stable topology report for a destructive mesh replacement.
///
/// Mirror preserves source component IDs where possible and allocates fresh
/// IDs for reflected/clipped components. The report intentionally describes
/// only observable ID changes; callers can still inspect the resulting mesh
/// for exact geometric lineage.
fn mirror_topology_change(source: &Mesh, result: &Mesh) -> Result<crate::TopologyChange> {
    let source_vertices: BTreeSet<_> = source.vertices.iter().map(|vertex| vertex.id).collect();
    let result_vertices: BTreeSet<_> = result.vertices.iter().map(|vertex| vertex.id).collect();
    let source_faces: BTreeSet<_> = source.faces.iter().map(|face| face.id).collect();
    let result_faces: BTreeSet<_> = result.faces.iter().map(|face| face.id).collect();
    let source_edges: BTreeSet<_> = source
        .edges()?
        .into_iter()
        .map(|entry| entry.edge)
        .collect();
    let result_edges: BTreeSet<_> = result
        .edges()?
        .into_iter()
        .map(|entry| entry.edge)
        .collect();
    let mut change = crate::TopologyChange {
        created_vertices: result_vertices
            .difference(&source_vertices)
            .copied()
            .collect(),
        removed_vertices: source_vertices
            .difference(&result_vertices)
            .copied()
            .collect(),
        removed_edges: source_edges.difference(&result_edges).copied().collect(),
        created_faces: result_faces.difference(&source_faces).copied().collect(),
        removed_faces: source_faces.difference(&result_faces).copied().collect(),
        selected_faces: result.faces.iter().map(|face| face.id).collect(),
        selected_vertices: result
            .vertices
            .iter()
            .filter(|vertex| !source_vertices.contains(&vertex.id))
            .map(|vertex| vertex.id)
            .collect(),
        ..crate::TopologyChange::default()
    };
    for id in source_faces.intersection(&result_faces) {
        change.face_remap.insert(*id, vec![*id]);
    }
    Ok(change)
}

fn upsert_transform_keyframe(keyframes: &mut Vec<TransformKeyframe>, keyframe: TransformKeyframe) {
    if let Some(existing) = keyframes
        .iter_mut()
        .find(|existing| (existing.frame - keyframe.frame).abs() <= 1.0e-5)
    {
        *existing = keyframe;
    } else {
        keyframes.push(keyframe);
    }
    keyframes.sort_by(|a, b| a.frame.total_cmp(&b.frame));
}

fn upsert_shape_key_keyframe(keyframes: &mut Vec<ShapeKeyKeyframe>, keyframe: ShapeKeyKeyframe) {
    if let Some(existing) = keyframes
        .iter_mut()
        .find(|existing| (existing.frame - keyframe.frame).abs() <= 1.0e-5)
    {
        *existing = keyframe;
    } else {
        keyframes.push(keyframe);
    }
    keyframes.sort_by(|a, b| a.frame.total_cmp(&b.frame));
}

#[cfg(test)]
mod general_boolean_preview_tests {
    use super::*;

    fn scene_with_two_cubes() -> Scene {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Boolean preview target".into(),
                size: 2.0,
            })
            .unwrap();
        scene
            .execute(Command::CreateCube {
                name: "Boolean preview operand".into(),
                size: 1.0,
            })
            .unwrap();
        scene
    }

    #[test]
    fn preview_is_read_only_and_binds_both_dependency_branches() {
        let scene = scene_with_two_cubes();
        let before = scene.digest().unwrap();
        let preview = scene
            .general_boolean_preview(
                ObjectId(1),
                ObjectId(2),
                GeneralBooleanResultOperation::Difference,
                GeneralBooleanResultLimits::default(),
                EvaluationTarget::Viewport,
                0.0,
            )
            .unwrap();
        assert_eq!(preview.target_object_id, ObjectId(1));
        assert_eq!(preview.operand_object_id, ObjectId(2));
        assert_eq!(preview.dependency_edges, vec![(ObjectId(1), ObjectId(2))]);
        assert!(!preview.target_dependency_key.is_empty());
        assert!(!preview.operand_dependency_key.is_empty());
        assert!(!preview.dependency_key.is_empty());
        assert_eq!(
            preview
                .dependencies
                .iter()
                .map(|dependency| dependency.object_id)
                .collect::<Vec<_>>(),
            vec![ObjectId(1), ObjectId(2)]
        );
        assert_eq!(
            preview.dependencies[0].evaluation_key,
            preview.target_dependency_key
        );
        assert_eq!(
            preview.dependencies[1].evaluation_key,
            preview.operand_dependency_key
        );
        assert!(preview.result.complete);
        assert!(!preview.result.output_geometry_qualified);
        assert_eq!(scene.digest().unwrap(), before);
    }

    #[test]
    fn preview_dependency_key_changes_after_operand_stack_edit() {
        let mut scene = scene_with_two_cubes();
        let first = scene
            .general_boolean_preview(
                ObjectId(1),
                ObjectId(2),
                GeneralBooleanResultOperation::Intersection,
                GeneralBooleanResultLimits::default(),
                EvaluationTarget::Viewport,
                0.0,
            )
            .unwrap();
        scene
            .execute(Command::AddArray {
                object_id: ObjectId(2),
                name: "Dependency-only array".into(),
                count: 1,
                offset: [0.0, 0.0, 0.0],
                object_offset: Transform::default(),
            })
            .unwrap();
        let second = scene
            .general_boolean_preview(
                ObjectId(1),
                ObjectId(2),
                GeneralBooleanResultOperation::Intersection,
                GeneralBooleanResultLimits::default(),
                EvaluationTarget::Viewport,
                0.0,
            )
            .unwrap();
        assert_ne!(first.operand_dependency_key, second.operand_dependency_key);
        assert_ne!(first.dependency_key, second.dependency_key);
    }

    #[test]
    fn repeated_preview_reuses_session_cache_without_changing_scene_state() {
        let scene = scene_with_two_cubes();
        let before_digest = scene.digest().unwrap();
        let first = scene
            .general_boolean_preview(
                ObjectId(1),
                ObjectId(2),
                GeneralBooleanResultOperation::Intersection,
                GeneralBooleanResultLimits::default(),
                EvaluationTarget::Viewport,
                0.0,
            )
            .unwrap();
        let after_first = scene.general_boolean_preview_cache_stats();
        let second = scene
            .general_boolean_preview(
                ObjectId(1),
                ObjectId(2),
                GeneralBooleanResultOperation::Intersection,
                GeneralBooleanResultLimits::default(),
                EvaluationTarget::Viewport,
                0.0,
            )
            .unwrap();
        let after_second = scene.general_boolean_preview_cache_stats();

        assert_eq!(first, second);
        assert_eq!(after_first.entries, 1);
        assert_eq!(after_first.misses, 1);
        assert_eq!(after_second.entries, 1);
        assert_eq!(after_second.misses, after_first.misses);
        assert_eq!(after_second.hits, after_first.hits + 1);
        assert_eq!(scene.digest().unwrap(), before_digest);
    }

    #[test]
    fn preview_cache_key_includes_result_limits_and_invalidates_after_edit() {
        let mut scene = scene_with_two_cubes();
        let default_limits = GeneralBooleanResultLimits::default();
        let default_preview = scene
            .general_boolean_preview(
                ObjectId(1),
                ObjectId(2),
                GeneralBooleanResultOperation::Difference,
                default_limits,
                EvaluationTarget::Viewport,
                0.0,
            )
            .unwrap();
        let after_default = scene.general_boolean_preview_cache_stats();

        let mut constrained_limits = default_limits;
        constrained_limits.max_output_vertices = 128;
        let constrained = scene
            .general_boolean_preview(
                ObjectId(1),
                ObjectId(2),
                GeneralBooleanResultOperation::Difference,
                constrained_limits,
                EvaluationTarget::Viewport,
                0.0,
            )
            .unwrap();
        let after_limits = scene.general_boolean_preview_cache_stats();
        assert_ne!(constrained.dependency_key, default_preview.dependency_key);
        assert_eq!(after_limits.entries, after_default.entries + 1);
        assert_eq!(after_limits.misses, after_default.misses + 1);

        scene
            .execute(Command::AddArray {
                object_id: ObjectId(2),
                name: "Cache invalidation array".into(),
                count: 1,
                offset: [0.0, 0.0, 0.0],
                object_offset: Transform::default(),
            })
            .unwrap();
        scene
            .general_boolean_preview(
                ObjectId(1),
                ObjectId(2),
                GeneralBooleanResultOperation::Difference,
                default_limits,
                EvaluationTarget::Viewport,
                0.0,
            )
            .unwrap();
        let after_edit = scene.general_boolean_preview_cache_stats();
        assert_eq!(after_edit.misses, after_limits.misses + 1);
    }

    #[test]
    fn preview_key_tracks_frame_and_transform_animation_without_stale_branches() {
        let mut scene = scene_with_two_cubes();
        let frame_zero = scene
            .general_boolean_preview(
                ObjectId(1),
                ObjectId(2),
                GeneralBooleanResultOperation::Difference,
                GeneralBooleanResultLimits::default(),
                EvaluationTarget::Viewport,
                0.0,
            )
            .unwrap();

        scene
            .execute(Command::SetTransformKeyframe {
                object_id: ObjectId(2),
                keyframe: TransformKeyframe {
                    frame: 10.0,
                    transform: Transform {
                        translation: [0.25, 0.0, 0.0],
                        ..Transform::default()
                    },
                    interpolation: Interpolation::Linear,
                },
            })
            .unwrap();
        let frame_ten = scene
            .general_boolean_preview(
                ObjectId(1),
                ObjectId(2),
                GeneralBooleanResultOperation::Difference,
                GeneralBooleanResultLimits::default(),
                EvaluationTarget::Viewport,
                10.0,
            )
            .unwrap();

        assert_eq!(frame_zero.dependency_edges, frame_ten.dependency_edges);
        assert_ne!(
            frame_zero.target_dependency_key,
            frame_ten.target_dependency_key
        );
        assert_ne!(
            frame_zero.operand_dependency_key,
            frame_ten.operand_dependency_key
        );
        assert_ne!(frame_zero.dependency_key, frame_ten.dependency_key);
        assert_eq!(
            frame_ten.dependencies[1].transform.translation,
            [0.25, 0.0, 0.0]
        );

        let mut changed_base_transform = scene.clone();
        changed_base_transform
            .object_mut(ObjectId(1))
            .unwrap()
            .transform
            .translation = [4.0, 0.0, 0.0];
        let moved_target = changed_base_transform
            .general_boolean_preview(
                ObjectId(1),
                ObjectId(2),
                GeneralBooleanResultOperation::Difference,
                GeneralBooleanResultLimits::default(),
                EvaluationTarget::Viewport,
                10.0,
            )
            .unwrap();
        assert_eq!(
            moved_target.target_dependency_key,
            frame_ten.target_dependency_key
        );
        assert_ne!(moved_target.dependency_key, frame_ten.dependency_key);
        assert_eq!(
            moved_target.dependencies[0].transform.translation,
            [4.0, 0.0, 0.0]
        );
    }

    #[test]
    fn dependency_graph_is_canonical_and_rejects_direct_and_indirect_cycles() {
        let mut scene = scene_with_two_cubes();
        scene
            .execute(Command::CreateCube {
                name: "Boolean preview third dependency".into(),
                size: 0.5,
            })
            .unwrap();

        let canonical = scene
            .validate_general_boolean_dependency_graph(&[
                (ObjectId(2), ObjectId(3)),
                (ObjectId(1), ObjectId(2)),
                (ObjectId(1), ObjectId(2)),
            ])
            .unwrap();
        assert_eq!(
            canonical,
            vec![(ObjectId(1), ObjectId(2)), (ObjectId(2), ObjectId(3))]
        );

        let direct = scene
            .validate_general_boolean_dependency_graph(&[(ObjectId(1), ObjectId(1))])
            .unwrap_err();
        assert!(direct.to_string().contains("cycle"));

        let indirect = scene
            .validate_general_boolean_dependency_graph(&[
                (ObjectId(1), ObjectId(2)),
                (ObjectId(2), ObjectId(3)),
                (ObjectId(3), ObjectId(1)),
            ])
            .unwrap_err();
        assert!(indirect.to_string().contains("1 -> 2 -> 3 -> 1"));

        assert!(scene
            .validate_general_boolean_dependency_graph(&[(ObjectId(1), ObjectId(99))])
            .is_err());
    }

    #[test]
    fn dependency_graph_transitive_closure_is_canonical_and_deterministic() {
        let mut scene = scene_with_two_cubes();
        scene
            .execute(Command::CreateCube {
                name: "Boolean preview transitive dependency".into(),
                size: 0.5,
            })
            .unwrap();
        scene
            .execute(Command::CreateCube {
                name: "Boolean preview fourth dependency".into(),
                size: 0.25,
            })
            .unwrap();

        let shuffled = scene
            .canonical_general_boolean_dependency_closure(&[
                (ObjectId(2), ObjectId(3)),
                (ObjectId(1), ObjectId(2)),
                (ObjectId(1), ObjectId(2)),
                (ObjectId(3), ObjectId(4)),
            ])
            .unwrap();
        let reordered = scene
            .canonical_general_boolean_dependency_closure(&[
                (ObjectId(3), ObjectId(4)),
                (ObjectId(1), ObjectId(2)),
                (ObjectId(2), ObjectId(3)),
            ])
            .unwrap();
        let expected = vec![
            (ObjectId(1), ObjectId(2)),
            (ObjectId(1), ObjectId(3)),
            (ObjectId(1), ObjectId(4)),
            (ObjectId(2), ObjectId(3)),
            (ObjectId(2), ObjectId(4)),
            (ObjectId(3), ObjectId(4)),
        ];
        assert_eq!(shuffled, expected);
        assert_eq!(reordered, expected);
    }

    #[test]
    fn preview_transforms_operand_into_target_space_without_changing_geometry() {
        let mut scene = scene_with_two_cubes();
        let identity = scene
            .general_boolean_preview(
                ObjectId(1),
                ObjectId(2),
                GeneralBooleanResultOperation::Difference,
                GeneralBooleanResultLimits::default(),
                EvaluationTarget::Viewport,
                0.0,
            )
            .unwrap();
        let transform = Transform {
            translation: [4.0, -2.0, 1.0],
            rotation_degrees: [15.0, 25.0, 35.0],
            scale: [1.25, 0.75, 2.0],
        };
        scene.object_mut(ObjectId(1)).unwrap().transform = transform.clone();
        scene.object_mut(ObjectId(2)).unwrap().transform = transform;
        let transformed = scene
            .general_boolean_preview(
                ObjectId(1),
                ObjectId(2),
                GeneralBooleanResultOperation::Difference,
                GeneralBooleanResultLimits::default(),
                EvaluationTarget::Viewport,
                0.0,
            )
            .unwrap();
        assert_eq!(
            identity.result.vertices.len(),
            transformed.result.vertices.len()
        );
        assert_eq!(identity.result.triangles, transformed.result.triangles);
        assert_eq!(
            identity.result.shells.len(),
            transformed.result.shells.len()
        );
        for (identity_shell, transformed_shell) in identity
            .result
            .shells
            .iter()
            .zip(&transformed.result.shells)
        {
            assert_eq!(identity_shell.shell_index, transformed_shell.shell_index);
            assert_eq!(
                identity_shell.triangle_indices,
                transformed_shell.triangle_indices
            );
            assert!(
                (identity_shell.signed_volume - transformed_shell.signed_volume).abs() <= 1.0e-7
            );
            assert!(
                (identity_shell.volume_error_bound - transformed_shell.volume_error_bound).abs()
                    <= 1.0e-18
            );
            assert_eq!(
                identity_shell.containment_depth,
                transformed_shell.containment_depth
            );
            assert_eq!(identity_shell.parent_shell, transformed_shell.parent_shell);
            assert_eq!(identity_shell.outward, transformed_shell.outward);
        }
        for (identity_vertex, transformed_vertex) in identity
            .result
            .vertices
            .iter()
            .zip(&transformed.result.vertices)
        {
            assert_eq!(identity_vertex.kind, transformed_vertex.kind);
            for (identity_coordinate, transformed_coordinate) in identity_vertex
                .point
                .into_iter()
                .zip(transformed_vertex.point)
            {
                assert!((identity_coordinate - transformed_coordinate).abs() <= 1.0e-6);
            }
        }
        assert!((identity.result.signed_volume - transformed.result.signed_volume).abs() <= 1.0e-7);
        assert_eq!(identity.result.complete, transformed.result.complete);
        assert_eq!(
            identity.result.output_geometry_qualified,
            transformed.result.output_geometry_qualified
        );
        assert_ne!(identity.dependency_key, transformed.dependency_key);
    }

    #[test]
    fn preview_rejects_zero_and_negative_scene_scales_before_geometry_work() {
        for scale in [[0.0, 1.0, 1.0], [-1.0, 1.0, 1.0]] {
            let mut scene = scene_with_two_cubes();
            scene.object_mut(ObjectId(2)).unwrap().transform.scale = scale;
            let error = scene
                .general_boolean_preview(
                    ObjectId(1),
                    ObjectId(2),
                    GeneralBooleanResultOperation::Union,
                    GeneralBooleanResultLimits::default(),
                    EvaluationTarget::Viewport,
                    0.0,
                )
                .unwrap_err();
            assert!(error.to_string().contains("scale must be positive"));
        }
    }

    #[test]
    fn preview_rejects_same_object_before_evaluation() {
        let scene = scene_with_two_cubes();
        let error = scene
            .general_boolean_preview(
                ObjectId(1),
                ObjectId(1),
                GeneralBooleanResultOperation::Union,
                GeneralBooleanResultLimits::default(),
                EvaluationTarget::Viewport,
                0.0,
            )
            .unwrap_err();
        assert!(error.to_string().contains("distinct target and operand"));
    }

    #[test]
    fn modifier_boundary_is_diagnostic_only_and_read_only() {
        let scene = scene_with_two_cubes();
        let before_digest = scene.digest().unwrap();
        let before_state_digest = scene.state_digest().unwrap();
        let evaluation = scene
            .evaluate_general_boolean_modifier(GeneralBooleanModifierRequest {
                target_object_id: ObjectId(1),
                operand_object_id: ObjectId(2),
                operation: GeneralBooleanResultOperation::Difference,
                limits: GeneralBooleanResultLimits::default(),
                target: EvaluationTarget::Viewport,
                frame: 0.0,
            })
            .unwrap();

        assert!(evaluation.preview.result.complete);
        assert!(evaluation.gate_status.diagnostic_only);
        assert!(!evaluation.gate_status.propagated_error_certified);
        assert!(!evaluation.gate_status.output_geometry_qualified);
        assert!(!evaluation.gate_status.scene_dependency_graph_qualified);
        assert!(!evaluation.gate_status.transactional_apply);
        let error = evaluation.require_publishable().unwrap_err();
        let message = error.to_string();
        assert!(message.contains("diagnostic-only"));
        assert!(message.contains("transactional_apply"));
        assert_eq!(scene.digest().unwrap(), before_digest);
        assert_eq!(scene.state_digest().unwrap(), before_state_digest);
    }

    #[test]
    fn modifier_boundary_reuses_preview_guards_without_mutating_scene() {
        let scene = scene_with_two_cubes();
        let error = scene
            .evaluate_general_boolean_modifier(GeneralBooleanModifierRequest {
                target_object_id: ObjectId(1),
                operand_object_id: ObjectId(1),
                operation: GeneralBooleanResultOperation::Union,
                limits: GeneralBooleanResultLimits::default(),
                target: EvaluationTarget::Render,
                frame: 12.0,
            })
            .unwrap_err();
        assert!(error.to_string().contains("distinct target and operand"));
    }

    #[test]
    fn apply_preflight_captures_guards_and_never_authorizes_publication() {
        let scene = scene_with_two_cubes();
        let digest = scene.digest().unwrap();
        let state_digest = scene.state_digest().unwrap();
        let preflight = scene
            .general_boolean_apply_preflight(GeneralBooleanModifierRequest {
                target_object_id: ObjectId(1),
                operand_object_id: ObjectId(2),
                operation: GeneralBooleanResultOperation::Difference,
                limits: GeneralBooleanResultLimits::default(),
                target: EvaluationTarget::Viewport,
                frame: 0.0,
            })
            .unwrap();
        assert_eq!(preflight.expected_revision, scene.revision);
        assert_eq!(preflight.content_digest, digest);
        assert_eq!(preflight.state_digest, state_digest);
        assert!(preflight.guards_valid);
        assert!(!preflight.can_apply);
        let error = preflight.validate(&scene).unwrap_err();
        assert!(error.to_string().contains("diagnostic-only"));
        assert_eq!(scene.digest().unwrap(), digest);
        assert_eq!(scene.state_digest().unwrap(), state_digest);
    }

    #[test]
    fn apply_preflight_rejects_revision_source_and_allocator_changes() {
        let request = GeneralBooleanModifierRequest {
            target_object_id: ObjectId(1),
            operand_object_id: ObjectId(2),
            operation: GeneralBooleanResultOperation::Difference,
            limits: GeneralBooleanResultLimits::default(),
            target: EvaluationTarget::Viewport,
            frame: 0.0,
        };

        let mut revision_scene = scene_with_two_cubes();
        let revision_preflight = revision_scene
            .general_boolean_apply_preflight(request.clone())
            .unwrap();
        revision_scene
            .execute(Command::AddArray {
                object_id: ObjectId(2),
                name: "Apply preflight revision change".into(),
                count: 1,
                offset: [0.0, 0.0, 0.0],
                object_offset: Transform::default(),
            })
            .unwrap();
        let error = revision_preflight.validate(&revision_scene).unwrap_err();
        assert!(error.to_string().contains("revision conflict"));

        let mut source_scene = scene_with_two_cubes();
        let mut source_preflight = source_scene
            .general_boolean_apply_preflight(request.clone())
            .unwrap();
        source_scene.object_mut(ObjectId(1)).unwrap().mesh.vertices[0].position[0] += 0.25;
        source_preflight.content_digest = source_scene.digest().unwrap();
        source_preflight.state_digest = source_scene.state_digest().unwrap();
        let error = source_preflight.validate(&source_scene).unwrap_err();
        assert!(error.to_string().contains("source mesh changed"));

        let mut allocator_scene = scene_with_two_cubes();
        let mut allocator_preflight = allocator_scene
            .general_boolean_apply_preflight(request)
            .unwrap();
        *allocator_scene
            .component_watermarks
            .get_mut(&ObjectId(2))
            .expect("created object has a component watermark") += 1;
        allocator_preflight.content_digest = allocator_scene.digest().unwrap();
        allocator_preflight.state_digest = allocator_scene.state_digest().unwrap();
        allocator_preflight.source_digests = allocator_scene
            .general_boolean_source_digests(ObjectId(1), ObjectId(2))
            .unwrap();
        let error = allocator_preflight.validate(&allocator_scene).unwrap_err();
        assert!(error.to_string().contains("allocator watermark changed"));
    }
}
