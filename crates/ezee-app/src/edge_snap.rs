//! Frozen committed-source edge acquisition for constrained Move gestures.
use crate::{
    interaction::SelectionMode,
    vertex_snap::{
        Constraint, VertexSnapInput, MAX_SOURCE_OBJECTS, MAX_SOURCE_TRIANGLES, MAX_SOURCE_VERTICES,
    },
    viewport::Camera,
};
use eframe::egui;
use ezee_core::{EdgeRef, ObjectId, Scene};
use glam::{DVec4, Vec3};
use std::collections::{BTreeMap, BTreeSet};

const MAX_SOURCE_EDGES: usize = 200_000;
const MAX_QUERY_CANDIDATES: usize = 4096;

#[derive(Clone, Debug)]
pub(crate) struct EdgeSnapWitness {
    pub object_id: ObjectId,
    pub edge: EdgeRef,
    /// Parameter along canonical source endpoints, from 0 to 1.
    pub parameter: f32,
    /// Frustum-clipped endpoint projections.
    pub edge_screen: [egui::Pos2; 2],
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
pub(crate) enum EdgeSnapFeedback {
    Snapped(EdgeSnapWitness),
    Searching { eligible: usize },
    Unavailable(&'static str),
}

impl EdgeSnapFeedback {
    pub fn status(&self) -> String {
        match self {
            Self::Snapped(w) => format!(
                "Edge snap: object #{} / edge #{}–#{} at {:.3}; constrained gap {:.4} m ({:.1} px)",
                w.object_id.0, w.edge.from.0, w.edge.to.0, w.parameter, w.world_gap, w.pixel_gap
            ),
            Self::Searching { eligible } => format!(
                "Edge snap: {eligible} source segments; move the gizmo pivot near a visible edge"
            ),
            Self::Unavailable(reason) => {
                format!("Edge snap unavailable: {reason}; using grid/increment/free movement")
            }
        }
    }

