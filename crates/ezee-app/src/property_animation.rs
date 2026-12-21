//! Explicit current-frame property keys, using the same typed commands as agents.
use crate::{named_button, named_checkbox, named_number, EzeeApp, ACCENT};
use eframe::egui::{self, RichText};
use ezee_core::{
    Command, EzeeError, Interpolation, MaterialProperty, Modifier, ModifierProperty, ObjectId,
    PropertyKeyframe, PropertyTarget, PropertyValue, Scene,
};
use std::collections::BTreeSet;

const KEY_EPSILON: f32 = 1.0e-5;

#[derive(Clone)]
struct ValueDraft {
    project: uuid::Uuid,
    target: PropertyTarget,
    frame: f32,
    original: PropertyValue,
    original_interpolation: Interpolation,
    value: PropertyValue,
    interpolation: Interpolation,
}

impl ValueDraft {
    fn dirty(&self) -> bool {
        self.value != self.original || self.interpolation != self.original_interpolation
    }

    fn command(&self, scene: &Scene) -> ezee_core::Result<Command> {
        if self.project != scene.project_id
            || (self.frame - scene.current_frame).abs() > KEY_EPSILON
            || scene.property_value_at(&self.target, self.frame)? != self.original
        {
            return Err(EzeeError::InvalidArgument(
                "The property or frame changed; reset the property key draft before continuing."
                    .into(),
            ));
        }
        Ok(Command::SetPropertyKeyframe {
            target: self.target.clone(),
            keyframe: PropertyKeyframe {
                frame: self.frame,
                value: self.value.clone(),
                interpolation: self.interpolation,
            },
        })
    }
}

#[derive(Default)]
pub(crate) struct PropertyAnimationPanel {
    pub open: bool,
    selected: Option<PropertyTarget>,
    draft: Option<ValueDraft>,
    error: Option<String>,
}

impl PropertyAnimationPanel {
    pub fn dirty(&self) -> bool {
        self.draft.as_ref().is_some_and(ValueDraft::dirty)
    }

    pub fn reset(&mut self) {
        self.draft = None;
        self.error = None;
    }

    pub fn pending_commands(&self, scene: &Scene) -> ezee_core::Result<Vec<Command>> {
        self.draft
            .as_ref()
            .filter(|draft| draft.dirty())
            .map_or(Ok(Vec::new()), |draft| {
                draft.command(scene).map(|c| vec![c])
            })
    }

    fn select(&mut self, scene: &Scene, target: PropertyTarget) -> ezee_core::Result<()> {
        let value = scene.property_value_at(&target, scene.current_frame)?;
        let interpolation = exact_key(scene, &target, scene.current_frame).map_or_else(
            || {
                if step_required(&target) {
                    Interpolation::Step
                } else {
                    Interpolation::Linear
                }
            },
            |key| key.interpolation,
        );
        self.selected = Some(target.clone());
        self.draft = Some(ValueDraft {
            project: scene.project_id,
            target,
            frame: scene.current_frame,
            original: value.clone(),
            original_interpolation: interpolation,
            value,
            interpolation,
        });
        self.error = None;
        Ok(())
    }
}

fn exact_key(scene: &Scene, target: &PropertyTarget, frame: f32) -> Option<PropertyKeyframe> {
    scene
        .property_tracks()
        .into_iter()
        .find(|track| track.target == *target)?
        .keyframes
        .into_iter()
        .find(|key| (key.frame - frame).abs() <= KEY_EPSILON)
}

pub(crate) fn step_required(target: &PropertyTarget) -> bool {
    matches!(
        target,
        PropertyTarget::Modifier {
            property: ModifierProperty::BevelSegments
                | ModifierProperty::BevelClampOverlap
                | ModifierProperty::ArrayCount
                | ModifierProperty::SubdivisionLevels
                | ModifierProperty::SubdivisionRenderLevels,
            ..
        }
    )
}

