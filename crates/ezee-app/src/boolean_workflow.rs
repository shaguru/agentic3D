//! Native Boolean acceptance through the production panel and editor paths.
use crate::{keymap::Action, EzeeApp, SelectionMode};
use eframe::egui;
use ezee_core::{
    BooleanModifier, Command, EvaluationTarget, GeneralBooleanResultOperation as Operation,
    Material, Mesh, Modifier, ObjectId, Scene, Transform,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

type SmokeResult<T = ()> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn volume(mesh: &Mesh) -> f64 {
    let mut result = 0.0;
    for face in &mesh.faces {
        let a = mesh
            .vertex(face.vertices[0])
            .unwrap()
            .position
            .map(f64::from);
        for index in 1..face.vertices.len() - 1 {
            let b = mesh
                .vertex(face.vertices[index])
                .unwrap()
                .position
                .map(f64::from);
            let c = mesh
                .vertex(face.vertices[index + 1])
                .unwrap()
                .position
                .map(f64::from);
            result += (a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0;
        }
    }
    result
}

fn evaluated(scene: &Scene, target: EvaluationTarget) -> ezee_core::Result<Mesh> {
    scene.evaluate_object_at(ObjectId(1), target, scene.current_frame)
}

fn surface_content(mesh: &Mesh) -> Value {
    json!(mesh.faces.iter().map(|face|json!({
        "positions":face.vertices.iter().map(|id|mesh.vertex(*id).unwrap().position).collect::<Vec<_>>(),
        "uv0":mesh.uv0.get(&face.id),"material_slot":face.material_slot,
    })).collect::<Vec<_>>())
}

fn exported_target_volume(scene: &Scene, target_name: &str) -> SmokeResult<(f64, usize)> {
    // The importer creates one editable object per material primitive. Their
    // open surface subsets must be aggregated to recover the exported solid.
    let mut total = 0.0;
    let mut parts = 0;
    type Point = [u32; 3];
    let mut incidence = BTreeMap::<(Point, Point), Vec<(Point, Point)>>::new();
    for object in scene.objects().values() {
        if object.name != target_name && !object.name.starts_with(&format!("{target_name} / ")) {
            return Err("native Boolean GLB roundtrip introduced a different mesh node".into());
        }
        let mut mesh =
            scene.evaluate_object_at(object.id, EvaluationTarget::Render, scene.current_frame)?;
        let matrix = object.transform_at(scene.current_frame)?.matrix();
        for vertex in &mut mesh.vertices {
            vertex.position = matrix
                .transform_point3(glam::Vec3::from(vertex.position))
                .to_array();
        }
        total += volume(&mesh);
        parts += 1;
        for face in &mesh.faces {
            for index in 0..face.vertices.len() {
                let point = |id| {
                    mesh.vertex(id).unwrap().position.map(|value| {
                        if value == 0.0 {
                            0
                        } else {
                            value.to_bits()
                        }
                    })
                };
                let a = point(face.vertices[index]);
                let b = point(face.vertices[(index + 1) % face.vertices.len()]);
                incidence
                    .entry((a.min(b), a.max(b)))
                    .or_default()
                    .push((a, b));
            }
        }
    }
    if parts == 0
        || !incidence
            .values()
            .all(|uses| uses.len() == 2 && uses[0] == (uses[1].1, uses[1].0))
    {
        return Err(
            "native Boolean GLB aggregate surface is not closed and oppositely wound".into(),
        );
    }
    Ok((total, parts))
}

fn expected_volume(operation: Operation, tool_offset: f64) -> f64 {
    let overlap = (2.0 - 3.0 * tool_offset).powi(3) / 6.0;
    match operation {
        Operation::Union => 16.0 / 6.0 - overlap,
        Operation::Intersection => overlap,
        Operation::Difference => 8.0 / 6.0 - overlap,
    }
}

fn check_volume(scene: &Scene, operation: Operation, offset: f64) -> SmokeResult {
    let mesh = evaluated(scene, EvaluationTarget::Viewport)?;
    if mesh.validate()?.boundary_edges != 0
        || (volume(&mesh) - expected_volume(operation, offset)).abs() > 2.0e-6
    {
        return Err(format!(
            "native Boolean {operation:?} geometry disagrees with the independent tetra volume"
        )
        .into());
    }
    Ok(())
}

fn unchanged(scene: &Scene, summary: &Value, journal: &Value, message: &str) -> SmokeResult {
    if scene.summary()? != *summary || serde_json::to_value(scene.command_log_file()?)? != *journal
    {
        return Err(message.to_owned().into());
    }
    Ok(())
}

fn fixture(path: &Path) -> SmokeResult<Scene> {
    // Independent OBJ input, rather than a scene produced by our exporter or
    // edited through private document fields. Import is journaled normally.
    let mut source =
        String::from("# independent transverse tetrahedra\nvt 0 0\nvt 1 0\nvt 0 1\nvt 1 1\n");
    for (index, offset) in [0.0_f32, 0.25].into_iter().enumerate() {
        source.push_str(&format!(
            "o Boolean {}\n",
            if index == 0 { "target" } else { "cutter" }
        ));
        for [x, y, z] in [
            [offset; 3],
            [offset + 2.0, offset, offset],
            [offset, offset + 2.0, offset],
            [offset, offset, offset + 2.0],
        ] {
            source.push_str(&format!("v {x} {y} {z}\n"));
        }
        for corners in [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]] {
            source.push('f');
            for corner in corners {
                source.push_str(&format!(" {}/{}", index * 4 + corner, corner));
            }
            source.push('\n');
        }
    }
    std::fs::write(path, source)?;
    let mut scene = Scene::default();
    let report = scene.import_obj(path)?;
    if report.object_ids != [ObjectId(1), ObjectId(2)] {
        return Err(
            "native Boolean OBJ fixture import did not preserve two object boundaries".into(),
        );
    }
    for (name, color) in [
        ("Boolean blue", [0.055, 0.28, 0.7, 1.0]),
        ("Boolean cut orange", [0.9, 0.22, 0.04, 1.0]),
    ] {
        scene.execute(Command::CreateMaterial {
            material: Material {
                name: name.into(),
                base_color: color,
                metallic: 0.12,
                roughness: 0.42,
                ..Default::default()
            },
        })?;
        scene.execute(Command::AddMaterialSlot {
            object_id: ObjectId(1),
            material: name.into(),
        })?;
    }
    scene.execute(Command::AssignMaterial {
        object_id: ObjectId(1),
        material: "Boolean blue".into(),
    })?;
    scene.execute(Command::AssignMaterial {
        object_id: ObjectId(2),
        material: "Boolean cut orange".into(),
    })?;
    let faces = scene
        .object(ObjectId(1))?
        .mesh
        .faces
        .iter()
        .map(|face| face.id)
        .collect();
    scene.execute(Command::AssignFaceMaterial {
        object_id: ObjectId(1),
        face_ids: faces,
        slot: 0,
    })?;
    scene.execute(Command::AddTransform {
        object_id: ObjectId(1),
        name: "Identity before Boolean".into(),
        transform: Transform::default(),
    })?;
    scene.execute(Command::Hide {
        object_id: ObjectId(2),
        hidden: true,
    })?;
    scene.execute(Command::SelectObject { id: ObjectId(1) })?;
    Ok(scene)
}

fn text_center(shape: &egui::epaint::Shape, label: &str) -> Option<egui::Pos2> {
    match shape {
        egui::epaint::Shape::Text(text) if text.galley.job.text == label => {
            Some(text.pos + text.galley.rect.center().to_vec2())
        }
        egui::epaint::Shape::Vec(shapes) => {
            shapes.iter().find_map(|shape| text_center(shape, label))
        }
        _ => None,
    }
}

impl EzeeApp {
    fn boolean_smoke_frame(
        &mut self,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(720.0, 1200.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    self.add_boolean_modifier_controls(ui, ObjectId(1));
                    let modifiers = self.scene.object(ObjectId(1)).unwrap().modifiers.clone();
                    for (index, modifier) in modifiers.iter().enumerate() {
                        self.boolean_modifier_controls(
                            ui,
                            ObjectId(1),
                            index,
                            modifier,
                            modifiers.len(),
                        );
                    }
                });
            },
        )
    }

    fn boolean_smoke_click(&mut self, ctx: &egui::Context, label: &str) -> SmokeResult {
        let output = self.boolean_smoke_frame(ctx, Vec::new());
        let point = output
            .shapes
            .iter()
            .find_map(|shape| text_center(&shape.shape, label))
            .ok_or_else(|| format!("native Boolean panel did not paint '{label}'"))?;
        self.boolean_smoke_frame(
            ctx,
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
        self.boolean_smoke_frame(
            ctx,
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
        Ok(())
    }

    fn boolean_smoke_source(&self) -> SmokeResult<BooleanModifier> {
        self.scene
            .object(ObjectId(1))?
            .modifiers
            .iter()
            .find_map(|modifier| {
                if let Modifier::Boolean(source) = modifier {
                    Some(source.clone())
                } else {
                    None
                }
            })
            .ok_or_else(|| "native Boolean panel did not create a live typed modifier".into())
    }

    fn boolean_smoke_stage(&mut self, edited: BooleanModifier) -> SmokeResult {
        let source = self.boolean_smoke_source()?;
        self.boolean_add
            .stage(&self.scene, ObjectId(1), &source, edited);
        Ok(())
    }

    pub(crate) fn smoke_boolean_modifier(&mut self) -> SmokeResult {
        let directory = tempfile::tempdir()?;
        let original_profile = self.profile;
        let base = fixture(&directory.path().join("native-boolean-source.obj"))?;
        let mut cases = Vec::new();
        for profile in 0..self.profiles.len() {
            self.profile = profile;
            for operation in [
                Operation::Union,
                Operation::Intersection,
                Operation::Difference,
            ] {
                self.cancel_operation();
                self.scene = base.clone();
                self.mode = SelectionMode::Object;
                self.auto_key = false;
                self.sync_draft();
                let ctx = egui::Context::default();
                ctx.style_mut(|style| style.animation_time = 0.0);
                let source_mesh = self.scene.object(ObjectId(1))?.mesh.clone();
                let operand = self.scene.object(ObjectId(2))?.clone();
                let before = self.scene.summary()?;
                let journal = serde_json::to_value(self.scene.command_log_file()?)?;

                self.boolean_smoke_click(&ctx, "Add Boolean modifier…")?;
                self.boolean_add.operand_object_id = Some(ObjectId(2));
                self.boolean_add.operation = operation;
                self.boolean_add.operand_material_slot = Some(1);
                self.boolean_smoke_click(&ctx, "Validate")?;
                if !self.status.starts_with("Validated at frame") {
                    return Err(self.status.clone().into());
                }
                unchanged(
                    &self.scene,
                    &before,
                    &journal,
                    "native Add Validate changed scene/history",
                )?;
                self.boolean_smoke_click(&ctx, "Cancel")?;
                unchanged(
                    &self.scene,
                    &before,
                    &journal,
                    "native Add Cancel changed scene/history",
                )?;
                self.boolean_smoke_click(&ctx, "Add Boolean modifier…")?;
                self.boolean_add.operand_object_id = Some(ObjectId(2));
                self.boolean_add.operation = operation;
                self.boolean_add.operand_material_slot = Some(1);
                let undo = self.scene.undo_labels().len();
                self.boolean_smoke_click(&ctx, "Add Boolean")?;
                let source = self.boolean_smoke_source()?;
                if self.scene.undo_labels().len() != undo + 1
                    || self.scene.object(ObjectId(1))?.mesh != source_mesh
                    || self.scene.object(ObjectId(2))? != &operand
                {
                    return Err(
                        "native Add Boolean changed source meshes/operand or lacked one undo step"
                            .into(),
                    );
                }
                check_volume(&self.scene, operation, 0.25)?;
                let result = evaluated(&self.scene, EvaluationTarget::Viewport)?;
                if result.uv0.len() != result.faces.len()
                    || !result
                        .faces
                        .iter()
                        .any(|face| face.material_slot == Some(1))
                {
                    return Err(
                        "native Boolean result lost UVs or chosen operand face material".into(),
                    );
                }

                let before = self.scene.summary()?;
                let journal = serde_json::to_value(self.scene.command_log_file()?)?;
                let mut edited = source.clone();
                edited.show_viewport = false;
                self.boolean_smoke_stage(edited.clone())?;
                if !self.has_pending_drafts() || !self.is_dirty() {
                    return Err("Boolean settings draft escaped native dirty tracking".into());
                }
                self.boolean_smoke_click(&ctx, "Validate settings")?;
                if !self.status.starts_with("Validated at frame") {
                    return Err(self.status.clone().into());
                }
                unchanged(
                    &self.scene,
                    &before,
                    &journal,
                    "Validate settings consumed the native draft",
                )?;
                self.execute(Command::Rename {
                    object_id: ObjectId(1),
                    name: "Must be blocked".into(),
                });
                unchanged(
                    &self.scene,
                    &before,
                    &journal,
                    "Boolean draft allowed another native write",
                )?;
                self.boolean_smoke_click(&ctx, "Cancel settings")?;
                if self.boolean_add.dirty() {
                    return Err("Cancel settings retained Boolean draft".into());
                }
                unchanged(
                    &self.scene,
                    &before,
                    &journal,
                    "Cancel settings changed native history",
                )?;

                self.boolean_smoke_stage(edited)?;
                self.boolean_smoke_click(&ctx, "Apply settings")?;
                if self.boolean_add.dirty()
                    || self.boolean_smoke_source()?.show_viewport
                    || (volume(&evaluated(&self.scene, EvaluationTarget::Viewport)?) - 8.0 / 6.0)
                        .abs()
                        > 1.0e-7
                    || (volume(&evaluated(&self.scene, EvaluationTarget::Render)?)
                        - expected_volume(operation, 0.25))
                    .abs()
                        > 2.0e-6
                {
                    return Err("native Boolean visibility settings did not split viewport/render evaluation".into());
                }
                let committed = self.scene.digest()?;
                self.action(Action::Undo);
                if self.scene.digest()? != before["digest"] {
                    return Err("native Boolean settings Undo mismatch".into());
                }
                self.action(Action::Redo);
                if self.scene.digest()? != committed {
                    return Err("native Boolean settings Redo mismatch".into());
                }

                let mut edited = self.boolean_smoke_source()?;
                edited.show_viewport = true;
                self.boolean_smoke_stage(edited)?;
                let before_failed = self.scene.summary()?;
                let journal_failed = serde_json::to_value(self.scene.command_log_file()?)?;
                if self.save_to(directory.path().join("missing/native-boolean.ezee"))
                    || !self.boolean_add.dirty()
                {
                    return Err("failed native Boolean Save consumed a settings draft".into());
                }
                unchanged(
                    &self.scene,
                    &before_failed,
                    &journal_failed,
                    "failed native Boolean Save changed scene/history",
                )?;
                let project = directory
                    .path()
                    .join(format!("boolean-{profile}-{operation:?}.ezee"));
                if !self.save_to(project.clone())
                    || self.has_pending_drafts()
                    || Scene::open(project)?.digest()? != self.scene.digest()?
                {
                    return Err(format!(
                        "native Boolean draft Save/reopen failed: {}",
                        self.status
                    )
                    .into());
                }
                check_volume(&self.scene, operation, 0.25)?;

                let mut invalid = self.boolean_smoke_source()?;
                invalid.operand_object_id = ObjectId(999);
                self.boolean_smoke_stage(invalid)?;
                let before_invalid = self.scene.summary()?;
                let journal_invalid = serde_json::to_value(self.scene.command_log_file()?)?;
                self.boolean_smoke_click(&ctx, "Validate settings")?;
                self.boolean_smoke_click(&ctx, "Apply settings")?;
                if !self.boolean_add.dirty() {
                    return Err("invalid native Boolean settings lost the correctable draft".into());
                }
                unchanged(
                    &self.scene,
                    &before_invalid,
                    &journal_invalid,
                    "invalid native Boolean draft changed content/history",
                )?;
                self.boolean_smoke_click(&ctx, "Cancel settings")?;

                self.boolean_smoke_click(&ctx, "Move up")?;
                if !matches!(
                    self.scene.object(ObjectId(1))?.modifiers.first(),
                    Some(Modifier::Boolean(_))
                ) {
                    return Err("native Boolean Move up did not reorder stack".into());
                }
                check_volume(&self.scene, operation, 0.25)?;
                self.boolean_smoke_click(&ctx, "Move down")?;
                if !matches!(
                    self.scene.object(ObjectId(1))?.modifiers.last(),
                    Some(Modifier::Boolean(_))
                ) {
                    return Err("native Boolean Move down did not restore stack".into());
                }

                self.execute(Command::SelectObject { id: ObjectId(2) });
                self.action(Action::Move);
                let before_move = self.scene.summary()?;
                let journal_move = serde_json::to_value(self.scene.command_log_file()?)?;
                let original_key = self.scene.evaluation_key_at(
                    ObjectId(1),
                    EvaluationTarget::Viewport,
                    self.scene.current_frame,
                )?;
                let moved = Transform {
                    translation: [0.125; 3],
                    ..Default::default()
                };
                self.draft = moved.clone();
                self.draft_dirty = true;
                self.refresh_boolean_transform_preview();
                let preview = self
                    .boolean_transform_preview
                    .scene()
                    .ok_or("native cutter draft did not build a dependent preview")?;
                check_volume(preview, operation, 0.375)?;
                let preview_mesh = evaluated(preview, EvaluationTarget::Viewport)?;
                self.viewport.render_with_pending_transform(
                    preview,
                    &self.camera,
                    [640, 480],
                    None,
                    false,
                    true,
                )?;
                if preview.evaluation_key_at(
                    ObjectId(1),
                    EvaluationTarget::Viewport,
                    preview.current_frame,
                )? == original_key
                {
                    return Err("live cutter preview reused a stale dependency key".into());
                }
                unchanged(
                    &self.scene,
                    &before_move,
                    &journal_move,
                    "live cutter preview changed source/history",
                )?;
                self.sync_draft();
                self.refresh_boolean_transform_preview();
                if self.boolean_transform_preview.active() {
                    return Err("cancelled cutter draft retained a preview".into());
                }
                unchanged(
                    &self.scene,
                    &before_move,
                    &journal_move,
                    "cutter Cancel changed source/history",
                )?;
                self.commit_transform(ObjectId(2), moved);
                if evaluated(&self.scene, EvaluationTarget::Viewport)? != preview_mesh {
                    return Err(
                        "native cutter transform commit differed from disposable preview".into(),
                    );
                }
                self.action(Action::Undo);
                check_volume(&self.scene, operation, 0.25)?;
                self.action(Action::Redo);
                check_volume(&self.scene, operation, 0.375)?;
                self.action(Action::Undo);
                self.execute(Command::SelectObject { id: ObjectId(1) });

                let before_apply = self.scene.digest()?;
                let editable = evaluated(&self.scene, EvaluationTarget::Viewport)?;
                self.boolean_smoke_click(&ctx, "Apply through")?;
                if !self.scene.object(ObjectId(1))?.modifiers.is_empty()
                    || surface_content(&self.scene.object(ObjectId(1))?.mesh)
                        != surface_content(&editable)
                    || self.scene.object(ObjectId(2))? != &operand
                {
                    return Err(format!("native Boolean Apply through changed operand or failed to bake exact stack result: {}",self.status).into());
                }
                self.action(Action::Undo);
                if self.scene.digest()? != before_apply {
                    return Err(
                        "native Boolean Apply through Undo did not restore editable stack".into(),
                    );
                }
                let replay = self.scene.command_log_file()?.replay()?;
                if replay.digest()? != self.scene.digest()?
                    || evaluated(&replay, EvaluationTarget::Viewport)?
                        != evaluated(&self.scene, EvaluationTarget::Viewport)?
                    || surface_content(&evaluated(&replay, EvaluationTarget::Viewport)?)
                        != surface_content(&editable)
                {
                    return Err("native Boolean command journal replay mismatch".into());
                }
                cases.push(json!({"profile":self.profiles[profile].navigation,"operation":operation,"volume":volume(&editable),"modifier_id":source.id,"native_buttons":true,"settings_drafts":true,"source_meshes_preserved":true,"live_cutter_preview":true,"history_replay":true}));
            }
        }
        self.profile = original_profile;
        self.sync_draft();
        self.frame_all();
        let before = self.scene.summary()?;
        let journal = serde_json::to_value(self.scene.command_log_file()?)?;
        let replay = self.scene.command_log_file()?.replay()?;
        if replay.digest()? != self.scene.digest()? {
            return Err("final native Boolean replay mismatch".into());
        }
        let mut settings = self.scene.render_settings.clone();
        settings.width = 96;
        settings.height = 96;
        settings.samples = 1;
        settings.max_bounces = 1;
        settings.camera.position = [4.0, -5.0, 3.5];
        settings.camera.target = [0.6, 0.6, 0.6];
        let image = ezee_core::render_scene(&self.scene, &settings)?;
        if image.triangle_count <= 4 {
            return Err("native Boolean render did not consume the evaluated result".into());
        }
        if let Some(capture) = self.options.smoke.clone() {
            let project = capture.with_extension("boolean.ezee");
            let export = capture.with_extension("boolean.glb");
            let render = capture.with_extension("boolean-render.png");
            let log = capture.with_extension("boolean-command-log.json");
            self.scene.save(&project)?;
            image.save_png(&render, true)?;
            let exported = self.scene.export_gltf(&export)?;
            let (roundtrip, _) = Scene::from_gltf(&export)?;
            let target = self.scene.object(ObjectId(1))?;
            let (imported_volume, imported_material_parts) =
                exported_target_volume(&roundtrip, &target.name)?;
            let mut expected_mesh = evaluated(&self.scene, EvaluationTarget::Render)?;
            let matrix = target.transform_at(self.scene.current_frame)?.matrix();
            for vertex in &mut expected_mesh.vertices {
                vertex.position = matrix
                    .transform_point3(glam::Vec3::from(vertex.position))
                    .to_array();
            }
            if exported.object_count != 1
                || (imported_volume - volume(&expected_mesh)).abs() > 2.0e-6
            {
                return Err("native Boolean GLB roundtrip changed evaluated volume".into());
            }
            std::fs::write(
                &log,
                serde_json::to_vec_pretty(&self.scene.command_log_file()?)?,
            )?;
            unchanged(
                &self.scene,
                &before,
                &journal,
                "native Boolean render/export/save changed content/history",
            )?;
            std::fs::write(
                capture.with_extension("boolean.json"),
                serde_json::to_vec_pretty(&json!({
                    "cases":cases,"profiles":self.profiles.len(),"scene_digest":self.scene.digest()?,"render_digest":image.digest,"render_triangle_count":image.triangle_count,
                    "project":project,"export":export,"render":render,"command_log":log,"export_report":exported,
                    "native_panel_buttons":true,"add_validate_cancel_apply":true,"visibility_material_settings":true,"failed_save_preserved_draft":true,"live_cutter_preview_cancel_commit":true,"gpu_preview_geometry":true,"stack_apply_undo_replay":true,"glb_roundtrip_volume":imported_volume,"glb_material_parts":imported_material_parts,"glb_aggregate_closed_incidence":true,"render_export_source_history_unchanged":true,
                }))?,
            )?;
        }
        self.status=format!("Boolean: {} native profile/operation cases · live cutter, drafts, Apply, history, replay, Save, render/export verified",cases.len());
        eprintln!("EZEE native Boolean smoke passed: {} cases", cases.len());
        Ok(())
    }
}
