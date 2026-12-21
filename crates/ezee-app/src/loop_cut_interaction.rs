//! Disposable source-edge placement for the shared loop-cut command.
use crate::{interaction::SelectionMode, viewport::Camera};
use eframe::egui::{self, Key, PointerButton};
use ezee_core::{EdgeRef, ObjectId, Scene};
use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seed {
    pub object_id: ObjectId,
    pub edge: EdgeRef,
}

impl Seed {
    /// Source object-local length, independent of object transforms and view.
    pub fn length(self, scene: &Scene) -> Option<f32> {
        let mesh = &scene.object(self.object_id).ok()?.mesh;
        let a = Vec3::from(mesh.vertex(self.edge.from).ok()?.position).as_dvec3();
        let b = Vec3::from(mesh.vertex(self.edge.to).ok()?.position).as_dvec3();
        let length = a.distance(b) as f32;
        (length.is_finite() && length > 0.0).then_some(length)
    }
}

struct Guard {
    project: uuid::Uuid,
    revision: u64,
    frame: f32,
    view: [f32; 16],
    rect: egui::Rect,
}

#[derive(Default)]
pub struct Placement {
    guard: Option<Guard>,
    pub seed: Option<Seed>,
    locked: bool,
    last_pointer: Option<egui::Pos2>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Update {
    None,
    Cancel,
    Confirm,
    Slide(f32),
}

impl Placement {
    pub fn for_capture(seed: Seed) -> Self {
        Self {
            seed: Some(seed),
            locked: true,
            ..Self::default()
        }
    }

    pub fn locked(&self) -> bool {
        self.locked
    }

    pub fn hint(&self) -> &'static str {
        if self.locked {
            "Move along seed edge to slide / click or Enter to apply / Escape cancels"
        } else {
            "Hover a visible source edge / click to choose / Escape cancels"
        }
    }

    pub fn segment(
        &self,
        scene: &Scene,
        camera: &Camera,
        rect: egui::Rect,
    ) -> Option<[egui::Pos2; 2]> {
        let seed = self.seed?;
        let object = scene.object(seed.object_id).ok()?;
        let model = object.transform_at(scene.current_frame).ok()?.matrix();
        [seed.edge.from, seed.edge.to]
            .map(|id| {
                let point =
                    model.transform_point3(Vec3::from(object.mesh.vertex(id).ok()?.position));
                camera.project(point, rect)
            })
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .map(|points| [points[0], points[1]])
    }

    /// A chosen seed never silently retargets after a document, frame, view,
    /// viewport or selection-mode change. Values remain in the numeric panel.
    pub fn update(
        &mut self,
        response: &egui::Response,
        scene: &Scene,
        camera: &Camera,
        mode: SelectionMode,
        center: f32,
    ) -> Update {
        let (focused, escape, enter, modifiers, mouse, moved) = response.ctx.input(|input| {
            (
                input.focused,
                input.key_pressed(Key::Escape),
                input.key_pressed(Key::Enter),
                input.modifiers,
                input.pointer.latest_pos(),
                input.pointer.delta() != egui::Vec2::ZERO,
            )
        });
        let view = camera.matrix(response.rect.aspect_ratio()).to_cols_array();
        if !focused
            || escape
            || mode != SelectionMode::Edge
            || response.clicked_by(PointerButton::Secondary) && !modifiers.alt
            || self.guard.as_ref().is_some_and(|guard| {
                guard.project != scene.project_id
                    || guard.revision != scene.revision
                    || guard.frame != scene.current_frame
                    || guard.view != view
                    || guard.rect != response.rect
            })
        {
            return Update::Cancel;
        }
        self.guard.get_or_insert(Guard {
            project: scene.project_id,
            revision: scene.revision,
            frame: scene.current_frame,
            view,
            rect: response.rect,
        });
        let hovered = response.hovered() && !modifiers.alt;
        if !self.locked {
            // The source document, rather than the disposable cut, owns all
            // picking IDs. Leaving the viewport clears a transient candidate.
            self.seed = mouse
                .filter(|_| hovered)
                .and_then(|pos| camera.pick_edge(scene, response.rect, pos, None))
                .map(|(object_id, edge)| Seed { object_id, edge });
            if hovered && response.clicked_by(PointerButton::Primary) && self.seed.is_some() {
                self.locked = true;
                self.last_pointer = mouse;
            }
            return Update::None;
        }
        let old_pointer = self.last_pointer;
        self.last_pointer = mouse.filter(|_| hovered);
        if hovered && response.clicked_by(PointerButton::Primary)
            || enter && !response.ctx.wants_keyboard_input()
        {
            return Update::Confirm;
        }
        if !hovered || !moved {
            return Update::None;
        }
        let Some((before, after)) = old_pointer.zip(mouse) else {
            return Update::None;
        };
        self.slide(scene, camera, response.rect, center, after - before)
            .map_or(Update::None, Update::Slide)
    }