pub(crate) fn property_label(target: &PropertyTarget) -> &'static str {
    match target {
        PropertyTarget::Material { property, .. } => match property {
            MaterialProperty::BaseColor => "Base color",
            MaterialProperty::Metallic => "Metallic",
            MaterialProperty::Roughness => "Roughness",
            MaterialProperty::EmissionColor => "Emission color",
            MaterialProperty::EmissionStrength => "Emission strength",
            MaterialProperty::AmbientOcclusion => "Ambient occlusion",
        },
        PropertyTarget::Modifier { property, .. } => match property {
            ModifierProperty::BevelWidth => "Width",
            ModifierProperty::BevelSegments => "Segments",
            ModifierProperty::BevelProfile => "Profile",
            ModifierProperty::BevelClampOverlap => "Clamp overlap",
            ModifierProperty::MirrorMergeDistance => "Merge distance",
            ModifierProperty::ArrayCount => "Count",
            ModifierProperty::SolidifyThickness => "Thickness",
            ModifierProperty::SolidifyOffset => "Offset",
            ModifierProperty::SubdivisionLevels => "Viewport levels",
            ModifierProperty::SubdivisionRenderLevels => "Render levels",
            ModifierProperty::WeightedNormalStrength => "Strength",
            ModifierProperty::TransformTranslationX => "Translation X",
            ModifierProperty::TransformTranslationY => "Translation Y",
            ModifierProperty::TransformTranslationZ => "Translation Z",
            ModifierProperty::TransformRotationX => "Rotation X",
            ModifierProperty::TransformRotationY => "Rotation Y",
            ModifierProperty::TransformRotationZ => "Rotation Z",
            ModifierProperty::TransformScaleX => "Scale X",
            ModifierProperty::TransformScaleY => "Scale Y",
            ModifierProperty::TransformScaleZ => "Scale Z",
            ModifierProperty::SimpleDeformAngle => "Angle (°)",
            ModifierProperty::SimpleDeformFactor => "Factor",
        },
    }
}

pub(crate) fn target_label(scene: &Scene, target: &PropertyTarget) -> String {
    match target {
        PropertyTarget::Modifier {
            object_id,
            modifier_id,
            ..
        } => {
            let name = scene.object(*object_id).ok().and_then(|object| {
                object
                    .modifiers
                    .iter()
                    .find(|modifier| modifier.id() == *modifier_id)
                    .map(|modifier| match modifier {
                        Modifier::Boolean(m) => m.name.clone(),
                        Modifier::Bevel(m) => m.name.clone(),
                        Modifier::Mirror(m) => m.name.clone(),
                        Modifier::Array(m) => m.name.clone(),
                        Modifier::Solidify(m) => m.name.clone(),
                        Modifier::Subdivision(m) => m.name.clone(),
                        Modifier::WeightedNormal(m) => m.name.clone(),
                        Modifier::Transform(m) => m.name.clone(),
                        Modifier::SimpleDeform(m) => m.name.clone(),
                    })
            });
            format!(
                "{} #{} / {}",
                name.as_deref().unwrap_or("Missing modifier"),
                modifier_id.0,
                property_label(target)
            )
        }
        PropertyTarget::Material { material, .. } => {
            format!("Material: {material} / {}", property_label(target))
        }
    }
}

