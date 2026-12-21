//! Source-boundary picking for the shared transactional Knife command.
use crate::viewport::Camera;
use eframe::egui::{self, Key, PointerButton};
use ezee_core::{Command, ComponentId, KnifeCut, KnifePoint, ObjectId, Scene};
use glam::Vec3;
use std::collections::BTreeSet;

impl crate::EzeeApp {
    pub(crate) fn smoke_knife(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        for profile in 0..self.profiles.len() {
            self.scene = Scene::default();
            self.cancel_operation();
            self.scene.execute(Command::CreatePlane {
                name: "Knife path".into(),
                width: 6.0,
                length: 4.0,
                segments_x: 2,
                segments_y: 1,
            })?;
            self.sync_draft();
            self.mode = crate::interaction::SelectionMode::Face;
            self.profile = profile;
            self.activate_operation(crate::operation_panel::OperationKind::Knife);
            self.modeling.knife_cuts.clear();
            let source = self.scene.digest()?;
            let ctx = egui::Context::default();
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0));
            let mut placement = Placement::default();
            // egui resolves pointer hits using widgets registered by the previous
            // frame. Register the viewport before sending the first press.
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(rect),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.interact(rect, egui::Id::new("knife_smoke"), egui::Sense::click());
                    });
                },
            );
            for x in [-3.0, 0.0, 3.0] {
                let pos = self
                    .camera
                    .project(Vec3::new(x, 0.0, 0.0), rect)
                    .ok_or("Knife point outside camera")?;
                for pressed in [true, false] {
                    let mut update = Update::None;
                    let _ = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(rect),
                            events: vec![
                                egui::Event::PointerMoved(pos),
                                egui::Event::PointerButton {
                                    pos,
                                    button: PointerButton::Primary,
                                    pressed,
                                    modifiers: egui::Modifiers::NONE,
                                },
                            ],
                            ..Default::default()
                        },
                        |ctx| {
                            egui::CentralPanel::default().show(ctx, |ui| {
                                let response = ui.interact(
                                    rect,
                                    egui::Id::new("knife_smoke"),
                                    egui::Sense::click(),
                                );
                                update = placement.update(
                                    &response,
                                    &self.scene,
                                    &self.camera,
                                    &mut self.modeling.knife_cuts,
                                );
                            });
                        },
                    );
                    if let Update::Cancel = update {
                        return Err("Knife input unexpectedly cancelled".into());
                    }
                }
                if x == -3.0 {
                    if placement.first.is_none() {
                        return Err(format!(
                            "Knife first pointer click did not pick a start in profile {profile}"
                        )
                        .into());
                    }
                    let directory = tempfile::tempdir()?;
                    let path = directory.path().join("retained-destination.ezee");
                    let existing = b"Knife Save must preserve this existing destination";
                    std::fs::write(&path, existing)?;
                    let before = self.scene.summary()?;
                    let journal = serde_json::to_value(self.scene.command_log_file()?)?;
                    self.knife_placement = Some(placement);
                    let invalid = KnifeCut {
                        face_id: ComponentId(u64::MAX),
                        start: KnifePoint::Vertex {
                            vertex_id: ComponentId(1),
                        },
                        end: KnifePoint::Vertex {
                            vertex_id: ComponentId(1),
                        },
                    };
                    for cuts in [Vec::new(), vec![invalid]] {
                        self.modeling.knife_cuts = cuts.clone();
                        let saved = self.save_to(path.clone());
                        let file_kept = std::fs::read(&path)? == existing;
                        let source_kept = self.scene.summary()? == before;
                        let journal_kept =
                            serde_json::to_value(self.scene.command_log_file()?)? == journal;
                        let cuts_kept = self.modeling.knife_cuts == cuts;
                        let pending = self.has_pending_drafts();
                        let start_kept = self
                            .knife_placement
                            .as_ref()
                            .is_some_and(|value| value.first.is_some());
                        if saved
                            || !file_kept
                            || !source_kept
                            || !journal_kept
                            || !cuts_kept
                            || !pending
                            || !start_kept
                        {
                            return Err(format!("Incomplete/invalid Knife Save: cuts={}, saved={saved}, file_kept={file_kept}, source_kept={source_kept}, journal_kept={journal_kept}, cuts_kept={cuts_kept}, pending={pending}, start_kept={start_kept}; {}", cuts.len(), self.status).into());
                        }
                    }
                    self.modeling.knife_cuts.clear();
                    placement = self
                        .knife_placement
                        .take()
                        .ok_or("Knife start lost during Save")?;
                }
            }
            if self.modeling.knife_cuts.len() != 2 || self.scene.digest()? != source {
                return Err(format!(
                    "Knife path did not stage two unchanged-source cuts: {}",
                    self.modeling.knife_cuts.len()
                )
                .into());
            }
            self.refresh_modeling_preview();
            let candidate = self
                .modeling_preview
                .scene
                .as_ref()
                .ok_or("Knife preview missing")?
                .digest()?;
            self.apply_operation();
            if self.scene.digest()? != candidate
                || self.mode != crate::interaction::SelectionMode::Edge
            {
                return Err("Knife Apply differs from preview".into());
            }
            self.action(crate::Action::Undo);
            if self.scene.digest()? != source {
                return Err("Knife did not Undo in one step".into());
            }
            self.action(crate::Action::Redo);
            if self.scene.digest()? != candidate {
                return Err("Knife Redo differs".into());
            }
            let directory = tempfile::tempdir()?;
            let path = directory.path().join("knife.ezee");
            if !self.save_to(path.clone()) || Scene::open(path)?.digest()? != candidate {
                return Err("Knife Save/reopen failed".into());
            }
        }
        self.profile = 0;
        self.document_path = None;
        self.path = "untitled.ezee".into();
        self.frame_all();
        self.status = "Knife: two-face pointer path, preview, Apply, one-step history and Save/reopen verified across four profiles".into();
        Ok(())
    }

    pub(crate) fn update_knife_placement(&mut self, response: &egui::Response) {
        if self.operation != Some(crate::operation_panel::OperationKind::Knife) {
            self.knife_placement = None;
            return;
        }
        if self.has_nonmodeling_drafts()
            || self.document_guard.pending.is_some()
            || self.drag.is_some()
        {
            return;
        }
        let mut placement = self.knife_placement.take().unwrap_or_default();
        let update = placement.update(
            response,
            &self.scene,
            &self.camera,
            &mut self.modeling.knife_cuts,
        );
        self.knife_placement = Some(placement);
        match update {
            Update::None => {}
            Update::Changed => {
                self.operation_error = None;
                self.refresh_modeling_preview();
                self.status = format!("Knife: {} staged face cuts. Continue across a neighboring face, or Enter to apply.", self.modeling.knife_cuts.len());
            }
            Update::Apply => self.apply_operation(),
            Update::Cancel => {
                self.cancel_operation();
                self.knife_placement = None;
                self.status =
                    "Knife cancelled because the source document or frame changed.".into();
            }
            Update::Message(message) => self.status = message,
        }
    }
}

