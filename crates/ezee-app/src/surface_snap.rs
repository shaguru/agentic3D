//! Frozen committed-source triangle targets for constrained Move snapping.
//!
//! Surface acquisition is deliberately session based. It captures the source
//! project/revision/frame, camera projection, and source triangles once, then
//! performs bounded read-only queries while a pointer gesture is in progress.
//! The Boolean/mesh evaluators remain outside this module: targets are source
//! faces, so a snap never mutates or bakes an evaluated result.
use crate::{
    interaction::SelectionMode,
    vertex_snap::{
        Constraint, VertexSnapInput, MAX_SOURCE_OBJECTS, MAX_SOURCE_TRIANGLES, MAX_SOURCE_VERTICES,
    },
    viewport::Camera,
};
use eframe::egui;
use ezee_core::{ComponentId, ObjectId, Scene};
use glam::{DVec2, DVec3, DVec4, Vec3};
use std::collections::BTreeSet;

const MAX_QUERY_CANDIDATES: usize = 4096;
const CLIP_EPSILON: f64 = 1.0e-12;

#[derive(Clone, Debug)]
pub(crate) struct SurfaceSnapWitness {
    pub object_id: ObjectId,
    pub face_id: ComponentId,
    /// Stable fan-triangulation index within the authored source face.
    pub triangle_index: usize,
    #[cfg(test)]
    pub triangle_vertices: [ComponentId; 3],
    /// Barycentric coordinates in the original source triangle.
    pub barycentric: [f32; 3],
    #[cfg(test)]
    pub triangle_world: [Vec3; 3],
    #[cfg(test)]
    pub triangle_screen: [egui::Pos2; 3],
    pub target_world: Vec3,
    pub target_screen: egui::Pos2,
    #[cfg(test)]
    pub constrained_world: Vec3,
    pub constrained_screen: egui::Pos2,
    pub pixel_gap: f32,
    pub world_gap: f32,
}

#[derive(Clone, Debug)]
pub(crate) enum SurfaceSnapFeedback {
    Snapped(SurfaceSnapWitness),
    Searching { eligible: usize },
    Unavailable(&'static str),
}

impl SurfaceSnapFeedback {
    pub fn status(&self) -> String {
        match self {
            Self::Snapped(w) => format!(
                "Surface snap: object #{} / face #{} / triangle {} at ({:.3}, {:.3}, {:.3}); constrained gap {:.4} m ({:.1} px)",
                w.object_id.0, w.face_id.0, w.triangle_index,
                w.barycentric[0], w.barycentric[1], w.barycentric[2],
                w.world_gap, w.pixel_gap
            ),
            Self::Searching { eligible } => format!(
                "Surface snap: {eligible} visible source triangles; move the gizmo pivot near a source surface"
            ),
            Self::Unavailable(reason) => format!(
                "Surface snap unavailable: {reason}; using grid/increment/free movement"
            ),
        }
    }

