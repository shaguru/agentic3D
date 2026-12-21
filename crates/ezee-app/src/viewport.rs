use crate::shadows::{Shadows, Triangle as ShadowTriangle};
use bytemuck::{Pod, Zeroable};
use eframe::{
    egui,
    egui_wgpu::{self, wgpu},
};
use ezee_core::{ComponentId, EdgeRef, Object, ObjectId, Scene, Transform};
use glam::{DVec3, Mat4, Vec3};
use std::{
    sync::{atomic::Ordering, mpsc, Arc},
    time::{Duration, Instant},
};

#[path = "viewport_mesh.rs"]
mod mesh_cache;
use mesh_cache::MeshCache;

#[cfg(test)]
#[path = "viewport_gpu_tests.rs"]
mod gpu_tests;

#[cfg(test)]
#[path = "viewport_benchmark.rs"]
mod benchmark;

#[cfg(test)]
#[path = "viewport_clipping_tests.rs"]
mod clipping_tests;

#[path = "axis_widget.rs"]
pub(crate) mod axis_widget;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamedView {
    Top,
    Bottom,
    Front,
    Back,
    Left,
    Right,
}

/// A session-local target under the pointer. Preselection is deliberately
/// separate from the committed core selection: moving the pointer must never
/// dirty the document or create history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreselectionElement {
    Object,
    Vertex(ComponentId),
    Edge(EdgeRef),
    Face(ComponentId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreselectionTarget {
    pub object: ObjectId,
    pub element: PreselectionElement,
}

/// Why a requested hover target could not be shown as a selectable candidate.
/// These messages are stable enough for native status text and accessible
/// descriptions while remaining independent of command errors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreselectionRejectReason {
    NoHit,
    HiddenObject,
    InactiveObject,
    EditingBlocked,
    StaleViewport,
}

/// Why the viewport's disposable GPU resources need to be rebuilt.
///
/// `egui_wgpu::RenderState` owns the device and queue, so this contract does
/// not pretend to recreate a lost adapter. It gives the host a deterministic
/// hand-off for rebuilding every resource that belongs to the current device
/// after a backend reports a loss or an invalid resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ViewportRecoveryReason {
    /// The backend reported that submissions can no longer use this device.
    DeviceLost,
    /// A host or integration detected stale/invalid viewport resources.
    ResourceInvalidated,
}

/// Health of the viewport-owned GPU resources.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ViewportGpuStatus {
    /// Resources are ready for the next render call.
    Ready,
    /// A reset was requested and will be applied at the start of the next
    /// render. The scene and session-only viewport state remain untouched.
    RebuildPending { reason: ViewportRecoveryReason },
}

impl PreselectionRejectReason {
    pub const fn message(self) -> &'static str {
        match self {
            Self::NoHit => "No selectable component under the pointer",
            Self::HiddenObject => "Object is hidden and cannot be selected",
            Self::InactiveObject => "Component belongs to a non-active object",
            Self::EditingBlocked => "Selection is unavailable while an edit is pending",
            Self::StaleViewport => "Preselection cleared because the viewport changed",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CameraFingerprint {
    target: [u32; 3],
    yaw: u32,
    pitch: u32,
    distance: u32,
    orthographic: bool,
    near: u32,
    far: u32,
    automatic: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PreselectionAnchor {
    project: uuid::Uuid,
    revision: u64,
    camera: CameraFingerprint,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PreselectionState {
    target: Option<PreselectionTarget>,
    rejection: Option<PreselectionRejectReason>,
    anchor: Option<PreselectionAnchor>,
}

impl PreselectionState {
    fn anchor(scene: &Scene, camera: &Camera) -> PreselectionAnchor {
        PreselectionAnchor {
            project: scene.project_id,
            revision: scene.revision,
            camera: camera_fingerprint(camera),
        }
    }

    /// Clear a target when the document or camera that produced it is stale.
    pub fn validate(&mut self, scene: &Scene, camera: &Camera) {
        let current = Self::anchor(scene, camera);
        if self.anchor.is_some_and(|anchor| anchor != current) {
            self.target = None;
            self.rejection = Some(PreselectionRejectReason::StaleViewport);
            self.anchor = None;
        }
    }

    pub fn target(&self) -> Option<PreselectionTarget> {
        self.target
    }

    pub fn rejection(&self) -> Option<PreselectionRejectReason> {
        self.rejection
    }

    pub fn status(&self) -> Option<&'static str> {
        self.target
            .map(|target| match target.element {
                PreselectionElement::Object => "Object preselected",
                PreselectionElement::Vertex(_) => "Vertex preselected",
                PreselectionElement::Edge(_) => "Edge preselected",
                PreselectionElement::Face(_) => "Face preselected",
            })
            .or_else(|| self.rejection().map(PreselectionRejectReason::message))
    }

    pub fn clear(&mut self) {
        self.target = None;
        self.rejection = None;
        self.anchor = None;
    }

    pub fn reject(&mut self, scene: &Scene, camera: &Camera, reason: PreselectionRejectReason) {
        self.target = None;
        self.rejection = Some(reason);
        self.anchor = Some(Self::anchor(scene, camera));
    }

    /// Set a candidate after validating its object identity and visibility.
    /// Callers that need active-object policy can report `InactiveObject`
    /// explicitly before committing a target.
    pub fn set_target(&mut self, scene: &Scene, camera: &Camera, target: PreselectionTarget) {
        let reason = match scene.objects().get(&target.object) {
            None => Some(PreselectionRejectReason::NoHit),
            Some(object) if object.hidden => Some(PreselectionRejectReason::HiddenObject),
            Some(_) => None,
        };
        self.anchor = Some(Self::anchor(scene, camera));
        if let Some(reason) = reason {
            self.target = None;
            self.rejection = Some(reason);
        } else {
            self.target = Some(target);
            self.rejection = None;
        }
    }
}

type Preview<'a> = Option<(ObjectId, &'a Transform)>;

const MIN_CAMERA_DISTANCE: f32 = 1.0e-6;
const MAX_CAMERA_DISTANCE: f32 = 1.0e12;
const MIN_CLIP_DISTANCE: f32 = 1.0e-9;
const MAX_CLIP_DISTANCE: f32 = 1.0e15;
const MAX_CLIP_RATIO: f64 = 1.0e6;

/// Session-local viewport clipping; the saved render camera is independent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraClipping {
    pub automatic: bool,
    pub near: f32,
    pub far: f32,
}

impl Default for CameraClipping {
    fn default() -> Self {
        Self {
            automatic: true,
            near: 0.01,
            far: 10000.0,
        }
    }
}

/// Session-local guides drawn over the viewport. These settings are visual
/// preferences only: they never enter the scene, command history, or saved
/// project digest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewportOverlays {
    /// Minor lines on the XY floor grid.
    pub grid: bool,
    /// The red/green world X/Y axes at the origin.
    pub axes: bool,
    /// The bounded floor-guide outline around the grid.
    pub floor: bool,
}

/// Disposable modeling diagnostics, independent of materials and scene history.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportNormalDiagnostics {
    pub faces: bool,
    pub corners: bool,
    pub length: f32,
    pub xray: bool,
}

impl Default for ViewportNormalDiagnostics {
    fn default() -> Self {
        Self {
            faces: false,
            corners: false,
            length: 0.25,
            xray: false,
        }
    }
}

impl ViewportNormalDiagnostics {
    pub fn enabled(self) -> bool {
        self.faces || self.corners
    }

    pub(super) fn world_length(self) -> f32 {
        if self.length.is_finite() {
            self.length.clamp(0.0001, 1_000_000.0)
        } else {
            0.25
        }
    }

    pub fn controls(&mut self, ui: &mut egui::Ui) -> bool {
        let before = *self;
        egui::CollapsingHeader::new("Normal diagnostics").default_open(true).show(ui, |ui| {
            ui.small("Session-only vectors; cyan faces, magenta corners.");
            for (value, label, accessible) in [
                (&mut self.faces, "Face normals", "Viewport face normals"),
                (&mut self.corners, "Corner / vertex normals", "Viewport corner vertex normals"),
                (&mut self.xray, "Show normals through surfaces", "Viewport normals through surfaces"),
            ] {
                crate::named_checkbox(ui.checkbox(value, label), accessible, *value);
            }
            ui.horizontal(|ui| {
                ui.label("Length (world units)");
                let response = ui.add(egui::DragValue::new(&mut self.length).speed(0.01).range(0.0001..=1_000_000.0));
                response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::DragValue, true, "Normal length (world units)"));
                ui.ctx().accesskit_node_builder(response.id, |node| node.set_label("Normal length (world units)"));
            });
            ui.small("Depth-tested by default; through-surfaces reveals occluded vectors. Up to 50,000 vectors.");
        });
        self.length = self.world_length();
        before != *self
    }
}

/// Session-local viewport effects. These preferences only change how the
/// current frame is drawn; they never enter the scene, command history, or
/// saved project digest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ViewportEffects {
    /// Draw filled surfaces with translucent alpha and without depth writes,
    /// making occluded topology visible for modeling and inspection.
    pub xray: bool,
    /// Add a darker topology pass to make object contours and edges easier to
    /// read over filled surfaces.
    pub cavity: bool,
}

impl ViewportEffects {
    /// Draw session-only effect toggles and return whether a preference
    /// changed. Explicit labels keep the controls discoverable to keyboard
    /// and screen-reader users.
    pub fn controls(&mut self, ui: &mut egui::Ui) -> bool {
        let before = *self;
        egui::CollapsingHeader::new("Viewport effects")
            .default_open(true)
            .show(ui, |ui| {
                ui.small("Session-only visual effects; they do not change the scene.");
                crate::named_checkbox(
                    ui.checkbox(&mut self.xray, "X-ray"),
                    "Viewport X-ray",
                    self.xray,
                )
                .on_hover_text(
                    "Show filled surfaces translucently so hidden topology remains visible",
                );
                crate::named_checkbox(
                    ui.checkbox(&mut self.cavity, "Cavity / outline"),
                    "Viewport cavity and outline",
                    self.cavity,
                )
                .on_hover_text("Add a darker topology pass for clearer contours and edges");
            });
        before != *self
    }
}

/// Session-local shading mode for the modeling viewport. This preference is
/// deliberately kept out of the scene and command history so changing the
/// way a user looks at a model never dirties the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewportDisplayMode {
    /// Draw the editable topology and guides without filled surfaces.
    Wireframe,
    /// Draw filled geometry using a neutral, non-textured clay shader.
    Solid,
    /// Diagnose evaluated triangle winding with blue fronts and red backs.
    FaceOrientation,
    /// Draw the current PBR material, texture, and lighting preview.
    MaterialPreview,
    /// Draw the saved scene through the deterministic CPU path tracer.
    RenderedPreview,
}

impl Default for ViewportDisplayMode {
    fn default() -> Self {
        Self::MaterialPreview
    }
}

impl ViewportDisplayMode {
    pub const ALL: [Self; 5] = [
        Self::Wireframe,
        Self::Solid,
        Self::FaceOrientation,
        Self::MaterialPreview,
        Self::RenderedPreview,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Wireframe => "Wireframe",
            Self::Solid => "Solid",
            Self::FaceOrientation => "Face orientation",
            Self::MaterialPreview => "Material preview",
            Self::RenderedPreview => "Rendered preview",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Wireframe => "Show modeling topology without filled surfaces",
            Self::Solid => "Show geometry with a neutral clay material",
            Self::FaceOrientation => {
                "Blue fronts and red backs from evaluated triangle winding; alpha and X-ray do not hide faces"
            }
            Self::MaterialPreview => "Preview scene PBR materials, textures, and lights",
            Self::RenderedPreview => {
                "Preview the saved scene through the deterministic CPU ray tracer"
            }
        }
    }

    /// Draw the session-only shading controls and return whether the mode
    /// changed. The explicit labels make the preference discoverable to
    /// keyboard and screen-reader users.
    pub fn controls(&mut self, ui: &mut egui::Ui) -> bool {
        let before = *self;
        egui::CollapsingHeader::new("Viewport display")
            .default_open(true)
            .show(ui, |ui| {
                ui.small("Session-only shading; it does not change the scene.");
                for mode in Self::ALL {
                    let response = ui.selectable_value(self, mode, mode.label());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::RadioButton,
                            true,
                            *self == mode,
                            format!("Viewport display mode: {}", mode.label()),
                        )
                    });
                    response.on_hover_text(mode.description());
                }
                if *self == Self::FaceOrientation {
                    ui.horizontal(|ui| {
                        for (color, label) in [
                            (egui::Color32::from_rgb(56, 118, 243), "Blue: front"),
                            (egui::Color32::from_rgb(243, 56, 44), "Red: back"),
                        ] {
                            let response = ui.colored_label(color, label);
                            response.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::WidgetType::Label, true, label)
                            });
                            ui.ctx().accesskit_node_builder(response.id, |node| {
                                node.set_role(egui::accesskit::Role::Label);
                                node.set_label(label);
                            });
                        }
                    });
                    let explanation = "Opaque diagnostics: material alpha and X-ray are ignored.";
                    let response = ui.small(explanation);
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Label, true, explanation)
                    });
                    ui.ctx().accesskit_node_builder(response.id, |node| {
                        node.set_role(egui::accesskit::Role::Label);
                        node.set_label(explanation);
                    });
                }
            });
        before != *self
    }
}