fn targets(scene: &Scene, object_id: ObjectId) -> Vec<PropertyTarget> {
    let Ok(object) = scene.object(object_id) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for modifier in &object.modifiers {
        use ModifierProperty::*;
        let properties: &[ModifierProperty] = match modifier {
            Modifier::Boolean(_) => &[],
            Modifier::Bevel(m) => {
                // Closed vertex chamfers have fixed segments/profile in the core.
                if m.vertex_mask.is_empty()
                    || m.boundary_mode != ezee_core::BevelBoundaryMode::ClosedOnly
                {
                    &[BevelWidth, BevelSegments, BevelProfile, BevelClampOverlap]
                } else {
                    &[BevelWidth]
                }
            }
            Modifier::Mirror(_) => &[MirrorMergeDistance],
            Modifier::Array(_) => &[ArrayCount],
            Modifier::Solidify(_) => &[SolidifyThickness, SolidifyOffset],
            Modifier::Subdivision(_) => &[SubdivisionLevels, SubdivisionRenderLevels],
            Modifier::WeightedNormal(_) => &[WeightedNormalStrength],
            Modifier::SimpleDeform(_) => &[SimpleDeformAngle, SimpleDeformFactor],
            Modifier::Transform(_) => &[
                TransformTranslationX,
                TransformTranslationY,
                TransformTranslationZ,
                TransformRotationX,
                TransformRotationY,
                TransformRotationZ,
                TransformScaleX,
                TransformScaleY,
                TransformScaleZ,
            ],
        };
        for property in properties {
            result.push(PropertyTarget::Modifier {
                object_id,
                modifier_id: modifier.id(),
                property: *property,
            });
        }
    }
    let materials: BTreeSet<_> = object
        .material
        .iter()
        .chain(&object.material_slots)
        .cloned()
        .collect();
    for material in materials {
        for property in [
            MaterialProperty::BaseColor,
            MaterialProperty::Metallic,
            MaterialProperty::Roughness,
            MaterialProperty::AmbientOcclusion,
            MaterialProperty::EmissionColor,
            MaterialProperty::EmissionStrength,
        ] {
            result.push(PropertyTarget::Material {
                material: material.clone(),
                property,
            });
        }
    }
    result
}

pub(crate) fn value_ui(ui: &mut egui::Ui, target: &PropertyTarget, value: &mut PropertyValue) {
    match value {
        PropertyValue::Scalar(value) => {
            let (min, max, speed) = match target {
                PropertyTarget::Material { property, .. } => match property {
                    MaterialProperty::EmissionStrength => (0.0, 100_000.0, 0.01),
                    _ => (0.0, 1.0, 0.01),
                },
                PropertyTarget::Modifier { property, .. } => match property {
                    ModifierProperty::BevelSegments => (1.0, 16.0, 1.0),
                    ModifierProperty::BevelProfile => (0.05, 0.95, 0.01),
                    ModifierProperty::MirrorMergeDistance => (0.0, 1000.0, 0.0001),
                    ModifierProperty::ArrayCount => (1.0, 1000.0, 1.0),
                    ModifierProperty::SolidifyThickness => (1.0e-6, 1000.0, 0.01),
                    ModifierProperty::SolidifyOffset => (-1.0, 1.0, 0.01),
                    ModifierProperty::SubdivisionLevels
                    | ModifierProperty::SubdivisionRenderLevels => (0.0, 4.0, 1.0),
                    ModifierProperty::WeightedNormalStrength => (0.0, 1.0, 0.01),
                    ModifierProperty::SimpleDeformAngle => (-3600.0, 3600.0, 0.5),
                    ModifierProperty::SimpleDeformFactor => (-1000.0, 1000.0, 0.01),
                    ModifierProperty::TransformScaleX
                    | ModifierProperty::TransformScaleY
                    | ModifierProperty::TransformScaleZ => (0.0001, 1000.0, 0.01),
                    ModifierProperty::TransformTranslationX
                    | ModifierProperty::TransformTranslationY
                    | ModifierProperty::TransformTranslationZ
                    | ModifierProperty::TransformRotationX
                    | ModifierProperty::TransformRotationY
                    | ModifierProperty::TransformRotationZ => (f32::MIN, f32::MAX, 0.05),
                    _ => (0.0001, 1000.0, 0.01),
                },
            };
            let mut drag = egui::DragValue::new(value).speed(speed).range(min..=max);
            if step_required(target) {
                drag = drag.max_decimals(0);
            }
            let response = named_number(ui.add(drag), property_label(target), f64::from(*value));
            if response.changed() && step_required(target) {
                *value = value.round();
            }
        }
        PropertyValue::Vector3(value) => {
            // Linear numeric channels avoid an implicit display-space conversion.
            for (channel, value) in ["R", "G", "B"].into_iter().zip(value) {
                let label = format!("{} {channel}", property_label(target));
                named_number(
                    ui.add(egui::DragValue::new(value).speed(0.005).range(0.0..=1.0)),
                    &label,
                    f64::from(*value),
                );
            }
        }
        PropertyValue::Boolean(value) => {
            named_checkbox(ui.checkbox(value, "On"), property_label(target), *value);
        }
    }
}

