//! Frozen source-cage targets for axis/plane Move snapping. No scene mutations.
use crate::{interaction::SelectionMode, viewport::Camera};
use eframe::egui;
use ezee_core::{ComponentId, ObjectId, Scene};
use glam::Vec3;
use std::collections::BTreeSet;

pub(crate) const MAX_SOURCE_OBJECTS: usize = 4096;
pub(crate) const MAX_SOURCE_VERTICES: usize = 100_000;
pub(crate) const MAX_SOURCE_TRIANGLES: usize = 200_000;

#[derive(Clone, Copy)]
pub(crate) struct VertexSnapInput<'a> {
    pub camera: &'a Camera,
    /// Always the committed source document, including during shape editing.
    pub target_scene: &'a Scene,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Constraint {
    Axis {
        channel: usize,
        direction: Vec3,
    },
    Plane {
        channels: [usize; 2],
        directions: [Vec3; 2],
    },
}

impl Constraint {
    pub(crate) fn channels(self) -> Vec<usize> {
        match self {
            Self::Axis { channel, .. } => vec![channel],
            Self::Plane { channels, .. } => channels.to_vec(),
        }
    }

    /// Closest point in world Euclidean distance, expressed in the authored
    /// channel units. Nonuniform Local axis lengths remain meaningful.
    pub(crate) fn project(self, origin: Vec3, point: Vec3) -> Option<([f32; 3], Vec3)> {
        let offset = (point - origin).as_dvec3();
        let mut channels = [0.0; 3];
        let result = match self {
            Self::Axis { channel, direction } => {
                if channel > 2 || !direction.is_finite() {
                    return None;
                }
                let direction = direction.as_dvec3();
                let length = direction.length_squared();
                if !length.is_finite() || length < 1.0e-12 {
                    return None;
                }
                let delta = offset.dot(direction) / length;
                channels[channel] = delta as f32;
                origin.as_dvec3() + direction * delta
            }
            Self::Plane {
                channels: axes,
                directions: [u, v],
            } => {
                if axes[0] > 2
                    || axes[1] > 2
                    || axes[0] == axes[1]
                    || !u.is_finite()
                    || !v.is_finite()
                {
                    return None;
                }
                let (u, v) = (u.as_dvec3(), v.as_dvec3());
                let (a, b, c) = (u.length_squared(), u.dot(v), v.length_squared());
                let determinant = a * c - b * b;
                if !determinant.is_finite()
                    || a < 1.0e-12
                    || c < 1.0e-12
                    || determinant <= a * c * 1.0e-12
                {
                    return None;
                }
                let delta_u = (offset.dot(u) * c - offset.dot(v) * b) / determinant;
                let delta_v = (offset.dot(v) * a - offset.dot(u) * b) / determinant;
                channels[axes[0]] = delta_u as f32;
                channels[axes[1]] = delta_v as f32;
                origin.as_dvec3() + u * delta_u + v * delta_v
            }
        };
        let result = result.as_vec3();
        (origin.is_finite()
            && point.is_finite()
            && result.is_finite()
            && channels.iter().all(|value| value.is_finite()))
        .then_some((channels, result))
    }

    pub(crate) fn point(self, origin: Vec3, channels: [f32; 3]) -> Vec3 {
        match self {
            Self::Axis { channel, direction } => origin + direction * channels[channel],
            Self::Plane {
                channels: axes,
                directions,
            } => origin + directions[0] * channels[axes[0]] + directions[1] * channels[axes[1]],
        }
    }

