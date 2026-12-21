//! Native lifecycle acceptance for intersecting source-face Knife cuts.
use crate::{interaction::SelectionMode, operation_panel::OperationKind, Action, EzeeApp};
use ezee_core::{Command, EdgeRef, KnifeCut, KnifePoint, ObjectId, Scene};

impl EzeeApp {
    pub(crate) fn smoke_knife_intersections(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let directory = tempfile::tempdir()?;
        let original_profile = self.profile;
        for profile in 0..self.profiles.len() {
            self.cancel_operation();
            self.scene = Scene::default();
            self.scene.execute(Command::CreatePlane {
                name: "Shared Knife intersection".into(),
                width: 6.0,
                length: 4.0,
                segments_x: 1,
                segments_y: 1,
            })?;
            self.sync_draft();
            self.mode = SelectionMode::Face;
            self.profile = profile;
            let face = &self.scene.object(ObjectId(1))?.mesh.faces[0];
            let midpoint = |index: usize| KnifePoint::Edge {
                edge: EdgeRef::new(face.vertices[index], face.vertices[(index + 1) % 4]).unwrap(),
                position: 0.5,
            };
            let cuts = vec![
                KnifeCut {
                    face_id: face.id,
                    start: midpoint(0),
                    end: midpoint(2),
                },
                KnifeCut {
                    face_id: face.id,
                    start: midpoint(1),
                    end: midpoint(3),
                },
            ];
            let before = self.scene.summary()?;
            let journal = serde_json::to_value(self.scene.command_log_file()?)?;
            self.activate_operation(OperationKind::Knife);
            self.modeling.knife_cuts = cuts.clone();
            self.refresh_modeling_preview();
            let preview = self.modeling_preview.scene.as_ref().ok_or_else(|| {
                format!(
                    "Crossing Knife preview missing: {:?}",
                    self.modeling_preview.error
                )
            })?;
            let mesh = &preview.object(ObjectId(1))?.mesh;
            if mesh.vertices.len() != 9 || mesh.faces.len() != 4 {
                return Err(
                    "Crossing Knife failed to share one interior vertex and form four quads".into(),
                );
            }
            mesh.validate_renderable()?;
            let expected = preview.digest()?;
            if self.scene.summary()? != before || !self.has_pending_drafts() {
                return Err(
                    "Crossing Knife preview changed the source or bypassed draft guards".into(),
                );
            }
            self.cancel_operation();
            if self.scene.summary()? != before
                || serde_json::to_value(self.scene.command_log_file()?)? != journal
                || self.has_pending_drafts()
            {
                return Err(
                    "Crossing Knife Cancel changed source/history or retained a draft".into(),
                );
            }
            self.activate_operation(OperationKind::Knife);
            self.modeling.knife_cuts = cuts.clone();
            self.refresh_modeling_preview();
            if self.save_to(directory.path().join("missing/crossings.ezee"))
                || self.scene.summary()? != before
                || serde_json::to_value(self.scene.command_log_file()?)? != journal
                || self.modeling.knife_cuts != cuts
            {
                return Err(
                    "Failed crossing Knife Save changed source/history or consumed cuts".into(),
                );
            }
            self.apply_operation();
            if self.scene.digest()? != expected || self.mode != SelectionMode::Edge {
                return Err("Crossing Knife Apply differs from preview".into());
            }
            if self.scene.command_log_file()?.replay()?.digest()? != expected {
                return Err("Crossing Knife replay differs".into());
            }
            self.action(Action::Undo);
            if self.scene.summary()?["digest"] != before["digest"] {
                return Err("Crossing Knife Undo did not restore the source in one step".into());
            }
            self.action(Action::Redo);
            if self.scene.digest()? != expected {
                return Err("Crossing Knife Redo differs".into());
            }
            self.action(Action::Undo);
            self.mode = SelectionMode::Face;
            self.activate_operation(OperationKind::Knife);
            self.modeling.knife_cuts = cuts.clone();
            self.refresh_modeling_preview();
            let saved_digest = self
                .modeling_preview
                .scene
                .as_ref()
                .ok_or("Second preview missing")?
                .digest()?;
            let path = directory.path().join(format!("crossings-{profile}.ezee"));
            if !self.save_to(path.clone())
                || self.scene.digest()? != saved_digest
                || Scene::open(path)?.digest()? != saved_digest
                || self.has_pending_drafts()
            {
                return Err("Crossing Knife Save failed to publish its preview".into());
            }
            let before = self.scene.summary()?;
            let journal = serde_json::to_value(self.scene.command_log_file()?)?;
            let face = &self.scene.object(ObjectId(1))?.mesh.faces[0];
            let invalid = KnifeCut {
                face_id: face.id,
                start: KnifePoint::Vertex {
                    vertex_id: face.vertices[0],
                },
                end: KnifePoint::Vertex {
                    vertex_id: face.vertices[0],
                },
            };
            self.activate_operation(OperationKind::Knife);
            self.modeling.knife_cuts = vec![invalid];
            self.refresh_modeling_preview();
            let path = directory.path().join(format!("protected-{profile}.ezee"));
            std::fs::write(&path, b"protected crossing Knife destination")?;
            if self.modeling_preview.scene.is_some()
                || self.modeling_preview.error.is_none()
                || self.save_to(path.clone())
                || std::fs::read(path)? != b"protected crossing Knife destination"
                || self.scene.summary()? != before
                || serde_json::to_value(self.scene.command_log_file()?)? != journal
                || self.modeling.knife_cuts.is_empty()
            {
                return Err(
                    "Invalid crossing Knife Save changed protected state or consumed draft".into(),
                );
            }
            self.cancel_operation();
        }
        self.profile = original_profile;
        self.document_path = None;
        self.path = "untitled.ezee".into();
        self.frame_all();
        self.status = format!(
            "Crossing Knife: shared center, preview, Cancel, Apply, failed/valid Save, history and replay verified across {} profiles",
            self.profiles.len()
        );
        eprintln!("{}", self.status);
        Ok(())
    }
}