impl EzeeApp {
    pub(crate) fn smoke_property_keying(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.scene = property_fixture()?;
        self.mode = crate::SelectionMode::Object;
        self.sync_draft();
        let target = bevel_target(&self.scene);
        let directory = tempfile::tempdir()?;
        let original_profile = self.profile;
        for profile in 0..self.profiles.len() {
            self.profile = profile;
            self.execute(Command::SetFrame { frame: 12.0 });
            self.property_animation
                .select(&self.scene, target.clone())?;
            self.property_animation.draft.as_mut().unwrap().value = PropertyValue::Scalar(0.18);
            let before = self.scene.summary()?;
            let journal = serde_json::to_value(self.scene.command_log_file()?)?;
            if !self.has_pending_drafts() || !self.is_dirty() {
                return Err("property key draft bypassed document tracking".into());
            }
            let editor = crate::EditorState {
                dirty: self.is_dirty(),
                pending_drafts: self.has_pending_drafts(),
                pending_document_action: false,
                active_render_jobs: 0,
            };
            let request =
                serde_json::json!({"jsonrpc":"2.0","id":1,"method":"command.execute","params":{
                    "project_id":self.scene.project_id,"expected_revision":self.scene.revision,
                    "commands":[{"command":"scene.rename","args":{"object_id":1,"name":"Blocked"}}]
                }})
                .to_string();
            let response: serde_json::Value = serde_json::from_str(
                &crate::agent_bridge::dispatch(&mut self.scene, &request, &editor),
            )?;
            if response["error"]["data"]["code"] != "ui_busy" || self.scene.summary()? != before {
                return Err("property key draft allowed live-agent writes".into());
            }
            self.execute(Command::SetFrame { frame: 10.0 });
            if self.scene.summary()? != before {
                return Err("property key draft allowed frame scrubbing".into());
            }
            if self.save_to(directory.path().join("missing/property.ezee"))
                || self.scene.summary()? != before
                || !self.property_animation.dirty()
                || serde_json::to_value(self.scene.command_log_file()?)? != journal
            {
                return Err(
                    "failed Save changed the scene/history or consumed the property draft".into(),
                );
            }
            self.commit_property_animation(false, false);
            if exact_key(&self.scene, &target, 12.0).is_none() || self.property_animation.dirty() {
                return Err(self.status.clone().into());
            }
            self.action(crate::Action::Undo);
            if self.scene.summary()?["digest"] != before["digest"] {
                return Err("property key undo failed".into());
            }
            self.action(crate::Action::Redo);
            self.property_animation
                .select(&self.scene, target.clone())?;
            self.commit_property_animation(true, false);
            if exact_key(&self.scene, &target, 12.0).is_some() {
                return Err("native Remove key did not remove the current key".into());
            }
            self.action(crate::Action::Undo);
            self.property_animation
                .select(&self.scene, target.clone())?;
            self.commit_property_animation(false, true);
            if self
                .scene
                .property_tracks()
                .iter()
                .any(|track| track.target == target)
            {
                return Err("native Clear track did not retire the property track".into());
            }
            self.action(crate::Action::Undo);
            // An invalid key stays a correctable draft without consuming history.
            self.property_animation
                .select(&self.scene, target.clone())?;
            self.property_animation.draft.as_mut().unwrap().value = PropertyValue::Scalar(-1.0);
            let before = self.scene.summary()?;
            let journal = serde_json::to_value(self.scene.command_log_file()?)?;
            self.commit_property_animation(false, false);
            if self.scene.summary()? != before
                || !self.property_animation.dirty()
                || serde_json::to_value(self.scene.command_log_file()?)? != journal
            {
                return Err(
                    "invalid property key changed content/history or lost its draft".into(),
                );
            }
            self.action(crate::Action::Undo);
            if self.property_animation.dirty() || self.scene.summary()? != before {
                return Err("Undo did not cancel the uncommitted property draft".into());
            }
            self.property_animation
                .select(&self.scene, target.clone())?;
            self.property_animation.draft.as_mut().unwrap().value = PropertyValue::Scalar(0.21);
            let path = directory.path().join(format!("property-{profile}.ezee"));
            if !self.save_to(path.clone())
                || self.has_pending_drafts()
                || self.is_dirty()
                || Scene::open(path)?.digest()? != self.scene.digest()?
            {
                return Err("property draft Save/reopen differs or retained drafts".into());
            }
            self.smoke_property_timeline(&target)?;
            self.scene = property_fixture()?;
            self.sync_draft();
        }
        self.profile = original_profile;
        self.scene = property_fixture()?;
        self.execute(Command::SetFrame { frame: 12.0 });
        self.property_animation.open = true;
        self.property_animation.select(&self.scene, target)?;
        self.frame_selected();
        self.document_path = None;
        self.path = "untitled.ezee".into();
        self.status = format!("Property keys: {} profiles · key/remove/clear/retime · Save/undo/agent guards verified", self.profiles.len());
        eprintln!("EZEE property keying smoke: {} profiles passed; key/remove/clear/retime, invalid-key rollback, Save/reopen, undo/redo, and live-agent guards verified", self.profiles.len());
        Ok(())
    }