    pub fn paint(&self, painter: &egui::Painter) {
        let Self::Snapped(w) = self else {
            return;
        };
        let color = egui::Color32::from_rgb(255, 162, 85);
        // The closest point passed source occlusion; do not highlight distant
        // portions of the segment that may lie behind another source surface.
        let tangent = (w.edge_screen[1] - w.edge_screen[0]).normalized() * 9.0;
        painter.line_segment(
            [w.target_screen - tangent, w.target_screen + tangent],
            egui::Stroke::new(2.0, color),
        );
        painter.circle_stroke(w.target_screen, 6.0, egui::Stroke::new(2.0, color));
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

#[derive(Clone, Debug)]
struct Segment {
    object: ObjectId,
    edge: EdgeRef,
    world: [Vec3; 2],
    interval: [f64; 2],
    screen: [egui::Pos2; 2],
    reciprocal_w: [f64; 2],
}

/// Clip a straight world segment in homogeneous space, including edges whose
/// endpoints are off-screen or on opposite sides of a clip plane.
fn projected_segment(
    camera: &Camera,
    rect: egui::Rect,
    world: [Vec3; 2],
) -> Option<([f64; 2], [egui::Pos2; 2], [f64; 2])> {
    if world.iter().any(|point| !point.is_finite()) {
        return None;
    }
    let matrix = camera.matrix(rect.aspect_ratio());
    let clip = world.map(|point| (matrix * point.extend(1.0)).as_dvec4());
    if clip.iter().any(|point| !point.is_finite()) {
        return None;
    }
    let planes = |point: DVec4| {
        [
            point.w + point.x,
            point.w - point.x,
            point.w + point.y,
            point.w - point.y,
            point.z,
            point.w - point.z,
            point.w - 1e-12,
        ]
    };
    let (a, b) = (planes(clip[0]), planes(clip[1]));
    let (mut low, mut high) = (0.0_f64, 1.0_f64);
    for (a, b) in a.into_iter().zip(b) {
        if a < 0.0 && b < 0.0 {
            return None;
        }
        if (a < 0.0) != (b < 0.0) {
            let cross = a / (a - b);
            if a < 0.0 {
                low = low.max(cross);
            } else {
                high = high.min(cross);
            }
        }
    }
    if high < low {
        return None;
    }
    let endpoints = [low, high].map(|t| clip[0].lerp(clip[1], t));
    let reciprocal_w = endpoints.map(|point| 1.0 / point.w);
    if reciprocal_w
        .iter()
        .any(|value| !value.is_finite() || *value <= 0.0)
    {
        return None;
    }
    let screen = endpoints.map(|point| {
        egui::pos2(
            rect.left() + ((point.x / point.w + 1.0) * f64::from(rect.width()) * 0.5) as f32,
            rect.top() + ((1.0 - point.y / point.w) * f64::from(rect.height()) * 0.5) as f32,
        )
    });
    screen
        .iter()
        .all(|point| point.x.is_finite() && point.y.is_finite())
        .then_some(([low, high], screen, reciprocal_w))
}

impl Segment {
    fn closest(&self, screen: egui::Pos2) -> Option<(f32, Vec3, egui::Pos2, f32)> {
        let line = self.screen[1] - self.screen[0];
        // A collapsed projected segment has no useful edge direction.
        if line.length_sq() < 1e-6 {
            return None;
        }
        let screen_t = ((screen - self.screen[0]).dot(line) / line.length_sq()).clamp(0.0, 1.0);
        let target_screen = self.screen[0] + line * screen_t;
        let lambda = f64::from(screen_t);
        let perspective_t = lambda * self.reciprocal_w[1]
            / ((1.0 - lambda) * self.reciprocal_w[0] + lambda * self.reciprocal_w[1]);
        let parameter = self.interval[0] + (self.interval[1] - self.interval[0]) * perspective_t;
        let point = self.world[0]
            .as_dvec3()
            .lerp(self.world[1].as_dvec3(), parameter)
            .as_vec3();
        point.is_finite().then_some((
            parameter as f32,
            point,
            target_screen,
            screen.distance(target_screen),
        ))
    }
}

pub(crate) struct EdgeSnapSession {
    project: uuid::Uuid,
    revision: u64,
    frame: u32,
    camera: Camera,
    rect: egui::Rect,
    origin: Vec3,
    constraint: Constraint,
    radius: f32,
    segments: Vec<Segment>,
    occlusion: Option<crate::shadows::CpuOcclusion>,
    unavailable: Option<&'static str>,
}

impl EdgeSnapSession {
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
                MAX_SOURCE_EDGES,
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
        limits: [usize; 4],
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
            segments: Vec::new(),
            occlusion: None,
            unavailable: None,
        };
        result.unavailable = result
            .collect(source, input.target_scene, mode, limits)
            .err();
        if result.unavailable.is_some() {
            result.segments.clear();
            result.occlusion = None;
        }
        result
    }

