use crate::{
    egui, focus_outline, named_button, named_number, named_text, EzeeApp, RichText, ACCENT,
};
use ezee_core::{Command, LightPreset, PointLight, RenderSettings, Scene};

const LIGHT_PRESETS: [(LightPreset, &str); 4] = [
    (LightPreset::Studio, "Studio"),
    (LightPreset::ThreePoint, "Three-Point"),
    (LightPreset::Product, "Product"),
    (LightPreset::Overcast, "Overcast"),
];

fn preset_label(preset: LightPreset) -> &'static str {
    LIGHT_PRESETS
        .iter()
        .find(|(value, _)| *value == preset)
        .unwrap()
        .1
}

/// Retain the command intent while allowing camera/output and subsequent light edits.
pub(crate) fn render_commands(
    scene: &Scene,
    settings: &RenderSettings,
    preset: Option<LightPreset>,
) -> ezee_core::Result<Vec<Command>> {
    settings.validate()?;
    let Some(preset) = preset else {
        return Ok(vec![Command::SetRenderSettings {
            settings: settings.clone(),
        }]);
    };
    let mut before_preset = settings.clone();
    before_preset.environment = scene.render_settings.environment;
    before_preset.lights = scene.render_settings.lights.clone();
    let mut commands = Vec::new();
    if before_preset != scene.render_settings {
        commands.push(Command::SetRenderSettings {
            settings: before_preset.clone(),
        });
    }
    commands.push(Command::ApplyLightPreset { preset });
    before_preset.apply_light_preset(preset)?;
    if before_preset != *settings {
        commands.push(Command::SetRenderSettings {
            settings: settings.clone(),
        });
    }
    Ok(commands)
}

#[derive(PartialEq)]
struct PreviewKey {
    project: uuid::Uuid,
    revision: u64,
    settings: RenderSettings,
    preset: LightPreset,
}

pub(crate) struct LightPresetEditor {
    selected: LightPreset,
    pending: Option<LightPreset>,
    pub(crate) preview: Option<Scene>,
    preview_key: Option<PreviewKey>,
    error: Option<String>,
}

impl Default for LightPresetEditor {
    fn default() -> Self {
        Self {
            selected: LightPreset::Studio,
            pending: None,
            preview: None,
            preview_key: None,
            error: None,
        }
    }
}

impl LightPresetEditor {
    pub(crate) fn dirty(&self) -> bool {
        self.pending.is_some()
    }
    pub(crate) fn reset(&mut self) {
        self.pending = None;
        self.preview = None;
        self.preview_key = None;
        self.error = None;
    }
    fn stage(
        &mut self,
        settings: &mut RenderSettings,
        preset: LightPreset,
    ) -> ezee_core::Result<()> {
        let mut candidate = settings.clone();
        candidate.apply_light_preset(preset)?;
        *settings = candidate;
        self.selected = preset;
        self.pending = Some(preset);
        self.preview_key = None;
        Ok(())
    }
    pub(crate) fn commands(
        &self,
        scene: &Scene,
        settings: &RenderSettings,
    ) -> ezee_core::Result<Vec<Command>> {
        render_commands(scene, settings, self.pending)
    }
    pub(crate) fn refresh(&mut self, scene: &Scene, settings: &RenderSettings) {
        let Some(preset) = self.pending else {
            return;
        };
        let key = PreviewKey {
            project: scene.project_id,
            revision: scene.revision,
            settings: settings.clone(),
            preset,
        };
        if self.preview_key.as_ref() == Some(&key) {
            return;
        }
        self.preview_key = Some(key);
        match self
            .commands(scene, settings)
            .and_then(|commands| scene.preview_commands(commands))
        {
            Ok(preview) => {
                self.preview = Some(preview);
                self.error = None;
            }
            Err(error) => {
                self.preview = None;
                self.error = Some(error.to_string());
            }
        }
    }
}