    pub(crate) fn property_animation_panel(&mut self, ui: &mut egui::Ui, object_id: ObjectId) {
        let choices = targets(&self.scene, object_id);
        let current_target = self.property_animation.selected.clone();
        let selected = current_target
            .filter(|target| choices.contains(target))
            .or_else(|| choices.first().cloned());
        if !self.property_animation.dirty() {
            if let Some(target) = selected.clone() {
                let needs_refresh = self.property_animation.draft.as_ref().is_none_or(|draft| {
                    draft.project != self.scene.project_id
                        || draft.target != target
                        || draft.frame != self.scene.current_frame
                        || self
                            .scene
                            .property_value_at(&target, draft.frame)
                            .ok()
                            .as_ref()
                            != Some(&draft.original)
                });
                if needs_refresh {
                    if let Err(error) = self.property_animation.select(&self.scene, target) {
                        self.property_animation.error = Some(error.to_string());
                    }
                }
            } else {
                self.property_animation.reset();
                self.property_animation.selected = None;
            }
        }
        let other_drafts = self.components.dirty()
            || self.draft_dirty
            || !self.modifier_drafts.is_empty()
            || !self.transform_modifier_drafts.is_empty()
            || self.simple_deform_drafts.dirty()
            || self.uv_editor.dirty()
            || !self.material_drafts.is_empty()
            || self.render_dirty
            || self.animation_dirty
            || self.keyframe_editor.dirty()
            || self.modeling_preview_pending();
        let blocked = other_drafts
            || self.document_guard.pending.is_some()
            || self.drag.is_some()
            || self.shape_editor.active().is_some();
        let mut key = false;
        let mut remove = false;
        let mut clear = false;
        let mut reset = false;
        let mut selection = self.property_animation.selected.clone();
        let open = self.property_animation.open || self.property_animation.dirty();
        let response = egui::CollapsingHeader::new("Property Animation")
            .id_salt("property_animation")
            .default_open(open)
            .show(ui, |ui| {
                ui.label(RichText::new("CURRENT-FRAME PROPERTY KEY").small().color(ACCENT));
                ui.small(format!("Frame {} · Values here create keys", self.scene.current_frame));
                if choices.is_empty() {
                    ui.weak("Add a modifier or assign a material to animate its properties.");
                    return;
                }
                ui.add_enabled_ui(!blocked && !self.property_animation.dirty(), |ui| {
                    let label = ui.label("Animated property");
                    let selected_text = selection.as_ref().map_or_else(
                            || "Select a property".into(),
                            |target| target_label(&self.scene, target),
                        );
                    let response = egui::ComboBox::from_id_salt("animated_property_target")
                        .selected_text(&selected_text)
                        .width(ui.available_width())
                        .truncate()
                        .show_ui(ui, |ui| {
                            for target in &choices {
                                ui.selectable_value(
                                    &mut selection,
                                    Some(target.clone()),
                                    target_label(&self.scene, target),
                                );
                            }
                        })
                        .response
                        .labelled_by(label.id)
                        .on_hover_text(&selected_text);
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::ComboBox,
                            response.enabled(),
                            "Animated property",
                        )
                    });
                    crate::focus_outline(response);
                });
                if let Some(draft) = &mut self.property_animation.draft {
                    ui.add_enabled_ui(!blocked, |ui| {
                        ui.horizontal_wrapped(|ui| value_ui(ui, &draft.target, &mut draft.value));
                        if matches!(draft.value, PropertyValue::Vector3(_)) {
                            ui.small("Linear RGB values");
                        }
                        ui.horizontal(|ui| {
                            ui.label("Interpolation");
                            ui.add_enabled_ui(!step_required(&draft.target), |ui| {
                                egui::ComboBox::new("property_key_interpolation", "Interpolation")
                                    .selected_text(format!("{:?}", draft.interpolation))
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut draft.interpolation, Interpolation::Linear, "Linear");
                                        ui.selectable_value(&mut draft.interpolation, Interpolation::Step, "Step");
                                    });
                            });
                        });
                        if step_required(&draft.target) {
                            draft.interpolation = Interpolation::Step;
                            ui.small("Integer and toggle properties use Step interpolation.");
                        }
                        let tracks = self.scene.property_tracks();
                        let track = tracks.iter().find(|track| track.target == draft.target);
                        let current_key = exact_key(&self.scene, &draft.target, draft.frame).is_some();
                        ui.small(format!(
                            "{} keys · {}",
                            track.map_or(0, |track| track.keyframes.len()),
                            if current_key { "Key at this frame" } else { "Sampled at this frame" }
                        ));
                        if matches!(draft.target, PropertyTarget::Material { .. }) {
                            ui.small("Material keys affect every object and face slot using this material.");
                        }
                        ui.horizontal_wrapped(|ui| {
                            key = named_button(
                                ui.button(if current_key { "Replace property key" } else { "Key property" }),
                                if current_key { "Replace current property key" } else { "Key property at current frame" },
                            ).clicked();
                            reset = named_button(
                                ui.add_enabled(draft.dirty(), egui::Button::new("Reset value")),
                                "Reset pending property value",
                            ).clicked();
                            remove = named_button(
                                ui.add_enabled(current_key && !draft.dirty(), egui::Button::new("Remove key")),
                                "Remove property key at current frame",
                            ).clicked();
                            clear = named_button(
                                ui.add_enabled(track.is_some() && !draft.dirty(), egui::Button::new("Clear track")),
                                "Clear property animation track",
                            ).clicked();
                        });
                    });
                    if draft.dirty() {
                        ui.small("Key property or Save commits one undo step. Reset value discards this draft.");
                    }
                }
                if blocked {
                    ui.small("Apply/reset other drafts before keying a property.");
                }
                if let Some(error) = &self.property_animation.error {
                    ui.colored_label(egui::Color32::LIGHT_RED, error);
                }
            });
        self.property_animation.open = response.body_returned.is_some();
        if selection != self.property_animation.selected {
            if let Some(target) = selection {
                if let Err(error) = self.property_animation.select(&self.scene, target) {
                    self.property_animation.error = Some(error.to_string());
                }
            }
        }
        if reset {
            self.property_animation.reset();
        } else if key || remove || clear {
            self.commit_property_animation(remove, clear);
        }
    }

    fn commit_property_animation(&mut self, remove: bool, clear: bool) {
        let Some(draft) = self.property_animation.draft.as_ref() else {
            return;
        };
        let command = draft.command(&self.scene).map(|key| {
            if clear {
                Command::ClearPropertyTrack {
                    target: draft.target.clone(),
                }
            } else if remove {
                Command::RemovePropertyKeyframe {
                    target: draft.target.clone(),
                    frame: draft.frame,
                }
            } else {
                key
            }
        });
        let result = command.and_then(|command| {
            self.scene.execute_batch_from(
                self.scene.project_id,
                self.scene.revision,
                vec![command],
                false,
                ezee_core::CommandOrigin::new("native", "animation.property_key"),
            )
        });
        match result {
            Ok(_) => {
                self.sync_draft();
                self.status = if clear {
                    "Property animation track cleared"
                } else if remove {
                    "Property key removed"
                } else {
                    "Property key set at the current frame"
                }
                .into();
            }
            Err(error) => {
                self.status = error.to_string();
                self.property_animation.error = Some(error.to_string());
            }
        }
    }
}