impl Default for ViewportOverlays {
    fn default() -> Self {
        Self {
            grid: true,
            axes: true,
            floor: true,
        }
    }
}

impl ViewportOverlays {
    /// Draw session-only overlay toggles and return whether a preference
    /// changed. The labels are explicit so keyboard and screen-reader users
    /// can distinguish the three guides.
    pub fn controls(&mut self, ui: &mut egui::Ui) -> bool {
        let before = *self;
        egui::CollapsingHeader::new("Viewport overlays")
            .default_open(true)
            .show(ui, |ui| {
                ui.small("Session-only guides; they do not change the scene.");
                crate::named_checkbox(
                    ui.checkbox(&mut self.floor, "Floor guide"),
                    "Viewport floor guide",
                    self.floor,
                )
                .on_hover_text("Show the bounded XY floor outline");
                crate::named_checkbox(
                    ui.checkbox(&mut self.grid, "Grid"),
                    "Viewport grid",
                    self.grid,
                )
                .on_hover_text("Show minor XY grid lines");
                crate::named_checkbox(
                    ui.checkbox(&mut self.axes, "Axes"),
                    "Viewport axes",
                    self.axes,
                )
                .on_hover_text("Show the red X and green Y origin axes");
            });
        before != *self
    }
}

fn validate_clip_planes(near: f32, far: f32) -> Result<(), &'static str> {
    if !near.is_finite() || !far.is_finite() {
        return Err("Clip distances must be finite numbers.");
    }
    if near < MIN_CLIP_DISTANCE || far > MAX_CLIP_DISTANCE || far <= near {
        return Err("Use 0 < Near < Far, between 1e-9 and 1e15 meters.");
    }
    let ratio = f64::from(far) / f64::from(near);
    if !(1.01..=MAX_CLIP_RATIO).contains(&ratio) {
        return Err("Far must be 1.01 to 1,000,000 times Near to retain depth precision.");
    }
    Ok(())
}

pub(crate) fn object_matrix(
    object: &Object,
    frame: f32,
    preview: Preview<'_>,
) -> ezee_core::Result<Mat4> {
    match preview.filter(|(id, _)| *id == object.id) {
        Some((_, transform)) => Ok(transform.matrix()),
        None => Ok(object.transform_at(frame)?.matrix()),
    }
}

#[derive(Clone, Debug)]
pub struct Camera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub orthographic: bool,
    pub clipping: CameraClipping,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            target: Vec3::ZERO,
            yaw: -0.8,
            pitch: 0.5,
            distance: 7.5,
            orthographic: false,
            clipping: CameraClipping::default(),
        }
    }
}

fn camera_fingerprint(camera: &Camera) -> CameraFingerprint {
    let (near, far) = camera.clip_planes();
    CameraFingerprint {
        target: camera.target.to_array().map(f32::to_bits),
        yaw: camera.yaw.to_bits(),
        pitch: camera.pitch.to_bits(),
        distance: camera.distance.to_bits(),
        orthographic: camera.orthographic,
        near: near.to_bits(),
        far: far.to_bits(),
        automatic: camera.clipping.automatic,
    }
}

impl Camera {
    /// Return a compact, click-driven axis widget action for the native UI.
    /// The widget is session-only: it never edits scene content or history.
    pub(crate) fn axis_widget(&self, ui: &mut egui::Ui) -> Option<axis_widget::AxisWidgetAction> {
        axis_widget::show(ui, self)
    }

    /// The finite pair shared by GPU projection and CPU selection. Invalid
    /// externally constructed manual state falls back to the automatic pair.
    pub fn clip_planes(&self) -> (f32, f32) {
        if !self.clipping.automatic
            && validate_clip_planes(self.clipping.near, self.clipping.far).is_ok()
        {
            return (self.clipping.near, self.clipping.far);
        }
        let distance = if self.distance.is_finite() {
            self.distance
                .clamp(MIN_CAMERA_DISTANCE, MAX_CAMERA_DISTANCE)
        } else {
            Camera::default().distance
        };
        (
            (distance * 0.001).max(MIN_CLIP_DISTANCE),
            (distance * 100.0).min(MAX_CLIP_DISTANCE),
        )
    }