#[derive(Clone)]
struct Hit {
    point: KnifePoint,
    world: Vec3,
    faces: BTreeSet<ComponentId>,
}

#[derive(Default)]
pub(crate) struct Placement {
    guard: Option<(uuid::Uuid, u64, f32, ObjectId)>,
    first: Option<Hit>,
    hover: Option<Hit>,
    known_cuts: Vec<KnifeCut>,
}

pub(crate) enum Update {
    None,
    Changed,
    Apply,
    Cancel,
    Message(String),
}

impl Placement {
    pub(crate) fn segment(&self, camera: &Camera, rect: egui::Rect) -> Option<[egui::Pos2; 2]> {
        Some([
            camera.project(self.first.as_ref()?.world, rect)?,
            camera.project(self.hover.as_ref()?.world, rect)?,
        ])
    }

    pub(crate) fn update(
        &mut self,
        response: &egui::Response,
        scene: &Scene,
        camera: &Camera,
        cuts: &mut Vec<KnifeCut>,
    ) -> Update {
        let Some(object) = scene.selection().active_object else {
            return Update::Message("Select a source object before using Knife.".into());
        };
        let guard = (
            scene.project_id,
            scene.revision,
            scene.current_frame,
            object,
        );
        if self.guard.is_some_and(|previous| previous != guard) {
            return Update::Cancel;
        }
        self.guard = Some(guard);
        // Alt is navigation in the Max/Maya profiles. A click ending a short
        // orbit gesture must never place an endpoint or break an authored path.
        if response.ctx.input(|input| input.modifiers.alt) {
            self.hover = None;
            return Update::None;
        }
        if self.known_cuts != *cuts {
            self.first = None;
            self.known_cuts = cuts.clone();
        }
        let text_focus = response.ctx.wants_keyboard_input()
            && response
                .ctx
                .memory(|memory| memory.focused().is_some_and(|id| id != response.id));
        if !text_focus && response.ctx.input(|input| input.key_pressed(Key::Enter)) {
            return if cuts.is_empty() {
                Update::Message("Choose two source-boundary points to create a cut first.".into())
            } else {
                Update::Apply
            };
        }
        if response.clicked_by(PointerButton::Secondary) {
            self.first = None;
            return Update::Message(
                "Knife path ended. Click to start another, or Enter to apply all cuts.".into(),
            );
        }
        self.hover = response
            .hover_pos()
            .and_then(|pointer| boundary_hit(scene, object, camera, response.rect, pointer));
        if !response.clicked_by(PointerButton::Primary) {
            return Update::None;
        }
        let Some(hit) = self.hover.clone() else {
            return Update::Message("Click near a visible source vertex or edge.".into());
        };
        let Some(first) = &self.first else {
            self.first = Some(hit);
            return Update::Message(
                "Knife start chosen. Click another boundary on the same face.".into(),
            );
        };
        let Some(face_id) = first.faces.intersection(&hit.faces).next().copied() else {
            return Update::Message(
                "Cross one source face at a time; choose a boundary sharing the start face.".into(),
            );
        };
        let mut candidate = cuts.clone();
        candidate.push(KnifeCut {
            face_id,
            start: first.point.clone(),
            end: hit.point.clone(),
        });
        if let Err(error) = scene.preview_commands(vec![Command::Knife {
            object_id: object,
            cuts: candidate.clone(),
        }]) {
            return Update::Message(error.to_string());
        }
        *cuts = candidate;
        self.known_cuts = cuts.clone();
        self.first = Some(hit);
        Update::Changed
    }
}