    fn slide(
        &self,
        scene: &Scene,
        camera: &Camera,
        rect: egui::Rect,
        center: f32,
        delta: egui::Vec2,
    ) -> Option<f32> {
        let [a, b] = self.segment(scene, camera, rect)?;
        let segment = b - a;
        if segment.length_sq() < 16.0 {
            return None;
        }
        let seed = self.seed?;
        let object = scene.object(seed.object_id).ok()?;
        let model = object.transform_at(scene.current_frame).ok()?.matrix();
        let matrix = camera.matrix(rect.aspect_ratio()) * model;
        let wa =
            (matrix * Vec3::from(object.mesh.vertex(seed.edge.from).ok()?.position).extend(1.0)).w;
        let wb =
            (matrix * Vec3::from(object.mesh.vertex(seed.edge.to).ok()?.position).extend(1.0)).w;
        // Convert the authored edge fraction to projected distance, apply the
        // pointer delta, then undo perspective interpolation. Orthographic
        // projection naturally reduces to linear screen-space movement.
        let screen_center = center * wb / ((1.0 - center) * wa + center * wb);
        let t = (screen_center + delta.dot(segment) / segment.length_sq()).clamp(0.001, 0.999);
        let fraction = t * wa / ((1.0 - t) * wb + t * wa);
        fraction.is_finite().then_some(fraction)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{keymap, operation_panel::OperationParameters};
    use egui::{Event, Modifiers};
    use ezee_core::{Command, ComponentId};

    struct Harness {
        ctx: egui::Context,
        scene: Scene,
        camera: Camera,
        profile: keymap::Profile,
        mode: SelectionMode,
        placement: Option<Placement>,
        parameters: OperationParameters,
        rect: egui::Rect,
        size: egui::Vec2,
        time: f64,
        confirmations: usize,
    }

    impl Harness {
        fn new(profile: &str) -> Self {
            let mut scene = Scene::default();
            scene
                .execute(Command::CreateCube {
                    name: "Pointer loop".into(),
                    size: 2.0,
                })
                .unwrap();
            let mut value = Self {
                ctx: egui::Context::default(),
                scene,
                camera: Camera::default(),
                profile: keymap::presets()
                    .into_iter()
                    .find(|entry| entry.name == profile)
                    .unwrap(),
                mode: SelectionMode::Edge,
                placement: None,
                parameters: OperationParameters::default(),
                rect: egui::Rect::NOTHING,
                size: egui::vec2(800.0, 600.0),
                time: 0.0,
                confirmations: 0,
            };
            value.frame(vec![], Modifiers::NONE, true);
            value.frame(vec![], Modifiers::NONE, true);
            value
        }

        fn frame(&mut self, events: Vec<Event>, modifiers: Modifiers, focused: bool) {
            self.time += 1.0 / 60.0;
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
                time: Some(self.time),
                focused,
                modifiers,
                events,
                ..Default::default()
            };
            let ctx = self.ctx.clone();
            let _ = ctx.run(raw, |ctx| {
                if ctx.input(|input| {
                    self.profile
                        .action(input, self.mode != SelectionMode::Object)
                }) == Some(keymap::Action::LoopCut)
                {
                    self.placement = Some(Placement::default());
                }
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        let (response, _) =
                            ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
                        self.rect = response.rect;
                        let seed = self.placement.as_ref().and_then(|placement| placement.seed);
                        let center = self.parameters.loop_center(&self.scene, seed);
                        let update = self.placement.as_mut().map(|placement| {
                            placement.update(
                                &response,
                                &self.scene,
                                &self.camera,
                                self.mode,
                                center,
                            )
                        });
                        match update {
                            Some(Update::Slide(center)) => {
                                self.parameters.set_loop_center(&self.scene, seed, center);
                            }
                            Some(Update::Confirm) => {
                                let command = self.command().unwrap();
                                self.scene.execute(command).unwrap();
                                self.placement = None;
                                self.confirmations += 1;
                            }
                            Some(Update::Cancel) => self.placement = None,
                            _ => {}
                        }
                    });
            });
        }

        fn command(&self) -> Option<Command> {
            self.placement
                .as_ref()?
                .seed
                .map(|seed| self.parameters.loop_command(seed))
        }

        fn start(&mut self) {
            let modifiers = Modifiers::CTRL;
            self.frame(
                vec![Event::Key {
                    key: Key::R,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                modifiers,
                true,
            );
            self.frame(
                vec![Event::Key {
                    key: Key::R,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers,
                }],
                modifiers,
                true,
            );
            assert!(self.placement.is_some());
        }

        fn pointer(
            &mut self,
            point: egui::Pos2,
            button: Option<(PointerButton, bool)>,
            modifiers: Modifiers,
        ) {
            let mut events = vec![Event::PointerMoved(point)];
            if let Some((button, pressed)) = button {
                events.push(Event::PointerButton {
                    pos: point,
                    button,
                    pressed,
                    modifiers,
                });
            }
            self.frame(events, modifiers, true);
        }

        fn click(&mut self, point: egui::Pos2) {
            self.pointer(point, None, Modifiers::NONE);
            self.pointer(point, Some((PointerButton::Primary, true)), Modifiers::NONE);
            self.pointer(
                point,
                Some((PointerButton::Primary, false)),
                Modifiers::NONE,
            );
        }

        fn visible_seed_point(&self) -> egui::Pos2 {
            let mesh = &self.scene.object(ObjectId(1)).unwrap().mesh;
            mesh.edges()
                .unwrap()
                .iter()
                .find_map(|edge| {
                    let a = self.camera.project(
                        Vec3::from(mesh.vertex(edge.edge.from).ok()?.position),
                        self.rect,
                    )?;
                    let b = self.camera.project(
                        Vec3::from(mesh.vertex(edge.edge.to).ok()?.position),
                        self.rect,
                    )?;
                    let point = a.lerp(b, 0.5);
                    (self.camera.pick_edge(&self.scene, self.rect, point, None)
                        == Some((ObjectId(1), edge.edge)))
                    .then_some(point)
                })
                .unwrap()
        }

        fn choose(&mut self) -> [egui::Pos2; 2] {
            self.start();
            let point = self.visible_seed_point();
            self.click(point);
            let placement = self.placement.as_ref().unwrap();
            assert!(placement.locked());
            placement
                .segment(&self.scene, &self.camera, self.rect)
                .unwrap()
        }
    }

    #[test]
    fn pointer_hover_slide_confirm_is_one_undo_step_in_every_profile() {
        for profile in ["EZEE", "3ds Max", "Blender", "Maya"] {
            let mut h = Harness::new(profile);
            let source = h.scene.summary().unwrap();
            let journal = serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap();
            h.start();
            let point = h.visible_seed_point();
            h.pointer(point, None, Modifiers::NONE);
            let command = h.command().expect("hover should expose a source seed");
            let expected = h.scene.preview_commands(vec![command]).unwrap();
            assert_eq!(
                h.scene.summary().unwrap(),
                source,
                "{profile} hover mutated scene"
            );
            assert_eq!(
                serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap(),
                journal
            );
            h.click(point);
            assert_eq!(
                h.scene.summary().unwrap(),
                source,
                "first click must only choose"
            );
            let placement = h.placement.as_ref().unwrap();
            assert!(placement.locked());
            let [a, b] = placement.segment(&h.scene, &h.camera, h.rect).unwrap();
            h.pointer(point + (b - a) * 0.15, None, Modifiers::NONE);
            assert!((h.parameters.loop_position - 0.5).abs() > 0.05);
            let preview = h
                .scene
                .preview_commands(vec![h.command().unwrap()])
                .unwrap();
            assert_ne!(preview.digest().unwrap(), expected.digest().unwrap());
            assert_eq!(h.scene.summary().unwrap(), source);
            h.click(point + (b - a) * 0.15);
            assert_eq!(h.confirmations, 1);
            assert_eq!(h.scene.digest().unwrap(), preview.digest().unwrap());
            h.scene.undo().unwrap();
            assert_eq!(
                h.scene.digest().unwrap(),
                source["digest"].as_str().unwrap()
            );
            h.scene.redo().unwrap();
            assert_eq!(h.scene.digest().unwrap(), preview.digest().unwrap());
        }
    }

    #[test]
    fn multiple_cut_slide_preserves_spacing_and_numeric_edits() {
        for orthographic in [false, true] {
            let mut h = Harness::new("Blender");
            h.camera.orthographic = orthographic;
            h.parameters.loop_count = 4;
            let [a, b] = h.choose();
            let point = a.lerp(b, 0.5);
            h.pointer(point + (b - a) * 0.05, None, Modifiers::NONE);
            assert!(h.parameters.loop_slide.abs() > 0.1);
            h.parameters.loop_slide = -0.4;
            h.frame(vec![], Modifiers::NONE, true);
            assert_eq!(
                h.parameters.loop_slide, -0.4,
                "idle pointer must preserve typed values"
            );
            let expected = h
                .scene
                .preview_commands(vec![h.command().unwrap()])
                .unwrap();
            h.frame(
                vec![Event::Key {
                    key: Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
                Modifiers::NONE,
                true,
            );
            assert_eq!(h.confirmations, 1);
            assert_eq!(h.scene.digest().unwrap(), expected.digest().unwrap());
            let stats = h
                .scene
                .object(ObjectId(1))
                .unwrap()
                .mesh
                .validate()
                .unwrap();
            assert_eq!((stats.vertices, stats.faces), (24, 22));
        }
    }

    #[test]
    fn distance_offset_pointer_sliding_preserves_local_units_numeric_edits_and_history() {
        for profile in ["EZEE", "3ds Max", "Blender", "Maya"] {
            for count in [1, 4] {
                for orthographic in [false, true] {
                    let mut h = Harness::new(profile);
                    h.camera.orthographic = orthographic;
                    h.parameters.loop_use_offset = true;
                    h.parameters.loop_count = count;
                    h.parameters.loop_offset = 0.1;
                    let source = h.scene.summary().unwrap();
                    let [a, b] = h.choose();
                    let seed = h.placement.as_ref().unwrap().seed.unwrap();
                    let point = a.lerp(b, 0.5);
                    h.pointer(point + (b - a) * 0.025, None, Modifiers::NONE);
                    assert!(
                        h.parameters.loop_offset > 0.1,
                        "{profile}/{count}/{orthographic}"
                    );
                    let center = h.parameters.loop_center(&h.scene, Some(seed));
                    assert!(
                        (h.parameters.loop_offset
                            - (center - 0.5) * seed.length(&h.scene).unwrap())
                        .abs()
                            < 1.0e-6
                    );
                    h.parameters.loop_offset = -0.12;
                    h.frame(vec![], Modifiers::NONE, true);
                    assert_eq!(h.parameters.loop_offset, -0.12);
                    assert!(
                        matches!(h.command(), Some(Command::LoopCutOffset { count: cuts, offset, .. }) if cuts == count && offset == -0.12)
                    );
                    let expected = h
                        .scene
                        .preview_commands(vec![h.command().unwrap()])
                        .unwrap()
                        .digest()
                        .unwrap();
                    assert_eq!(h.scene.summary().unwrap(), source);
                    h.frame(
                        vec![Event::Key {
                            key: Key::Enter,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: Modifiers::NONE,
                        }],
                        Modifiers::NONE,
                        true,
                    );
                    assert_eq!(h.confirmations, 1);
                    assert_eq!(h.scene.digest().unwrap(), expected);
                    h.scene.undo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), source["digest"]);
                    h.scene.redo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), expected);
                }
            }
        }
    }

    #[test]
    fn distance_offset_mode_switch_and_cancel_keep_normalized_parameters_and_source() {
        let mut h = Harness::new("Maya");
        h.parameters.loop_position = 0.3;
        h.parameters.loop_slide = -0.25;
        h.parameters.loop_count = 3;
        h.parameters.loop_use_offset = true;
        h.parameters.loop_offset = 0.1;
        let before = h.scene.summary().unwrap();
        let [a, b] = h.choose();
        let point = a.lerp(b, 0.5);
        h.pointer(point + (b - a) * 0.025, None, Modifiers::NONE);
        assert!(h.parameters.loop_offset > 0.1);
        assert_eq!(h.parameters.loop_position, 0.3);
        assert_eq!(h.parameters.loop_slide, -0.25);
        h.parameters.loop_use_offset = false;
        assert!(
            matches!(h.command(), Some(Command::LoopCutMultiple { count: 3, slide, .. }) if slide == -0.25)
        );
        h.frame(
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
            true,
        );
        assert!(h.placement.is_none());
        assert_eq!(h.confirmations, 0);
        assert_eq!(h.scene.summary().unwrap(), before);
    }

    #[test]
    fn stale_or_cancelled_placement_never_commits() {
        for reason in [
            "escape", "right", "focus", "mode", "frame", "revision", "project", "view", "viewport",
        ] {
            let mut h = Harness::new("Maya");
            h.choose();
            let mut events = vec![];
            let mut focused = true;
            match reason {
                "escape" => events.push(Event::Key {
                    key: Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }),
                "right" => {
                    let point = h.visible_seed_point();
                    h.pointer(
                        point,
                        Some((PointerButton::Secondary, true)),
                        Modifiers::NONE,
                    );
                    events.push(Event::PointerButton {
                        pos: point,
                        button: PointerButton::Secondary,
                        pressed: false,
                        modifiers: Modifiers::NONE,
                    });
                }
                "focus" => focused = false,
                "mode" => h.mode = SelectionMode::Face,
                "frame" => h
                    .scene
                    .execute(Command::SetFrame { frame: 10.0 })
                    .map(|_| ())
                    .unwrap(),
                "revision" => h
                    .scene
                    .execute(Command::Rename {
                        object_id: ObjectId(1),
                        name: "Changed".into(),
                    })
                    .map(|_| ())
                    .unwrap(),
                "project" => h.scene = Scene::default(),
                "view" => h.camera.yaw += 0.1,
                "viewport" => h.size.x += 20.0,
                _ => unreachable!(),
            }
            let before = h.scene.summary().unwrap();
            h.frame(events, Modifiers::NONE, focused);
            assert!(h.placement.is_none(), "{reason} should cancel");
            assert_eq!(h.scene.summary().unwrap(), before, "{reason} changed scene");
            assert_eq!(h.confirmations, 0);
        }
    }

    #[test]
    fn seeking_clears_hover_and_alt_navigation_cannot_choose_or_confirm() {
        let mut h = Harness::new("Maya");
        h.start();
        let point = h.visible_seed_point();
        h.pointer(point, None, Modifiers::NONE);
        assert!(h.command().is_some());
        h.pointer(egui::pos2(-20.0, -20.0), None, Modifiers::NONE);
        assert!(h.command().is_none());
        h.pointer(point, Some((PointerButton::Primary, true)), Modifiers::ALT);
        h.pointer(point, Some((PointerButton::Primary, false)), Modifiers::ALT);
        assert!(!h.placement.as_ref().unwrap().locked());
        h.click(point);
        assert!(h.placement.as_ref().unwrap().locked());
        h.pointer(point, Some((PointerButton::Primary, true)), Modifiers::ALT);
        h.pointer(point, Some((PointerButton::Primary, false)), Modifiers::ALT);
        assert_eq!(h.confirmations, 0);
    }

    #[test]
    fn perspective_slide_matches_authored_edge_fraction() {
        let mut h = Harness::new("3ds Max");
        let [a, b] = h.choose();
        let placement = h.placement.as_ref().unwrap();
        let seed = placement.seed.unwrap();
        let mesh = &h.scene.object(seed.object_id).unwrap().mesh;
        let world_a = Vec3::from(mesh.vertex(seed.edge.from).unwrap().position);
        let world_b = Vec3::from(mesh.vertex(seed.edge.to).unwrap().position);
        let old = h
            .camera
            .project(world_a.lerp(world_b, 0.5), h.rect)
            .unwrap();
        let target = h
            .camera
            .project(world_a.lerp(world_b, 0.73), h.rect)
            .unwrap();
        let actual = placement
            .slide(&h.scene, &h.camera, h.rect, 0.5, target - old)
            .unwrap();
        assert!(
            (actual - 0.73).abs() < 1.0e-5,
            "{actual} (edge {a:?}–{b:?})"
        );
        assert_ne!(seed.edge.from, ComponentId(0));
    }
}
