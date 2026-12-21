//! Explicit object-local Simple Deform modifier.
use super::{EzeeError, Mesh, Result};
use glam::{DMat3, DVec3, Vec3};
use serde::{Deserialize, Serialize};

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
pub enum SimpleDeformMode {
    #[default]
    Bend,
    Twist,
    Taper,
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
pub enum SimpleDeformAxis {
    X,
    Y,
    #[default]
    Z,
}

fn default_simple_deform_angle() -> f32 {
    45.0
}
fn default_simple_deform_length() -> f32 {
    2.0
}
fn default_true() -> bool {
    true
}

fn is_zero_f32(value: &f32) -> bool {
    *value == 0.0
}

/// A bounded, analytic deformation in an authored local axis frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SimpleDeformModifier {
    pub id: super::ModifierId,
    pub name: String,
    #[serde(default)]
    pub mode: SimpleDeformMode,
    #[serde(default)]
    pub axis: SimpleDeformAxis,
    #[serde(default = "default_simple_deform_angle")]
    #[schemars(range(min = -3600.0, max = 3600.0))]
    pub angle_degrees: f32,
    #[serde(default)]
    #[schemars(range(min = -1000.0, max = 1000.0))]
    pub factor: f32,
    #[serde(default = "default_simple_deform_length")]
    #[schemars(range(min = 0.000001, max = 1000000.0))]
    pub length: f32,
    #[serde(default)]
    pub origin: [f32; 3],
    /// Optional authored local axial interval.  The values are measured from
    /// `origin` along the selected deformation axis.  Omitting the field is
    /// deliberately distinct from an explicit interval so legacy scene bytes
    /// and digests retain their exact representation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<[f32; 2]>,
    /// Width of the smooth entry/exit ramps, in authored local axial meters.
    /// Zero gives hard activation boundaries when limits are present.
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    #[schemars(range(min = 0.0))]
    pub falloff: f32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub show_viewport: bool,
    #[serde(default = "default_true")]
    pub show_render: bool,
}

impl SimpleDeformModifier {
    pub(crate) fn validate(&self) -> Result<()> {
        super::validate_name(&self.name)?;
        if self.id.0 == 0 {
            return Err(EzeeError::InvalidArgument(
                "modifier ID must be positive".into(),
            ));
        }
        if !self.angle_degrees.is_finite() || !(-3600.0..=3600.0).contains(&self.angle_degrees) {
            return Err(EzeeError::InvalidArgument(
                "simple deform angle_degrees must be finite and in [-3600,3600]".into(),
            ));
        }
        if !self.factor.is_finite() || !(-1000.0..=1000.0).contains(&self.factor) {
            return Err(EzeeError::InvalidArgument(
                "simple deform factor must be finite and in [-1000,1000]".into(),
            ));
        }
        if !self.length.is_finite() || !(1.0e-6..=1.0e6).contains(&self.length) {
            return Err(EzeeError::InvalidArgument(
                "simple deform length must be finite and in [0.000001,1000000]".into(),
            ));
        }
        if self
            .origin
            .iter()
            .any(|value| !value.is_finite() || value.abs() > 1.0e8)
        {
            return Err(EzeeError::InvalidArgument(
                "simple deform origin must be finite with absolute components <=100000000".into(),
            ));
        }
        if !self.falloff.is_finite() || self.falloff < 0.0 {
            return Err(EzeeError::InvalidArgument(
                "simple deform falloff must be finite and non-negative".into(),
            ));
        }
        if let Some([lo, hi]) = self.limits {
            if !lo.is_finite() || !hi.is_finite() || lo >= hi {
                return Err(EzeeError::InvalidArgument(
                    "simple deform limits must be finite with lower < upper".into(),
                ));
            }
            if f64::from(self.falloff) > (f64::from(hi) - f64::from(lo)) * 0.5 {
                return Err(EzeeError::InvalidArgument(
                    "simple deform falloff must be no greater than half the limits span".into(),
                ));
            }
        } else if self.falloff != 0.0 {
            return Err(EzeeError::InvalidArgument(
                "simple deform falloff requires explicit limits".into(),
            ));
        }
        Ok(())
    }

