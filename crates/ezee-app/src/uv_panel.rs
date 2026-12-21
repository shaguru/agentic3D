//! Numeric source-UV edits remain staged until Apply or Save.
use crate::uv_canvas::{LayoutSelectionMode, LayoutSelectionOp, UvCorner};
use crate::{egui, named_button, named_checkbox, named_number, named_text, EzeeApp, ACCENT};
use eframe::egui::RichText;
use ezee_core::{Command, ComponentId, EdgeRef, EzeeError, FaceUv, Mesh, ObjectId, Scene};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq)]
struct Parameters {
    /// None transforms existing coordinates; Some stages a face grid layout.
    pack_padding: Option<f32>,
    /// Pack complete connected charts as uniformly scaled units.
    island_pack_padding: Option<f32>,
    /// Stage a bounded, explicit planar projection through `mesh.uv_set`.
    planar_unwrap: bool,
    /// Stage explicit seams for selected interior source edges.
    seam_authoring: bool,
    /// Stage deterministic connected-island unwrap through `mesh.uv_set`.
    unwrap_islands: bool,
    /// Solve curved disk charts through the shared conformal command.
    conformal_unwrap: bool,
    translation: [f32; 2],
    rotation_degrees: f32,
    scale: [f32; 2],
    pivot: [f32; 2],
}

impl Default for Parameters {
    fn default() -> Self {
        Self {
            pack_padding: None,
            island_pack_padding: None,
            planar_unwrap: false,
            seam_authoring: false,
            unwrap_islands: false,
            conformal_unwrap: false,
            translation: [0.0; 2],
            rotation_degrees: 0.0,
            scale: [1.0; 2],
            pivot: [0.0; 2],
        }
    }
}

#[derive(Clone)]
struct Draft {
    project: uuid::Uuid,
    object_id: ObjectId,
    source: Mesh,
    face_ids: Vec<ComponentId>,
    selected_only: bool,
    parameters: Parameters,
    planar_uvs: Option<Vec<FaceUv>>,
    unwrap_uvs: Option<Vec<FaceUv>>,
    seam_edges: Vec<EdgeRef>,
    seam_uvs: Option<Vec<FaceUv>>,
    corner_uvs: Option<Vec<FaceUv>>,
}

impl Draft {
    fn command(&self, scene: &Scene) -> ezee_core::Result<Command> {
        if self.project != scene.project_id || scene.object(self.object_id)?.mesh != self.source {
            return Err(EzeeError::InvalidArgument(
                "The source UV mesh changed; reset this UV Transform draft before continuing."
                    .into(),
            ));
        }
        if let Some(faces) = &self.corner_uvs {
            // Keep invalid entered values in the editable draft, but never let
            // Apply or Save publish them or retain an old valid preview.
            let mut candidate = self.source.clone();
            candidate.set_uv0(faces)?;
            return Ok(Command::UvSet {
                object_id: self.object_id,
                faces: faces.clone(),
            });
        }
        if self.selected_only && self.face_ids.is_empty() {
            return Err(EzeeError::InvalidArgument("Selected faces only needs at least one selected mapped face; it never falls back to all faces.".into()));
        }
        if self.parameters.conformal_unwrap {
            return Ok(Command::UvUnwrapConformal {
                object_id: self.object_id,
                face_ids: self.face_ids.clone(),
            });
        }
        if self.parameters.seam_authoring {
            let faces = self.seam_uvs.as_ref().ok_or_else(|| {
                EzeeError::InvalidArgument("UV seam draft has no staged edge split".into())
            })?;
            return Ok(Command::UvSet {
                object_id: self.object_id,
                faces: faces.clone(),
            });
        }
        if self.parameters.unwrap_islands {
            let faces = self.unwrap_uvs.as_ref().ok_or_else(|| {
                EzeeError::InvalidArgument("UV unwrap draft has no staged island layout".into())
            })?;
            return Ok(Command::UvSet {
                object_id: self.object_id,
                faces: faces.clone(),
            });
        }
        if self.parameters.planar_unwrap {
            let faces = self.planar_uvs.as_ref().ok_or_else(|| {
                EzeeError::InvalidArgument("planar UV unwrap has no staged projection".into())
            })?;
            return Ok(Command::UvSet {
                object_id: self.object_id,
                faces: faces.clone(),
            });
        }
        if let Some(padding) = self.parameters.island_pack_padding {
            return Ok(Command::UvPackIslands {
                object_id: self.object_id,
                face_ids: self.face_ids.clone(),
                padding,
            });
        }
        if let Some(padding) = self.parameters.pack_padding {
            return Ok(Command::UvPackGrid {
                object_id: self.object_id,
                face_ids: self.face_ids.clone(),
                padding,
            });
        }
        Ok(Command::UvTransform {
            object_id: self.object_id,
            face_ids: self.face_ids.clone(),
            translation: self.parameters.translation,
            rotation_degrees: self.parameters.rotation_degrees,
            scale: self.parameters.scale,
            pivot: self.parameters.pivot,
        })
    }
}

#[derive(Default)]
pub(crate) struct UvTransformEditor {
    pub open: bool,
    selected_only: bool,
    draft: Option<Draft>,
    preview: Option<Scene>,
    preview_key: Option<PreviewKey>,
    error: Option<String>,
    layout_selection: Vec<ComponentId>,
    layout_selection_active: bool,
    layout_target: Option<(uuid::Uuid, ObjectId, Mesh)>,
    layout_interaction: crate::uv_canvas::LayoutInteraction,
    drag_base_translation: Option<[f32; 2]>,
    selection_mode: LayoutSelectionMode,
    corner_selection: Vec<UvCorner>,
    active_corner: Option<UvCorner>,
    corner_delta: [f32; 2],
    corner_drag_base: Option<Vec<FaceUv>>,
    corner_delta_base: Option<Vec<FaceUv>>,
    /// Native authoring fields for additional persisted UV attributes.
    named_uv_name: String,
    named_uv_selected: String,
    named_uv_translation: [f32; 2],
    named_uv_rotation_degrees: f32,
    named_uv_scale: [f32; 2],
    named_uv_pivot: [f32; 2],
}

#[derive(PartialEq)]
struct PreviewKey {
    project: uuid::Uuid,
    revision: u64,
    source_matches: bool,
    object_id: ObjectId,
    parameters: Parameters,
    face_ids: Vec<ComponentId>,
    seam_edges: Vec<EdgeRef>,
    selected_only: bool,
    corner_uvs: Option<Vec<FaceUv>>,
}