    pub fn set_manual_clipping(&mut self, near: f32, far: f32) -> Result<(), &'static str> {
        validate_clip_planes(near, far)?;
        self.clipping = CameraClipping {
            automatic: false,
            near,
            far,
        };
        Ok(())
    }

    /// A bounded logarithmic dolly avoids overflow on extreme wheel events.
    pub fn zoom(&mut self, scroll: f32) {
        if !scroll.is_finite() || !self.distance.is_finite() {
            return;
        }
        let precision_floor = (self.target.abs().max_element() * f32::EPSILON * 4.0)
            .clamp(MIN_CAMERA_DISTANCE, MAX_CAMERA_DISTANCE);
        let log_distance =
            f64::from(self.distance.max(precision_floor)).ln() - f64::from(scroll) * 0.002;
        self.distance = log_distance
            .clamp(
                f64::from(precision_floor).ln(),
                f64::from(MAX_CAMERA_DISTANCE).ln(),
            )
            .exp() as f32;
        self.distance = self.distance.clamp(precision_floor, MAX_CAMERA_DISTANCE);
    }

    /// Small native controls; changing them never edits the scene or history.
    pub fn clipping_controls(&mut self, ui: &mut egui::Ui) -> bool {
        let before = self.clipping;
        ui.collapsing("Camera clipping", |ui| {
            let mut automatic = self.clipping.automatic;
            let toggle = ui.checkbox(&mut automatic, "Automatic clipping");
            toggle.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Checkbox,
                    true,
                    automatic,
                    "Automatic viewport camera clipping",
                )
            });
            if toggle.changed() {
                let (near, far) = self.clip_planes();
                self.clipping = CameraClipping {
                    automatic,
                    near,
                    far,
                };
            }
            let (mut near, mut far) = self.clip_planes();
            let mut edited = false;
            ui.add_enabled_ui(!self.clipping.automatic, |ui| {
                ui.horizontal(|ui| {
                    let label = ui.label("Near (m)");
                    let speed = f64::from(near) * 0.02;
                    let response = ui
                        .add(egui::DragValue::new(&mut near).speed(speed))
                        .labelled_by(label.id);
                    response.widget_info(|| {
                        let mut info =
                            egui::WidgetInfo::drag_value(response.enabled(), f64::from(near));
                        info.label = Some("Viewport near clip distance in meters".into());
                        info
                    });
                    edited |= response.changed();
                });
                ui.horizontal(|ui| {
                    let label = ui.label("Far (m)");
                    let speed = f64::from(far) * 0.02;
                    let response = ui
                        .add(egui::DragValue::new(&mut far).speed(speed))
                        .labelled_by(label.id);
                    response.widget_info(|| {
                        let mut info =
                            egui::WidgetInfo::drag_value(response.enabled(), f64::from(far));
                        info.label = Some("Viewport far clip distance in meters".into());
                        info
                    });
                    edited |= response.changed();
                });
            });
            if edited {
                if let Err(message) = self.set_manual_clipping(near, far) {
                    ui.colored_label(egui::Color32::LIGHT_RED, message);
                }
            }
            let (near, far) = self.clip_planes();
            ui.small(format!("Active range: {near:.3e} – {far:.3e} m"));
            ui.small("Frame selected or Frame all (Home) restores automatic clipping.");
        });
        before != self.clipping
    }

    pub fn set_named_view(&mut self, view: NamedView) {
        self.orthographic = true;
        match view {
            NamedView::Top => {
                self.yaw = 0.0;
                self.pitch = std::f32::consts::FRAC_PI_2;
            }
            NamedView::Bottom => {
                self.yaw = 0.0;
                self.pitch = -std::f32::consts::FRAC_PI_2;
            }
            NamedView::Front => {
                self.yaw = -std::f32::consts::FRAC_PI_2;
                self.pitch = 0.0;
            }
            NamedView::Back => {
                self.yaw = std::f32::consts::FRAC_PI_2;
                self.pitch = 0.0;
            }
            NamedView::Left => {
                self.yaw = std::f32::consts::PI;
                self.pitch = 0.0;
            }
            NamedView::Right => {
                self.yaw = 0.0;
                self.pitch = 0.0;
            }
        }
    }

    pub fn set_render_camera(&mut self, camera: &ezee_core::RenderCamera) {
        let target = Vec3::from(camera.target);
        let offset = Vec3::from(camera.position) - target;
        let Some(direction) = offset.as_dvec3().try_normalize() else {
            return;
        };
        if !target.is_finite() || !direction.is_finite() {
            return;
        }
        let distance = offset.as_dvec3().length().clamp(
            f64::from(MIN_CAMERA_DISTANCE),
            f64::from(MAX_CAMERA_DISTANCE),
        ) as f32;
        let direction = direction.as_vec3();
        self.target = target;
        self.distance = distance;
        self.yaw = direction.y.atan2(direction.x);
        self.pitch = direction.z.asin().clamp(-1.5, 1.5);
        self.orthographic = false;
        self.clipping.automatic = true;
    }

    fn view_up(&self) -> Vec3 {
        let forward = (self.target - self.eye()).normalize();
        if forward.cross(Vec3::Z).length_squared() < 1.0e-8 {
            Vec3::Y
        } else {
            Vec3::Z
        }
    }

    /// Frame the visible representation at the current animation frame.
    /// Component modes intentionally frame the editable source cage.
    pub fn frame_scene(
        &mut self,
        scene: &Scene,
        source_cage: bool,
        preview: Option<(ObjectId, &ezee_core::Transform)>,
    ) -> ezee_core::Result<bool> {
        self.frame_bounds(scene, source_cage, preview, true)
    }

    pub fn frame_all(
        &mut self,
        scene: &Scene,
        source_cage: bool,
        preview: Preview<'_>,
    ) -> ezee_core::Result<bool> {
        self.frame_bounds(scene, source_cage, preview, false)
    }

    fn frame_bounds(
        &mut self,
        scene: &Scene,
        source_cage: bool,
        preview: Preview<'_>,
        selection_only: bool,
    ) -> ezee_core::Result<bool> {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for object in scene.objects().values().filter(|object| {
            !object.hidden
                && (!selection_only
                    || scene.selection().active_object.is_none()
                    || scene.selection().active_object == Some(object.id))
        }) {
            let matrix = object_matrix(object, scene.current_frame, preview)?;
            let mesh = if source_cage {
                object.mesh.clone()
            } else {
                scene.evaluate_object_at(
                    object.id,
                    ezee_core::EvaluationTarget::Viewport,
                    scene.current_frame,
                )?
            };
            for vertex in mesh.vertices {
                let point = matrix.transform_point3(Vec3::from(vertex.position));
                if !point.is_finite() {
                    return Err(ezee_core::EzeeError::InvalidArgument(
                        "Cannot frame non-finite viewport geometry.".into(),
                    ));
                }
                min = min.min(point);
                max = max.max(point);
            }
        }
        if !min.is_finite() || !max.is_finite() {
            return Ok(false);
        }
        let target = min * 0.5 + max * 0.5;
        let distance =
            ((max.as_dvec3() - min.as_dvec3()).length() * 2.0).max(f64::from(MIN_CAMERA_DISTANCE));
        if distance > f64::from(MAX_CAMERA_DISTANCE) {
            return Err(ezee_core::EzeeError::InvalidArgument(
                "Viewport framing exceeds 1e12 meters; reduce the scene scale.".into(),
            ));
        }
        let candidate = Self {
            target,
            distance: distance as f32,
            ..self.clone()
        };
        if !candidate.eye().is_finite() || candidate.eye() == target {
            return Err(ezee_core::EzeeError::InvalidArgument(
                "Viewport framing loses precision; move the geometry closer to the origin.".into(),
            ));
        }
        self.target = target;
        self.distance = distance as f32;
        self.clipping.automatic = true;
        Ok(true)
    }

    pub fn project(&self, position: Vec3, rect: egui::Rect) -> Option<egui::Pos2> {
        let p = self.matrix(rect.aspect_ratio()) * position.extend(1.0);
        if p.w <= 0.0 {
            return None;
        }
        let ndc = p.truncate() / p.w;
        if !(0.0..=1.0).contains(&ndc.z) {
            return None;
        }
        Some(egui::pos2(
            rect.left() + (ndc.x + 1.0) * rect.width() * 0.5,
            rect.top() + (1.0 - ndc.y) * rect.height() * 0.5,
        ))
    }
    pub fn eye(&self) -> Vec3 {
        self.target
            + self.distance
                * Vec3::new(
                    self.yaw.cos() * self.pitch.cos(),
                    self.yaw.sin() * self.pitch.cos(),
                    self.pitch.sin(),
                )
    }
    pub fn matrix(&self, aspect: f32) -> Mat4 {
        let (near, far) = self.clip_planes();
        let aspect = if aspect.is_finite() {
            aspect.max(1.0e-6)
        } else {
            1.0
        };
        let projection = if self.orthographic {
            let half_height = self.distance * (45_f32.to_radians() * 0.5).tan();
            let half_width = half_height * aspect.max(1.0e-6);
            Mat4::orthographic_rh(
                -half_width,
                half_width,
                -half_height,
                half_height,
                near,
                far,
            )
        } else {
            Mat4::perspective_rh(45_f32.to_radians(), aspect, near, far)
        };
        projection * Mat4::look_at_rh(self.eye(), self.target, self.view_up())
    }
    pub fn pan(&mut self, delta: egui::Vec2, height: f32) {
        let forward = (self.target - self.eye()).normalize();
        let right = forward.cross(self.view_up()).normalize();
        let up = right.cross(forward);
        let target =
            self.target + (-right * delta.x + up * delta.y) * self.distance * 0.8 / height.max(1.0);
        if target.is_finite() {
            self.target = target;
        }
    }

    /// Analytic bounded ray avoids unprojecting an imprecise far-plane matrix.
    pub(crate) fn ray_segment(&self, rect: egui::Rect, pos: egui::Pos2) -> Option<(DVec3, DVec3)> {
        if !rect.is_positive() || !rect.is_finite() || !pos.is_finite() {
            return None;
        }
        let eye = self.eye().as_dvec3();
        let forward = (self.target.as_dvec3() - eye).try_normalize()?;
        let right = forward.cross(self.view_up().as_dvec3()).try_normalize()?;
        let up = right.cross(forward);
        let x = f64::from(2.0 * (pos.x - rect.left()) / rect.width() - 1.0);
        let y = f64::from(1.0 - 2.0 * (pos.y - rect.top()) / rect.height());
        let offset = (right * (x * f64::from(rect.aspect_ratio())) + up * y)
            * (45_f64.to_radians() * 0.5).tan();
        let (near, far) = self.clip_planes();
        let (origin, direction) = if self.orthographic {
            (eye + offset * f64::from(self.distance), forward)
        } else {
            (eye, (forward + offset).try_normalize()?)
        };
        let start = origin + direction * f64::from(near);
        let end = origin + direction * f64::from(far);
        (start.is_finite() && end.is_finite()).then_some((start, end))
    }
    pub fn pick(
        &self,
        scene: &Scene,
        rect: egui::Rect,
        pos: egui::Pos2,
        preview: Preview<'_>,
    ) -> Option<(ObjectId, ComponentId)> {
        self.pick_surface(scene, rect, pos, false, preview)
            .map(|(object, face, _)| (object, face))
    }

    pub fn pick_face(
        &self,
        scene: &Scene,
        rect: egui::Rect,
        pos: egui::Pos2,
        preview: Preview<'_>,
    ) -> Option<(ObjectId, ComponentId)> {
        self.pick_surface(scene, rect, pos, true, preview)
            .map(|(object, face, _)| (object, face))
    }

    pub(crate) fn source_occlusion(
        &self,
        scene: &Scene,
        preview: Preview<'_>,
    ) -> crate::shadows::CpuOcclusion {
        let mut triangles = Vec::new();
        for object in scene.objects().values().filter(|o| !o.hidden) {
            if let (Ok(matrix), Ok(source)) = (
                object_matrix(object, scene.current_frame, preview),
                object.mesh.triangles_renderable(),
            ) {
                triangles.extend(source.into_iter().map(|t| {
                    ShadowTriangle::new(
                        t.positions
                            .map(|p| matrix.transform_point3(Vec3::from(p)).to_array()),
                    )
                }));
            }
        }
        crate::shadows::CpuOcclusion::new(triangles)
    }

    pub(crate) fn point_visible(
        &self,
        point: Vec3,
        rect: egui::Rect,
        occlusion: &crate::shadows::CpuOcclusion,
    ) -> bool {
        let Some(pos) = self.project(point, rect) else {
            return false;
        };
        let Some((near, _)) = self.ray_segment(rect, pos) else {
            return false;
        };
        let near = near.as_vec3();
        let delta = point - near;
        let depth = delta.length();
        !occlusion.occluded(
            near,
            delta.normalize_or_zero(),
            depth - (self.distance * 1.0e-4).max(1.0e-9),
        )
    }

    fn pick_surface(
        &self,
        scene: &Scene,
        rect: egui::Rect,
        pos: egui::Pos2,
        source_cage: bool,
        preview: Preview<'_>,
    ) -> Option<(ObjectId, ComponentId, Vec3)> {
        let (near, far) = self.ray_segment(rect, pos)?;
        let direction = (far - near).normalize();
        let mut best = (far - near).length();
        let mut hit = None;
        for object in scene.objects().values().filter(|o| !o.hidden) {
            let matrix = object_matrix(object, scene.current_frame, preview).ok()?;
            let mesh = if source_cage {
                object.mesh.clone()
            } else {
                scene
                    .evaluate_object_at(
                        object.id,
                        ezee_core::EvaluationTarget::Viewport,
                        scene.current_frame,
                    )
                    .ok()?
            };
            if let Ok(triangles) = mesh.triangles_renderable() {
                for triangle in triangles {
                    let [a, b, c] = triangle
                        .positions
                        .map(|p| matrix.transform_point3(Vec3::from(p)).as_dvec3());
                    let e1 = b - a;
                    let e2 = c - a;
                    let h = direction.cross(e2);
                    let det = e1.dot(h);
                    if !det.is_finite() || det.abs() <= e1.length() * e2.length() * 1.0e-12 {
                        continue;
                    }
                    let s = near - a;
                    let u = s.dot(h) / det;
                    if !(0.0..=1.0).contains(&u) {
                        continue;
                    }
                    let q = s.cross(e1);
                    let v = direction.dot(q) / det;
                    if v < 0.0 || u + v > 1.0 {
                        continue;
                    }
                    let t = e2.dot(q) / det;
                    if t > 0.0 && t < best {
                        best = t;
                        hit = Some((object.id, triangle.face, (near + direction * t).as_vec3()));
                    }
                }
            }
        }
        hit
    }

    /// Visible source-cage vertices, projected in logical UI pixels. Occlusion
    /// uses the source surface so points hidden by another face or object are
    /// excluded from both drawing and picking.
    pub fn visible_vertices(
        &self,
        scene: &Scene,
        rect: egui::Rect,
        preview: Preview<'_>,
    ) -> Vec<(ObjectId, ComponentId, egui::Pos2, f32)> {
        let mut visible = Vec::new();
        let occlusion = self.source_occlusion(scene, preview);
        for object in scene.objects().values().filter(|o| !o.hidden) {
            let Ok(matrix) = object_matrix(object, scene.current_frame, preview) else {
                continue;
            };
            for vertex in &object.mesh.vertices {
                let point = matrix.transform_point3(Vec3::from(vertex.position));
                let Some(pos) = self.project(point, rect).filter(|pos| rect.contains(*pos)) else {
                    continue;
                };
                let depth = point.distance(self.eye());
                if !self.point_visible(point, rect, &occlusion) {
                    continue;
                }
                visible.push((object.id, vertex.id, pos, depth));
            }
        }
        visible
    }

    pub fn pick_vertex(
        &self,
        scene: &Scene,
        rect: egui::Rect,
        pos: egui::Pos2,
        preview: Preview<'_>,
    ) -> Option<(ObjectId, ComponentId)> {
        self.visible_vertices(scene, rect, preview)
            .into_iter()
            .filter(|(_, _, point, _)| point.distance(pos) <= 12.0)
            .min_by(|a, b| {
                a.2.distance(pos)
                    .total_cmp(&b.2.distance(pos))
                    .then(a.3.total_cmp(&b.3))
            })
            .map(|(object, vertex, _, _)| (object, vertex))
    }

    /// Screen-space edge picking uses the same projected editable topology as
    /// the wire overlay. It deliberately returns endpoint IDs rather than an
    /// array index so a later topology edit cannot retarget a selection.
    pub fn pick_edge(
        &self,
        scene: &Scene,
        rect: egui::Rect,
        pos: egui::Pos2,
        preview: Preview<'_>,
    ) -> Option<(ObjectId, EdgeRef)> {
        let mut best = (12.0_f32, f32::INFINITY);
        let mut hit = None;
        let camera = self.matrix(rect.aspect_ratio());
        for object in scene.objects().values().filter(|o| !o.hidden) {
            let model = object_matrix(object, scene.current_frame, preview).ok()?;
            for entry in object.mesh.edges().ok()? {
                let a = model.transform_point3(Vec3::from(
                    object.mesh.vertex(entry.edge.from).ok()?.position,
                ));
                let b = model
                    .transform_point3(Vec3::from(object.mesh.vertex(entry.edge.to).ok()?.position));
                let (Some(screen_a), Some(screen_b)) =
                    (self.project(a, rect), self.project(b, rect))
                else {
                    continue;
                };
                let segment = screen_b - screen_a;
                let t =
                    ((pos - screen_a).dot(segment) / segment.length_sq().max(1e-6)).clamp(0., 1.);
                let closest = screen_a + segment * t;
                let distance = pos.distance(closest);
                if distance > 12.0 || distance > best.0 + 0.01 {
                    continue;
                }
                // Perspective-correct interpolation locates the actual surface
                // point corresponding to the closest point on the screen line.
                let w_a = (camera * a.extend(1.)).w;
                let w_b = (camera * b.extend(1.)).w;
                let fraction = t * w_a / ((1. - t) * w_b + t * w_a);
                let point = a.lerp(b, fraction);
                let depth = point.distance(self.eye());
                if self
                    .pick_surface(scene, rect, closest, true, preview)
                    .is_some_and(|(_, _, surface)| {
                        surface.distance(self.eye()) + self.distance * 1e-4 + 1e-5 < depth
                    })
                {
                    continue;
                }
                if distance < best.0 - 0.01 || depth < best.1 {
                    best = (distance, depth);
                    hit = Some((object.id, entry.edge));
                }
            }
        }
        hit
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    color: [f32; 3],
    metallic: f32,
    roughness: f32,
    emission: [f32; 3],
    ambient_occlusion: f32,
    uv0: [f32; 2],
    has_uv0: f32,
    /// Material base-color alpha used by the bounded alpha-mask path.
    opacity: f32,
    normal_scale: f32,
    height_scale: f32,
    blend_mode: f32,
    transmission: f32,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    view_projection: [[f32; 4]; 4],
    eye: [f32; 4],
    light_positions: [[f32; 4]; ezee_core::MAX_POINT_LIGHTS],
    light_colors_intensity: [[f32; 4]; ezee_core::MAX_POINT_LIGHTS],
    light_count: [u32; 4],
    environment: [f32; 4],
}

fn scene_uniform(scene: &Scene, camera: &Camera, aspect: f32) -> Uniform {
    let mut light_positions = [[0.0; 4]; ezee_core::MAX_POINT_LIGHTS];
    let mut light_colors_intensity = [[0.0; 4]; ezee_core::MAX_POINT_LIGHTS];
    let mut light_count = 0;
    for (index, light) in scene
        .render_settings
        .lights
        .iter()
        .take(ezee_core::MAX_POINT_LIGHTS)
        .enumerate()
    {
        light_positions[index] = [light.position[0], light.position[1], light.position[2], 1.0];
        light_colors_intensity[index] = [
            light.color[0],
            light.color[1],
            light.color[2],
            light.intensity,
        ];
        light_count += 1;
    }
    Uniform {
        view_projection: camera.matrix(aspect).to_cols_array_2d(),
        eye: camera.eye().extend(1.0).to_array(),
        light_positions,
        light_colors_intensity,
        light_count: [light_count as u32, 0, 0, 0],
        environment: [
            scene.render_settings.environment[0],
            scene.render_settings.environment[1],
            scene.render_settings.environment[2],
            0.0,
        ],
    }
}

/// CPU-side reference for the constant-environment IBL approximation in
/// `viewport.wgsl`. Keeping this small mirror makes the material response
/// contract testable without requiring a native GPU; the shader remains the
/// production implementation used by the preview pipeline.
#[cfg(test)]
fn approximate_environment_ibl(
    albedo: Vec3,
    metallic: f32,
    roughness: f32,
    ambient_occlusion: f32,
    environment: Vec3,
    normal_view: f32,
) -> Vec3 {
    let metallic = metallic.clamp(0.0, 1.0);
    let roughness = roughness.max(0.045);
    let normal_view = normal_view.clamp(0.0, 1.0);
    let f0 = Vec3::splat(0.04).lerp(albedo, metallic);
    let fresnel = f0 + (Vec3::ONE - f0) * (1.0 - normal_view).powi(5);
    let diffuse = albedo * environment * (1.0 - metallic) * 0.5;
    let specular = fresnel * environment * (1.0 - 0.5 * roughness);
    (diffuse + specular) * ambient_occlusion.clamp(0.0, 1.0)
}

const RENDERED_PREVIEW_MAX_EDGE: u32 = 512;
const RENDERED_PREVIEW_IDLE_DELAY: Duration = Duration::from_millis(150);

/// One CPU snapshot is rendered at a time. A changed request cancels the old
/// snapshot and cannot publish its pixels into the current viewport.
struct PendingRenderedPreview {
    key: String,
    control: Arc<ezee_core::RenderControl>,
    receiver: mpsc::Receiver<ezee_core::Result<ezee_core::RenderImage>>,
}

#[derive(Default)]
struct RenderedPreview {
    desired: Option<String>,
    changed_at: Option<Instant>,
    pending: Option<PendingRenderedPreview>,
    completed: Option<(String, ezee_core::RenderImage)>,
    failed: Option<String>,
    status: String,
}

impl Drop for RenderedPreview {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl RenderedPreview {
    fn cancel(&mut self) {
        if let Some(pending) = &self.pending {
            pending.control.cancelled.store(true, Ordering::Relaxed);
        }
        self.desired = None;
        self.changed_at = None;
    }