    /// Apply the deformation and its Jacobian to source vertices and authored
    /// corner normals. The mesh topology, UVs, IDs, and material slots remain
    /// unchanged. A zero amount returns before touching any data.
    pub(crate) fn evaluate(&self, mesh: &mut Mesh) -> Result<()> {
        self.validate()?;
        if (matches!(self.mode, SimpleDeformMode::Bend | SimpleDeformMode::Twist)
            && self.angle_degrees == 0.0)
            || (self.mode == SimpleDeformMode::Taper && self.factor == 0.0)
        {
            return Ok(());
        }
        let k = f64::from(self.angle_degrees).to_radians() / f64::from(self.length);
        let q = f64::from(self.factor) / f64::from(self.length);
        let origin = Vec3::from(self.origin).as_dvec3();
        let axis = self.axis;
        let mut transformed = Vec::with_capacity(mesh.vertices.len());
        for vertex in &mesh.vertices {
            let point = Vec3::from(vertex.position).as_dvec3() - origin;
            let (mapped, jacobian) = self.map_point(to_frame(point, axis), k, q)?;
            let result = (from_frame(mapped, axis) + origin).as_vec3();
            if !result.is_finite() || !jacobian.is_finite() {
                return Err(EzeeError::InvalidArgument(
                    "simple deform produced a non-finite vertex".into(),
                ));
            }
            transformed.push((result, jacobian));
        }
        // Validate all Jacobians before mutating the mesh, preserving atomic
        // evaluation when a taper crosses its singular radial section or a
        // bend folds a local tangent into a zero determinant.
        for (_, jacobian) in &transformed {
            let determinant = jacobian.determinant();
            if !determinant.is_finite() || determinant <= 0.0 {
                return Err(EzeeError::InvalidArgument(
                    "simple deform produced a singular or inverted local Jacobian".into(),
                ));
            }
        }
        // Recompute authored corner normals with the Jacobian at each corner's
        // source vertex. A face's corner order directly references vertex IDs.
        let mut jacobians = std::collections::BTreeMap::new();
        for (vertex, (_, jacobian)) in mesh.vertices.iter().zip(&transformed) {
            jacobians.insert(vertex.id, *jacobian);
        }
        let mut corner_normals = mesh.corner_normals.clone();
        for (face_id, normals) in &mut corner_normals {
            let face = mesh.face(*face_id)?;
            for (normal, vertex_id) in normals.iter_mut().zip(&face.vertices) {
                let jacobian = jacobians.get(vertex_id).ok_or_else(|| {
                    EzeeError::InvalidArgument(
                        "simple deform corner normal references a missing vertex".into(),
                    )
                })?;
                let frame_normal = to_frame(Vec3::from(*normal).as_dvec3(), axis);
                let transformed_normal = jacobian
                    .inverse()
                    .transpose()
                    .mul_vec3(frame_normal)
                    .normalize_or_zero();
                if !transformed_normal.is_finite() || transformed_normal.length_squared() < 1.0e-10
                {
                    return Err(EzeeError::InvalidArgument(
                        "simple deform produced an invalid corner normal".into(),
                    ));
                }
                *normal = from_frame(transformed_normal, axis)
                    .as_vec3()
                    .normalize()
                    .to_array();
            }
        }
        if self.limits.is_some() {
            // Degenerate or unrepresentable output must also fail before any
            // authored point/normal is published, not just before J inversion.
            let mut candidate = mesh.clone();
            for (vertex, (position, _)) in candidate.vertices.iter_mut().zip(&transformed) {
                vertex.position = position.to_array();
            }
            candidate.corner_normals = corner_normals;
            candidate.validate_renderable()?;
            *mesh = candidate;
        } else {
            for (vertex, (position, _)) in mesh.vertices.iter_mut().zip(&transformed) {
                vertex.position = position.to_array();
            }
            mesh.corner_normals = corner_normals;
            mesh.validate_renderable()?;
        }
        Ok(())
    }

    fn map_bounded_point(&self, point: DVec3, k: f64, q: f64) -> Result<(DVec3, DMat3)> {
        let DVec3 { x: u, y: v, z: w } = point;
        let [lo, _] = self.limits.expect("bounded map requires limits");
        if w <= f64::from(lo) {
            return Ok((point, DMat3::IDENTITY));
        }
        let (t, activation) = self.deformation_parameter(w)?;
        match self.mode {
            SimpleDeformMode::Twist => {
                let theta = k * t;
                let (s, c) = theta.sin_cos();
                let u2 = c * u - s * v;
                let v2 = s * u + c * v;
                let du = -k * activation * (s * u + c * v);
                let dv = k * activation * (c * u - s * v);
                Ok((
                    DVec3::new(u2, v2, w),
                    DMat3::from_cols_array(&[c, s, 0.0, -s, c, 0.0, du, dv, 1.0]),
                ))
            }
            SimpleDeformMode::Taper => {
                let scale = 1.0 + q * t;
                if !scale.is_finite() || scale <= 1.0e-6 {
                    return Err(EzeeError::InvalidArgument(
                        "simple deform taper crosses a singular or inverted radial section".into(),
                    ));
                }
                Ok((
                    DVec3::new(u * scale, v * scale, w),
                    DMat3::from_cols_array(&[
                        scale,
                        0.0,
                        0.0,
                        0.0,
                        scale,
                        0.0,
                        q * activation * u,
                        q * activation * v,
                        1.0,
                    ]),
                ))
            }
            SimpleDeformMode::Bend => {
                let theta = k * t;
                let (s, c) = theta.sin_cos();
                let residual = w - f64::from(lo) - t;
                let determinant = 1.0 - k * u * activation;
                if !determinant.is_finite() || determinant <= 1.0e-6 {
                    return Err(EzeeError::InvalidArgument(
                        "simple deform bend reaches a singular or inverted local Jacobian".into(),
                    ));
                }
                let (a, b) = bend_terms(k, t);
                let u2 = c * u + a + residual * s;
                let w2 = b - u * s + residual * c;
                let tangent_u = s;
                let tangent_w = c;
                let normal_u = c;
                let normal_w = -s;
                let du_dw = determinant * tangent_u + k * residual * activation * normal_u;
                let dw_dw = determinant * tangent_w + k * residual * activation * normal_w;
                Ok((
                    DVec3::new(u2, v, w2 + f64::from(lo)),
                    DMat3::from_cols_array(&[c, 0.0, -s, 0.0, 1.0, 0.0, du_dw, 0.0, dw_dw]),
                ))
            }
        }
    }