impl EzeeApp {
    pub(crate) fn smoke_depth_of_field(
        &mut self,
        ctx: &egui::Context,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.scene = Scene::default();
        self.cancel_operation();
        for (index, position) in [[-2.0, -2.5, 0.7], [0.0, 0.0, 0.7], [2.0, 3.5, 0.7]]
            .into_iter()
            .enumerate()
        {
            self.scene.execute(Command::CreateCube {
                name: format!("Lens target {}", index + 1),
                size: 1.4,
            })?;
            let object_id = self
                .scene
                .selection()
                .active_object
                .ok_or("Missing lens target")?;
            self.scene.execute(Command::Transform {
                object_id,
                transform: ezee_core::Transform {
                    translation: position,
                    ..Default::default()
                },
            })?;
        }
        self.sync_draft();
        let before = self.scene.digest()?;
        self.render_draft.camera = ezee_core::RenderCamera {
            position: [0.0, -10.0, 3.0],
            target: [0.0, 0.0, 0.7],
            up: [0.0, 0.0, 1.0],
            aperture_radius: 0.35,
            focus_distance: (100.0_f32 + 2.3_f32.powi(2)).sqrt(),
            ..Default::default()
        };
        self.render_draft.width = 400;
        self.render_draft.height = 280;
        self.render_draft.samples = 32;
        self.render_dirty = true;
        let valid = self.render_draft.clone();
        self.render_draft.camera.focus_distance = 0.0;
        self.commit_render_settings();
        if self.scene.digest()? != before || !self.render_dirty {
            return Err("Invalid camera draft changed source".into());
        }
        self.render_draft = valid;
        let directory = tempfile::tempdir()?;
        if self.save_to(directory.path().join("missing/lens.ezee"))
            || self.scene.digest()? != before
            || !self.render_dirty
        {
            return Err("Failed lens Save changed source or lost draft".into());
        }
        let path = directory.path().join("lens.ezee");
        if !self.save_to(path.clone()) {
            return Err("Lens Save failed".into());
        }
        let saved = self.scene.digest()?;
        if Scene::open(path)?.digest()? != saved {
            return Err("Lens Save/reopen differs".into());
        }
        self.action(crate::Action::Undo);
        if self.scene.digest()? != before {
            return Err("Lens settings failed one-step Undo".into());
        }
        self.action(crate::Action::Redo);
        if self.scene.digest()? != saved {
            return Err("Lens settings failed Redo".into());
        }
        self.camera
            .set_render_camera(&self.scene.render_settings.camera);
        self.render_preview(ctx);
        self.finish_native_render_smoke(ctx)?;
        if self.render_preview.is_none() || self.scene.digest()? != saved {
            return Err("Lens render preview missing or changed source".into());
        }
        self.document_path = None;
        self.path = "untitled.ezee".into();
        self.status = "Depth of field: lens draft, invalid/failed Save, history, reopen and CPU image preview verified".into();
        Ok(())
    }
}

fn new_point_light(lights: &[PointLight]) -> Option<PointLight> {
    if lights.len() >= ezee_core::MAX_POINT_LIGHTS {
        return None;
    }
    let name = (1..=ezee_core::MAX_POINT_LIGHTS + 1)
        .map(|index| format!("Light {index}"))
        .find(|name| lights.iter().all(|light| light.name != *name))?;
    Some(PointLight {
        name,
        ..PointLight::default()
    })
}

fn vector3(ui: &mut egui::Ui, label: &str, values: &mut [f32; 3], speed: f32) -> bool {
    let mut changed = false;
    ui.label(label);
    ui.horizontal(|ui| {
        for (axis, value) in ["X", "Y", "Z"].into_iter().zip(values.iter_mut()) {
            let axis_label = ui.label(axis);
            let response = ui
                .add(egui::DragValue::new(value).speed(speed).max_decimals(3))
                .labelled_by(axis_label.id);
            let response = named_number(response, &format!("{label} {axis}"), f64::from(*value));
            if response.changed() {
                changed = true;
            }
        }
    });
    changed
}