fn boundary_hit(
    scene: &Scene,
    object_id: ObjectId,
    camera: &Camera,
    rect: egui::Rect,
    pointer: egui::Pos2,
) -> Option<Hit> {
    let object = scene.object(object_id).ok()?;
    if object.hidden {
        return None;
    }
    let model = object.transform_at(scene.current_frame).ok()?.matrix();
    let (origin, end) = camera.ray_segment(rect, pointer)?;
    let ray = (end - origin).try_normalize()?;
    let occlusion = camera.source_occlusion(scene, None);
    let mut best: Option<(f32, Hit)> = None;
    for edge in object.mesh.edges().ok()? {
        let a = model.transform_point3(Vec3::from(
            object.mesh.vertex(edge.edge.from).ok()?.position,
        ));
        let b = model.transform_point3(Vec3::from(object.mesh.vertex(edge.edge.to).ok()?.position));
        let pa = camera.project(a, rect);
        let pb = camera.project(b, rect);
        let vertex = [(edge.edge.from, a, pa), (edge.edge.to, b, pb)]
            .into_iter()
            .filter_map(|(id, point, projected)| Some((id, point, projected?.distance_sq(pointer))))
            .filter(|(_, _, distance)| *distance <= 64.0)
            .min_by(|left, right| left.2.total_cmp(&right.2).then(left.0.cmp(&right.0)));
        let (point, world, faces) = if let Some((id, world, _)) = vertex {
            let faces = object
                .mesh
                .faces
                .iter()
                .filter(|face| face.vertices.contains(&id))
                .map(|face| face.id)
                .collect();
            (KnifePoint::Vertex { vertex_id: id }, world, faces)
        } else {
            let direction = (b - a).as_dvec3();
            let relative = origin - a.as_dvec3();
            let parallel = direction.dot(ray);
            let divisor = direction.length_squared() - parallel * parallel;
            if divisor <= f64::EPSILON * direction.length_squared() {
                continue;
            }
            let position =
                ((direction.dot(relative) - parallel * ray.dot(relative)) / divisor) as f32;
            if !(0.0..1.0).contains(&position) || position == 0.0 {
                continue;
            }
            let world = a.lerp(b, position);
            (
                KnifePoint::Edge {
                    edge: edge.edge,
                    position,
                },
                world,
                edge.faces.into_iter().collect(),
            )
        };
        let Some(projected) = camera.project(world, rect) else {
            continue;
        };
        let distance = projected.distance_sq(pointer);
        if distance > 100.0 || !camera.point_visible(world, rect, &occlusion) {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|(previous, _)| distance < *previous)
        {
            best = Some((
                distance,
                Hit {
                    point,
                    world,
                    faces,
                },
            ));
        }
    }
    best.map(|(_, hit)| hit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interaction_fixture() -> (Scene, Camera, egui::Rect) {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreatePlane {
                name: "Guarded Knife input".into(),
                width: 6.0,
                length: 4.0,
                segments_x: 2,
                segments_y: 1,
            })
            .unwrap();
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 50.0), egui::vec2(900.0, 700.0));
        (scene, Camera::default(), rect)
    }

    #[derive(Clone, Copy)]
    struct TestView<'a> {
        scene: &'a Scene,
        camera: &'a Camera,
        rect: egui::Rect,
    }

    fn input_frame(
        ctx: &egui::Context,
        placement: &mut Placement,
        view: TestView<'_>,
        cuts: &mut Vec<KnifeCut>,
        events: Vec<egui::Event>,
        modifiers: egui::Modifiers,
        focus_number: bool,
    ) -> Update {
        let TestView {
            scene,
            camera,
            rect,
        } = view;
        let mut update = Update::None;
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 800.0),
                )),
                focused: true,
                events,
                modifiers,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut fraction = 0.5_f32;
                    let number = ui.add(egui::DragValue::new(&mut fraction).speed(0.01));
                    if focus_number {
                        number.request_focus();
                    }
                    let response = ui.interact(
                        rect,
                        egui::Id::new("knife_input_regression"),
                        egui::Sense::click(),
                    );
                    update = placement.update(&response, scene, camera, cuts);
                });
            },
        );
        update
    }

    fn click_boundary(
        ctx: &egui::Context,
        placement: &mut Placement,
        view: TestView<'_>,
        cuts: &mut Vec<KnifeCut>,
        x: f32,
        button: PointerButton,
        modifiers: egui::Modifiers,
    ) -> Update {
        let pos = view
            .camera
            .project(Vec3::new(x, 0.0, 0.0), view.rect)
            .unwrap();
        let mut update = Update::None;
        for pressed in [true, false] {
            update = input_frame(
                ctx,
                placement,
                view,
                cuts,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers,
                    },
                ],
                modifiers,
                false,
            );
        }
        update
    }

    #[test]
    fn knife_alt_navigation_clicks_never_place_endpoints_or_end_a_staged_path() {
        let (scene, camera, rect) = interaction_fixture();
        let view = TestView {
            scene: &scene,
            camera: &camera,
            rect,
        };
        let before = scene.summary().unwrap();
        let ctx = egui::Context::default();
        let mut placement = Placement::default();
        let mut cuts = Vec::new();
        let _ = input_frame(
            &ctx,
            &mut placement,
            view,
            &mut cuts,
            vec![],
            egui::Modifiers::NONE,
            false,
        );
        assert!(matches!(
            click_boundary(
                &ctx,
                &mut placement,
                view,
                &mut cuts,
                -3.0,
                PointerButton::Primary,
                egui::Modifiers::ALT
            ),
            Update::None
        ));
        assert!(placement.first.is_none() && cuts.is_empty());
        let _ = click_boundary(
            &ctx,
            &mut placement,
            view,
            &mut cuts,
            -3.0,
            PointerButton::Primary,
            egui::Modifiers::NONE,
        );
        let start = placement
            .first
            .as_ref()
            .expect("ordinary click places a source start")
            .point
            .clone();
        for button in [PointerButton::Primary, PointerButton::Secondary] {
            assert!(matches!(
                click_boundary(
                    &ctx,
                    &mut placement,
                    view,
                    &mut cuts,
                    0.0,
                    button,
                    egui::Modifiers::ALT
                ),
                Update::None
            ));
            assert_eq!(
                placement.first.as_ref().unwrap().point,
                start,
                "navigation must preserve an authored start"
            );
            assert!(cuts.is_empty());
        }
        assert!(matches!(
            click_boundary(
                &ctx,
                &mut placement,
                view,
                &mut cuts,
                0.0,
                PointerButton::Primary,
                egui::Modifiers::NONE
            ),
            Update::Changed
        ));
        assert_eq!(cuts.len(), 1);
        assert_eq!(scene.summary().unwrap(), before);
    }

    #[test]
    fn knife_focused_numeric_enter_does_not_apply_and_changed_source_or_frame_cancels() {
        let (scene, camera, rect) = interaction_fixture();
        let view = TestView {
            scene: &scene,
            camera: &camera,
            rect,
        };
        let before = scene.summary().unwrap();
        let ctx = egui::Context::default();
        let mut placement = Placement::default();
        let mut cuts = Vec::new();
        let _ = input_frame(
            &ctx,
            &mut placement,
            view,
            &mut cuts,
            vec![],
            egui::Modifiers::NONE,
            false,
        );
        for x in [-3.0, 0.0] {
            let _ = click_boundary(
                &ctx,
                &mut placement,
                view,
                &mut cuts,
                x,
                PointerButton::Primary,
                egui::Modifiers::NONE,
            );
        }
        assert_eq!(cuts.len(), 1);
        let staged = cuts.clone();
        let _ = input_frame(
            &ctx,
            &mut placement,
            view,
            &mut cuts,
            vec![],
            egui::Modifiers::NONE,
            true,
        );
        assert!(ctx.memory(|memory| memory.focused().is_some()));
        let enter = || egui::Event::Key {
            key: Key::Enter,
            physical_key: Some(Key::Enter),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let update = input_frame(
            &ctx,
            &mut placement,
            view,
            &mut cuts,
            vec![enter()],
            egui::Modifiers::NONE,
            true,
        );
        assert!(!matches!(update, Update::Apply | Update::Cancel));
        assert_eq!(cuts, staged);
        if let Some(id) = ctx.memory(|memory| memory.focused()) {
            ctx.memory_mut(|memory| memory.surrender_focus(id));
        }
        let update = input_frame(
            &ctx,
            &mut placement,
            view,
            &mut cuts,
            vec![enter()],
            egui::Modifiers::NONE,
            false,
        );
        assert!(
            matches!(update, Update::Apply),
            "Enter applies when the viewport owns the keystroke"
        );
        assert_eq!(scene.summary().unwrap(), before);
        for command in [
            Command::Rename {
                object_id: ObjectId(1),
                name: "Changed source".into(),
            },
            Command::SetFrame { frame: 1.0 },
        ] {
            let mut changed = scene.clone();
            changed.execute(command).unwrap();
            let mut placement = Placement::default();
            let mut cuts = staged.clone();
            let _ = input_frame(
                &ctx,
                &mut placement,
                view,
                &mut cuts,
                vec![],
                egui::Modifiers::NONE,
                false,
            );
            let update = input_frame(
                &ctx,
                &mut placement,
                TestView {
                    scene: &changed,
                    ..view
                },
                &mut cuts,
                vec![enter()],
                egui::Modifiers::NONE,
                false,
            );
            assert!(
                matches!(update, Update::Cancel),
                "source guards run before Enter can publish"
            );
            assert_eq!(cuts, staged);
        }
        let mut frame_only = scene.clone();
        frame_only.current_frame = 1.0;
        let mut placement = Placement::default();
        let mut cuts = staged.clone();
        let _ = input_frame(
            &ctx,
            &mut placement,
            view,
            &mut cuts,
            vec![],
            egui::Modifiers::NONE,
            false,
        );
        assert!(
            matches!(
                input_frame(
                    &ctx,
                    &mut placement,
                    TestView {
                        scene: &frame_only,
                        ..view
                    },
                    &mut cuts,
                    vec![],
                    egui::Modifiers::NONE,
                    false
                ),
                Update::Cancel
            ),
            "frame identity is guarded independently of revision"
        );
        assert_eq!(cuts, staged);
    }

    #[test]
    fn knife_picks_source_boundary_fractions_and_exact_vertices_in_both_projections() {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreatePlane {
                name: "Cut".into(),
                width: 4.0,
                length: 4.0,
                segments_x: 1,
                segments_y: 1,
            })
            .unwrap();
        let object = ObjectId(1);
        let mesh = &scene.object(object).unwrap().mesh;
        let edge = mesh.edges().unwrap()[0].edge;
        let a = Vec3::from(mesh.vertex(edge.from).unwrap().position);
        let b = Vec3::from(mesh.vertex(edge.to).unwrap().position);
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0));
        for orthographic in [false, true] {
            let camera = Camera {
                orthographic,
                ..Default::default()
            };
            let pointer = camera.project(a.lerp(b, 0.37), rect).unwrap();
            let hit = boundary_hit(&scene, object, &camera, rect, pointer).unwrap();
            assert!(
                matches!(hit.point, KnifePoint::Edge { position, .. } if (position - 0.37).abs() < 0.0001)
            );
            let pointer = camera.project(a, rect).unwrap();
            let hit = boundary_hit(&scene, object, &camera, rect, pointer).unwrap();
            assert!(
                matches!(hit.point, KnifePoint::Vertex { vertex_id } if vertex_id == edge.from)
            );
        }
    }
}