    fn collect(
        &mut self,
        source: &Scene,
        targets: &Scene,
        mode: SelectionMode,
        limits: [usize; 4],
    ) -> Result<(), &'static str> {
        if self.project != targets.project_id
            || self.revision != targets.revision
            || self.frame != targets.current_frame.to_bits()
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
        let (mut vertices, mut triangles, mut edges) = (0_usize, 0_usize, 0_usize);
        let mut inventories = BTreeMap::new();
        for object in targets.objects().values().filter(|object| !object.hidden) {
            vertices = vertices.saturating_add(object.mesh.vertices.len());
            if vertices > limits[1] {
                return Err("source vertex budget exceeded (100000)");
            }
            let mut inventory = BTreeSet::new();
            for face in &object.mesh.faces {
                triangles = triangles.saturating_add(face.vertices.len().saturating_sub(2));
                if triangles > limits[2] {
                    return Err("source triangle budget exceeded (200000)");
                }
                for index in 0..face.vertices.len() {
                    let edge = EdgeRef::new(
                        face.vertices[index],
                        face.vertices[(index + 1) % face.vertices.len()],
                    )
                    .map_err(|_| "source edge is invalid")?;
                    if inventory.insert(edge) {
                        edges = edges.saturating_add(1);
                        if edges > limits[3] {
                            return Err("source edge budget exceeded (200000)");
                        }
                    }
                }
            }
            inventories.insert(object.id, inventory);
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
        let excluded = if mode == SelectionMode::Object {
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
            let points: BTreeMap<_, _> = object
                .mesh
                .vertices
                .iter()
                .map(|vertex| {
                    (
                        vertex.id,
                        matrix.transform_point3(Vec3::from(vertex.position)),
                    )
                })
                .collect();
            for edge in &inventories[&object.id] {
                if object.id == active
                    && (excluded.contains(&edge.from) || excluded.contains(&edge.to))
                {
                    continue;
                }
                let world = [
                    *points
                        .get(&edge.from)
                        .ok_or("source edge endpoint missing")?,
                    *points.get(&edge.to).ok_or("source edge endpoint missing")?,
                ];
                let Some((interval, screen, reciprocal_w)) =
                    projected_segment(&self.camera, self.rect, world)
                else {
                    continue;
                };
                self.segments.push(Segment {
                    object: object.id,
                    edge: *edge,
                    world,
                    interval,
                    screen,
                    reciprocal_w,
                });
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

    pub fn query(&self, raw: [f32; 3]) -> (Option<[f32; 3]>, EdgeSnapFeedback) {
        if let Some(reason) = self.unavailable {
            return (None, EdgeSnapFeedback::Unavailable(reason));
        }
        let searching = || {
            (
                None,
                EdgeSnapFeedback::Searching {
                    eligible: self.segments.len(),
                },
            )
        };
        let Some(screen) = self
            .camera
            .project(self.constraint.point(self.origin, raw), self.rect)
            .filter(|screen| self.rect.contains(*screen))
        else {
            return searching();
        };
        let mut candidates = Vec::new();
        for segment in &self.segments {
            let min =
                segment.screen[0].min(segment.screen[1]) - egui::vec2(self.radius, self.radius);
            let max =
                segment.screen[0].max(segment.screen[1]) + egui::vec2(self.radius, self.radius);
            if !egui::Rect::from_min_max(min, max).contains(screen) {
                continue;
            }
            let Some((parameter, point, target_screen, distance)) = segment.closest(screen) else {
                continue;
            };
            if distance > self.radius {
                continue;
            }
            candidates.push((segment, parameter, point, target_screen, distance));
            if candidates.len() > MAX_QUERY_CANDIDATES {
                return (
                    None,
                    EdgeSnapFeedback::Unavailable("nearby edge candidate budget exceeded (4096)"),
                );
            }
        }
        candidates.sort_by(|a, b| {
            a.4.total_cmp(&b.4)
                .then(
                    a.2.distance(self.camera.eye())
                        .total_cmp(&b.2.distance(self.camera.eye())),
                )
                .then(a.0.object.cmp(&b.0.object))
                .then(a.0.edge.cmp(&b.0.edge))
        });
        for (segment, parameter, point, target_screen, _) in candidates {
            if !self.camera.point_visible(
                point,
                self.rect,
                self.occlusion.as_ref().expect("captured source visibility"),
            ) {
                continue;
            }
            let Some((channels, constrained)) = self.constraint.project(self.origin, point) else {
                continue;
            };
            let Some(constrained_screen) = self
                .camera
                .project(constrained, self.rect)
                .filter(|screen| self.rect.contains(*screen))
            else {
                continue;
            };
            let pixel_gap = constrained_screen.distance(target_screen);
            if pixel_gap > self.radius {
                continue;
            }
            return (
                Some(channels),
                EdgeSnapFeedback::Snapped(EdgeSnapWitness {
                    object_id: segment.object,
                    edge: segment.edge,
                    parameter,
                    edge_screen: segment.screen,
                    #[cfg(test)]
                    target_world: point,
                    target_screen,
                    #[cfg(test)]
                    constrained_world: constrained,
                    constrained_screen,
                    pixel_gap,
                    world_gap: constrained.distance(point),
                }),
            );
        }
        searching()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ezee_core::{Command, ComponentId, Transform};

    fn rect() -> egui::Rect {
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))
    }

    fn camera() -> Camera {
        Camera {
            yaw: 0.0,
            pitch: 0.0,
            distance: 10.0,
            orthographic: true,
            ..Default::default()
        }
    }

    fn constraint() -> Constraint {
        Constraint::Axis {
            channel: 1,
            direction: Vec3::Y,
        }
    }

    fn source() -> Scene {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Moving source cage".into(),
                size: 2.0,
            })
            .unwrap();
        scene
    }