/// Shared native render numeric/color editors; returns whether a draft changed.
fn settings_controls(ui: &mut egui::Ui, edited: &mut RenderSettings) -> bool {
    let mut changed = false;
    ui.separator();
    ui.horizontal(|ui| {
        let label = ui.label("Output");
        changed |= named_number(
            ui.add(
                egui::DragValue::new(&mut edited.width)
                    .range(1..=4096)
                    .speed(1),
            )
            .labelled_by(label.id),
            "Output width pixels",
            f64::from(edited.width),
        )
        .changed();
        ui.label("×");
        let label = ui.label("Height");
        changed |= named_number(
            ui.add(
                egui::DragValue::new(&mut edited.height)
                    .range(1..=4096)
                    .speed(1),
            )
            .labelled_by(label.id),
            "Output height pixels",
            f64::from(edited.height),
        )
        .changed();
    });
    ui.horizontal(|ui| {
        let label = ui.label("Samples");
        changed |= named_number(
            ui.add(
                egui::DragValue::new(&mut edited.samples)
                    .range(1..=256)
                    .speed(1),
            )
            .labelled_by(label.id),
            "Render samples",
            f64::from(edited.samples),
        )
        .changed();
        let label = ui.label("Bounces");
        changed |= named_number(
            ui.add(
                egui::DragValue::new(&mut edited.max_bounces)
                    .range(0..=8)
                    .speed(1),
            )
            .labelled_by(label.id),
            "Maximum ray bounces",
            f64::from(edited.max_bounces),
        )
        .changed();
        let label = ui.label("Seed");
        changed |= named_number(
            ui.add(egui::DragValue::new(&mut edited.seed).speed(1))
                .labelled_by(label.id),
            "Render random seed",
            edited.seed as f64,
        )
        .changed();
    });
    ui.separator();
    ui.label("Camera");
    changed |= vector3(ui, "Camera position", &mut edited.camera.position, 0.05);
    changed |= vector3(ui, "Camera target", &mut edited.camera.target, 0.05);
    changed |= vector3(ui, "Camera up", &mut edited.camera.up, 0.05);
    ui.horizontal(|ui| {
        let label = ui.label("FOV (°)");
        changed |= named_number(
            ui.add(
                egui::DragValue::new(&mut edited.camera.fov_degrees)
                    .range(1.0..=179.0)
                    .speed(0.5),
            )
            .labelled_by(label.id),
            "Camera field of view degrees",
            f64::from(edited.camera.fov_degrees),
        )
        .changed();
    });
    egui::CollapsingHeader::new("Depth of field")
        .id_salt("camera_depth_of_field")
        .default_open(edited.camera.aperture_radius > 0.0)
        .show(ui, |ui| {
            ui.small("Aperture radius 0 keeps everything sharp. Focus distance follows the camera's forward axis, in scene units.");
            ui.horizontal(|ui| {
                let label = ui.label("Aperture radius");
                changed |= named_number(
                    ui.add(egui::DragValue::new(&mut edited.camera.aperture_radius)
                        .speed(0.005).max_decimals(5)).labelled_by(label.id),
                    "Camera aperture radius in scene units",
                    f64::from(edited.camera.aperture_radius),
                ).changed();
            });
            ui.horizontal(|ui| {
                let label = ui.label("Focus distance");
                changed |= named_number(
                    ui.add(egui::DragValue::new(&mut edited.camera.focus_distance)
                        .speed(0.05).max_decimals(5)).labelled_by(label.id),
                    "Camera axial focus distance in scene units",
                    f64::from(edited.camera.focus_distance),
                ).changed();
            });
            ui.small("Render PNG, Render EXR and Rendered preview trace depth of field. Solid and Material preview stay sharp.");
        });
    ui.separator();
    ui.horizontal(|ui| {
        ui.label("Environment");
        let response = ui
            .color_edit_button_rgb(&mut edited.environment)
            .on_hover_text("Environment color (scene-linear RGB)");
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::ColorButton,
                response.enabled(),
                "Environment color",
            )
        });
        changed |= focus_outline(response).changed();
    });
    changed
}