impl UvTransformEditor {
    pub fn dirty(&self) -> bool {
        self.draft.is_some()
    }
    pub fn object_id(&self) -> Option<ObjectId> {
        self.draft.as_ref().map(|draft| draft.object_id)
    }
    pub fn reset(&mut self) {
        self.clear_draft();
        self.layout_interaction = crate::uv_canvas::LayoutInteraction::default();
        self.layout_selection_active = false;
        self.drag_base_translation = None;
        self.corner_drag_base = None;
        self.corner_delta_base = None;
        self.corner_delta = [0.0; 2];
    }
    fn clear_draft(&mut self) {
        self.draft = None;
        self.preview = None;
        self.preview_key = None;
        self.error = None;
    }
    fn sync_layout_target(&mut self, scene: &Scene, object_id: ObjectId, mesh: &Mesh) {
        if self.dirty() {
            return;
        }
        let matches = self
            .layout_target
            .as_ref()
            .is_some_and(|(project, object, source)| {
                *project == scene.project_id && *object == object_id && source == mesh
            });
        if !matches {
            self.layout_selection.clear();
            self.layout_selection_active = false;
            self.layout_interaction = crate::uv_canvas::LayoutInteraction::default();
            self.drag_base_translation = None;
            self.corner_selection.clear();
            self.active_corner = None;
            self.corner_drag_base = None;
            self.corner_delta_base = None;
            self.corner_delta = [0.0; 2];
            self.layout_target = Some((scene.project_id, object_id, mesh.clone()));
        }
    }
    pub fn pending_commands(&self, scene: &Scene) -> ezee_core::Result<Vec<Command>> {
        self.draft.as_ref().map_or(Ok(Vec::new()), |draft| {
            draft.command(scene).map(|command| vec![command])
        })
    }
    fn corner_payload(&self) -> Vec<FaceUv> {
        self.draft
            .as_ref()
            .and_then(|draft| draft.corner_uvs.clone())
            .unwrap_or_default()
    }
    fn set_selection_mode(&mut self, mode: LayoutSelectionMode) -> ezee_core::Result<()> {
        if mode != self.selection_mode && self.dirty() {
            return Err(EzeeError::InvalidArgument(
                "Apply or reset the UV draft before changing selection mode.".into(),
            ));
        }
        self.selection_mode = mode;
        self.layout_interaction = crate::uv_canvas::LayoutInteraction::default();
        self.corner_drag_base = None;
        Ok(())
    }
    fn select_corner(&mut self, corner: UvCorner, operation: LayoutSelectionOp, dragging: bool) {
        match operation {
            LayoutSelectionOp::Replace if !dragging || !self.corner_selection.contains(&corner) => {
                self.corner_selection = vec![corner];
            }
            LayoutSelectionOp::Add => {
                self.corner_selection.push(corner);
                self.corner_selection.sort_unstable();
                self.corner_selection.dedup();
            }
            LayoutSelectionOp::Subtract => self.corner_selection.retain(|handle| *handle != corner),
            _ => {}
        }
        self.active_corner = self
            .corner_selection
            .contains(&corner)
            .then_some(corner)
            .or_else(|| self.corner_selection.first().copied());
        self.corner_delta = [0.0; 2];
        self.corner_delta_base = None;
    }
    fn stage_corner_edit(
        &mut self,
        scene: &Scene,
        object_id: ObjectId,
        handles: &[UvCorner],
        edit: CornerEdit,
        baseline: Option<&[FaceUv]>,
    ) -> ezee_core::Result<()> {
        if let Some(draft) = &self.draft {
            if draft.corner_uvs.is_none() {
                return Err(EzeeError::InvalidArgument(
                    "Apply or reset the current UV operation before editing corners.".into(),
                ));
            }
            if draft.project != scene.project_id
                || draft.object_id != object_id
                || scene.object(object_id)?.mesh != draft.source
            {
                return Err(EzeeError::InvalidArgument(
                    "The source UV mesh changed; reset the UV corner draft before continuing."
                        .into(),
                ));
            }
        }
        let source = self.draft.as_ref().map_or_else(
            || scene.object(object_id).map(|object| object.mesh.clone()),
            |draft| Ok(draft.source.clone()),
        )?;
        let previous = self.corner_payload();
        let faces = edited_corner_payload(&source, baseline.unwrap_or(&previous), handles, edit)?;
        self.draft = Some(Draft {
            project: scene.project_id,
            object_id,
            source,
            face_ids: faces.iter().map(|face| face.face_id).collect(),
            selected_only: false,
            parameters: Parameters::default(),
            planar_uvs: None,
            unwrap_uvs: None,
            seam_edges: Vec::new(),
            seam_uvs: None,
            corner_uvs: Some(faces),
        });
        self.preview_key = None;
        self.refresh(scene);
        Ok(())
    }
    fn corner_controls(
        &mut self,
        ui: &mut egui::Ui,
        scene: &Scene,
        object_id: ObjectId,
        source: &Mesh,
    ) {
        ui.small("Click selects one face-local corner. Shift adds; Ctrl subtracts. Repeat clicks cycle overlaps. Each row is an independent handle; no welding.");
        let handles: Vec<_> = source
            .uv0
            .iter()
            .flat_map(|(face_id, corners)| {
                (0..corners.len()).map(move |index| UvCorner {
                    face_id: *face_id,
                    index,
                })
            })
            .collect();
        let payload = self.corner_payload();
        ui.label(format!(
            "{} corners selected / {} mapped corners",
            self.corner_selection.len(),
            handles.len()
        ));
        egui::ScrollArea::vertical()
            .id_salt("uv_corner_handles")
            .max_height(125.0)
            .show_rows(ui, 20.0, handles.len(), |ui, rows| {
                for index in rows {
                    let handle = handles[index];
                    let uv = corner_value(source, &payload, handle).unwrap_or([f32::NAN; 2]);
                    let active = if self.active_corner == Some(handle) {
                        "Active · "
                    } else {
                        ""
                    };
                    let label = format!(
                        "{active}Face #{} · corner {} · U {:.5} V {:.5}",
                        handle.face_id.0, handle.index, uv[0], uv[1]
                    );
                    let row = format!(
                        "{active}Face #{} · corner {}",
                        handle.face_id.0, handle.index
                    );
                    if named_button(
                        ui.selectable_label(self.corner_selection.contains(&handle), row),
                        &label,
                    )
                    .on_hover_text(&label)
                    .clicked()
                    {
                        let operation = ui.input(|input| {
                            if input.modifiers.ctrl {
                                LayoutSelectionOp::Subtract
                            } else if input.modifiers.shift {
                                LayoutSelectionOp::Add
                            } else {
                                LayoutSelectionOp::Replace
                            }
                        });
                        self.select_corner(handle, operation, false);
                    }
                }
            });
        if let Some(handle) = self.active_corner {
            let mut value =
                corner_value(source, &self.corner_payload(), handle).unwrap_or([0.0; 2]);
            let mut changed = false;
            ui.label(format!(
                "Active: face #{} / corner {} (zero-based)",
                handle.face_id.0, handle.index
            ));
            ui.horizontal(|ui| {
                for (axis, coordinate) in ["U", "V"].into_iter().zip(&mut value) {
                    let label = ui.label(axis);
                    changed |= named_number(
                        ui.add(egui::DragValue::new(coordinate).speed(0.001))
                            .labelled_by(label.id),
                        &format!("Active UV corner {axis}"),
                        f64::from(*coordinate),
                    )
                    .changed();
                }
            });
            if changed {
                self.corner_delta = [0.0; 2];
                self.corner_delta_base = None;
                if let Err(error) = self.stage_corner_edit(
                    scene,
                    object_id,
                    &[handle],
                    CornerEdit::Position(value),
                    None,
                ) {
                    self.error = Some(error.to_string());
                }
            }
        } else {
            ui.label("Active: select a face-local corner (zero-based index)");
            ui.add_enabled_ui(false, |ui| {
                ui.horizontal(|ui| {
                    for axis in ["U", "V"] {
                        ui.label(axis);
                        ui.add(egui::DragValue::new(&mut 0.0_f32));
                    }
                });
            });
        }
        let mut delta = self.corner_delta;
        let mut changed = false;
        ui.add_enabled_ui(!self.corner_selection.is_empty(), |ui| {
            ui.horizontal(|ui| {
                ui.label("Selected delta");
                for (axis, coordinate) in ["U", "V"].into_iter().zip(&mut delta) {
                    let label = ui.label(axis);
                    changed |= named_number(
                        ui.add(egui::DragValue::new(coordinate).speed(0.001))
                            .labelled_by(label.id),
                        &format!("Selected UV corners delta {axis}"),
                        f64::from(*coordinate),
                    )
                    .changed();
                }
            });
        });
        if changed {
            let baseline = self
                .corner_delta_base
                .clone()
                .unwrap_or_else(|| self.corner_payload());
            self.corner_delta_base = Some(baseline.clone());
            self.corner_delta = delta;
            let handles = self.corner_selection.clone();
            if let Err(error) = self.stage_corner_edit(
                scene,
                object_id,
                &handles,
                CornerEdit::Delta(delta),
                Some(&baseline),
            ) {
                self.error = Some(error.to_string());
            }
        }
        ui.small("U/V edits the active corner. Delta offsets selected corners from the start of this numeric edit; selecting a handle starts a new delta. Values must be finite and within ±1,000,000.");
    }
    fn stage(
        &mut self,
        scene: &Scene,
        object_id: ObjectId,
        mut parameters: Parameters,
    ) -> ezee_core::Result<()> {
        if self
            .draft
            .as_ref()
            .is_some_and(|draft| draft.corner_uvs.is_some())
        {
            return Err(EzeeError::InvalidArgument(
                "Apply or reset the UV corner draft before changing UV operation.".into(),
            ));
        }
        if parameters == Parameters::default() {
            self.clear_draft();
            return Ok(());
        }
        let layout_selection_active = self.layout_selection_active;
        let layout_selection = self.layout_selection.clone();
        if let Some(draft) = &mut self.draft {
            if draft.project != scene.project_id || draft.object_id != object_id {
                return Err(EzeeError::InvalidArgument(
                    "Reset the current UV Transform draft before changing its target.".into(),
                ));
            }
            if layout_selection_active {
                draft.face_ids = layout_selection;
            }
            if (parameters.unwrap_islands || parameters.conformal_unwrap)
                && draft.selected_only
                && draft.face_ids.is_empty()
            {
                return Err(EzeeError::InvalidArgument(
                    "Selected island unwrap needs at least one selected mapped face; it never falls back to all faces.".into(),
                ));
            }
            if layout_selection_active
                && parameters.pack_padding.is_none()
                && !parameters.planar_unwrap
                && parameters.rotation_degrees != 0.0
            {
                if let Some(pivot) = selection_pivot(&draft.source, &draft.face_ids) {
                    parameters.pivot = pivot;
                }
            }
            draft.parameters = parameters;
            if draft.parameters.seam_authoring {
                draft.seam_edges = scene.selection().edges.clone();
            }
            draft.planar_uvs = if draft.parameters.planar_unwrap {
                Some(draft.source.planar_unwrap_uv0(&draft.face_ids)?)
            } else {
                None
            };
            draft.seam_uvs = if draft.parameters.seam_authoring {
                Some(draft.source.author_uv0_seams(&draft.seam_edges)?)
            } else {
                None
            };
            draft.unwrap_uvs = if draft.parameters.unwrap_islands {
                Some(draft.source.unwrap_uv0_islands(&draft.face_ids)?)
            } else {
                None
            };
        } else {
            let source = scene.object(object_id)?.mesh.clone();
            let face_ids = if self.layout_selection_active {
                self.layout_selection.clone()
            } else if self.selected_only {
                if self.layout_selection.is_empty() {
                    scene.selection().faces.clone()
                } else {
                    self.layout_selection.clone()
                }
            } else {
                self.layout_selection.clone()
            };
            if (parameters.unwrap_islands || parameters.conformal_unwrap)
                && self.selected_only
                && face_ids.is_empty()
            {
                return Err(EzeeError::InvalidArgument(
                    "Selected island unwrap needs at least one selected mapped face; it never falls back to all faces.".into(),
                ));
            }
            if self.layout_selection_active
                && parameters.pack_padding.is_none()
                && !parameters.planar_unwrap
                && parameters.rotation_degrees != 0.0
            {
                if let Some(pivot) = selection_pivot(&source, &face_ids) {
                    parameters.pivot = pivot;
                }
            }
            let planar_uvs = if parameters.planar_unwrap {
                Some(source.planar_unwrap_uv0(&face_ids)?)
            } else {
                None
            };
            let seam_edges = scene.selection().edges.clone();
            let seam_uvs = if parameters.seam_authoring {
                Some(source.author_uv0_seams(&seam_edges)?)
            } else {
                None
            };
            let unwrap_uvs = if parameters.unwrap_islands {
                Some(source.unwrap_uv0_islands(&face_ids)?)
            } else {
                None
            };
            self.draft = Some(Draft {
                project: scene.project_id,
                object_id,
                source,
                face_ids,
                selected_only: self.selected_only,
                parameters,
                planar_uvs,
                unwrap_uvs,
                seam_edges,
                seam_uvs,
                corner_uvs: None,
            });
        }
        Ok(())
    }
    fn refresh(&mut self, scene: &Scene) {
        let Some(draft) = &self.draft else {
            return;
        };
        let key = PreviewKey {
            project: scene.project_id,
            revision: scene.revision,
            source_matches: scene
                .object(draft.object_id)
                .is_ok_and(|object| object.mesh == draft.source),
            object_id: draft.object_id,
            parameters: draft.parameters.clone(),
            face_ids: draft.face_ids.clone(),
            seam_edges: draft.seam_edges.clone(),
            selected_only: draft.selected_only,
            corner_uvs: draft.corner_uvs.clone(),
        };
        if self.preview_key.as_ref() == Some(&key) {
            return;
        }
        self.preview_key = Some(key);
        match draft
            .command(scene)
            .and_then(|command| scene.preview_commands(vec![command]))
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

#[derive(Clone, Copy)]
enum CornerEdit {
    Position([f32; 2]),
    Delta([f32; 2]),
}

fn edited_corner_payload(
    source: &Mesh,
    staged: &[FaceUv],
    handles: &[UvCorner],
    edit: CornerEdit,
) -> ezee_core::Result<Vec<FaceUv>> {
    if handles.is_empty() {
        return Err(EzeeError::InvalidArgument("Select at least one mapped UV corner; an empty corner selection never edits every corner.".into()));
    }
    let mut faces: BTreeMap<_, _> = staged
        .iter()
        .map(|face| (face.face_id, face.corners.clone()))
        .collect();
    for handle in handles.iter().copied().collect::<BTreeSet<_>>() {
        let original = source.uv0.get(&handle.face_id).ok_or_else(|| {
            EzeeError::InvalidArgument(
                "The selected UV corner belongs to an unmapped or unknown face.".into(),
            )
        })?;
        if handle.index >= original.len() {
            return Err(EzeeError::InvalidArgument(
                "The selected UV corner index is outside its source face.".into(),
            ));
        }
        let corners = faces
            .entry(handle.face_id)
            .or_insert_with(|| original.clone());
        corners[handle.index] = match edit {
            CornerEdit::Position(value) => value,
            CornerEdit::Delta(delta) => [
                corners[handle.index][0] + delta[0],
                corners[handle.index][1] + delta[1],
            ],
        };
    }
    Ok(faces
        .into_iter()
        .map(|(face_id, corners)| FaceUv { face_id, corners })
        .collect())
}

fn corner_value(source: &Mesh, staged: &[FaceUv], handle: UvCorner) -> Option<[f32; 2]> {
    staged
        .iter()
        .find(|face| face.face_id == handle.face_id)
        .and_then(|face| face.corners.get(handle.index))
        .or_else(|| source.uv0.get(&handle.face_id)?.get(handle.index))
        .copied()
}

fn bounds(
    mesh: &Mesh,
    face_ids: &[ComponentId],
    selected_only: bool,
) -> Option<([f32; 2], [f32; 2])> {
    let mut min = [f32::INFINITY; 2];
    let mut max = [f32::NEG_INFINITY; 2];
    for (face, corners) in &mesh.uv0 {
        if selected_only && !face_ids.contains(face) {
            continue;
        }
        for corner in corners {
            for axis in 0..2 {
                min[axis] = min[axis].min(corner[axis]);
                max[axis] = max[axis].max(corner[axis]);
            }
        }
    }
    min[0].is_finite().then_some((min, max))
}

fn selection_pivot(mesh: &Mesh, face_ids: &[ComponentId]) -> Option<[f32; 2]> {
    if face_ids.is_empty() {
        return None;
    }
    let mut min = [f32::INFINITY; 2];
    let mut max = [f32::NEG_INFINITY; 2];
    for face_id in face_ids {
        let Some(corners) = mesh.uv0.get(face_id) else {
            continue;
        };
        for corner in corners {
            for axis in 0..2 {
                min[axis] = min[axis].min(corner[axis]);
                max[axis] = max[axis].max(corner[axis]);
            }
        }
    }
    min[0]
        .is_finite()
        .then_some([(min[0] + max[0]) * 0.5, (min[1] + max[1]) * 0.5])
}

impl EzeeApp {
    pub(crate) fn smoke_conformal_uv(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let directory = tempfile::tempdir()?;
        let original_profile = self.profile;
        let parameters = Parameters {
            conformal_unwrap: true,
            ..Parameters::default()
        };
        for profile in 0..self.profiles.len() {
            self.cancel_operation();
            self.uv_editor = UvTransformEditor::default();
            self.scene = Scene::default();
            self.scene.execute(Command::CreateCylinder {
                name: "Conformal seam-cut cylinder".into(),
                radius: 1.0,
                depth: 2.0,
                segments: 12,
                height_segments: 3,
                capped: false,
            })?;
            self.sync_draft();
            self.mode = crate::SelectionMode::Face;
            self.profile = profile;
            let before = self.scene.summary()?;
            let journal = serde_json::to_value(self.scene.command_log_file()?)?;
            self.uv_editor
                .stage(&self.scene, ObjectId(1), parameters.clone())?;
            self.uv_editor.refresh(&self.scene);
            let expected = self
                .uv_editor
                .preview
                .as_ref()
                .ok_or_else(|| format!("Conformal preview missing: {:?}", self.uv_editor.error))?
                .digest()?;
            if !self.has_pending_drafts() || !self.is_dirty() || self.scene.summary()? != before {
                return Err("Conformal preview changed source or bypassed draft guards".into());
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
                return Err("Conformal draft allowed live-agent writes".into());
            }
            if self.save_to(directory.path().join("missing/conformal.ezee"))
                || self.scene.summary()? != before
                || serde_json::to_value(self.scene.command_log_file()?)? != journal
                || !self.uv_editor.dirty()
            {
                return Err(
                    "Failed conformal Save changed source/history or consumed the draft".into(),
                );
            }
            self.commit_uv_transform();
            if self.uv_editor.dirty() || self.scene.digest()? != expected {
                return Err("Conformal Apply differed from preview".into());
            }
            if self.scene.command_log_file()?.replay()?.digest()? != expected {
                return Err("Conformal command replay differs".into());
            }
            self.action(crate::Action::Undo);
            if self.scene.summary()?["digest"] != before["digest"] {
                return Err("Conformal Undo did not restore source in one step".into());
            }
            self.action(crate::Action::Redo);
            if self.scene.digest()? != expected {
                return Err("Conformal Redo differs".into());
            }
            self.action(crate::Action::Undo);
            self.uv_editor
                .stage(&self.scene, ObjectId(1), parameters.clone())?;
            self.uv_editor.refresh(&self.scene);
            let save_expected = self
                .uv_editor
                .preview
                .as_ref()
                .ok_or("Missing second conformal preview")?
                .digest()?;
            let path = directory.path().join(format!("conformal-{profile}.ezee"));
            if !self.save_to(path.clone())
                || self.scene.digest()? != save_expected
                || Scene::open(path)?.digest()? != save_expected
                || self.uv_editor.dirty()
            {
                return Err("Conformal Save/reopen differs or retained a committed draft".into());
            }
            let source = self.scene.summary()?;
            let journal = serde_json::to_value(self.scene.command_log_file()?)?;
            self.uv_editor.selected_only = true;
            self.uv_editor.layout_selection_active = true;
            self.uv_editor.layout_selection =
                vec![self.scene.object(ObjectId(1))?.mesh.faces[0].id];
            self.uv_editor
                .stage(&self.scene, ObjectId(1), parameters.clone())?;
            self.uv_editor.refresh(&self.scene);
            let path = directory
                .path()
                .join(format!("invalid-conformal-{profile}.ezee"));
            std::fs::write(&path, b"unchanged conformal destination")?;
            if self.uv_editor.preview.is_some()
                || !self
                    .uv_editor
                    .error
                    .as_deref()
                    .is_some_and(|e| e.contains("whole-chart"))
                || self.save_to(path.clone())
                || std::fs::read(path)? != b"unchanged conformal destination"
                || self.scene.summary()? != source
                || serde_json::to_value(self.scene.command_log_file()?)? != journal
                || !self.uv_editor.dirty()
            {
                return Err(
                    "Invalid conformal scope changed source/destination or consumed draft".into(),
                );
            }
            self.uv_editor.reset();
        }
        self.profile = original_profile;
        self.action(crate::Action::Undo);
        self.uv_editor = UvTransformEditor::default();
        self.uv_editor.stage(&self.scene, ObjectId(1), parameters)?;
        self.uv_editor.refresh(&self.scene);
        self.uv_editor.open = true;
        self.document_path = None;
        self.path = "untitled.ezee".into();
        self.frame_all();
        self.status=format!("Conformal UV: curved cylinder preview, Apply, failed/valid Save, one-step history, replay and agent guards verified across {} profiles",self.profiles.len());
        eprintln!("{}", self.status);
        Ok(())
    }

    pub(crate) fn smoke_uv_transform(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let directory = tempfile::tempdir()?;
        let original_profile = self.profile;
        let mut cases = 0;
        for profile in 0..self.profiles.len() {
            self.profile = profile;
            for selected_only in [false, true] {
                self.scene = fixture()?;
                self.mode = crate::SelectionMode::Face;
                let face = self.scene.object(ObjectId(1))?.mesh.faces[0].id;
                self.scene.execute(Command::SelectFaces {
                    object_id: ObjectId(1),
                    face_ids: vec![face],
                })?;
                self.sync_draft();
                self.uv_editor.selected_only = selected_only;
                self.uv_editor
                    .stage(&self.scene, ObjectId(1), edited_parameters())?;
                self.uv_editor.refresh(&self.scene);
                let expected = self
                    .uv_editor
                    .preview
                    .as_ref()
                    .ok_or("UV transform preview missing")?
                    .digest()?;
                let before = self.scene.summary()?;
                let journal = serde_json::to_value(self.scene.command_log_file()?)?;
                if !self.has_pending_drafts() || !self.is_dirty() {
                    return Err("UV transform draft bypassed document guards".into());
                }
                let editor = crate::EditorState {
                    dirty: self.is_dirty(),
                    pending_drafts: self.has_pending_drafts(),
                    pending_document_action: false,
                    active_render_jobs: 0,
                };
                let request = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"command.execute","params":{
                    "project_id":self.scene.project_id,"expected_revision":self.scene.revision,
                    "commands":[{"command":"scene.rename","args":{"object_id":1,"name":"Blocked"}}]
                }}).to_string();
                let response: serde_json::Value = serde_json::from_str(
                    &crate::agent_bridge::dispatch(&mut self.scene, &request, &editor),
                )?;
                if response["error"]["data"]["code"] != "ui_busy" || self.scene.summary()? != before
                {
                    return Err("UV draft allowed live-agent writes".into());
                }
                self.execute(Command::SetFrame { frame: 12.0 });
                if self.scene.summary()? != before {
                    return Err("UV draft allowed native frame changes".into());
                }
                if self.save_to(directory.path().join("missing/uv.ezee"))
                    || self.scene.summary()? != before
                    || serde_json::to_value(self.scene.command_log_file()?)? != journal
                    || !self.uv_editor.dirty()
                {
                    return Err("failed UV Save changed source/history or consumed draft".into());
                }
                self.commit_uv_transform();
                if self.uv_editor.dirty() || self.scene.digest()? != expected {
                    return Err("UV Apply differed from preview".into());
                }
                self.action(crate::Action::Undo);
                if self.scene.summary()?["digest"] != before["digest"] {
                    return Err("UV undo did not restore source".into());
                }
                self.action(crate::Action::Redo);
                if self.scene.digest()? != expected {
                    return Err("UV redo did not restore transform".into());
                }
                let mut invalid = edited_parameters();
                invalid.scale = [0.0, 1.0];
                self.uv_editor.stage(&self.scene, ObjectId(1), invalid)?;
                self.uv_editor.refresh(&self.scene);
                let invalid_before = self.scene.summary()?;
                self.commit_uv_transform();
                if self.scene.summary()? != invalid_before
                    || !self.uv_editor.dirty()
                    || self.uv_editor.preview.is_some()
                {
                    return Err("invalid UV transform changed source or lost draft".into());
                }
                self.action(crate::Action::Undo);
                if self.uv_editor.dirty() || self.scene.summary()? != invalid_before {
                    return Err("Undo did not cancel UV draft".into());
                }
                self.uv_editor
                    .stage(&self.scene, ObjectId(1), edited_parameters())?;
                self.uv_editor.refresh(&self.scene);
                let save_expected = self
                    .uv_editor
                    .preview
                    .as_ref()
                    .ok_or("missing Save UV preview")?
                    .digest()?;
                let path = directory
                    .path()
                    .join(format!("uv-{profile}-{selected_only}.ezee"));
                if !self.save_to(path.clone())
                    || self.is_dirty()
                    || self.has_pending_drafts()
                    || self.scene.digest()? != save_expected
                    || Scene::open(path)?.digest()? != save_expected
                {
                    return Err("UV Save/reopen did not commit the staged transform".into());
                }
                cases += 1;
            }
            self.scene = fixture()?;
            self.sync_draft();
            self.uv_editor
                .set_selection_mode(LayoutSelectionMode::Corners)?;
            let handle = UvCorner {
                face_id: self.scene.object(ObjectId(1))?.mesh.faces[0].id,
                index: 0,
            };
            self.uv_editor
                .select_corner(handle, LayoutSelectionOp::Replace, false);
            let source = self.scene.summary()?;
            let journal = serde_json::to_value(self.scene.command_log_file()?)?;
            self.uv_editor.stage_corner_edit(
                &self.scene,
                ObjectId(1),
                &[handle],
                CornerEdit::Delta([0.15, -0.1]),
                None,
            )?;
            let expected = self
                .uv_editor
                .preview
                .as_ref()
                .ok_or("missing UV corner preview")?
                .digest()?;
            if self.scene.summary()? != source || !self.has_pending_drafts() {
                return Err("UV corner preview changed source or bypassed draft guards".into());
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
            if response["error"]["data"]["code"] != "ui_busy" || self.scene.summary()? != source {
                return Err("UV corner draft allowed live-agent writes".into());
            }
            if self.save_to(directory.path().join("missing/corners.ezee"))
                || self.scene.summary()? != source
                || !self.uv_editor.dirty()
            {
                return Err("failed UV corner Save changed source or consumed draft".into());
            }
            self.uv_editor.reset();
            if self.scene.summary()? != source
                || serde_json::to_value(self.scene.command_log_file()?)? != journal
            {
                return Err("UV corner cancellation changed source/history".into());
            }
            self.uv_editor.stage_corner_edit(
                &self.scene,
                ObjectId(1),
                &[handle],
                CornerEdit::Delta([0.15, -0.1]),
                None,
            )?;
            self.commit_uv_transform();
            if self.uv_editor.dirty() || self.scene.digest()? != expected {
                return Err("UV corner Apply differed from preview".into());
            }
            self.action(crate::Action::Undo);
            if self.scene.summary()?["digest"] != source["digest"] {
                return Err("UV corner undo did not restore source".into());
            }
            self.action(crate::Action::Redo);
            if self.scene.digest()? != expected {
                return Err("UV corner redo did not restore result".into());
            }
            self.uv_editor.stage_corner_edit(
                &self.scene,
                ObjectId(1),
                &[handle],
                CornerEdit::Position([f32::INFINITY, 0.0]),
                None,
            )?;
            self.commit_uv_transform();
            if !self.uv_editor.dirty()
                || self.uv_editor.preview.is_some()
                || self.scene.digest()? != expected
            {
                return Err("invalid UV corner input changed source or lost editable draft".into());
            }
            self.uv_editor.stage_corner_edit(
                &self.scene,
                ObjectId(1),
                &[handle],
                CornerEdit::Position([0.25, 0.2]),
                None,
            )?;
            let expected = self
                .uv_editor
                .preview
                .as_ref()
                .ok_or("corrected UV corner preview missing")?
                .digest()?;
            let path = directory.path().join(format!("uv-corners-{profile}.ezee"));
            if !self.save_to(path.clone())
                || self.uv_editor.dirty()
                || self.scene.digest()? != expected
                || Scene::open(path)?.digest()? != expected
            {
                return Err("UV corner Save/reopen differed from candidate".into());
            }
            cases += 1;

            self.scene = Scene::default();
            self.scene.execute(Command::CreatePlane {
                name: "UV Island Pack".into(),
                width: 4.0,
                length: 2.0,
                segments_x: 2,
                segments_y: 1,
            })?;
            self.mode = crate::SelectionMode::Face;
            self.uv_editor = UvTransformEditor::default();
            self.sync_draft();
            let mesh = self.scene.object(ObjectId(1))?.mesh.clone();
            let faces: Vec<_> = mesh.uv0.keys().copied().collect();
            if faces.len() != 2 || crate::uv_canvas::uv_island_faces(&mesh, faces[0]).len() != 2 {
                return Err("UV island pack smoke needs one connected two-face chart".into());
            }
            self.uv_editor
                .set_selection_mode(LayoutSelectionMode::Islands)?;
            self.uv_editor.layout_selection = faces.clone();
            self.uv_editor.layout_selection_active = true;
            let parameters = Parameters {
                island_pack_padding: Some(0.04),
                ..Default::default()
            };
            let source = self.scene.summary()?;
            let journal = serde_json::to_value(self.scene.command_log_file()?)?;
            self.uv_editor
                .stage(&self.scene, ObjectId(1), parameters.clone())?;
            self.uv_editor.refresh(&self.scene);
            let expected = self
                .uv_editor
                .preview
                .as_ref()
                .ok_or("missing complete-chart island pack preview")?
                .digest()?;
            let commands = self.uv_editor.pending_commands(&self.scene)?;
            if commands.len() != 1
                || !matches!(&commands[0], Command::UvPackIslands { face_ids, padding, .. } if face_ids == &faces && *padding == 0.04)
                || self.scene.summary()? != source
                || !self.has_pending_drafts()
            {
                return Err("UV island pack preview changed source or lost complete scope".into());
            }
            self.uv_editor.reset();
            if self.has_pending_drafts()
                || self.scene.summary()? != source
                || serde_json::to_value(self.scene.command_log_file()?)? != journal
            {
                return Err("UV island pack Reset changed source/history".into());
            }
            self.uv_editor.layout_selection_active = true;
            self.uv_editor.stage(&self.scene, ObjectId(1), parameters)?;
            self.uv_editor.refresh(&self.scene);
            if self.save_to(directory.path().join("missing/islands.ezee"))
                || self.scene.summary()? != source
                || !self.uv_editor.dirty()
            {
                return Err("failed UV island pack Save changed source or consumed draft".into());
            }
            self.commit_uv_transform();
            let packed = &self.scene.object(ObjectId(1))?.mesh;
            if self.uv_editor.dirty()
                || self.scene.digest()? != expected
                || packed.vertices != mesh.vertices
                || packed.faces != mesh.faces
                || crate::uv_canvas::uv_island_faces(packed, faces[0]).len() != 2
            {
                return Err("UV island pack Apply differed from preview or split its chart".into());
            }
            self.action(crate::Action::Undo);
            if self.scene.summary()?["digest"] != source["digest"] {
                return Err("UV island pack Undo did not restore source".into());
            }
            self.action(crate::Action::Redo);
            if self.scene.digest()? != expected {
                return Err("UV island pack Redo did not restore candidate".into());
            }
            self.uv_editor.layout_selection = faces.clone();
            self.uv_editor.layout_selection_active = true;
            self.uv_editor.stage(
                &self.scene,
                ObjectId(1),
                Parameters {
                    island_pack_padding: Some(0.08),
                    ..Default::default()
                },
            )?;
            self.uv_editor.refresh(&self.scene);
            let expected = self
                .uv_editor
                .preview
                .as_ref()
                .ok_or("missing UV island pack Save preview")?
                .digest()?;
            let path = directory.path().join(format!("uv-islands-{profile}.ezee"));
            if !self.save_to(path.clone())
                || self.has_pending_drafts()
                || self.scene.digest()? != expected
                || Scene::open(path)?.digest()? != expected
                || self.scene.command_log_file()?.replay()?.digest()? != expected
            {
                return Err("UV island pack Save/reopen/replay differed from candidate".into());
            }
            cases += 1;

            let source = self.scene.summary()?;
            let journal = serde_json::to_value(self.scene.command_log_file()?)?;
            self.uv_editor.layout_selection = vec![faces[0]];
            self.uv_editor.layout_selection_active = true;
            self.uv_editor.stage(
                &self.scene,
                ObjectId(1),
                Parameters {
                    island_pack_padding: Some(0.04),
                    ..Default::default()
                },
            )?;
            self.uv_editor.refresh(&self.scene);
            if self.uv_editor.preview.is_some()
                || !self
                    .uv_editor
                    .error
                    .as_deref()
                    .is_some_and(|error| error.contains("partly selected"))
            {
                return Err("partial UV island pack unexpectedly produced a candidate".into());
            }
            self.commit_uv_transform();
            if !self.uv_editor.dirty()
                || self.scene.summary()? != source
                || serde_json::to_value(self.scene.command_log_file()?)? != journal
            {
                return Err("partial UV island pack changed source/history or lost draft".into());
            }
            self.action(crate::Action::Undo);
            if self.has_pending_drafts() || self.scene.summary()? != source {
                return Err("Undo did not cancel partial UV island pack draft".into());
            }
            self.uv_editor = UvTransformEditor::default();
            cases += 1;
        }
        self.profile = original_profile;
        self.scene = fixture()?;
        self.mode = crate::SelectionMode::Object;
        self.sync_draft();
        self.uv_editor.selected_only = false;
        self.uv_editor.open = true;
        self.uv_editor
            .set_selection_mode(LayoutSelectionMode::Corners)?;
        let handle = UvCorner {
            face_id: self.scene.object(ObjectId(1))?.mesh.faces[0].id,
            index: 0,
        };
        self.uv_editor
            .select_corner(handle, LayoutSelectionOp::Replace, false);
        self.uv_editor.stage_corner_edit(
            &self.scene,
            ObjectId(1),
            &[handle],
            CornerEdit::Delta([0.2, 0.1]),
            None,
        )?;
        self.uv_editor.refresh(&self.scene);
        self.frame_selected();
        self.status =
            format!("UV Layout: {cases} transform/corner/island cases verified · corner preview");
        eprintln!("EZEE UV transform/corner/island smoke: {cases} cases across {} profiles passed; independent corners, all/selected faces, whole-chart packing and partial-chart rejection, preview parity, invalid rollback, Save/reopen/replay, undo/redo, and agent guards verified", self.profiles.len());
        Ok(())
    }

    pub(crate) fn uv_transform_panel(&mut self, ui: &mut egui::Ui, object_id: ObjectId) {
        let Ok(object) = self.scene.object(object_id) else {
            return;
        };
        // Keep face-local corner indices bound to the captured source while a
        // draft is open. refresh/pending_commands still check the live mesh
        // and reject stale data before preview, Apply or Save.
        let source = self
            .uv_editor
            .draft
            .as_ref()
            .map_or_else(|| object.mesh.clone(), |draft| draft.source.clone());
        self.uv_editor
            .sync_layout_target(&self.scene, object_id, &source);
        let selected = self.scene.selection().faces.clone();
        let selected_edges = self.scene.selection().edges.clone();
        let selected_mapped = selected
            .iter()
            .filter(|face| source.uv0.contains_key(face))
            .count();
        let planar_scope = if self.uv_editor.layout_selection_active {
            self.uv_editor.layout_selection.clone()
        } else {
            selected.clone()
        };
        let planar_scope_valid = !planar_scope.is_empty()
            && planar_scope
                .iter()
                .all(|face| source.uv0.contains_key(face));
        let named_uv_names = object.mesh.named_uv_set_names();
        if self.uv_editor.named_uv_selected.is_empty() {
            if let Some(name) = named_uv_names.first() {
                self.uv_editor.named_uv_selected = name.clone();
            }
        }
        let mut named_uv_copy = false;
        let mut named_uv_clear = false;
        let mut named_uv_transform = false;
        let mut parameters = self
            .uv_editor
            .draft
            .as_ref()
            .map_or_else(Parameters::default, |draft| draft.parameters.clone());
        let mut apply = false;
        let mut reset = false;
        let mut rotate_island = false;
        let mut rotate_island_angle = false;
        let open = self.uv_editor.open || self.uv_editor.dirty();
        let blocked = self.components.dirty()
            || self.draft_dirty
            || !self.modifier_drafts.is_empty()
            || !self.transform_modifier_drafts.is_empty()
            || self.simple_deform_drafts.dirty()
            || !self.material_drafts.is_empty()
            || self.render_dirty
            || self.animation_dirty
            || self.keyframe_editor.dirty()
            || self.property_animation.dirty()
            || self.modeling_preview_pending()
            || self.shape_editor.active().is_some()
            || self.document_guard.pending.is_some()
            || self.drag.is_some();
        let response = egui::CollapsingHeader::new("UV Layout")
            .id_salt("uv_transform_panel")
            .default_open(open)
            .show(ui, |ui| {
                ui.collapsing("Named UV Sets", |ui| {
                    ui.small("Additional per-corner UV attributes are persisted independently from UV0 and are available through the agent API.");
                    if named_uv_names.is_empty() {
                        ui.weak("No named UV sets yet. Copy the current UV0 layout to create one.");
                    } else {
                        for name in &named_uv_names {
                            let (face_count, seam_count) = object
                                .mesh
                                .named_uv_set(name)
                                .map_or((0, 0), |set| (set.faces.len(), set.seams.len()));
                            ui.horizontal(|ui| {
                                ui.selectable_value(
                                    &mut self.uv_editor.named_uv_selected,
                                    name.clone(),
                                    name,
                                );
                                ui.small(format!("{face_count} faces · {seam_count} seams"));
                            });
                        }
                    }
                    ui.add_enabled_ui(!blocked && !self.uv_editor.dirty(), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Name");
                            let previous = self.uv_editor.named_uv_name.clone();
                            named_text(
                                ui.text_edit_singleline(&mut self.uv_editor.named_uv_name),
                                "Named UV set name",
                                &previous,
                                &self.uv_editor.named_uv_name,
                            );
                            named_uv_copy = named_button(
                                ui.add_enabled(
                                    !source.uv0.is_empty(),
                                    egui::Button::new("Copy UV0 to set"),
                                ),
                                "Create or replace named UV set from the current UV0 layout",
                            ).clicked();
                            named_uv_clear = named_button(
                                ui.add_enabled(
                                    !self.uv_editor.named_uv_selected.trim().is_empty(),
                                    egui::Button::new("Clear selected"),
                                ),
                                "Remove the selected named UV set",
                            ).clicked();
                        });
                        if source.uv0.is_empty() {
                            ui.small("Create UV0 coordinates first; the named set captures the current per-corner values.");
                        }
                        if let Some(set) = object.mesh.named_uv_set(&self.uv_editor.named_uv_selected) {
                            ui.separator();
                            ui.small(format!("Selected set: {} mapped faces · {} seams", set.faces.len(), set.seams.len()));
                            ui.horizontal_wrapped(|ui| {
                                for (label, values, speed) in [
                                    ("Translation", &mut self.uv_editor.named_uv_translation, 0.01),
                                    ("Scale", &mut self.uv_editor.named_uv_scale, 0.01),
                                    ("Pivot", &mut self.uv_editor.named_uv_pivot, 0.01),
                                ] {
                                    ui.label(label);
                                    for (axis, value) in ["U ", "V "].into_iter().zip(values) {
                                        named_number(
                                            ui.add(egui::DragValue::new(value).speed(speed).prefix(axis)),
                                            &format!("Named UV {label} {}", axis.trim()),
                                            f64::from(*value),
                                        );
                                    }
                                }
                                let label = ui.label("Rotation (°)");
                                named_number(
                                    ui.add(egui::DragValue::new(&mut self.uv_editor.named_uv_rotation_degrees).speed(0.5).range(-36000.0..=36000.0)).labelled_by(label.id),
                                    "Named UV rotation degrees",
                                    f64::from(self.uv_editor.named_uv_rotation_degrees),
                                );
                                named_uv_transform = named_button(
                                    ui.button("Apply named-set transform"),
                                    "Apply transform to the selected named UV set",
                                ).clicked();
                            });
                        }                    });
                });
                ui.label(RichText::new("SOURCE UV0").small().color(ACCENT));
                ui.small(format!("{} / {} faces mapped · {selected_mapped} / {} selected faces mapped", source.uv0.len(), source.faces.len(), selected.len()));
                ui.add_enabled_ui(!blocked && !self.uv_editor.dirty(), |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Selection");
                        for (mode, label) in [(LayoutSelectionMode::Islands, "Islands"), (LayoutSelectionMode::Corners, "Corners")] {
                            if named_button(ui.selectable_label(self.uv_editor.selection_mode == mode, label), &format!("UV {label} selection mode")).clicked() {
                                if let Err(error) = self.uv_editor.set_selection_mode(mode) {
                                    self.uv_editor.error = Some(error.to_string());
                                }
                            }
                        }
                    });
                });
                if self.uv_editor.dirty() { ui.small("Apply or Reset UV Layout before switching between island operations and corner editing."); }
                let corners = self.uv_editor.selection_mode == LayoutSelectionMode::Corners;
                if !corners {
                ui.add_enabled_ui(!blocked && !source.uv0.is_empty() && !corners, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Operation");
                        if named_button(
                            ui.selectable_label(
                                parameters.pack_padding.is_none()
                                    && parameters.island_pack_padding.is_none()
                                    && !parameters.planar_unwrap
                                    && !parameters.seam_authoring
                                    && !parameters.unwrap_islands
                                    && !parameters.conformal_unwrap,
                                "Transform",
                            ),
                            "UV transform operation",
                        ).clicked() {
                            parameters = Parameters::default();
                        }
                        if named_button(
                            ui.selectable_label(parameters.pack_padding.is_some(), "Grid pack"),
                            "UV grid pack operation",
                        ).clicked() {
                            parameters = Parameters { pack_padding: Some(0.04), ..Parameters::default() };
                        }
                        if named_button(
                            ui.selectable_label(parameters.island_pack_padding.is_some(), "Pack islands"),
                            "UV whole-island packing operation",
                        ).clicked() {
                            parameters = Parameters { island_pack_padding: Some(0.04), ..Parameters::default() };
                        }
                        if named_button(
                            ui.add_enabled(
                                planar_scope_valid,
                                egui::SelectableLabel::new(
                                    parameters.planar_unwrap,
                                    "Planar unwrap",
                                ),
                            ),
                            "UV planar unwrap operation",
                        ).clicked() {
                            parameters = Parameters { planar_unwrap: true, ..Parameters::default() };
                        }
                        if named_button(
                            ui.add_enabled(
                                !selected_edges.is_empty(),
                                egui::SelectableLabel::new(
                                    parameters.seam_authoring,
                                    "Mark seams",
                                ),
                            ),
                            "UV seam authoring operation",
                        ).clicked() {
                            parameters = Parameters { seam_authoring: true, ..Parameters::default() };
                        }
                        if named_button(
                            ui.selectable_label(parameters.unwrap_islands, "Unwrap islands"),
                            "UV deterministic connected-island unwrap operation",
                        )
                        .clicked()
                        {
                            parameters = Parameters {
                                unwrap_islands: true,
                                ..Parameters::default()
                            };
                        }
                        if named_button(
                            ui.selectable_label(parameters.conformal_unwrap, "Conformal unwrap"),
                            "UV conformal curved-chart unwrap operation",
                        ).clicked() {
                            parameters = Parameters { conformal_unwrap: true, ..Parameters::default() };
                        }
                    });
                });
                ui.add_enabled_ui(!self.uv_editor.dirty() && !blocked && !corners, |ui| {
                    named_checkbox(
                        ui.checkbox(&mut self.uv_editor.selected_only, "Selected faces only"),
                        "Edit selected UV faces only",
                        self.uv_editor.selected_only,
                    );
                });
                if !corners && self.uv_editor.selected_only && selected_mapped != selected.len() {
                    ui.colored_label(egui::Color32::GOLD, "Every selected face must have UV0 coordinates.");
                }
                if !corners && self.uv_editor.selected_only && selected.is_empty() {
                    ui.small("Select mapped source faces first. An empty selection never targets all faces.");
                }
                }
                if source.uv0.is_empty() { ui.small("Create UV0 coordinates with box projection before transforming them."); }
                ui.add_enabled_ui(!blocked && !source.uv0.is_empty(), |ui| {
                    if corners {
                        self.uv_editor.corner_controls(ui, &self.scene, object_id, &source);
                    } else if let Some(padding) = &mut parameters.island_pack_padding {
                        ui.horizontal(|ui| {
                            let label = ui.label("Island cell padding");
                            named_number(
                                ui.add(egui::DragValue::new(padding).speed(0.005)).labelled_by(label.id),
                                "UV island cell padding",
                                f64::from(*padding),
                            );
                        });
                        ui.small("Packs complete source UV islands as units into 0–1. Each chart keeps its internal shape and aspect ratio, with one uniform scale and no rotation. Padding reserves a fraction of each cell side.");
                        ui.small("Select whole islands in the canvas or use all mapped faces. Partial islands, invalid padding outside [0,0.5), coordinate collapse, and changed seam continuity are rejected without changing the source.");
                    } else if let Some(padding) = &mut parameters.pack_padding {
                        ui.horizontal(|ui| {
                            let label = ui.label("Cell padding");
                            named_number(
                                ui.add(egui::DragValue::new(padding).speed(0.005).range(0.0..=0.49)).labelled_by(label.id),
                                "UV grid cell padding",
                                f64::from(*padding),
                            );
                        });
                        ui.small("Places each mapped face in its own 0–1 grid cell, preserving aspect ratio and corner seams. Padding is a fraction of each cell side.");
                    } else if parameters.planar_unwrap {
                        ui.small("Projects the selected mapped faces with a deterministic dominant-axis projection. This bounded operation preserves topology and seams; it is not a topological unwrap.");
                        if selected_mapped == 0 {
                            ui.small("Select mapped source faces first. An empty selection never targets all faces.");
                        }
                    } else if parameters.seam_authoring {
                        ui.small("Stages explicit seams on the selected interior mesh edges. Topology is unchanged and the split is recorded through mesh.uv_set.");
                        ui.small(format!("{} edge(s) selected · boundary and unmapped edges are rejected", selected_edges.len()));
                    } else if parameters.conformal_unwrap {
                        ui.small("Flattens curved mapped charts with a least-squares conformal solver. Select whole charts; existing UV seams must cut each chart into one open disk.");
                        ui.small("Closed surfaces and charts with holes need more seams. Foldovers, collapse, solver limits and incomplete charts reject without changing the source. Charts retain object-local area and are spaced horizontally; use Pack islands afterward for a 0–1 layout.");
                    } else if parameters.unwrap_islands {
                        ui.small("Projects each connected mapped UV island with deterministic chart ordering and spacing. Existing UV seams remain chart boundaries; this is a bounded unwrap, not distortion optimization.");
                        ui.small(if self.uv_editor.selected_only {
                            "Selected faces only is active; an empty selection is rejected."
                        } else {
                            "Selected faces only is off; every mapped face is unwrapped."
                        });
                    } else {
                    for (label, values, speed) in [
                        ("Translation", &mut parameters.translation, 0.01),
                        ("Scale", &mut parameters.scale, 0.01),
                        ("Pivot", &mut parameters.pivot, 0.01),
                    ] {
                        ui.horizontal(|ui| {
                            ui.label(label);
                            for (axis, value) in ["U ", "V "].into_iter().zip(values) {
                                let axis_label = ui.label(axis);
                                named_number(
                                    ui.add(egui::DragValue::new(value).speed(speed))
                                        .labelled_by(axis_label.id),
                                    &format!("UV {label} {}", axis.trim()),
                                    f64::from(*value),
                                );
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        let label = ui.label("Rotation (°)");
                        named_number(
                            ui.add(
                                egui::DragValue::new(&mut parameters.rotation_degrees)
                                    .speed(0.5)
                                    .range(-36000.0..=36000.0),
                            )
                            .labelled_by(label.id),
                            "UV rotation degrees",
                            f64::from(parameters.rotation_degrees),
                        );
                        let enabled = !self.uv_editor.layout_selection.is_empty();
                        let response = named_button(
                            ui.add_enabled(
                                enabled,
                                egui::Button::new("Rotate selected island"),
                            ),
                            "Rotate selected UV island by the entered angle",
                        );
                        if response.clicked() {
                            if let Some(pivot) = selection_pivot(
                                &source,
                                &self.uv_editor.layout_selection,
                            ) {
                                parameters.pivot = pivot;
                                rotate_island_angle = true;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        let enabled = !self.uv_editor.layout_selection.is_empty();
                        let response = named_button(
                            ui.add_enabled(enabled, egui::Button::new("Rotate island 90°")),
                            "Rotate selected UV island 90 degrees",
                        );
                        if response.clicked() {
                            if let Some(pivot) = selection_pivot(
                                &source,
                                &self.uv_editor.layout_selection,
                            ) {
                                parameters.pivot = pivot;
                                parameters.rotation_degrees += 90.0;
                                if parameters.rotation_degrees > 36000.0 {
                                    parameters.rotation_degrees -= 36000.0;
                                }
                                rotate_island = true;
                            }
                        }
                        ui.small(if enabled {
                            "Uses the selected island bounds as the pivot."
                        } else {
                            "Select a UV island in the canvas first."
                        });
                    });
                    ui.small("Scale about pivot, then rotate counterclockwise, then translate. Negative scale mirrors; zero scale is invalid. UVs can extend beyond the 0–1 tile.");
                    }
                });
                if !corners {
                    if let Err(error) = self.uv_editor.stage(&self.scene, object_id, parameters.clone()) { self.uv_editor.error = Some(error.to_string()); }
                }
                self.uv_editor.refresh(&self.scene);
                let candidate = self.uv_editor.preview.as_ref().and_then(|scene| scene.object(object_id).ok()).map(|object| &object.mesh);
                let (face_ids, selected_only) = self.uv_editor.draft.as_ref().map_or_else(
                    || {
                        if self.uv_editor.layout_selection_active {
                            (&self.uv_editor.layout_selection[..], false)
                        } else if self.uv_editor.layout_selection.is_empty() {
                            (&selected[..], self.uv_editor.selected_only)
                        } else {
                            (&self.uv_editor.layout_selection[..], self.uv_editor.selected_only)
                        }
                    },
                    |draft| (&draft.face_ids[..], draft.selected_only),
                );
                if let Some((min, max)) = bounds(candidate.unwrap_or(&source), face_ids, selected_only) {
                    ui.small(format!("{}bounds: U {:.3}…{:.3} · V {:.3}…{:.3}", if candidate.is_some() { "Preview " } else { "" }, min[0], max[0], min[1], max[1]));
                }
                let gesture = ui.add_enabled_ui(!blocked, |ui| crate::uv_canvas::draw_uv_layout(
                    ui, &source, candidate, if corners { &[] } else { face_ids },
                    &self.uv_editor.corner_selection, self.uv_editor.selection_mode,
                    &mut self.uv_editor.layout_interaction,
                )).inner;
                if let Some(gesture) = gesture {
                    if let Some(handle) = gesture.corner {
                        if gesture.started || (gesture.finished && self.uv_editor.corner_drag_base.is_none()) {
                            self.uv_editor.select_corner(handle, gesture.operation, gesture.started);
                        }
                        if gesture.started {
                            self.uv_editor.corner_drag_base = Some(self.uv_editor.corner_payload());
                        }
                        if gesture.operation != LayoutSelectionOp::Subtract && gesture.delta != [0.0; 2] {
                            let baseline = self.uv_editor.corner_drag_base.clone().unwrap_or_else(|| self.uv_editor.corner_payload());
                            let handles = self.uv_editor.corner_selection.clone();
                            if let Err(error) = self.uv_editor.stage_corner_edit(&self.scene, object_id, &handles, CornerEdit::Delta(gesture.delta), Some(&baseline)) {
                                self.uv_editor.error = Some(error.to_string());
                            }
                        }
                        if gesture.finished { self.uv_editor.corner_drag_base = None; }
                    } else {
                    self.uv_editor.layout_selection_active = true;
                    let island = {
                        let island = crate::uv_canvas::uv_island_faces(&source, gesture.face_id);
                        if island.is_empty() {
                            vec![gesture.face_id]
                        } else {
                            island
                        }
                    };
                    let apply_selection = |selection: &mut Vec<ComponentId>, operation| {
                        match operation {
                            crate::uv_canvas::LayoutSelectionOp::Replace => {
                                *selection = island.clone();
                            }
                            crate::uv_canvas::LayoutSelectionOp::Add => {
                                selection.extend(island.iter().copied());
                                selection.sort_unstable();
                                selection.dedup();
                            }
                            crate::uv_canvas::LayoutSelectionOp::Subtract => {
                                selection.retain(|id| !island.contains(id));
                            }
                        }
                    };
                    if gesture.started {
                        self.uv_editor.drag_base_translation = Some(parameters.translation);
                        apply_selection(&mut self.uv_editor.layout_selection, gesture.operation);
                    }
                    if gesture.delta == [0.0; 2] && gesture.finished {
                        apply_selection(&mut self.uv_editor.layout_selection, gesture.operation);
                    }
                    if gesture.delta != [0.0; 2]
                        && parameters.pack_padding.is_none()
                        && parameters.island_pack_padding.is_none()
                        && !parameters.seam_authoring
                        && !parameters.unwrap_islands
                        && !parameters.conformal_unwrap
                        && (self.uv_editor.layout_selection.contains(&gesture.face_id)
                            || gesture.started)
                    {
                        if !self.uv_editor.layout_selection.contains(&gesture.face_id) {
                            self.uv_editor.layout_selection = vec![gesture.face_id];
                        }
                        let base = self
                            .uv_editor
                            .drag_base_translation
                            .unwrap_or(parameters.translation);
                        parameters.translation = [
                            base[0] + gesture.delta[0],
                            base[1] + gesture.delta[1],
                        ];
                        if let Err(error) = self
                            .uv_editor
                            .stage(&self.scene, object_id, parameters.clone())
                        {
                            self.uv_editor.error = Some(error.to_string());
                        }
                        self.uv_editor.refresh(&self.scene);
                    }
                    if gesture.finished {
                        self.uv_editor.drag_base_translation = None;
                    }
                    }
                }
                if let Some(error) = &self.uv_editor.error { ui.colored_label(egui::Color32::LIGHT_RED, error); }
                if blocked { ui.small("Apply/reset other drafts before transforming UVs."); }
                ui.horizontal(|ui| {
                    apply = named_button(
                        ui.add_enabled(
                            !blocked && self.uv_editor.dirty() && self.uv_editor.preview.is_some(),
                            egui::Button::new(if corners {
                                "Apply UV Corners"
                            } else if parameters.island_pack_padding.is_some() {
                                "Apply UV Island Pack"
                            } else if parameters.pack_padding.is_some() {
                                "Apply UV Grid Pack"
                            } else if parameters.planar_unwrap {
                                "Apply Planar UV Unwrap"
                            } else if parameters.seam_authoring {
                                "Apply UV Seams"
                            } else if parameters.conformal_unwrap {
                                "Apply Conformal UV Unwrap"
                            } else if parameters.unwrap_islands {
                                "Apply UV Island Unwrap"
                            } else {
                                "Apply UV Transform"
                            }),
                        ),
                        "Apply UV layout",
                    )
                    .clicked();
                    reset = named_button(
                        ui.add_enabled(
                            self.uv_editor.dirty(),
                            egui::Button::new("Reset UV Layout"),
                        ),
                        "Reset UV layout draft",
                    )
                    .clicked();
                });
                ui.small("Apply or Save commits one undo step. Reset discards the draft; the mesh and UVs stay unchanged until commit.");
            });
        self.uv_editor.open = response.body_returned.is_some();
        if self.options.smoke_uv_transform {
            ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
        }
        if reset {
            self.uv_editor.reset();
        } else if apply {
            self.commit_uv_transform();
        } else if rotate_island || rotate_island_angle {
            if let Err(error) = self.uv_editor.stage(&self.scene, object_id, parameters) {
                self.uv_editor.error = Some(error.to_string());
            }
            self.uv_editor.refresh(&self.scene);
        }
        if named_uv_copy {
            let name = self.uv_editor.named_uv_name.trim().to_owned();
            let faces = source
                .uv0
                .iter()
                .map(|(face_id, corners)| FaceUv {
                    face_id: *face_id,
                    corners: corners.clone(),
                })
                .collect();
            if name.is_empty() {
                self.uv_editor.error = Some("Enter a name for the additional UV set.".into());
            } else {
                let revision = self.scene.revision;
                self.execute(Command::NamedUvSet {
                    object_id,
                    name: name.clone(),
                    faces,
                });
                if self.scene.revision != revision {
                    self.uv_editor.named_uv_selected = name;
                    self.uv_editor.named_uv_name.clear();
                }
            }
        }
        if named_uv_clear {
            let name = self.uv_editor.named_uv_selected.trim().to_owned();
            if !name.is_empty() {
                let revision = self.scene.revision;
                self.execute(Command::NamedUvClear {
                    object_id,
                    name: name.clone(),
                });
                if self.scene.revision != revision {
                    self.uv_editor.named_uv_selected.clear();
                }
            }
        }
        if named_uv_transform {
            let name = self.uv_editor.named_uv_selected.trim().to_owned();
            if !name.is_empty() {
                self.execute(Command::NamedUvTransform {
                    object_id,
                    name,
                    face_ids: Vec::new(),
                    translation: self.uv_editor.named_uv_translation,
                    rotation_degrees: self.uv_editor.named_uv_rotation_degrees,
                    scale: self.uv_editor.named_uv_scale,
                    pivot: self.uv_editor.named_uv_pivot,
                });
            }
        }
    }

    fn commit_uv_transform(&mut self) {
        let result = self
            .uv_editor
            .pending_commands(&self.scene)
            .and_then(|commands| {
                self.scene.execute_batch_from(
                    self.scene.project_id,
                    self.scene.revision,
                    commands,
                    false,
                    ezee_core::CommandOrigin::new("native", "uv.transform"),
                )
            });
        match result {
            Ok(_) => {
                self.sync_draft();
                self.status = "UV layout applied".into();
            }
            Err(error) => {
                self.status = error.to_string();
                self.uv_editor.error = Some(error.to_string());
            }
        }
    }
}