    /// Drop all CPU preview state when the viewport GPU generation changes.
    /// The worker is asked to stop, and its receiver is dropped so a late
    /// result can never publish pixels into the new resource generation.
    fn reset_for_resource_rebuild(&mut self) {
        self.cancel();
        self.pending = None;
        self.completed = None;
        self.failed = None;
        self.status.clear();
    }

    fn poll(&mut self) {
        let result = self
            .pending
            .as_ref()
            .and_then(|pending| match pending.receiver.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err(ezee_core::EzeeError::InvalidArgument(
                        "Rendered preview worker stopped before returning an image".into(),
                    )))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            });
        let Some(result) = result else { return };
        let pending = self
            .pending
            .take()
            .expect("received pending preview result");
        if self.desired.as_deref() != Some(pending.key.as_str()) {
            return;
        }
        match result {
            Ok(image) => {
                self.completed = Some((pending.key, image));
                self.failed = None;
                self.status = "Rendered preview ready · CPU ray tracing".into();
            }
            Err(ezee_core::EzeeError::RenderCancelled) => {}
            Err(error) => {
                self.status = format!("Rendered preview failed: {error}");
                self.failed = Some(pending.key);
            }
        }
    }

    fn update(
        &mut self,
        scene: &Scene,
        camera: &Camera,
        size: [u32; 2],
        now: Instant,
    ) -> ezee_core::Result<Option<&ezee_core::RenderImage>> {
        let settings = rendered_preview_settings(scene, camera, size);
        let projection = rendered_preview_projection(camera);
        let key = rendered_preview_key(scene, &settings, size, projection)?;
        if self.desired.as_ref() != Some(&key) {
            if let Some(pending) = &self.pending {
                pending.control.cancelled.store(true, Ordering::Relaxed);
            }
            self.desired = Some(key.clone());
            self.changed_at = Some(now);
            self.failed = None;
            self.status = "Rendered preview waiting for the view to settle".into();
        }
        self.poll();
        if self
            .completed
            .as_ref()
            .is_some_and(|(cached, _)| cached == &key)
        {
            return Ok(self.completed.as_ref().map(|(_, image)| image));
        }
        if self.pending.is_none()
            && self.failed.as_ref() != Some(&key)
            && self.changed_at.is_some_and(|changed| {
                now.saturating_duration_since(changed) >= RENDERED_PREVIEW_IDLE_DELAY
            })
        {
            let snapshot = scene.clone();
            let frame = scene.current_frame;
            let worker_projection = projection;
            let control = Arc::new(ezee_core::RenderControl::default());
            let worker_control = Arc::clone(&control);
            let (sender, receiver) = mpsc::channel();
            std::thread::Builder::new()
                .name("ezee-viewport-render".into())
                .spawn(move || {
                    let result = ezee_core::render_with_projection_at(
                        &snapshot,
                        &settings,
                        frame,
                        &worker_control,
                        worker_projection,
                    )
                    .map(|mut image| {
                        if [image.width, image.height] != size {
                            let source =
                                image::RgbaImage::from_raw(image.width, image.height, image.pixels)
                                    .expect("renderer returns one RGBA texel per pixel");
                            image.pixels = image::imageops::resize(
                                &source,
                                size[0],
                                size[1],
                                image::imageops::FilterType::Triangle,
                            )
                            .into_raw();
                            image.width = size[0];
                            image.height = size[1];
                        }
                        image
                    });
                    let _ = sender.send(result);
                })
                .map_err(|error| {
                    ezee_core::EzeeError::InvalidArgument(format!(
                        "Could not start the rendered preview worker: {error}"
                    ))
                })?;
            self.pending = Some(PendingRenderedPreview {
                key,
                control,
                receiver,
            });
            self.status = "Rendered preview tracing · material preview shown while working".into();
        }
        Ok(None)
    }
}

fn rendered_preview_settings(
    scene: &Scene,
    camera: &Camera,
    size: [u32; 2],
) -> ezee_core::RenderSettings {
    let mut settings = scene.render_settings.clone();
    let scale = (RENDERED_PREVIEW_MAX_EDGE as f64 / f64::from(size[0].max(size[1]))).min(1.0);
    settings.width = (f64::from(size[0]) * scale).round().max(1.0) as u32;
    settings.height = (f64::from(size[1]) * scale).round().max(1.0) as u32;
    settings.samples = settings.samples.clamp(1, 8);
    settings.camera = ezee_core::RenderCamera {
        position: camera.eye().to_array(),
        target: camera.target.to_array(),
        up: camera.view_up().to_array(),
        fov_degrees: 45.0,
        ..settings.camera.clone()
    };
    settings
}

fn rendered_preview_key(
    scene: &Scene,
    settings: &ezee_core::RenderSettings,
    size: [u32; 2],
    projection: ezee_core::RenderProjection,
) -> ezee_core::Result<String> {
    // JSON preserves exact floating-point inputs instead of rounding camera
    // coordinates; tiny dolly changes must invalidate an otherwise idle view.
    Ok(format!(
        "{}:{}:{}:{}:{}",
        scene.digest()?,
        scene.current_frame.to_bits(),
        serde_json::to_string(settings).map_err(|error| {
            ezee_core::EzeeError::InvalidArgument(format!("Invalid preview settings: {error}"))
        })?,
        serde_json::to_string(&size).expect("fixed integer pair serializes"),
        serde_json::to_string(&projection).map_err(|error| {
            ezee_core::EzeeError::InvalidArgument(format!("Invalid preview projection: {error}"))
        })?,
    ))
}

fn rendered_preview_projection(camera: &Camera) -> ezee_core::RenderProjection {
    if camera.orthographic {
        ezee_core::RenderProjection::Orthographic {
            vertical_span: 2.0 * camera.distance * (45_f32.to_radians() * 0.5).tan(),
        }
    } else {
        ezee_core::RenderProjection::Perspective
    }
}

struct ViewportGpuResources {
    textures: crate::texture_cache::TextureCache,
    pipeline: wgpu::RenderPipeline,
    blend_pipeline: wgpu::RenderPipeline,
    solid_pipeline: wgpu::RenderPipeline,
    orientation_pipeline: wgpu::RenderPipeline,
    xray_pipeline: wgpu::RenderPipeline,
    lines: wgpu::RenderPipeline,
    cavity_lines: wgpu::RenderPipeline,
    normal_xray_lines: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    bind_layout: wgpu::BindGroupLayout,
    shadows: Shadows,
    meshes: MeshCache,
    color: wgpu::Texture,
    depth: wgpu::Texture,
}

impl ViewportGpuResources {
    fn new(state: &egui_wgpu::RenderState, shadows_supported: bool, size: [u32; 2]) -> Self {
        let device = &state.device;
        let textures = crate::texture_cache::TextureCache::new(device, &state.queue);
        let visibility_shader = if shadows_supported {
            include_str!("shadows.wgsl")
        } else {
            "fn light_transmittance(o: vec3<f32>, d: vec3<f32>, limit: f32) -> f32 { return 1.0; }"
        };
        let shader_source = format!("{}\n{}", include_str!("viewport.wgsl"), visibility_shader);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("EZEE PBR viewport"),
            source: wgpu::ShaderSource::Wgsl(shader_source.into()),
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera"),
            size: std::mem::size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadows = Shadows::new(device, shadows_supported);
        let mut layout_entries = vec![wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }];
        for binding in (1..=2).filter(|_| shadows_supported) {
            layout_entries.push(wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            });
        }
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("camera and shadow BVH layout"),
            entries: &layout_entries,
        });
        let mut entries = shadows.entries();
        entries.push(wgpu::BindGroupEntry {
            binding: 0,
            resource: uniform.as_entire_binding(),
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("camera"),
            layout: &bind_layout,
            entries: &entries,
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("viewport"),
            bind_group_layouts: &[&bind_layout, &textures.layout],
            push_constant_ranges: &[],
        });
        let make_pipeline = |topology,
                             entry: &str,
                             write_depth,
                             blend: Option<wgpu::BlendState>,
                             depth_compare: wgpu::CompareFunction| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<Vertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![
                            0=>Float32x3,1=>Float32x3,2=>Float32x3,3=>Float32,
                            4=>Float32,5=>Float32x3,6=>Float32,7=>Float32x2,8=>Float32,9=>Float32,
                            10=>Float32,11=>Float32,12=>Float32,13=>Float32
                        ],
                    }],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8UnormSrgb,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: write_depth,
                    depth_compare,
                    stencil: Default::default(),
                    bias: if write_depth {
                        wgpu::DepthBiasState {
                            constant: 2,
                            slope_scale: 1.0,
                            clamp: 0.0,
                        }
                    } else {
                        Default::default()
                    },
                }),
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        };
        let pipeline = make_pipeline(
            wgpu::PrimitiveTopology::TriangleList,
            "fs_pbr",
            true,
            None,
            wgpu::CompareFunction::LessEqual,
        );
        let blend_pipeline = make_pipeline(
            wgpu::PrimitiveTopology::TriangleList,
            "fs_pbr_blend",
            false,
            Some(wgpu::BlendState::ALPHA_BLENDING),
            wgpu::CompareFunction::LessEqual,
        );
        let solid_pipeline = make_pipeline(
            wgpu::PrimitiveTopology::TriangleList,
            "fs_solid",
            true,
            None,
            wgpu::CompareFunction::LessEqual,
        );
        let orientation_pipeline = make_pipeline(
            wgpu::PrimitiveTopology::TriangleList,
            "fs_face_orientation",
            true,
            None,
            wgpu::CompareFunction::LessEqual,
        );
        let xray_pipeline = make_pipeline(
            wgpu::PrimitiveTopology::TriangleList,
            "fs_xray",
            false,
            Some(wgpu::BlendState::ALPHA_BLENDING),
            wgpu::CompareFunction::Always,
        );
        let lines = make_pipeline(
            wgpu::PrimitiveTopology::LineList,
            "fs_line",
            false,
            None,
            wgpu::CompareFunction::LessEqual,
        );
        let cavity_lines = make_pipeline(
            wgpu::PrimitiveTopology::LineList,
            "fs_cavity",
            false,
            None,
            wgpu::CompareFunction::LessEqual,
        );
        let normal_xray_lines = make_pipeline(
            wgpu::PrimitiveTopology::LineList,
            "fs_line",
            false,
            None,
            wgpu::CompareFunction::Always,
        );
        let (color, depth) = targets(device, size);
        let meshes = MeshCache::new(device);
        Self {
            textures,
            pipeline,
            blend_pipeline,
            solid_pipeline,
            orientation_pipeline,
            xray_pipeline,
            lines,
            cavity_lines,
            normal_xray_lines,
            uniform,
            bind_group,
            bind_layout,
            shadows,
            meshes,
            color,
            depth,
        }
    }
}

pub struct Viewport {
    pub textures: crate::texture_cache::TextureCache,
    pub shadows_supported: bool,
    /// Session-local viewport guides; this state is intentionally not part of
    /// the ezee-core scene or project serialization.
    pub overlays: ViewportOverlays,
    pub normals: ViewportNormalDiagnostics,
    /// Session-local shading mode; defaults to the PBR material preview.
    pub display_mode: ViewportDisplayMode,
    /// Session-local visual effects; defaults to disabled.
    pub effects: ViewportEffects,
    state: egui_wgpu::RenderState,
    pipeline: wgpu::RenderPipeline,
    blend_pipeline: wgpu::RenderPipeline,
    solid_pipeline: wgpu::RenderPipeline,
    orientation_pipeline: wgpu::RenderPipeline,
    xray_pipeline: wgpu::RenderPipeline,
    lines: wgpu::RenderPipeline,
    cavity_lines: wgpu::RenderPipeline,
    normal_xray_lines: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    bind_layout: wgpu::BindGroupLayout,
    shadows: Shadows,
    meshes: MeshCache,
    color: wgpu::Texture,
    depth: wgpu::Texture,
    size: [u32; 2],
    rendered_preview: RenderedPreview,
    preselection: PreselectionState,
    pub texture: egui::TextureId,
    gpu_status: ViewportGpuStatus,
    resource_epoch: u64,
}

impl Viewport {
    pub fn normal_diagnostics_status(&self) -> Option<&str> {
        self.normals
            .enabled()
            .then_some(self.meshes.normal_status.as_str())
    }
    pub fn shadow_fallback_reason(&self) -> Option<&str> {
        self.shadows.fallback_reason.as_deref()
    }
    /// Human-visible status for the asynchronous mode and its explicit
    /// material-preview fallbacks. It is session state and never a command.
    pub fn rendered_preview_status(
        &self,
        _camera: &Camera,
        transform_preview_active: bool,
        source_cage: bool,
    ) -> Option<&str> {
        if self.display_mode != ViewportDisplayMode::RenderedPreview {
            return None;
        }
        if source_cage || transform_preview_active {
            Some("Rendered preview: finish component/transform editing · material preview shown")
        } else if self.normals.enabled() {
            Some("Rendered preview: disable normal diagnostics to trace · material preview shown")
        } else if self.effects.xray || self.effects.cavity {
            Some("Rendered preview: disable X-ray and cavity effects to trace · material preview shown")
        } else if self.rendered_preview.status.is_empty() {
            Some("Rendered preview waiting for the view to settle")
        } else {
            Some(&self.rendered_preview.status)
        }
    }