impl EzeeApp {
    pub(crate) fn smoke_light_presets(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let directory = tempfile::tempdir()?;
        let original_profile = self.profile;
        let mut cases = 0;
        for profile in 0..self.profiles.len() {
            self.profile = profile;
            for (preset, _) in LIGHT_PRESETS {
                self.scene = preset_fixture()?;
                self.mode = crate::SelectionMode::Object;
                self.sync_draft();
                let before = self.scene.summary()?;
                let journal = serde_json::to_value(self.scene.command_log_file()?)?;
                self.render_draft.width = 96;
                self.render_draft.height = 64;
                self.render_draft.samples = 2;
                self.render_draft.max_bounces = 1;
                self.render_draft.seed = 73;
                self.render_draft.camera.position = [6.0, -8.0, 5.0];
                let nonlighting = self.render_draft.clone();
                self.light_presets.stage(&mut self.render_draft, preset)?;
                self.render_dirty = true;
                self.light_presets.refresh(&self.scene, &self.render_draft);
                let expected = self
                    .light_presets
                    .preview
                    .as_ref()
                    .ok_or("missing light preset preview")?
                    .digest()?;
                let mut lighting_only = nonlighting;
                lighting_only.apply_light_preset(preset)?;
                if self.render_draft != lighting_only
                    || self.scene.summary()? != before
                    || serde_json::to_value(self.scene.command_log_file()?)? != journal
                    || !self.has_pending_drafts()
                    || !self.is_dirty()
                {
                    return Err(
                        "light preset preview changed scene/history or lost camera/output drafts"
                            .into(),
                    );
                }
                let commands = self
                    .light_presets
                    .commands(&self.scene, &self.render_draft)?;
                if !commands.iter().any(|command| matches!(command, Command::ApplyLightPreset { preset: value } if *value == preset)) {
                    return Err("native preset bypassed the preset command".into());
                }
                let editor = crate::EditorState {
                    dirty: self.is_dirty(),
                    pending_drafts: self.has_pending_drafts(),
                    pending_document_action: false,
                    active_render_jobs: 0,
                };
                let request = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"command.execute","params":{
                    "project_id":self.scene.project_id,"expected_revision":self.scene.revision,
                    "commands":[{"command":"render.apply_light_preset","args":{"preset":"studio"}}]
                }}).to_string();
                let response: serde_json::Value = serde_json::from_str(
                    &crate::agent_bridge::dispatch(&mut self.scene, &request, &editor),
                )?;
                if response["error"]["data"]["code"] != "ui_busy" || self.scene.summary()? != before
                {
                    return Err("pending light preset allowed live-agent writes".into());
                }
                self.execute(Command::SetFrame { frame: 12.0 });
                if self.scene.summary()? != before {
                    return Err("pending light preset allowed native frame writes".into());
                }
                if self.save_to(directory.path().join("missing/preset.ezee"))
                    || self.scene.summary()? != before
                    || !self.light_presets.dirty()
                    || serde_json::to_value(self.scene.command_log_file()?)? != journal
                {
                    return Err(
                        "failed light preset Save changed source/history or consumed draft".into(),
                    );
                }
                let valid = self.render_draft.clone();
                self.render_draft.width = 0;
                self.light_presets.refresh(&self.scene, &self.render_draft);
                self.commit_render_settings();
                if self.scene.summary()? != before
                    || !self.light_presets.dirty()
                    || self.light_presets.preview.is_some()
                {
                    return Err("invalid render/preset draft was not rolled back".into());
                }
                self.render_draft = valid;
                self.light_presets.refresh(&self.scene, &self.render_draft);
                self.commit_render_settings();
                if self.has_pending_drafts() || self.scene.digest()? != expected {
                    return Err("light preset Apply differed from preview".into());
                }
                self.action(crate::Action::Undo);
                if self.scene.summary()?["digest"] != before["digest"] {
                    return Err("light preset undo was not one step".into());
                }
                self.action(crate::Action::Redo);
                if self.scene.digest()? != expected {
                    return Err("light preset redo lost settings".into());
                }
                self.light_presets
                    .stage(&mut self.render_draft, LightPreset::Overcast)?;
                self.render_dirty = true;
                let committed = self.scene.summary()?;
                self.action(crate::Action::Undo);
                if self.light_presets.dirty()
                    || self.render_dirty
                    || self.scene.summary()? != committed
                {
                    return Err(
                        "Undo did not cancel pending light preset without touching history".into(),
                    );
                }
                self.light_presets.stage(&mut self.render_draft, preset)?;
                self.render_dirty = true;
                self.light_presets.refresh(&self.scene, &self.render_draft);
                let save_expected = self
                    .light_presets
                    .preview
                    .as_ref()
                    .ok_or("missing Save light preset preview")?
                    .digest()?;
                let path = directory
                    .path()
                    .join(format!("preset-{profile}-{cases}.ezee"));
                if !self.save_to(path.clone())
                    || self.has_pending_drafts()
                    || self.is_dirty()
                    || self.scene.digest()? != save_expected
                    || Scene::open(path)?.digest()? != save_expected
                {
                    return Err("light preset Save/reopen lost staged settings".into());
                }
                cases += 1;
            }
        }
        self.profile = original_profile;
        self.scene = preset_fixture()?;
        self.sync_draft();
        self.mode = crate::SelectionMode::Object;
        self.light_presets
            .stage(&mut self.render_draft, LightPreset::Product)?;
        self.render_dirty = true;
        self.light_presets.refresh(&self.scene, &self.render_draft);
        self.frame_selected();
        self.status =
            format!("Light presets: {cases} cases · preview/Apply/Save/undo/agent guards verified");
        eprintln!("EZEE light presets smoke: {cases} cases across {} profiles passed; camera/output draft preservation, preview parity, invalid rollback, Save/reopen, undo/redo, and agent guards", self.profiles.len());
        Ok(())
    }

    fn render_settings_blocked(&self) -> bool {
        self.components.dirty()
            || self.draft_dirty
            || !self.modifier_drafts.is_empty()
            || !self.transform_modifier_drafts.is_empty()
            || self.simple_deform_drafts.dirty()
            || self.uv_editor.dirty()
            || !self.material_drafts.is_empty()
            || self.animation_dirty
            || self.keyframe_editor.dirty()
            || self.property_animation.dirty()
            || self.modeling_preview_pending()
            || self.loop_placement.is_some()
            || self.box_selection.is_dragging()
            || self.shape_editor.active().is_some()
            || self.document_guard.pending.is_some()
            || self.drag.is_some()
    }

    pub(super) fn reset_render_settings_draft(&mut self) {
        self.render_draft = self.scene.render_settings.clone();
        self.render_dirty = false;
        self.light_presets.reset();
    }

    fn commit_render_settings(&mut self) {
        if self.render_settings_blocked() {
            self.status = "Apply or reset other drafts before applying render settings".into();
            return;
        }
        let result = self
            .light_presets
            .commands(&self.scene, &self.render_draft)
            .and_then(|commands| {
                self.scene.execute_batch_from(
                    self.scene.project_id,
                    self.scene.revision,
                    commands,
                    false,
                    ezee_core::CommandOrigin::new("native", "render.settings"),
                )
            });
        match result {
            Ok(_) => {
                self.sync_draft();
                self.status = "Render settings applied".into();
            }
            Err(error) => {
                self.status = error.to_string();
                self.light_presets.error = Some(error.to_string());
            }
        }
    }

    pub(super) fn render_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("RENDER").small().color(ACCENT));
        if let Some(preview) = &self.render_preview {
            let dimensions = format!("{}×{} · {}", preview.width, preview.height, preview.digest);
            ui.horizontal(|ui| {
                if named_button(ui.button("Show last render"), "Show last render image").clicked() {
                    self.render_preview_open = true;
                }
                ui.small(&dimensions);
            });
        }
        let mut edited = self.render_draft.clone();
        let mut apply = false;
        let mut reset = false;
        let mut changed = false;
        let blocked = self.render_settings_blocked();
        egui::CollapsingHeader::new("Camera / lights / output")
            .default_open(
                self.options.smoke.is_some()
                    && !self.options.smoke_component_transforms
                    && !self.options.smoke_diagnostics,
            )
            .show(ui, |ui| {
                ui.small("These settings drive the deterministic CPU renderer, Render PNG and Render EXR.");
                ui.label(RichText::new("LIGHT PRESET").small().color(ACCENT));
                let mut preset = self.light_presets.selected;
                let mut preview_preset = false;
                ui.add_enabled_ui(!blocked, |ui| {
                    ui.horizontal(|ui| {
                        let combo = egui::ComboBox::new("render-light-preset", "Lighting preset")
                            .selected_text(preset_label(preset))
                            .show_ui(ui, |ui| {
                                for (value, label) in LIGHT_PRESETS {
                                    preview_preset |= focus_outline(ui.selectable_value(&mut preset, value, label)).changed();
                                }
                            });
                        focus_outline(combo.response);
                        preview_preset |= named_button(
                            ui.button("Preview preset"),
                            "Preview selected lighting preset",
                        )
                        .clicked();
                    });
                });
                if preview_preset {
                    match self.light_presets.stage(&mut edited, preset) {
                        Ok(()) => { changed = true; }
                        Err(error) => { self.light_presets.error = Some(error.to_string()); }
                    }
                }
                if self.light_presets.dirty() {
                    ui.small(format!("{} preview · replaces environment and named lights", preset_label(self.light_presets.pending.unwrap())));
                    ui.small(format!("Lights: {}", edited.lights.iter().map(|light| light.name.as_str()).collect::<Vec<_>>().join(", ")));
                    ui.small(format!("Environment: {:.3}, {:.3}, {:.3}", edited.environment[0], edited.environment[1], edited.environment[2]));
                }
                ui.small("World-space lights around the origin. Camera and output settings are kept. Apply or Save commits one undo step; Reset discards the preview.");
                if blocked { ui.small("Apply/reset other drafts before previewing a light preset."); }
                if let Some(error) = &self.light_presets.error { ui.colored_label(egui::Color32::LIGHT_RED, error); }
                changed |= settings_controls(ui, &mut edited);
                ui.label("Point lights");
                for (index, light) in edited.lights.iter_mut().enumerate() {
                    egui::CollapsingHeader::new(format!("{}  (#{})", light.name, index + 1))
                        .id_salt(("render-light", index))
                        .default_open(index == 0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let label = ui.label("Name");
                                let previous = light.name.clone();
                                let response = ui
                                    .text_edit_singleline(&mut light.name)
                                    .labelled_by(label.id);
                                changed |= named_text(
                                    response,
                                    &format!("Point light {} name", index + 1),
                                    &previous,
                                    &light.name,
                                )
                                .changed();
                            });
                            changed |= vector3(ui, &format!("Point light {} position", index + 1), &mut light.position, 0.05);
                            ui.horizontal(|ui| {
                                ui.label("Color");
                                let response = ui
                                    .color_edit_button_rgb(&mut light.color)
                                    .on_hover_text("Point light color (scene-linear RGB)");
                                response.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::ColorButton,
                                        response.enabled(),
                                        format!("Point light {} color", index + 1),
                                    )
                                });
                                changed |= focus_outline(response).changed();
                                let label = ui.label("Intensity");
                                changed |= named_number(
                                    ui
                                        .add(
                                        egui::DragValue::new(&mut light.intensity)
                                            .range(0.0..=100_000_000.0)
                                            .speed(1.0),
                                        )
                                        .labelled_by(label.id),
                                    &format!("Point light {} intensity", index + 1),
                                    f64::from(light.intensity),
                                )
                                    .changed();
                            });
                            if named_button(
                                ui.button("Remove light"),
                                &format!("Remove point light {}", index + 1),
                            )
                            .clicked()
                            {
                                light.intensity = -1.0;
                                changed = true;
                            }
                        });
                }
                edited.lights.retain(|light| light.intensity >= 0.0);
                if named_button(
                    ui
                    .add_enabled(
                        edited.lights.len() < ezee_core::MAX_POINT_LIGHTS,
                        egui::Button::new("Add point light"),
                    )
                    .on_disabled_hover_text("A scene supports up to 32 point lights"),
                    "Add point light",
                )
                .clicked()
                {
                    if let Some(light) = new_point_light(&edited.lights) {
                        edited.lights.push(light);
                        changed = true;
                    }
                }
                ui.horizontal(|ui| {
                    if named_button(
                        ui
                        .add_enabled(
                            !blocked && (changed || self.render_dirty),
                            egui::Button::new("Apply render settings"),
                        ),
                        "Apply render settings",
                    )
                    .clicked()
                    {
                        apply = true;
                    }
                    if named_button(
                        ui
                        .add_enabled(changed || self.render_dirty, egui::Button::new("Reset"))
                        ,
                        "Reset render settings draft",
                    )
                    .clicked()
                    {
                        reset = true;
                    }
                });
                if self.render_dirty || changed {
                    ui.colored_label(
                        egui::Color32::from_rgb(245, 170, 70),
                        "Render settings have unapplied changes",
                    );
                }
                ui.small("PNG and linear EXR outputs are written beside the project path by the Render buttons.");
            });
        if reset {
            self.reset_render_settings_draft();
        } else {
            if changed {
                self.render_draft = edited;
                self.render_dirty = true;
            } else if !self.render_dirty {
                self.render_draft = self.scene.render_settings.clone();
            }
            self.light_presets.refresh(&self.scene, &self.render_draft);
            if apply {
                self.commit_render_settings();
            }
        }
    }
}