    fn plane(scene: &mut Scene, position: Vec3) -> ObjectId {
        scene
            .execute(Command::CreatePlane {
                name: "Committed edge target".into(),
                width: 0.04,
                length: 4.0,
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

    fn capture(scene: &Scene, view: &Camera, mode: SelectionMode) -> EdgeSnapSession {
        EdgeSnapSession::capture(
            scene,
            VertexSnapInput {
                camera: view,
                target_scene: scene,
            },
            rect(),
            mode,
            Vec3::ZERO,
            constraint(),
            12.0,
        )
    }

    fn segment(view: &Camera, object: u64, from: u64, to: u64, world: [Vec3; 2]) -> Segment {
        let (interval, screen, reciprocal_w) = projected_segment(view, rect(), world).unwrap();
        Segment {
            object: ObjectId(object),
            edge: EdgeRef::new(ComponentId(from), ComponentId(to)).unwrap(),
            world,
            interval,
            screen,
            reciprocal_w,
        }
    }

    fn isolated(
        view: Camera,
        basis: Constraint,
        segments: &[(u64, u64, u64, [Vec3; 2])],
    ) -> EdgeSnapSession {
        let scene = source();
        let mut result = capture(&scene, &view, SelectionMode::Object);
        result.constraint = basis;
        result.segments = segments
            .iter()
            .map(|&(id, a, b, world)| segment(&view, id, a, b, world))
            .collect();
        result.occlusion = Some(view.source_occlusion(&Scene::default(), None));
        result.unavailable = None;
        result
    }

    fn witness(feedback: EdgeSnapFeedback) -> EdgeSnapWitness {
        match feedback {
            EdgeSnapFeedback::Snapped(w) => w,
            other => panic!("expected edge witness, got {other:?}"),
        }
    }

    #[test]
    fn perspective_interpolation_recovers_world_parameter_instead_of_screen_fraction() {
        let view = Camera {
            orthographic: false,
            ..camera()
        };
        let world = [Vec3::new(0.0, -1.0, 0.0), Vec3::new(5.0, 1.0, 0.0)];
        let edge = segment(&view, 2, 1, 3, world);
        let midpoint = edge.screen[0].lerp(edge.screen[1], 0.5);
        let (t, point, screen, gap) = edge.closest(midpoint).unwrap();
        // Depths are 10 and 5. A projected midpoint is at t=2/3 in world space.
        assert!((t - 2.0 / 3.0).abs() < 1.0e-6, "{t}");
        assert!(point.distance(world[0].lerp(world[1], 2.0 / 3.0)) < 1.0e-6);
        assert!(view.project(point, rect()).unwrap().distance(screen) < 0.001);
        assert!(gap < 0.001);
        assert!((t - 0.5).abs() > 0.1);
    }

    #[test]
    fn clipping_keeps_crossing_segments_and_rejects_behind_camera_or_collapsed_edges() {
        let mut view = camera();
        let edge = segment(
            &view,
            2,
            1,
            3,
            [Vec3::new(0.0, -100.0, 0.0), Vec3::new(0.0, 100.0, 0.0)],
        );
        assert!(edge.interval[0] > 0.0 && edge.interval[1] < 1.0);
        let (t, point, screen, _) = edge.closest(rect().center()).unwrap();
        assert!((t - 0.5).abs() < 1.0e-6 && point.length() < 1.0e-5);
        assert!(screen.distance(rect().center()) < 0.001);
        view.orthographic = false;
        view.set_manual_clipping(1.0, 5.0).unwrap();
        let edge = segment(
            &view,
            2,
            1,
            3,
            [Vec3::new(9.9, -0.1, 0.0), Vec3::new(2.0, 1.0, 0.0)],
        );
        assert!(edge.interval[0] > 0.0 && edge.interval[1] < 1.0);
        let (_, point, screen, _) = edge
            .closest(edge.screen[0].lerp(edge.screen[1], 0.5))
            .unwrap();
        assert!((1.0 - 0.001..=5.0 + 0.001).contains(&(view.eye().x - point.x)));
        assert!(view.project(point, rect()).unwrap().distance(screen) < 0.005);
        assert!(projected_segment(
            &view,
            rect(),
            [Vec3::new(11.0, -1.0, 0.0), Vec3::new(12.0, 1.0, 0.0)]
        )
        .is_none());
        let collapsed = segment(&camera(), 2, 1, 3, [Vec3::ZERO, Vec3::X]);
        assert!(collapsed.closest(rect().center()).is_none());
        assert!(projected_segment(&view, rect(), [Vec3::splat(f32::NAN), Vec3::ZERO]).is_none());
    }

    #[test]
    fn clipped_perspective_points_reproject_and_parameters_stay_on_full_canonical_edge() {
        let view = Camera {
            orthographic: false,
            ..camera()
        };
        let edge = segment(
            &view,
            2,
            3,
            9,
            [Vec3::new(-2.0, -100.0, -1.0), Vec3::new(5.0, 100.0, 1.0)],
        );
        assert!(edge.interval[0] > 0.0 && edge.interval[1] < 1.0);
        for fraction in [0.0, 0.1, 0.5, 0.9, 1.0] {
            let pointer = edge.screen[0].lerp(edge.screen[1], fraction);
            let (t, point, screen, _) = edge.closest(pointer).unwrap();
            assert!((0.0..=1.0).contains(&t));
            assert!(point.distance(edge.world[0].lerp(edge.world[1], t)) < 1.0e-4);
            assert!(view.project(point, rect()).unwrap().distance(screen) < 0.005);
        }
    }

    #[test]
    fn query_preserves_scaled_and_oblique_channel_units_and_reports_world_gap() {
        let axis = isolated(
            camera(),
            Constraint::Axis {
                channel: 0,
                direction: Vec3::Y * 2.0,
            },
            &[(
                2,
                1,
                3,
                [Vec3::new(3.0, 2.74, -1.0), Vec3::new(3.0, 2.74, 1.0)],
            )],
        );
        for _ in 0..5 {
            let (channels, feedback) = axis.query([1.37, 0.0, 0.0]);
            let channels = channels.unwrap();
            assert!((channels[0] - 1.37).abs() < 1.0e-5);
            let w = witness(feedback);
            assert!(w.target_world.distance(Vec3::new(3.0, 2.74, 0.0)) < 1.0e-5);
            assert!(w.constrained_world.distance(Vec3::new(0.0, 2.74, 0.0)) < 1.0e-5);
            assert!((w.world_gap - 3.0).abs() < 1.0e-5 && w.pixel_gap < 0.001);
            assert!(EdgeSnapFeedback::Snapped(w)
                .status()
                .contains("constrained gap 3.0000"));
        }
        let basis = Constraint::Plane {
            channels: [0, 2],
            directions: [Vec3::Y * 2.0, Vec3::Y + Vec3::Z * 3.0],
        };
        let point = basis.point(Vec3::ZERO, [1.1, 0.0, 0.4]);
        let plane = isolated(
            camera(),
            basis,
            &[(2, 1, 3, [point - Vec3::Z, point + Vec3::Z])],
        );
        let (channels, feedback) = plane.query([1.1, 0.0, 0.4]);
        let channels = channels.unwrap();
        assert!((channels[0] - 1.1).abs() < 1.0e-5 && (channels[2] - 0.4).abs() < 1.0e-5);
        assert!(witness(feedback).world_gap < 1.0e-5);
        assert!(axis.query([f32::INFINITY, 0.0, 0.0]).0.is_none());
    }

    #[test]
    fn query_rejects_perspective_constraint_gaps_and_ranks_by_distance_depth_and_ids() {
        let view = Camera {
            orthographic: false,
            ..camera()
        };
        let target = view.eye() + (Vec3::Y - view.eye()) * 0.2;
        let near = isolated(
            view,
            constraint(),
            &[(2, 1, 3, [target - Vec3::Z * 0.1, target + Vec3::Z * 0.1])],
        );
        assert!(near.query([0.0, 1.0, 0.0]).0.is_none());
        let world = [Vec3::new(1.0, 1.0, -1.0), Vec3::new(1.0, 1.0, 1.0)];
        let mut ranked = isolated(
            camera(),
            constraint(),
            &[
                (4, 1, 3, world),
                (3, 2, 4, world),
                (3, 1, 3, world),
                (1, 1, 3, world.map(|p| p - Vec3::X * 2.0)),
            ],
        );
        for _ in 0..4 {
            let w = witness(ranked.query([0.0, 1.0, 0.0]).1);
            assert_eq!(
                (w.object_id, w.edge),
                (
                    ObjectId(3),
                    EdgeRef::new(ComponentId(1), ComponentId(3)).unwrap()
                )
            );
            ranked.segments.rotate_left(1);
        }
        ranked.segments.push(segment(
            &camera(),
            99,
            1,
            3,
            [Vec3::new(-2.0, 1.02, -1.0), Vec3::new(-2.0, 1.02, 1.0)],
        ));
        assert_eq!(
            witness(ranked.query([0.0, 1.02, 0.0]).1).object_id,
            ObjectId(99)
        );
        assert!(ranked.query([0.0, -2.0, 0.0]).0.is_none());
    }

    #[test]
    fn capture_uses_animated_source_endpoints_without_evaluated_edges_or_scene_mutation() {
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
        let summary = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let undo = scene.undo_labels().map(str::to_owned).collect::<Vec<_>>();
        let session = capture(&scene, &camera(), SelectionMode::Object);
        assert!(session.unavailable.is_none(), "{:?}", session.unavailable);
        let object = scene.object(id).unwrap();
        let matrix = object.transform_at(5.0).unwrap().matrix();
        assert_eq!(session.segments.len(), 4);
        for edge in &session.segments {
            assert_eq!(edge.object, id);
            for (endpoint, world) in [edge.edge.from, edge.edge.to].into_iter().zip(edge.world) {
                let point = object
                    .mesh
                    .vertices
                    .iter()
                    .find(|v| v.id == endpoint)
                    .unwrap();
                assert_eq!(world, matrix.transform_point3(Vec3::from(point.position)));
            }
        }
        for y in [0.0, 1.0, 2.0, 3.0] {
            let _ = session.query([0.0, y, 0.0]);
        }
        assert_eq!(scene.summary().unwrap(), summary);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert_eq!(
            scene.undo_labels().collect::<Vec<_>>(),
            undo.iter().map(String::as_str).collect::<Vec<_>>()
        );
    }

    #[test]
    fn capture_excludes_every_moving_object_and_all_edges_touching_moving_components() {
        let mut scene = source();
        let other = plane(&mut scene, Vec3::new(3.0, 0.0, 0.0));
        scene
            .execute(Command::SelectObjects {
                object_ids: vec![ObjectId(1), other],
                operation: ezee_core::ObjectSelectionOperation::Replace,
                active_object: Some(ObjectId(1)),
            })
            .unwrap();
        assert!(capture(&scene, &Camera::default(), SelectionMode::Object)
            .segments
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
                        edges: vec![EdgeRef::new(ComponentId(5), ComponentId(6)).unwrap()],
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
            let session = capture(&scene, &Camera::default(), mode);
            assert!(session.unavailable.is_none());
            assert!(session.segments.iter().any(|s| s.object == ObjectId(1)));
            assert!(session
                .segments
                .iter()
                .filter(|s| s.object == ObjectId(1))
                .all(|s| !excluded.contains(&s.edge.from) && !excluded.contains(&s.edge.to)));
            if scene.selected_objects().contains(&other) {
                assert!(session.segments.iter().all(|s| s.object != other));
            }
        }
    }

    #[test]
    fn query_obeys_frozen_opaque_source_occlusion_and_hidden_state() {
        let mut scene = source();
        // The long Y segment crosses behind the selected cube at the raw pivot.
        let target = plane(&mut scene, Vec3::new(-3.0, 0.0, 0.0));
        scene
            .execute(Command::SelectObject { id: ObjectId(1) })
            .unwrap();
        let view = camera();
        let session = capture(&scene, &view, SelectionMode::Object);
        assert!(session.segments.iter().any(|s| s.object == target));
        assert!(session.query([0.0; 3]).0.is_none());
        scene
            .execute(Command::Hide {
                object_id: ObjectId(1),
                hidden: true,
            })
            .unwrap();
        let exposed = capture(&scene, &view, SelectionMode::Object);
        assert_eq!(witness(exposed.query([0.0; 3]).1).object_id, target);
        // Existing captures retain their original occlusion after later edits.
        assert!(session.query([0.0; 3]).0.is_none());
        scene
            .execute(Command::Hide {
                object_id: target,
                hidden: true,
            })
            .unwrap();
        assert!(capture(&scene, &view, SelectionMode::Object)
            .segments
            .is_empty());
    }

    #[test]
    fn source_and_query_budgets_fail_all_or_none_without_partial_candidates() {
        let mut scene = source();
        plane(&mut scene, Vec3::new(3.0, 0.0, 0.0));
        scene
            .execute(Command::SelectObject { id: ObjectId(1) })
            .unwrap();
        let view = camera();
        for limits in [
            [1, 100, 100, 100],
            [10, 1, 100, 100],
            [10, 100, 1, 100],
            [10, 100, 100, 1],
        ] {
            let session = EdgeSnapSession::capture_with_limits(
                &scene,
                VertexSnapInput {
                    camera: &view,
                    target_scene: &scene,
                },
                rect(),
                SelectionMode::Object,
                Vec3::ZERO,
                constraint(),
                12.0,
                limits,
            );
            assert!(session.segments.is_empty() && session.occlusion.is_none());
            assert!(
                matches!(session.query([0.0;3]),(None,EdgeSnapFeedback::Unavailable(reason)) if reason.contains("budget exceeded"))
            );
        }
        let world = [Vec3::new(0.0, 1.0, -1.0), Vec3::new(0.0, 1.0, 1.0)];
        let mut session = isolated(view, constraint(), &[(2, 1, 3, world)]);
        session.segments = vec![session.segments[0].clone(); MAX_QUERY_CANDIDATES + 1];
        assert!(
            matches!(session.query([0.0,1.0,0.0]),(None,EdgeSnapFeedback::Unavailable(reason)) if reason.contains("candidate budget"))
        );
    }

    #[test]
    fn capture_requires_matching_source_camera_clip_frame_and_viewport() {
        let scene = source();
        let view = camera();
        let session = capture(&scene, &view, SelectionMode::Object);
        assert!(session.matches(
            &scene,
            VertexSnapInput {
                camera: &view,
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
            let mut camera = view.clone();
            let mut area = rect();
            match cause {
                "project" => changed.project_id = uuid::Uuid::new_v4(),
                "revision" => changed.revision += 1,
                "frame" => changed.current_frame += 1.0,
                "target_frame" => target.current_frame += 1.0,
                "camera" => camera.yaw += 0.01,
                "projection" => camera.orthographic = false,
                "clip" => camera.set_manual_clipping(0.5, 10.0).unwrap(),
                "rect" => area.max.x -= 1.0,
                _ => unreachable!(),
            }
            assert!(
                !session.matches(
                    &changed,
                    VertexSnapInput {
                        camera: &camera,
                        target_scene: &target
                    },
                    area
                ),
                "{cause}"
            );
        }
        let stale = Scene::default();
        let session = EdgeSnapSession::capture(
            &scene,
            VertexSnapInput {
                camera: &view,
                target_scene: &stale,
            },
            rect(),
            SelectionMode::Object,
            Vec3::ZERO,
            constraint(),
            12.0,
        );
        assert!(matches!(
            session.query([0.0; 3]).1,
            EdgeSnapFeedback::Unavailable(_)
        ));
        for radius in [f32::NAN, 1.0, 65.0] {
            let session = EdgeSnapSession::capture(
                &scene,
                VertexSnapInput {
                    camera: &view,
                    target_scene: &scene,
                },
                rect(),
                SelectionMode::Object,
                Vec3::ZERO,
                constraint(),
                radius,
            );
            assert!(matches!(
                session.query([0.0; 3]).1,
                EdgeSnapFeedback::Unavailable(_)
            ));
        }
    }
}