    /// The parent UI should request another frame while a snapshot is waiting
    /// or running, so a completed render appears without extra mouse input.
    pub fn rendered_preview_needs_repaint(&self) -> bool {
        self.display_mode == ViewportDisplayMode::RenderedPreview
            && self.rendered_preview.desired.is_some()
            && (self.rendered_preview.pending.is_some()
                || (self.rendered_preview.failed.is_none()
                    && self.rendered_preview.completed.as_ref().map(|(key, _)| key)
                        != self.rendered_preview.desired.as_ref()))
    }

    /// Return the current health of viewport-owned GPU resources.
    #[allow(dead_code)]
    pub fn gpu_status(&self) -> ViewportGpuStatus {
        self.gpu_status
    }

    /// Monotonically increasing generation for disposable viewport resources.
    /// A host can use this to discard work captured against an older device
    /// generation without touching the scene or command history.
    #[allow(dead_code)]
    pub fn resource_epoch(&self) -> u64 {
        self.resource_epoch
    }

    /// Queue an idempotent reset of viewport-owned GPU resources.
    ///
    /// The reset is deliberately applied at the beginning of `render`, where
    /// the viewport already has a valid `RenderState` and can refresh the
    /// registered egui texture atomically. Calling this repeatedly before a
    /// frame coalesces into one bounded rebuild.
    #[allow(dead_code)]
    pub fn request_resource_rebuild(&mut self, reason: ViewportRecoveryReason) {
        if !matches!(self.gpu_status, ViewportGpuStatus::RebuildPending { .. }) {
            self.gpu_status = ViewportGpuStatus::RebuildPending { reason };
        }
    }

    /// Install a replacement `RenderState` after the host recreates an
    /// adapter/device. `egui_wgpu` does not retain the instance and device
    /// descriptor needed to request a replacement itself, so the host owns
    /// that asynchronous operation and hands the fresh state back here.
    ///
    /// Every viewport-owned resource is rebuilt against the replacement
    /// device, including the native egui texture registration. Scene/history
    /// and session-only viewport state remain intact.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "Recovery hook for a replacement device supplied by the host"
        )
    )]
    pub fn replace_render_state(&mut self, state: egui_wgpu::RenderState) {
        let shadows_supported = state.device.limits().max_storage_buffers_per_shader_stage >= 2
            && state
                .adapter
                .get_downlevel_capabilities()
                .flags
                .contains(wgpu::DownlevelFlags::FRAGMENT_STORAGE);
        let resources = ViewportGpuResources::new(&state, shadows_supported, self.size);
        let texture = state.renderer.write().register_native_texture(
            &state.device,
            &resources.color.create_view(&Default::default()),
            wgpu::FilterMode::Linear,
        );
        self.state = state;
        self.textures = resources.textures;
        self.shadows_supported = shadows_supported;
        self.pipeline = resources.pipeline;
        self.blend_pipeline = resources.blend_pipeline;
        self.solid_pipeline = resources.solid_pipeline;
        self.orientation_pipeline = resources.orientation_pipeline;
        self.xray_pipeline = resources.xray_pipeline;
        self.lines = resources.lines;
        self.cavity_lines = resources.cavity_lines;
        self.normal_xray_lines = resources.normal_xray_lines;
        self.uniform = resources.uniform;
        self.bind_group = resources.bind_group;
        self.bind_layout = resources.bind_layout;
        self.shadows = resources.shadows;
        self.meshes = resources.meshes;
        self.color = resources.color;
        self.depth = resources.depth;
        self.texture = texture;
        self.rendered_preview.reset_for_resource_rebuild();
        self.resource_epoch = self.resource_epoch.wrapping_add(1);
        self.gpu_status = ViewportGpuStatus::Ready;
    }

    /// Set a session-local hover candidate. This only changes viewport
    /// feedback; it never executes a scene command or creates history.
    pub fn set_preselection(&mut self, scene: &Scene, camera: &Camera, target: PreselectionTarget) {
        self.preselection.set_target(scene, camera, target);
    }

    pub fn reject_preselection(
        &mut self,
        scene: &Scene,
        camera: &Camera,
        reason: PreselectionRejectReason,
    ) {
        self.preselection.reject(scene, camera, reason);
    }

    pub fn clear_preselection(&mut self) {
        self.preselection.clear();
    }

    /// Read the candidate after invalidating targets made stale by a document
    /// revision, project replacement, or camera/clipping change.
    pub fn preselection_target(
        &mut self,
        scene: &Scene,
        camera: &Camera,
    ) -> Option<PreselectionTarget> {
        self.preselection.validate(scene, camera);
        self.preselection.target()
    }

    pub fn preselection_status(&mut self, scene: &Scene, camera: &Camera) -> Option<&'static str> {
        self.preselection.validate(scene, camera);
        self.preselection.status()
    }

    pub(crate) fn active_vertex_for(
        &self,
        object: ezee_core::ObjectId,
    ) -> Option<ezee_core::ComponentId> {
        self.meshes.active_vertex_for(object)
    }

    pub fn new(state: egui_wgpu::RenderState) -> Self {
        let supported = state.device.limits().max_storage_buffers_per_shader_stage >= 2
            && state
                .adapter
                .get_downlevel_capabilities()
                .flags
                .contains(wgpu::DownlevelFlags::FRAGMENT_STORAGE);
        Self::with_shadow_support(state, supported)
    }

    fn with_shadow_support(state: egui_wgpu::RenderState, shadows_supported: bool) -> Self {
        let resources = ViewportGpuResources::new(&state, shadows_supported, [1, 1]);
        let texture = state.renderer.write().register_native_texture(
            &state.device,
            &resources.color.create_view(&Default::default()),
            wgpu::FilterMode::Linear,
        );
        Self {
            textures: resources.textures,
            shadows_supported,
            overlays: ViewportOverlays::default(),
            normals: ViewportNormalDiagnostics::default(),
            display_mode: ViewportDisplayMode::default(),
            effects: ViewportEffects::default(),
            state,
            pipeline: resources.pipeline,
            blend_pipeline: resources.blend_pipeline,
            solid_pipeline: resources.solid_pipeline,
            orientation_pipeline: resources.orientation_pipeline,
            xray_pipeline: resources.xray_pipeline,
            lines: resources.lines,
            cavity_lines: resources.cavity_lines,
            normal_xray_lines: resources.normal_xray_lines,
            uniform: resources.uniform,
            bind_group: resources.bind_group,
            bind_layout: resources.bind_layout,
            shadows: resources.shadows,
            meshes: resources.meshes,
            color: resources.color,
            depth: resources.depth,
            size: [1, 1],
            rendered_preview: RenderedPreview::default(),
            preselection: PreselectionState::default(),
            texture,
            gpu_status: ViewportGpuStatus::Ready,
            resource_epoch: 0,
        }
    }

    fn rebuild_gpu_resources(&mut self, _reason: ViewportRecoveryReason) {
        let resources = ViewportGpuResources::new(&self.state, self.shadows_supported, self.size);
        self.state
            .renderer
            .write()
            .update_egui_texture_from_wgpu_texture(
                &self.state.device,
                &resources.color.create_view(&Default::default()),
                wgpu::FilterMode::Linear,
                self.texture,
            );
        self.textures = resources.textures;
        self.pipeline = resources.pipeline;
        self.blend_pipeline = resources.blend_pipeline;
        self.solid_pipeline = resources.solid_pipeline;
        self.orientation_pipeline = resources.orientation_pipeline;
        self.xray_pipeline = resources.xray_pipeline;
        self.lines = resources.lines;
        self.cavity_lines = resources.cavity_lines;
        self.normal_xray_lines = resources.normal_xray_lines;
        self.uniform = resources.uniform;
        self.bind_group = resources.bind_group;
        self.bind_layout = resources.bind_layout;
        self.shadows = resources.shadows;
        self.meshes = resources.meshes;
        self.color = resources.color;
        self.depth = resources.depth;
        self.rendered_preview.reset_for_resource_rebuild();
        self.resource_epoch = self.resource_epoch.wrapping_add(1);
        self.gpu_status = ViewportGpuStatus::Ready;
    }

    #[cfg(test)]
    pub fn render(
        &mut self,
        scene: &Scene,
        camera: &Camera,
        size: [u32; 2],
        preview: Option<(ObjectId, &ezee_core::Transform)>,
        source_cage: bool,
    ) -> ezee_core::Result<()> {
        self.render_with_pending_transform(scene, camera, size, preview, source_cage, false)
    }

    /// A disposable scene carries Boolean-dependent transform previews without
    /// a matrix override. Keep CPU tracing paused until that edit is committed.
    pub fn render_with_pending_transform(
        &mut self,
        scene: &Scene,
        camera: &Camera,
        size: [u32; 2],
        preview: Option<(ObjectId, &ezee_core::Transform)>,
        source_cage: bool,
        pending_scene_transform: bool,
    ) -> ezee_core::Result<()> {
        if let ViewportGpuStatus::RebuildPending { reason } = self.gpu_status {
            self.rebuild_gpu_resources(reason);
        }
        let size = [size[0].clamp(1, 4096), size[1].clamp(1, 4096)];
        let preselection = self.preselection_target(scene, camera);
        {
            let device = &self.state.device;
            let textures_changed = self.textures.update(device, &self.state.queue, scene);
            if size != self.size {
                let (color, depth) = targets(device, size);
                self.state
                    .renderer
                    .write()
                    .update_egui_texture_from_wgpu_texture(
                        device,
                        &color.create_view(&Default::default()),
                        wgpu::FilterMode::Linear,
                        self.texture,
                    );
                self.color = color;
                self.depth = depth;
                self.size = size;
            }
            self.meshes.update(
                device,
                scene,
                preview,
                source_cage,
                self.shadows_supported,
                preselection,
            )?;
            self.meshes.update_normals(device, self.normals)?;
            if self.meshes.shadows_dirty || textures_changed {
                if self.shadows.update(
                    device,
                    self.meshes.shadow_triangles(),
                    &self.textures.shadow_alpha,
                )? {
                    let mut entries = self.shadows.entries();
                    entries.push(wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.uniform.as_entire_binding(),
                    });
                    self.bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("camera and shadow BVH"),
                        layout: &self.bind_layout,
                        entries: &entries,
                    });
                }
                self.meshes.shadows_dirty = false;
            }
        }
        let mut uniform = scene_uniform(scene, camera, size[0] as f32 / size[1] as f32);
        uniform.light_count[1] = self.shadows.node_count;
        self.state
            .queue
            .write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
        let rendered_image = if self.display_mode == ViewportDisplayMode::RenderedPreview
            && preview.is_none()
            && !pending_scene_transform
            && !source_cage
            && !self.effects.xray
            && !self.effects.cavity
            && !self.normals.enabled()
        {
            self.rendered_preview
                .update(scene, camera, size, Instant::now())?
        } else {
            self.rendered_preview.cancel();
            None
        };
        if let Some(image) = rendered_image {
            self.state.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.color,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &image.pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * image.width),
                    rows_per_image: Some(image.height),
                },
                wgpu::Extent3d {
                    width: image.width,
                    height: image.height,
                    depth_or_array_layers: 1,
                },
            );
            // A traced frame contains the renderer's final surfaces. Drawing
            // source-cage topology without its traced depth would reveal back
            // edges, so the clean render is presented without GPU guides.
            return Ok(());
        }
        let device = &self.state.device;
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("viewport"),
        });
        let color = self.color.create_view(&Default::default());
        let depth = self.depth.create_view(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("viewport"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.017,
                            g: 0.022,
                            b: 0.032,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            if self.display_mode != ViewportDisplayMode::Wireframe {
                let pipeline = if self.display_mode == ViewportDisplayMode::FaceOrientation {
                    // Winding diagnostics remain depth-tested and opaque even
                    // when the session's X-ray preference is enabled.
                    &self.orientation_pipeline
                } else if self.effects.xray {
                    &self.xray_pipeline
                } else {
                    match self.display_mode {
                        ViewportDisplayMode::Solid => &self.solid_pipeline,
                        ViewportDisplayMode::FaceOrientation => &self.orientation_pipeline,
                        ViewportDisplayMode::MaterialPreview
                        | ViewportDisplayMode::RenderedPreview
                        | ViewportDisplayMode::Wireframe => &self.pipeline,
                    }
                };
                pass.set_pipeline(pipeline);
                for (buffer, vertices, material) in self.meshes.material_draws() {
                    pass.set_bind_group(1, self.textures.binding(material), &[]);
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(vertices, 0..1);
                }
                // Composite blended triangles back-to-front after opaque
                // depth. Camera-only sorting reuses cached vertex ranges and
                // each triangle's resolved material (including face slots).
                if matches!(
                    self.display_mode,
                    ViewportDisplayMode::MaterialPreview | ViewportDisplayMode::RenderedPreview
                ) && !self.effects.xray
                {
                    pass.set_pipeline(&self.blend_pipeline);
                    let eye = camera.eye();
                    let forward = (camera.target - eye).normalize_or_zero();
                    for (buffer, vertices, material) in self.meshes.blended_draws(eye, forward) {
                        pass.set_bind_group(1, self.textures.binding(material), &[]);
                        pass.set_vertex_buffer(0, buffer.slice(..));
                        pass.draw(vertices, 0..1);
                    }
                }
            }
            pass.set_pipeline(&self.lines);
            pass.set_bind_group(1, self.textures.binding(None), &[]);
            for (buffer, count) in self.meshes.line_draws(self.overlays) {
                pass.set_vertex_buffer(0, buffer.slice(..));
                pass.draw(0..count, 0..1);
            }
            if self.effects.cavity {
                pass.set_pipeline(&self.cavity_lines);
                for (buffer, count) in self.meshes.object_line_draws() {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..count, 0..1);
                }
            }
            if self.normals.enabled() {
                pass.set_pipeline(if self.normals.xray {
                    &self.normal_xray_lines
                } else {
                    &self.lines
                });
                for (buffer, count) in self.meshes.normal_draws() {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..count, 0..1);
                }
            }
        }
        self.state.queue.submit([encoder.finish()]);
        Ok(())
    }
}