    fn map_point(&self, point: DVec3, k: f64, q: f64) -> Result<(DVec3, DMat3)> {
        if self.limits.is_some() {
            return self.map_bounded_point(point, k, q);
        }
        // Keep the unbounded calculations, their ordering and zero behavior
        // exactly as authored before limits were added.
        let DVec3 { x: u, y: v, z: w } = point;
        match self.mode {
            SimpleDeformMode::Twist => {
                let theta = k * w;
                let (s, c) = theta.sin_cos();
                let u2 = c * u - s * v;
                let v2 = s * u + c * v;
                let du = -k * (s * u + c * v);
                let dv = k * (c * u - s * v);
                Ok((
                    DVec3::new(u2, v2, w),
                    DMat3::from_cols_array(&[c, s, 0.0, -s, c, 0.0, du, dv, 1.0]),
                ))
            }
            SimpleDeformMode::Taper => {
                let scale = 1.0 + q * w;
                if !scale.is_finite() || scale <= 1.0e-6 {
                    return Err(EzeeError::InvalidArgument(
                        "simple deform taper crosses a singular or inverted radial section".into(),
                    ));
                }
                Ok((
                    DVec3::new(u * scale, v * scale, w),
                    DMat3::from_cols_array(&[scale, 0.0, 0.0, 0.0, scale, 0.0, q * u, q * v, 1.0]),
                ))
            }
            SimpleDeformMode::Bend => {
                let theta = k * w;
                let (s, c) = theta.sin_cos();
                let determinant = 1.0 - k * u;
                if !determinant.is_finite() || determinant <= 1.0e-6 {
                    return Err(EzeeError::InvalidArgument(
                        "simple deform bend reaches a singular or inverted local Jacobian".into(),
                    ));
                }
                let (a, b) = bend_terms(k, w);
                let u2 = c * u + a;
                let w2 = b - u * s;
                let du_dw = determinant * s;
                let dw_dw = determinant * c;
                Ok((
                    DVec3::new(u2, v, w2),
                    DMat3::from_cols_array(&[c, 0.0, -s, 0.0, 1.0, 0.0, du_dw, 0.0, dw_dw]),
                ))
            }
        }
    }

    /// Return the integrated activation distance and its local derivative.
    /// The derivative is one in the interval interior, zero outside it, and
    /// follows a cubic smoothstep at each edge.  Integrating the ramps keeps
    /// the deformation C1 continuous while preserving a rigid tail above the
    /// upper limit.
    fn deformation_parameter(&self, w: f64) -> Result<(f64, f64)> {
        let Some([lo32, hi32]) = self.limits else {
            return Ok((w, 1.0));
        };
        let lo = f64::from(lo32);
        let hi = f64::from(hi32);
        let falloff = f64::from(self.falloff);
        if w <= lo {
            return Ok((0.0, 0.0));
        }
        let span = hi - lo;
        if falloff == 0.0 {
            return Ok(((w - lo).clamp(0.0, span), if w < hi { 1.0 } else { 0.0 }));
        }
        if w >= hi {
            return Ok((span - falloff, 0.0));
        }
        let entry_end = lo + falloff;
        let exit_start = hi - falloff;
        if w < entry_end {
            let x = (w - lo) / falloff;
            return Ok((
                falloff * (x * x * x - 0.5 * x * x * x * x),
                x * x * (3.0 - 2.0 * x),
            ));
        }
        if w > exit_start {
            let x = (hi - w) / falloff;
            let remaining = falloff * (x * x * x - 0.5 * x * x * x * x);
            return Ok((span - falloff - remaining, x * x * (3.0 - 2.0 * x)));
        }
        Ok((w - lo - falloff * 0.5, 1.0))
    }
}