fn fixture() -> ezee_core::Result<Scene> {
    let mut scene = Scene::default();
    scene.execute(Command::CreatePlane {
        name: "UV Transform".into(),
        width: 2.0,
        length: 2.0,
        segments_x: 2,
        segments_y: 2,
    })?;
    Ok(scene)
}

fn edited_parameters() -> Parameters {
    Parameters {
        pack_padding: None,
        island_pack_padding: None,
        planar_unwrap: false,
        seam_authoring: false,
        unwrap_islands: false,
        conformal_unwrap: false,
        translation: [0.25, -0.125],
        rotation_degrees: 30.0,
        scale: [1.25, -0.75],
        pivot: [0.5, 0.5],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coincident_handles(mesh: &Mesh) -> (UvCorner, UvCorner) {
        let mut seen = BTreeMap::new();
        for (face_id, corners) in &mesh.uv0 {
            for (index, uv) in corners.iter().enumerate() {
                let handle = UvCorner {
                    face_id: *face_id,
                    index,
                };
                if let Some(previous) = seen.insert((uv[0].to_bits(), uv[1].to_bits()), handle) {
                    return (previous, handle);
                }
            }
        }
        panic!("fixture needs coincident independent UV handles")
    }

    #[test]
    fn uv_corner_selection_replace_shift_ctrl_and_drag_keep_handles_independent() {
        let scene = fixture().unwrap();
        let (a, b) = coincident_handles(&scene.object(ObjectId(1)).unwrap().mesh);
        let mut editor = UvTransformEditor::default();
        editor.select_corner(a, LayoutSelectionOp::Replace, false);
        editor.select_corner(b, LayoutSelectionOp::Add, false);
        assert_eq!(editor.corner_selection, vec![a, b]);
        assert_eq!(editor.active_corner, Some(b));
        editor.select_corner(a, LayoutSelectionOp::Replace, true);
        assert_eq!(
            editor.corner_selection,
            vec![a, b],
            "dragging an already selected handle retains the group"
        );
        editor.select_corner(a, LayoutSelectionOp::Subtract, false);
        assert_eq!(editor.corner_selection, vec![b]);
        editor.select_corner(b, LayoutSelectionOp::Subtract, false);
        assert!(editor.corner_selection.is_empty());
        assert_eq!(editor.active_corner, None);
        assert!(!editor.dirty(), "selection alone never stages geometry");
    }

    #[test]
    fn uv_corner_controls_expose_independent_rows_and_keyboard_numeric_fields() {
        let scene = fixture().unwrap();
        let mesh = &scene.object(ObjectId(1)).unwrap().mesh;
        let (a, b) = coincident_handles(mesh);
        let mut editor = UvTransformEditor::default();
        editor.select_corner(a, LayoutSelectionOp::Replace, false);
        let context = egui::Context::default();
        context.enable_accesskit();
        let mut labels = BTreeSet::new();
        let mut focused = BTreeSet::new();
        for index in 0..40 {
            let output = context.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(850.0, 700.0),
                    )),
                    events: (index > 1)
                        .then(|| egui::Event::Key {
                            key: egui::Key::Tab,
                            physical_key: Some(egui::Key::Tab),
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
                        editor.corner_controls(ui, &scene, ObjectId(1), mesh)
                    });
                },
            );
            if let Some(tree) = output.platform_output.accesskit_update {
                for (id, node) in tree.nodes {
                    if let Some(label) = node.label() {
                        labels.insert(label.to_owned());
                        if id == tree.focus {
                            focused.insert(label.to_owned());
                        }
                    }
                }
            }
        }
        for expected in [
            "Active UV corner U",
            "Active UV corner V",
            "Selected UV corners delta U",
            "Selected UV corners delta V",
        ] {
            assert!(
                labels.contains(expected),
                "missing accessible field {expected}: {labels:?}"
            );
            assert!(
                focused.contains(expected),
                "Tab did not reach {expected}: {focused:?}"
            );
        }
        for handle in [a, b] {
            let identity = format!("Face #{} · corner {} ·", handle.face_id.0, handle.index);
            assert!(
                labels.iter().any(|label| label.contains(&identity)),
                "coincident corner row must retain explicit identity {identity}"
            );
        }
        assert!(!editor.dirty());
    }

    #[test]
    fn uv_corner_edits_accumulate_explicit_uv_set_without_welding_or_moving_other_corners() {
        let scene = fixture().unwrap();
        let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
        let (a, b) = coincident_handles(&source);
        let mut editor = UvTransformEditor::default();
        editor
            .stage_corner_edit(
                &scene,
                ObjectId(1),
                &[a],
                CornerEdit::Delta([0.125, -0.25]),
                None,
            )
            .unwrap();
        let first = editor.corner_payload();
        assert_eq!(
            corner_value(&source, &first, b),
            corner_value(&source, &[], b)
        );
        editor
            .stage_corner_edit(
                &scene,
                ObjectId(1),
                &[b],
                CornerEdit::Position([0.75, 0.375]),
                None,
            )
            .unwrap();
        assert!(
            matches!(&editor.pending_commands(&scene).unwrap()[0], Command::UvSet { faces, .. } if faces.len() == 2)
        );
        let candidate = &editor
            .preview
            .as_ref()
            .unwrap()
            .object(ObjectId(1))
            .unwrap()
            .mesh;
        for (face_id, corners) in &source.uv0 {
            for (index, uv) in corners.iter().enumerate() {
                let handle = UvCorner {
                    face_id: *face_id,
                    index,
                };
                if handle == a {
                    assert_eq!(candidate.uv0[face_id][index], [uv[0] + 0.125, uv[1] - 0.25]);
                } else if handle == b {
                    assert_eq!(candidate.uv0[face_id][index], [0.75, 0.375]);
                } else {
                    assert_eq!(candidate.uv0[face_id][index], *uv);
                }
            }
        }
        assert_eq!(candidate.vertices, source.vertices);
        assert_eq!(candidate.faces, source.faces);
        assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, source);
        let mut reverse = UvTransformEditor::default();
        reverse
            .stage_corner_edit(
                &scene,
                ObjectId(1),
                &[b, a, a],
                CornerEdit::Delta([0.1, 0.2]),
                None,
            )
            .unwrap();
        let mut sorted = UvTransformEditor::default();
        sorted
            .stage_corner_edit(
                &scene,
                ObjectId(1),
                &[a, b],
                CornerEdit::Delta([0.1, 0.2]),
                None,
            )
            .unwrap();
        assert_eq!(
            reverse.corner_payload(),
            sorted.corner_payload(),
            "input order and duplicate handles cannot double-move a corner"
        );
    }

    #[test]
    fn uv_corner_preview_cancel_failed_save_apply_history_reopen_and_replay_match() {
        let mut scene = fixture().unwrap();
        let source = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let handle = UvCorner {
            face_id: scene.object(ObjectId(1)).unwrap().mesh.faces[0].id,
            index: 0,
        };
        let mut editor = UvTransformEditor::default();
        editor
            .stage_corner_edit(
                &scene,
                ObjectId(1),
                &[handle],
                CornerEdit::Position([0.2, -0.3]),
                None,
            )
            .unwrap();
        let expected = editor.preview.as_ref().unwrap().digest().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let commands = editor.pending_commands(&scene).unwrap();
        assert!(crate::session::save_document(
            &mut scene,
            commands,
            &directory.path().join("missing/corners.ezee")
        )
        .is_err());
        assert!(editor.dirty());
        assert_eq!(scene.summary().unwrap(), source);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        editor.reset();
        assert!(!editor.dirty());
        assert_eq!(scene.summary().unwrap(), source);
        editor
            .stage_corner_edit(
                &scene,
                ObjectId(1),
                &[handle],
                CornerEdit::Position([0.2, -0.3]),
                None,
            )
            .unwrap();
        let revision = scene.revision;
        scene
            .execute_batch(
                scene.project_id,
                revision,
                editor.pending_commands(&scene).unwrap(),
                false,
            )
            .unwrap();
        assert_eq!(scene.revision, revision + 1);
        assert_eq!(scene.digest().unwrap(), expected);
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), source["digest"].as_str().unwrap());
        scene.redo().unwrap();
        assert_eq!(scene.digest().unwrap(), expected);
        editor.reset();
        editor
            .stage_corner_edit(
                &scene,
                ObjectId(1),
                &[handle],
                CornerEdit::Delta([0.05, 0.1]),
                None,
            )
            .unwrap();
        let expected = editor.preview.as_ref().unwrap().digest().unwrap();
        let commands = editor.pending_commands(&scene).unwrap();
        let path = directory.path().join("corners.ezee");
        crate::session::save_document(&mut scene, commands, &path).unwrap();
        assert_eq!(Scene::open(path).unwrap().digest().unwrap(), expected);
        assert_eq!(
            scene
                .command_log_file()
                .unwrap()
                .replay()
                .unwrap()
                .digest()
                .unwrap(),
            expected
        );
    }

    #[test]
    fn uv_corner_invalid_coordinates_retain_editable_draft_block_publication_and_repair() {
        for invalid in [f32::NAN, f32::INFINITY, 1_000_001.0, -1_000_001.0] {
            let scene = fixture().unwrap();
            let before = scene.summary().unwrap();
            let source = &scene.object(ObjectId(1)).unwrap().mesh;
            let handle = UvCorner {
                face_id: source.faces[0].id,
                index: 0,
            };
            let mut editor = UvTransformEditor::default();
            editor
                .stage_corner_edit(
                    &scene,
                    ObjectId(1),
                    &[handle],
                    CornerEdit::Delta([0.1, 0.2]),
                    None,
                )
                .unwrap();
            let valid = editor.corner_payload();
            editor
                .stage_corner_edit(
                    &scene,
                    ObjectId(1),
                    &[handle],
                    CornerEdit::Position([invalid, 0.25]),
                    None,
                )
                .unwrap();
            assert!(editor.dirty());
            assert!(
                editor.preview.is_none(),
                "invalid edit clears an older valid candidate"
            );
            assert!(editor.error.is_some());
            assert!(editor.pending_commands(&scene).is_err());
            assert_eq!(
                corner_value(source, &editor.corner_payload(), handle).unwrap()[0].to_bits(),
                invalid.to_bits()
            );
            editor
                .stage_corner_edit(
                    &scene,
                    ObjectId(1),
                    &[handle],
                    CornerEdit::Position([0.3, 0.25]),
                    None,
                )
                .unwrap();
            assert!(editor.preview.is_some());
            editor
                .stage_corner_edit(
                    &scene,
                    ObjectId(1),
                    &[handle],
                    CornerEdit::Delta([invalid, 0.0]),
                    Some(&valid),
                )
                .unwrap();
            assert!(editor.pending_commands(&scene).is_err());
            editor
                .stage_corner_edit(
                    &scene,
                    ObjectId(1),
                    &[handle],
                    CornerEdit::Delta([0.05, 0.0]),
                    Some(&valid),
                )
                .unwrap();
            assert!(
                editor.preview.is_some(),
                "delta repair uses its original finite baseline"
            );
            assert_eq!(scene.summary().unwrap(), before);
        }
    }

    #[test]
    fn uv_corner_mode_switch_and_stale_unknown_empty_targets_preserve_drafts() {
        let scene = fixture().unwrap();
        let handle = UvCorner {
            face_id: scene.object(ObjectId(1)).unwrap().mesh.faces[0].id,
            index: 0,
        };
        let mut editor = UvTransformEditor::default();
        editor
            .stage(&scene, ObjectId(1), edited_parameters())
            .unwrap();
        assert!(editor
            .set_selection_mode(LayoutSelectionMode::Corners)
            .is_err());
        assert!(editor
            .stage_corner_edit(
                &scene,
                ObjectId(1),
                &[handle],
                CornerEdit::Delta([0.1; 2]),
                None
            )
            .is_err());
        assert!(matches!(
            &editor.pending_commands(&scene).unwrap()[0],
            Command::UvTransform { .. }
        ));
        editor.reset();
        editor
            .set_selection_mode(LayoutSelectionMode::Corners)
            .unwrap();
        for handles in [
            vec![],
            vec![UvCorner {
                index: 999,
                ..handle
            }],
            vec![UvCorner {
                face_id: ComponentId(999),
                index: 0,
            }],
        ] {
            assert!(editor
                .stage_corner_edit(
                    &scene,
                    ObjectId(1),
                    &handles,
                    CornerEdit::Delta([0.1; 2]),
                    None
                )
                .is_err());
            assert!(!editor.dirty());
        }
        editor
            .stage_corner_edit(
                &scene,
                ObjectId(1),
                &[handle],
                CornerEdit::Delta([0.1; 2]),
                None,
            )
            .unwrap();
        let payload = editor.corner_payload();
        assert!(editor
            .set_selection_mode(LayoutSelectionMode::Islands)
            .is_err());
        assert!(editor
            .stage(&scene, ObjectId(1), Parameters::default())
            .is_err());
        assert_eq!(editor.corner_payload(), payload);
        let mut stale = scene.clone();
        stale
            .execute(Command::UvClear {
                object_id: ObjectId(1),
            })
            .unwrap();
        editor.refresh(&stale);
        assert!(editor.preview.is_none());
        assert!(editor.pending_commands(&stale).is_err());
        assert!(editor
            .stage_corner_edit(
                &stale,
                ObjectId(1),
                &[handle],
                CornerEdit::Position([0.0; 2]),
                None
            )
            .is_err());
        let mut foreign = scene.clone();
        foreign.project_id = uuid::Uuid::new_v4();
        assert!(editor.pending_commands(&foreign).is_err());
        assert_eq!(editor.corner_payload(), payload);
        editor.reset();
        editor.sync_layout_target(
            &stale,
            ObjectId(1),
            &stale.object(ObjectId(1)).unwrap().mesh,
        );
        assert!(editor.corner_selection.is_empty());
    }

    #[test]
    fn uv_corner_controls_survive_stale_face_id_with_different_live_corner_count() {
        let live = fixture().unwrap();
        let live_mesh = &live.object(ObjectId(1)).unwrap().mesh;
        let face_id = live_mesh.faces[0].id;
        let mut value = serde_json::to_value(&live).unwrap();
        let mesh = &mut value["contents"]["objects"]["1"]["mesh"];
        mesh["faces"][0]["vertices"].as_array_mut().unwrap().pop();
        mesh["uv0"][face_id.0.to_string()]
            .as_array_mut()
            .unwrap()
            .pop();
        let source: Scene = serde_json::from_value(value).unwrap();
        source.object(ObjectId(1)).unwrap().mesh.validate().unwrap();
        let handle = UvCorner { face_id, index: 0 };
        let mut editor = UvTransformEditor::default();
        editor.select_corner(handle, LayoutSelectionOp::Replace, false);
        editor
            .stage_corner_edit(
                &source,
                ObjectId(1),
                &[handle],
                CornerEdit::Delta([0.1, 0.2]),
                None,
            )
            .unwrap();
        let payload = editor.corner_payload();
        assert_eq!(payload[0].corners.len(), 3);
        assert_eq!(live_mesh.uv0[&face_id].len(), 4);
        editor.refresh(&live);
        assert!(editor.preview.is_none());
        assert!(editor.pending_commands(&live).is_err());
        let context = egui::Context::default();
        let _ = context.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                editor.corner_controls(ui, &live, ObjectId(1), live_mesh)
            });
        });
        assert_eq!(editor.corner_payload(), payload);
        assert!(editor.dirty());
        assert_eq!(
            corner_value(live_mesh, &payload, UvCorner { face_id, index: 3 }),
            Some(live_mesh.uv0[&face_id][3])
        );
    }

    #[test]
    fn grid_pack_preview_save_history_and_selected_scope_match_the_command() {
        for selected_only in [false, true] {
            let mut scene = fixture().unwrap();
            let face = scene.object(ObjectId(1)).unwrap().mesh.faces[0].id;
            scene
                .execute(Command::SelectFaces {
                    object_id: ObjectId(1),
                    face_ids: vec![face],
                })
                .unwrap();
            let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
            let before = scene.summary().unwrap();
            let mut editor = UvTransformEditor {
                selected_only,
                ..Default::default()
            };
            editor
                .stage(
                    &scene,
                    ObjectId(1),
                    Parameters {
                        pack_padding: Some(0.08),
                        ..Parameters::default()
                    },
                )
                .unwrap();
            editor.refresh(&scene);
            let commands = editor.pending_commands(&scene).unwrap();
            let expected_face_count = if selected_only { 1 } else { 0 };
            assert!(
                matches!(&commands[0], Command::UvPackGrid { face_ids, padding, .. } if face_ids.len() == expected_face_count && *padding == 0.08)
            );
            let expected = editor.preview.as_ref().unwrap().digest().unwrap();
            assert_eq!(scene.summary().unwrap(), before);
            let directory = tempfile::tempdir().unwrap();
            let path = directory.path().join("grid.ezee");
            crate::session::save_document(&mut scene, commands, &path).unwrap();
            assert_eq!(scene.digest().unwrap(), expected);
            assert_eq!(Scene::open(path).unwrap().digest().unwrap(), expected);
            assert_eq!(
                scene
                    .command_log_file()
                    .unwrap()
                    .replay()
                    .unwrap()
                    .digest()
                    .unwrap(),
                expected
            );
            let mesh = &scene.object(ObjectId(1)).unwrap().mesh;
            assert_eq!(mesh.vertices, source.vertices);
            assert_eq!(mesh.faces, source.faces);
            if selected_only {
                for (id, corners) in &source.uv0 {
                    if *id != face {
                        assert_eq!(&mesh.uv0[id], corners);
                    }
                }
            }
            scene.undo().unwrap();
            assert_eq!(scene.digest().unwrap(), before["digest"].as_str().unwrap());
            scene.redo().unwrap();
            assert_eq!(scene.digest().unwrap(), expected);
        }
    }

    #[test]
    fn island_pack_native_draft_preview_reset_apply_save_history_and_replay_are_atomic() {
        for explicit_scope in [false, true] {
            let mut scene = fixture().unwrap();
            let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
            let before = scene.summary().unwrap();
            let before_log = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
            let faces: Vec<_> = source.uv0.keys().copied().collect();
            let mut editor = UvTransformEditor {
                layout_selection: if explicit_scope {
                    faces.clone()
                } else {
                    Vec::new()
                },
                layout_selection_active: explicit_scope,
                ..Default::default()
            };
            let parameters = Parameters {
                island_pack_padding: Some(0.04),
                ..Default::default()
            };
            editor
                .stage(&scene, ObjectId(1), parameters.clone())
                .unwrap();
            editor.refresh(&scene);
            let expected = editor.preview.as_ref().unwrap().digest().unwrap();
            let commands = editor.pending_commands(&scene).unwrap();
            let expected_face_count = if explicit_scope { faces.len() } else { 0 };
            assert!(
                matches!(&commands[0], Command::UvPackIslands { face_ids, padding, .. } if face_ids.len() == expected_face_count && *padding == 0.04)
            );
            assert_eq!(scene.summary().unwrap(), before);
            let directory = tempfile::tempdir().unwrap();
            assert!(crate::session::save_document(
                &mut scene,
                commands,
                &directory.path().join("missing/islands.ezee")
            )
            .is_err());
            assert_eq!(scene.summary().unwrap(), before);
            assert!(editor.dirty());
            editor.reset();
            assert!(editor.pending_commands(&scene).unwrap().is_empty());
            assert_eq!(
                serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
                before_log
            );
            editor.stage(&scene, ObjectId(1), parameters).unwrap();
            let commands = editor.pending_commands(&scene).unwrap();
            scene
                .execute_batch(scene.project_id, scene.revision, commands, false)
                .unwrap();
            assert_eq!(scene.digest().unwrap(), expected);
            assert_eq!(scene.object(ObjectId(1)).unwrap().mesh.faces, source.faces);
            assert_eq!(
                scene.object(ObjectId(1)).unwrap().mesh.vertices,
                source.vertices
            );
            scene.undo().unwrap();
            assert_eq!(scene.digest().unwrap(), before["digest"].as_str().unwrap());
            scene.redo().unwrap();
            assert_eq!(scene.digest().unwrap(), expected);
            editor.reset();
            editor
                .stage(
                    &scene,
                    ObjectId(1),
                    Parameters {
                        island_pack_padding: Some(0.08),
                        ..Default::default()
                    },
                )
                .unwrap();
            editor.refresh(&scene);
            let saved_expected = editor.preview.as_ref().unwrap().digest().unwrap();
            let commands = editor.pending_commands(&scene).unwrap();
            let path = directory.path().join("islands.ezee");
            crate::session::save_document(&mut scene, commands, &path).unwrap();
            assert_eq!(Scene::open(path).unwrap().digest().unwrap(), saved_expected);
            assert_eq!(
                scene
                    .command_log_file()
                    .unwrap()
                    .replay()
                    .unwrap()
                    .digest()
                    .unwrap(),
                saved_expected
            );
        }
    }

    #[test]
    fn island_pack_native_partial_chart_invalid_padding_and_stale_source_keep_drafts() {
        let scene = fixture().unwrap();
        let before = scene.summary().unwrap();
        let face = scene.object(ObjectId(1)).unwrap().mesh.faces[0].id;
        let mut partial = UvTransformEditor {
            layout_selection: vec![face],
            layout_selection_active: true,
            ..Default::default()
        };
        partial
            .stage(
                &scene,
                ObjectId(1),
                Parameters {
                    island_pack_padding: Some(0.04),
                    ..Default::default()
                },
            )
            .unwrap();
        partial.refresh(&scene);
        assert!(partial.dirty());
        assert!(partial.preview.is_none());
        assert!(partial
            .error
            .as_deref()
            .unwrap()
            .contains("partly selected"));
        for padding in [-0.1, 0.5, f32::INFINITY, f32::NAN] {
            let mut editor = UvTransformEditor::default();
            editor
                .stage(
                    &scene,
                    ObjectId(1),
                    Parameters {
                        island_pack_padding: Some(padding),
                        ..Default::default()
                    },
                )
                .unwrap();
            editor.refresh(&scene);
            assert!(editor.preview.is_none());
            assert!(editor.dirty());
            assert_eq!(
                editor
                    .draft
                    .as_ref()
                    .unwrap()
                    .parameters
                    .island_pack_padding
                    .unwrap()
                    .to_bits(),
                padding.to_bits()
            );
        }
        let mut selected_empty = UvTransformEditor {
            selected_only: true,
            ..Default::default()
        };
        selected_empty
            .stage(
                &scene,
                ObjectId(1),
                Parameters {
                    island_pack_padding: Some(0.04),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(selected_empty.pending_commands(&scene).is_err());
        let mut editor = UvTransformEditor::default();
        editor
            .stage(
                &scene,
                ObjectId(1),
                Parameters {
                    island_pack_padding: Some(0.04),
                    ..Default::default()
                },
            )
            .unwrap();
        editor.refresh(&scene);
        assert!(editor.preview.is_some());
        let mut stale = scene.clone();
        stale
            .execute(Command::UvClear {
                object_id: ObjectId(1),
            })
            .unwrap();
        editor.refresh(&stale);
        assert!(editor.preview.is_none());
        assert!(editor.pending_commands(&stale).is_err());
        assert!(editor.dirty());
        assert_eq!(scene.summary().unwrap(), before);
    }

    #[test]
    fn grid_pack_invalid_empty_stale_and_failed_save_drafts_preserve_source() {
        let mut scene = fixture().unwrap();
        let before = scene.summary().unwrap();
        let mut editor = UvTransformEditor {
            selected_only: true,
            ..Default::default()
        };
        let pack = Parameters {
            pack_padding: Some(0.04),
            ..Parameters::default()
        };
        editor.stage(&scene, ObjectId(1), pack.clone()).unwrap();
        editor.refresh(&scene);
        assert!(editor.preview.is_none());
        assert!(editor.pending_commands(&scene).is_err());
        editor.reset();
        editor.selected_only = false;
        editor.stage(&scene, ObjectId(1), pack.clone()).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let commands = editor.pending_commands(&scene).unwrap();
        assert!(crate::session::save_document(
            &mut scene,
            commands,
            &directory.path().join("missing/grid.ezee")
        )
        .is_err());
        assert!(editor.dirty());
        assert_eq!(scene.summary().unwrap(), before);
        editor
            .stage(
                &scene,
                ObjectId(1),
                Parameters {
                    pack_padding: Some(0.5),
                    ..Parameters::default()
                },
            )
            .unwrap();
        editor.refresh(&scene);
        assert!(editor.preview.is_none());
        assert!(editor.error.is_some());
        assert_eq!(scene.summary().unwrap(), before);
        editor.stage(&scene, ObjectId(1), pack).unwrap();
        scene
            .execute(Command::UvClear {
                object_id: ObjectId(1),
            })
            .unwrap();
        assert!(editor.pending_commands(&scene).is_err());
        editor.reset();
        assert!(!editor.dirty());
    }

    #[test]
    fn planar_unwrap_stages_uv_set_for_selected_faces_and_preserves_other_uvs() {
        let mut scene = fixture().unwrap();
        let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
        let selected = source.faces[0].id;
        let mut editor = UvTransformEditor {
            selected_only: true,
            layout_selection: vec![selected],
            layout_selection_active: true,
            ..Default::default()
        };
        let parameters = Parameters {
            planar_unwrap: true,
            ..Parameters::default()
        };
        editor.stage(&scene, ObjectId(1), parameters).unwrap();
        let commands = editor.pending_commands(&scene).unwrap();
        assert!(matches!(
            &commands[0],
            Command::UvSet { object_id, faces }
                if *object_id == ObjectId(1)
                    && faces.len() == 1
                    && faces[0].face_id == selected
        ));
        editor.refresh(&scene);
        let candidate = editor
            .preview
            .as_ref()
            .unwrap()
            .object(ObjectId(1))
            .unwrap();
        assert_ne!(candidate.mesh.uv0[&selected], source.uv0[&selected]);
        for (id, corners) in &source.uv0 {
            if *id != selected {
                assert_eq!(&candidate.mesh.uv0[id], corners);
            }
        }
        assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, source);
        scene
            .execute_batch(scene.project_id, scene.revision, commands, false)
            .unwrap();
        assert_eq!(
            scene.object(ObjectId(1)).unwrap().mesh.uv0[&selected],
            candidate.mesh.uv0[&selected]
        );
        scene.undo().unwrap();
        assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, source);
    }

    #[test]
    fn planar_unwrap_rejects_empty_selected_scope_without_falling_back_to_all_faces() {
        let scene = fixture().unwrap();
        let mut editor = UvTransformEditor {
            selected_only: true,
            ..Default::default()
        };
        let result = editor.stage(
            &scene,
            ObjectId(1),
            Parameters {
                planar_unwrap: true,
                ..Parameters::default()
            },
        );
        assert!(result.is_err());
        assert!(!editor.dirty());
    }

    #[test]
    fn seam_authoring_stages_uv_set_from_selected_edges_and_preserves_source_until_apply() {
        let mut scene = fixture().unwrap();
        let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
        let edge = EdgeRef::new(ComponentId(2), ComponentId(5)).unwrap();
        scene
            .execute(Command::SelectEdges {
                object_id: ObjectId(1),
                edges: vec![edge],
            })
            .unwrap();
        let mut editor = UvTransformEditor::default();
        editor
            .stage(
                &scene,
                ObjectId(1),
                Parameters {
                    seam_authoring: true,
                    ..Parameters::default()
                },
            )
            .unwrap();
        let commands = editor.pending_commands(&scene).unwrap();
        assert!(matches!(
            &commands[0],
            Command::UvSet { object_id, faces }
                if *object_id == ObjectId(1) && faces.len() == 1
        ));
        editor.refresh(&scene);
        let preview = editor.preview.as_ref().unwrap();
        assert_ne!(preview.object(ObjectId(1)).unwrap().mesh.uv0, source.uv0);
        assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, source);
        let before = scene.digest().unwrap();
        scene
            .execute_batch(scene.project_id, scene.revision, commands, false)
            .unwrap();
        assert_ne!(scene.digest().unwrap(), before);
        scene.undo().unwrap();
        assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, source);
    }

    #[test]
    fn seam_authoring_rejects_empty_edge_selection_without_creating_a_draft() {
        let scene = fixture().unwrap();
        let mut editor = UvTransformEditor::default();
        assert!(editor
            .stage(
                &scene,
                ObjectId(1),
                Parameters {
                    seam_authoring: true,
                    ..Parameters::default()
                },
            )
            .is_err());
        assert!(!editor.dirty());
    }

    #[test]
    fn island_unwrap_stages_default_all_scope_and_preserves_source_until_apply() {
        let mut scene = fixture().unwrap();
        let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
        let expected = source.unwrap_uv0_islands(&[]).unwrap();
        let mut editor = UvTransformEditor::default();
        editor
            .stage(
                &scene,
                ObjectId(1),
                Parameters {
                    unwrap_islands: true,
                    ..Parameters::default()
                },
            )
            .unwrap();
        let commands = editor.pending_commands(&scene).unwrap();
        assert!(matches!(
            &commands[0],
            Command::UvSet { object_id, faces }
                if *object_id == ObjectId(1) && faces == &expected
        ));
        editor.refresh(&scene);
        let preview = editor.preview.as_ref().unwrap();
        assert_eq!(
            preview.object(ObjectId(1)).unwrap().mesh.uv0,
            expected
                .iter()
                .map(|face| (face.face_id, face.corners.clone()))
                .collect()
        );
        assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, source);
        let before = scene.digest().unwrap();
        scene
            .execute_batch(scene.project_id, scene.revision, commands, false)
            .unwrap();
        assert_ne!(scene.digest().unwrap(), before);
        scene.undo().unwrap();
        assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, source);
    }

    #[test]
    fn island_unwrap_selected_scope_never_falls_back_to_all_faces() {
        let mut scene = fixture().unwrap();
        let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
        let selected = source.faces[0].id;
        scene
            .execute(Command::SelectFaces {
                object_id: ObjectId(1),
                face_ids: vec![selected],
            })
            .unwrap();
        let mut editor = UvTransformEditor {
            selected_only: true,
            ..Default::default()
        };
        editor
            .stage(
                &scene,
                ObjectId(1),
                Parameters {
                    unwrap_islands: true,
                    ..Parameters::default()
                },
            )
            .unwrap();
        let commands = editor.pending_commands(&scene).unwrap();
        assert!(matches!(
            &commands[0],
            Command::UvSet { faces, .. } if faces.len() == 1 && faces[0].face_id == selected
        ));
        editor.refresh(&scene);
        let preview = editor.preview.as_ref().unwrap();
        for (id, corners) in &source.uv0 {
            if *id != selected {
                assert_eq!(&preview.object(ObjectId(1)).unwrap().mesh.uv0[id], corners);
            }
        }
    }

    #[test]
    fn island_unwrap_empty_selected_scope_is_rejected() {
        let scene = fixture().unwrap();
        let mut editor = UvTransformEditor {
            selected_only: true,
            ..Default::default()
        };
        assert!(editor
            .stage(
                &scene,
                ObjectId(1),
                Parameters {
                    unwrap_islands: true,
                    ..Parameters::default()
                },
            )
            .is_err());
        assert!(!editor.dirty());
    }

    #[test]
    fn conformal_draft_curved_preview_apply_save_history_and_reset_share_the_command() {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCylinder {
                name: "Curved conformal lifecycle".into(),
                radius: 1.0,
                depth: 2.0,
                segments: 12,
                height_segments: 3,
                capped: false,
            })
            .unwrap();
        let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
        let before = scene.digest().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let mut editor = UvTransformEditor::default();
        editor
            .stage(
                &scene,
                ObjectId(1),
                Parameters {
                    conformal_unwrap: true,
                    ..Parameters::default()
                },
            )
            .unwrap();
        assert!(editor.dirty());
        assert!(
            matches!(editor.pending_commands(&scene).unwrap().as_slice(),[Command::UvUnwrapConformal {object_id:ObjectId(1),face_ids}] if face_ids.is_empty())
        );
        editor.refresh(&scene);
        let expected = editor
            .preview
            .as_ref()
            .expect("curved conformal preview")
            .digest()
            .unwrap();
        assert_ne!(
            editor
                .preview
                .as_ref()
                .unwrap()
                .object(ObjectId(1))
                .unwrap()
                .mesh
                .uv0,
            source.uv0
        );
        assert_eq!(scene.digest().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        let directory = tempfile::tempdir().unwrap();
        let commands = editor.pending_commands(&scene).unwrap();
        assert!(crate::session::save_document(
            &mut scene,
            commands,
            &directory.path().join("missing/conformal.ezee")
        )
        .is_err());
        assert!(editor.dirty());
        assert_eq!(scene.digest().unwrap(), before);
        let commands = editor.pending_commands(&scene).unwrap();
        scene
            .execute_batch(scene.project_id, scene.revision, commands, false)
            .unwrap();
        assert_eq!(scene.digest().unwrap(), expected);
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), before);
        scene.redo().unwrap();
        assert_eq!(scene.digest().unwrap(), expected);
        editor.reset();
        assert!(!editor.dirty() && editor.preview.is_none());
        scene.undo().unwrap();
        editor
            .stage(
                &scene,
                ObjectId(1),
                Parameters {
                    conformal_unwrap: true,
                    ..Parameters::default()
                },
            )
            .unwrap();
        editor.refresh(&scene);
        let save_expected = editor.preview.as_ref().unwrap().digest().unwrap();
        let path = directory.path().join("conformal.ezee");
        let commands = editor.pending_commands(&scene).unwrap();
        crate::session::save_document(&mut scene, commands, &path).unwrap();
        assert_eq!(scene.digest().unwrap(), save_expected);
        assert_eq!(Scene::open(path).unwrap().digest().unwrap(), save_expected);
        assert_eq!(
            scene
                .command_log_file()
                .unwrap()
                .replay()
                .unwrap()
                .digest()
                .unwrap(),
            save_expected
        );
    }

    #[test]
    fn conformal_partial_or_empty_scope_stale_source_and_failed_save_keep_drafts() {
        let mut scene = fixture().unwrap();
        let source = scene.summary().unwrap();
        let first = scene.object(ObjectId(1)).unwrap().mesh.faces[0].id;
        let parameters = Parameters {
            conformal_unwrap: true,
            ..Parameters::default()
        };
        let mut empty = UvTransformEditor {
            selected_only: true,
            ..Default::default()
        };
        assert!(empty
            .stage(&scene, ObjectId(1), parameters.clone())
            .is_err());
        assert!(!empty.dirty());
        let mut editor = UvTransformEditor {
            selected_only: true,
            layout_selection: vec![first],
            layout_selection_active: true,
            ..Default::default()
        };
        editor.stage(&scene, ObjectId(1), parameters).unwrap();
        editor.refresh(&scene);
        assert!(editor.dirty() && editor.preview.is_none());
        assert!(editor
            .error
            .as_deref()
            .is_some_and(|e| e.contains("whole-chart")));
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("unchanged.ezee");
        std::fs::write(&path, b"existing destination").unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let commands = editor.pending_commands(&scene).unwrap();
        assert!(crate::session::save_document(&mut scene, commands, &path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"existing destination");
        assert_eq!(scene.summary().unwrap(), source);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert!(editor.dirty());
        let first_uv = scene.object(ObjectId(1)).unwrap().mesh.uv0[&first].clone();
        scene
            .execute(Command::UvSet {
                object_id: ObjectId(1),
                faces: vec![FaceUv {
                    face_id: first,
                    corners: first_uv.iter().map(|v| [v[0] + 0.25, v[1]]).collect(),
                }],
            })
            .unwrap();
        editor.refresh(&scene);
        assert!(editor.preview.is_none() && editor.pending_commands(&scene).is_err());
        editor.reset();
        assert!(!editor.dirty());
    }

    #[test]
    fn layout_selection_targets_only_the_selected_face_without_changing_source_until_apply() {
        let scene = fixture().unwrap();
        let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
        let face = source.faces[0].id;
        let mut editor = UvTransformEditor {
            layout_selection: vec![face],
            layout_selection_active: true,
            ..Default::default()
        };
        let parameters = Parameters {
            translation: [0.25, -0.125],
            ..Parameters::default()
        };
        editor.stage(&scene, ObjectId(1), parameters).unwrap();
        let command = editor.pending_commands(&scene).unwrap().remove(0);
        assert!(matches!(command, Command::UvTransform { face_ids, .. } if face_ids == vec![face]));
        editor.refresh(&scene);
        assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, source);
        let candidate = editor
            .preview
            .as_ref()
            .unwrap()
            .object(ObjectId(1))
            .unwrap();
        assert_ne!(candidate.mesh.uv0[&face], source.uv0[&face]);
        for (id, corners) in &source.uv0 {
            if *id != face {
                assert_eq!(&candidate.mesh.uv0[id], corners);
            }
        }
    }

    #[test]
    fn island_rotation_uses_selection_pivot_and_preserves_other_faces() {
        let scene = fixture().unwrap();
        let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
        let face = source.faces[0].id;
        let pivot = selection_pivot(&source, &[face]).unwrap();
        let mut editor = UvTransformEditor {
            layout_selection: vec![face],
            layout_selection_active: true,
            ..Default::default()
        };
        let parameters = Parameters {
            rotation_degrees: 90.0,
            pivot,
            ..Parameters::default()
        };
        editor.stage(&scene, ObjectId(1), parameters).unwrap();
        let command = editor.pending_commands(&scene).unwrap().remove(0);
        assert!(
            matches!(command, Command::UvTransform { face_ids, rotation_degrees, pivot: command_pivot, .. }
            if face_ids == vec![face] && rotation_degrees == 90.0 && command_pivot == pivot)
        );
        editor.refresh(&scene);
        let candidate = editor
            .preview
            .as_ref()
            .unwrap()
            .object(ObjectId(1))
            .unwrap();
        let mut expected = source.clone();
        expected
            .transform_uv0(&[face], [0.0; 2], 90.0, [1.0; 2], pivot)
            .unwrap();
        assert_eq!(candidate.mesh.uv0[&face], expected.uv0[&face]);
        for (id, corners) in &source.uv0 {
            if *id != face {
                assert_eq!(&candidate.mesh.uv0[id], corners);
            }
        }
        assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, source);
    }

    #[test]
    fn arbitrary_island_rotation_auto_pivots_canvas_selection_and_stays_staged() {
        let scene = fixture().unwrap();
        let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
        let face = source.faces[0].id;
        let expected_pivot = selection_pivot(&source, &[face]).unwrap();
        let mut editor = UvTransformEditor {
            layout_selection: vec![face],
            layout_selection_active: true,
            ..Default::default()
        };
        editor
            .stage(
                &scene,
                ObjectId(1),
                Parameters {
                    rotation_degrees: 37.5,
                    ..Parameters::default()
                },
            )
            .unwrap();
        let command = editor.pending_commands(&scene).unwrap().remove(0);
        assert!(matches!(
            command,
            Command::UvTransform {
                face_ids,
                rotation_degrees,
                pivot,
                ..
            } if face_ids == vec![face]
                && rotation_degrees == 37.5
                && pivot == expected_pivot
        ));
        editor.refresh(&scene);
        let candidate = editor
            .preview
            .as_ref()
            .unwrap()
            .object(ObjectId(1))
            .unwrap();
        assert_ne!(candidate.mesh.uv0[&face], source.uv0[&face]);
        assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, source);
    }

    #[test]
    fn selection_pivot_is_bounded_and_ignores_unmapped_faces() {
        let scene = fixture().unwrap();
        let mut mesh = scene.object(ObjectId(1)).unwrap().mesh.clone();
        let mapped = mesh.faces[0].id;
        let unmapped = mesh.faces[1].id;
        mesh.uv0.remove(&unmapped);
        let pivot = selection_pivot(&mesh, &[mapped, unmapped]).unwrap();
        assert!(pivot.iter().all(|value| value.is_finite()));
        assert_eq!(selection_pivot(&mesh, &[unmapped]), None);
    }

    #[test]
    fn uv_draft_preview_apply_and_save_preserve_geometry_without_a_material() {
        let mut scene = fixture().unwrap();
        assert!(scene.materials().is_empty());
        let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
        let mut editor = UvTransformEditor::default();
        editor
            .stage(&scene, ObjectId(1), edited_parameters())
            .unwrap();
        editor.refresh(&scene);
        let expected = editor.preview.as_ref().unwrap().digest().unwrap();
        assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, source);
        let before = scene.digest().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let commands = editor.pending_commands(&scene).unwrap();
        crate::session::save_document(&mut scene, commands, &directory.path().join("uv.ezee"))
            .unwrap();
        assert_eq!(scene.digest().unwrap(), expected);
        let mesh = &scene.object(ObjectId(1)).unwrap().mesh;
        assert_eq!(mesh.vertices, source.vertices);
        assert_eq!(mesh.faces, source.faces);
        assert_ne!(mesh.uv0, source.uv0);
        assert_eq!(
            Scene::open(directory.path().join("uv.ezee"))
                .unwrap()
                .digest()
                .unwrap(),
            expected
        );
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), before);
    }

    #[test]
    fn selected_face_scope_never_falls_back_to_all_and_preserves_unselected_uvs() {
        let mut scene = fixture().unwrap();
        let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
        let mut editor = UvTransformEditor {
            selected_only: true,
            ..Default::default()
        };
        editor
            .stage(&scene, ObjectId(1), edited_parameters())
            .unwrap();
        assert!(editor.pending_commands(&scene).is_err());
        editor.reset();
        let face = source.faces[0].id;
        scene
            .execute(Command::SelectFaces {
                object_id: ObjectId(1),
                face_ids: vec![face],
            })
            .unwrap();
        editor
            .stage(&scene, ObjectId(1), edited_parameters())
            .unwrap();
        let commands = editor.pending_commands(&scene).unwrap();
        scene
            .execute_batch(scene.project_id, scene.revision, commands, false)
            .unwrap();
        for (id, corners) in &source.uv0 {
            if *id == face {
                assert_ne!(&scene.object(ObjectId(1)).unwrap().mesh.uv0[id], corners);
            } else {
                assert_eq!(&scene.object(ObjectId(1)).unwrap().mesh.uv0[id], corners);
            }
        }
    }

    #[test]
    fn uv_failed_save_and_invalid_scale_leave_source_history_and_draft_intact() {
        let mut scene = fixture().unwrap();
        let mut editor = UvTransformEditor::default();
        editor
            .stage(&scene, ObjectId(1), edited_parameters())
            .unwrap();
        let before = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let commands = editor.pending_commands(&scene).unwrap();
        assert!(crate::session::save_document(
            &mut scene,
            commands,
            &directory.path().join("missing/uv.ezee")
        )
        .is_err());
        let mut invalid = edited_parameters();
        invalid.scale[0] = 0.0;
        editor.stage(&scene, ObjectId(1), invalid).unwrap();
        editor.refresh(&scene);
        assert!(editor.preview.is_none());
        assert!(editor.error.is_some());
        let commands = editor.pending_commands(&scene).unwrap();
        assert!(scene
            .execute_batch(scene.project_id, scene.revision, commands, false)
            .is_err());
        assert!(editor.dirty());
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        editor.reset();
        assert!(!editor.dirty());
    }

    #[test]
    fn stale_foreign_and_unmapped_uv_targets_cannot_preview_or_commit() {
        let mut scene = fixture().unwrap();
        let mut editor = UvTransformEditor::default();
        editor
            .stage(&scene, ObjectId(1), edited_parameters())
            .unwrap();
        let mut foreign = scene.clone();
        foreign.project_id = uuid::Uuid::new_v4();
        assert!(editor.pending_commands(&foreign).is_err());
        scene
            .execute(Command::UvClear {
                object_id: ObjectId(1),
            })
            .unwrap();
        assert!(editor.pending_commands(&scene).is_err());
        editor.reset();
        editor
            .stage(&scene, ObjectId(1), edited_parameters())
            .unwrap();
        editor.refresh(&scene);
        assert!(editor.preview.is_none());
        assert!(editor.error.is_some());
    }

    #[test]
    fn identity_reset_and_target_bounds_are_exact() {
        let scene = fixture().unwrap();
        let mut editor = UvTransformEditor::default();
        editor
            .stage(&scene, ObjectId(1), Parameters::default())
            .unwrap();
        assert!(!editor.dirty());
        let mesh = &scene.object(ObjectId(1)).unwrap().mesh;
        assert_eq!(bounds(mesh, &[], false), Some(([0.0, 0.0], [1.0, 1.0])));
        assert_eq!(bounds(mesh, &[], true), None);
        editor
            .stage(&scene, ObjectId(1), edited_parameters())
            .unwrap();
        editor
            .stage(&scene, ObjectId(1), Parameters::default())
            .unwrap();
        assert!(!editor.dirty());
        assert!(editor.pending_commands(&scene).unwrap().is_empty());
    }
}