    pub fn paint(&self, painter: &egui::Painter) {
        let Self::Snapped(w) = self else { return };
        let color = egui::Color32::from_rgb(102, 220, 255);
        painter.circle_stroke(w.target_screen, 7.0, egui::Stroke::new(2.0, color));
        painter.line_segment(
            [w.target_screen, w.constrained_screen],
            egui::Stroke::new(1.5, color),
        );
        painter.rect_stroke(
            egui::Rect::from_center_size(w.constrained_screen, egui::vec2(7.0, 7.0)),
            0.0,
            egui::Stroke::new(1.5, color),
            egui::StrokeKind::Outside,
        );
    }
}

#[derive(Clone, Copy, Debug)]
struct ClipVertex {
    clip: DVec4,
    world: DVec3,
    source_barycentric: DVec3,
}

#[derive(Clone, Debug)]
struct SurfaceTriangle {
    object: ObjectId,
    face: ComponentId,
    triangle_index: usize,
    #[cfg(test)]
    vertices: [ComponentId; 3],
    #[cfg(test)]
    original_world: [Vec3; 3],
    clipped: [ClipVertex; 3],
    depth: f32,
}

fn clip_value(clip: DVec4) -> [f64; 7] {
    [
        clip.w + clip.x,
        clip.w - clip.x,
        clip.w + clip.y,
        clip.w - clip.y,
        clip.z,
        clip.w - clip.z,
        clip.w - CLIP_EPSILON,
    ]
}

fn clip_polygon(mut polygon: Vec<ClipVertex>) -> Vec<ClipVertex> {
    for plane in 0..7 {
        if polygon.is_empty() {
            return polygon;
        }
        let mut output = Vec::with_capacity(polygon.len() + 1);
        let mut previous = *polygon.last().expect("non-empty polygon");
        let mut previous_value = clip_value(previous.clip)[plane];
        for current in polygon {
            let current_value = clip_value(current.clip)[plane];
            if (previous_value < 0.0) != (current_value < 0.0) {
                let denominator = previous_value - current_value;
                if denominator.abs() > f64::MIN_POSITIVE {
                    let t = previous_value / denominator;
                    output.push(ClipVertex {
                        clip: previous.clip.lerp(current.clip, t),
                        world: previous.world.lerp(current.world, t),
                        source_barycentric: previous
                            .source_barycentric
                            .lerp(current.source_barycentric, t),
                    });
                }
            }
            if current_value >= 0.0 {
                output.push(current);
            }
            previous = current;
            previous_value = current_value;
        }
        polygon = output;
    }
    polygon
}

fn project_clip(rect: egui::Rect, vertex: ClipVertex) -> Option<egui::Pos2> {
    if vertex.clip.w <= CLIP_EPSILON || !vertex.clip.is_finite() {
        return None;
    }
    let ndc = vertex.clip.truncate() / vertex.clip.w;
    let screen = egui::pos2(
        rect.left() + ((ndc.x + 1.0) * f64::from(rect.width()) * 0.5) as f32,
        rect.top() + ((1.0 - ndc.y) * f64::from(rect.height()) * 0.5) as f32,
    );
    screen.is_finite().then_some(screen)
}

fn barycentric(point: DVec2, triangle: [DVec2; 3]) -> Option<DVec3> {
    let denominator = (triangle[1] - triangle[0]).perp_dot(triangle[2] - triangle[0]);
    if !denominator.is_finite() || denominator.abs() < 1.0e-15 {
        return None;
    }
    let b = (point - triangle[0]).perp_dot(triangle[2] - triangle[0]) / denominator;
    let c = (triangle[1] - triangle[0]).perp_dot(point - triangle[0]) / denominator;
    Some(DVec3::new(1.0 - b - c, b, c))
}

fn closest_projected(point: DVec2, triangle: [DVec2; 3]) -> Option<(DVec3, DVec2)> {
    let inside = barycentric(point, triangle).filter(|b| b.min_element() >= -1.0e-9);
    if let Some(barycentric) = inside {
        return Some((barycentric, point));
    }
    let mut best: Option<(DVec3, DVec2, f64)> = None;
    for edge in 0..3 {
        let a = triangle[edge];
        let b = triangle[(edge + 1) % 3];
        let direction = b - a;
        let length = direction.length_squared();
        if !length.is_finite() || length < 1.0e-15 {
            continue;
        }
        let t = ((point - a).dot(direction) / length).clamp(0.0, 1.0);
        let closest = a + direction * t;
        let barycentric = barycentric(closest, triangle)?;
        let distance = closest.distance_squared(point);
        if best.as_ref().is_none_or(|old| distance < old.2) {
            best = Some((barycentric, closest, distance));
        }
    }
    best.map(|(barycentric, point, _)| (barycentric, point))
}

fn perspective_interpolate(
    barycentric: DVec3,
    values: [DVec3; 3],
    reciprocal_w: [f64; 3],
) -> Option<DVec3> {
    let weights = barycentric * DVec3::from_array(reciprocal_w);
    let denominator = weights.element_sum();
    if !denominator.is_finite() || denominator.abs() < f64::MIN_POSITIVE {
        return None;
    }
    let result =
        (values[0] * weights.x + values[1] * weights.y + values[2] * weights.z) / denominator;
    result.is_finite().then_some(result)
}

pub(crate) struct SurfaceSnapSession {
    project: uuid::Uuid,
    revision: u64,
    frame: u32,
    camera: Camera,
    rect: egui::Rect,
    origin: Vec3,
    constraint: Constraint,
    radius: f32,
    triangles: Vec<SurfaceTriangle>,
    occlusion: Option<crate::shadows::CpuOcclusion>,
    unavailable: Option<&'static str>,
}

impl SurfaceSnapSession {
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