fn preset_fixture() -> ezee_core::Result<Scene> {
    let mut scene = Scene::default();
    scene.execute(Command::CreateCube {
        name: "Light presets".into(),
        size: 2.0,
    })?;
    scene.execute(Command::CreateMaterial {
        material: ezee_core::Material {
            name: "Preset preview".into(),
            base_color: [0.08, 0.32, 0.46, 1.0],
            metallic: 0.45,
            roughness: 0.28,
            ..Default::default()
        },
    })?;
    scene.execute(Command::AssignMaterial {
        object_id: ezee_core::ObjectId(1),
        material: "Preset preview".into(),
    })?;
    Ok(scene)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_settings_controls_publish_named_numeric_color_and_action_controls() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut settings = RenderSettings::default();
        settings.camera.aperture_radius = 0.15;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 600.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    settings_controls(ui, &mut settings);
                });
            },
        );
        let tree = output
            .platform_output
            .accesskit_update
            .expect("render controls publish an AccessKit tree");
        let labels: Vec<String> = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label().map(ToOwned::to_owned))
            .collect();
        for expected in [
            "Output width pixels",
            "Output height pixels",
            "Render samples",
            "Maximum ray bounces",
            "Render random seed",
            "Camera position X",
            "Camera field of view degrees",
            "Camera aperture radius in scene units",
            "Camera axial focus distance in scene units",
            "Environment color",
        ] {
            assert!(
                labels.iter().any(|label| label == expected),
                "missing AccessKit render label {expected:?}; labels={labels:?}"
            );
        }
        let width = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Output width pixels"))
            .map(|(_, node)| node)
            .expect("width node");
        assert_eq!(width.role(), egui::accesskit::Role::SpinButton);
        assert_eq!(width.numeric_value(), Some(f64::from(settings.width)));
        assert!(!width.labelled_by().is_empty());
    }

    #[test]
    fn light_presets_preserve_camera_output_drafts_and_save_as_one_command_transaction() {
        let directory = tempfile::tempdir().unwrap();
        for (index, (preset, _)) in LIGHT_PRESETS.into_iter().enumerate() {
            let mut scene = preset_fixture().unwrap();
            let before = scene.digest().unwrap();
            let mut draft = scene.render_settings.clone();
            draft.camera.position = [7.0, -9.0, 6.0];
            draft.camera.fov_degrees = 60.0;
            draft.width = 160;
            draft.height = 90;
            draft.samples = 3;
            draft.max_bounces = 1;
            draft.seed = 19;
            let mut expected = draft.clone();
            expected.apply_light_preset(preset).unwrap();
            let mut editor = LightPresetEditor::default();
            editor.stage(&mut draft, preset).unwrap();
            editor.refresh(&scene, &draft);
            assert_eq!(draft, expected);
            assert_eq!(editor.preview.as_ref().unwrap().render_settings, expected);
            assert_eq!(scene.digest().unwrap(), before);
            let preview_digest = editor.preview.as_ref().unwrap().digest().unwrap();
            let commands = editor.commands(&scene, &draft).unwrap();
            assert!(commands.iter().any(|command| matches!(command, Command::ApplyLightPreset { preset: value } if *value == preset)));
            let path = directory.path().join(format!("light-preset-{index}.ezee"));
            crate::session::save_document(&mut scene, commands, &path).unwrap();
            assert_eq!(scene.digest().unwrap(), preview_digest);
            assert_eq!(Scene::open(path).unwrap().render_settings, expected);
            scene.undo().unwrap();
            assert_eq!(scene.digest().unwrap(), before);
            scene.redo().unwrap();
            assert_eq!(scene.render_settings, expected);
        }
    }

    #[test]
    fn manual_lighting_edits_after_a_preset_are_retained_and_failed_save_preserves_draft() {
        let mut scene = preset_fixture().unwrap();
        let before = scene.summary().unwrap();
        let mut draft = scene.render_settings.clone();
        let mut editor = LightPresetEditor::default();
        editor.stage(&mut draft, LightPreset::ThreePoint).unwrap();
        draft.lights[0].intensity = 47.0;
        draft.lights[0].name = "Custom key".into();
        draft.environment = [0.12, 0.21, 0.31];
        editor.refresh(&scene, &draft);
        assert_eq!(editor.preview.as_ref().unwrap().render_settings, draft);
        let commands = editor.commands(&scene, &draft).unwrap();
        assert!(matches!(
            commands.first(),
            Some(Command::ApplyLightPreset { .. })
        ));
        assert!(matches!(
            commands.last(),
            Some(Command::SetRenderSettings { .. })
        ));
        let directory = tempfile::tempdir().unwrap();
        assert!(crate::session::save_document(
            &mut scene,
            commands.clone(),
            &directory.path().join("missing/preset.ezee")
        )
        .is_err());
        assert_eq!(scene.summary().unwrap(), before);
        assert!(editor.dirty());
        scene
            .execute_batch(scene.project_id, scene.revision, commands, false)
            .unwrap();
        assert_eq!(scene.render_settings, draft);
        editor.reset();
        assert!(!editor.dirty());
        assert!(editor.preview.is_none());
    }

    #[test]
    fn invalid_render_drafts_never_replace_preview_or_change_the_scene() {
        let scene = preset_fixture().unwrap();
        let before = scene.summary().unwrap();
        let mut editor = LightPresetEditor::default();
        let mut draft = scene.render_settings.clone();
        draft.width = 0;
        let invalid = draft.clone();
        assert!(editor.stage(&mut draft, LightPreset::Product).is_err());
        assert_eq!(draft, invalid);
        assert!(!editor.dirty());
        draft = scene.render_settings.clone();
        editor.stage(&mut draft, LightPreset::Product).unwrap();
        editor.refresh(&scene, &draft);
        assert!(editor.preview.is_some());
        draft.camera.up = [0.0; 3];
        editor.refresh(&scene, &draft);
        assert!(editor.preview.is_none());
        assert!(editor.error.is_some());
        assert!(editor.commands(&scene, &draft).is_err());
        assert_eq!(scene.summary().unwrap(), before);
    }

    #[test]
    fn adding_lights_fills_unused_names_after_removal_and_stops_at_the_shared_limit() {
        let mut lights = vec![PointLight::default()];
        for _ in 1..ezee_core::MAX_POINT_LIGHTS {
            lights.push(new_point_light(&lights).unwrap());
        }
        assert!(new_point_light(&lights).is_none());
        let removed = lights.remove(2);
        let added = new_point_light(&lights).unwrap();
        assert_eq!(added.name, removed.name);
        lights.push(added);
        ezee_core::RenderSettings {
            lights,
            ..Default::default()
        }
        .validate()
        .unwrap();
    }
}