fn bevel_target(scene: &Scene) -> PropertyTarget {
    PropertyTarget::Modifier {
        object_id: ObjectId(1),
        modifier_id: scene
            .object(ObjectId(1))
            .expect("property fixture")
            .modifiers[0]
            .id(),
        property: ModifierProperty::BevelWidth,
    }
}

fn property_fixture() -> ezee_core::Result<Scene> {
    let mut scene = Scene::default();
    scene.execute(Command::CreateCube {
        name: "Animated bevel and PBR".into(),
        size: 2.0,
    })?;
    scene.execute(Command::AddBevel {
        object_id: ObjectId(1),
        name: "Animated bevel".into(),
        width: 0.08,
        segments: 3,
        profile: 0.5,
        edge_mask: Vec::new(),
        vertex_mask: Vec::new(),
    })?;
    scene.execute(Command::CreateMaterial {
        material: ezee_core::Material {
            name: "Animated Copper".into(),
            metallic: 0.6,
            ..Default::default()
        },
    })?;
    scene.execute(Command::AssignMaterial {
        object_id: ObjectId(1),
        material: "Animated Copper".into(),
    })?;
    scene.execute(Command::SetAnimationSettings {
        settings: ezee_core::AnimationSettings {
            frame_start: 0.0,
            frame_end: 24.0,
            frame_rate: 24.0,
        },
    })?;
    let bevel = bevel_target(&scene);
    for (frame, width, color, roughness) in [
        (0.0, 0.03, [0.65, 0.18, 0.04], 0.18),
        (24.0, 0.28, [0.05, 0.35, 0.7], 0.65),
    ] {
        for (target, value) in [
            (bevel.clone(), PropertyValue::Scalar(width)),
            (
                PropertyTarget::Material {
                    material: "Animated Copper".into(),
                    property: MaterialProperty::BaseColor,
                },
                PropertyValue::Vector3(color),
            ),
            (
                PropertyTarget::Material {
                    material: "Animated Copper".into(),
                    property: MaterialProperty::Roughness,
                },
                PropertyValue::Scalar(roughness),
            ),
        ] {
            scene.execute(Command::SetPropertyKeyframe {
                target,
                keyframe: PropertyKeyframe {
                    frame,
                    value,
                    interpolation: Interpolation::Linear,
                },
            })?;
        }
    }
    Ok(scene)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn property_value_editor_publishes_named_accesskit_controls() {
        let context = egui::Context::default();
        context.enable_accesskit();
        let target = PropertyTarget::Modifier {
            object_id: ObjectId(1),
            modifier_id: ezee_core::ModifierId(2),
            property: ModifierProperty::BevelWidth,
        };
        let mut value = PropertyValue::Scalar(0.25);
        let mut update = None;
        for _ in 0..2 {
            let output = context.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(500.0, 300.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        value_ui(ui, &target, &mut value);
                    });
                },
            );
            if output.platform_output.accesskit_update.is_some() {
                update = output.platform_output.accesskit_update;
            }
        }
        let tree = update.expect("property value editor publishes an AccessKit tree");
        assert!(tree
            .nodes
            .iter()
            .any(|(_, node)| node.label() == Some("Width")));
    }

    #[test]
    fn target_choices_include_current_modifiers_and_deduplicate_shared_slots() {
        let mut scene = property_fixture().unwrap();
        scene
            .execute(Command::AddMaterialSlot {
                object_id: ObjectId(1),
                material: "Animated Copper".into(),
            })
            .unwrap();
        let choices = targets(&scene, ObjectId(1));
        assert_eq!(choices.len(), 10);
        assert_eq!(
            choices
                .iter()
                .filter(|target| matches!(target, PropertyTarget::Material { .. }))
                .count(),
            6
        );
        assert!(targets(&scene, ObjectId(99)).is_empty());
        assert!(choices.iter().any(step_required));
    }

    #[test]
    fn property_draft_keys_sampled_pose_and_saves_without_changing_base() {
        let mut scene = property_fixture().unwrap();
        scene.execute(Command::SetFrame { frame: 12.0 }).unwrap();
        let target = bevel_target(&scene);
        let base = scene.property_base_value(&target).unwrap();
        let mut panel = PropertyAnimationPanel::default();
        panel.select(&scene, target.clone()).unwrap();
        assert!(!panel.dirty());
        assert!(panel.pending_commands(&scene).unwrap().is_empty());
        assert_eq!(
            panel.draft.as_ref().unwrap().value,
            PropertyValue::Scalar(0.155)
        );
        panel.draft.as_mut().unwrap().value = PropertyValue::Scalar(0.2);
        assert!(panel.dirty());
        let before = scene.digest().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let commands = panel.pending_commands(&scene).unwrap();
        crate::session::save_document(&mut scene, commands, &dir.path().join("key.ezee")).unwrap();
        assert_eq!(scene.property_base_value(&target).unwrap(), base);
        assert_eq!(
            exact_key(&scene, &target, 12.0).unwrap().value,
            PropertyValue::Scalar(0.2)
        );
        assert_eq!(
            Scene::open(dir.path().join("key.ezee"))
                .unwrap()
                .digest()
                .unwrap(),
            scene.digest().unwrap()
        );
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), before);
    }

    #[test]
    fn stale_frames_sources_and_projects_cannot_commit_a_property_draft() {
        let mut scene = property_fixture().unwrap();
        let target = bevel_target(&scene);
        let mut panel = PropertyAnimationPanel::default();
        panel.select(&scene, target.clone()).unwrap();
        panel.draft.as_mut().unwrap().value = PropertyValue::Scalar(0.2);
        let mut foreign = scene.clone();
        foreign.project_id = uuid::Uuid::new_v4();
        assert!(panel.pending_commands(&foreign).is_err());
        scene.execute(Command::SetFrame { frame: 2.0 }).unwrap();
        assert!(panel.pending_commands(&scene).is_err());
        scene.execute(Command::SetFrame { frame: 0.0 }).unwrap();
        scene
            .execute(Command::SetPropertyKeyframe {
                target,
                keyframe: PropertyKeyframe {
                    frame: 0.0,
                    value: PropertyValue::Scalar(0.1),
                    interpolation: Interpolation::Linear,
                },
            })
            .unwrap();
        assert!(panel.pending_commands(&scene).is_err());
    }

    #[test]
    fn failed_property_save_preserves_draft_content_and_history() {
        let mut scene = property_fixture().unwrap();
        let target = bevel_target(&scene);
        let mut panel = PropertyAnimationPanel::default();
        panel.select(&scene, target).unwrap();
        panel.draft.as_mut().unwrap().value = PropertyValue::Scalar(0.2);
        let before = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let commands = panel.pending_commands(&scene).unwrap();
        assert!(crate::session::save_document(
            &mut scene,
            commands,
            &dir.path().join("missing/key.ezee")
        )
        .is_err());
        assert!(panel.dirty());
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        panel.reset();
        assert!(!panel.dirty());
    }

    #[test]
    fn discrete_property_targets_default_to_step_and_reset_without_scene_mutation() {
        let scene = property_fixture().unwrap();
        let target = PropertyTarget::Modifier {
            object_id: ObjectId(1),
            modifier_id: scene.object(ObjectId(1)).unwrap().modifiers[0].id(),
            property: ModifierProperty::BevelSegments,
        };
        let mut panel = PropertyAnimationPanel::default();
        panel.select(&scene, target).unwrap();
        assert_eq!(
            panel.draft.as_ref().unwrap().interpolation,
            Interpolation::Step
        );
        panel.draft.as_mut().unwrap().value = PropertyValue::Scalar(4.0);
        assert!(panel.dirty());
        panel.reset();
        assert!(panel.pending_commands(&scene).unwrap().is_empty());
        assert!(exact_key(&scene, panel.selected.as_ref().unwrap(), 0.0).is_none());
    }
}