fn targets(device: &wgpu::Device, size: [u32; 2]) -> (wgpu::Texture, wgpu::Texture) {
    let make = |format, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("viewport target"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    };
    (
        make(
            wgpu::TextureFormat::Rgba8UnormSrgb,
            wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
        ),
        make(
            wgpu::TextureFormat::Depth32Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preselection_is_session_only_and_reports_stale_camera_or_hidden_targets() {
        let mut scene = Scene::default();
        scene
            .execute(ezee_core::Command::CreateCube {
                name: "Hover cube".into(),
                size: 2.0,
            })
            .unwrap();
        let camera = Camera::default();
        let digest = scene.digest().unwrap();
        let revision = scene.revision;
        let mut state = PreselectionState::default();
        state.set_target(
            &scene,
            &camera,
            PreselectionTarget {
                object: ObjectId(1),
                element: PreselectionElement::Face(ComponentId(10)),
            },
        );
        assert_eq!(state.target().unwrap().object, ObjectId(1));
        assert_eq!(state.status(), Some("Face preselected"));
        assert_eq!(scene.digest().unwrap(), digest);
        assert_eq!(scene.revision, revision);

        let mut moved = camera.clone();
        moved.zoom(20.0);
        state.validate(&scene, &moved);
        assert_eq!(state.target(), None);
        assert_eq!(
            state.rejection(),
            Some(PreselectionRejectReason::StaleViewport)
        );

        scene
            .execute(ezee_core::Command::Hide {
                object_id: ObjectId(1),
                hidden: true,
            })
            .unwrap();
        state.set_target(
            &scene,
            &camera,
            PreselectionTarget {
                object: ObjectId(1),
                element: PreselectionElement::Object,
            },
        );
        assert_eq!(state.target(), None);
        assert_eq!(
            state.status(),
            Some(PreselectionRejectReason::HiddenObject.message())
        );
    }

    #[test]
    fn preselection_target_types_and_rejection_messages_are_deterministic() {
        assert_eq!(
            PreselectionRejectReason::InactiveObject.message(),
            "Component belongs to a non-active object"
        );
        assert_eq!(
            PreselectionRejectReason::EditingBlocked.message(),
            "Selection is unavailable while an edit is pending"
        );
        assert_eq!(
            PreselectionRejectReason::NoHit.message(),
            "No selectable component under the pointer"
        );
        let edge = EdgeRef::new(ComponentId(1), ComponentId(2)).unwrap();
        assert_ne!(
            PreselectionTarget {
                object: ObjectId(1),
                element: PreselectionElement::Edge(edge),
            },
            PreselectionTarget {
                object: ObjectId(1),
                element: PreselectionElement::Vertex(ComponentId(1)),
            }
        );
    }

    #[test]
    fn camera_pick_hits_cube_and_misses_empty_space() {
        let mut scene = Scene::default();
        scene
            .execute(ezee_core::Command::CreateCube {
                name: "Cube".into(),
                size: 2.0,
            })
            .unwrap();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        assert_eq!(
            Camera::default()
                .pick(&scene, rect, rect.center(), None)
                .unwrap()
                .0,
            ObjectId(1)
        );
        assert!(Camera::default()
            .pick(&scene, rect, egui::pos2(1.0, 1.0), None)
            .is_none());
    }

    #[test]
    fn edge_picking_hits_visible_edges_and_rejects_occluded_edges() {
        let mut scene = Scene::default();
        scene
            .execute(ezee_core::Command::CreateCube {
                name: "cube".into(),
                size: 2.,
            })
            .unwrap();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 600.));
        let camera = Camera {
            yaw: 0.,
            pitch: 0.,
            ..Camera::default()
        };
        let visible = camera.project(Vec3::new(1., 0., 1.), rect).unwrap();
        let hidden = camera.project(Vec3::new(-1., 0., 1.), rect).unwrap();
        assert_eq!(
            camera.pick_edge(&scene, rect, visible, None),
            Some((
                ObjectId(1),
                EdgeRef::new(ComponentId(6), ComponentId(7)).unwrap()
            ))
        );
        assert!(camera.pick_edge(&scene, rect, hidden, None).is_none());
        assert!(camera
            .pick_edge(&scene, rect, rect.center(), None)
            .is_none());
        assert!(camera.pick_edge(&scene, rect, rect.min, None).is_none());
        scene
            .execute(ezee_core::Command::Hide {
                object_id: ObjectId(1),
                hidden: true,
            })
            .unwrap();
        assert!(camera.pick_edge(&scene, rect, visible, None).is_none());
    }

    #[test]
    fn vertex_picking_matches_visible_markers_and_rejects_occluded_or_hidden_vertices() {
        let mut scene = Scene::default();
        scene
            .execute(ezee_core::Command::CreateCube {
                name: "Cube".into(),
                size: 2.0,
            })
            .unwrap();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 600.));
        let camera = Camera {
            yaw: 0.0,
            pitch: 0.0,
            ..Camera::default()
        };
        let visible = camera.project(Vec3::new(1., 1., 1.), rect).unwrap();
        let hidden = camera.project(Vec3::new(-1., 1., 1.), rect).unwrap();
        assert_eq!(
            camera.pick_vertex(&scene, rect, visible, None),
            Some((ObjectId(1), ComponentId(7)))
        );
        assert!(camera.pick_vertex(&scene, rect, hidden, None).is_none());
        assert!(camera
            .pick_vertex(&scene, rect, rect.center(), None)
            .is_none());
        assert!(!camera
            .visible_vertices(&scene, rect, None)
            .iter()
            .any(|(_, v, _, _)| *v == ComponentId(8)));
        let transform = ezee_core::Transform {
            translation: [0., 0., 2.],
            rotation_degrees: [0., 0., 12.],
            scale: [2., 1., 1.],
        };
        scene
            .execute(ezee_core::Command::Transform {
                object_id: ObjectId(1),
                transform: transform.clone(),
            })
            .unwrap();
        let camera = Camera {
            target: Vec3::new(0., 0., 2.),
            ..camera
        };
        let point = transform.matrix().transform_point3(Vec3::new(1., 1., 1.));
        let pos = camera.project(point, rect).unwrap();
        assert_eq!(
            camera.pick_vertex(&scene, rect, pos, None),
            Some((ObjectId(1), ComponentId(7)))
        );
        scene
            .execute(ezee_core::Command::Hide {
                object_id: ObjectId(1),
                hidden: true,
            })
            .unwrap();
        assert!(camera.pick_vertex(&scene, rect, pos, None).is_none());
    }

    #[test]
    fn cut_edges_remain_pickable_after_object_transform() {
        let mut scene = Scene::default();
        scene
            .execute(ezee_core::Command::CreateCube {
                name: "cube".into(),
                size: 2.,
            })
            .unwrap();
        scene
            .execute(ezee_core::Command::LoopCut {
                object_id: ObjectId(1),
                edge: EdgeRef::new(ComponentId(1), ComponentId(5)).unwrap(),
                position: 0.5,
            })
            .unwrap();
        let transform = ezee_core::Transform {
            translation: [0., 0., 2.],
            scale: [2., 1., 1.],
            ..Default::default()
        };
        scene
            .execute(ezee_core::Command::Transform {
                object_id: ObjectId(1),
                transform: transform.clone(),
            })
            .unwrap();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 600.));
        let camera = Camera {
            target: Vec3::new(0., 0., 2.),
            yaw: 0.,
            pitch: 0.,
            ..Camera::default()
        };
        let selected = scene
            .selection()
            .edges
            .iter()
            .find(|edge| {
                let mesh = &scene.object(ObjectId(1)).unwrap().mesh;
                mesh.vertex(edge.from).unwrap().position[0] == 1.
                    && mesh.vertex(edge.to).unwrap().position[0] == 1.
            })
            .unwrap();
        let pos = camera
            .project(
                transform.matrix().transform_point3(Vec3::new(1., 0., 0.)),
                rect,
            )
            .unwrap();
        assert_eq!(
            camera.pick_edge(&scene, rect, pos, None),
            Some((ObjectId(1), *selected))
        );
    }

    #[test]
    fn framing_uses_the_current_animation_frame_and_evaluated_shape() {
        use ezee_core::{Interpolation, TransformKeyframe};
        let mut scene = Scene::default();
        scene
            .execute(ezee_core::Command::CreateCube {
                name: "Animated frame target".into(),
                size: 2.0,
            })
            .unwrap();
        scene
            .execute(ezee_core::Command::SetTransformKeyframe {
                object_id: ObjectId(1),
                keyframe: TransformKeyframe {
                    frame: 0.0,
                    transform: ezee_core::Transform::default(),
                    interpolation: Interpolation::Linear,
                },
            })
            .unwrap();
        scene
            .execute(ezee_core::Command::SetTransformKeyframe {
                object_id: ObjectId(1),
                keyframe: TransformKeyframe {
                    frame: 10.0,
                    transform: ezee_core::Transform {
                        translation: [10.0, 0.0, 0.0],
                        ..Default::default()
                    },
                    interpolation: Interpolation::Linear,
                },
            })
            .unwrap();
        scene
            .execute(ezee_core::Command::SetFrame { frame: 5.0 })
            .unwrap();
        let mut camera = Camera::default();
        assert!(camera.frame_scene(&scene, false, None).unwrap());
        assert!((camera.target.x - 5.0).abs() < 1.0e-5);
        assert!((camera.distance - 6.928203).abs() < 1.0e-4);
        scene
            .execute(ezee_core::Command::AddShapeKey {
                object_id: ObjectId(1),
                name: "Lift whole mesh".into(),
            })
            .unwrap();
        let shape_key_id = scene.object(ObjectId(1)).unwrap().shape_keys[0].id;
        let vertices = scene
            .object(ObjectId(1))
            .unwrap()
            .mesh
            .vertices
            .iter()
            .map(|vertex| ezee_core::ShapeKeyVertex {
                vertex_id: vertex.id,
                position: [
                    vertex.position[0],
                    vertex.position[1],
                    vertex.position[2] + 4.0,
                ],
            })
            .collect();
        scene
            .execute(ezee_core::Command::SetShapeKeyVertices {
                object_id: ObjectId(1),
                shape_key_id,
                vertices,
            })
            .unwrap();
        for (frame, weight) in [(0.0, 0.0), (10.0, 1.0)] {
            scene
                .execute(ezee_core::Command::SetShapeKeyKeyframe {
                    object_id: ObjectId(1),
                    shape_key_id,
                    frame,
                    weight,
                    interpolation: Interpolation::Linear,
                })
                .unwrap();
        }
        let before = scene.summary().unwrap();
        assert!(camera.frame_scene(&scene, false, None).unwrap());
        assert_eq!(camera.target, Vec3::new(5.0, 0.0, 2.0));
        assert!(camera.frame_scene(&scene, true, None).unwrap());
        assert_eq!(camera.target, Vec3::new(5.0, 0.0, 0.0));
        let preview = Transform {
            translation: [20.0, 2.0, 0.0],
            ..Default::default()
        };
        assert!(camera
            .frame_scene(&scene, false, Some((ObjectId(1), &preview)))
            .unwrap());
        assert_eq!(camera.target, Vec3::new(20.0, 2.0, 2.0));
        assert_eq!(
            scene.summary().unwrap(),
            before,
            "framing must not commit any preview or history"
        );
        scene
            .execute(ezee_core::Command::Hide {
                object_id: ObjectId(1),
                hidden: true,
            })
            .unwrap();
        assert!(!camera.frame_scene(&scene, false, None).unwrap());
        assert_eq!(camera.target, Vec3::new(20.0, 2.0, 2.0));
        assert!(!camera.frame_scene(&Scene::default(), false, None).unwrap());
    }

    #[test]
    fn frame_all_uses_every_visible_object_and_ignores_hidden_objects() {
        let mut scene = Scene::default();
        scene
            .execute(ezee_core::Command::CreateCube {
                name: "Near".into(),
                size: 2.0,
            })
            .unwrap();
        scene
            .execute(ezee_core::Command::CreateCube {
                name: "Far".into(),
                size: 4.0,
            })
            .unwrap();
        scene
            .execute(ezee_core::Command::Transform {
                object_id: ObjectId(2),
                transform: Transform {
                    translation: [10.0, 0.0, 0.0],
                    ..Default::default()
                },
            })
            .unwrap();

        let mut camera = Camera::default();
        let before = scene.summary().unwrap();
        assert!(camera.frame_scene(&scene, false, None).unwrap());
        assert_eq!(camera.target, Vec3::new(10.0, 0.0, 0.0));
        assert!(camera.frame_all(&scene, false, None).unwrap());
        assert_eq!(camera.target, Vec3::new(5.5, 0.0, 0.0));
        assert_eq!(scene.summary().unwrap(), before);
        let preview = Transform {
            translation: [20.0, 0.0, 0.0],
            ..Default::default()
        };
        assert!(camera
            .frame_all(&scene, false, Some((ObjectId(2), &preview)))
            .unwrap());
        assert_eq!(camera.target, Vec3::new(10.5, 0.0, 0.0));
        assert_eq!(scene.summary().unwrap(), before);

        scene
            .execute(ezee_core::Command::Hide {
                object_id: ObjectId(2),
                hidden: true,
            })
            .unwrap();
        assert!(camera.frame_all(&scene, false, None).unwrap());
        assert_eq!(camera.target, Vec3::ZERO);
        assert!((camera.distance - (12.0_f32).sqrt() * 2.0).abs() < 1.0e-5);
        scene
            .execute(ezee_core::Command::Hide {
                object_id: ObjectId(1),
                hidden: true,
            })
            .unwrap();
        let previous = camera.clone();
        assert!(!camera.frame_all(&scene, false, None).unwrap());
        assert_eq!(camera.target, previous.target);
        assert_eq!(camera.distance, previous.distance);
    }

    #[test]
    fn orthographic_projection_changes_depth_behavior_but_keeps_picking() {
        let mut scene = Scene::default();
        scene
            .execute(ezee_core::Command::CreateCube {
                name: "Projection".into(),
                size: 2.0,
            })
            .unwrap();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let perspective = Camera {
            yaw: 0.0,
            pitch: 0.0,
            ..Camera::default()
        };
        let mut orthographic = perspective.clone();
        orthographic.orthographic = true;
        assert_ne!(
            perspective.matrix(rect.aspect_ratio()),
            orthographic.matrix(rect.aspect_ratio())
        );
        let near = Vec3::new(1.0, 0.5, 0.5);
        let far = Vec3::new(-1.0, 0.5, 0.5);
        let near_ortho = orthographic.project(near, rect).unwrap();
        let far_ortho = orthographic.project(far, rect).unwrap();
        assert!(near_ortho.distance(far_ortho) < 1.0e-4);
        assert!(
            perspective
                .project(near, rect)
                .unwrap()
                .distance(rect.center())
                > perspective
                    .project(far, rect)
                    .unwrap()
                    .distance(rect.center())
        );
        let target_plane = Vec3::new(0.0, 0.5, 0.5);
        assert!(
            perspective
                .project(target_plane, rect)
                .unwrap()
                .distance(orthographic.project(target_plane, rect).unwrap())
                < 1.0e-4
        );
        assert_eq!(
            orthographic
                .pick(&scene, rect, rect.center(), None)
                .unwrap()
                .0,
            ObjectId(1)
        );
        assert_eq!(
            perspective
                .pick(&scene, rect, rect.center(), None)
                .unwrap()
                .0,
            ObjectId(1)
        );
        let before = scene.summary().unwrap();
        for camera in [&perspective, &orthographic] {
            assert_eq!(
                camera.pick_face(&scene, rect, near_ortho, None),
                Some((ObjectId(1), ComponentId(14)))
            );
            assert!(camera.pick(&scene, rect, rect.min, None).is_none());
            let vertex = camera.project(Vec3::new(1.0, 1.0, 1.0), rect).unwrap();
            assert_eq!(
                camera.pick_vertex(&scene, rect, vertex, None),
                Some((ObjectId(1), ComponentId(7)))
            );
            assert!(!camera
                .visible_vertices(&scene, rect, None)
                .iter()
                .any(|(_, id, _, _)| *id == ComponentId(8)));
            let edge = camera.project(Vec3::new(1.0, 0.0, 1.0), rect).unwrap();
            assert_eq!(
                camera.pick_edge(&scene, rect, edge, None),
                Some((
                    ObjectId(1),
                    EdgeRef::new(ComponentId(6), ComponentId(7)).unwrap()
                ))
            );
        }
        orthographic.orthographic = false;
        assert_eq!(
            orthographic.matrix(rect.aspect_ratio()),
            perspective.matrix(rect.aspect_ratio())
        );
        assert_eq!(scene.summary().unwrap(), before);
    }

    #[test]
    fn named_views_preserve_framing_and_support_projection_picking_and_pan() {
        use ezee_core::Command;
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Axis views".into(),
                size: 2.0,
            })
            .unwrap();
        let target = Vec3::new(3.0, -2.0, 1.0);
        scene
            .execute(Command::Transform {
                object_id: ObjectId(1),
                transform: Transform {
                    translation: target.to_array(),
                    ..Default::default()
                },
            })
            .unwrap();
        let before = scene.summary().unwrap();
        for (view, eye_direction, screen_right, screen_up, face) in [
            (NamedView::Top, Vec3::Z, Vec3::X, Vec3::Y, 10),
            (NamedView::Bottom, -Vec3::Z, -Vec3::X, Vec3::Y, 9),
            (NamedView::Front, -Vec3::Y, Vec3::X, Vec3::Z, 11),
            (NamedView::Back, Vec3::Y, -Vec3::X, Vec3::Z, 12),
            (NamedView::Left, -Vec3::X, -Vec3::Y, Vec3::Z, 13),
            (NamedView::Right, Vec3::X, Vec3::Y, Vec3::Z, 14),
        ] {
            let mut camera = Camera {
                target,
                distance: 8.0,
                ..Camera::default()
            };
            camera.set_named_view(view);
            assert_eq!(camera.target, target);
            assert_eq!(camera.distance, 8.0);
            assert!(camera.orthographic);
            assert!((camera.eye() - target).normalize().distance(eye_direction) < 1.0e-5);
            for orthographic in [true, false] {
                camera.orthographic = orthographic;
                for size in [egui::vec2(800.0, 600.0), egui::vec2(600.0, 800.0)] {
                    let rect = egui::Rect::from_min_size(egui::pos2(50.0, 30.0), size);
                    assert!(camera.matrix(rect.aspect_ratio()).is_finite());
                    assert_eq!(
                        camera.pick(&scene, rect, rect.center(), None),
                        Some((ObjectId(1), ComponentId(face))),
                        "{view:?}, ortho={orthographic}"
                    );
                    let right = camera.project(target + screen_right, rect).unwrap();
                    let up = camera.project(target + screen_up, rect).unwrap();
                    assert!(right.x > rect.center().x);
                    assert!((right.y - rect.center().y).abs() < 1.0e-3);
                    assert!(up.y < rect.center().y);
                    assert!((up.x - rect.center().x).abs() < 1.0e-3);
                    let delta = egui::vec2(20.0, -15.0);
                    camera.pan(delta, rect.height());
                    assert!(camera.target.is_finite() && camera.target != target);
                    camera.pan(-delta, rect.height());
                    assert!(camera.target.distance(target) < 1.0e-5);
                }
            }
        }
        assert_eq!(scene.summary().unwrap(), before);
    }

    #[test]
    fn camera_view_matches_saved_render_camera_without_mutating_scene() {
        let mut camera = Camera::default();
        let render = ezee_core::RenderCamera {
            position: [4.0, -6.0, 3.0],
            target: [1.0, 2.0, -1.0],
            ..Default::default()
        };
        camera.set_render_camera(&render);
        assert_eq!(camera.target, Vec3::from(render.target));
        assert!((camera.eye() - Vec3::from(render.position)).length() < 1.0e-4);
        assert!(!camera.orthographic);
    }

    #[test]
    fn viewport_lighting_uniform_tracks_saved_render_settings() {
        let mut scene = Scene::default();
        scene.render_settings.environment = [0.21, 0.32, 0.43];
        scene.render_settings.lights[0].position = [1.0, 2.0, 3.0];
        scene.render_settings.lights[0].color = [0.4, 0.5, 0.6];
        scene.render_settings.lights[0].intensity = 72.0;
        scene.render_settings.lights.push(ezee_core::PointLight {
            name: "Fill".into(),
            position: [-2.0, 4.0, 1.0],
            color: [0.2, 0.3, 0.9],
            intensity: 18.0,
        });
        let uniform = scene_uniform(&scene, &Camera::default(), 1.5);
        assert_eq!(uniform.light_count, [2, 0, 0, 0]);
        assert_eq!(uniform.light_positions[0], [1.0, 2.0, 3.0, 1.0]);
        assert_eq!(uniform.light_colors_intensity[0], [0.4, 0.5, 0.6, 72.0]);
        assert_eq!(uniform.light_positions[1], [-2.0, 4.0, 1.0, 1.0]);
        assert_eq!(uniform.light_colors_intensity[1], [0.2, 0.3, 0.9, 18.0]);
        assert_eq!(uniform.environment, [0.21, 0.32, 0.43, 0.0]);
    }

    #[test]
    fn constant_environment_ibl_reference_is_energy_bounded_and_material_aware() {
        let albedo = Vec3::new(0.8, 0.4, 0.2);
        let environment = Vec3::splat(0.6);
        let diffuse = approximate_environment_ibl(albedo, 0.0, 0.45, 1.0, environment, 1.0);
        let metal = approximate_environment_ibl(albedo, 1.0, 0.45, 1.0, environment, 1.0);
        let rough = approximate_environment_ibl(albedo, 1.0, 1.0, 1.0, environment, 1.0);
        assert!(diffuse.is_finite() && metal.is_finite() && rough.is_finite());
        assert!(diffuse.max_element() <= 1.0);
        assert!(metal.max_element() <= 1.0);
        assert!(rough.max_element() < metal.max_element());
        assert!(
            metal != diffuse,
            "metallic response must affect the IBL term"
        );
        assert_eq!(
            approximate_environment_ibl(albedo, 0.4, 0.35, 0.0, environment, 0.3,),
            Vec3::ZERO
        );
    }

    #[test]
    fn viewport_light_upload_is_bounded_to_renderer_limit() {
        let mut scene = Scene::default();
        scene.render_settings.lights.clear();
        for index in 0..ezee_core::MAX_POINT_LIGHTS {
            scene.render_settings.lights.push(ezee_core::PointLight {
                name: format!("Fill {index}"),
                position: [index as f32, 0.0, 1.0],
                ..Default::default()
            });
        }
        let uniform = scene_uniform(&scene, &Camera::default(), 1.0);
        scene.render_settings.validate().unwrap();
        assert_eq!(uniform.light_count[0] as usize, ezee_core::MAX_POINT_LIGHTS);
        assert_eq!(
            uniform.light_positions[ezee_core::MAX_POINT_LIGHTS - 1],
            [31.0, 0.0, 1.0, 1.0]
        );
        scene.render_settings.lights.clear();
        let empty = scene_uniform(&scene, &Camera::default(), 1.0);
        assert_eq!(empty.light_count, [0; 4]);
        assert!(empty.light_positions.iter().all(|p| *p == [0.0; 4]));
        assert!(empty.light_colors_intensity.iter().all(|p| *p == [0.0; 4]));
    }

    #[test]
    fn viewport_overlays_default_to_visible_and_toggle_independently() {
        let mut overlays = ViewportOverlays::default();
        assert_eq!(
            overlays,
            ViewportOverlays {
                grid: true,
                axes: true,
                floor: true,
            }
        );
        overlays.grid = false;
        assert!(!overlays.grid && overlays.axes && overlays.floor);
        overlays.axes = false;
        assert!(!overlays.grid && !overlays.axes && overlays.floor);
        overlays.floor = false;
        assert_eq!(
            overlays,
            ViewportOverlays {
                grid: false,
                axes: false,
                floor: false
            }
        );
    }

    #[test]
    fn viewport_overlay_controls_publish_accesskit_labels_without_scene_mutation() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut overlays = ViewportOverlays::default();
        let scene = Scene::default();
        let before = scene.digest().unwrap();
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    overlays.controls(ui);
                });
            },
        );
        let tree = output
            .platform_output
            .accesskit_update
            .expect("overlay controls publish an AccessKit tree");
        for label in ["Viewport floor guide", "Viewport grid", "Viewport axes"] {
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, node)| node.label() == Some(label)),
                "missing accessible overlay label {label}"
            );
        }
        assert_eq!(scene.digest().unwrap(), before);
    }

    #[test]
    fn viewport_display_modes_default_to_material_preview_and_are_session_only() {
        let mut mode = ViewportDisplayMode::default();
        assert_eq!(mode, ViewportDisplayMode::MaterialPreview);
        assert_eq!(
            ViewportDisplayMode::ALL.map(ViewportDisplayMode::label),
            [
                "Wireframe",
                "Solid",
                "Face orientation",
                "Material preview",
                "Rendered preview"
            ]
        );
        mode = ViewportDisplayMode::Wireframe;
        assert_eq!(
            mode.description(),
            "Show modeling topology without filled surfaces"
        );
    }

    #[test]
    fn viewport_display_controls_publish_accesskit_labels_without_scene_mutation() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut mode = ViewportDisplayMode::default();
        let scene = Scene::default();
        let before = scene.digest().unwrap();
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    mode.controls(ui);
                });
            },
        );
        let tree = output
            .platform_output
            .accesskit_update
            .expect("display controls publish an AccessKit tree");
        for label in [
            "Wireframe",
            "Solid",
            "Face orientation",
            "Material preview",
            "Rendered preview",
        ] {
            assert!(
                tree.nodes.iter().any(|(_, node)| {
                    node.label()
                        .is_some_and(|actual| actual == format!("Viewport display mode: {label}"))
                }),
                "missing accessible display mode label {label}"
            );
        }
        assert_eq!(scene.digest().unwrap(), before);
    }

    #[test]
    fn viewport_display_face_orientation_supports_keyboard_activation_and_visible_legend() {
        fn frame(
            ctx: &egui::Context,
            mode: &mut ViewportDisplayMode,
            key: Option<egui::Key>,
        ) -> egui::FullOutput {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 600.0),
                    )),
                    focused: true,
                    events: key
                        .map(|key| egui::Event::Key {
                            key,
                            physical_key: Some(key),
                            pressed: true,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        })
                        .into_iter()
                        .collect(),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        mode.controls(ui);
                    });
                },
            )
        }

        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut mode = ViewportDisplayMode::default();
        let scene = Scene::default();
        let before = scene.summary().unwrap();
        frame(&ctx, &mut mode, None);
        let mut found = false;
        for _ in 0..ViewportDisplayMode::ALL.len() + 2 {
            let output = frame(&ctx, &mut mode, Some(egui::Key::Tab));
            let tree = output.platform_output.accesskit_update.unwrap();
            if tree.nodes.iter().any(|(id, node)| {
                *id == tree.focus && node.label() == Some("Viewport display mode: Face orientation")
            }) {
                found = true;
                break;
            }
        }
        assert!(found, "Tab must reach the named Face orientation control");
        frame(&ctx, &mut mode, Some(egui::Key::Space));
        assert_eq!(mode, ViewportDisplayMode::FaceOrientation);
        let output = frame(&ctx, &mut mode, None);
        let tree = output.platform_output.accesskit_update.unwrap();
        for label in [
            "Blue: front",
            "Red: back",
            "Opaque diagnostics: material alpha and X-ray are ignored.",
        ] {
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, node)| node.label() == Some(label)),
                "missing visible orientation explanation: {label}"
            );
        }
        assert_eq!(scene.summary().unwrap(), before);
    }

    #[test]
    fn normal_diagnostics_controls_have_named_keyboard_focus_without_scene_mutation() {
        fn frame(
            ctx: &egui::Context,
            settings: &mut ViewportNormalDiagnostics,
            key: Option<egui::Key>,
        ) -> egui::FullOutput {
            ctx.run(
                egui::RawInput {
                    focused: true,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 600.0),
                    )),
                    events: key
                        .map(|key| egui::Event::Key {
                            key,
                            physical_key: Some(key),
                            pressed: true,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        })
                        .into_iter()
                        .collect(),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        settings.controls(ui);
                    });
                },
            )
        }
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut settings = ViewportNormalDiagnostics::default();
        assert!(!settings.enabled());
        let scene = Scene::default();
        let before = scene.summary().unwrap();
        frame(&ctx, &mut settings, None);
        for label in [
            "Viewport face normals",
            "Viewport corner vertex normals",
            "Viewport normals through surfaces",
            "Normal length (world units)",
        ] {
            let mut found = false;
            for _ in 0..8 {
                let output = frame(&ctx, &mut settings, Some(egui::Key::Tab));
                let tree = output.platform_output.accesskit_update.unwrap();
                if tree
                    .nodes
                    .iter()
                    .any(|(id, node)| *id == tree.focus && node.label() == Some(label))
                {
                    found = true;
                    break;
                }
            }
            assert!(found, "Tab must reach {label}");
            if label != "Normal length (world units)" {
                frame(&ctx, &mut settings, Some(egui::Key::Space));
            }
        }
        assert!(settings.faces && settings.corners && settings.xray);
        assert_eq!(settings.length, 0.25);
        assert_eq!(scene.summary().unwrap(), before);
        for (input, expected) in [
            (f32::NAN, 0.25),
            (-1.0, 0.0001),
            (f32::INFINITY, 0.25),
            (2_000_000.0, 1_000_000.0),
        ] {
            assert_eq!(
                ViewportNormalDiagnostics {
                    length: input,
                    ..settings
                }
                .world_length(),
                expected
            );
        }
    }

    #[test]
    fn rendered_preview_bounds_work_and_preserves_authored_render_settings() {
        let mut scene = Scene::default();
        scene.render_settings.samples = 64;
        scene.render_settings.max_bounces = 3;
        scene.render_settings.seed = 123;
        scene.render_settings.camera.aperture_radius = 0.15;
        scene.render_settings.camera.focus_distance = 7.5;
        let authored = scene.render_settings.clone();
        let mut camera = Camera {
            target: Vec3::new(2.0, -3.0, 1.0),
            distance: 12.0,
            orthographic: true,
            ..Camera::default()
        };
        let settings = rendered_preview_settings(&scene, &camera, [2000, 1000]);
        assert_eq!(
            (settings.width, settings.height, settings.samples),
            (512, 256, 8)
        );
        assert_eq!(settings.max_bounces, authored.max_bounces);
        assert_eq!(settings.seed, authored.seed);
        assert_eq!(settings.lights, authored.lights);
        assert_eq!(settings.environment, authored.environment);
        assert_eq!(settings.camera.position, camera.eye().to_array());
        assert_eq!(settings.camera.target, camera.target.to_array());
        assert_eq!(
            settings.camera.aperture_radius,
            authored.camera.aperture_radius
        );
        assert_eq!(
            settings.camera.focus_distance,
            authored.camera.focus_distance
        );
        assert_eq!(scene.render_settings, authored);
        let small = rendered_preview_settings(&scene, &camera, [64, 32]);
        assert_eq!((small.width, small.height), (64, 32));

        let ezee_core::RenderProjection::Orthographic { vertical_span } =
            rendered_preview_projection(&camera)
        else {
            panic!("orthographic camera must use orthographic tracing");
        };
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let forward = (camera.target - camera.eye()).normalize();
        let right = forward.cross(camera.view_up()).normalize();
        let up = right.cross(forward).normalize();
        let top = camera
            .project(camera.target + up * vertical_span * 0.5, rect)
            .unwrap();
        let bottom = camera
            .project(camera.target - up * vertical_span * 0.5, rect)
            .unwrap();
        assert!(
            top.y.abs() < 1.0e-3,
            "trace span must match the viewport projection"
        );
        assert!((bottom.y - rect.bottom()).abs() < 1.0e-3);
        camera.orthographic = false;
        assert_eq!(
            rendered_preview_projection(&camera),
            ezee_core::RenderProjection::Perspective
        );
    }

    #[test]
    fn rendered_preview_keys_invalidate_camera_projection_frame_and_resolution() {
        let mut scene = Scene::default();
        let camera = Camera::default();
        let key_for = |scene: &Scene, camera: &Camera, size| {
            rendered_preview_key(
                scene,
                &rendered_preview_settings(scene, camera, size),
                size,
                rendered_preview_projection(camera),
            )
            .unwrap()
        };
        let initial = key_for(&scene, &camera, [64, 32]);
        assert_eq!(initial, key_for(&scene, &camera, [64, 32]));
        let mut moved = camera.clone();
        moved.target.x = 0.0000001;
        assert_ne!(initial, key_for(&scene, &moved, [64, 32]));
        let mut dolly = camera.clone();
        dolly.distance += 1.0;
        assert_ne!(initial, key_for(&scene, &dolly, [64, 32]));
        let mut orthographic = camera.clone();
        orthographic.orthographic = true;
        assert_ne!(initial, key_for(&scene, &orthographic, [64, 32]));
        assert_ne!(initial, key_for(&scene, &camera, [65, 32]));
        scene.current_frame = 1.0;
        assert_ne!(initial, key_for(&scene, &camera, [64, 32]));
    }

    #[test]
    fn rendered_preview_async_snapshot_matches_tracer_and_reuses_completed_cache() {
        let mut scene = Scene::default();
        scene
            .execute(ezee_core::Command::CreateCube {
                name: "Rendered snapshot".into(),
                size: 2.0,
            })
            .unwrap();
        scene.render_settings.samples = 1;
        let camera = Camera::default();
        let size = [24, 16];
        let before = serde_json::to_value(&scene).unwrap();
        let before_digest = scene.digest().unwrap();
        let settings = rendered_preview_settings(&scene, &camera, size);
        let expected = ezee_core::render_with_projection_at(
            &scene,
            &settings,
            scene.current_frame,
            &ezee_core::RenderControl::default(),
            rendered_preview_projection(&camera),
        )
        .unwrap();
        let mut cache = RenderedPreview::default();
        let now = Instant::now();
        assert!(cache.update(&scene, &camera, size, now).unwrap().is_none());
        assert!(
            cache.pending.is_none(),
            "render must wait for the settle delay"
        );
        let settled = now + RENDERED_PREVIEW_IDLE_DELAY;
        assert!(cache
            .update(&scene, &camera, size, settled)
            .unwrap()
            .is_none());
        assert!(cache.pending.is_some(), "settled view starts one worker");
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(image) = cache.update(&scene, &camera, size, settled).unwrap() {
                assert_eq!([image.width, image.height], size);
                assert_eq!(image.pixels, expected.pixels);
                assert_eq!(image.digest, expected.digest);
                break;
            }
            assert!(
                Instant::now() < deadline,
                "small snapshot did not complete in time"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(cache.pending.is_none());
        let cached_pixels = cache.completed.as_ref().unwrap().1.pixels.as_ptr();
        let reused = cache
            .update(&scene, &camera, size, settled + Duration::from_secs(1))
            .unwrap()
            .unwrap();
        assert_eq!(reused.pixels.as_ptr(), cached_pixels);
        assert!(
            cache.pending.is_none(),
            "same view must not restart tracing"
        );
        assert_eq!(scene.digest().unwrap(), before_digest);
        assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    }

    #[test]
    fn rendered_preview_stale_cancelled_snapshot_cannot_publish_pixels() {
        let scene = Scene::default();
        let camera = Camera::default();
        let size = [4, 4];
        let now = Instant::now();
        let mut cache = RenderedPreview::default();
        cache.update(&scene, &camera, size, now).unwrap();
        let old_key = cache.desired.clone().unwrap();
        let control = Arc::new(ezee_core::RenderControl::default());
        let (sender, receiver) = mpsc::channel();
        cache.pending = Some(PendingRenderedPreview {
            key: old_key.clone(),
            control: Arc::clone(&control),
            receiver,
        });
        let mut changed_camera = camera.clone();
        changed_camera.yaw += 0.2;
        assert!(cache
            .update(&scene, &changed_camera, size, now)
            .unwrap()
            .is_none());
        assert_ne!(cache.desired.as_ref(), Some(&old_key));
        assert!(control.cancelled.load(Ordering::Relaxed));
        // Simulate a worker that finished just before it noticed cancellation.
        sender
            .send(Ok(ezee_core::RenderImage {
                width: size[0],
                height: size[1],
                pixels: vec![255; (size[0] * size[1] * 4) as usize],
                digest: "stale pixels".into(),
                triangle_count: 0,
                assets: Vec::new(),
            }))
            .unwrap();
        assert!(cache
            .update(&scene, &changed_camera, size, now)
            .unwrap()
            .is_none());
        assert!(cache.pending.is_none());
        assert!(
            cache.completed.is_none(),
            "stale pixels must never become visible"
        );
        assert!(
            cache.failed.is_none(),
            "cancellation is not a render failure"
        );
    }

    #[test]
    fn rendered_preview_resource_reset_discards_pending_and_completed_pixels() {
        let scene = Scene::default();
        let camera = Camera::default();
        let size = [4, 4];
        let mut cache = RenderedPreview::default();
        let now = Instant::now();
        cache.update(&scene, &camera, size, now).unwrap();
        let control = Arc::new(ezee_core::RenderControl::default());
        let (_sender, receiver) = mpsc::channel();
        cache.pending = Some(PendingRenderedPreview {
            key: cache.desired.clone().unwrap(),
            control: Arc::clone(&control),
            receiver,
        });
        cache.completed = Some((
            "old-generation".into(),
            ezee_core::RenderImage {
                width: size[0],
                height: size[1],
                pixels: vec![0; (size[0] * size[1] * 4) as usize],
                digest: "old-generation".into(),
                triangle_count: 0,
                assets: Vec::new(),
            },
        ));
        cache.failed = Some("old-generation".into());
        cache.reset_for_resource_rebuild();
        assert!(control.cancelled.load(Ordering::Relaxed));
        assert!(cache.desired.is_none());
        assert!(cache.pending.is_none());
        assert!(cache.completed.is_none());
        assert!(cache.failed.is_none());
        assert!(cache.status.is_empty());
    }

    #[test]
    fn viewport_effects_default_off_and_toggle_independently() {
        let mut effects = ViewportEffects::default();
        assert_eq!(
            effects,
            ViewportEffects {
                xray: false,
                cavity: false,
            }
        );
        effects.xray = true;
        assert!(effects.xray && !effects.cavity);
        effects.cavity = true;
        assert!(effects.xray && effects.cavity);
        effects.xray = false;
        assert!(!effects.xray && effects.cavity);
    }

    #[test]
    fn viewport_effect_controls_publish_accesskit_labels_without_scene_mutation() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut effects = ViewportEffects::default();
        let scene = Scene::default();
        let before = scene.digest().unwrap();
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    effects.controls(ui);
                });
            },
        );
        let tree = output
            .platform_output
            .accesskit_update
            .expect("effect controls publish an AccessKit tree");
        for label in ["Viewport X-ray", "Viewport cavity and outline"] {
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, node)| node.label() == Some(label)),
                "missing accessible effect label {label}"
            );
        }
        assert_eq!(scene.digest().unwrap(), before);
    }
}