    #[allow(clippy::too_many_arguments)]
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
        let mut result = Self {
            project: source.project_id,
            revision: source.revision,
            frame: source.current_frame.to_bits(),
            camera: input.camera.clone(),
            rect,
            origin,
            constraint,
            radius,
            triangles: Vec::new(),
            occlusion: None,
            unavailable: None,
        };
        result.unavailable = result
            .collect(source, input.target_scene, mode, limits)
            .err();
        if result.unavailable.is_some() {
            result.triangles.clear();
            result.occlusion = None;
        }
        result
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
            return Err("target document does not match captured source");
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
        let mut vertices = 0usize;
        let mut triangles = 0usize;
        for object in targets.objects().values().filter(|object| !object.hidden) {
            vertices = vertices.saturating_add(object.mesh.vertices.len());
            if vertices > limits[1] {
                return Err("source vertex budget exceeded (100000)");
            }
            triangles = triangles.saturating_add(
                object
                    .mesh
                    .faces
                    .iter()
                    .map(|face| face.vertices.len().saturating_sub(2))
                    .sum::<usize>(),
            );
            if triangles > limits[2] {
                return Err("source triangle budget exceeded (200000)");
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
        let matrix = self.camera.matrix(self.rect.aspect_ratio()).as_dmat4();
        for object in targets.objects().values().filter(|object| !object.hidden) {
            if selected.contains(&object.id)
                && (mode == SelectionMode::Object || object.id != active)
            {
                continue;
            }
            let object_matrix = object
                .transform_at(targets.current_frame)
                .map_err(|_| "source object pose is invalid")?
                .matrix();
            let positions = object
                .mesh
                .vertices
                .iter()
                .map(|vertex| (vertex.id, Vec3::from(vertex.position)))
                .collect::<std::collections::BTreeMap<_, _>>();
            for face in &object.mesh.faces {
                for triangle_index in 1..face.vertices.len().saturating_sub(1) {
                    let ids = [
                        face.vertices[0],
                        face.vertices[triangle_index],
                        face.vertices[triangle_index + 1],
                    ];
                    if object.id == active && ids.iter().any(|id| excluded_vertices.contains(id)) {
                        continue;
                    }
                    let original_world = ids.map(|id| {
                        object_matrix
                            .transform_point3(*positions.get(&id).expect("validated vertex"))
                    });
                    if original_world.iter().any(|point| !point.is_finite()) {
                        continue;
                    }
                    let polygon = clip_polygon(
                        original_world
                            .map(|world| ClipVertex {
                                clip: matrix * world.as_dvec3().extend(1.0),
                                world: world.as_dvec3(),
                                source_barycentric: DVec3::ZERO,
                            })
                            .into_iter()
                            .enumerate()
                            .map(|(index, mut vertex)| {
                                vertex.source_barycentric[index] = 1.0;
                                vertex
                            })
                            .collect(),
                    );
                    if polygon.len() < 3 {
                        continue;
                    }
                    let depth = original_world
                        .iter()
                        .map(|point| point.distance(self.camera.eye()))
                        .sum::<f32>()
                        / 3.0;
                    for fan in 1..polygon.len() - 1 {
                        self.triangles.push(SurfaceTriangle {
                            object: object.id,
                            face: face.id,
                            triangle_index,
                            #[cfg(test)]
                            vertices: ids,
                            #[cfg(test)]
                            original_world,
                            clipped: [polygon[0], polygon[fan], polygon[fan + 1]],
                            depth,
                        });
                    }
                }
            }
        }
        self.occlusion = Some(self.camera.source_occlusion(targets, None));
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
            && self.camera.distance.to_bits() == input.camera.distance.to_bits()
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
    }

    pub fn channels(&self) -> Vec<usize> {
        self.constraint.channels()
    }

    pub fn query(&self, raw: [f32; 3]) -> (Option<[f32; 3]>, SurfaceSnapFeedback) {
        if let Some(reason) = self.unavailable {
            return (None, SurfaceSnapFeedback::Unavailable(reason));
        }
        let raw_world = self.constraint.point(self.origin, raw);
        let Some(raw_screen) = self
            .camera
            .project(raw_world, self.rect)
            .filter(|point| self.rect.contains(*point))
        else {
            return (
                None,
                SurfaceSnapFeedback::Searching {
                    eligible: self.triangles.len(),
                },
            );
        };
        let mut candidates = Vec::new();
        for triangle in &self.triangles {
            let Some(screen) = triangle
                .clipped
                .map(|vertex| project_clip(self.rect, vertex))
                .into_iter()
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let screen = [screen[0], screen[1], screen[2]];
            let Some((barycentric, target_screen)) = closest_projected(
                DVec2::new(f64::from(raw_screen.x), f64::from(raw_screen.y)),
                screen.map(|point| DVec2::new(f64::from(point.x), f64::from(point.y))),
            ) else {
                continue;
            };
            let distance = target_screen
                .distance(DVec2::new(f64::from(raw_screen.x), f64::from(raw_screen.y)))
                as f32;
            if distance > self.radius {
                continue;
            }
            candidates.push((triangle, barycentric, target_screen, distance));
            if candidates.len() > MAX_QUERY_CANDIDATES {
                return (
                    None,
                    SurfaceSnapFeedback::Unavailable(
                        "nearby surface candidate budget exceeded (4096)",
                    ),
                );
            }
        }
        candidates.sort_by(|a, b| {
            a.3.total_cmp(&b.3)
                .then(a.0.depth.total_cmp(&b.0.depth))
                .then(a.0.object.cmp(&b.0.object))
                .then(a.0.face.cmp(&b.0.face))
                .then(a.0.triangle_index.cmp(&b.0.triangle_index))
        });
        for (triangle, clipped_barycentric, target_screen, _) in candidates {
            let reciprocal_w = triangle.clipped.map(|vertex| 1.0 / vertex.clip.w);
            let Some(world) = perspective_interpolate(
                clipped_barycentric,
                triangle.clipped.map(|vertex| vertex.world),
                reciprocal_w,
            ) else {
                continue;
            };
            let Some(source_barycentric) = perspective_interpolate(
                clipped_barycentric,
                triangle.clipped.map(|vertex| vertex.source_barycentric),
                reciprocal_w,
            ) else {
                continue;
            };
            let source_barycentric = source_barycentric / source_barycentric.element_sum();
            let world = world.as_vec3();
            if !world.is_finite()
                || !self.camera.point_visible(
                    world,
                    self.rect,
                    self.occlusion.as_ref().expect("captured source occlusion"),
                )
            {
                continue;
            }
            let Some((channels, constrained)) = self.constraint.project(self.origin, world) else {
                continue;
            };
            let Some(constrained_screen) = self
                .camera
                .project(constrained, self.rect)
                .filter(|point| self.rect.contains(*point))
            else {
                continue;
            };
            let target_screen_pos = egui::pos2(target_screen.x as f32, target_screen.y as f32);
            let pixel_gap = constrained_screen.distance(target_screen_pos);
            if pixel_gap > self.radius {
                continue;
            }
            let barycentric = source_barycentric.to_array().map(|value| value as f32);
            if barycentric
                .iter()
                .any(|value| !value.is_finite() || *value < -1.0e-4)
            {
                continue;
            }
            return (
                Some(channels),
                SurfaceSnapFeedback::Snapped(SurfaceSnapWitness {
                    object_id: triangle.object,
                    face_id: triangle.face,
                    triangle_index: triangle.triangle_index,
                    #[cfg(test)]
                    triangle_vertices: triangle.vertices,
                    barycentric,
                    #[cfg(test)]
                    triangle_world: triangle.original_world,
                    #[cfg(test)]
                    triangle_screen: triangle
                        .clipped
                        .map(|v| project_clip(self.rect, v).expect("candidate was projected")),
                    target_world: world,
                    target_screen: target_screen_pos,
                    #[cfg(test)]
                    constrained_world: constrained,
                    constrained_screen,
                    pixel_gap,
                    world_gap: constrained.distance(world),
                }),
            );
        }
        (
            None,
            SurfaceSnapFeedback::Searching {
                eligible: self.triangles.len(),
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ezee_core::{Command, Transform};

    fn capture_fixture(target_x: f32) -> (Scene, Camera, ObjectId, egui::Rect) {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Moving cage".into(),
                size: 2.0,
            })
            .unwrap();
        scene
            .execute(Command::CreatePlane {
                name: "Surface target".into(),
                width: 4.0,
                length: 4.0,
                segments_x: 1,
                segments_y: 1,
            })
            .unwrap();
        let target = scene.selection().active_object.unwrap();
        scene
            .execute(Command::Transform {
                object_id: target,
                transform: Transform {
                    translation: [target_x, 0.0, 0.0],
                    rotation_degrees: [0.0, 90.0, 0.0],
                    ..Default::default()
                },
            })
            .unwrap();
        scene
            .execute(Command::SelectObject { id: ObjectId(1) })
            .unwrap();
        let camera = Camera {
            yaw: 0.0,
            pitch: 0.0,
            distance: 10.0,
            orthographic: true,
            ..Default::default()
        };
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        (scene, camera, target, rect)
    }

    fn capture(
        scene: &Scene,
        camera: &Camera,
        rect: egui::Rect,
        mode: SelectionMode,
    ) -> SurfaceSnapSession {
        SurfaceSnapSession::capture(
            scene,
            VertexSnapInput {
                camera,
                target_scene: scene,
            },
            rect,
            mode,
            Vec3::ZERO,
            Constraint::Plane {
                channels: [1, 2],
                directions: [Vec3::Y, Vec3::Z],
            },
            12.0,
        )
    }

    #[test]
    fn captured_source_witness_reconstructs_face_point_without_mutation_and_rejects_stale_views() {
        let (mut scene, camera, target, rect) = capture_fixture(3.0);
        let before = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let session = capture(&scene, &camera, rect, SelectionMode::Object);
        assert!(session.unavailable.is_none(), "{:?}", session.unavailable);
        for _ in 0..3 {
            let (channels, feedback) = session.query([0.0, 0.7, -0.2]);
            let SurfaceSnapFeedback::Snapped(w) = feedback else {
                panic!("{feedback:?}")
            };
            assert_eq!(w.object_id, target);
            let reconstructed = w
                .triangle_world
                .into_iter()
                .zip(w.barycentric)
                .map(|(point, weight)| point * weight)
                .sum::<Vec3>();
            assert!(reconstructed.distance(w.target_world) < 1.0e-5);
            assert!(
                camera
                    .project(w.target_world, rect)
                    .unwrap()
                    .distance(w.target_screen)
                    < 0.001
            );
            assert!(w.triangle_vertices.iter().all(|id| scene
                .object(target)
                .unwrap()
                .mesh
                .vertex(*id)
                .is_ok()));
            assert!(w.triangle_screen.iter().all(|point| rect.contains(*point)));
            assert!((w.constrained_world.x).abs() < 1.0e-6);
            assert!((w.world_gap - 3.0).abs() < 1.0e-5 && w.pixel_gap < 0.001);
            let channels = channels.unwrap();
            assert!((channels[1] - 0.7).abs() < 1.0e-5 && (channels[2] + 0.2).abs() < 1.0e-5);
        }
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert!(session.matches(
            &scene,
            VertexSnapInput {
                camera: &camera,
                target_scene: &scene
            },
            rect
        ));
        let changed_view = Camera {
            orthographic: false,
            ..camera.clone()
        };
        assert!(!session.matches(
            &scene,
            VertexSnapInput {
                camera: &changed_view,
                target_scene: &scene
            },
            rect
        ));
        assert!(!session.matches(
            &scene,
            VertexSnapInput {
                camera: &camera,
                target_scene: &scene
            },
            rect.shrink(1.0)
        ));
        scene.execute(Command::SetFrame { frame: 1.0 }).unwrap();
        assert!(!session.matches(
            &scene,
            VertexSnapInput {
                camera: &camera,
                target_scene: &scene
            },
            rect
        ));
    }

    #[test]
    fn captured_source_occlusion_hidden_targets_and_moving_components_are_excluded() {
        let (mut scene, camera, target, rect) = capture_fixture(-3.0);
        let covered = capture(&scene, &camera, rect, SelectionMode::Object);
        assert!(covered.query([0.0; 3]).0.is_none());
        scene
            .execute(Command::Hide {
                object_id: ObjectId(1),
                hidden: true,
            })
            .unwrap();
        assert!(capture(&scene, &camera, rect, SelectionMode::Object)
            .query([0.0; 3])
            .0
            .is_some());
        assert!(
            covered.query([0.0; 3]).0.is_none(),
            "old sessions retain frozen blockers"
        );
        scene
            .execute(Command::Hide {
                object_id: target,
                hidden: true,
            })
            .unwrap();
        assert!(capture(&scene, &camera, rect, SelectionMode::Object)
            .triangles
            .is_empty());
        scene
            .execute(Command::Hide {
                object_id: target,
                hidden: false,
            })
            .unwrap();
        scene
            .execute(Command::Hide {
                object_id: ObjectId(1),
                hidden: false,
            })
            .unwrap();
        scene
            .execute(Command::SelectObjects {
                object_ids: vec![ObjectId(1), target],
                operation: ezee_core::ObjectSelectionOperation::Replace,
                active_object: Some(ObjectId(1)),
            })
            .unwrap();
        assert!(capture(&scene, &camera, rect, SelectionMode::Object)
            .triangles
            .is_empty());
        scene
            .execute(Command::SelectVertices {
                object_id: ObjectId(1),
                vertex_ids: vec![ComponentId(5)],
            })
            .unwrap();
        let session = capture(&scene, &camera, rect, SelectionMode::Vertex);
        assert!(session.triangles.iter().any(|t| t.object == ObjectId(1)));
        assert!(session
            .triangles
            .iter()
            .filter(|t| t.object == ObjectId(1))
            .all(|t| !t.vertices.contains(&ComponentId(5))));
    }

    #[test]
    fn capture_budget_refuses_whole_source_and_invalid_basis_never_publishes_targets() {
        let (scene, camera, _, rect) = capture_fixture(3.0);
        for limits in [[1, 100, 100], [10, 1, 100], [10, 100, 1]] {
            let session = SurfaceSnapSession::capture_with_limits(
                &scene,
                VertexSnapInput {
                    camera: &camera,
                    target_scene: &scene,
                },
                rect,
                SelectionMode::Object,
                Vec3::ZERO,
                Constraint::Axis {
                    channel: 1,
                    direction: Vec3::Y,
                },
                12.0,
                limits,
            );
            assert!(session.triangles.is_empty() && session.occlusion.is_none());
            assert!(matches!(
                session.query([0.0; 3]).1,
                SurfaceSnapFeedback::Unavailable(_)
            ));
        }
        let session = SurfaceSnapSession::capture(
            &scene,
            VertexSnapInput {
                camera: &camera,
                target_scene: &scene,
            },
            rect,
            SelectionMode::Object,
            Vec3::ZERO,
            Constraint::Axis {
                channel: 0,
                direction: Vec3::ZERO,
            },
            12.0,
        );
        assert!(matches!(
            session.query([0.0; 3]).1,
            SurfaceSnapFeedback::Unavailable(_)
        ));
    }

    #[test]
    fn perspective_barycentric_is_projectively_correct_and_clip_rejects_behind() {
        let vertices = [
            ClipVertex {
                clip: DVec4::new(-1.0, -1.0, 1.0, 1.0),
                world: DVec3::new(0.0, 0.0, 1.0),
                source_barycentric: DVec3::X,
            },
            ClipVertex {
                clip: DVec4::new(2.0, -2.0, 2.0, 2.0),
                world: DVec3::new(2.0, 0.0, 2.0),
                source_barycentric: DVec3::Y,
            },
            ClipVertex {
                clip: DVec4::new(-1.0, 2.0, 1.0, 1.0),
                world: DVec3::new(0.0, 2.0, 1.0),
                source_barycentric: DVec3::Z,
            },
        ];
        let bary = DVec3::new(0.2, 0.3, 0.5);
        let world = perspective_interpolate(
            bary,
            vertices.map(|v| v.world),
            vertices.map(|v| 1.0 / v.clip.w),
        )
        .unwrap();
        assert!((world.x - 0.352941).abs() < 1e-5 && (world.y - 1.176470).abs() < 1e-5);
        assert!(clip_polygon(vec![ClipVertex {
            clip: DVec4::new(0.0, 0.0, 1.0, -1.0),
            ..vertices[0]
        }])
        .is_empty());
    }

    #[test]
    fn projected_triangle_closest_handles_inside_and_edge_points() {
        let triangle = [
            DVec2::new(0.0, 0.0),
            DVec2::new(10.0, 0.0),
            DVec2::new(0.0, 10.0),
        ];
        let (inside, point) = closest_projected(DVec2::new(2.0, 3.0), triangle).unwrap();
        assert!(point.distance(DVec2::new(2.0, 3.0)) < 1e-10);
        assert!((inside.element_sum() - 1.0).abs() < 1e-10);
        let (edge, point) = closest_projected(DVec2::new(7.0, 7.0), triangle).unwrap();
        assert!(point.distance(DVec2::new(5.0, 5.0)) < 1e-10);
        assert!((edge.element_sum() - 1.0).abs() < 1e-10);
    }

    #[test]
    fn capture_clip_keeps_crossing_surface_and_rejects_fully_behind_triangle() {
        let inside = ClipVertex {
            clip: DVec4::new(0.0, 0.0, 0.5, 1.0),
            world: DVec3::ZERO,
            source_barycentric: DVec3::X,
        };
        let outside = ClipVertex {
            clip: DVec4::new(0.0, 0.0, 0.5, -1.0),
            world: DVec3::Z,
            source_barycentric: DVec3::Y,
        };
        let clipped = clip_polygon(vec![inside, outside, inside]);
        assert!(clipped.len() >= 3);
        assert!(clipped.iter().all(|vertex| vertex.clip.w > 0.0));
        assert!(clip_polygon(vec![outside; 3]).is_empty());
    }

    #[test]
    fn manual_session_snaps_orthographic_surface_and_prioritizes_depth_then_ids() {
        let camera = Camera {
            orthographic: true,
            distance: 8.0,
            ..Default::default()
        };
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let world = [
            Vec3::new(-1.0, -1.0, 0.0),
            Vec3::new(1.0, -1.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
        ];
        let matrix = camera.matrix(rect.aspect_ratio()).as_dmat4();
        let clipped = world.map(|point| ClipVertex {
            clip: matrix * point.as_dvec3().extend(1.0),
            world: point.as_dvec3(),
            source_barycentric: DVec3::ZERO,
        });
        let clipped = clipped
            .into_iter()
            .enumerate()
            .map(|(index, mut point)| {
                point.source_barycentric[index] = 1.0;
                point
            })
            .collect::<Vec<_>>();
        let empty = Camera::default().source_occlusion(&Scene::default(), None);
        let session = SurfaceSnapSession {
            project: uuid::Uuid::new_v4(),
            revision: 1,
            frame: 0.0_f32.to_bits(),
            camera: camera.clone(),
            rect,
            origin: Vec3::ZERO,
            constraint: Constraint::Plane {
                channels: [0, 1],
                directions: [Vec3::X, Vec3::Y],
            },
            radius: 12.0,
            triangles: vec![SurfaceTriangle {
                object: ObjectId(4),
                face: ComponentId(9),
                triangle_index: 0,
                vertices: [ComponentId(1), ComponentId(2), ComponentId(3)],
                original_world: world,
                clipped: [clipped[0], clipped[1], clipped[2]],
                depth: 2.0,
            }],
            occlusion: Some(empty),
            unavailable: None,
        };
        let (channels, feedback) = session.query([0.0, 0.0, 0.0]);
        assert!(channels.is_some());
        let SurfaceSnapFeedback::Snapped(witness) = feedback else {
            panic!("expected surface witness");
        };
        assert_eq!(witness.object_id, ObjectId(4));
        assert_eq!(witness.face_id, ComponentId(9));
        assert!((witness.barycentric.iter().sum::<f32>() - 1.0).abs() < 1.0e-5);
        assert!(witness.target_world.is_finite());
    }

    #[test]
    fn query_candidate_limit_is_all_or_unavailable() {
        let mut candidates = Vec::new();
        let camera = Camera {
            orthographic: true,
            distance: 8.0,
            ..Default::default()
        };
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let matrix = camera.matrix(rect.aspect_ratio()).as_dmat4();
        for index in 0..(MAX_QUERY_CANDIDATES + 1) {
            let clip = [
                ClipVertex {
                    clip: matrix * DVec3::new(-1.0, -1.0, 0.0).extend(1.0),
                    world: DVec3::new(-1.0, -1.0, 0.0),
                    source_barycentric: DVec3::X,
                },
                ClipVertex {
                    clip: matrix * DVec3::new(1.0, -1.0, 0.0).extend(1.0),
                    world: DVec3::new(1.0, -1.0, 0.0),
                    source_barycentric: DVec3::Y,
                },
                ClipVertex {
                    clip: matrix * DVec3::new(-1.0, 1.0, 0.0).extend(1.0),
                    world: DVec3::new(-1.0, 1.0, 0.0),
                    source_barycentric: DVec3::Z,
                },
            ];
            candidates.push(SurfaceTriangle {
                object: ObjectId(index as u64 + 1),
                face: ComponentId(1),
                triangle_index: 0,
                vertices: [ComponentId(1), ComponentId(2), ComponentId(3)],
                original_world: [Vec3::ZERO, Vec3::X, Vec3::Y],
                clipped: clip,
                depth: index as f32,
            });
        }
        let session = SurfaceSnapSession {
            project: uuid::Uuid::new_v4(),
            revision: 1,
            frame: 0.0_f32.to_bits(),
            camera,
            rect,
            origin: Vec3::ZERO,
            constraint: Constraint::Plane {
                channels: [0, 1],
                directions: [Vec3::X, Vec3::Y],
            },
            radius: 64.0,
            triangles: candidates,
            occlusion: Some(Camera::default().source_occlusion(&Scene::default(), None)),
            unavailable: None,
        };
        let (channels, feedback) = session.query([0.0, 0.0, 0.0]);
        assert!(channels.is_none());
        assert!(
            matches!(feedback, SurfaceSnapFeedback::Unavailable(reason) if reason.contains("candidate budget"))
        );
    }
}