    pub(crate) fn screen_stable(self, origin: Vec3, camera: &Camera, rect: egui::Rect) -> bool {
        let Some(screen) = camera.project(origin, rect) else {
            return false;
        };
        match self {
            Self::Axis { direction, .. } => camera
                .project(origin + direction, rect)
                .is_some_and(|end| end.distance_sq(screen) >= 1.0),
            Self::Plane { directions, .. } => {
                let [Some(a), Some(b)] =
                    directions.map(|direction| camera.project(origin + direction, rect))
                else {
                    return false;
                };
                let (a, b) = (a - screen, b - screen);
                let determinant = f64::from(a.x) * f64::from(b.y) - f64::from(a.y) * f64::from(b.x);
                a.length_sq() >= 1.0
                    && b.length_sq() >= 1.0
                    && determinant.abs() >= f64::from(a.length() * b.length()) * 0.2
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct VertexSnapWitness {
    pub object_id: ObjectId,
    pub vertex_id: ComponentId,
    #[cfg(test)]
    pub target_world: Vec3,
    pub target_screen: egui::Pos2,
    #[cfg(test)]
    pub constrained_world: Vec3,
    pub constrained_screen: egui::Pos2,
    pub pixel_gap: f32,
    pub world_gap: f32,
}

#[derive(Clone, Debug)]
pub(crate) enum VertexSnapFeedback {
    Snapped(VertexSnapWitness),
    Searching { eligible: usize },
    Unavailable(&'static str),
}

impl VertexSnapFeedback {
    pub fn status(&self) -> String {
        match self {
            Self::Snapped(witness) => format!("Vertex snap: object #{} / vertex #{}; constrained gap {:.4} m ({:.1} px)",
                witness.object_id.0, witness.vertex_id.0, witness.world_gap, witness.pixel_gap),
            Self::Searching { eligible } => format!("Vertex snap: {eligible} visible source targets; move the gizmo pivot near a target"),
            Self::Unavailable(reason) => format!("Vertex snap unavailable: {reason}; using increment/free movement"),
        }
    }

    pub fn paint(&self, painter: &egui::Painter) {
        let Self::Snapped(witness) = self else {
            return;
        };
        let color = egui::Color32::from_rgb(255, 211, 85);
        painter.circle_stroke(witness.target_screen, 7.0, egui::Stroke::new(2.0, color));
        painter.line_segment(
            [witness.target_screen, witness.constrained_screen],
            egui::Stroke::new(1.5, color),
        );
        painter.rect_stroke(
            egui::Rect::from_center_size(witness.constrained_screen, egui::vec2(7.0, 7.0)),
            0.0,
            egui::Stroke::new(1.5, color),
            egui::StrokeKind::Outside,
        );
    }
}

#[derive(Clone, Debug)]
struct Target {
    object: ObjectId,
    vertex: ComponentId,
    world: Vec3,
    screen: egui::Pos2,
    depth: f32,
}

pub(crate) struct VertexSnapSession {
    project: uuid::Uuid,
    revision: u64,
    frame: u32,
    camera: Camera,
    rect: egui::Rect,
    origin: Vec3,
    constraint: Constraint,
    radius: f32,
    targets: Vec<Target>,
    unavailable: Option<&'static str>,
}

impl VertexSnapSession {
    pub fn capture(
        source: &Scene,
        input: VertexSnapInput<'_>,
        rect: egui::Rect,
        mode: SelectionMode,
        origin: Vec3,
        constraint: Constraint,
        radius: f32,
    ) -> Self {
        Self::capture_with_limits(
            source,
            input,
            rect,
            mode,
            origin,
            constraint,
            radius,
            [
                MAX_SOURCE_OBJECTS,
                MAX_SOURCE_VERTICES,
                MAX_SOURCE_TRIANGLES,
            ],
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Shares the vertex, edge and surface snap capture contract with a test budget override"
    )]
    fn capture_with_limits(
        source: &Scene,
        input: VertexSnapInput<'_>,
        rect: egui::Rect,
        mode: SelectionMode,
        origin: Vec3,
        constraint: Constraint,
        radius: f32,
        limits: [usize; 3],
    ) -> Self {
        let mut value = Self {
            project: source.project_id,
            revision: source.revision,
            frame: source.current_frame.to_bits(),
            camera: input.camera.clone(),
            rect,
            origin,
            constraint,
            radius,
            targets: Vec::new(),
            unavailable: None,
        };
        value.unavailable = value
            .collect(source, input.target_scene, mode, limits)
            .err();
        if value.unavailable.is_some() {
            value.targets.clear();
        }
        value
    }

    fn collect(
        &mut self,
        source: &Scene,
        targets: &Scene,
        mode: SelectionMode,
        limits: [usize; 3],
    ) -> Result<(), &'static str> {
        if targets.project_id != self.project
            || targets.revision != self.revision
            || targets.current_frame.to_bits() != self.frame
        {
            return Err("target document does not match the captured source");
        }
        if !self.radius.is_finite()
            || !(2.0..=64.0).contains(&self.radius)
            || !self.rect.is_finite()
            || !self.rect.is_positive()
            || self.constraint.project(self.origin, self.origin).is_none()
            || !self
                .constraint
                .screen_stable(self.origin, &self.camera, self.rect)
        {
            return Err("invalid or end-on transform basis");
        }
        if targets.objects().len() > limits[0] {
            return Err("source object budget exceeded (4096)");
        }
        let (mut vertices, mut triangles) = (0_usize, 0_usize);
        for object in targets.objects().values().filter(|object| !object.hidden) {
            vertices = vertices.saturating_add(object.mesh.vertices.len());
            if vertices > limits[1] {
                return Err("source vertex budget exceeded (100000)");
            }
            for face in &object.mesh.faces {
                triangles = triangles.saturating_add(face.vertices.len().saturating_sub(2));
                if triangles > limits[2] {
                    return Err("source triangle budget exceeded (200000)");
                }
            }
        }
        let active = source
            .selection()
            .active_object
            .ok_or("no active source object")?;
        let selected: BTreeSet<_> = source
            .selected_objects()
            .iter()
            .copied()
            .chain([active])
            .collect();
        let excluded_vertices = if mode == SelectionMode::Object {
            BTreeSet::new()
        } else {
            crate::component_transform::targets(source, mode)
                .vertex_ids(
                    &source
                        .object(active)
                        .map_err(|_| "active source object missing")?
                        .mesh,
                )
                .map_err(|_| "selected source components are invalid")?
                .into_iter()
                .collect()
        };
        let occlusion = self.camera.source_occlusion(targets, None);
        for object in targets.objects().values().filter(|object| !object.hidden) {
            if selected.contains(&object.id)
                && (mode == SelectionMode::Object || object.id != active)
            {
                continue;
            }
            let matrix = object
                .transform_at(targets.current_frame)
                .map_err(|_| "source object pose is invalid")?
                .matrix();
            for vertex in &object.mesh.vertices {
                if object.id == active && excluded_vertices.contains(&vertex.id) {
                    continue;
                }
                let world = matrix.transform_point3(Vec3::from(vertex.position));
                if !world.is_finite() {
                    continue;
                }
                let Some(screen) = self
                    .camera
                    .project(world, self.rect)
                    .filter(|screen| self.rect.contains(*screen))
                else {
                    continue;
                };
                if !self.camera.point_visible(world, self.rect, &occlusion) {
                    continue;
                }
                self.targets.push(Target {
                    object: object.id,
                    vertex: vertex.id,
                    world,
                    screen,
                    depth: world.distance(self.camera.eye()),
                });
            }
        }
        Ok(())
    }

    pub fn matches(&self, source: &Scene, input: VertexSnapInput<'_>, rect: egui::Rect) -> bool {
        self.project == source.project_id
            && self.revision == source.revision
            && self.frame == source.current_frame.to_bits()
            && self.project == input.target_scene.project_id
            && self.revision == input.target_scene.revision
            && self.frame == input.target_scene.current_frame.to_bits()
            && self.rect == rect
            && self
                .camera
                .matrix(rect.aspect_ratio())
                .to_cols_array()
                .map(f32::to_bits)
                == input
                    .camera
                    .matrix(rect.aspect_ratio())
                    .to_cols_array()
                    .map(f32::to_bits)
            && self.camera.distance.to_bits() == input.camera.distance.to_bits()
    }

    pub fn query(&self, raw_channels: [f32; 3]) -> (Option<[f32; 3]>, VertexSnapFeedback) {
        if let Some(reason) = self.unavailable {
            return (None, VertexSnapFeedback::Unavailable(reason));
        }
        let raw_world = self.constraint.point(self.origin, raw_channels);
        let Some(raw_screen) = self
            .camera
            .project(raw_world, self.rect)
            .filter(|point| self.rect.contains(*point))
        else {
            return (
                None,
                VertexSnapFeedback::Searching {
                    eligible: self.targets.len(),
                },
            );
        };
        let mut best: Option<(&Target, [f32; 3], Vec3, egui::Pos2, f32)> = None;
        for target in &self.targets {
            let distance = target.screen.distance(raw_screen);
            if distance > self.radius {
                continue;
            }
            let Some((channels, constrained)) = self.constraint.project(self.origin, target.world)
            else {
                continue;
            };
            let Some(screen) = self
                .camera
                .project(constrained, self.rect)
                .filter(|point| self.rect.contains(*point))
            else {
                continue;
            };
            let gap = screen.distance(target.screen);
            if gap > self.radius {
                continue;
            }
            let better = best.as_ref().is_none_or(|(old, _, _, _, old_distance)| {
                distance
                    .total_cmp(old_distance)
                    .then(target.depth.total_cmp(&old.depth))
                    .then(target.object.cmp(&old.object))
                    .then(target.vertex.cmp(&old.vertex))
                    .is_lt()
            });
            if better {
                best = Some((target, channels, constrained, screen, distance));
            }
        }
        match best {
            Some((target, channels, constrained, screen, _)) => (
                Some(channels),
                VertexSnapFeedback::Snapped(VertexSnapWitness {
                    object_id: target.object,
                    vertex_id: target.vertex,
                    #[cfg(test)]
                    target_world: target.world,
                    target_screen: target.screen,
                    #[cfg(test)]
                    constrained_world: constrained,
                    constrained_screen: screen,
                    pixel_gap: screen.distance(target.screen),
                    world_gap: target.world.distance(constrained),
                }),
            ),
            None => (
                None,
                VertexSnapFeedback::Searching {
                    eligible: self.targets.len(),
                },
            ),
        }
    }

    pub fn channels(&self) -> Vec<usize> {
        self.constraint.channels()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ezee_core::{Command, Transform};

    fn rect() -> egui::Rect {
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))
    }

    fn side_camera() -> Camera {
        Camera {
            yaw: 0.0,
            pitch: 0.0,
            orthographic: true,
            ..Default::default()
        }
    }

    fn source() -> Scene {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Moving source".into(),
                size: 2.0,
            })
            .unwrap();
        scene
    }

    fn plane(scene: &mut Scene, position: Vec3) -> ObjectId {
        scene
            .execute(Command::CreatePlane {
                name: "Snap target".into(),
                width: 0.04,
                length: 0.04,
                segments_x: 1,
                segments_y: 1,
            })
            .unwrap();
        let id = scene.selection().active_object.unwrap();
        scene
            .execute(Command::Transform {
                object_id: id,
                transform: Transform {
                    translation: position.to_array(),
                    ..Default::default()
                },
            })
            .unwrap();
        id
    }

    fn capture(scene: &Scene, camera: &Camera, mode: SelectionMode) -> VertexSnapSession {
        VertexSnapSession::capture(
            scene,
            VertexSnapInput {
                camera,
                target_scene: scene,
            },
            rect(),
            mode,
            Vec3::ZERO,
            Constraint::Axis {
                channel: 1,
                direction: Vec3::Y,
            },
            12.0,
        )
    }

    fn isolated(
        camera: Camera,
        constraint: Constraint,
        worlds: &[(u64, u64, Vec3)],
    ) -> VertexSnapSession {
        let scene = source();
        let mut session = capture(&scene, &camera, SelectionMode::Object);
        session.constraint = constraint;
        session.targets = worlds
            .iter()
            .map(|&(object, vertex, world)| Target {
                object: ObjectId(object),
                vertex: ComponentId(vertex),
                world,
                screen: camera.project(world, rect()).unwrap(),
                depth: world.distance(camera.eye()),
            })
            .collect();
        session.unavailable = None;
        session
    }

    fn witness(feedback: VertexSnapFeedback) -> VertexSnapWitness {
        match feedback {
            VertexSnapFeedback::Snapped(witness) => witness,
            other => panic!("expected vertex witness, got {other:?}"),
        }
    }

    #[test]
    fn closest_axis_and_plane_points_preserve_scaled_channel_units_and_reject_singular_basis() {
        let origin = Vec3::new(1.0, 2.0, 3.0);
        let axis = Constraint::Axis {
            channel: 0,
            direction: Vec3::new(0.0, 2.0, 0.0),
        };
        let (channels, point) = axis.project(origin, Vec3::new(7.0, 5.0, -4.0)).unwrap();
        assert_eq!(channels, [1.5, 0.0, 0.0]);
        assert_eq!(point, Vec3::new(1.0, 5.0, 3.0));
        let plane = Constraint::Plane {
            channels: [0, 2],
            directions: [Vec3::new(2.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 3.0)],
        };
        let (channels, point) = plane.project(origin, Vec3::new(5.0, 99.0, 6.0)).unwrap();
        assert_eq!(channels, [1.5, 0.0, 1.0]);
        assert_eq!(point, Vec3::new(5.0, 2.0, 6.0));
        for constraint in [
            Constraint::Axis {
                channel: 3,
                direction: Vec3::X,
            },
            Constraint::Axis {
                channel: 0,
                direction: Vec3::ZERO,
            },
            Constraint::Axis {
                channel: 0,
                direction: Vec3::splat(f32::NAN),
            },
            Constraint::Plane {
                channels: [0, 1],
                directions: [Vec3::X, Vec3::X],
            },
            Constraint::Plane {
                channels: [0, 0],
                directions: [Vec3::X, Vec3::Y],
            },
        ] {
            assert!(constraint.project(origin, Vec3::ZERO).is_none());
        }
    }

    #[test]
    fn query_uses_unsnapped_pivot_and_reports_constrained_world_gap_honestly() {
        let session = isolated(
            side_camera(),
            Constraint::Axis {
                channel: 1,
                direction: Vec3::Y,
            },
            &[(2, 7, Vec3::new(3.0, 1.37, 0.0))],
        );
        let (channels, feedback) = session.query([0.0, 1.37, 0.0]);
        assert_eq!(channels, Some([0.0, 1.37, 0.0]));
        let w = witness(feedback);
        assert_eq!(w.constrained_world, Vec3::new(0.0, 1.37, 0.0));
        assert_eq!(w.target_world, Vec3::new(3.0, 1.37, 0.0));
        assert_eq!(w.world_gap, 3.0);
        assert!(w.pixel_gap < 0.001);
        assert!(VertexSnapFeedback::Snapped(w)
            .status()
            .contains("constrained gap 3.0000"));
        assert!(session.query([0.0, -2.0, 0.0]).0.is_none());
        assert!(session.query([0.0, f32::INFINITY, 0.0]).0.is_none());
        let plane = isolated(
            side_camera(),
            Constraint::Plane {
                channels: [1, 2],
                directions: [Vec3::Y, Vec3::Z],
            },
            &[(3, 9, Vec3::new(2.0, 1.37, 0.71))],
        );
        let (channels, feedback) = plane.query([0.0, 1.37, 0.71]);
        assert_eq!(channels, Some([0.0, 1.37, 0.71]));
        assert_eq!(
            witness(feedback).constrained_world,
            Vec3::new(0.0, 1.37, 0.71)
        );
    }

    #[test]
    fn query_rejects_radius_and_perspective_witness_mismatches_and_ranks_deterministically() {
        let constraint = Constraint::Axis {
            channel: 1,
            direction: Vec3::Y,
        };
        // A near-camera target appears exactly beneath the raw pivot, but its
        // closest point on the captured axis projects far away: reject it.
        let camera = Camera {
            orthographic: false,
            ..side_camera()
        };
        let raw = Vec3::Y;
        let eye = camera.eye();
        let target = eye + (raw - eye) * 0.2;
        let session = isolated(camera, constraint, &[(2, 1, target)]);
        assert!(
            session.targets[0]
                .screen
                .distance(session.camera.project(raw, rect()).unwrap())
                < 0.01
        );
        assert!(session.query([0.0, 1.0, 0.0]).0.is_none());
        let mut session = isolated(
            side_camera(),
            constraint,
            &[
                (4, 2, Vec3::new(1.0, 1.0, 0.0)),
                (3, 9, Vec3::new(1.0, 1.0, 0.0)),
                (3, 7, Vec3::new(1.0, 1.0, 0.0)),
                (1, 1, Vec3::new(-1.0, 1.0, 0.0)),
            ],
        );
        for _ in 0..4 {
            let w = witness(session.query([0.0, 1.0, 0.0]).1);
            assert_eq!((w.object_id, w.vertex_id), (ObjectId(3), ComponentId(7)));
            session.targets.rotate_left(1);
        }
        // Pixel distance wins over depth and stable IDs.
        session.targets.push(Target {
            object: ObjectId(99),
            vertex: ComponentId(99),
            world: Vec3::new(-2.0, 1.02, 0.0),
            screen: session
                .camera
                .project(Vec3::new(-2.0, 1.02, 0.0), rect())
                .unwrap(),
            depth: 99.0,
        });
        assert_eq!(
            witness(session.query([0.0, 1.02, 0.0]).1).object_id,
            ObjectId(99)
        );
        // Targets may be within the acquisition circle but off the axis by
        // more than the witness circle, so no target is acquired.
        let session = isolated(
            side_camera(),
            constraint,
            &[(2, 1, Vec3::new(0.0, 1.0, 0.5))],
        );
        assert!(session.query([0.0, 1.0, 0.0]).0.is_none());
    }

    #[test]
    fn capture_uses_animated_transformed_source_vertices_without_mutating_history() {
        let mut scene = source();
        let id = plane(&mut scene, Vec3::new(0.0, 1.0, 0.0));
        for (frame, y) in [(0.0, 1.0), (10.0, 3.0)] {
            scene
                .execute(Command::SetTransformKeyframe {
                    object_id: id,
                    keyframe: ezee_core::TransformKeyframe {
                        frame,
                        transform: Transform {
                            translation: [2.0, y, 0.0],
                            rotation_degrees: [10.0, 20.0, 30.0],
                            scale: [2.0, 1.0, 0.5],
                        },
                        interpolation: ezee_core::Interpolation::Linear,
                    },
                })
                .unwrap();
        }
        scene.execute(Command::SetFrame { frame: 5.0 }).unwrap();
        scene
            .execute(Command::SelectObject { id: ObjectId(1) })
            .unwrap();
        let before = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let undo = scene.undo_labels().map(str::to_owned).collect::<Vec<_>>();
        let redo = scene.redo_labels().map(str::to_owned).collect::<Vec<_>>();
        let camera = side_camera();
        let session = capture(&scene, &camera, SelectionMode::Object);
        assert!(session.unavailable.is_none(), "{:?}", session.unavailable);
        assert_eq!(session.targets.len(), 4);
        let object = scene.object(id).unwrap();
        let matrix = object.transform_at(5.0).unwrap().matrix();
        for target in &session.targets {
            assert_eq!(target.object, id);
            let vertex = object
                .mesh
                .vertices
                .iter()
                .find(|v| v.id == target.vertex)
                .unwrap();
            assert_eq!(
                target.world,
                matrix.transform_point3(Vec3::from(vertex.position))
            );
        }
        for y in [1.0, 1.99, 2.0, 3.0] {
            let _ = session.query([0.0, y, 0.0]);
        }
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert_eq!(
            scene.undo_labels().collect::<Vec<_>>(),
            undo.iter().map(String::as_str).collect::<Vec<_>>()
        );
        assert_eq!(
            scene.redo_labels().collect::<Vec<_>>(),
            redo.iter().map(String::as_str).collect::<Vec<_>>()
        );
    }

    #[test]
    fn capture_uses_source_ids_even_when_evaluated_subdivision_and_shapes_differ() {
        let mut scene = source();
        let id = plane(&mut scene, Vec3::new(2.0, 2.0, 0.0));
        scene
            .execute(Command::AddSubdivision {
                object_id: id,
                name: "Evaluated topology".into(),
                levels: 1,
                render_levels: 1,
            })
            .unwrap();
        scene
            .execute(Command::AddShapeKey {
                object_id: id,
                name: "Unapplied shape".into(),
            })
            .unwrap();
        scene
            .execute(Command::SelectObject { id: ObjectId(1) })
            .unwrap();
        let camera = Camera::default();
        let session = capture(&scene, &camera, SelectionMode::Object);
        let source = &scene.object(id).unwrap().mesh;
        let evaluated = scene
            .object(id)
            .unwrap()
            .evaluate_at(ezee_core::EvaluationTarget::Viewport, 0.0)
            .unwrap();
        assert!(evaluated.vertices.len() > source.vertices.len());
        assert_eq!(session.targets.len(), source.vertices.len());
        assert!(session.targets.iter().all(|target| target.object == id
            && source
                .vertices
                .iter()
                .any(|vertex| vertex.id == target.vertex)));
    }

    #[test]
    fn capture_excludes_all_moving_objects_and_selected_component_vertices() {
        let camera = Camera::default();
        let mut scene = source();
        let other = plane(&mut scene, Vec3::new(3.0, 0.0, 0.0));
        scene
            .execute(Command::SelectObjects {
                object_ids: vec![ObjectId(1), other],
                operation: ezee_core::ObjectSelectionOperation::Replace,
                active_object: Some(ObjectId(1)),
            })
            .unwrap();
        assert!(capture(&scene, &camera, SelectionMode::Object)
            .targets
            .is_empty());
        for mode in [
            SelectionMode::Vertex,
            SelectionMode::Edge,
            SelectionMode::Face,
        ] {
            scene
                .execute(match mode {
                    SelectionMode::Vertex => Command::SelectVertices {
                        object_id: ObjectId(1),
                        vertex_ids: vec![ComponentId(5), ComponentId(6)],
                    },
                    SelectionMode::Edge => Command::SelectEdges {
                        object_id: ObjectId(1),
                        edges: vec![
                            ezee_core::EdgeRef::new(ComponentId(5), ComponentId(6)).unwrap()
                        ],
                    },
                    SelectionMode::Face => Command::SelectFaces {
                        object_id: ObjectId(1),
                        face_ids: vec![ComponentId(10)],
                    },
                    _ => unreachable!(),
                })
                .unwrap();
            let excluded = crate::component_transform::targets(&scene, mode)
                .vertex_ids(&scene.object(ObjectId(1)).unwrap().mesh)
                .unwrap();
            let session = capture(&scene, &camera, mode);
            assert!(session.unavailable.is_none());
            assert!(!session.targets.is_empty());
            assert!(session
                .targets
                .iter()
                .filter(|target| target.object == ObjectId(1))
                .all(|target| !excluded.contains(&target.vertex)));
            assert!(session
                .targets
                .iter()
                .any(|target| target.object == ObjectId(1)));
            if scene.selected_objects().contains(&other) {
                assert!(session.targets.iter().all(|target| target.object != other));
            }
        }
    }

    #[test]
    fn capture_obeys_source_opaque_occlusion_hidden_state_clipping_and_all_or_none_budgets() {
        let mut scene = source();
        scene
            .execute(Command::CreateCube {
                name: "Behind opaque source".into(),
                size: 0.25,
            })
            .unwrap();
        let id = scene.selection().active_object.unwrap();
        scene
            .execute(Command::Transform {
                object_id: id,
                transform: Transform {
                    translation: [-3.0, 0.0, 0.0],
                    ..Default::default()
                },
            })
            .unwrap();
        scene
            .execute(Command::SelectObject { id: ObjectId(1) })
            .unwrap();
        let camera = side_camera();
        assert!(capture(&scene, &camera, SelectionMode::Object)
            .targets
            .is_empty());
        scene
            .execute(Command::Hide {
                object_id: ObjectId(1),
                hidden: true,
            })
            .unwrap();
        assert!(!capture(&scene, &camera, SelectionMode::Object)
            .targets
            .is_empty());
        let mut clipped = camera.clone();
        clipped.set_manual_clipping(0.1, 2.0).unwrap();
        assert!(capture(&scene, &clipped, SelectionMode::Object)
            .targets
            .is_empty());
        for limits in [[1, 100, 100], [10, 1, 100], [10, 100, 1]] {
            let session = VertexSnapSession::capture_with_limits(
                &scene,
                VertexSnapInput {
                    camera: &camera,
                    target_scene: &scene,
                },
                rect(),
                SelectionMode::Object,
                Vec3::ZERO,
                Constraint::Axis {
                    channel: 1,
                    direction: Vec3::Y,
                },
                12.0,
                limits,
            );
            assert!(session.targets.is_empty());
            let (result, feedback) = session.query([0.0; 3]);
            assert!(result.is_none());
            assert!(
                matches!(feedback, VertexSnapFeedback::Unavailable(reason) if reason.contains("budget exceeded"))
            );
        }
        scene
            .execute(Command::Hide {
                object_id: id,
                hidden: true,
            })
            .unwrap();
        assert!(capture(&scene, &camera, SelectionMode::Object)
            .targets
            .is_empty());
    }

    #[test]
    fn captured_source_frame_camera_and_viewport_are_required_for_a_gesture() {
        let scene = source();
        let camera = side_camera();
        let session = capture(&scene, &camera, SelectionMode::Object);
        assert!(session.matches(
            &scene,
            VertexSnapInput {
                camera: &camera,
                target_scene: &scene
            },
            rect()
        ));
        for cause in [
            "project",
            "revision",
            "frame",
            "target_frame",
            "camera",
            "projection",
            "clip",
            "rect",
        ] {
            let mut changed = scene.clone();
            let mut target = scene.clone();
            let mut view = camera.clone();
            let mut area = rect();
            match cause {
                "project" => changed.project_id = uuid::Uuid::new_v4(),
                "revision" => changed.revision += 1,
                "frame" => changed.current_frame += 1.0,
                "target_frame" => target.current_frame += 1.0,
                "camera" => view.yaw += 0.01,
                "projection" => view.orthographic = false,
                "clip" => view.set_manual_clipping(0.5, 10.0).unwrap(),
                "rect" => area.max.x -= 1.0,
                _ => unreachable!(),
            }
            assert!(
                !session.matches(
                    &changed,
                    VertexSnapInput {
                        camera: &view,
                        target_scene: &target
                    },
                    area
                ),
                "{cause}"
            );
        }
        let mut foreign = scene.clone();
        foreign.project_id = uuid::Uuid::new_v4();
        let unavailable = VertexSnapSession::capture(
            &scene,
            VertexSnapInput {
                camera: &camera,
                target_scene: &foreign,
            },
            rect(),
            SelectionMode::Object,
            Vec3::ZERO,
            Constraint::Axis {
                channel: 1,
                direction: Vec3::Y,
            },
            12.0,
        );
        assert!(matches!(
            unavailable.query([0.0; 3]).1,
            VertexSnapFeedback::Unavailable(_)
        ));
    }
}