fn bend_terms(k: f64, w: f64) -> (f64, f64) {
    let theta = k * w;
    if theta.abs() < 1.0e-3 {
        let theta2 = theta * theta;
        let theta4 = theta2 * theta2;
        // A=(1-cos(k w))/k; B=sin(k w)/k.
        (
            k * w * w * (0.5 - theta2 / 24.0 + theta4 / 720.0),
            w * (1.0 - theta2 / 6.0 + theta4 / 120.0),
        )
    } else {
        (2.0 * (theta * 0.5).sin().powi(2) / k, theta.sin() / k)
    }
}

fn to_frame(point: DVec3, axis: SimpleDeformAxis) -> DVec3 {
    match axis {
        SimpleDeformAxis::X => DVec3::new(point.y, point.z, point.x),
        SimpleDeformAxis::Y => DVec3::new(point.z, point.x, point.y),
        SimpleDeformAxis::Z => point,
    }
}

fn from_frame(point: DVec3, axis: SimpleDeformAxis) -> DVec3 {
    match axis {
        SimpleDeformAxis::X => DVec3::new(point.z, point.x, point.y),
        SimpleDeformAxis::Y => DVec3::new(point.y, point.z, point.x),
        SimpleDeformAxis::Z => point,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Command, CommandResult, EvaluationTarget, Interpolation, Modifier, ModifierId,
        ModifierProperty, ObjectId, PropertyKeyframe, PropertyTarget, PropertyValue, Scene,
        Transform,
    };

    fn settings(mode: SimpleDeformMode, axis: SimpleDeformAxis) -> SimpleDeformModifier {
        SimpleDeformModifier {
            id: ModifierId(1),
            name: "Deform".into(),
            mode,
            axis,
            angle_degrees: 40.0,
            factor: 0.3,
            length: 3.5,
            origin: [0.0; 3],
            limits: None,
            falloff: 0.0,
            enabled: true,
            show_viewport: true,
            show_render: true,
        }
    }

    fn fixture(mode: SimpleDeformMode) -> (Scene, ObjectId, ModifierId) {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Deform source".into(),
                size: 2.0,
            })
            .unwrap();
        let id = ObjectId(1);
        let faces = scene
            .object(id)
            .unwrap()
            .mesh
            .faces
            .iter()
            .map(|face| face.id)
            .collect();
        scene
            .execute(Command::TriangulateFaces {
                object_id: id,
                face_ids: faces,
            })
            .unwrap();
        scene
            .execute(Command::UvBoxProject {
                object_id: id,
                tiles_per_meter: 1.0,
            })
            .unwrap();
        let execution = scene
            .execute(Command::AddSimpleDeform {
                object_id: id,
                name: "Deform".into(),
                mode,
                axis: SimpleDeformAxis::Z,
                angle_degrees: 20.0,
                factor: 0.2,
                length: 3.5,
                origin: [0.0; 3],
                limits: None,
                falloff: 0.0,
            })
            .unwrap();
        let CommandResult::ModifierChanged { modifier_id, .. } = execution.results[0] else {
            panic!("deform")
        };
        (scene, id, modifier_id)
    }

    fn key(
        id: ObjectId,
        modifier_id: ModifierId,
        property: ModifierProperty,
        frame: f32,
        value: f32,
    ) -> Command {
        Command::SetPropertyKeyframe {
            target: PropertyTarget::Modifier {
                object_id: id,
                modifier_id,
                property,
            },
            keyframe: PropertyKeyframe {
                frame,
                value: PropertyValue::Scalar(value),
                interpolation: Interpolation::Linear,
            },
        }
    }

    fn near(a: DVec3, b: DVec3) {
        assert!((a - b).length() < 1e-9, "{a:?} != {b:?}");
    }

    #[test]
    fn simple_deform_analytic_maps_and_jacobian_normals_all_modes_axes() {
        for mode in [
            SimpleDeformMode::Bend,
            SimpleDeformMode::Twist,
            SimpleDeformMode::Taper,
        ] {
            for axis in [
                SimpleDeformAxis::X,
                SimpleDeformAxis::Y,
                SimpleDeformAxis::Z,
            ] {
                let setting = settings(mode, axis);
                let point = DVec3::new(0.25, -0.2, 0.8);
                let k = f64::from(setting.angle_degrees).to_radians() / f64::from(setting.length);
                let q = f64::from(setting.factor) / f64::from(setting.length);
                let expected = match mode {
                    SimpleDeformMode::Bend => DVec3::new(
                        point.x * (k * point.z).cos() + (1.0 - (k * point.z).cos()) / k,
                        point.y,
                        (1.0 / k - point.x) * (k * point.z).sin(),
                    ),
                    SimpleDeformMode::Twist => DVec3::new(
                        point.x * (k * point.z).cos() - point.y * (k * point.z).sin(),
                        point.x * (k * point.z).sin() + point.y * (k * point.z).cos(),
                        point.z,
                    ),
                    SimpleDeformMode::Taper => DVec3::new(
                        point.x * (1.0 + q * point.z),
                        point.y * (1.0 + q * point.z),
                        point.z,
                    ),
                };
                let (mapped, jacobian) = setting.map_point(point, k, q).unwrap();
                near(mapped, expected);
                near(to_frame(from_frame(mapped, axis), axis), expected);
                let normal = DVec3::new(1.0, 2.0, 3.0).normalize();
                let tangent_a = normal.cross(DVec3::X).normalize();
                let tangent_b = normal.cross(tangent_a).normalize();
                let map = |point| setting.map_point(point, k, q).unwrap().0;
                let step = 1e-5;
                let a =
                    (map(point + tangent_a * step) - map(point - tangent_a * step)) / (2.0 * step);
                let b =
                    (map(point + tangent_b * step) - map(point - tangent_b * step)) / (2.0 * step);
                let transformed = jacobian.inverse().transpose().mul_vec3(normal).normalize();
                assert!(transformed.dot(a).abs() < 1e-9);
                assert!(transformed.dot(b).abs() < 1e-9);
                assert!(jacobian.determinant() > 0.0);
            }
        }
    }

    #[test]
    fn simple_deform_zero_is_exact_and_tiny_bend_does_not_cancel() {
        let mut mesh = Mesh::cube("Identity", 2.0).unwrap();
        mesh.weighted_normals().unwrap();
        let original = mesh.clone();
        for mode in [
            SimpleDeformMode::Bend,
            SimpleDeformMode::Twist,
            SimpleDeformMode::Taper,
        ] {
            let mut setting = settings(mode, SimpleDeformAxis::Z);
            setting.angle_degrees = 0.0;
            setting.factor = 0.0;
            setting.origin = [0.1, -0.2, 0.3];
            setting.evaluate(&mut mesh).unwrap();
            assert_eq!(mesh, original);
        }
        let setting = settings(SimpleDeformMode::Bend, SimpleDeformAxis::Z);
        for k in [1e-14, -1e-14, 1e-7, -1e-7] {
            let (point, _) = setting
                .map_point(DVec3::new(0.0, 0.0, 1.0), k, 0.0)
                .unwrap();
            assert!((point.x - k * 0.5).abs() < 1e-18);
            assert!((point.z - 1.0).abs() < 1e-12);
        }
    }

    #[test]
    fn simple_deform_preserves_ids_attributes_and_authored_normals_when_muted() {
        for mode in [
            SimpleDeformMode::Bend,
            SimpleDeformMode::Twist,
            SimpleDeformMode::Taper,
        ] {
            let (mut scene, id, modifier_id) = fixture(mode);
            let source = scene.object(id).unwrap().mesh.clone();
            let object = scene.object_mut(id).unwrap();
            object.mesh.weighted_normals().unwrap();
            let normals = object.mesh.corner_normals.clone();
            let evaluated = object.evaluate_at(EvaluationTarget::Viewport, 0.0).unwrap();
            assert_eq!(evaluated.faces, source.faces);
            assert_eq!(evaluated.uv0, source.uv0);
            assert_eq!(
                evaluated.vertices.iter().map(|v| v.id).collect::<Vec<_>>(),
                source.vertices.iter().map(|v| v.id).collect::<Vec<_>>()
            );
            assert_eq!(evaluated.corner_normals.len(), normals.len());
            for values in evaluated.corner_normals.values() {
                for normal in values {
                    assert!((Vec3::from(*normal).length() - 1.0).abs() < 1e-6);
                }
            }
            let mut modifier = scene
                .object(id)
                .unwrap()
                .modifier_at(modifier_id, 0.0)
                .unwrap();
            let Modifier::SimpleDeform(setting) = &mut modifier else {
                panic!("deform")
            };
            setting.enabled = false;
            scene
                .execute(Command::SetModifier {
                    object_id: id,
                    modifier,
                })
                .unwrap();
            let muted = scene
                .object(id)
                .unwrap()
                .evaluate_at(EvaluationTarget::Viewport, 0.0)
                .unwrap();
            assert_eq!(muted.corner_normals, normals);
            assert_eq!(muted.vertices, source.vertices);
        }
    }

    #[test]
    fn simple_deform_animation_cache_dry_run_and_invalid_frame_are_atomic() {
        let (mut scene, id, modifier_id) = fixture(SimpleDeformMode::Taper);
        let before = scene.digest().unwrap();
        let revision = scene.revision;
        scene
            .execute_batch(
                scene.project_id,
                revision,
                vec![key(
                    id,
                    modifier_id,
                    ModifierProperty::SimpleDeformFactor,
                    0.0,
                    0.0,
                )],
                true,
            )
            .unwrap();
        assert_eq!(scene.digest().unwrap(), before);
        assert_eq!(scene.revision, revision);
        scene
            .execute(key(
                id,
                modifier_id,
                ModifierProperty::SimpleDeformFactor,
                0.0,
                0.0,
            ))
            .unwrap();
        scene
            .execute(key(
                id,
                modifier_id,
                ModifierProperty::SimpleDeformFactor,
                10.0,
                0.6,
            ))
            .unwrap();
        let first = scene
            .object(id)
            .unwrap()
            .evaluate_at(EvaluationTarget::Viewport, 0.0)
            .unwrap();
        let last = scene
            .object(id)
            .unwrap()
            .evaluate_at(EvaluationTarget::Viewport, 10.0)
            .unwrap();
        assert_ne!(first.vertices, last.vertices);
        let info = scene.object(id).unwrap().evaluation_cache_stats();
        scene
            .object(id)
            .unwrap()
            .evaluate_at(EvaluationTarget::Viewport, 10.0)
            .unwrap();
        assert!(scene.object(id).unwrap().evaluation_cache_stats().hits > info.hits);
        scene
            .execute(key(
                id,
                modifier_id,
                ModifierProperty::SimpleDeformFactor,
                10.0,
                5.0,
            ))
            .unwrap();
        let before = scene.digest().unwrap();
        let revision = scene.revision;
        let error = scene
            .execute(Command::SetFrame { frame: 10.0 })
            .unwrap_err();
        assert!(matches!(error, EzeeError::ModifierEvaluation { .. }));
        assert_eq!(scene.current_frame, 0.0);
        assert_eq!(scene.revision, revision);
        assert_eq!(scene.digest().unwrap(), before);
    }

    #[test]
    fn simple_deform_validation_rejects_numeric_limits_and_local_folds() {
        let mut setting = settings(SimpleDeformMode::Bend, SimpleDeformAxis::Z);
        for angle in [f32::NAN, f32::INFINITY, 3600.1, -3600.1] {
            setting.angle_degrees = angle;
            assert!(setting.validate().is_err());
        }
        setting.angle_degrees = 40.0;
        for length in [0.0, -1.0, 0.0000001, 1e7, f32::NAN] {
            setting.length = length;
            assert!(setting.validate().is_err());
        }
        setting.length = 3.5;
        for factor in [f32::NAN, 1001.0, -1001.0] {
            setting.factor = factor;
            assert!(setting.validate().is_err());
        }
        setting.factor = 0.0;
        setting.origin = [1e9, 0.0, 0.0];
        assert!(setting.validate().is_err());
        setting.origin = [0.0; 3];
        assert!(setting
            .map_point(DVec3::new(2.0, 0.0, 0.0), 1.0, 0.0)
            .is_err());
        setting.mode = SimpleDeformMode::Taper;
        assert!(setting
            .map_point(DVec3::new(0.0, 0.0, -1.0), 0.0, 1.0)
            .is_err());
        assert!(setting
            .map_point(DVec3::new(0.0, 0.0, -2.0), 0.0, 1.0)
            .is_err());
    }

    #[test]
    fn bounded_activation_is_identity_below_and_rigid_tail_above_for_all_axes() {
        for mode in [
            SimpleDeformMode::Bend,
            SimpleDeformMode::Twist,
            SimpleDeformMode::Taper,
        ] {
            for axis in [
                SimpleDeformAxis::X,
                SimpleDeformAxis::Y,
                SimpleDeformAxis::Z,
            ] {
                let mut setting = settings(mode, axis);
                setting.limits = Some([-0.5, 1.5]);
                setting.falloff = 0.0;
                let k = f64::from(setting.angle_degrees).to_radians() / f64::from(setting.length);
                let q = f64::from(setting.factor) / f64::from(setting.length);
                let frame_below = DVec3::new(0.1, -0.2, -1.0);
                let (mapped, jacobian) = setting.map_bounded_point(frame_below, k, q).unwrap();
                assert_eq!(mapped, frame_below);
                assert_eq!(jacobian, DMat3::IDENTITY);
                let frame_above = DVec3::new(0.1, -0.2, 2.0);
                let (mapped, jacobian) = setting.map_bounded_point(frame_above, k, q).unwrap();
                assert!(mapped.is_finite() && jacobian.determinant() > 0.0);
            }
        }
    }

    #[test]
    fn bounded_falloff_parameter_is_c1_and_matches_finite_difference() {
        let mut setting = settings(SimpleDeformMode::Twist, SimpleDeformAxis::Z);
        setting.limits = Some([-1.0, 2.0]);
        setting.falloff = 0.5;
        for w in [-1.0, -0.75, -0.5, 0.0, 1.5, 1.75, 2.0] {
            let (t, derivative) = setting.deformation_parameter(w).unwrap();
            assert!(t.is_finite() && derivative.is_finite());
            assert!((0.0..=3.0).contains(&t));
            let eps = 1e-6;
            let (left, _) = setting.deformation_parameter(w - eps).unwrap();
            let (right, _) = setting.deformation_parameter(w + eps).unwrap();
            assert!(((right - left) / (2.0 * eps) - derivative).abs() < 5e-5);
        }
        let (at_lo, _) = setting.deformation_parameter(-1.0).unwrap();
        let (at_hi, _) = setting.deformation_parameter(2.0).unwrap();
        assert_eq!(at_lo, 0.0);
        assert!((at_hi - 2.5).abs() < 1e-12);
    }

    #[test]
    fn bounded_normals_use_jacobian_and_invalid_settings_are_atomic() {
        let mut mesh = Mesh::cube("Bounded", 2.0).unwrap();
        mesh.weighted_normals().unwrap();
        let original = mesh.clone();
        let mut setting = settings(SimpleDeformMode::Bend, SimpleDeformAxis::Z);
        setting.limits = Some([-0.5, 1.5]);
        setting.falloff = 0.25;
        setting.evaluate(&mut mesh).unwrap();
        assert_ne!(mesh, original);
        for values in mesh.corner_normals.values() {
            for value in values {
                assert!((Vec3::from(*value).length() - 1.0).abs() < 1e-5);
            }
        }
        let before = mesh.clone();
        setting.falloff = 2.0;
        assert!(setting.evaluate(&mut mesh).is_err());
        assert_eq!(mesh, before);
    }

    #[test]
    fn legacy_simple_deform_defaults_omit_new_fields() {
        let setting = settings(SimpleDeformMode::Twist, SimpleDeformAxis::Z);
        let value = serde_json::to_value(&setting).unwrap();
        assert!(value.get("limits").is_none());
        assert!(value.get("falloff").is_none());
        let mut legacy = value;
        legacy["id"] = serde_json::json!(1);
        let decoded: SimpleDeformModifier = serde_json::from_value(legacy).unwrap();
        assert_eq!(decoded.limits, None);
        assert_eq!(decoded.falloff, 0.0);
    }

    #[test]
    fn simple_deform_apply_copy_freeze_and_save_replay_lifecycle() {
        let (mut scene, id, modifier_id) = fixture(SimpleDeformMode::Twist);
        let source = scene.object(id).unwrap().mesh.clone();
        let evaluated = scene
            .object(id)
            .unwrap()
            .evaluate_at(EvaluationTarget::Render, 0.0)
            .unwrap();
        let faces = source.faces.iter().map(|face| face.id).collect();
        let execution = scene
            .execute(Command::DetachFaces {
                object_id: id,
                face_ids: faces,
                name: "Copy".into(),
                copy: true,
            })
            .unwrap();
        let CommandResult::ObjectDetached {
            object_id: copy, ..
        } = execution.results[0]
        else {
            panic!("detach")
        };
        assert_eq!(
            scene.object(copy).unwrap().modifiers,
            scene.object(id).unwrap().modifiers
        );
        scene
            .execute(Command::ApplyModifier {
                object_id: copy,
                modifier_id,
                target: EvaluationTarget::Render,
            })
            .unwrap();
        assert_eq!(scene.object(copy).unwrap().mesh, evaluated);
        scene
            .execute(Command::Transform {
                object_id: id,
                transform: Transform {
                    translation: [2.0, -1.0, 0.0],
                    ..Transform::default()
                },
            })
            .unwrap();
        scene
            .execute(Command::FreezeTransforms {
                object_id: id,
                bake_animation: false,
            })
            .unwrap();
        assert_eq!(scene.object(id).unwrap().mesh, source);
        assert!(matches!(
            scene.object(id).unwrap().modifiers[0],
            Modifier::SimpleDeform(_)
        ));
        // Reset changes only object TRS. Property tracks on the deformation
        // remain keyed and editable after the object transform is reset.
        scene
            .execute(key(
                id,
                modifier_id,
                ModifierProperty::SimpleDeformAngle,
                0.0,
                20.0,
            ))
            .unwrap();
        let tracks = scene.object(id).unwrap().modifier_property_tracks.clone();
        scene
            .execute(Command::Transform {
                object_id: id,
                transform: Transform {
                    translation: [1.0, 0.0, 0.0],
                    ..Transform::default()
                },
            })
            .unwrap();
        scene
            .execute(Command::ResetTransforms {
                object_id: id,
                clear_animation: false,
            })
            .unwrap();
        assert_eq!(scene.object(id).unwrap().transform, Transform::default());
        assert_eq!(scene.object(id).unwrap().modifier_property_tracks, tracks);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("simple.ezee");
        scene.save(&path).unwrap();
        let opened = Scene::open(&path).unwrap();
        assert_eq!(opened.schema_version, crate::CURRENT_SCHEMA_VERSION);
        assert_eq!(opened.digest().unwrap(), scene.digest().unwrap());
        assert_eq!(
            scene
                .command_log_file()
                .unwrap()
                .replay()
                .unwrap()
                .digest()
                .unwrap(),
            scene.digest().unwrap()
        );
    }

    #[test]
    fn simple_deform_schema_twenty_migrates_without_touching_file() {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Legacy".into(),
                size: 2.0,
            })
            .unwrap();
        let mut value = serde_json::to_value(&scene).unwrap();
        value["schema_version"] = serde_json::json!(20);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("legacy.ezee");
        let bytes = serde_json::to_vec(&value).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let migrated = Scene::open(&path).unwrap();
        assert_eq!(migrated.schema_version, crate::CURRENT_SCHEMA_VERSION);
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(migrated.digest().unwrap(), scene.digest().unwrap());
    }

    #[test]
    fn simple_deform_gl_tf_bakes_nonlinear_morph_and_reports_fallback() {
        let (mut scene, id, _) = fixture(SimpleDeformMode::Bend);
        scene
            .execute(Command::AddShapeKey {
                object_id: id,
                name: "Shape".into(),
            })
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("baked.gltf");
        let report = scene.export_gltf(&path).unwrap();
        assert!(
            report
                .warnings
                .iter()
                .any(|message| message.contains("Simple Deform")
                    && message.contains("linear morph geometry")),
            "{:?}",
            report.warnings
        );
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert!(value["meshes"][0]["primitives"][0].get("targets").is_none());
        let mut modifier = scene.object(id).unwrap().modifiers[0].clone();
        let Modifier::SimpleDeform(setting) = &mut modifier else {
            panic!("simple deform")
        };
        setting.show_render = false;
        scene
            .execute(Command::SetModifier {
                object_id: id,
                modifier,
            })
            .unwrap();
        let hidden_path = dir.path().join("hidden.gltf");
        let hidden_report = scene.export_gltf(&hidden_path).unwrap();
        assert!(!hidden_report
            .warnings
            .iter()
            .any(|message| message.contains("Simple Deform")));
        let hidden: serde_json::Value =
            serde_json::from_slice(&std::fs::read(hidden_path).unwrap()).unwrap();
        assert!(hidden["meshes"][0]["primitives"][0]
            .get("targets")
            .is_some());
    }

    #[test]
    fn simple_deform_attach_bake_clears_tracks_and_undo_restores_sources() {
        let (mut scene, id, modifier_id) = fixture(SimpleDeformMode::Bend);
        scene
            .execute(key(
                id,
                modifier_id,
                ModifierProperty::SimpleDeformAngle,
                0.0,
                10.0,
            ))
            .unwrap();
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
                name: "Baked copy".into(),
                copy: true,
            })
            .unwrap();
        let CommandResult::ObjectDetached {
            object_id: copy, ..
        } = result.results[0]
        else {
            panic!("detach")
        };
        let before = scene.digest().unwrap();
        assert!(scene
            .execute(Command::AttachObjects {
                target_object_id: id,
                object_ids: vec![copy],
                bake_evaluated: false,
                evaluation_target: EvaluationTarget::Render
            })
            .is_err());
        assert_eq!(scene.digest().unwrap(), before);
        scene
            .execute(Command::AttachObjects {
                target_object_id: id,
                object_ids: vec![copy],
                bake_evaluated: true,
                evaluation_target: EvaluationTarget::Render,
            })
            .unwrap();
        assert!(scene
            .object(id)
            .unwrap()
            .modifier_property_tracks
            .is_empty());
        assert!(scene.object(copy).is_err());
        scene.undo().unwrap();
        assert_eq!(scene.object(id).unwrap().modifier_property_tracks.len(), 1);
        assert_eq!(
            scene.object(copy).unwrap().modifier_property_tracks.len(),
            1
        );
    }
}
