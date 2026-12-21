//! The viewport's command-producing pointer path, independent of GPU resources.
use crate::{
    edge_snap::{EdgeSnapFeedback, EdgeSnapSession},
    grid_snap::{GridSnapFeedback, GridSnapSession},
    keymap::{Action, MouseNavigationConfig},
    snapping::SnapSettings,
    surface_snap::{SurfaceSnapFeedback, SurfaceSnapSession},
    vertex_snap::{Constraint, VertexSnapFeedback, VertexSnapInput, VertexSnapSession},
    viewport::Camera,
};
use eframe::egui::{self, Key, PointerButton};
use ezee_core::{Command, EvaluationTarget, ObjectId, Scene, Transform};
use glam::Vec3;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionMode {
    Object,
    Vertex,
    Edge,
    Face,
}

#[derive(Clone, Copy)]
enum HandleKind {
    Axis,
    Plane {
        axes: [usize; 2],
        quad: [egui::Pos2; 4],
        basis: [egui::Vec2; 2],
        directions: [Vec3; 2],
    },
}

#[derive(Clone)]
pub struct Handle {
    /// Always a valid X/Y/Z index. For a plane this is its first channel;
    /// use plane_axes()/plane_quad() to distinguish the handle geometry.
    pub axis: usize,
    pub start: egui::Pos2,
    pub end: egui::Pos2,
    screen_axis: egui::Vec2,
    direction: Vec3,
    origin: Vec3,
    kind: HandleKind,
}

impl Handle {
    fn distance(&self, mouse: egui::Pos2) -> f32 {
        if let HandleKind::Plane { quad, .. } = &self.kind {
            return if point_in_polygon(mouse, quad) {
                0.0
            } else {
                f32::INFINITY
            };
        }
        if mouse.distance(self.start) <= 12.0 {
            return f32::INFINITY;
        }
        let segment = self.end - self.start;
        // Keep the center free from overlapping axes; use both shaft and tip.
        let t = ((mouse - self.start).dot(segment) / segment.length_sq().max(1.0)).clamp(0.25, 1.0);
        mouse.distance(self.start + segment * t)
    }

    pub fn plane_axes(&self) -> Option<[usize; 2]> {
        match self.kind {
            HandleKind::Plane { axes, .. } => Some(axes),
            HandleKind::Axis => None,
        }
    }

    pub fn plane_quad(&self) -> Option<[egui::Pos2; 4]> {
        match self.kind {
            HandleKind::Plane { quad, .. } => Some(quad),
            HandleKind::Axis => None,
        }
    }
}

/// Append only stable Move planes. Existing axis fields and axis-only builders
/// retain their behavior; wrapping an already expanded list is idempotent.
pub fn with_planar_handles(mut handles: Vec<Handle>, tool: Action) -> Vec<Handle> {
    handles.retain(|handle| handle.plane_axes().is_none());
    if tool != Action::Move {
        return handles;
    }
    let mut planes = Vec::new();
    for axes in [[0, 1], [0, 2], [1, 2]] {
        let Some(a) = handles.iter().find(|handle| handle.axis == axes[0]) else {
            continue;
        };
        let Some(b) = handles.iter().find(|handle| handle.axis == axes[1]) else {
            continue;
        };
        let basis = [a.screen_axis, b.screen_axis];
        if a.start.distance(b.start) > 0.01 || !stable_plane_basis(basis) {
            continue;
        }
        // Familiar inset quads have a fixed screen size, away from the central
        // picking area and the two shafts. Their basis still measures one unit
        // in each authored transform channel (including scaled Local axes).
        let u = (a.end - a.start).normalized();
        let v = (b.end - b.start).normalized();
        let quad = [
            a.start + u * 18.0 + v * 18.0,
            a.start + u * 40.0 + v * 18.0,
            a.start + u * 40.0 + v * 40.0,
            a.start + u * 18.0 + v * 40.0,
        ];
        let center = a.start + (u + v) * 29.0;
        if quad.iter().any(|point| {
            !point.x.is_finite() || !point.y.is_finite() || point.distance(a.start) < 14.0
        }) || a.distance(center) < 12.0
            || b.distance(center) < 12.0
        {
            continue;
        }
        planes.push(Handle {
            axis: axes[0],
            start: a.start,
            end: center,
            screen_axis: a.screen_axis,
            direction: a.direction,
            origin: a.origin,
            kind: HandleKind::Plane {
                axes,
                quad,
                basis,
                directions: [a.direction, b.direction],
            },
        });
    }
    handles.extend(planes);
    handles
}

fn stable_plane_basis([a, b]: [egui::Vec2; 2]) -> bool {
    let (ax, ay, bx, by) = (
        f64::from(a.x),
        f64::from(a.y),
        f64::from(b.x),
        f64::from(b.y),
    );
    let aa = ax * ax + ay * ay;
    let bb = bx * bx + by * by;
    let determinant = ax * by - ay * bx;
    let sum = aa + bb;
    let lambda_max = (sum
        + (sum * sum - 4.0 * determinant * determinant)
            .max(0.0)
            .sqrt())
        * 0.5;
    let lambda_min = determinant * determinant / lambda_max;
    aa.is_finite()
        && bb.is_finite()
        && lambda_min.is_finite()
        && aa >= 1.0
        && bb >= 1.0
        && determinant.abs() >= (aa * bb).sqrt() * 0.2
        && lambda_min >= 0.25
        && lambda_min / lambda_max >= 0.0064
}

fn plane_delta(basis: [egui::Vec2; 2], delta: egui::Vec2) -> Option<[f32; 2]> {
    if !stable_plane_basis(basis) {
        return None;
    }
    let [a, b] = basis;
    let determinant = f64::from(a.x) * f64::from(b.y) - f64::from(a.y) * f64::from(b.x);
    let u =
        (f64::from(delta.x) * f64::from(b.y) - f64::from(delta.y) * f64::from(b.x)) / determinant;
    let v =
        (f64::from(a.x) * f64::from(delta.y) - f64::from(a.y) * f64::from(delta.x)) / determinant;
    let result = [u as f32, v as f32];
    result
        .iter()
        .all(|value| value.is_finite())
        .then_some(result)
}

/// Paint planes behind shafts with the same geometry and priority as picking.
pub fn paint_handles(painter: &egui::Painter, handles: &[Handle], pointer: Option<egui::Pos2>) {
    let hovered = pointer.and_then(|point| handle_at(handles, point));
    let colors = [
        egui::Color32::from_rgb(242, 102, 102),
        egui::Color32::from_rgb(100, 216, 143),
        egui::Color32::from_rgb(108, 156, 247),
    ];
    for handle in handles
        .iter()
        .filter(|handle| handle.plane_axes().is_some())
    {
        let axes = handle.plane_axes().unwrap();
        let quad = handle.plane_quad().unwrap();
        let color = colors[3 - axes[0] - axes[1]];
        let hot = hovered.is_some_and(|hit| std::ptr::eq(hit, handle));
        painter.add(egui::Shape::convex_polygon(
            quad.to_vec(),
            color.gamma_multiply(if hot { 0.6 } else { 0.25 }),
            egui::Stroke::new(if hot { 2.0 } else { 1.25 }, color),
        ));
        painter.text(
            handle.end,
            egui::Align2::CENTER_CENTER,
            format!("{}{}", ["X", "Y", "Z"][axes[0]], ["X", "Y", "Z"][axes[1]]),
            egui::FontId::monospace(9.0),
            color,
        );
    }
    for handle in handles
        .iter()
        .filter(|handle| handle.plane_axes().is_none())
    {
        let hot = hovered.is_some_and(|hit| std::ptr::eq(hit, handle));
        let color = colors[handle.axis];
        painter.line_segment(
            [handle.start, handle.end],
            egui::Stroke::new(if hot { 3.5 } else { 2.5 }, color),
        );
        painter.circle_filled(handle.end, 6.0, color);
        painter.text(
            handle.end + egui::vec2(10.0, 0.0),
            egui::Align2::LEFT_CENTER,
            ["X", "Y", "Z"][handle.axis],
            egui::FontId::monospace(12.0),
            color,
        );
    }
}

pub fn handles(
    scene: &Scene,
    camera: &Camera,
    rect: egui::Rect,
    mode: SelectionMode,
    tool: Action,
    preview: Option<&Transform>,
) -> Vec<Handle> {
    if mode != SelectionMode::Object
        || !matches!(tool, Action::Move | Action::Rotate | Action::Scale)
    {
        return Vec::new();
    }
    let Some(object) = scene
        .selection()
        .active_object
        .and_then(|id| scene.object(id).ok())
        .filter(|object| !object.hidden)
    else {
        return Vec::new();
    };
    let origin = Vec3::from(preview.unwrap_or(&object.transform).translation);
    handles_at(camera, rect, origin, [Vec3::X, Vec3::Y, Vec3::Z])
}

pub fn handles_at(camera: &Camera, rect: egui::Rect, origin: Vec3, axes: [Vec3; 3]) -> Vec<Handle> {
    axes.into_iter()
        .enumerate()
        .filter_map(|(axis, direction)| {
            let start = camera.project(origin, rect)?;
            let end = camera.project(
                origin + direction.normalize_or_zero() * camera.distance * 0.13,
                rect,
            )?;
            let screen_axis = camera.project(origin + direction, rect)? - start;
            (screen_axis.length_sq() >= 1.0 && start.distance(end) >= 24.0).then_some(Handle {
                axis,
                start,
                end,
                screen_axis,
                direction,
                origin,
                kind: HandleKind::Axis,
            })
        })
        .collect()
}

pub struct TransformDrag {
    project: uuid::Uuid,
    revision: u64,
    object: ObjectId,
    axis: usize,
    plane: Option<([usize; 2], [egui::Vec2; 2])>,
    directions: Vec<Vec3>,
    start: Transform,
    initial_preview: Option<Transform>,
    mouse: egui::Pos2,
    screen_axis: egui::Vec2,
    tool: Action,
    mode: SelectionMode,
    snap: SnapSettings,
    selection: ezee_core::Selection,
    selected_objects: Vec<ObjectId>,
    frame: f32,
    vertex_snap: Option<VertexSnapSession>,
    vertex_feedback: Option<VertexSnapFeedback>,
    edge_snap: Option<EdgeSnapSession>,
    edge_feedback: Option<EdgeSnapFeedback>,
    surface_snap: Option<SurfaceSnapSession>,
    surface_feedback: Option<SurfaceSnapFeedback>,
    grid_snap: Option<GridSnapSession>,
    grid_feedback: Option<GridSnapFeedback>,
}

impl TransformDrag {
    pub fn vertex_snap_feedback(&self) -> Option<&VertexSnapFeedback> {
        self.vertex_feedback.as_ref()
    }

    pub fn grid_snap_feedback(&self) -> Option<&GridSnapFeedback> {
        self.grid_feedback.as_ref()
    }

    pub fn edge_snap_feedback(&self) -> Option<&EdgeSnapFeedback> {
        self.edge_feedback.as_ref()
    }

    pub fn surface_snap_feedback(&self) -> Option<&SurfaceSnapFeedback> {
        self.surface_feedback.as_ref()
    }

    fn evaluate(&mut self, mouse: egui::Pos2) -> Option<Transform> {
        let mut value = self.start.clone();
        let delta = mouse - self.mouse;
        let units = delta.dot(self.screen_axis) / self.screen_axis.length_sq().max(1.0);
        match self.tool {
            Action::Move => {
                let mut raw = [0.0; 3];
                if let Some((axes, basis)) = self.plane {
                    let deltas = plane_delta(basis, delta)?;
                    for (axis, delta) in axes.into_iter().zip(deltas) {
                        raw[axis] = delta;
                        value.translation[axis] += self.snap.move_delta(delta);
                    }
                } else {
                    raw[self.axis] = units;
                    value.translation[self.axis] += self.snap.move_delta(units);
                }
                self.grid_feedback = None;
                self.edge_feedback = None;
                self.surface_feedback = None;
                let mut vertex_acquired = false;
                if let Some(session) = &self.vertex_snap {
                    let (channels, feedback) = session.query(raw);
                    self.vertex_feedback = Some(feedback);
                    if let Some(channels) = channels {
                        vertex_acquired = true;
                        for axis in session.channels() {
                            value.translation[axis] = self.start.translation[axis] + channels[axis];
                        }
                    }
                }
                if !vertex_acquired {
                    if let Some(session) = &self.edge_snap {
                        let (channels, feedback) = session.query(raw);
                        self.edge_feedback = Some(feedback);
                        if let Some(channels) = channels {
                            vertex_acquired = true;
                            for axis in session.channels() {
                                value.translation[axis] =
                                    self.start.translation[axis] + channels[axis];
                            }
                        }
                    }
                }
                if !vertex_acquired {
                    if let Some(session) = &self.surface_snap {
                        let (channels, feedback) = session.query(raw);
                        self.surface_feedback = Some(feedback);
                        if let Some(channels) = channels {
                            vertex_acquired = true;
                            for axis in session.channels() {
                                value.translation[axis] =
                                    self.start.translation[axis] + channels[axis];
                            }
                        }
                    }
                }
                if !vertex_acquired {
                    if let Some(session) = &self.grid_snap {
                        let (channels, feedback) = session.query(raw, self.start.translation);
                        self.grid_feedback = Some(feedback);
                        if let Some(channels) = channels {
                            for axis in self
                                .plane
                                .map_or_else(|| vec![self.axis], |(axes, _)| axes.to_vec())
                            {
                                value.translation[axis] =
                                    self.start.translation[axis] + channels[axis];
                            }
                        }
                    }
                }
            }
            Action::Rotate => {
                value.rotation_degrees[self.axis] +=
                    self.snap.rotation_delta((delta.x - delta.y) * 0.5);
            }
            Action::Scale => {
                value.scale[self.axis] *= (1.0 + self.snap.scale_delta(units)).max(0.01);
            }
            _ => {}
        }
        value
            .translation
            .iter()
            .chain(&value.rotation_degrees)
            .chain(&value.scale)
            .all(|value| value.is_finite())
            .then_some(value)
    }
}

pub enum DragUpdate {
    None,
    Preview(Transform),
    Commit(ObjectId, Transform),
    Cancel(Option<Transform>),
}

pub struct TransformPreview<'a> {
    pub displayed: Option<&'a Transform>,
    pub pending: Option<&'a Transform>,
    /// Captured when the drag begins so changing settings cannot move its origin.
    pub snap: SnapSettings,
    pub vertex_snap: Option<VertexSnapInput<'a>>,
}

pub fn transform_drag(
    response: &egui::Response,
    scene: &Scene,
    tool: Action,
    mode: SelectionMode,
    handles: &[Handle],
    preview: TransformPreview<'_>,
    drag: &mut Option<TransformDrag>,
) -> DragUpdate {
    let (focused, escape, modifiers, press, mouse) = response.ctx.input(|input| {
        (
            input.focused,
            input.key_pressed(Key::Escape),
            input.modifiers,
            input.pointer.press_origin(),
            input.pointer.latest_pos(),
        )
    });
    if drag.as_ref().is_some_and(|drag| {
        !focused
            || escape
            || tool != drag.tool
            || scene.project_id != drag.project
            || scene.revision != drag.revision
            || scene.selection().active_object != Some(drag.object)
            || mode != drag.mode
            || scene.selection() != &drag.selection
            || scene.selected_objects() != drag.selected_objects.as_slice()
            || scene.current_frame != drag.frame
            || mouse.is_none()
            || drag.vertex_snap.as_ref().is_some_and(|session| {
                preview
                    .vertex_snap
                    .is_none_or(|input| !session.matches(scene, input, response.rect))
            })
            || drag.grid_snap.as_ref().is_some_and(|session| {
                preview
                    .vertex_snap
                    .is_none_or(|input| !session.matches(input.camera, response.rect))
            })
            || drag.edge_snap.as_ref().is_some_and(|session| {
                preview
                    .vertex_snap
                    .is_none_or(|input| !session.matches(scene, input, response.rect))
            })
            || drag.surface_snap.as_ref().is_some_and(|session| {
                preview
                    .vertex_snap
                    .is_none_or(|input| !session.matches(scene, input, response.rect))
            })
            || !handles.iter().any(|handle| match &handle.kind {
                HandleKind::Axis => {
                    drag.plane.is_none()
                        && handle.axis == drag.axis
                        && drag.directions.as_slice() == [handle.direction].as_slice()
                }
                HandleKind::Plane {
                    axes, directions, ..
                } => {
                    drag.plane.is_some_and(|(old, _)| old == *axes)
                        && drag.directions.as_slice() == directions.as_slice()
                }
            })
    }) {
        let old = drag.take().unwrap();
        let fresh = scene.project_id == old.project
            && scene.revision == old.revision
            && scene.selection().active_object == Some(old.object);
        let fresh = fresh
            && scene.selection() == &old.selection
            && scene.selected_objects() == old.selected_objects.as_slice()
            && scene.current_frame == old.frame;
        return DragUpdate::Cancel(if fresh { old.initial_preview } else { None });
    }
    if !focused || escape {
        return DragUpdate::None;
    }
    if response.drag_started_by(PointerButton::Primary) && !modifiers.alt {
        if let (Some(mouse), Some(object)) = (press, scene.selection().active_object) {
            if let Some(handle) = handle_at(handles, mouse)
                .filter(|handle| tool == Action::Move || handle.plane_axes().is_none())
            {
                let (plane, directions) = match &handle.kind {
                    HandleKind::Axis => (None, vec![handle.direction]),
                    HandleKind::Plane {
                        axes,
                        basis,
                        directions,
                        ..
                    } => (Some((*axes, *basis)), directions.to_vec()),
                };
                let constraint = match &handle.kind {
                    HandleKind::Axis => Constraint::Axis {
                        channel: handle.axis,
                        direction: handle.direction,
                    },
                    HandleKind::Plane {
                        axes, directions, ..
                    } => Constraint::Plane {
                        channels: *axes,
                        directions: *directions,
                    },
                };
                let grid_snap = if tool == Action::Move && preview.snap.grid_enabled {
                    preview.vertex_snap.map(|input| {
                        GridSnapSession::capture(
                            input.camera,
                            response.rect,
                            handle.origin,
                            constraint,
                            preview.snap.normalized().grid_step,
                        )
                    })
                } else {
                    None
                };
                let vertex_snap = if tool == Action::Move && preview.snap.vertex_enabled {
                    preview.vertex_snap.map(|input| {
                        VertexSnapSession::capture(
                            scene,
                            input,
                            response.rect,
                            mode,
                            handle.origin,
                            constraint,
                            preview.snap.normalized().vertex_radius,
                        )
                    })
                } else {
                    None
                };
                let edge_snap = if tool == Action::Move && preview.snap.edge_enabled {
                    preview.vertex_snap.map(|input| {
                        EdgeSnapSession::capture(
                            scene,
                            input,
                            response.rect,
                            mode,
                            handle.origin,
                            constraint,
                            preview.snap.normalized().edge_radius,
                        )
                    })
                } else {
                    None
                };
                let surface_snap = if tool == Action::Move && preview.snap.surface_enabled {
                    preview.vertex_snap.map(|input| {
                        SurfaceSnapSession::capture(
                            scene,
                            input,
                            response.rect,
                            mode,
                            handle.origin,
                            constraint,
                            preview.snap.normalized().surface_radius,
                        )
                    })
                } else {
                    None
                };
                *drag = Some(TransformDrag {
                    project: scene.project_id,
                    revision: scene.revision,
                    object,
                    axis: handle.axis,
                    plane,
                    directions,
                    start: preview.displayed.cloned().unwrap_or_else(|| {
                        if mode == SelectionMode::Object {
                            scene.object(object).unwrap().transform.clone()
                        } else {
                            Transform::default()
                        }
                    }),
                    initial_preview: preview.pending.cloned(),
                    mouse,
                    screen_axis: handle.screen_axis,
                    tool,
                    mode,
                    snap: preview.snap.normalized(),
                    selection: scene.selection().clone(),
                    selected_objects: scene.selected_objects().to_vec(),
                    frame: scene.current_frame,
                    vertex_snap,
                    vertex_feedback: None,
                    edge_snap,
                    edge_feedback: None,
                    surface_snap,
                    surface_feedback: None,
                    grid_snap,
                    grid_feedback: None,
                });
            }
        }
    }
    let Some(current) = drag.as_mut() else {
        return DragUpdate::None;
    };
    let Some(value) = current.evaluate(mouse.unwrap_or(current.mouse)) else {
        return DragUpdate::Cancel(drag.take().unwrap().initial_preview);
    };
    if response.drag_stopped_by(PointerButton::Primary) {
        let current = drag.take().unwrap();
        if value == current.start {
            DragUpdate::Cancel(current.initial_preview)
        } else {
            DragUpdate::Commit(current.object, value)
        }
    } else {
        DragUpdate::Preview(value)
    }
}

pub(crate) fn handle_at(handles: &[Handle], mouse: egui::Pos2) -> Option<&Handle> {
    handles
        .iter()
        .filter(|handle| handle.plane_axes().is_none())
        .filter(|handle| handle.distance(mouse) <= 10.0)
        .min_by(|a, b| a.distance(mouse).total_cmp(&b.distance(mouse)))
        .or_else(|| {
            handles
                .iter()
                .find(|handle| handle.plane_axes().is_some() && handle.distance(mouse) == 0.0)
        })
}

/// Find an interior point that belongs to this plane after axis/plane priority.
/// Shared by the synthetic native smoke and pointer tests.
fn planar_grab_point(handles: &[Handle], handle: &Handle) -> Option<egui::Pos2> {
    let quad = handle.plane_quad()?;
    for u in [0.5, 0.25, 0.75, 0.1, 0.9] {
        for v in [0.5, 0.25, 0.75, 0.1, 0.9] {
            let point = quad[0] + (quad[1] - quad[0]) * u + (quad[3] - quad[0]) * v;
            if handle_at(handles, point).is_some_and(|hit| std::ptr::eq(hit, handle)) {
                return Some(point);
            }
        }
    }
    None
}

pub fn select(
    response: &egui::Response,
    scene: &Scene,
    camera: &Camera,
    mode: SelectionMode,
    handles: &[Handle],
    preview: Option<&Transform>,
) -> Option<Command> {
    if !response.ctx.input(|input| input.focused) {
        return None;
    }
    let modifiers = response.ctx.input(|input| input.modifiers);
    if !response.clicked_by(PointerButton::Primary) || modifiers.alt {
        return None;
    }
    let pos = response.interact_pointer_pos()?;
    if handle_at(handles, pos).is_some() {
        return None;
    }
    let selection = scene.selection();
    let preview = selection.active_object.zip(preview);
    let extend = |id| modifiers.shift && selection.active_object == Some(id);
    let command = match mode {
        SelectionMode::Vertex => {
            camera
                .pick_vertex(scene, response.rect, pos, preview)
                .map(|(id, vertex)| Command::SelectVertices {
                    object_id: id,
                    vertex_ids: toggle(&selection.vertices, vertex, extend(id)),
                })
        }
        SelectionMode::Edge => {
            camera
                .pick_edge(scene, response.rect, pos, preview)
                .map(|(id, edge)| Command::SelectEdges {
                    object_id: id,
                    edges: toggle(&selection.edges, edge, extend(id)),
                })
        }
        SelectionMode::Face => {
            camera
                .pick_face(scene, response.rect, pos, preview)
                .map(|(id, face)| Command::SelectFaces {
                    object_id: id,
                    face_ids: toggle(&selection.faces, face, extend(id)),
                })
        }
        SelectionMode::Object => camera
            .pick(scene, response.rect, pos, preview)
            .map(|(id, _)| {
                if modifiers.ctrl {
                    Command::SelectObjects {
                        object_ids: vec![id],
                        operation: ezee_core::ObjectSelectionOperation::Subtract,
                        active_object: None,
                    }
                } else if modifiers.shift {
                    let operation = if scene.selected_objects().contains(&id) {
                        ezee_core::ObjectSelectionOperation::Subtract
                    } else {
                        ezee_core::ObjectSelectionOperation::Add
                    };
                    Command::SelectObjects {
                        object_ids: vec![id],
                        operation,
                        active_object: (operation == ezee_core::ObjectSelectionOperation::Add)
                            .then_some(id),
                    }
                } else {
                    Command::SelectObjects {
                        object_ids: vec![id],
                        operation: ezee_core::ObjectSelectionOperation::Replace,
                        active_object: Some(id),
                    }
                }
            }),
    };
    command.or_else(|| (!modifiers.shift && !modifiers.ctrl).then_some(Command::ClearSelection))
}

fn toggle<T: Copy + PartialEq>(current: &[T], hit: T, extend: bool) -> Vec<T> {
    if !extend {
        return vec![hit];
    }
    let mut selected = current.to_vec();
    if let Some(index) = selected.iter().position(|value| *value == hit) {
        selected.remove(index);
    } else {
        selected.push(hit);
    }
    selected
}

#[derive(Clone, Debug)]
pub struct SelectionDrag {
    pub project: uuid::Uuid,
    pub revision: u64,
    pub mode: SelectionMode,
    pub start: egui::Pos2,
    pub current: egui::Pos2,
    pub combine: SelectionCombine,
    view: [f32; 16],
    viewport: egui::Rect,
    preview: Option<Transform>,
    through: bool,
    crossing: bool,
}

/// State for an in-progress freeform lasso. It deliberately mirrors the box
/// gesture's guards so a lasso can never commit against a stale viewport,
/// document revision, or source preview.
#[derive(Clone, Debug)]
pub struct LassoSelectionDrag {
    pub project: uuid::Uuid,
    pub revision: u64,
    pub mode: SelectionMode,
    pub points: Vec<egui::Pos2>,
    view: [f32; 16],
    viewport: egui::Rect,
    preview: Option<Transform>,
    through: bool,
    combine: SelectionCombine,
}

/// State for an in-progress circular component selection. The circle is
/// centered at the press point and grows with the pointer distance, matching
/// the familiar brush-style selection gesture while retaining the same stale
/// viewport/document guards as box and lasso selection.
#[derive(Clone, Debug)]
pub struct CircleSelectionDrag {
    pub project: uuid::Uuid,
    pub revision: u64,
    pub mode: SelectionMode,
    pub center: egui::Pos2,
    pub current: egui::Pos2,
    view: [f32; 16],
    viewport: egui::Rect,
    preview: Option<Transform>,
    through: bool,
    combine: SelectionCombine,
}

/// State for an in-progress paint selection stroke. The stroke samples
/// pointer positions while the button is held and commits one selection
/// command on release, so a long brush gesture remains a single undo step.
#[derive(Clone, Debug)]
pub struct PaintSelectionDrag {
    pub project: uuid::Uuid,
    pub revision: u64,
    pub mode: SelectionMode,
    pub points: Vec<egui::Pos2>,
    pub radius: f32,
    view: [f32; 16],
    viewport: egui::Rect,
    preview: Option<Transform>,
    through: bool,
    combine: SelectionCombine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionCombine {
    Replace,
    Add,
    Subtract,
}

#[derive(Default)]
pub struct BoxSelection {
    pub drag: Option<SelectionDrag>,
    pub lasso_drag: Option<LassoSelectionDrag>,
    pub circle_drag: Option<CircleSelectionDrag>,
    pub paint_drag: Option<PaintSelectionDrag>,
    pub through: bool,
    /// Crossing rectangles include touched edges and overlapping faces.
    /// This session-local preference does not change click/lasso/brush input.
    pub crossing: bool,
}

impl BoxSelection {
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
            || self.lasso_drag.is_some()
            || self.circle_drag.is_some()
            || self.paint_drag.is_some()
    }

    pub fn cancel(&mut self) {
        self.drag = None;
        self.lasso_drag = None;
        self.circle_drag = None;
        self.paint_drag = None;
    }
}

#[derive(Debug)]
pub enum SelectionUpdate {
    None,
    Preview(egui::Rect),
    PreviewLasso(Vec<egui::Pos2>),
    PreviewCircle {
        center: egui::Pos2,
        radius: f32,
    },
    PreviewPaint {
        points: Vec<egui::Pos2>,
        radius: f32,
    },
    InvalidLasso(&'static str),
    Commit(Option<Command>),
    Cancel,
}

/// Primary-button drags in the Select tool become deterministic window or
/// crossing selections, according to the session-local preference. A short
/// drag is left to `select` so clicking keeps its toggle semantics; Shift adds
/// to the current selection and Escape/focus loss cancels.
pub fn selection_box(
    response: &egui::Response,
    scene: &Scene,
    camera: &Camera,
    mode: SelectionMode,
    handles: &[Handle],
    preview: Option<&Transform>,
    state: &mut BoxSelection,
) -> SelectionUpdate {
    let (focused, escape, modifiers, press, mouse) = response.ctx.input(|input| {
        (
            input.focused,
            input.key_pressed(Key::Escape),
            input.modifiers,
            input.pointer.press_origin(),
            input.pointer.latest_pos(),
        )
    });
    if state.drag.as_ref().is_some_and(|current| {
        !focused
            || escape
            || current.project != scene.project_id
            || current.revision != scene.revision
            || current.mode != mode
            || current.view != camera.matrix(response.rect.aspect_ratio()).to_cols_array()
            || current.viewport != response.rect
            || current.preview.as_ref() != preview
            || current.through != state.through
            || current.crossing != state.crossing
    }) {
        state.drag.take();
        return SelectionUpdate::Cancel;
    }
    if let Some(current) = state.drag.as_mut() {
        if let Some(mouse) = mouse {
            current.current = mouse;
        }
        let area = egui::Rect::from_two_pos(current.start, current.current);
        if response.drag_stopped_by(PointerButton::Primary) {
            let current = state.drag.take().expect("selection drag exists");
            if area.width() < 4.0 || area.height() < 4.0 {
                return SelectionUpdate::None;
            }
            let command = if current.crossing && mode != SelectionMode::Object {
                crossing_selection_command
            } else {
                box_selection_command
            };
            return SelectionUpdate::Commit(command(
                scene,
                camera,
                response.rect,
                area,
                mode,
                preview,
                (current.combine, state.through),
            ));
        }
        return SelectionUpdate::Preview(area);
    }
    if !focused
        || escape
        || state.lasso_drag.is_some()
        || state.circle_drag.is_some()
        || state.paint_drag.is_some()
        || (mode != SelectionMode::Object && scene.selection().active_object.is_none())
        || !response.drag_started_by(PointerButton::Primary)
        || modifiers.alt
    {
        return SelectionUpdate::None;
    }
    let Some(start) = press else {
        return SelectionUpdate::None;
    };
    if handle_at(handles, start).is_some() {
        return SelectionUpdate::None;
    }
    state.drag = Some(SelectionDrag {
        project: scene.project_id,
        revision: scene.revision,
        mode,
        start,
        current: mouse.unwrap_or(start),
        combine: if modifiers.ctrl {
            SelectionCombine::Subtract
        } else if modifiers.shift {
            SelectionCombine::Add
        } else {
            SelectionCombine::Replace
        },
        view: camera.matrix(response.rect.aspect_ratio()).to_cols_array(),
        viewport: response.rect,
        preview: preview.cloned(),
        through: state.through,
        crossing: state.crossing,
    });
    SelectionUpdate::Preview(egui::Rect::from_two_pos(start, mouse.unwrap_or(start)))
}

pub(crate) fn box_selection_command(
    scene: &Scene,
    camera: &Camera,
    viewport: egui::Rect,
    area: egui::Rect,
    mode: SelectionMode,
    preview: Option<&Transform>,
    options: (SelectionCombine, bool),
) -> Option<Command> {
    if mode == SelectionMode::Object {
        return object_box_selection_command(scene, camera, viewport, area, preview, options.0);
    }
    region_selection_command(
        scene,
        camera,
        viewport,
        SelectionRegion::Box(area),
        mode,
        preview,
        options,
    )
}

/// Select source components touched by the projected rectangle. Vertex hits
/// match window selection, edge hits include segment crossings, and face hits
/// include any polygon overlap, even when the rectangle is wholly inside a
/// face. Object mode retains its separate single-active-object box contract.
pub(crate) fn crossing_selection_command(
    scene: &Scene,
    camera: &Camera,
    viewport: egui::Rect,
    area: egui::Rect,
    mode: SelectionMode,
    preview: Option<&Transform>,
    options: (SelectionCombine, bool),
) -> Option<Command> {
    if mode == SelectionMode::Object
        || !area.is_finite()
        || area.width() <= 0.0
        || area.height() <= 0.0
    {
        return None;
    }
    region_selection_command(
        scene,
        camera,
        viewport,
        SelectionRegion::CrossingBox(area),
        mode,
        preview,
        options,
    )
}

/// Resolve an object-mode rectangle to all enclosed visible objects. The
/// frontmost candidate becomes active while stable IDs determine persisted
/// selection order. A replace drag over empty space clears selection;
/// additive/subtractive empty drags are no-ops.
fn object_box_selection_command(
    scene: &Scene,
    camera: &Camera,
    viewport: egui::Rect,
    area: egui::Rect,
    preview: Option<&Transform>,
    combine: SelectionCombine,
) -> Option<Command> {
    let mut candidates: Vec<(f32, ObjectId)> = Vec::new();
    for object in scene.objects().values().filter(|object| !object.hidden) {
        let matrix = crate::viewport::object_matrix(
            object,
            scene.current_frame,
            scene.selection().active_object.zip(preview),
        )
        .ok()?;
        let evaluated = scene
            .evaluate_object_at(object.id, EvaluationTarget::Viewport, scene.current_frame)
            .ok()?;
        let mut bounds = egui::Rect::NOTHING;
        let mut nearest_depth = f32::INFINITY;
        for vertex in &evaluated.vertices {
            let world = matrix.transform_point3(Vec3::from(vertex.position));
            let Some(point) = camera.project(world, viewport) else {
                continue;
            };
            bounds = if bounds == egui::Rect::NOTHING {
                egui::Rect::from_min_max(point, point)
            } else {
                bounds.union(egui::Rect::from_min_max(point, point))
            };
            nearest_depth = nearest_depth.min(world.distance(camera.eye()));
        }
        if bounds == egui::Rect::NOTHING || !area.contains(bounds.center()) {
            continue;
        }
        candidates.push((nearest_depth, object.id));
    }
    candidates.sort_by(|(left_depth, left_id), (right_depth, right_id)| {
        left_depth
            .total_cmp(right_depth)
            .then_with(|| left_id.cmp(right_id))
    });
    let ids = candidates.iter().map(|(_, id)| *id).collect::<Vec<_>>();
    if ids.is_empty() {
        return match combine {
            SelectionCombine::Replace if !scene.selected_objects().is_empty() => {
                Some(Command::ClearSelection)
            }
            _ => None,
        };
    }
    let operation = match combine {
        SelectionCombine::Replace => ezee_core::ObjectSelectionOperation::Replace,
        SelectionCombine::Add => ezee_core::ObjectSelectionOperation::Add,
        SelectionCombine::Subtract => ezee_core::ObjectSelectionOperation::Subtract,
    };
    Some(Command::SelectObjects {
        object_ids: ids,
        operation,
        active_object: candidates.first().map(|(_, id)| *id),
    })
}

enum SelectionRegion<'a> {
    Box(egui::Rect),
    CrossingBox(egui::Rect),
    Lasso(&'a [egui::Pos2]),
    Circle {
        center: egui::Pos2,
        radius: f32,
    },
    Paint {
        points: &'a [egui::Pos2],
        radius: f32,
    },
}

impl SelectionRegion<'_> {
    fn contains(&self, point: egui::Pos2) -> bool {
        match self {
            Self::Box(area) | Self::CrossingBox(area) => area.contains(point),
            Self::Lasso(polygon) => point_in_polygon(point, polygon),
            Self::Circle { center, radius } => center.distance(point) <= *radius,
            Self::Paint { points, radius } => {
                points
                    .iter()
                    .any(|center| center.distance(point) <= *radius)
                    || points
                        .windows(2)
                        .any(|pair| distance_to_segment(point, pair[0], pair[1]) <= *radius)
            }
        }
    }

    fn contains_segment(&self, a: egui::Pos2, b: egui::Pos2) -> bool {
        match self {
            Self::Box(area) => area.contains(a) && area.contains(b),
            Self::CrossingBox(area) => segment_intersects_rect(a, b, *area),
            Self::Lasso(polygon) => segment_in_polygon(a, b, polygon),
            Self::Circle { center, radius } => distance_to_segment(*center, a, b) <= *radius,
            Self::Paint { points, radius } => {
                points
                    .iter()
                    .any(|center| distance_to_segment(*center, a, b) <= *radius)
                    || points.windows(2).any(|pair| {
                        segments_intersect(a, b, pair[0], pair[1])
                            || distance_to_segment(a, pair[0], pair[1]) <= *radius
                            || distance_to_segment(b, pair[0], pair[1]) <= *radius
                    })
            }
        }
    }
}

/// Slab intersection in f64 keeps an inclusive screen-space boundary without
/// depending on polygon winding or an arbitrary segment orientation.
fn segment_intersects_rect(a: egui::Pos2, b: egui::Pos2, area: egui::Rect) -> bool {
    if !a.is_finite() || !b.is_finite() || !area.is_finite() || !area.is_positive() {
        return false;
    }
    let mut entry = 0.0_f64;
    let mut exit = 1.0_f64;
    for (origin, end, minimum, maximum) in [
        (a.x as f64, b.x as f64, area.min.x as f64, area.max.x as f64),
        (a.y as f64, b.y as f64, area.min.y as f64, area.max.y as f64),
    ] {
        let delta = end - origin;
        if delta == 0.0 {
            if origin < minimum || origin > maximum {
                return false;
            }
        } else {
            let first = (minimum - origin) / delta;
            let last = (maximum - origin) / delta;
            entry = entry.max(first.min(last));
            exit = exit.min(first.max(last));
            if entry > exit {
                return false;
            }
        }
    }
    true
}

fn polygon_intersects_rect(polygon: &[egui::Pos2], area: egui::Rect) -> bool {
    polygon.len() >= 3
        && (polygon
            .iter()
            .zip(polygon.iter().cycle().skip(1))
            .take(polygon.len())
            .any(|(a, b)| segment_intersects_rect(*a, *b, area))
            || [
                area.left_top(),
                area.right_top(),
                area.right_bottom(),
                area.left_bottom(),
            ]
            .into_iter()
            .any(|point| point_in_polygon(point, polygon)))
}

fn distance_to_segment(point: egui::Pos2, a: egui::Pos2, b: egui::Pos2) -> f32 {
    let segment = b - a;
    let length_sq = segment.length_sq();
    if length_sq <= 1.0e-12 {
        return point.distance(a);
    }
    let t = ((point - a).dot(segment) / length_sq).clamp(0.0, 1.0);
    point.distance(a + segment * t)
}

fn region_selection_command(
    scene: &Scene,
    camera: &Camera,
    viewport: egui::Rect,
    area: SelectionRegion<'_>,
    mode: SelectionMode,
    preview: Option<&Transform>,
    options: (SelectionCombine, bool),
) -> Option<Command> {
    if mode == SelectionMode::Object {
        return None;
    }
    match &area {
        SelectionRegion::Circle { center, radius }
            if !center.is_finite() || !radius.is_finite() || *radius < 4.0 =>
        {
            return None
        }
        SelectionRegion::Paint { points, radius }
            if points.is_empty()
                || points.iter().any(|p| !p.is_finite())
                || !radius.is_finite()
                || *radius <= 0.0 =>
        {
            return None
        }
        _ => {}
    }
    let (combine, through) = options;
    let active = scene.selection().active_object?;
    let object = scene.object(active).ok().filter(|object| !object.hidden)?;
    let occlusion = (!through).then(|| camera.source_occlusion(scene, Some(active).zip(preview)));
    let mut vertex_hits = Vec::new();
    let mut edge_hits = Vec::new();
    let mut face_hits = Vec::new();
    let matrix =
        crate::viewport::object_matrix(object, scene.current_frame, Some(active).zip(preview))
            .ok()?;
    let positions: std::collections::BTreeMap<_, _> = object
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
    let world = |id: ezee_core::ComponentId| -> Option<Vec3> { positions.get(&id).copied() };
    let position =
        |id: ezee_core::ComponentId| -> Option<egui::Pos2> { camera.project(world(id)?, viewport) };
    let visible = |point| {
        occlusion
            .as_ref()
            .is_none_or(|bvh| camera.point_visible(point, viewport, bvh))
    };
    match mode {
        SelectionMode::Object => unreachable!(),
        SelectionMode::Vertex => {
            for vertex in &object.mesh.vertices {
                if position(vertex.id).is_some_and(|point| area.contains(point))
                    && visible(world(vertex.id)?)
                {
                    vertex_hits.push((object.id, vertex.id));
                }
            }
        }
        SelectionMode::Edge => {
            for edge in object.mesh.edges().into_iter().flatten() {
                if position(edge.edge.from)
                    .zip(position(edge.edge.to))
                    .is_some_and(|(a, b)| area.contains_segment(a, b))
                    && visible((world(edge.edge.from)? + world(edge.edge.to)?) * 0.5)
                {
                    edge_hits.push((object.id, edge.edge));
                }
            }
        }
        SelectionMode::Face => {
            for face in &object.mesh.faces {
                let center = face
                    .vertices
                    .iter()
                    .filter_map(|id| world(*id))
                    .sum::<Vec3>()
                    / face.vertices.len() as f32;
                let selected = match &area {
                    SelectionRegion::CrossingBox(rectangle) => face
                        .vertices
                        .iter()
                        .map(|id| position(*id))
                        .collect::<Option<Vec<_>>>()
                        .is_some_and(|polygon| polygon_intersects_rect(&polygon, *rectangle)),
                    SelectionRegion::Circle { .. } | SelectionRegion::Paint { .. } => camera
                        .project(center, viewport)
                        .is_some_and(|point| area.contains(point)),
                    _ => face
                        .vertices
                        .iter()
                        .zip(face.vertices.iter().cycle().skip(1))
                        .take(face.vertices.len())
                        .all(|(a, b)| {
                            position(*a)
                                .zip(position(*b))
                                .is_some_and(|(a, b)| area.contains_segment(a, b))
                        }),
                };
                if selected && visible(center) {
                    face_hits.push((object.id, face.id));
                }
            }
        }
    }
    let object_id = active;
    match mode {
        SelectionMode::Vertex => {
            let hits: BTreeSet<_> = vertex_hits
                .into_iter()
                .filter(|(id, _)| *id == object_id)
                .map(|(_, id)| id)
                .collect();
            let vertex_ids = combine_selection(&scene.selection().vertices, hits, combine);
            (vertex_ids != scene.selection().vertices
                || !scene.selection().edges.is_empty()
                || !scene.selection().faces.is_empty())
            .then_some(Command::SelectVertices {
                object_id,
                vertex_ids,
            })
        }
        SelectionMode::Edge => {
            let hits: BTreeSet<_> = edge_hits
                .into_iter()
                .filter(|(id, _)| *id == object_id)
                .map(|(_, edge)| edge)
                .collect();
            let edges = combine_selection(&scene.selection().edges, hits, combine);
            (edges != scene.selection().edges
                || !scene.selection().vertices.is_empty()
                || !scene.selection().faces.is_empty())
            .then_some(Command::SelectEdges { object_id, edges })
        }
        SelectionMode::Face => {
            let hits: BTreeSet<_> = face_hits
                .into_iter()
                .filter(|(id, _)| *id == object_id)
                .map(|(_, id)| id)
                .collect();
            let face_ids = combine_selection(&scene.selection().faces, hits, combine);
            (face_ids != scene.selection().faces
                || !scene.selection().vertices.is_empty()
                || !scene.selection().edges.is_empty())
            .then_some(Command::SelectFaces {
                object_id,
                face_ids,
            })
        }
        SelectionMode::Object => None,
    }
}

/// Begin/update/commit a freeform component lasso. Object selection is kept as
/// a separate single-active-object operation; the lasso intentionally targets
/// source vertices, edges, or faces of the active object only.
pub fn selection_lasso(
    response: &egui::Response,
    scene: &Scene,
    camera: &Camera,
    mode: SelectionMode,
    handles: &[Handle],
    preview: Option<&Transform>,
    state: &mut BoxSelection,
) -> SelectionUpdate {
    let (focused, escape, modifiers, press, mouse) = response.ctx.input(|input| {
        (
            input.focused,
            input.key_pressed(Key::Escape),
            input.modifiers,
            input.pointer.press_origin(),
            input.pointer.latest_pos(),
        )
    });
    let matrix = camera.matrix(response.rect.aspect_ratio()).to_cols_array();
    if state.lasso_drag.as_ref().is_some_and(|current| {
        !focused
            || escape
            || current.project != scene.project_id
            || current.revision != scene.revision
            || current.mode != mode
            || current.view != matrix
            || current.viewport != response.rect
            || current.preview.as_ref() != preview
            || current.through != state.through
    }) {
        state.lasso_drag.take();
        return SelectionUpdate::Cancel;
    }
    if let Some(current) = state.lasso_drag.as_mut() {
        if let Some(mouse) = mouse {
            sample_lasso_point(&mut current.points, mouse);
        }
        if response.drag_stopped_by(PointerButton::Primary) {
            let current = state.lasso_drag.take().expect("lasso drag exists");
            let points = normalized_lasso(&current.points);
            if !valid_lasso(&points) {
                return SelectionUpdate::InvalidLasso(
                    "Lasso ignored: draw a loop with an area and no self-intersections.",
                );
            }
            return SelectionUpdate::Commit(lasso_selection_command(
                scene,
                camera,
                response.rect,
                &points,
                mode,
                preview,
                (current.combine, state.through),
            ));
        }
        return SelectionUpdate::PreviewLasso(current.points.clone());
    }
    if !focused
        || escape
        || state.drag.is_some()
        || state.circle_drag.is_some()
        || state.paint_drag.is_some()
        || !matches!(
            mode,
            SelectionMode::Vertex | SelectionMode::Edge | SelectionMode::Face
        )
        || scene.selection().active_object.is_none()
        || !response.drag_started_by(PointerButton::Primary)
        || modifiers.alt
    {
        return SelectionUpdate::None;
    }
    let Some(start) = press else {
        return SelectionUpdate::None;
    };
    if handle_at(handles, start).is_some() {
        return SelectionUpdate::None;
    }
    let mut points = vec![start];
    if let Some(mouse) = mouse {
        sample_lasso_point(&mut points, mouse);
    }
    state.lasso_drag = Some(LassoSelectionDrag {
        project: scene.project_id,
        revision: scene.revision,
        mode,
        points: points.clone(),
        view: matrix,
        viewport: response.rect,
        preview: preview.cloned(),
        through: state.through,
        combine: if modifiers.ctrl {
            SelectionCombine::Subtract
        } else if modifiers.shift {
            SelectionCombine::Add
        } else {
            SelectionCombine::Replace
        },
    });
    SelectionUpdate::PreviewLasso(points)
}

/// Begin/update/commit a circular component selection. The gesture is
/// component-only; object-mode uses the existing box/click path because the
/// core scene selection currently stores one active object. Shift adds and
/// Ctrl subtracts, while Escape, focus loss, stale revisions, and viewport
/// changes cancel without touching the scene.
pub fn selection_circle(
    response: &egui::Response,
    scene: &Scene,
    camera: &Camera,
    mode: SelectionMode,
    handles: &[Handle],
    preview: Option<&Transform>,
    state: &mut BoxSelection,
) -> SelectionUpdate {
    let (focused, escape, modifiers, press, mouse) = response.ctx.input(|input| {
        (
            input.focused,
            input.key_pressed(Key::Escape),
            input.modifiers,
            input.pointer.press_origin(),
            input.pointer.latest_pos(),
        )
    });
    let matrix = camera.matrix(response.rect.aspect_ratio()).to_cols_array();
    if state.circle_drag.as_ref().is_some_and(|current| {
        !focused
            || escape
            || current.project != scene.project_id
            || current.revision != scene.revision
            || current.mode != mode
            || current.view != matrix
            || current.viewport != response.rect
            || current.preview.as_ref() != preview
            || current.through != state.through
    }) {
        state.circle_drag.take();
        return SelectionUpdate::Cancel;
    }
    if let Some(current) = state.circle_drag.as_mut() {
        if let Some(mouse) = mouse {
            current.current = mouse;
        }
        let radius = current.center.distance(current.current);
        if response.drag_stopped_by(PointerButton::Primary) {
            let current = state.circle_drag.take().expect("circle drag exists");
            if radius < 4.0 {
                return SelectionUpdate::None;
            }
            return SelectionUpdate::Commit(region_selection_command(
                scene,
                camera,
                response.rect,
                SelectionRegion::Circle {
                    center: current.center,
                    radius,
                },
                mode,
                preview,
                (current.combine, state.through),
            ));
        }
        return SelectionUpdate::PreviewCircle {
            center: current.center,
            radius,
        };
    }
    if !focused
        || escape
        || state.drag.is_some()
        || state.lasso_drag.is_some()
        || state.paint_drag.is_some()
        || !matches!(
            mode,
            SelectionMode::Vertex | SelectionMode::Edge | SelectionMode::Face
        )
        || scene.selection().active_object.is_none()
        || !response.drag_started_by(PointerButton::Primary)
        || modifiers.alt
    {
        return SelectionUpdate::None;
    }
    let Some(center) = press else {
        return SelectionUpdate::None;
    };
    if handle_at(handles, center).is_some() {
        return SelectionUpdate::None;
    }
    state.circle_drag = Some(CircleSelectionDrag {
        project: scene.project_id,
        revision: scene.revision,
        mode,
        center,
        current: mouse.unwrap_or(center),
        view: matrix,
        viewport: response.rect,
        preview: preview.cloned(),
        through: state.through,
        combine: if modifiers.ctrl {
            SelectionCombine::Subtract
        } else if modifiers.shift {
            SelectionCombine::Add
        } else {
            SelectionCombine::Replace
        },
    });
    SelectionUpdate::PreviewCircle {
        center,
        radius: center.distance(mouse.unwrap_or(center)),
    }
}

/// Begin/update/commit a continuous component paint stroke. A fixed screen
/// radius keeps the interaction predictable; Shift adds and Ctrl subtracts.
/// Only the final command touches the scene, making the whole stroke one undo
/// step and keeping pointer sampling free of document revisions.
pub fn selection_paint(
    response: &egui::Response,
    scene: &Scene,
    camera: &Camera,
    mode: SelectionMode,
    handles: &[Handle],
    preview: Option<&Transform>,
    state: &mut BoxSelection,
) -> SelectionUpdate {
    const RADIUS: f32 = 18.0;
    let (focused, escape, modifiers, press, mouse) = response.ctx.input(|input| {
        (
            input.focused,
            input.key_pressed(Key::Escape),
            input.modifiers,
            input.pointer.press_origin(),
            input.pointer.latest_pos(),
        )
    });
    let matrix = camera.matrix(response.rect.aspect_ratio()).to_cols_array();
    if state.paint_drag.as_ref().is_some_and(|current| {
        !focused
            || escape
            || current.project != scene.project_id
            || current.revision != scene.revision
            || current.mode != mode
            || current.view != matrix
            || current.viewport != response.rect
            || current.preview.as_ref() != preview
            || current.through != state.through
    }) {
        state.paint_drag.take();
        return SelectionUpdate::Cancel;
    }
    if let Some(current) = state.paint_drag.as_mut() {
        if let Some(mouse) = mouse {
            sample_lasso_point(&mut current.points, mouse);
        }
        if response.drag_stopped_by(PointerButton::Primary) {
            let current = state.paint_drag.take().expect("paint drag exists");
            return SelectionUpdate::Commit(region_selection_command(
                scene,
                camera,
                response.rect,
                SelectionRegion::Paint {
                    points: &current.points,
                    radius: current.radius,
                },
                mode,
                preview,
                (current.combine, state.through),
            ));
        }
        return SelectionUpdate::PreviewPaint {
            points: current.points.clone(),
            radius: current.radius,
        };
    }
    if !focused
        || escape
        || state.drag.is_some()
        || state.lasso_drag.is_some()
        || state.circle_drag.is_some()
        || !matches!(
            mode,
            SelectionMode::Vertex | SelectionMode::Edge | SelectionMode::Face
        )
        || scene.selection().active_object.is_none()
        || !response.drag_started_by(PointerButton::Primary)
        || modifiers.alt
    {
        return SelectionUpdate::None;
    }
    let Some(start) = press else {
        return SelectionUpdate::None;
    };
    if handle_at(handles, start).is_some() {
        return SelectionUpdate::None;
    }
    state.paint_drag = Some(PaintSelectionDrag {
        project: scene.project_id,
        revision: scene.revision,
        mode,
        points: vec![start],
        radius: RADIUS,
        view: matrix,
        viewport: response.rect,
        preview: preview.cloned(),
        through: state.through,
        combine: if modifiers.ctrl {
            SelectionCombine::Subtract
        } else if modifiers.shift {
            SelectionCombine::Add
        } else {
            SelectionCombine::Replace
        },
    });
    SelectionUpdate::PreviewPaint {
        points: vec![start],
        radius: RADIUS,
    }
}

pub(crate) fn lasso_selection_command(
    scene: &Scene,
    camera: &Camera,
    viewport: egui::Rect,
    polygon: &[egui::Pos2],
    mode: SelectionMode,
    preview: Option<&Transform>,
    options: (SelectionCombine, bool),
) -> Option<Command> {
    let polygon = normalized_lasso(polygon);
    if !valid_lasso(&polygon) {
        return None;
    }
    region_selection_command(
        scene,
        camera,
        viewport,
        SelectionRegion::Lasso(&polygon),
        mode,
        preview,
        options,
    )
}

fn normalized_lasso(points: &[egui::Pos2]) -> Vec<egui::Pos2> {
    if points.iter().any(|point| !point.is_finite()) {
        return points.to_vec();
    }
    let mut result = Vec::with_capacity(points.len());
    for point in points {
        if result
            .last()
            .is_none_or(|last: &egui::Pos2| last.distance(*point) >= 1.0e-3)
        {
            result.push(*point);
        }
    }
    if result.len() > 1 && result[0].distance(*result.last().unwrap()) < 2.0 {
        result.pop();
    }
    result
}

fn sample_lasso_point(points: &mut Vec<egui::Pos2>, point: egui::Pos2) {
    if !point.is_finite() || points.last().is_some_and(|last| last.distance(point) < 2.0) {
        return;
    }
    // A very long gesture stays bounded. Decimation retains the first point,
    // then every second old sample, while always accepting the newest one.
    if points.len() >= 4096 {
        let mut index = 0;
        points.retain(|_| {
            index += 1;
            index % 2 == 1
        });
    }
    points.push(point);
}

fn valid_lasso(points: &[egui::Pos2]) -> bool {
    if points.len() < 3 || points.iter().any(|point| !point.is_finite()) {
        return false;
    }
    if points.iter().enumerate().any(|(index, point)| {
        points[index + 1..]
            .iter()
            .any(|other| point.distance(*other) < 1.0e-3)
    }) {
        return false;
    }
    // Reject self-intersections instead of silently applying an ambiguous
    // even/odd fill. Adjacent segments are allowed to meet at their shared
    // endpoint; the closing segment is adjacent to both ends.
    for i in 0..points.len() {
        let i_next = (i + 1) % points.len();
        for j in (i + 1)..points.len() {
            let j_next = (j + 1) % points.len();
            if i_next == j || j_next == i {
                continue;
            }
            if segments_intersect(points[i], points[i_next], points[j], points[j_next]) {
                return false;
            }
        }
    }
    polygon_area(points).abs() >= 4.0
}

fn polygon_area(points: &[egui::Pos2]) -> f32 {
    let origin = points[0];
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .take(points.len())
        .map(|(a, b)| {
            let a = *a - origin;
            let b = *b - origin;
            a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64
        })
        .sum::<f64>() as f32
        * 0.5
}

fn orientation(a: egui::Pos2, b: egui::Pos2, c: egui::Pos2) -> f32 {
    (b - a).x * (c - a).y - (b - a).y * (c - a).x
}

fn segments_intersect(a: egui::Pos2, b: egui::Pos2, c: egui::Pos2, d: egui::Pos2) -> bool {
    let epsilon = 1.0e-5;
    let ab_c = orientation(a, b, c);
    let ab_d = orientation(a, b, d);
    let cd_a = orientation(c, d, a);
    let cd_b = orientation(c, d, b);
    if ((ab_c > epsilon && ab_d < -epsilon) || (ab_c < -epsilon && ab_d > epsilon))
        && ((cd_a > epsilon && cd_b < -epsilon) || (cd_a < -epsilon && cd_b > epsilon))
    {
        return true;
    }
    let on = |p: egui::Pos2, q: egui::Pos2, r: egui::Pos2| {
        orientation(p, q, r).abs() <= epsilon
            && r.x >= p.x.min(q.x) - epsilon
            && r.x <= p.x.max(q.x) + epsilon
            && r.y >= p.y.min(q.y) - epsilon
            && r.y <= p.y.max(q.y) + epsilon
    };
    on(a, b, c) || on(a, b, d) || on(c, d, a) || on(c, d, b)
}

fn point_in_polygon(point: egui::Pos2, polygon: &[egui::Pos2]) -> bool {
    let mut inside = false;
    for (a, b) in polygon
        .iter()
        .zip(polygon.iter().cycle().skip(1))
        .take(polygon.len())
    {
        let edge = *b - *a;
        let t = ((point - *a).dot(edge) / edge.length_sq().max(1.0e-12)).clamp(0.0, 1.0);
        if point.distance(*a + edge * t) <= 0.01 {
            return true;
        }
        let crosses = (a.y > point.y) != (b.y > point.y);
        if crosses {
            let x = (b.x - a.x) * (point.y - a.y) / (b.y - a.y) + a.x;
            if point.x < x {
                inside = !inside;
            }
        }
    }
    inside
}

fn segment_in_polygon(a: egui::Pos2, b: egui::Pos2, polygon: &[egui::Pos2]) -> bool {
    if !point_in_polygon(a, polygon) || !point_in_polygon(b, polygon) {
        return false;
    }
    let direction = b - a;
    if direction.length_sq() < 1.0e-8 {
        return true;
    }
    let cross = |a: egui::Vec2, b: egui::Vec2| a.x as f64 * b.y as f64 - a.y as f64 * b.x as f64;
    let mut splits = vec![0.0_f32, 1.0];
    for (start, end) in polygon
        .iter()
        .zip(polygon.iter().cycle().skip(1))
        .take(polygon.len())
    {
        let edge = *end - *start;
        let relative = *start - a;
        let denominator = cross(direction, edge);
        if denominator.abs() <= 1.0e-9 {
            // Collinear boundary segments may overlap only part of the edge.
            if cross(relative, direction).abs() <= 1.0e-5 {
                for point in [start, end] {
                    let t = (*point - a).dot(direction) / direction.length_sq();
                    if (0.0..=1.0).contains(&t) {
                        splits.push(t);
                    }
                }
            }
            continue;
        }
        let t = cross(relative, edge) / denominator;
        let u = cross(relative, direction) / denominator;
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
            splits.push(t as f32);
        }
    }
    splits.sort_by(f32::total_cmp);
    splits
        .windows(2)
        .all(|pair| point_in_polygon(a + direction * ((pair[0] + pair[1]) * 0.5), polygon))
}

fn combine_selection<T: Copy + Ord>(
    current: &[T],
    hits: BTreeSet<T>,
    combine: SelectionCombine,
) -> Vec<T> {
    let current: BTreeSet<_> = current.iter().copied().collect();
    match combine {
        SelectionCombine::Replace => hits,
        SelectionCombine::Add => current.union(&hits).copied().collect(),
        SelectionCombine::Subtract => current.difference(&hits).copied().collect(),
    }
    .into_iter()
    .collect()
}

/// Navigate with one of the shipped Max/Blender/Maya/EZEE mappings.
///
/// Kept as a compatibility wrapper for callers that only have the historical
/// mapping name. Native UI code that owns a [`Profile`] should call
/// [`navigate_with_config`] with `profile.resolved_mouse_navigation()` so a
/// portable custom mapping is honored without changing keyboard bindings.
#[allow(dead_code)]
pub fn navigate(response: &egui::Response, camera: &mut Camera, profile: &str) {
    let config = MouseNavigationConfig::preset(profile).unwrap_or_default();
    navigate_with_config(response, camera, &config);
}

pub fn navigate_with_config(
    response: &egui::Response,
    camera: &mut Camera,
    config: &MouseNavigationConfig,
) {
    if !response.ctx.input(|input| input.focused) {
        return;
    }
    let (modifiers, delta) = response
        .ctx
        .input(|input| (input.modifiers, input.pointer.delta()));
    let orbit = config
        .orbit
        .matches(config.orbit.button.to_pointer_button(), modifiers)
        && response.dragged_by(config.orbit.button.to_pointer_button());
    let pan = config
        .pan
        .matches(config.pan.button.to_pointer_button(), modifiers)
        && response.dragged_by(config.pan.button.to_pointer_button());
    if orbit {
        camera.yaw -= delta.x * 0.008;
        camera.pitch = (camera.pitch + delta.y * 0.008).clamp(-1.5, 1.5);
    }
    if pan {
        camera.pan(delta, response.rect.height());
    }
    if response.hovered() {
        let scroll = response.ctx.input(|input| input.smooth_scroll_delta.y);
        camera.zoom(if config.invert_wheel { -scroll } else { scroll });
    }
}

/// Exercise the real egui viewport drag path without requiring OS pointer
/// injection. The native smoke caller displays and saves the returned result.
pub(crate) fn smoke_planar_handles() -> ezee_core::Result<Scene> {
    let failure = |message: &str| ezee_core::EzeeError::InvalidArgument(message.into());
    let mut scene = Scene::default();
    scene.execute(Command::CreateCube {
        name: "Planar Move pointer fixture".into(),
        size: 2.0,
    })?;
    let ctx = egui::Context::default();
    let camera = Camera::default();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let numeric = Transform {
        translation: [0.13, -0.27, 0.39],
        ..Default::default()
    };
    let mut preview = Some(numeric.clone());
    let mut drag = None;
    let snap = SnapSettings {
        enabled: true,
        move_increment: 0.25,
        ..Default::default()
    };
    let frame = |scene: &Scene,
                 events: Vec<egui::Event>,
                 preview: &mut Option<Transform>,
                 drag: &mut Option<TransformDrag>| {
        let raw = egui::RawInput {
            screen_rect: Some(rect),
            events,
            focused: true,
            ..Default::default()
        };
        let mut result = DragUpdate::None;
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    let (response, painter) =
                        ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
                    let handles = with_planar_handles(
                        handles(
                            scene,
                            &camera,
                            response.rect,
                            SelectionMode::Object,
                            Action::Move,
                            preview.as_ref(),
                        ),
                        Action::Move,
                    );
                    paint_handles(
                        &painter,
                        &handles,
                        ctx.input(|input| input.pointer.latest_pos()),
                    );
                    result = transform_drag(
                        &response,
                        scene,
                        Action::Move,
                        SelectionMode::Object,
                        &handles,
                        TransformPreview {
                            displayed: preview.as_ref(),
                            pending: preview.as_ref(),
                            snap,
                            vertex_snap: None,
                        },
                        drag,
                    );
                });
        });
        match &result {
            DragUpdate::Preview(value) => *preview = Some(value.clone()),
            DragUpdate::Cancel(value) => *preview = value.clone(),
            _ => {}
        }
        result
    };
    let pointer = |point: egui::Pos2, pressed: Option<bool>| {
        let mut events = vec![egui::Event::PointerMoved(point)];
        if let Some(pressed) = pressed {
            events.push(egui::Event::PointerButton {
                pos: point,
                button: PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        events
    };
    for _ in 0..2 {
        frame(&scene, vec![], &mut preview, &mut drag);
    }
    let handles = with_planar_handles(
        handles(
            &scene,
            &camera,
            rect,
            SelectionMode::Object,
            Action::Move,
            preview.as_ref(),
        ),
        Action::Move,
    );
    let handle = handles
        .iter()
        .find(|handle| handle.plane_axes() == Some([0, 2]))
        .ok_or_else(|| failure("planar smoke: XZ handle missing"))?;
    let start = planar_grab_point(&handles, handle)
        .ok_or_else(|| failure("planar smoke: XZ handle has no usable interior"))?;
    let HandleKind::Plane { basis, .. } = handle.kind else {
        unreachable!()
    };
    let end = start + basis[0] * 0.34 + basis[1] * -0.46;
    let before = scene.summary()?;
    let journal = serde_json::to_value(scene.command_log_file()?)?;
    let undo_count = scene.undo_labels().len();
    for (point, pressed) in [(start, None), (start, Some(true)), (end, None)] {
        frame(&scene, pointer(point, pressed), &mut preview, &mut drag);
    }
    let expected = Transform {
        translation: [0.38, -0.27, -0.11],
        ..Default::default()
    };
    let close = |actual: &Transform| {
        actual
            .translation
            .iter()
            .zip(expected.translation)
            .all(|(actual, expected)| (*actual - expected).abs() < 1.0e-5)
            && actual.rotation_degrees == expected.rotation_degrees
            && actual.scale == expected.scale
    };
    if drag.as_ref().is_none_or(|drag| drag.plane.is_none())
        || !preview.as_ref().is_some_and(close)
        || scene.summary()? != before
        || serde_json::to_value(scene.command_log_file()?)? != journal
        || scene.undo_labels().len() != undo_count
    {
        return Err(failure(
            "planar smoke: two-channel preview or source preservation failed",
        ));
    }
    // Verify the exact command candidate while the source is still untouched.
    let candidate = scene.preview_commands(vec![Command::Transform {
        object_id: ObjectId(1),
        transform: preview.clone().unwrap(),
    }])?;
    if !close(&candidate.object(ObjectId(1))?.transform) || scene.summary()? != before {
        return Err(failure(
            "planar smoke: command candidate differs from pointer preview",
        ));
    }
    frame(
        &scene,
        vec![egui::Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        &mut preview,
        &mut drag,
    );
    if preview.as_ref() != Some(&numeric)
        || drag.is_some()
        || scene.summary()? != before
        || serde_json::to_value(scene.command_log_file()?)? != journal
    {
        return Err(failure(
            "planar smoke: Escape did not restore the exact numeric draft",
        ));
    }
    frame(&scene, pointer(end, Some(false)), &mut preview, &mut drag);
    frame(
        &scene,
        vec![egui::Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        &mut preview,
        &mut drag,
    );
    for (point, pressed) in [(start, None), (start, Some(true)), (end, None)] {
        frame(&scene, pointer(point, pressed), &mut preview, &mut drag);
    }
    let update = frame(&scene, pointer(end, Some(false)), &mut preview, &mut drag);
    let DragUpdate::Commit(object_id, transform) = update else {
        return Err(failure("planar smoke: release did not produce one command"));
    };
    if !close(&transform) || scene.summary()? != before {
        return Err(failure(
            "planar smoke: release changed source before command execution",
        ));
    }
    scene.execute(Command::Transform {
        object_id,
        transform,
    })?;
    if scene.undo_labels().len() != undo_count + 1 || !close(&scene.object(object_id)?.transform) {
        return Err(failure(
            "planar smoke: release was not one undo transaction",
        ));
    }
    let after = scene.digest()?;
    scene.undo()?;
    if scene.digest()? != before["digest"] {
        return Err(failure("planar smoke: Undo changed source digest"));
    }
    scene.redo()?;
    if scene.digest()? != after {
        return Err(failure("planar smoke: Redo changed the result"));
    }
    Ok(scene)
}

/// Native runtime acceptance for frozen source vertex acquisition. Uses real
/// egui events and the production picker/drag painter; no OS input injection.
pub(crate) fn smoke_vertex_snapping() -> ezee_core::Result<Scene> {
    smoke_move_snapping(MoveSnapSmoke::Vertex)
}

pub(crate) fn smoke_grid_snapping() -> ezee_core::Result<Scene> {
    smoke_move_snapping(MoveSnapSmoke::Grid)
}

pub(crate) fn smoke_edge_snapping() -> ezee_core::Result<Scene> {
    smoke_move_snapping(MoveSnapSmoke::Edge)
}

pub(crate) fn smoke_surface_snapping() -> ezee_core::Result<Scene> {
    smoke_move_snapping(MoveSnapSmoke::Surface)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MoveSnapSmoke {
    Vertex,
    Edge,
    Surface,
    Grid,
}

fn smoke_move_snapping(kind: MoveSnapSmoke) -> ezee_core::Result<Scene> {
    let grid = kind == MoveSnapSmoke::Grid;
    let edge = kind == MoveSnapSmoke::Edge;
    let surface = kind == MoveSnapSmoke::Surface;
    let failure = |message: &str| {
        ezee_core::EzeeError::InvalidArgument(format!("Move snapping smoke: {message}"))
    };
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut final_scene = None;
    for profile in crate::keymap::presets() {
        for orthographic in [false, true] {
            for planar in [false, true] {
                let mut scene = Scene::default();
                scene.execute(Command::CreateCube {
                    name: format!("{} source snap Move", profile.name),
                    size: 2.0,
                })?;
                let camera = Camera {
                    distance: 20.0,
                    orthographic,
                    ..Default::default()
                };
                let numeric = Transform {
                    translation: [0.13, -0.27, 0.39],
                    ..Default::default()
                };
                let target_world = Vec3::from(numeric.translation)
                    + Vec3::new(2.37, 0.0, if planar { 1.43 } else { 0.0 });
                scene.execute(Command::CreatePlane {
                    name: "Committed source snap target".into(),
                    width: if surface { 4.0 } else { 0.04 },
                    length: if edge || surface { 4.0 } else { 0.04 },
                    segments_x: 1,
                    segments_y: 1,
                })?;
                let target_id = scene.selection().active_object.unwrap();
                let vertex = scene.object(target_id)?.mesh.vertices[0].clone();
                let other = scene.object(target_id)?.mesh.vertices[2].clone();
                let target_edge = ezee_core::EdgeRef::new(vertex.id, other.id)?;
                let anchor = if surface {
                    let mesh = &scene.object(target_id)?.mesh;
                    let face = &mesh.faces[0];
                    let points = face.vertices[..3]
                        .iter()
                        .map(|id| {
                            Vec3::from(mesh.vertices.iter().find(|v| v.id == *id).unwrap().position)
                        })
                        .collect::<Vec<_>>();
                    points[0] * 0.2 + points[1] * 0.3 + points[2] * 0.5
                } else if edge {
                    (Vec3::from(vertex.position) + Vec3::from(other.position)) * 0.5
                } else {
                    Vec3::from(vertex.position)
                };
                scene.execute(Command::Transform {
                    object_id: target_id,
                    transform: Transform {
                        translation: (target_world - anchor).to_array(),
                        ..Default::default()
                    },
                })?;
                scene.execute(Command::SelectObject { id: ObjectId(1) })?;
                let ctx = egui::Context::default();
                let mut preview = Some(numeric.clone());
                let mut drag = None;
                let mut tool = Action::Select;
                let snap = SnapSettings {
                    enabled: true,
                    move_increment: 0.25,
                    vertex_enabled: kind == MoveSnapSmoke::Vertex,
                    edge_enabled: edge,
                    surface_enabled: surface,
                    grid_enabled: grid,
                    grid_step: 0.5,
                    ..Default::default()
                };
                let frame = |scene: &Scene,
                             events: Vec<egui::Event>,
                             preview: &mut Option<Transform>,
                             drag: &mut Option<TransformDrag>,
                             tool: &mut Action| {
                    let mut update = DragUpdate::None;
                    let _ = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(rect),
                            events,
                            focused: true,
                            ..Default::default()
                        },
                        |ctx| {
                            if let Some(action) = ctx.input(|input| profile.action(input, false)) {
                                if matches!(action, Action::Move | Action::Rotate | Action::Scale) {
                                    *tool = action;
                                }
                            }
                            egui::CentralPanel::default().frame(egui::Frame::NONE).show(
                                ctx,
                                |ui| {
                                    let (response, painter) = ui.allocate_painter(
                                        ui.available_size(),
                                        egui::Sense::click_and_drag(),
                                    );
                                    let handles = with_planar_handles(
                                        handles(
                                            scene,
                                            &camera,
                                            response.rect,
                                            SelectionMode::Object,
                                            *tool,
                                            preview.as_ref(),
                                        ),
                                        *tool,
                                    );
                                    paint_handles(
                                        &painter,
                                        &handles,
                                        ctx.input(|input| input.pointer.latest_pos()),
                                    );
                                    update = transform_drag(
                                        &response,
                                        scene,
                                        *tool,
                                        SelectionMode::Object,
                                        &handles,
                                        TransformPreview {
                                            displayed: preview.as_ref(),
                                            pending: preview.as_ref(),
                                            snap,
                                            vertex_snap: Some(VertexSnapInput {
                                                camera: &camera,
                                                target_scene: scene,
                                            }),
                                        },
                                        drag,
                                    );
                                    if let Some(feedback) =
                                        drag.as_ref().and_then(TransformDrag::edge_snap_feedback)
                                    {
                                        feedback.paint(&painter);
                                    }
                                    if let Some(feedback) =
                                        drag.as_ref().and_then(TransformDrag::vertex_snap_feedback)
                                    {
                                        feedback.paint(&painter);
                                    }
                                    if let Some(feedback) =
                                        drag.as_ref().and_then(TransformDrag::surface_snap_feedback)
                                    {
                                        feedback.paint(&painter);
                                    }
                                    if let Some(feedback) =
                                        drag.as_ref().and_then(TransformDrag::grid_snap_feedback)
                                    {
                                        feedback.paint(&painter);
                                    }
                                },
                            );
                        },
                    );
                    match &update {
                        DragUpdate::Preview(value) => *preview = Some(value.clone()),
                        DragUpdate::Cancel(value) => *preview = value.clone(),
                        _ => {}
                    }
                    update
                };
                let key = |key: Key, pressed: bool| {
                    vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }]
                };
                let pointer = |point: egui::Pos2, pressed: Option<bool>| {
                    let mut events = vec![egui::Event::PointerMoved(point)];
                    if let Some(pressed) = pressed {
                        events.push(egui::Event::PointerButton {
                            pos: point,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        });
                    }
                    events
                };
                let move_key = if profile.name == "Blender" {
                    Key::G
                } else {
                    Key::W
                };
                frame(
                    &scene,
                    key(move_key, true),
                    &mut preview,
                    &mut drag,
                    &mut tool,
                );
                frame(
                    &scene,
                    key(move_key, false),
                    &mut preview,
                    &mut drag,
                    &mut tool,
                );
                if tool != Action::Move {
                    return Err(failure("profile Move shortcut did not dispatch"));
                }
                let handles = with_planar_handles(
                    handles(
                        &scene,
                        &camera,
                        rect,
                        SelectionMode::Object,
                        tool,
                        preview.as_ref(),
                    ),
                    tool,
                );
                let handle = handles
                    .iter()
                    .find(|handle| {
                        if planar {
                            handle.plane_axes() == Some([0, 2])
                        } else {
                            handle.axis == 0 && handle.plane_axes().is_none()
                        }
                    })
                    .ok_or_else(|| failure("requested handle missing"))?;
                let (start, displacement) = if let HandleKind::Plane { basis, .. } = handle.kind {
                    (
                        planar_grab_point(&handles, handle)
                            .ok_or_else(|| failure("plane has no usable interior"))?,
                        basis[0] * 2.37 + basis[1] * 1.43,
                    )
                } else {
                    (
                        handle.start.lerp(handle.end, 0.55),
                        handle.screen_axis * 2.37,
                    )
                };
                let end = start + displacement;
                let before = scene.summary()?;
                let journal = serde_json::to_value(scene.command_log_file()?)?;
                let undo = scene.undo_labels().len();
                let mut expected = numeric.clone();
                expected.translation[0] += 2.37;
                if planar {
                    expected.translation[2] = if grid {
                        2.0
                    } else {
                        expected.translation[2] + 1.43
                    };
                }
                let close = |actual: &Transform| {
                    actual
                        .translation
                        .iter()
                        .zip(expected.translation)
                        .all(|(a, b)| (*a - b).abs() < 1.0e-5)
                        && actual.rotation_degrees == expected.rotation_degrees
                        && actual.scale == expected.scale
                };
                for commit in [false, true] {
                    for (point, pressed) in
                        [(start, None), (start, Some(true)), (end, None), (end, None)]
                    {
                        frame(
                            &scene,
                            pointer(point, pressed),
                            &mut preview,
                            &mut drag,
                            &mut tool,
                        );
                    }
                    let feedback = drag.as_ref().and_then(TransformDrag::vertex_snap_feedback);
                    let acquired = if grid {
                        matches!(
                            drag.as_ref().and_then(TransformDrag::grid_snap_feedback),
                            Some(GridSnapFeedback::Snapped(_))
                        )
                    } else if surface {
                        matches!(
                            drag.as_ref().and_then(TransformDrag::surface_snap_feedback),
                            Some(SurfaceSnapFeedback::Snapped(w)) if w.object_id == target_id
                                && w.barycentric.iter().all(|v| *v > 0.1)
                                && w.target_world.distance(target_world) < 1.0e-4
                                && w.world_gap < 1.0e-4
                        )
                    } else if edge {
                        matches!(
                            drag.as_ref().and_then(TransformDrag::edge_snap_feedback),
                            Some(EdgeSnapFeedback::Snapped(w)) if w.object_id == target_id
                                && w.edge == target_edge && (w.parameter - 0.5).abs() < 1.0e-4
                                && w.world_gap < 1.0e-5
                        )
                    } else {
                        matches!(feedback, Some(VertexSnapFeedback::Snapped(w)) if w.object_id == target_id && w.vertex_id == vertex.id && w.world_gap < 1.0e-5)
                    };
                    if !acquired
                        || !preview.as_ref().is_some_and(close)
                        || scene.summary()? != before
                        || serde_json::to_value(scene.command_log_file()?)? != journal
                        || scene.undo_labels().len() != undo
                    {
                        let edge_feedback =
                            drag.as_ref().and_then(TransformDrag::edge_snap_feedback);
                        let surface_feedback =
                            drag.as_ref().and_then(TransformDrag::surface_snap_feedback);
                        return Err(failure(&format!("{} ortho={orthographic} planar={planar}: acquisition/preview/source preservation failed (vertex={feedback:?}, edge={edge_feedback:?}, surface={surface_feedback:?})", profile.name)));
                    }
                    let candidate = scene.preview_commands(vec![Command::Transform {
                        object_id: ObjectId(1),
                        transform: preview.clone().unwrap(),
                    }])?;
                    if !close(&candidate.object(ObjectId(1))?.transform) {
                        return Err(failure("command candidate disagrees with snapped preview"));
                    }
                    if !commit {
                        frame(
                            &scene,
                            key(Key::Escape, true),
                            &mut preview,
                            &mut drag,
                            &mut tool,
                        );
                        if drag.is_some()
                            || preview.as_ref() != Some(&numeric)
                            || scene.summary()? != before
                        {
                            return Err(failure("Escape did not restore exact draft"));
                        }
                        frame(
                            &scene,
                            pointer(end, Some(false)),
                            &mut preview,
                            &mut drag,
                            &mut tool,
                        );
                        frame(
                            &scene,
                            key(Key::Escape, false),
                            &mut preview,
                            &mut drag,
                            &mut tool,
                        );
                    } else {
                        let update = frame(
                            &scene,
                            pointer(end, Some(false)),
                            &mut preview,
                            &mut drag,
                            &mut tool,
                        );
                        let DragUpdate::Commit(object_id, transform) = update else {
                            return Err(failure("release did not produce one command"));
                        };
                        if !close(&transform) || scene.summary()? != before {
                            return Err(failure("release result differs or mutated source early"));
                        }
                        scene.execute(Command::Transform {
                            object_id,
                            transform,
                        })?;
                        if scene.undo_labels().len() != undo + 1
                            || !close(&scene.object(object_id)?.transform)
                        {
                            return Err(failure("release was not one history transaction"));
                        }
                        let after = scene.digest()?;
                        scene.undo()?;
                        if scene.digest()? != before["digest"] {
                            return Err(failure("Undo did not restore source"));
                        }
                        scene.redo()?;
                        if scene.digest()? != after {
                            return Err(failure("Redo did not restore snapped result"));
                        }
                    }
                }
                final_scene = Some(scene);
            }
        }
    }
    final_scene.ok_or_else(|| failure("no keymap profiles exercised"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::{self, Profile};
    use egui::{Event, Modifiers};

    #[test]
    fn native_surface_snapping_smoke_exercises_interior_acquisition_and_history() {
        let scene = smoke_surface_snapping().unwrap();
        assert_eq!(scene.objects().len(), 2);
        assert_transform_close(
            &scene.object(ObjectId(1)).unwrap().transform,
            &Transform {
                translation: [2.5, -0.27, 1.82],
                ..Default::default()
            },
        );
        let journal = scene.command_log_file().unwrap();
        assert!(!journal.entries.is_empty());
        assert_eq!(
            journal.replay().unwrap().digest().unwrap(),
            scene.digest().unwrap()
        );
    }

    #[test]
    fn native_vertex_snapping_smoke_exercises_profiles_and_returns_replayable_scene() {
        let scene = smoke_vertex_snapping().unwrap();
        assert_eq!(scene.objects().len(), 2);
        assert!((scene.object(ObjectId(1)).unwrap().transform.translation[0] - 2.5).abs() < 1.0e-5);
        assert!(
            (scene.object(ObjectId(1)).unwrap().transform.translation[2] - 1.82).abs() < 1.0e-5
        );
        assert!(!scene.command_log_file().unwrap().entries.is_empty());
    }

    #[test]
    fn native_world_grid_smoke_exercises_profiles_and_returns_one_transaction_scene() {
        let scene = smoke_grid_snapping().unwrap();
        assert_eq!(scene.objects().len(), 2);
        assert_eq!(
            scene.object(ObjectId(1)).unwrap().transform.translation,
            [2.5, -0.27, 2.0]
        );
    }

    #[test]
    fn native_edge_snapping_smoke_exercises_interior_acquisition_and_replayable_history() {
        let scene = smoke_edge_snapping().unwrap();
        assert_eq!(scene.objects().len(), 2);
        assert_transform_close(
            &scene.object(ObjectId(1)).unwrap().transform,
            &Transform {
                translation: [2.5, -0.27, 1.82],
                ..Default::default()
            },
        );
        assert!(!scene.command_log_file().unwrap().entries.is_empty());
    }

    #[test]
    fn planar_native_smoke_exercises_candidate_cancel_release_and_history() {
        let scene = smoke_planar_handles().unwrap();
        assert_transform_close(
            &scene.object(ObjectId(1)).unwrap().transform,
            &Transform {
                translation: [0.38, -0.27, -0.11],
                ..Default::default()
            },
        );
    }

    struct Harness {
        ctx: egui::Context,
        scene: Scene,
        camera: Camera,
        mode: SelectionMode,
        tool: Action,
        profile: Profile,
        preview: Option<Transform>,
        drag: Option<TransformDrag>,
        box_selection: BoxSelection,
        rect: egui::Rect,
        time: f64,
        commits: usize,
        components_enabled: bool,
        component_space: ezee_core::TransformSpace,
        snap: SnapSettings,
        auto_key: bool,
        shape_key: Option<ezee_core::ShapeKeyId>,
        screen_size: egui::Vec2,
    }

    impl Harness {
        fn new(profile: &str) -> Self {
            let mut scene = Scene::default();
            scene
                .execute(Command::CreateCube {
                    name: "Input fixture".into(),
                    size: 2.0,
                })
                .unwrap();
            scene.validate().unwrap();
            let mut test = Self {
                ctx: egui::Context::default(),
                scene,
                camera: Camera::default(),
                mode: SelectionMode::Object,
                tool: Action::Select,
                profile: keymap::presets()
                    .into_iter()
                    .find(|p| p.name == profile)
                    .unwrap(),
                preview: None,
                drag: None,
                box_selection: BoxSelection::default(),
                rect: egui::Rect::NOTHING,
                time: 0.0,
                commits: 0,
                components_enabled: false,
                component_space: ezee_core::TransformSpace::World,
                snap: SnapSettings::default(),
                auto_key: false,
                shape_key: None,
                screen_size: egui::vec2(800.0, 600.0),
            };
            test.frame(vec![], Modifiers::NONE, true);
            test.frame(vec![], Modifiers::NONE, true);
            test
        }

        fn frame(&mut self, events: Vec<Event>, modifiers: Modifiers, focused: bool) {
            self.time += 1.0 / 60.0;
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    self.screen_size,
                )),
                time: Some(self.time),
                focused,
                modifiers,
                events,
                ..Default::default()
            };
            let ctx = self.ctx.clone();
            let _ = ctx.run(raw, |ctx| {
                if let Some(action) = ctx.input(|input| {
                    self.profile
                        .action(input, self.mode != SelectionMode::Object)
                }) {
                    match action {
                        Action::Select
                        | Action::BoxSelect
                        | Action::LassoSelect
                        | Action::CircleSelect
                        | Action::PaintSelect
                        | Action::Move
                        | Action::Rotate
                        | Action::Scale => {
                            self.box_selection.cancel();
                            self.tool = action
                        }
                        Action::SelectionThrough => {
                            self.box_selection.cancel();
                            self.box_selection.through = !self.box_selection.through
                        }
                        Action::CrossingSelection => {
                            self.box_selection.cancel();
                            self.box_selection.crossing = !self.box_selection.crossing
                        }
                        Action::VertexMode => self.mode = SelectionMode::Vertex,
                        Action::EdgeMode => self.mode = SelectionMode::Edge,
                        Action::FaceMode => self.mode = SelectionMode::Face,
                        _ => {}
                    }
                }
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        let (response, _) =
                            ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
                        self.rect = response.rect;
                        let handles = self.current_handles();
                        match transform_drag(
                            &response,
                            &self.scene,
                            self.tool,
                            self.mode,
                            &handles,
                            TransformPreview {
                                displayed: self.preview.as_ref(),
                                pending: self.preview.as_ref(),
                                snap: self.snap,
                                vertex_snap: Some(VertexSnapInput {
                                    camera: &self.camera,
                                    target_scene: &self.scene,
                                }),
                            },
                            &mut self.drag,
                        ) {
                            DragUpdate::None => {}
                            DragUpdate::Preview(value) => self.preview = Some(value),
                            DragUpdate::Commit(object_id, transform) => {
                                let command = if let Some(shape_key_id) = self.shape_key {
                                    Command::TransformShapeKey {
                                        object_id,
                                        shape_key_id,
                                        targets: crate::component_transform::targets(
                                            &self.scene,
                                            self.mode,
                                        ),
                                        transform,
                                        space: self.component_space,
                                        pivot: None,
                                    }
                                } else if self.components_enabled {
                                    Command::TransformComponents {
                                        object_id,
                                        targets: crate::component_transform::targets(
                                            &self.scene,
                                            self.mode,
                                        ),
                                        transform,
                                        space: self.component_space,
                                        pivot: None,
                                    }
                                } else {
                                    crate::transform_edit_command(
                                        &self.scene,
                                        object_id,
                                        transform,
                                        self.auto_key,
                                    )
                                };
                                self.scene.execute(command).unwrap();
                                self.preview = None;
                                self.commits += 1;
                            }
                            DragUpdate::Cancel(value) => self.preview = value,
                        }
                        if self.drag.is_none() {
                            if !self.box_selection.is_dragging() {
                                let navigation = self.profile.resolved_mouse_navigation();
                                navigate_with_config(&response, &mut self.camera, &navigation);
                            }
                            let cage = self.shape_key.map(|shape| {
                                self.scene
                                    .shape_key_cage_preview(ObjectId(1), shape)
                                    .unwrap()
                            });
                            let source = cage.as_ref().unwrap_or(&self.scene);
                            let preview = if self.components_enabled {
                                None
                            } else {
                                self.preview.as_ref()
                            };
                            let update = if self.tool == Action::PaintSelect {
                                selection_paint(
                                    &response,
                                    source,
                                    &self.camera,
                                    self.mode,
                                    &handles,
                                    preview,
                                    &mut self.box_selection,
                                )
                            } else if self.tool == Action::CircleSelect {
                                selection_circle(
                                    &response,
                                    source,
                                    &self.camera,
                                    self.mode,
                                    &handles,
                                    preview,
                                    &mut self.box_selection,
                                )
                            } else if self.tool == Action::LassoSelect {
                                selection_lasso(
                                    &response,
                                    source,
                                    &self.camera,
                                    self.mode,
                                    &handles,
                                    preview,
                                    &mut self.box_selection,
                                )
                            } else if matches!(self.tool, Action::Select | Action::BoxSelect) {
                                selection_box(
                                    &response,
                                    source,
                                    &self.camera,
                                    self.mode,
                                    &handles,
                                    preview,
                                    &mut self.box_selection,
                                )
                            } else {
                                SelectionUpdate::None
                            };
                            let command = match update {
                                SelectionUpdate::Commit(command) => command,
                                SelectionUpdate::None => select(
                                    &response,
                                    source,
                                    &self.camera,
                                    self.mode,
                                    &handles,
                                    preview,
                                ),
                                SelectionUpdate::PreviewPaint { .. }
                                | SelectionUpdate::Preview(_)
                                | SelectionUpdate::PreviewLasso(_)
                                | SelectionUpdate::PreviewCircle { .. }
                                | SelectionUpdate::InvalidLasso(_)
                                | SelectionUpdate::Cancel => None,
                            };
                            if let Some(command) = command {
                                self.scene.execute(command).unwrap();
                                self.preview = None;
                                self.commits += 1;
                            }
                        }
                    });
            });
        }

        fn pointer(
            &mut self,
            position: egui::Pos2,
            button: Option<(PointerButton, bool)>,
            modifiers: Modifiers,
        ) {
            let mut events = vec![Event::PointerMoved(position)];
            if let Some((button, pressed)) = button {
                events.push(Event::PointerButton {
                    pos: position,
                    button,
                    pressed,
                    modifiers,
                });
            }
            self.frame(events, modifiers, true);
        }

        fn click(&mut self, point: egui::Pos2, shift: bool) {
            let modifiers = Modifiers {
                shift,
                ..Modifiers::NONE
            };
            self.pointer(point, None, modifiers);
            self.pointer(point, Some((PointerButton::Primary, true)), modifiers);
            self.pointer(point, Some((PointerButton::Primary, false)), modifiers);
        }

        fn lasso(&mut self, points: &[egui::Pos2], modifiers: Modifiers) {
            let first = points[0];
            self.pointer(first, None, modifiers);
            self.pointer(first, Some((PointerButton::Primary, true)), modifiers);
            for point in &points[1..] {
                self.pointer(*point, None, modifiers);
            }
            let last = *points.last().unwrap();
            self.pointer(last, Some((PointerButton::Primary, false)), modifiers);
        }

        fn circle(&mut self, center: egui::Pos2, radius: f32, modifiers: Modifiers) {
            let end = center + egui::vec2(radius, 0.0);
            self.pointer(center, None, modifiers);
            self.pointer(center, Some((PointerButton::Primary, true)), modifiers);
            self.pointer(end, None, modifiers);
            self.pointer(end, Some((PointerButton::Primary, false)), modifiers);
        }

        fn key(&mut self, key: Key) {
            self.chord(key, Modifiers::NONE);
        }

        fn chord(&mut self, key: Key, modifiers: Modifiers) {
            self.frame(
                vec![Event::Key {
                    key,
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
                    key,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers,
                }],
                modifiers,
                true,
            );
        }

        fn drag_start(&mut self) -> (egui::Pos2, egui::Vec2) {
            let handle = self
                .current_handles()
                .into_iter()
                .find(|handle| handle.axis == 0 && handle.plane_axes().is_none())
                .unwrap();
            let start = handle.start.lerp(handle.end, 0.55);
            let unit = handle.screen_axis;
            self.pointer(start, None, Modifiers::NONE);
            self.pointer(start, Some((PointerButton::Primary, true)), Modifiers::NONE);
            self.pointer(start + unit * 0.5, None, Modifiers::NONE);
            assert!(
                self.drag.is_some(),
                "the visible shaft must start the gesture"
            );
            (start, unit)
        }

        fn current_handles(&self) -> Vec<Handle> {
            let cage = self.shape_key.map(|shape| {
                self.scene
                    .shape_key_cage_preview(ObjectId(1), shape)
                    .unwrap()
            });
            let displayed = cage.as_ref().unwrap_or(&self.scene);
            let axes = if self.components_enabled {
                let draft = crate::component_transform::ComponentDraft {
                    transform: self.preview.clone().unwrap_or_default(),
                    space: self.component_space,
                    ..Default::default()
                };
                draft.handles(displayed, &self.camera, self.rect, self.mode, self.tool)
            } else {
                handles(
                    &self.scene,
                    &self.camera,
                    self.rect,
                    self.mode,
                    self.tool,
                    self.preview.as_ref(),
                )
            };
            with_planar_handles(axes, self.tool)
        }

        fn planar_start(&mut self, axes: [usize; 2]) -> (egui::Pos2, [egui::Vec2; 2]) {
            let handles = self.current_handles();
            let handle = handles
                .iter()
                .find(|handle| handle.plane_axes() == Some(axes))
                .unwrap_or_else(|| panic!("missing {axes:?} plane"));
            let start = planar_grab_point(&handles, handle).expect("usable plane interior");
            let HandleKind::Plane { basis, .. } = handle.kind else {
                unreachable!()
            };
            self.pointer(start, None, Modifiers::NONE);
            self.pointer(start, Some((PointerButton::Primary, true)), Modifiers::NONE);
            let delta = basis[0] * 0.17 + basis[1] * -0.21;
            // Keep this synthetic start above egui's drag threshold even when
            // the camera is distant or the two screen axes partly cancel.
            let end = start + delta * (10.0 / delta.length()).max(1.0);
            self.pointer(end, None, Modifiers::NONE);
            assert!(
                self.drag.as_ref().is_some_and(|drag| drag.plane.is_some()),
                "the plane interior must start a two-channel gesture"
            );
            (start, basis)
        }

        fn component_selection(&mut self, mode: SelectionMode) {
            use ezee_core::ComponentId as Id;
            self.components_enabled = true;
            self.mode = mode;
            self.scene
                .execute(match mode {
                    SelectionMode::Vertex => Command::SelectVertices {
                        object_id: ObjectId(1),
                        vertex_ids: vec![Id(5), Id(6)],
                    },
                    SelectionMode::Edge => Command::SelectEdges {
                        object_id: ObjectId(1),
                        edges: vec![ezee_core::EdgeRef::new(Id(5), Id(6)).unwrap()],
                    },
                    SelectionMode::Face => Command::SelectFaces {
                        object_id: ObjectId(1),
                        face_ids: vec![Id(10)],
                    },
                    _ => unreachable!(),
                })
                .unwrap();
        }

        fn expose_plane(&mut self, axes: [usize; 2], orientation: usize) {
            for (yaw, pitch) in [(-0.8, 0.5), (0.7, -0.6), (1.7, 0.65), (-2.2, -0.7)]
                .into_iter()
                .cycle()
                .skip(orientation)
                .take(4)
            {
                self.camera.yaw = yaw;
                self.camera.pitch = pitch;
                let handles = self.current_handles();
                if handles.iter().any(|handle| {
                    handle.plane_axes() == Some(axes)
                        && planar_grab_point(&handles, handle).is_some()
                }) {
                    return;
                }
            }
            panic!("no fixture orientation exposes {axes:?}");
        }

        fn add_vertex_target(&mut self, world: Vec3) -> (ObjectId, ezee_core::ComponentId) {
            let (id, vertex, _) = self.add_source_snap_target(world, MoveSnapSmoke::Vertex);
            (id, vertex)
        }

        fn add_edge_target(&mut self, world: Vec3) -> (ObjectId, ezee_core::EdgeRef) {
            let (id, _, edge) = self.add_source_snap_target(world, MoveSnapSmoke::Edge);
            (id, edge)
        }

        fn add_surface_target(&mut self, world: Vec3) -> ObjectId {
            self.add_source_snap_target(world, MoveSnapSmoke::Surface).0
        }

        fn add_edge_or_surface_target(&mut self, world: Vec3, surface: bool) -> ObjectId {
            if surface {
                self.add_surface_target(world)
            } else {
                self.add_edge_target(world).0
            }
        }

        fn add_source_snap_target(
            &mut self,
            world: Vec3,
            kind: MoveSnapSmoke,
        ) -> (ObjectId, ezee_core::ComponentId, ezee_core::EdgeRef) {
            let selected = self.scene.selection().clone();
            let selected_objects = self.scene.selected_objects().to_vec();
            self.scene
                .execute(Command::CreatePlane {
                    name: "Visible source snap target".into(),
                    width: if kind == MoveSnapSmoke::Surface {
                        4.0
                    } else {
                        0.04
                    },
                    length: if kind == MoveSnapSmoke::Vertex {
                        0.04
                    } else {
                        4.0
                    },
                    segments_x: 1,
                    segments_y: 1,
                })
                .unwrap();
            let id = self.scene.selection().active_object.unwrap();
            let first = self.scene.object(id).unwrap().mesh.vertices[0].clone();
            let other = self.scene.object(id).unwrap().mesh.vertices[2].clone();
            let anchor = if kind == MoveSnapSmoke::Surface {
                let mesh = &self.scene.object(id).unwrap().mesh;
                let face = &mesh.faces[0];
                let points = face.vertices[..3]
                    .iter()
                    .map(|id| Vec3::from(mesh.vertex(*id).unwrap().position))
                    .collect::<Vec<_>>();
                // Acquire a strict triangle interior, well away from source
                // vertices and edges, so surface priority is independently tested.
                points[0] * 0.2 + points[1] * 0.3 + points[2] * 0.5
            } else if kind == MoveSnapSmoke::Edge {
                (Vec3::from(first.position) + Vec3::from(other.position)) * 0.5
            } else {
                Vec3::from(first.position)
            };
            self.scene
                .execute(Command::Transform {
                    object_id: id,
                    transform: Transform {
                        translation: (world - anchor).to_array(),
                        ..Default::default()
                    },
                })
                .unwrap();
            let object_id = selected.active_object.unwrap();
            // Component-selection commands update the active component set,
            // while object membership is a separate document property. The
            // newly-created target must not remain in the moving object set.
            self.scene
                .execute(Command::SelectObjects {
                    object_ids: selected_objects,
                    operation: ezee_core::ObjectSelectionOperation::Replace,
                    active_object: Some(object_id),
                })
                .unwrap();
            self.scene
                .execute(match self.mode {
                    SelectionMode::Object => Command::SelectObject { id: object_id },
                    SelectionMode::Vertex => Command::SelectVertices {
                        object_id,
                        vertex_ids: selected.vertices,
                    },
                    SelectionMode::Edge => Command::SelectEdges {
                        object_id,
                        edges: selected.edges,
                    },
                    SelectionMode::Face => Command::SelectFaces {
                        object_id,
                        face_ids: selected.faces,
                    },
                })
                .unwrap();
            (
                id,
                first.id,
                ezee_core::EdgeRef::new(first.id, other.id).unwrap(),
            )
        }

        fn snap_witness(&self) -> &crate::vertex_snap::VertexSnapWitness {
            match self
                .drag
                .as_ref()
                .and_then(TransformDrag::vertex_snap_feedback)
            {
                Some(VertexSnapFeedback::Snapped(witness)) => witness,
                other => panic!("expected pointer-acquired source vertex, got {other:?}"),
            }
        }

        fn grid_witness(&self) -> &crate::grid_snap::GridSnapWitness {
            match self
                .drag
                .as_ref()
                .and_then(TransformDrag::grid_snap_feedback)
            {
                Some(GridSnapFeedback::Snapped(witness)) => witness,
                other => panic!("expected absolute grid witness, got {other:?}"),
            }
        }

        fn edge_witness(&self) -> &crate::edge_snap::EdgeSnapWitness {
            match self
                .drag
                .as_ref()
                .and_then(TransformDrag::edge_snap_feedback)
            {
                Some(EdgeSnapFeedback::Snapped(witness)) => witness,
                other => panic!("expected pointer-acquired source edge, got {other:?}"),
            }
        }

        fn surface_witness(&self) -> &crate::surface_snap::SurfaceSnapWitness {
            match self
                .drag
                .as_ref()
                .and_then(TransformDrag::surface_snap_feedback)
            {
                Some(SurfaceSnapFeedback::Snapped(witness)) => witness,
                other => panic!("expected pointer-acquired source surface, got {other:?}"),
            }
        }

        fn assert_edge_or_surface_target(&self, target: ObjectId, surface: bool) {
            if surface {
                let witness = self.surface_witness();
                assert_eq!(witness.object_id, target);
                assert!(witness.world_gap < 1.0e-5);
                assert!(witness.barycentric.iter().all(|weight| *weight > 0.1));
                assert!((witness.barycentric.iter().sum::<f32>() - 1.0).abs() < 1.0e-5);
                let reconstructed = witness
                    .triangle_world
                    .into_iter()
                    .zip(witness.barycentric)
                    .map(|(point, weight)| point * weight)
                    .sum::<Vec3>();
                assert!(reconstructed.distance(witness.target_world) < 1.0e-5);
            } else {
                let witness = self.edge_witness();
                assert_eq!(witness.object_id, target);
                assert!(witness.world_gap < 1.0e-5);
            }
        }
    }

    #[test]
    fn world_grid_absolute_axis_and_planes_preserve_off_grid_origins_in_all_profiles_and_projections(
    ) {
        for profile in ["3ds Max", "Blender", "Maya", "EZEE"] {
            for orthographic in [false, true] {
                for axes in [None, Some([0, 1]), Some([0, 2]), Some([1, 2])] {
                    let mut h = Harness::new(profile);
                    let initial = Transform {
                        translation: [0.13, -0.27, 0.39],
                        rotation_degrees: [7.0, 11.0, 13.0],
                        scale: [2.0, 3.0, 4.0],
                    };
                    h.scene
                        .execute(Command::Transform {
                            object_id: ObjectId(1),
                            transform: initial.clone(),
                        })
                        .unwrap();
                    h.key(if profile == "Blender" { Key::G } else { Key::W });
                    h.camera.orthographic = orthographic;
                    h.snap = SnapSettings {
                        grid_enabled: true,
                        grid_step: 0.25,
                        ..test_snap_settings()
                    };
                    if let Some(axes) = axes {
                        h.expose_plane(axes, 0);
                    }
                    let before = h.scene.summary().unwrap();
                    let journal =
                        serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap();
                    let undo = h.scene.undo_labels().len();
                    let mut expected = initial.clone();
                    let (start, displacement) = if let Some(axes) = axes {
                        let (start, basis) = h.planar_start(axes);
                        expected.translation[axes[0]] =
                            ((initial.translation[axes[0]] + 0.34) / 0.25).round() * 0.25;
                        expected.translation[axes[1]] =
                            ((initial.translation[axes[1]] - 0.46) / 0.25).round() * 0.25;
                        (start, basis[0] * 0.34 - basis[1] * 0.46)
                    } else {
                        let (start, unit) = h.drag_start();
                        expected.translation[0] = 0.5;
                        (start, unit * 0.34)
                    };
                    for _ in 0..4 {
                        h.pointer(start + displacement, None, Modifiers::NONE);
                    }
                    assert_transform_close(h.preview.as_ref().unwrap(), &expected);
                    let w = h.grid_witness();
                    assert_eq!(
                        w.dimensions,
                        axes.map_or_else(|| vec![0], |axes| axes.to_vec())
                    );
                    for axis in &w.dimensions {
                        assert!((w.world[*axis] - expected.translation[*axis]).abs() < 1.0e-5);
                    }
                    assert_eq!(h.scene.summary().unwrap(), before);
                    assert_eq!(
                        serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap(),
                        journal
                    );
                    h.pointer(
                        start + displacement,
                        Some((PointerButton::Primary, false)),
                        Modifiers::NONE,
                    );
                    assert_eq!(h.commits, 1);
                    assert_eq!(h.scene.undo_labels().len(), undo + 1);
                    assert_transform_close(
                        &h.scene.object(ObjectId(1)).unwrap().transform,
                        &expected,
                    );
                    let after = h.scene.digest().unwrap();
                    h.scene.undo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), before["digest"]);
                    h.scene.redo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), after);
                }
            }
        }
    }

    #[test]
    fn world_grid_rotated_local_component_and_shape_planes_keep_their_constraints_and_history() {
        for shape in [false, true] {
            for mode in [
                SelectionMode::Vertex,
                SelectionMode::Edge,
                SelectionMode::Face,
            ] {
                for space in [
                    ezee_core::TransformSpace::World,
                    ezee_core::TransformSpace::Local,
                ] {
                    let mut h = Harness::new("Maya");
                    h.scene
                        .execute(Command::Transform {
                            object_id: ObjectId(1),
                            transform: Transform {
                                translation: [0.13, -0.27, 0.39],
                                rotation_degrees: [10.0, 25.0, 35.0],
                                scale: [2.0, 1.0, 0.75],
                            },
                        })
                        .unwrap();
                    if shape {
                        for name in ["Grid edited shape", "Untouched target"] {
                            h.scene
                                .execute(Command::AddShapeKey {
                                    object_id: ObjectId(1),
                                    name: name.into(),
                                })
                                .unwrap();
                        }
                        h.shape_key = Some(h.scene.object(ObjectId(1)).unwrap().shape_keys[0].id);
                        h.scene
                            .execute(Command::TransformShapeKey {
                                object_id: ObjectId(1),
                                shape_key_id: h.shape_key.unwrap(),
                                targets: ezee_core::ComponentTargets {
                                    vertices: vec![
                                        ezee_core::ComponentId(5),
                                        ezee_core::ComponentId(6),
                                    ],
                                    ..Default::default()
                                },
                                transform: Transform {
                                    translation: [0.0, 0.0, 0.3],
                                    ..Default::default()
                                },
                                space: ezee_core::TransformSpace::Local,
                                pivot: None,
                            })
                            .unwrap();
                    }
                    h.component_selection(mode);
                    h.component_space = space;
                    h.tool = Action::Move;
                    h.snap = SnapSettings {
                        grid_enabled: true,
                        grid_step: 0.25,
                        ..test_snap_settings()
                    };
                    h.preview = Some(Transform {
                        translation: [0.11, -0.07, 0.09],
                        ..Default::default()
                    });
                    h.expose_plane([0, 2], 0);
                    let handle = h
                        .current_handles()
                        .into_iter()
                        .find(|handle| handle.plane_axes() == Some([0, 2]))
                        .unwrap();
                    let HandleKind::Plane { directions, .. } = handle.kind else {
                        unreachable!()
                    };
                    let before = h.scene.clone();
                    let summary = before.summary().unwrap();
                    let (start, basis) = h.planar_start([0, 2]);
                    let end = start + basis[0] * 0.34 - basis[1] * 0.46;
                    h.pointer(end, None, Modifiers::NONE);
                    let w = h.grid_witness().clone();
                    assert_eq!(w.dimensions.len(), 2);
                    for (axis, tick) in w.dimensions.iter().zip(&w.ticks) {
                        assert!((w.world[*axis] - *tick as f32 * 0.25).abs() < 0.000025);
                    }
                    let normal = directions[0].cross(directions[1]).normalize();
                    assert!((w.world - handle.origin).dot(normal).abs() < 1.0e-5);
                    let transform = h.preview.clone().unwrap();
                    assert_eq!(transform.translation[1], -0.07);
                    assert_eq!(h.scene.summary().unwrap(), summary);
                    let targets = crate::component_transform::targets(&before, mode);
                    let command = if shape {
                        Command::TransformShapeKey {
                            object_id: ObjectId(1),
                            shape_key_id: h.shape_key.unwrap(),
                            targets,
                            transform: transform.clone(),
                            space,
                            pivot: None,
                        }
                    } else {
                        Command::TransformComponents {
                            object_id: ObjectId(1),
                            targets,
                            transform: transform.clone(),
                            space,
                            pivot: None,
                        }
                    };
                    let mut expected = before.clone();
                    expected.validate().unwrap();
                    expected.execute(command).unwrap();
                    h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
                    assert_eq!(
                        h.scene.object(ObjectId(1)).unwrap(),
                        expected.object(ObjectId(1)).unwrap()
                    );
                    if shape {
                        assert_eq!(
                            h.scene.object(ObjectId(1)).unwrap().mesh,
                            before.object(ObjectId(1)).unwrap().mesh
                        );
                        assert_eq!(
                            h.scene.object(ObjectId(1)).unwrap().shape_keys[1],
                            before.object(ObjectId(1)).unwrap().shape_keys[1]
                        );
                    }
                    assert_eq!(h.commits, 1);
                    let after = h.scene.digest().unwrap();
                    h.scene.undo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), summary["digest"]);
                    h.scene.redo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), after);
                }
            }
        }
    }

    #[test]
    fn world_grid_priority_is_vertex_then_absolute_grid_then_increment_fallback() {
        let mut h = Harness::new("Blender");
        h.tool = Action::Move;
        h.camera.distance = 20.0;
        h.snap = SnapSettings {
            vertex_enabled: true,
            grid_enabled: true,
            grid_step: 0.5,
            ..test_snap_settings()
        };
        h.add_vertex_target(Vec3::new(2.37, 0.0, 0.0));
        let (start, unit) = h.drag_start();
        h.pointer(start + unit * 2.37, None, Modifiers::NONE);
        assert!((h.preview.as_ref().unwrap().translation[0] - 2.37).abs() < 1.0e-5);
        assert!(h.snap_witness().world_gap < 1.0e-5);
        assert!(h.drag.as_ref().unwrap().grid_snap_feedback().is_none());
        h.pointer(start + unit * 0.67, None, Modifiers::NONE);
        assert!((h.preview.as_ref().unwrap().translation[0] - 0.5).abs() < 1.0e-5);
        assert_eq!(h.grid_witness().ticks, [1]);
        // A near-camera end produces an offscreen grid point. The exact
        // original increment path remains the fallback rather than clamping.
        h.pointer(start + unit * 200.34, None, Modifiers::NONE);
        assert!((h.preview.as_ref().unwrap().translation[0] - 200.25).abs() < 1.0e-4);
        assert!(matches!(
            h.drag.as_ref().unwrap().grid_snap_feedback(),
            Some(GridSnapFeedback::Unavailable(_))
        ));
    }

    #[test]
    fn world_grid_rotated_local_component_and_shape_axis_solves_dominant_world_coordinate() {
        for shape in [false, true] {
            for mode in [
                SelectionMode::Vertex,
                SelectionMode::Edge,
                SelectionMode::Face,
            ] {
                for space in [
                    ezee_core::TransformSpace::World,
                    ezee_core::TransformSpace::Local,
                ] {
                    let mut h = Harness::new("Maya");
                    h.scene
                        .execute(Command::Transform {
                            object_id: ObjectId(1),
                            transform: Transform {
                                translation: [0.13, -0.27, 0.39],
                                rotation_degrees: [10.0, 25.0, 35.0],
                                scale: [2.0, 1.0, 0.75],
                            },
                        })
                        .unwrap();
                    if shape {
                        h.scene
                            .execute(Command::AddShapeKey {
                                object_id: ObjectId(1),
                                name: "Axis grid shape".into(),
                            })
                            .unwrap();
                        h.shape_key = Some(h.scene.object(ObjectId(1)).unwrap().shape_keys[0].id);
                    }
                    h.component_selection(mode);
                    h.component_space = space;
                    h.tool = Action::Move;
                    h.snap = SnapSettings {
                        grid_enabled: true,
                        grid_step: 0.25,
                        ..test_snap_settings()
                    };
                    h.preview = Some(Transform {
                        translation: [0.11, -0.07, 0.09],
                        ..Default::default()
                    });
                    let handle = h
                        .current_handles()
                        .into_iter()
                        .find(|handle| handle.axis == 0 && handle.plane_axes().is_none())
                        .unwrap();
                    let dimension = (0..3)
                        .max_by(|a, b| {
                            handle.direction[*a]
                                .abs()
                                .total_cmp(&handle.direction[*b].abs())
                        })
                        .unwrap();
                    let raw = handle.origin + handle.direction * -0.46;
                    let coordinate = (raw[dimension] / 0.25).round() * 0.25;
                    let expected_delta =
                        (coordinate - handle.origin[dimension]) / handle.direction[dimension];
                    let before = h.scene.clone();
                    let summary = before.summary().unwrap();
                    let (start, unit) = h.drag_start();
                    let end = start - unit * 0.46;
                    h.pointer(end, None, Modifiers::NONE);
                    let witness = h.grid_witness();
                    assert_eq!(witness.dimensions, [dimension]);
                    assert!((witness.world[dimension] - coordinate).abs() < 1.0e-5);
                    assert!(
                        (witness.world - handle.origin)
                            .cross(handle.direction)
                            .length()
                            < 1.0e-5
                    );
                    let transform = h.preview.clone().unwrap();
                    assert!((transform.translation[0] - (0.11 + expected_delta)).abs() < 1.0e-5);
                    assert_eq!(transform.translation[1..], [-0.07, 0.09]);
                    let targets = crate::component_transform::targets(&before, mode);
                    let command = if shape {
                        Command::TransformShapeKey {
                            object_id: ObjectId(1),
                            shape_key_id: h.shape_key.unwrap(),
                            targets,
                            transform,
                            space,
                            pivot: None,
                        }
                    } else {
                        Command::TransformComponents {
                            object_id: ObjectId(1),
                            targets,
                            transform,
                            space,
                            pivot: None,
                        }
                    };
                    let mut expected = before.clone();
                    expected.validate().unwrap();
                    expected.execute(command).unwrap();
                    assert_eq!(h.scene.summary().unwrap(), summary);
                    h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
                    assert_eq!(
                        h.scene.object(ObjectId(1)).unwrap(),
                        expected.object(ObjectId(1)).unwrap()
                    );
                    assert_eq!(h.commits, 1);
                    let after = h.scene.digest().unwrap();
                    h.scene.undo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), summary["digest"]);
                    h.scene.redo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), after);
                }
            }
        }
    }

    #[test]
    fn world_grid_auto_key_uses_evaluated_absolute_pose_and_preserves_other_keys() {
        let mut h = Harness::new("Blender");
        for (frame, translation) in [(1.0, [0.13, -0.27, 0.39]), (11.0, [2.13, 0.73, 1.39])] {
            h.scene
                .execute(Command::SetTransformKeyframe {
                    object_id: ObjectId(1),
                    keyframe: ezee_core::TransformKeyframe {
                        frame,
                        transform: Transform {
                            translation,
                            ..Default::default()
                        },
                        interpolation: ezee_core::Interpolation::Linear,
                    },
                })
                .unwrap();
        }
        h.scene.execute(Command::SetFrame { frame: 6.0 }).unwrap();
        h.auto_key = true;
        h.tool = Action::Move;
        h.snap = SnapSettings {
            grid_enabled: true,
            grid_step: 0.5,
            ..test_snap_settings()
        };
        let original = h.scene.object(ObjectId(1)).unwrap().clone();
        let mut expected = original.transform_at(6.0).unwrap();
        h.preview = Some(expected.clone());
        let before = h.scene.summary().unwrap();
        let (start, unit) = h.drag_start();
        let end = start + unit * 0.34;
        h.pointer(end, None, Modifiers::NONE);
        assert!((h.grid_witness().world.x - 1.5).abs() < 1.0e-5);
        h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
        expected.translation[0] = 1.5;
        let actual = h.scene.object(ObjectId(1)).unwrap();
        assert_eq!(actual.transform, original.transform);
        assert_eq!(actual.transform_keyframes.len(), 3);
        assert_eq!(
            actual.transform_keyframes[0],
            original.transform_keyframes[0]
        );
        assert_eq!(
            actual.transform_keyframes[2],
            original.transform_keyframes[1]
        );
        assert_transform_close(&actual.transform_at(6.0).unwrap(), &expected);
        assert_eq!(h.commits, 1);
        let after = h.scene.digest().unwrap();
        h.scene.undo().unwrap();
        assert_eq!(h.scene.digest().unwrap(), before["digest"]);
        h.scene.redo().unwrap();
        assert_eq!(h.scene.digest().unwrap(), after);
    }

    #[test]
    fn world_grid_settings_capture_and_cancellation_restore_exact_pending_drafts() {
        for cause in [
            "escape",
            "focus",
            "camera",
            "viewport",
            "frame",
            "revision",
            "project",
            "selection",
            "tool",
            "pointer",
        ] {
            let mut h = Harness::new("Maya");
            h.tool = Action::Move;
            h.snap = SnapSettings {
                grid_enabled: true,
                grid_step: 0.25,
                ..test_snap_settings()
            };
            h.preview = Some(Transform {
                translation: [0.13, -0.27, 0.39],
                ..Default::default()
            });
            let numeric = h.preview.clone();
            let (start, unit) = h.drag_start();
            h.snap.grid_enabled = false;
            h.snap.grid_step = 99.0;
            h.snap.enabled = false;
            for _ in 0..4 {
                h.pointer(start + unit * 0.34, None, Modifiers::NONE);
            }
            assert!((h.preview.as_ref().unwrap().translation[0] - 0.5).abs() < 1.0e-5);
            assert_eq!(h.grid_witness().step, 0.25);
            match cause {
                "camera" => h.camera.yaw += 0.01,
                "viewport" => h.screen_size.x += 50.0,
                "frame" => h.scene.current_frame += 1.0,
                "revision" => {
                    h.scene
                        .execute(Command::Rename {
                            object_id: ObjectId(1),
                            name: "Grid concurrent edit".into(),
                        })
                        .unwrap();
                }
                "project" => h.scene.project_id = uuid::Uuid::new_v4(),
                "selection" => {
                    h.scene.execute(Command::ClearSelection).unwrap();
                }
                "tool" => h.tool = Action::Rotate,
                _ => {}
            }
            let before = h.scene.summary().unwrap();
            let journal = serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap();
            match cause {
                "escape" => h.key(Key::Escape),
                "focus" => h.frame(vec![Event::WindowFocused(false)], Modifiers::NONE, false),
                "pointer" => h.frame(vec![Event::PointerGone], Modifiers::NONE, true),
                _ => h.pointer(start + unit * 0.34, None, Modifiers::NONE),
            }
            assert!(h.drag.is_none(), "{cause}");
            assert_eq!(
                h.preview,
                if matches!(cause, "frame" | "revision" | "project" | "selection") {
                    None
                } else {
                    numeric
                },
                "{cause}"
            );
            h.pointer(
                start + unit * 0.34,
                Some((PointerButton::Primary, false)),
                Modifiers::NONE,
            );
            assert_eq!(h.commits, 0);
            assert_eq!(h.scene.summary().unwrap(), before);
            assert_eq!(
                serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap(),
                journal
            );
        }
    }

    #[test]
    fn source_snap_priority_is_vertex_then_edge_then_surface_then_grid_then_increment() {
        for tier in ["vertex", "edge", "surface", "grid", "increment"] {
            let mut h = Harness::new("3ds Max");
            h.tool = Action::Move;
            h.camera.distance = 20.0;
            h.snap = SnapSettings {
                vertex_enabled: true,
                edge_enabled: true,
                surface_enabled: true,
                grid_enabled: tier != "increment",
                grid_step: 0.5,
                ..test_snap_settings()
            };
            let surface_target = matches!(tier, "vertex" | "edge" | "surface")
                .then(|| h.add_surface_target(Vec3::X * 2.37));
            if matches!(tier, "vertex" | "edge") {
                h.add_edge_target(Vec3::X * 2.37);
            }
            if tier == "vertex" {
                h.add_vertex_target(Vec3::X * 2.37);
            }
            let before = h.scene.summary().unwrap();
            let journal = serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap();
            let (start, unit) = h.drag_start();
            h.pointer(start + unit * 2.37, None, Modifiers::NONE);
            let drag = h.drag.as_ref().unwrap();
            if surface_target.is_some() {
                assert!(
                    drag.surface_snap
                        .as_ref()
                        .unwrap()
                        .query([2.37, 0.0, 0.0])
                        .0
                        .is_some(),
                    "{tier}: the lower-priority surface must be independently acquirable"
                );
            }
            let expected = match tier {
                "vertex" => {
                    assert!(matches!(
                        drag.vertex_snap_feedback(),
                        Some(VertexSnapFeedback::Snapped(_))
                    ));
                    assert!(drag.edge_snap_feedback().is_none());
                    assert!(drag.surface_snap_feedback().is_none());
                    assert!(drag.grid_snap_feedback().is_none());
                    2.37
                }
                "edge" => {
                    assert!(matches!(
                        drag.vertex_snap_feedback(),
                        Some(VertexSnapFeedback::Searching { .. })
                    ));
                    assert!(matches!(
                        drag.edge_snap_feedback(),
                        Some(EdgeSnapFeedback::Snapped(_))
                    ));
                    assert!(drag.grid_snap_feedback().is_none());
                    assert!(drag.surface_snap_feedback().is_none());
                    assert!((h.edge_witness().parameter - 0.5).abs() < 1.0e-4);
                    2.37
                }
                "surface" => {
                    assert!(matches!(
                        drag.vertex_snap_feedback(),
                        Some(VertexSnapFeedback::Searching { .. })
                    ));
                    assert!(matches!(
                        drag.edge_snap_feedback(),
                        Some(EdgeSnapFeedback::Searching { .. })
                    ));
                    h.assert_edge_or_surface_target(surface_target.unwrap(), true);
                    assert!(drag.grid_snap_feedback().is_none());
                    2.37
                }
                "grid" => {
                    assert!(matches!(
                        drag.edge_snap_feedback(),
                        Some(EdgeSnapFeedback::Searching { eligible: 0 })
                    ));
                    assert!(matches!(
                        drag.surface_snap_feedback(),
                        Some(SurfaceSnapFeedback::Searching { eligible: 0 })
                    ));
                    assert!(matches!(
                        drag.grid_snap_feedback(),
                        Some(GridSnapFeedback::Snapped(_))
                    ));
                    2.5
                }
                _ => {
                    assert!(drag.grid_snap_feedback().is_none());
                    assert!(matches!(
                        drag.surface_snap_feedback(),
                        Some(SurfaceSnapFeedback::Searching { eligible: 0 })
                    ));
                    2.25
                }
            };
            assert!(
                (h.preview.as_ref().unwrap().translation[0] - expected).abs() < 1.0e-5,
                "{tier}"
            );
            assert_eq!(h.commits, 0);
            assert_eq!(h.scene.summary().unwrap(), before);
            assert_eq!(
                serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap(),
                journal
            );
        }
    }

    #[test]
    fn edge_snap_axis_and_all_planes_work_in_every_profile_projection_and_one_step_history() {
        for profile in ["3ds Max", "Blender", "Maya", "EZEE"] {
            for orthographic in [false, true] {
                for axes in [None, Some([0, 1]), Some([0, 2]), Some([1, 2])] {
                    let mut h = Harness::new(profile);
                    h.key(if profile == "Blender" { Key::G } else { Key::W });
                    assert_eq!(h.tool, Action::Move);
                    h.camera.orthographic = orthographic;
                    h.camera.distance = 20.0;
                    h.snap = SnapSettings {
                        edge_enabled: true,
                        ..test_snap_settings()
                    };
                    h.preview = Some(Transform {
                        translation: [0.13, -0.27, 0.39],
                        rotation_degrees: [7.0, 11.0, 13.0],
                        scale: [2.0, 3.0, 4.0],
                    });
                    if let Some(axes) = axes {
                        h.expose_plane(axes, 0);
                    }
                    let handle = h
                        .current_handles()
                        .into_iter()
                        .find(|handle| {
                            handle.plane_axes() == axes && (axes.is_some() || handle.axis == 0)
                        })
                        .unwrap();
                    let mut delta = [0.0; 3];
                    let target_world = match handle.kind {
                        HandleKind::Axis => {
                            delta[0] = 2.37;
                            handle.origin + handle.direction * delta[0]
                        }
                        HandleKind::Plane {
                            axes, directions, ..
                        } => {
                            delta[axes[0]] = 2.37;
                            delta[axes[1]] = 1.43;
                            handle.origin + directions[0] * 2.37 + directions[1] * 1.43
                        }
                    };
                    let target = h.add_edge_target(target_world);
                    let before = h.scene.summary().unwrap();
                    let journal =
                        serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap();
                    let undo = h.scene.undo_labels().len();
                    let mut expected = h.preview.clone().unwrap();
                    for (value, delta) in expected.translation.iter_mut().zip(delta) {
                        *value += delta;
                    }
                    let (start, displacement) = if let Some(axes) = axes {
                        let (start, basis) = h.planar_start(axes);
                        (start, basis[0] * 2.37 + basis[1] * 1.43)
                    } else {
                        let (start, unit) = h.drag_start();
                        (start, unit * 2.37)
                    };
                    for _ in 0..3 {
                        h.pointer(start + displacement, None, Modifiers::NONE);
                    }
                    let witness = h.edge_witness();
                    assert_eq!(
                        (witness.object_id, witness.edge),
                        target,
                        "{profile} ortho={orthographic} {axes:?}"
                    );
                    assert!(witness.world_gap < 1.0e-5);
                    assert_transform_close(h.preview.as_ref().unwrap(), &expected);
                    assert_eq!(h.scene.summary().unwrap(), before);
                    assert_eq!(
                        serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap(),
                        journal
                    );
                    assert_eq!(h.scene.undo_labels().len(), undo);
                    h.pointer(
                        start + displacement,
                        Some((PointerButton::Primary, false)),
                        Modifiers::NONE,
                    );
                    assert_eq!(h.commits, 1);
                    assert_transform_close(
                        &h.scene.object(ObjectId(1)).unwrap().transform,
                        &expected,
                    );
                    assert_eq!(h.scene.undo_labels().len(), undo + 1);
                    let after = h.scene.digest().unwrap();
                    h.scene.undo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), before["digest"]);
                    h.scene.redo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), after);
                }
            }
        }
    }

    #[test]
    fn edge_and_surface_snap_component_world_local_and_shape_targets_preserve_authored_channel_units(
    ) {
        for surface in [false, true] {
            for shape in [false, true] {
                for mode in [
                    SelectionMode::Vertex,
                    SelectionMode::Edge,
                    SelectionMode::Face,
                ] {
                    for space in [
                        ezee_core::TransformSpace::World,
                        ezee_core::TransformSpace::Local,
                    ] {
                        let mut h = Harness::new("Maya");
                        h.scene
                            .execute(Command::Transform {
                                object_id: ObjectId(1),
                                transform: Transform {
                                    translation: [0.13, -0.27, 0.39],
                                    rotation_degrees: [10.0, 25.0, 35.0],
                                    scale: [2.0, 1.0, 0.75],
                                },
                            })
                            .unwrap();
                        if shape {
                            for name in ["Edited target", "Untouched target"] {
                                h.scene
                                    .execute(Command::AddShapeKey {
                                        object_id: ObjectId(1),
                                        name: name.into(),
                                    })
                                    .unwrap();
                            }
                            h.shape_key =
                                Some(h.scene.object(ObjectId(1)).unwrap().shape_keys[0].id);
                            h.scene
                                .execute(Command::TransformShapeKey {
                                    object_id: ObjectId(1),
                                    shape_key_id: h.shape_key.unwrap(),
                                    targets: ezee_core::ComponentTargets {
                                        vertices: vec![
                                            ezee_core::ComponentId(5),
                                            ezee_core::ComponentId(6),
                                        ],
                                        ..Default::default()
                                    },
                                    transform: Transform {
                                        translation: [0.0, 0.0, 0.3],
                                        ..Default::default()
                                    },
                                    space: ezee_core::TransformSpace::Local,
                                    pivot: None,
                                })
                                .unwrap();
                        }
                        h.component_selection(mode);
                        h.component_space = space;
                        h.tool = Action::Move;
                        h.camera.distance = 20.0;
                        h.snap = SnapSettings {
                            edge_enabled: !surface,
                            surface_enabled: surface,
                            ..test_snap_settings()
                        };
                        h.expose_plane([0, 2], 0);
                        let handle = h
                            .current_handles()
                            .into_iter()
                            .find(|handle| handle.plane_axes() == Some([0, 2]))
                            .unwrap();
                        let HandleKind::Plane { directions, .. } = handle.kind else {
                            unreachable!()
                        };
                        let target = h.add_edge_or_surface_target(
                            handle.origin + directions[0] * 2.37 + directions[1] * 1.43,
                            surface,
                        );
                        let before = h.scene.clone();
                        let summary = before.summary().unwrap();
                        let journal =
                            serde_json::to_value(before.command_log_file().unwrap()).unwrap();
                        let (start, basis) = h.planar_start([0, 2]);
                        let end = start + basis[0] * 2.37 + basis[1] * 1.43;
                        h.pointer(end, None, Modifiers::NONE);
                        h.assert_edge_or_surface_target(target, surface);
                        let transform = Transform {
                            translation: [2.37, 0.0, 1.43],
                            ..Default::default()
                        };
                        assert_transform_close(h.preview.as_ref().unwrap(), &transform);
                        assert_eq!(h.scene.summary().unwrap(), summary);
                        assert_eq!(
                            serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap(),
                            journal
                        );
                        h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
                        let targets = crate::component_transform::targets(&before, mode);
                        let command = if shape {
                            Command::TransformShapeKey {
                                object_id: ObjectId(1),
                                shape_key_id: h.shape_key.unwrap(),
                                targets,
                                transform,
                                space,
                                pivot: None,
                            }
                        } else {
                            Command::TransformComponents {
                                object_id: ObjectId(1),
                                targets,
                                transform,
                                space,
                                pivot: None,
                            }
                        };
                        let mut expected = before.clone();
                        expected.validate().unwrap();
                        expected.execute(command).unwrap();
                        // Float comparisons on mesh coordinates should allow the
                        // pointer projection's final f32 rounding, not ID changes.
                        let actual = h.scene.object(ObjectId(1)).unwrap();
                        let wanted = expected.object(ObjectId(1)).unwrap();
                        assert_eq!(actual.transform, wanted.transform);
                        assert_eq!(actual.mesh.vertices.len(), wanted.mesh.vertices.len());
                        for (a, b) in actual.mesh.vertices.iter().zip(&wanted.mesh.vertices) {
                            assert_eq!(a.id, b.id);
                            assert!(
                                Vec3::from(a.position).distance(Vec3::from(b.position)) < 1.0e-5
                            );
                        }
                        if shape {
                            assert_eq!(actual.mesh, before.object(ObjectId(1)).unwrap().mesh);
                            assert_eq!(
                                actual.shape_keys[1],
                                before.object(ObjectId(1)).unwrap().shape_keys[1]
                            );
                            for (a, b) in actual.shape_keys[0]
                                .vertices
                                .iter()
                                .zip(&wanted.shape_keys[0].vertices)
                            {
                                assert_eq!(a.vertex_id, b.vertex_id);
                                assert!(
                                    Vec3::from(a.position).distance(Vec3::from(b.position))
                                        < 1.0e-5
                                );
                            }
                        }
                        assert_eq!(h.commits, 1);
                        let after = h.scene.digest().unwrap();
                        h.scene.undo().unwrap();
                        assert_eq!(h.scene.digest().unwrap(), summary["digest"]);
                        h.scene.redo().unwrap();
                        assert_eq!(h.scene.digest().unwrap(), after);
                    }
                }
            }
        }
    }

    #[test]
    fn edge_and_surface_snap_auto_key_keep_base_other_keys_and_evaluated_drag_origin() {
        for surface in [false, true] {
            let mut h = Harness::new("Blender");
            for (frame, translation) in [(1.0, [0.13, -0.27, 0.39]), (11.0, [2.13, 0.73, 1.39])] {
                h.scene
                    .execute(Command::SetTransformKeyframe {
                        object_id: ObjectId(1),
                        keyframe: ezee_core::TransformKeyframe {
                            frame,
                            transform: Transform {
                                translation,
                                rotation_degrees: [10.0, 25.0, 35.0],
                                scale: [2.0, 1.0, 0.75],
                            },
                            interpolation: ezee_core::Interpolation::Linear,
                        },
                    })
                    .unwrap();
            }
            h.scene.execute(Command::SetFrame { frame: 6.0 }).unwrap();
            h.auto_key = true;
            h.tool = Action::Move;
            h.camera.distance = 20.0;
            h.snap = SnapSettings {
                edge_enabled: !surface,
                surface_enabled: surface,
                ..test_snap_settings()
            };
            let original = h.scene.object(ObjectId(1)).unwrap().clone();
            let mut expected = original.transform_at(6.0).unwrap();
            h.preview = Some(expected.clone());
            let handle = h
                .current_handles()
                .into_iter()
                .find(|handle| handle.axis == 0 && handle.plane_axes().is_none())
                .unwrap();
            let target =
                h.add_edge_or_surface_target(handle.origin + handle.direction * 2.37, surface);
            let before = h.scene.summary().unwrap();
            let (start, unit) = h.drag_start();
            h.pointer(start + unit * 2.37, None, Modifiers::NONE);
            h.assert_edge_or_surface_target(target, surface);
            h.pointer(
                start + unit * 2.37,
                Some((PointerButton::Primary, false)),
                Modifiers::NONE,
            );
            expected.translation[0] += 2.37;
            let actual = h.scene.object(ObjectId(1)).unwrap();
            assert_eq!(actual.transform, original.transform);
            assert_eq!(actual.transform_keyframes.len(), 3);
            assert_eq!(
                actual.transform_keyframes[0],
                original.transform_keyframes[0]
            );
            assert_eq!(
                actual.transform_keyframes[2],
                original.transform_keyframes[1]
            );
            assert_transform_close(&actual.transform_at(6.0).unwrap(), &expected);
            assert_eq!(h.commits, 1);
            let after = h.scene.digest().unwrap();
            h.scene.undo().unwrap();
            assert_eq!(h.scene.digest().unwrap(), before["digest"]);
            h.scene.redo().unwrap();
            assert_eq!(h.scene.digest().unwrap(), after);
        }
    }

    #[test]
    fn edge_and_surface_snap_off_or_no_candidate_preserve_increment_path_and_capture_settings() {
        for surface in [false, true] {
            for enabled in [false, true] {
                let mut h = Harness::new("3ds Max");
                h.tool = Action::Move;
                h.snap = SnapSettings {
                    edge_enabled: enabled && !surface,
                    surface_enabled: enabled && surface,
                    ..test_snap_settings()
                };
                let (start, unit) = h.drag_start();
                h.pointer(start + unit * 0.34, None, Modifiers::NONE);
                assert!((h.preview.as_ref().unwrap().translation[0] - 0.25).abs() < 1.0e-5);
                if enabled {
                    let drag = h.drag.as_ref().unwrap();
                    if surface {
                        assert!(matches!(
                            drag.surface_snap_feedback(),
                            Some(SurfaceSnapFeedback::Searching { eligible: 0 })
                        ));
                    } else {
                        assert!(matches!(
                            drag.edge_snap_feedback(),
                            Some(EdgeSnapFeedback::Searching { eligible: 0 })
                        ));
                    }
                }
            }
            let mut h = Harness::new("3ds Max");
            h.tool = Action::Move;
            h.camera.distance = 20.0;
            h.snap = SnapSettings {
                edge_enabled: !surface,
                surface_enabled: surface,
                ..test_snap_settings()
            };
            let target = h.add_edge_or_surface_target(Vec3::new(2.37, 0.0, 0.0), surface);
            let captured_settings = h.snap.normalized();
            let (start, unit) = h.drag_start();
            h.snap.edge_enabled = false;
            h.snap.edge_radius = 2.0;
            h.snap.surface_enabled = false;
            h.snap.surface_radius = 2.0;
            h.snap.enabled = false;
            h.snap.move_increment = 99.0;
            for _ in 0..5 {
                h.pointer(start + unit * 2.37, None, Modifiers::NONE);
            }
            assert_eq!(h.drag.as_ref().unwrap().snap, captured_settings);
            assert!((h.preview.as_ref().unwrap().translation[0] - 2.37).abs() < 1.0e-5);
            h.assert_edge_or_surface_target(target, surface);
        }
    }

    #[test]
    fn edge_and_surface_snap_cancellation_keep_exact_drafts_only_while_source_identity_matches() {
        for surface in [false, true] {
            for cause in [
                "escape",
                "focus",
                "camera",
                "viewport",
                "frame",
                "revision",
                "project",
                "selection",
                "tool",
                "pointer",
            ] {
                let mut h = Harness::new("Maya");
                h.tool = Action::Move;
                h.camera.distance = 20.0;
                h.snap = SnapSettings {
                    edge_enabled: !surface,
                    surface_enabled: surface,
                    ..test_snap_settings()
                };
                h.preview = Some(Transform {
                    translation: [0.13, -0.27, 0.39],
                    ..Default::default()
                });
                let target = h.add_edge_or_surface_target(Vec3::new(2.5, -0.27, 0.39), surface);
                let numeric = h.preview.clone();
                let (start, unit) = h.drag_start();
                h.pointer(start + unit * 2.37, None, Modifiers::NONE);
                h.assert_edge_or_surface_target(target, surface);
                match cause {
                    "camera" => h.camera.yaw += 0.01,
                    "viewport" => h.screen_size.x += 50.0,
                    "frame" => h.scene.current_frame += 1.0,
                    "revision" => {
                        h.scene
                            .execute(Command::Rename {
                                object_id: ObjectId(1),
                                name: "Concurrent source edit".into(),
                            })
                            .unwrap();
                    }
                    "project" => h.scene.project_id = uuid::Uuid::new_v4(),
                    "selection" => {
                        h.scene
                            .execute(Command::SelectObject { id: ObjectId(2) })
                            .unwrap();
                    }
                    "tool" => h.tool = Action::Rotate,
                    _ => {}
                }
                let before = h.scene.summary().unwrap();
                let journal = serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap();
                match cause {
                    "escape" => h.key(Key::Escape),
                    "focus" => h.frame(vec![Event::WindowFocused(false)], Modifiers::NONE, false),
                    "pointer" => h.frame(vec![Event::PointerGone], Modifiers::NONE, true),
                    _ => h.pointer(start + unit * 2.37, None, Modifiers::NONE),
                }
                assert!(h.drag.is_none(), "{cause}");
                assert_eq!(
                    h.preview,
                    if matches!(cause, "frame" | "revision" | "project" | "selection") {
                        None
                    } else {
                        numeric
                    },
                    "{cause}"
                );
                h.pointer(
                    start + unit * 2.37,
                    Some((PointerButton::Primary, false)),
                    Modifiers::NONE,
                );
                assert_eq!(h.commits, 0, "{cause}");
                assert_eq!(h.scene.summary().unwrap(), before);
                assert_eq!(
                    serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap(),
                    journal
                );
            }
        }
    }

    #[test]
    fn vertex_snap_axis_and_all_planes_work_in_every_profile_projection_and_one_step_history() {
        for profile in ["3ds Max", "Blender", "Maya", "EZEE"] {
            for orthographic in [false, true] {
                for axes in [None, Some([0, 1]), Some([0, 2]), Some([1, 2])] {
                    let mut h = Harness::new(profile);
                    h.key(if profile == "Blender" { Key::G } else { Key::W });
                    assert_eq!(h.tool, Action::Move);
                    h.camera.orthographic = orthographic;
                    h.camera.distance = 20.0;
                    h.snap = SnapSettings {
                        vertex_enabled: true,
                        ..test_snap_settings()
                    };
                    h.preview = Some(Transform {
                        translation: [0.13, -0.27, 0.39],
                        rotation_degrees: [7.0, 11.0, 13.0],
                        scale: [2.0, 3.0, 4.0],
                    });
                    if let Some(axes) = axes {
                        h.expose_plane(axes, 0);
                    }
                    let handle = h
                        .current_handles()
                        .into_iter()
                        .find(|handle| {
                            handle.plane_axes() == axes && (axes.is_some() || handle.axis == 0)
                        })
                        .unwrap();
                    let mut delta = [0.0; 3];
                    let target_world = match handle.kind {
                        HandleKind::Axis => {
                            delta[0] = 2.37;
                            handle.origin + handle.direction * delta[0]
                        }
                        HandleKind::Plane {
                            axes, directions, ..
                        } => {
                            delta[axes[0]] = 2.37;
                            delta[axes[1]] = 1.43;
                            handle.origin + directions[0] * 2.37 + directions[1] * 1.43
                        }
                    };
                    let target = h.add_vertex_target(target_world);
                    let before = h.scene.summary().unwrap();
                    let journal =
                        serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap();
                    let undo = h.scene.undo_labels().len();
                    let mut expected = h.preview.clone().unwrap();
                    for (value, delta) in expected.translation.iter_mut().zip(delta) {
                        *value += delta;
                    }
                    let (start, displacement) = if let Some(axes) = axes {
                        let (start, basis) = h.planar_start(axes);
                        (start, basis[0] * 2.37 + basis[1] * 1.43)
                    } else {
                        let (start, unit) = h.drag_start();
                        (start, unit * 2.37)
                    };
                    for _ in 0..3 {
                        h.pointer(start + displacement, None, Modifiers::NONE);
                    }
                    let witness = h.snap_witness();
                    assert_eq!(
                        (witness.object_id, witness.vertex_id),
                        target,
                        "{profile} ortho={orthographic} {axes:?}"
                    );
                    assert!(witness.world_gap < 1.0e-5);
                    assert_transform_close(h.preview.as_ref().unwrap(), &expected);
                    assert_eq!(h.scene.summary().unwrap(), before);
                    assert_eq!(
                        serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap(),
                        journal
                    );
                    assert_eq!(h.scene.undo_labels().len(), undo);
                    h.pointer(
                        start + displacement,
                        Some((PointerButton::Primary, false)),
                        Modifiers::NONE,
                    );
                    assert_eq!(h.commits, 1);
                    assert_transform_close(
                        &h.scene.object(ObjectId(1)).unwrap().transform,
                        &expected,
                    );
                    assert_eq!(h.scene.undo_labels().len(), undo + 1);
                    let after = h.scene.digest().unwrap();
                    h.scene.undo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), before["digest"]);
                    h.scene.redo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), after);
                }
            }
        }
    }

    #[test]
    fn vertex_snap_component_world_local_and_shape_targets_preserve_authored_channel_units() {
        for shape in [false, true] {
            for mode in [
                SelectionMode::Vertex,
                SelectionMode::Edge,
                SelectionMode::Face,
            ] {
                for space in [
                    ezee_core::TransformSpace::World,
                    ezee_core::TransformSpace::Local,
                ] {
                    let mut h = Harness::new("Maya");
                    h.scene
                        .execute(Command::Transform {
                            object_id: ObjectId(1),
                            transform: Transform {
                                translation: [0.13, -0.27, 0.39],
                                rotation_degrees: [10.0, 25.0, 35.0],
                                scale: [2.0, 1.0, 0.75],
                            },
                        })
                        .unwrap();
                    if shape {
                        for name in ["Edited target", "Untouched target"] {
                            h.scene
                                .execute(Command::AddShapeKey {
                                    object_id: ObjectId(1),
                                    name: name.into(),
                                })
                                .unwrap();
                        }
                        h.shape_key = Some(h.scene.object(ObjectId(1)).unwrap().shape_keys[0].id);
                        h.scene
                            .execute(Command::TransformShapeKey {
                                object_id: ObjectId(1),
                                shape_key_id: h.shape_key.unwrap(),
                                targets: ezee_core::ComponentTargets {
                                    vertices: vec![
                                        ezee_core::ComponentId(5),
                                        ezee_core::ComponentId(6),
                                    ],
                                    ..Default::default()
                                },
                                transform: Transform {
                                    translation: [0.0, 0.0, 0.3],
                                    ..Default::default()
                                },
                                space: ezee_core::TransformSpace::Local,
                                pivot: None,
                            })
                            .unwrap();
                    }
                    h.component_selection(mode);
                    h.component_space = space;
                    h.tool = Action::Move;
                    h.camera.distance = 20.0;
                    h.snap = SnapSettings {
                        vertex_enabled: true,
                        ..test_snap_settings()
                    };
                    h.expose_plane([0, 2], 0);
                    let handle = h
                        .current_handles()
                        .into_iter()
                        .find(|handle| handle.plane_axes() == Some([0, 2]))
                        .unwrap();
                    let HandleKind::Plane { directions, .. } = handle.kind else {
                        unreachable!()
                    };
                    let target = h.add_vertex_target(
                        handle.origin + directions[0] * 2.37 + directions[1] * 1.43,
                    );
                    let before = h.scene.clone();
                    let summary = before.summary().unwrap();
                    let journal = serde_json::to_value(before.command_log_file().unwrap()).unwrap();
                    let (start, basis) = h.planar_start([0, 2]);
                    let end = start + basis[0] * 2.37 + basis[1] * 1.43;
                    h.pointer(end, None, Modifiers::NONE);
                    assert_eq!(
                        (h.snap_witness().object_id, h.snap_witness().vertex_id),
                        target
                    );
                    let transform = Transform {
                        translation: [2.37, 0.0, 1.43],
                        ..Default::default()
                    };
                    assert_transform_close(h.preview.as_ref().unwrap(), &transform);
                    assert_eq!(h.scene.summary().unwrap(), summary);
                    assert_eq!(
                        serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap(),
                        journal
                    );
                    h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
                    let targets = crate::component_transform::targets(&before, mode);
                    let command = if shape {
                        Command::TransformShapeKey {
                            object_id: ObjectId(1),
                            shape_key_id: h.shape_key.unwrap(),
                            targets,
                            transform,
                            space,
                            pivot: None,
                        }
                    } else {
                        Command::TransformComponents {
                            object_id: ObjectId(1),
                            targets,
                            transform,
                            space,
                            pivot: None,
                        }
                    };
                    let mut expected = before.clone();
                    expected.validate().unwrap();
                    expected.execute(command).unwrap();
                    // Float comparisons on mesh coordinates should allow the
                    // pointer projection's final f32 rounding, not ID changes.
                    let actual = h.scene.object(ObjectId(1)).unwrap();
                    let wanted = expected.object(ObjectId(1)).unwrap();
                    assert_eq!(actual.transform, wanted.transform);
                    assert_eq!(actual.mesh.vertices.len(), wanted.mesh.vertices.len());
                    for (a, b) in actual.mesh.vertices.iter().zip(&wanted.mesh.vertices) {
                        assert_eq!(a.id, b.id);
                        assert!(Vec3::from(a.position).distance(Vec3::from(b.position)) < 1.0e-5);
                    }
                    if shape {
                        assert_eq!(actual.mesh, before.object(ObjectId(1)).unwrap().mesh);
                        assert_eq!(
                            actual.shape_keys[1],
                            before.object(ObjectId(1)).unwrap().shape_keys[1]
                        );
                        for (a, b) in actual.shape_keys[0]
                            .vertices
                            .iter()
                            .zip(&wanted.shape_keys[0].vertices)
                        {
                            assert_eq!(a.vertex_id, b.vertex_id);
                            assert!(
                                Vec3::from(a.position).distance(Vec3::from(b.position)) < 1.0e-5
                            );
                        }
                    }
                    assert_eq!(h.commits, 1);
                    let after = h.scene.digest().unwrap();
                    h.scene.undo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), summary["digest"]);
                    h.scene.redo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), after);
                }
            }
        }
    }

    #[test]
    fn vertex_snap_auto_key_keeps_base_other_keys_and_evaluated_drag_origin() {
        let mut h = Harness::new("Blender");
        for (frame, translation) in [(1.0, [0.13, -0.27, 0.39]), (11.0, [2.13, 0.73, 1.39])] {
            h.scene
                .execute(Command::SetTransformKeyframe {
                    object_id: ObjectId(1),
                    keyframe: ezee_core::TransformKeyframe {
                        frame,
                        transform: Transform {
                            translation,
                            ..Default::default()
                        },
                        interpolation: ezee_core::Interpolation::Linear,
                    },
                })
                .unwrap();
        }
        h.scene.execute(Command::SetFrame { frame: 6.0 }).unwrap();
        h.auto_key = true;
        h.tool = Action::Move;
        h.camera.distance = 20.0;
        h.snap = SnapSettings {
            vertex_enabled: true,
            ..test_snap_settings()
        };
        let original = h.scene.object(ObjectId(1)).unwrap().clone();
        let mut expected = original.transform_at(6.0).unwrap();
        h.preview = Some(expected.clone());
        let handle = h
            .current_handles()
            .into_iter()
            .find(|handle| handle.axis == 0 && handle.plane_axes().is_none())
            .unwrap();
        let target = h.add_vertex_target(handle.origin + handle.direction * 2.37);
        let before = h.scene.summary().unwrap();
        let (start, unit) = h.drag_start();
        h.pointer(start + unit * 2.37, None, Modifiers::NONE);
        assert_eq!(
            (h.snap_witness().object_id, h.snap_witness().vertex_id),
            target
        );
        h.pointer(
            start + unit * 2.37,
            Some((PointerButton::Primary, false)),
            Modifiers::NONE,
        );
        expected.translation[0] += 2.37;
        let actual = h.scene.object(ObjectId(1)).unwrap();
        assert_eq!(actual.transform, original.transform);
        assert_eq!(actual.transform_keyframes.len(), 3);
        assert_eq!(
            actual.transform_keyframes[0],
            original.transform_keyframes[0]
        );
        assert_eq!(
            actual.transform_keyframes[2],
            original.transform_keyframes[1]
        );
        assert_transform_close(&actual.transform_at(6.0).unwrap(), &expected);
        assert_eq!(h.commits, 1);
        let after = h.scene.digest().unwrap();
        h.scene.undo().unwrap();
        assert_eq!(h.scene.digest().unwrap(), before["digest"]);
        h.scene.redo().unwrap();
        assert_eq!(h.scene.digest().unwrap(), after);
    }

    #[test]
    fn vertex_snap_off_or_no_candidate_preserves_increment_path_and_settings_are_captured() {
        for enabled in [false, true] {
            let mut h = Harness::new("3ds Max");
            h.tool = Action::Move;
            h.snap = SnapSettings {
                vertex_enabled: enabled,
                ..test_snap_settings()
            };
            let (start, unit) = h.drag_start();
            h.pointer(start + unit * 0.34, None, Modifiers::NONE);
            assert!((h.preview.as_ref().unwrap().translation[0] - 0.25).abs() < 1.0e-5);
            if enabled {
                assert!(matches!(
                    h.drag.as_ref().unwrap().vertex_snap_feedback(),
                    Some(VertexSnapFeedback::Searching { eligible: 0 })
                ));
            }
        }
        let mut h = Harness::new("3ds Max");
        h.tool = Action::Move;
        h.camera.distance = 20.0;
        h.snap = SnapSettings {
            vertex_enabled: true,
            ..test_snap_settings()
        };
        h.add_vertex_target(Vec3::new(2.37, 0.0, 0.0));
        let (start, unit) = h.drag_start();
        h.snap.vertex_enabled = false;
        h.snap.vertex_radius = 2.0;
        h.snap.enabled = false;
        h.snap.move_increment = 99.0;
        for _ in 0..5 {
            h.pointer(start + unit * 2.37, None, Modifiers::NONE);
        }
        assert!((h.preview.as_ref().unwrap().translation[0] - 2.37).abs() < 1.0e-5);
        assert!(h.snap_witness().world_gap < 1.0e-5);
    }

    #[test]
    fn vertex_snap_cancellation_keeps_exact_drafts_only_while_source_identity_matches() {
        for cause in [
            "escape",
            "focus",
            "camera",
            "viewport",
            "frame",
            "revision",
            "project",
            "selection",
            "tool",
            "pointer",
        ] {
            let mut h = Harness::new("Maya");
            h.tool = Action::Move;
            h.camera.distance = 20.0;
            h.snap = SnapSettings {
                vertex_enabled: true,
                ..test_snap_settings()
            };
            h.preview = Some(Transform {
                translation: [0.13, -0.27, 0.39],
                ..Default::default()
            });
            h.add_vertex_target(Vec3::new(2.5, -0.27, 0.39));
            let numeric = h.preview.clone();
            let (start, unit) = h.drag_start();
            h.pointer(start + unit * 2.37, None, Modifiers::NONE);
            let _ = h.snap_witness();
            match cause {
                "camera" => h.camera.yaw += 0.01,
                "viewport" => h.screen_size.x += 50.0,
                "frame" => h.scene.current_frame += 1.0,
                "revision" => {
                    h.scene
                        .execute(Command::Rename {
                            object_id: ObjectId(1),
                            name: "Concurrent source edit".into(),
                        })
                        .unwrap();
                }
                "project" => h.scene.project_id = uuid::Uuid::new_v4(),
                "selection" => {
                    h.scene
                        .execute(Command::SelectObject { id: ObjectId(2) })
                        .unwrap();
                }
                "tool" => h.tool = Action::Rotate,
                _ => {}
            }
            let before = h.scene.summary().unwrap();
            let journal = serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap();
            match cause {
                "escape" => h.key(Key::Escape),
                "focus" => h.frame(vec![Event::WindowFocused(false)], Modifiers::NONE, false),
                "pointer" => h.frame(vec![Event::PointerGone], Modifiers::NONE, true),
                _ => h.pointer(start + unit * 2.37, None, Modifiers::NONE),
            }
            assert!(h.drag.is_none(), "{cause}");
            assert_eq!(
                h.preview,
                if matches!(cause, "frame" | "revision" | "project" | "selection") {
                    None
                } else {
                    numeric
                },
                "{cause}"
            );
            h.pointer(
                start + unit * 2.37,
                Some((PointerButton::Primary, false)),
                Modifiers::NONE,
            );
            assert_eq!(h.commits, 0, "{cause}");
            assert_eq!(h.scene.summary().unwrap(), before);
            assert_eq!(
                serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap(),
                journal
            );
        }
    }

    #[test]
    fn planar_object_drags_preserve_the_third_channel_in_all_profiles_and_projections() {
        for profile in ["3ds Max", "Blender", "Maya", "EZEE"] {
            for orthographic in [false, true] {
                for orientation in 0..2 {
                    for axes in [[0, 1], [0, 2], [1, 2]] {
                        let mut h = Harness::new(profile);
                        let initial = Transform {
                            translation: [0.13, -0.27, 0.39],
                            rotation_degrees: [7.0, 11.0, 13.0],
                            scale: [2.0, 3.0, 4.0],
                        };
                        h.scene
                            .execute(Command::Transform {
                                object_id: ObjectId(1),
                                transform: initial.clone(),
                            })
                            .unwrap();
                        h.key(if profile == "Blender" { Key::G } else { Key::W });
                        h.camera.orthographic = orthographic;
                        h.expose_plane(axes, orientation);
                        let before = h.scene.summary().unwrap();
                        let journal =
                            serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap();
                        let (start, basis) = h.planar_start(axes);
                        let delta = basis[0] * 0.34 + basis[1] * -0.46;
                        for factor in [0.2, 1.6, -0.8, 1.0] {
                            h.pointer(start + delta * factor, None, Modifiers::NONE);
                        }
                        let mut expected = initial.clone();
                        expected.translation[axes[0]] += 0.34;
                        expected.translation[axes[1]] -= 0.46;
                        assert_transform_close(h.preview.as_ref().unwrap(), &expected);
                        assert_eq!(h.scene.summary().unwrap(), before);
                        assert_eq!(
                            serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap(),
                            journal
                        );
                        h.pointer(
                            start + delta,
                            Some((PointerButton::Primary, false)),
                            Modifiers::NONE,
                        );
                        assert_eq!(h.commits, 1, "{profile} ortho={orthographic} {axes:?}");
                        assert_transform_close(
                            &h.scene.object(ObjectId(1)).unwrap().transform,
                            &expected,
                        );
                        assert_eq!(h.scene.revision, before["revision"].as_u64().unwrap() + 1);
                        let after = h.scene.digest().unwrap();
                        h.scene.undo().unwrap();
                        assert_eq!(h.scene.digest().unwrap(), before["digest"]);
                        h.scene.redo().unwrap();
                        assert_eq!(h.scene.digest().unwrap(), after);
                    }
                }
            }
        }
    }

    #[test]
    fn planar_components_snap_both_world_and_scaled_local_channels_in_every_mode() {
        use ezee_core::TransformSpace;
        for profile in ["3ds Max", "Blender", "Maya", "EZEE"] {
            for space in [TransformSpace::World, TransformSpace::Local] {
                for mode in [
                    SelectionMode::Vertex,
                    SelectionMode::Edge,
                    SelectionMode::Face,
                ] {
                    for axes in [[0, 1], [0, 2], [1, 2]] {
                        let mut h = Harness::new(profile);
                        h.scene
                            .execute(Command::Transform {
                                object_id: ObjectId(1),
                                transform: Transform {
                                    translation: [0.15, 0.25, -0.3],
                                    rotation_degrees: [10.0, 25.0, 35.0],
                                    scale: [2.0, 1.0, 0.75],
                                },
                            })
                            .unwrap();
                        h.component_selection(mode);
                        h.component_space = space;
                        h.snap = test_snap_settings();
                        h.tool = Action::Move;
                        h.preview = Some(Transform {
                            translation: [0.13, -0.07, 0.11],
                            ..Default::default()
                        });
                        h.expose_plane(axes, 0);
                        let before = h.scene.clone();
                        let before_summary = h.scene.summary().unwrap();
                        let before_selection = h.scene.selection().clone();
                        let (start, basis) = h.planar_start(axes);
                        let delta = basis[0] * 0.34 + basis[1] * -0.46;
                        let mut transform = Transform {
                            translation: [0.13, -0.07, 0.11],
                            ..Default::default()
                        };
                        transform.translation[axes[0]] += 0.25;
                        transform.translation[axes[1]] -= 0.5;
                        h.pointer(start + delta, None, Modifiers::NONE);
                        assert_transform_close(h.preview.as_ref().unwrap(), &transform);
                        assert_eq!(h.scene.summary().unwrap(), before_summary);
                        h.pointer(
                            start + delta,
                            Some((PointerButton::Primary, false)),
                            Modifiers::NONE,
                        );
                        let mut expected = before;
                        expected.validate().unwrap();
                        expected
                            .execute(Command::TransformComponents {
                                object_id: ObjectId(1),
                                targets: crate::component_transform::targets(&expected, mode),
                                transform,
                                space,
                                pivot: None,
                            })
                            .unwrap();
                        let actual = h.scene.object(ObjectId(1)).unwrap();
                        let expected = expected.object(ObjectId(1)).unwrap();
                        assert_eq!(actual.mesh.faces, expected.mesh.faces);
                        assert_eq!(actual.transform, expected.transform);
                        for (actual, expected) in
                            actual.mesh.vertices.iter().zip(&expected.mesh.vertices)
                        {
                            assert_eq!(actual.id, expected.id);
                            assert!(
                                Vec3::from(actual.position).distance(Vec3::from(expected.position))
                                    < 1.0e-5,
                                "{profile} {space:?} {mode:?} {axes:?}"
                            );
                        }
                        assert_eq!(h.commits, 1);
                        assert_eq!(h.scene.selection(), &before_selection);
                        let after = h.scene.digest().unwrap();
                        h.scene.undo().unwrap();
                        assert_eq!(h.scene.digest().unwrap(), before_summary["digest"]);
                        h.scene.redo().unwrap();
                        assert_eq!(h.scene.digest().unwrap(), after);
                    }
                }
            }
        }
    }

    #[test]
    fn planar_shape_targets_preserve_basis_other_targets_and_one_step_history() {
        for space in [
            ezee_core::TransformSpace::World,
            ezee_core::TransformSpace::Local,
        ] {
            let mut h = Harness::new("Maya");
            h.scene
                .execute(Command::Transform {
                    object_id: ObjectId(1),
                    transform: Transform {
                        rotation_degrees: [10.0, 25.0, 35.0],
                        scale: [2.0, 1.0, 0.75],
                        ..Default::default()
                    },
                })
                .unwrap();
            for name in ["Edited target", "Untouched target"] {
                h.scene
                    .execute(Command::AddShapeKey {
                        object_id: ObjectId(1),
                        name: name.into(),
                    })
                    .unwrap();
            }
            h.shape_key = Some(h.scene.object(ObjectId(1)).unwrap().shape_keys[0].id);
            h.component_selection(SelectionMode::Face);
            h.component_space = space;
            h.tool = Action::Move;
            h.snap = test_snap_settings();
            h.expose_plane([0, 2], 0);
            let before = h.scene.clone();
            let summary = before.summary().unwrap();
            let (start, basis) = h.planar_start([0, 2]);
            let end = start + basis[0] * 0.34 + basis[1] * -0.46;
            assert_eq!(h.scene.summary().unwrap(), summary);
            h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
            let mut expected = before.clone();
            expected.validate().unwrap();
            expected
                .execute(Command::TransformShapeKey {
                    object_id: ObjectId(1),
                    shape_key_id: h.shape_key.unwrap(),
                    targets: crate::component_transform::targets(&expected, h.mode),
                    transform: Transform {
                        translation: [0.25, 0.0, -0.5],
                        ..Default::default()
                    },
                    space,
                    pivot: None,
                })
                .unwrap();
            let actual = h.scene.object(ObjectId(1)).unwrap();
            assert_eq!(actual, expected.object(ObjectId(1)).unwrap());
            assert_eq!(actual.mesh, before.object(ObjectId(1)).unwrap().mesh);
            assert_eq!(
                actual.shape_keys[1],
                before.object(ObjectId(1)).unwrap().shape_keys[1]
            );
            assert_eq!(h.commits, 1);
            let after = h.scene.digest().unwrap();
            h.scene.undo().unwrap();
            assert_eq!(h.scene.digest().unwrap(), summary["digest"]);
            h.scene.redo().unwrap();
            assert_eq!(h.scene.digest().unwrap(), after);
        }
    }

    #[test]
    fn planar_auto_key_starts_from_evaluated_pose_and_keeps_base_and_other_keys() {
        let mut h = Harness::new("Blender");
        for (frame, translation) in [(1.0, [0.13, -0.27, 0.39]), (11.0, [2.13, 0.73, 1.39])] {
            h.scene
                .execute(Command::SetTransformKeyframe {
                    object_id: ObjectId(1),
                    keyframe: ezee_core::TransformKeyframe {
                        frame,
                        transform: Transform {
                            translation,
                            ..Default::default()
                        },
                        interpolation: ezee_core::Interpolation::Linear,
                    },
                })
                .unwrap();
        }
        h.scene.execute(Command::SetFrame { frame: 6.0 }).unwrap();
        h.auto_key = true;
        h.snap = test_snap_settings();
        h.tool = Action::Move;
        let original = h.scene.object(ObjectId(1)).unwrap().clone();
        let mut expected = original.transform_at(6.0).unwrap();
        h.preview = Some(expected.clone());
        h.expose_plane([0, 2], 0);
        let before = h.scene.summary().unwrap();
        let (start, basis) = h.planar_start([0, 2]);
        let end = start + basis[0] * 0.34 + basis[1] * -0.46;
        h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
        expected.translation[0] += 0.25;
        expected.translation[2] -= 0.5;
        let edited = h.scene.object(ObjectId(1)).unwrap();
        assert_eq!(edited.transform, original.transform);
        assert_eq!(edited.transform_keyframes.len(), 3);
        assert_eq!(
            edited.transform_keyframes[0],
            original.transform_keyframes[0]
        );
        assert_eq!(
            edited.transform_keyframes[2],
            original.transform_keyframes[1]
        );
        assert_transform_close(&edited.transform_at(6.0).unwrap(), &expected);
        assert_eq!(h.commits, 1);
        let after = h.scene.digest().unwrap();
        h.scene.undo().unwrap();
        assert_eq!(h.scene.digest().unwrap(), before["digest"]);
        h.scene.redo().unwrap();
        assert_eq!(h.scene.digest().unwrap(), after);
    }

    #[test]
    fn planar_cancellation_restores_exact_drafts_only_for_the_same_source() {
        for component in [false, true] {
            for cause in [
                "escape",
                "focus",
                "zero",
                "tool",
                "mode",
                "project",
                "revision",
                "selection",
                "frame",
                "pointer",
                "orientation",
            ] {
                if !component && cause == "orientation" {
                    continue;
                }
                let mut h = Harness::new("Maya");
                h.scene
                    .execute(Command::Transform {
                        object_id: ObjectId(1),
                        transform: Transform {
                            rotation_degrees: [10.0, 25.0, 35.0],
                            scale: [2.0, 1.0, 0.75],
                            ..Default::default()
                        },
                    })
                    .unwrap();
                if component {
                    h.component_selection(SelectionMode::Face);
                }
                h.tool = Action::Move;
                h.snap = test_snap_settings();
                h.preview = Some(Transform {
                    translation: [0.13, -0.07, 0.11],
                    ..Default::default()
                });
                h.expose_plane([0, 2], 0);
                let numeric = h.preview.clone();
                let (start, basis) = h.planar_start([0, 2]);
                let delta = basis[0] * 0.34 + basis[1] * -0.46;
                let stale = matches!(cause, "project" | "revision" | "selection" | "frame");
                match cause {
                    "project" => h.scene.project_id = uuid::Uuid::new_v4(),
                    "revision" => {
                        h.scene
                            .execute(Command::Rename {
                                object_id: ObjectId(1),
                                name: "Concurrent edit".into(),
                            })
                            .unwrap();
                    }
                    "selection" => {
                        h.scene
                            .execute(Command::SelectVertices {
                                object_id: ObjectId(1),
                                vertex_ids: vec![ezee_core::ComponentId(1)],
                            })
                            .unwrap();
                    }
                    "frame" => h.scene.current_frame = 5.0,
                    "tool" => h.tool = Action::Rotate,
                    "mode" => h.mode = SelectionMode::Edge,
                    "orientation" => h.component_space = ezee_core::TransformSpace::Local,
                    _ => {}
                }
                let before = h.scene.summary().unwrap();
                let journal = serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap();
                match cause {
                    "escape" => h.key(Key::Escape),
                    "focus" => h.frame(vec![Event::WindowFocused(false)], Modifiers::NONE, false),
                    "pointer" => h.frame(vec![Event::PointerGone], Modifiers::NONE, true),
                    "zero" => h.pointer(
                        start + basis[0] * 0.04 + basis[1] * -0.04,
                        Some((PointerButton::Primary, false)),
                        Modifiers::NONE,
                    ),
                    _ => h.pointer(start + delta, None, Modifiers::NONE),
                }
                assert!(h.drag.is_none(), "component={component} {cause}");
                assert_eq!(
                    h.preview,
                    if stale { None } else { numeric },
                    "component={component} {cause}"
                );
                h.pointer(
                    start + delta,
                    Some((PointerButton::Primary, false)),
                    Modifiers::NONE,
                );
                assert_eq!(h.commits, 0, "component={component} {cause}");
                assert_eq!(h.scene.summary().unwrap(), before);
                assert_eq!(
                    serde_json::to_value(h.scene.command_log_file().unwrap()).unwrap(),
                    journal
                );
            }
        }
    }

    #[test]
    fn planar_snapping_is_captured_at_start_and_repeated_pointer_samples_do_not_accumulate() {
        let mut h = Harness::new("Blender");
        h.tool = Action::Move;
        h.snap = test_snap_settings();
        h.preview = Some(Transform {
            translation: [0.13, -0.27, 0.39],
            ..Default::default()
        });
        h.expose_plane([0, 2], 0);
        let (start, basis) = h.planar_start([0, 2]);
        h.snap.enabled = false;
        h.snap.move_increment = 2.0;
        let end = start + basis[0] * 0.34 + basis[1] * -0.46;
        for _ in 0..4 {
            h.pointer(end, None, Modifiers::NONE);
        }
        h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
        assert_eq!(h.commits, 1);
        assert_transform_close(
            &h.scene.object(ObjectId(1)).unwrap().transform,
            &Transform {
                translation: [0.38, -0.27, -0.11],
                ..Default::default()
            },
        );
    }

    #[test]
    fn planar_handles_hide_singular_planes_preserve_axis_priority_and_leave_center_pickable() {
        for basis in [
            [egui::vec2(100.0, 0.0), egui::vec2(50.0, 0.0)],
            [egui::vec2(100.0, 0.0), egui::vec2(100.0, 0.01)],
            [egui::vec2(1000.0, 0.0), egui::vec2(0.0, 1.0)],
            [egui::vec2(f32::NAN, 0.0), egui::vec2(0.0, 100.0)],
        ] {
            assert!(!stable_plane_basis(basis));
            assert!(plane_delta(basis, egui::vec2(5.0, 10.0)).is_none());
        }
        for (view, axes) in [
            (crate::viewport::NamedView::Top, [0, 1]),
            (crate::viewport::NamedView::Front, [0, 2]),
            (crate::viewport::NamedView::Right, [1, 2]),
        ] {
            let mut h = Harness::new("3ds Max");
            h.tool = Action::Move;
            h.camera.set_named_view(view);
            let handles = h.current_handles();
            let planes: Vec<_> = handles.iter().filter_map(Handle::plane_axes).collect();
            assert_eq!(planes, vec![axes]);
            let center = h.camera.project(Vec3::ZERO, h.rect).unwrap();
            assert!(handle_at(&handles, center).is_none());
            for handle in handles
                .iter()
                .filter(|handle| handle.plane_axes().is_none())
            {
                let hit = handle_at(&handles, handle.start.lerp(handle.end, 0.55)).unwrap();
                assert_eq!(hit.axis, handle.axis);
                assert!(hit.plane_axes().is_none());
            }
            let double = with_planar_handles(handles, Action::Move);
            assert_eq!(
                double
                    .iter()
                    .filter_map(Handle::plane_axes)
                    .collect::<Vec<_>>(),
                vec![axes]
            );
            for tool in [Action::Rotate, Action::Scale, Action::Select] {
                assert!(with_planar_handles(double.clone(), tool)
                    .iter()
                    .all(|handle| handle.plane_axes().is_none()));
            }
            h.click(center, false);
            assert_eq!(h.scene.selection().active_object, Some(ObjectId(1)));
        }
    }

    #[test]
    fn planar_hit_interiors_reserve_selection_and_alt_navigation_stays_available() {
        for profile in ["3ds Max", "Blender", "Maya", "EZEE"] {
            let mut h = Harness::new(profile);
            h.tool = Action::Move;
            h.expose_plane([0, 2], 0);
            let handles = h.current_handles();
            let plane = handles
                .iter()
                .find(|handle| handle.plane_axes() == Some([0, 2]))
                .unwrap();
            let start = planar_grab_point(&handles, plane).unwrap();
            let before = h.scene.summary().unwrap();
            h.click(start, false);
            assert_eq!(
                h.commits, 0,
                "plane click must not select through the gizmo"
            );
            assert_eq!(h.scene.summary().unwrap(), before);
            let end = start + egui::vec2(35.0, 20.0);
            h.pointer(start, Some((PointerButton::Primary, true)), Modifiers::ALT);
            h.pointer(end, None, Modifiers::ALT);
            assert!(h.drag.is_none());
            h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::ALT);
            assert_eq!(h.commits, 0);
            assert_eq!(h.scene.summary().unwrap(), before);
            if profile == "Maya" {
                assert_ne!(h.camera.yaw, -0.8);
            }
        }
    }

    #[test]
    fn object_box_gesture_selects_frontmost_center_and_clears_empty_replace() {
        let mut h = Harness::new("Blender");
        h.camera.set_named_view(crate::viewport::NamedView::Top);
        h.scene
            .execute(Command::CreateCube {
                name: "Front object".into(),
                size: 2.0,
            })
            .unwrap();
        h.scene
            .execute(Command::Transform {
                object_id: ObjectId(2),
                transform: Transform {
                    translation: [0.0, 0.0, 1.0],
                    ..Default::default()
                },
            })
            .unwrap();
        h.scene.execute(Command::ClearSelection).unwrap();
        let center = h.camera.project(Vec3::ZERO, h.rect).unwrap();
        let start = center - egui::vec2(45.0, 45.0);
        let end = center + egui::vec2(45.0, 45.0);
        h.pointer(start, None, Modifiers::NONE);
        h.pointer(start, Some((PointerButton::Primary, true)), Modifiers::NONE);
        h.pointer(end, None, Modifiers::NONE);
        assert!(h.box_selection.drag.is_some());
        h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
        assert_eq!(h.scene.selection().active_object, Some(ObjectId(2)));
        assert_eq!(h.commits, 1);

        let empty =
            egui::Rect::from_min_size(h.rect.min + egui::vec2(8.0, 8.0), egui::vec2(12.0, 12.0));
        let command = box_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            empty,
            SelectionMode::Object,
            None,
            (SelectionCombine::Replace, false),
        )
        .expect("replace drag over empty space clears the active object");
        assert!(matches!(command, Command::ClearSelection));
        assert!(box_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            empty,
            SelectionMode::Object,
            None,
            (SelectionCombine::Add, false),
        )
        .is_none());
    }

    #[test]
    fn box_gestures_select_visible_or_through_in_every_profile_and_component_mode() {
        for profile in ["3ds Max", "Blender", "Maya", "EZEE"] {
            for (mode, visible_count, through_count) in [
                (SelectionMode::Vertex, 7, 8),
                (SelectionMode::Edge, 9, 12),
                (SelectionMode::Face, 3, 6),
            ] {
                for through in [false, true] {
                    let mut h = Harness::new(profile);
                    h.mode = mode;
                    h.key(Key::B);
                    assert_eq!(h.tool, Action::BoxSelect);
                    h.box_selection.through = through;
                    let before = h.scene.summary().unwrap();
                    let start = h.rect.min + egui::vec2(20.0, 20.0);
                    let end = h.rect.max - egui::vec2(20.0, 20.0);
                    h.pointer(start, None, Modifiers::NONE);
                    h.pointer(start, Some((PointerButton::Primary, true)), Modifiers::NONE);
                    h.pointer(end, None, Modifiers::NONE);
                    assert!(h.box_selection.drag.is_some(), "{profile} {mode:?}");
                    assert_eq!(h.scene.summary().unwrap(), before);
                    h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
                    assert!(h.box_selection.drag.is_none());
                    assert_eq!(h.commits, 1, "{profile} {mode:?}");
                    let selection = h.scene.selection();
                    let count =
                        selection.vertices.len() + selection.edges.len() + selection.faces.len();
                    assert_eq!(
                        count,
                        if through {
                            through_count
                        } else {
                            visible_count
                        },
                        "{profile} {mode:?} through={through}"
                    );
                    let selected = h.scene.digest().unwrap();
                    h.scene.undo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), before["digest"]);
                    h.scene.redo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), selected);
                }
            }
        }
    }

    #[test]
    fn box_gesture_cancellation_preserves_selection_history_and_revision() {
        for reason in [
            "escape", "focus", "mode", "revision", "camera", "through", "tool",
        ] {
            let mut h = Harness::new("Maya");
            h.mode = SelectionMode::Vertex;
            let start = h.rect.min + egui::vec2(10.0, 10.0);
            let end = h.rect.max - egui::vec2(10.0, 10.0);
            h.pointer(start, None, Modifiers::NONE);
            h.pointer(start, Some((PointerButton::Primary, true)), Modifiers::NONE);
            h.pointer(end, None, Modifiers::NONE);
            assert!(h.box_selection.drag.is_some());
            match reason {
                "escape" => h.key(Key::Escape),
                "focus" => h.frame(vec![Event::WindowFocused(false)], Modifiers::NONE, false),
                "mode" => {
                    h.mode = SelectionMode::Face;
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "revision" => {
                    h.scene
                        .execute(Command::Rename {
                            object_id: ObjectId(1),
                            name: "External edit".into(),
                        })
                        .unwrap();
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "camera" => {
                    h.camera.yaw += 0.2;
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "through" => {
                    h.box_selection.through = true;
                    h.frame(vec![], Modifiers::NONE, true);
                }
                _ => h.key(Key::W),
            }
            let before = h.scene.summary().unwrap();
            assert!(h.box_selection.drag.is_none(), "{reason}");
            h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
            assert_eq!(h.scene.summary().unwrap(), before, "{reason}");
            assert_eq!(h.commits, 0, "{reason}");
        }
    }

    #[test]
    fn box_window_bounds_add_subtract_noop_and_other_object_occlusion() {
        let mut h = Harness::new("3ds Max");
        h.mode = SelectionMode::Vertex;
        h.camera.set_named_view(crate::viewport::NamedView::Top);
        h.box_selection.through = true;
        let left = egui::Rect::from_min_max(h.rect.min, h.rect.center_bottom());
        let right = egui::Rect::from_min_max(h.rect.center_top(), h.rect.max);
        let mut apply = |area, combine| {
            if let Some(command) = box_selection_command(
                &h.scene,
                &h.camera,
                h.rect,
                area,
                h.mode,
                None,
                (combine, true),
            ) {
                h.scene.execute(command).unwrap();
            }
        };
        apply(left, SelectionCombine::Replace);
        apply(right, SelectionCombine::Add);
        assert_eq!(h.scene.selection().vertices.len(), 8);
        let before = h.scene.summary().unwrap();
        assert!(box_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            h.rect,
            h.mode,
            None,
            (SelectionCombine::Add, true)
        )
        .is_none());
        assert_eq!(h.scene.summary().unwrap(), before);
        let command = box_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            right,
            h.mode,
            None,
            (SelectionCombine::Subtract, true),
        )
        .unwrap();
        h.scene.execute(command).unwrap();
        assert_eq!(h.scene.selection().vertices.len(), 4);
        h.scene
            .execute(Command::CreateCube {
                name: "Blocker".into(),
                size: 4.0,
            })
            .unwrap();
        h.scene
            .execute(Command::Transform {
                object_id: ObjectId(2),
                transform: Transform {
                    translation: [0.0, 0.0, 3.0],
                    ..Default::default()
                },
            })
            .unwrap();
        h.scene
            .execute(Command::SelectObject { id: ObjectId(1) })
            .unwrap();
        assert!(box_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            h.rect,
            h.mode,
            None,
            (SelectionCombine::Replace, false)
        )
        .is_none());
        h.scene
            .execute(Command::Hide {
                object_id: ObjectId(2),
                hidden: true,
            })
            .unwrap();
        let command = box_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            h.rect,
            h.mode,
            None,
            (SelectionCombine::Replace, false),
        )
        .unwrap();
        h.scene.execute(command).unwrap();
        assert_eq!(h.scene.selection().vertices.len(), 4);
        let narrow = h.rect.shrink(h.rect.width() * 0.49);
        assert!(
            matches!(box_selection_command(&h.scene,&h.camera,h.rect,narrow,SelectionMode::Edge,None,(SelectionCombine::Replace,true)),Some(Command::SelectEdges{edges,..}) if edges.is_empty())
        );
    }

    #[test]
    fn crossing_rect_hit_testing_is_inclusive_and_distinguishes_window_containment() {
        let rectangle = egui::Rect::from_min_max(egui::pos2(10.0, 10.0), egui::pos2(20.0, 20.0));
        let crossing = SelectionRegion::CrossingBox(rectangle);
        let window = SelectionRegion::Box(rectangle);
        let a = egui::pos2(0.0, 15.0);
        let b = egui::pos2(30.0, 15.0);
        assert!(crossing.contains_segment(a, b));
        assert!(crossing.contains_segment(b, a));
        assert!(!window.contains_segment(a, b));
        assert!(crossing.contains(egui::pos2(10.0, 20.0)));
        assert!(crossing.contains_segment(egui::pos2(0.0, 0.0), egui::pos2(10.0, 10.0)));
        assert!(crossing.contains_segment(egui::pos2(10.0, 15.0), egui::pos2(10.0, 15.0)));
        assert!(!crossing.contains_segment(egui::pos2(9.0, 0.0), egui::pos2(9.0, 30.0)));
        assert!(!crossing.contains_segment(egui::pos2(f32::NAN, 0.0), b));

        let polygon = [
            egui::pos2(0.0, 0.0),
            egui::pos2(30.0, 0.0),
            egui::pos2(30.0, 30.0),
            egui::pos2(0.0, 30.0),
        ];
        assert!(polygon_intersects_rect(&polygon, rectangle));
        assert!(polygon_intersects_rect(
            &polygon,
            egui::Rect::from_min_max(egui::pos2(25.0, 12.0), egui::pos2(35.0, 18.0))
        ));
        assert!(!polygon_intersects_rect(
            &polygon,
            egui::Rect::from_min_max(egui::pos2(31.0, 12.0), egui::pos2(35.0, 18.0))
        ));
    }

    #[test]
    fn crossing_selection_uses_vertex_containment_edge_intersections_and_face_overlap() {
        let mut h = Harness::new("Blender");
        h.camera.set_named_view(crate::viewport::NamedView::Top);
        let vertex = h
            .camera
            .project(Vec3::new(-1.0, -1.0, 1.0), h.rect)
            .unwrap();
        let vertex_rectangle = egui::Rect::from_center_size(vertex, egui::vec2(10.0, 10.0));
        let vertex_options = (SelectionCombine::Replace, true);
        let window = box_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            vertex_rectangle,
            SelectionMode::Vertex,
            None,
            vertex_options,
        )
        .unwrap();
        let crossing = crossing_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            vertex_rectangle,
            SelectionMode::Vertex,
            None,
            vertex_options,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(window).unwrap(),
            serde_json::to_value(crossing).unwrap()
        );

        let edge_center = h.camera.project(Vec3::new(-1.0, 0.0, 1.0), h.rect).unwrap();
        let edge_rectangle = egui::Rect::from_center_size(edge_center, egui::vec2(10.0, 10.0));
        assert!(box_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            edge_rectangle,
            SelectionMode::Edge,
            None,
            vertex_options,
        )
        .is_none());
        let command = crossing_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            edge_rectangle,
            SelectionMode::Edge,
            None,
            vertex_options,
        )
        .unwrap();
        h.scene.execute(command).unwrap();
        assert_eq!(h.scene.selection().edges.len(), 2);

        let face_center = h.camera.project(Vec3::new(0.0, 0.0, 1.0), h.rect).unwrap();
        let face_rectangle = egui::Rect::from_center_size(face_center, egui::vec2(10.0, 10.0));
        let command = crossing_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            face_rectangle,
            SelectionMode::Face,
            None,
            (SelectionCombine::Replace, false),
        )
        .unwrap();
        h.scene.execute(command).unwrap();
        assert_eq!(h.scene.selection().faces.len(), 1);
        let command = crossing_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            face_rectangle,
            SelectionMode::Face,
            None,
            vertex_options,
        )
        .unwrap();
        h.scene.execute(command).unwrap();
        assert_eq!(h.scene.selection().faces.len(), 2);
        let command = crossing_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            h.rect,
            SelectionMode::Face,
            None,
            (SelectionCombine::Add, true),
        )
        .unwrap();
        h.scene.execute(command).unwrap();
        assert_eq!(h.scene.selection().faces.len(), 6);
        let command = crossing_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            face_rectangle,
            SelectionMode::Face,
            None,
            (SelectionCombine::Subtract, true),
        )
        .unwrap();
        h.scene.execute(command).unwrap();
        assert_eq!(h.scene.selection().faces.len(), 4);
        assert!(crossing_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            face_rectangle,
            SelectionMode::Face,
            None,
            (SelectionCombine::Subtract, true),
        )
        .is_none());
    }

    #[test]
    fn crossing_gestures_commit_once_and_undo_in_every_profile_and_component_mode() {
        for profile in ["3ds Max", "Blender", "Maya", "EZEE"] {
            for (mode, visible_count, through_count) in [
                (SelectionMode::Vertex, 7, 8),
                (SelectionMode::Edge, 9, 12),
                (SelectionMode::Face, 3, 6),
            ] {
                for through in [false, true] {
                    let mut h = Harness::new(profile);
                    h.mode = mode;
                    h.key(Key::B);
                    h.chord(
                        Key::X,
                        Modifiers {
                            shift: true,
                            ..Modifiers::NONE
                        },
                    );
                    assert!(h.box_selection.crossing, "{profile}");
                    h.box_selection.through = through;
                    let before = h.scene.summary().unwrap();
                    let start = h.rect.min + egui::vec2(20.0, 20.0);
                    let end = h.rect.max - egui::vec2(20.0, 20.0);
                    h.pointer(start, None, Modifiers::NONE);
                    h.pointer(start, Some((PointerButton::Primary, true)), Modifiers::NONE);
                    h.pointer(end, None, Modifiers::NONE);
                    assert!(h.box_selection.drag.is_some(), "{profile} {mode:?}");
                    assert_eq!(h.scene.summary().unwrap(), before);
                    h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
                    assert!(!h.box_selection.is_dragging());
                    assert_eq!(h.commits, 1, "{profile} {mode:?}");
                    let selection = h.scene.selection();
                    let count =
                        selection.vertices.len() + selection.edges.len() + selection.faces.len();
                    assert_eq!(
                        count,
                        if through {
                            through_count
                        } else {
                            visible_count
                        }
                    );
                    let selected = h.scene.digest().unwrap();
                    h.scene.undo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), before["digest"]);
                    h.scene.redo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), selected);
                }
            }
        }
    }

    #[test]
    fn changing_crossing_preference_cancels_a_pending_box_without_history() {
        for crossing in [false, true] {
            let mut h = Harness::new("Maya");
            h.mode = SelectionMode::Face;
            h.box_selection.crossing = crossing;
            let start = h.rect.min + egui::vec2(10.0, 10.0);
            let end = h.rect.max - egui::vec2(10.0, 10.0);
            let before = h.scene.summary().unwrap();
            h.pointer(start, None, Modifiers::NONE);
            h.pointer(start, Some((PointerButton::Primary, true)), Modifiers::NONE);
            h.pointer(end, None, Modifiers::NONE);
            assert!(h.box_selection.drag.is_some());
            h.box_selection.crossing = !crossing;
            h.frame(vec![], Modifiers::NONE, true);
            assert!(!h.box_selection.is_dragging());
            h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
            assert_eq!(h.commits, 0);
            assert_eq!(h.scene.summary().unwrap(), before);
        }
    }

    #[test]
    fn lasso_selection_uses_polygon_containment_and_selection_combine_modes() {
        let mut h = Harness::new("Blender");
        h.mode = SelectionMode::Vertex;
        let projected: Vec<_> = h
            .scene
            .object(ObjectId(1))
            .unwrap()
            .mesh
            .vertices
            .iter()
            .filter_map(|vertex| {
                h.camera
                    .project(Vec3::from(vertex.position), h.rect)
                    .map(|point| (vertex.id, point))
            })
            .collect();
        let (target, center) = projected
            .iter()
            .map(|(id, point)| {
                let nearest = projected
                    .iter()
                    .filter(|(other, _)| other != id)
                    .map(|(_, other)| point.distance(*other))
                    .fold(f32::INFINITY, f32::min);
                (*id, *point, nearest)
            })
            .max_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(id, point, _)| (id, point))
            .unwrap();
        let small = egui::Rect::from_center_size(center, egui::vec2(12.0, 12.0));
        let polygon = vec![
            small.left_top(),
            small.right_top(),
            small.right_bottom(),
            small.left_bottom(),
        ];
        let command = lasso_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            &polygon,
            SelectionMode::Vertex,
            None,
            (SelectionCombine::Replace, true),
        )
        .expect("isolated lasso should select one source vertex");
        h.scene.execute(command).unwrap();
        assert_eq!(h.scene.selection().vertices, vec![target]);
        let full = vec![
            h.rect.left_top(),
            h.rect.right_top(),
            h.rect.right_bottom(),
            h.rect.left_bottom(),
        ];
        let add = lasso_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            &full,
            SelectionMode::Vertex,
            None,
            (SelectionCombine::Add, true),
        )
        .expect("lasso add should change selection");
        h.scene.execute(add).unwrap();
        assert_eq!(h.scene.selection().vertices.len(), 8);
        let subtract = lasso_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            &polygon,
            SelectionMode::Vertex,
            None,
            (SelectionCombine::Subtract, true),
        )
        .expect("lasso subtract should change selection");
        h.scene.execute(subtract).unwrap();
        assert_eq!(h.scene.selection().vertices.len(), 7);
    }

    #[test]
    fn circle_selection_hits_components_and_honors_add_subtract() {
        let mut h = Harness::new("Blender");
        h.mode = SelectionMode::Vertex;
        let projected: Vec<_> = h
            .scene
            .object(ObjectId(1))
            .unwrap()
            .mesh
            .vertices
            .iter()
            .filter_map(|vertex| {
                h.camera
                    .project(Vec3::from(vertex.position), h.rect)
                    .map(|point| (vertex.id, point))
            })
            .collect();
        let (target, center, nearest) = projected
            .iter()
            .map(|(id, point)| {
                let nearest = projected
                    .iter()
                    .filter(|(other, _)| other != id)
                    .map(|(_, other)| point.distance(*other))
                    .fold(f32::INFINITY, f32::min);
                (*id, *point, nearest)
            })
            .max_by(|a, b| a.2.total_cmp(&b.2))
            .unwrap();
        let radius = (nearest * 0.45).max(4.0);
        let command = region_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            SelectionRegion::Circle { center, radius },
            SelectionMode::Vertex,
            None,
            (SelectionCombine::Replace, true),
        )
        .expect("circle should select the isolated vertex");
        h.scene.execute(command).unwrap();
        assert_eq!(h.scene.selection().vertices, vec![target]);

        let full = region_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            SelectionRegion::Circle {
                center: h.rect.center(),
                radius: h.rect.width().max(h.rect.height()),
            },
            SelectionMode::Vertex,
            None,
            (SelectionCombine::Add, true),
        )
        .expect("additive circle should change the selection");
        h.scene.execute(full).unwrap();
        assert_eq!(h.scene.selection().vertices.len(), 8);
        let subtract = region_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            SelectionRegion::Circle { center, radius },
            SelectionMode::Vertex,
            None,
            (SelectionCombine::Subtract, true),
        )
        .expect("subtractive circle should change the selection");
        h.scene.execute(subtract).unwrap();
        assert_eq!(h.scene.selection().vertices.len(), 7);
    }

    #[test]
    fn circle_selection_respects_occlusion_and_mode_specific_geometry() {
        let mut h = Harness::new("Maya");
        h.camera.set_named_view(crate::viewport::NamedView::Top);
        let center = h.rect.center();
        let radius = h.rect.width().max(h.rect.height());
        let visible = region_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            SelectionRegion::Circle { center, radius },
            SelectionMode::Vertex,
            None,
            (SelectionCombine::Replace, false),
        )
        .expect("visible circle should return a vertex selection command");
        h.scene.execute(visible).unwrap();
        assert_eq!(h.scene.selection().vertices.len(), 4);
        h.scene
            .execute(Command::SelectObject { id: ObjectId(1) })
            .unwrap();
        let through = region_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            SelectionRegion::Circle { center, radius },
            SelectionMode::Vertex,
            None,
            (SelectionCombine::Replace, true),
        )
        .expect("select-through circle should return a command");
        h.scene.execute(through).unwrap();
        assert_eq!(h.scene.selection().vertices.len(), 8);

        let edge_center = h.camera.project(Vec3::new(-1.0, 0.0, 1.0), h.rect).unwrap();
        let edge = region_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            SelectionRegion::Circle {
                center: edge_center,
                radius: 12.0,
            },
            SelectionMode::Edge,
            None,
            (SelectionCombine::Replace, true),
        )
        .expect("circle should use segment distance for edge mode");
        h.scene.execute(edge).unwrap();
        assert!(!h.scene.selection().edges.is_empty());

        let face = region_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            SelectionRegion::Circle {
                center,
                radius: 12.0,
            },
            SelectionMode::Face,
            None,
            (SelectionCombine::Replace, false),
        )
        .expect("circle should use the face centroid rather than whole-face containment");
        h.scene.execute(face).unwrap();
        assert_eq!(h.scene.selection().faces.len(), 1);
    }

    #[test]
    fn circle_selection_rejects_object_mode_and_degenerate_radius() {
        let h = Harness::new("3ds Max");
        assert!(region_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            SelectionRegion::Circle {
                center: h.rect.center(),
                radius: 3.9
            },
            SelectionMode::Vertex,
            None,
            (SelectionCombine::Replace, true),
        )
        .is_none());
        assert!(region_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            SelectionRegion::Circle {
                center: h.rect.center(),
                radius: 20.0
            },
            SelectionMode::Object,
            None,
            (SelectionCombine::Replace, true),
        )
        .is_none());
        for radius in [f32::NAN, f32::INFINITY, -5.0, 0.0] {
            assert!(region_selection_command(
                &h.scene,
                &h.camera,
                h.rect,
                SelectionRegion::Circle {
                    center: h.rect.center(),
                    radius
                },
                SelectionMode::Vertex,
                None,
                (SelectionCombine::Replace, true),
            )
            .is_none());
        }
    }

    #[test]
    fn paint_selection_sweeps_components_and_honors_add_subtract() {
        let mut h = Harness::new("Blender");
        h.mode = SelectionMode::Vertex;
        let projected: Vec<_> = h
            .scene
            .object(ObjectId(1))
            .unwrap()
            .mesh
            .vertices
            .iter()
            .filter_map(|vertex| {
                h.camera
                    .project(Vec3::from(vertex.position), h.rect)
                    .map(|point| (vertex.id, point))
            })
            .collect();
        let (target, center, nearest) = projected
            .iter()
            .map(|(id, point)| {
                let nearest = projected
                    .iter()
                    .filter(|(other, _)| other != id)
                    .map(|(_, other)| point.distance(*other))
                    .fold(f32::INFINITY, f32::min);
                (*id, *point, nearest)
            })
            .max_by(|a, b| a.2.total_cmp(&b.2))
            .unwrap();
        let radius = (nearest * 0.45).max(4.0);
        let command = region_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            SelectionRegion::Paint {
                points: &[center],
                radius,
            },
            SelectionMode::Vertex,
            None,
            (SelectionCombine::Replace, true),
        )
        .expect("single brush dab should select an isolated vertex");
        h.scene.execute(command).unwrap();
        assert_eq!(h.scene.selection().vertices, vec![target]);

        let add = region_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            SelectionRegion::Paint {
                points: &[h.rect.center()],
                radius: h.rect.width().max(h.rect.height()),
            },
            SelectionMode::Vertex,
            None,
            (SelectionCombine::Add, true),
        )
        .expect("paint add should select the remaining vertices");
        h.scene.execute(add).unwrap();
        assert_eq!(h.scene.selection().vertices.len(), 8);

        let subtract = region_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            SelectionRegion::Paint {
                points: &[center],
                radius,
            },
            SelectionMode::Vertex,
            None,
            (SelectionCombine::Subtract, true),
        )
        .expect("paint subtract should remove the dabbed vertex");
        h.scene.execute(subtract).unwrap();
        assert_eq!(h.scene.selection().vertices.len(), 7);
    }

    #[test]
    fn paint_hit_testing_uses_a_swept_brush_for_crossing_edges() {
        let points = [egui::pos2(-10.0, 0.0), egui::pos2(10.0, 0.0)];
        let paint = SelectionRegion::Paint {
            points: &points,
            radius: 2.0,
        };
        assert!(paint.contains(egui::pos2(10.0, 1.5)));
        assert!(paint.contains(egui::pos2(0.0, 1.5)));
        assert!(!paint.contains(egui::pos2(10.0, 3.0)));
        assert!(paint.contains_segment(egui::pos2(-10.0, 1.5), egui::pos2(10.0, 1.5)));
        assert!(paint.contains_segment(egui::pos2(0.0, -10.0), egui::pos2(0.0, 10.0)));
        assert!(!paint.contains_segment(egui::pos2(-10.0, 3.0), egui::pos2(10.0, 3.0)));
    }

    #[test]
    fn paint_gestures_are_reachable_and_commit_once_in_every_profile_and_mode() {
        for profile in ["3ds Max", "Blender", "Maya", "EZEE"] {
            for (mode, visible_count, through_count) in [
                (SelectionMode::Vertex, 7, 8),
                (SelectionMode::Edge, 9, 12),
                (SelectionMode::Face, 3, 6),
            ] {
                for through in [false, true] {
                    let mut h = Harness::new(profile);
                    h.mode = mode;
                    h.chord(Key::P, Modifiers::NONE);
                    assert_eq!(h.tool, Action::PaintSelect, "{profile}");
                    h.box_selection.through = through;
                    let before = h.scene.summary().unwrap();
                    let mesh = &h.scene.object(ObjectId(1)).unwrap().mesh;
                    let mut samples: Vec<_> = mesh
                        .vertices
                        .iter()
                        .map(|vertex| Vec3::from(vertex.position))
                        .collect();
                    samples.extend(mesh.edges().unwrap().iter().map(|edge| {
                        let a = Vec3::from(mesh.vertex(edge.edge.from).unwrap().position);
                        let b = Vec3::from(mesh.vertex(edge.edge.to).unwrap().position);
                        (a + b) * 0.5
                    }));
                    samples.extend(mesh.faces.iter().map(|face| {
                        face.vertices
                            .iter()
                            .map(|id| Vec3::from(mesh.vertex(*id).unwrap().position))
                            .sum::<Vec3>()
                            / face.vertices.len() as f32
                    }));
                    let points: Vec<_> = samples
                        .into_iter()
                        .map(|position| h.camera.project(position, h.rect).unwrap())
                        .collect();
                    let start = points[0];
                    let end = *points.last().unwrap();
                    h.pointer(start, None, Modifiers::NONE);
                    h.pointer(start, Some((PointerButton::Primary, true)), Modifiers::NONE);
                    for point in points.iter().cycle().take(points.len() * 2).skip(1) {
                        h.pointer(*point, None, Modifiers::NONE);
                    }
                    assert!(h.box_selection.paint_drag.is_some(), "{profile} {mode:?}");
                    assert_eq!(h.scene.summary().unwrap(), before);
                    h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
                    assert!(!h.box_selection.is_dragging());
                    assert_eq!(h.commits, 1, "{profile} {mode:?}");
                    let selection = h.scene.selection();
                    let count =
                        selection.vertices.len() + selection.edges.len() + selection.faces.len();
                    assert_eq!(
                        count,
                        if through {
                            through_count
                        } else {
                            visible_count
                        }
                    );
                    let selected = h.scene.digest().unwrap();
                    h.scene.undo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), before["digest"]);
                    h.scene.redo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), selected);
                }
            }
        }
    }

    #[test]
    fn paint_gesture_cancellation_preserves_selection_history_and_revision() {
        for reason in [
            "escape", "focus", "mode", "revision", "project", "camera", "through", "tool",
            "preview", "viewport",
        ] {
            let mut h = Harness::new("Maya");
            h.mode = SelectionMode::Vertex;
            h.key(Key::P);
            let start = h.rect.center() - egui::vec2(50.0, 0.0);
            let end = h.rect.center() + egui::vec2(50.0, 0.0);
            h.pointer(start, None, Modifiers::NONE);
            h.pointer(start, Some((PointerButton::Primary, true)), Modifiers::NONE);
            h.pointer(end, None, Modifiers::NONE);
            assert!(h.box_selection.paint_drag.is_some(), "{reason}");
            match reason {
                "escape" => h.key(Key::Escape),
                "focus" => h.frame(vec![Event::WindowFocused(false)], Modifiers::NONE, false),
                "mode" => {
                    h.mode = SelectionMode::Face;
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "revision" => {
                    h.scene
                        .execute(Command::Rename {
                            object_id: ObjectId(1),
                            name: "Paint external edit".into(),
                        })
                        .unwrap();
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "project" => {
                    h.scene.project_id = uuid::Uuid::new_v4();
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "camera" => {
                    h.camera.yaw += 0.2;
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "through" => {
                    h.box_selection.through = true;
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "preview" => {
                    h.preview = Some(Transform {
                        translation: [0.1, 0.0, 0.0],
                        ..Default::default()
                    });
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "viewport" => {
                    h.screen_size.x += 10.0;
                    h.frame(vec![], Modifiers::NONE, true);
                }
                _ => h.key(Key::W),
            }
            let before = h.scene.summary().unwrap();
            assert!(!h.box_selection.is_dragging(), "{reason}");
            h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
            assert_eq!(h.scene.summary().unwrap(), before, "{reason}");
            assert_eq!(h.commits, 0, "{reason}");
        }
    }

    #[test]
    fn circle_hit_testing_includes_crossing_edges_without_containing_endpoints() {
        let circle = SelectionRegion::Circle {
            center: egui::Pos2::ZERO,
            radius: 5.0,
        };
        assert!(!circle.contains(egui::pos2(-10.0, 0.0)));
        assert!(!circle.contains(egui::pos2(10.0, 0.0)));
        assert!(circle.contains_segment(egui::pos2(-10.0, 0.0), egui::pos2(10.0, 0.0)));
        assert!(circle.contains_segment(egui::pos2(-10.0, 5.0), egui::pos2(10.0, 5.0)));
        assert!(!circle.contains_segment(egui::pos2(-10.0, 6.0), egui::pos2(10.0, 6.0)));
    }

    #[test]
    fn circle_gestures_select_visible_or_through_in_every_profile_and_component_mode() {
        for profile in ["3ds Max", "Blender", "Maya", "EZEE"] {
            for (mode, visible_count, through_count) in [
                (SelectionMode::Vertex, 7, 8),
                (SelectionMode::Edge, 9, 12),
                (SelectionMode::Face, 3, 6),
            ] {
                for through in [false, true] {
                    let mut h = Harness::new(profile);
                    h.mode = mode;
                    h.tool = Action::CircleSelect;
                    h.box_selection.through = through;
                    let before = h.scene.summary().unwrap();
                    let center = h.rect.center();
                    let radius = h.rect.height().min(h.rect.width()) * 0.42;
                    let end = center + egui::vec2(radius, 0.0);
                    h.pointer(center, None, Modifiers::NONE);
                    h.pointer(
                        center,
                        Some((PointerButton::Primary, true)),
                        Modifiers::NONE,
                    );
                    h.pointer(end, None, Modifiers::NONE);
                    assert!(h.box_selection.circle_drag.is_some(), "{profile} {mode:?}");
                    assert_eq!(h.scene.summary().unwrap(), before);
                    h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
                    assert!(!h.box_selection.is_dragging());
                    assert_eq!(h.commits, 1, "{profile} {mode:?}");
                    let selection = h.scene.selection();
                    let count =
                        selection.vertices.len() + selection.edges.len() + selection.faces.len();
                    assert_eq!(
                        count,
                        if through {
                            through_count
                        } else {
                            visible_count
                        },
                        "{profile} {mode:?} through={through}"
                    );
                    let selected = h.scene.digest().unwrap();
                    h.scene.undo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), before["digest"]);
                    h.scene.redo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), selected);

                    let before_noop = h.scene.summary().unwrap();
                    h.circle(center, radius, Modifiers::SHIFT);
                    assert_eq!(h.scene.summary().unwrap(), before_noop);
                    assert_eq!(h.commits, 1, "additive circle no-op must not add history");
                    h.circle(center, radius, Modifiers::CTRL);
                    assert_eq!(h.commits, 2);
                    let selection = h.scene.selection();
                    assert!(
                        selection.vertices.is_empty()
                            && selection.edges.is_empty()
                            && selection.faces.is_empty()
                    );
                }
            }
        }
    }

    #[test]
    fn circle_gesture_cancellation_preserves_selection_history_and_revision() {
        for reason in [
            "escape", "focus", "mode", "revision", "camera", "through", "tool", "preview",
            "project", "viewport",
        ] {
            let mut h = Harness::new("Maya");
            h.mode = SelectionMode::Vertex;
            h.tool = Action::CircleSelect;
            let center = h.rect.center();
            let end = center + egui::vec2(200.0, 0.0);
            h.pointer(center, None, Modifiers::NONE);
            h.pointer(
                center,
                Some((PointerButton::Primary, true)),
                Modifiers::NONE,
            );
            h.pointer(end, None, Modifiers::NONE);
            assert!(h.box_selection.circle_drag.is_some());
            match reason {
                "escape" => h.key(Key::Escape),
                "focus" => h.frame(vec![Event::WindowFocused(false)], Modifiers::NONE, false),
                "mode" => {
                    h.mode = SelectionMode::Face;
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "revision" => {
                    h.scene
                        .execute(Command::Rename {
                            object_id: ObjectId(1),
                            name: "Concurrent circle edit".into(),
                        })
                        .unwrap();
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "camera" => {
                    h.camera.yaw += 0.2;
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "through" => {
                    h.box_selection.through = true;
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "preview" => {
                    h.preview = Some(Transform {
                        translation: [1.0, 0.0, 0.0],
                        ..Default::default()
                    });
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "project" => {
                    h.scene = Scene::default();
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "viewport" => {
                    h.screen_size = egui::vec2(900.0, 620.0);
                    h.frame(vec![], Modifiers::NONE, true);
                }
                _ => h.key(Key::W),
            }
            let before = h.scene.summary().unwrap();
            assert!(h.box_selection.circle_drag.is_none(), "{reason}");
            h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
            assert_eq!(h.scene.summary().unwrap(), before, "{reason}");
            assert_eq!(h.commits, 0, "{reason}");
        }
    }

    #[test]
    fn lasso_hit_testing_handles_concave_boundaries_and_rejects_degenerate_gestures() {
        let concave = [
            egui::pos2(0.0, 0.0),
            egui::pos2(12.0, 0.0),
            egui::pos2(12.0, 4.0),
            egui::pos2(4.0, 4.0),
            egui::pos2(4.0, 12.0),
            egui::pos2(0.0, 12.0),
        ];
        assert!(valid_lasso(&concave));
        assert!(point_in_polygon(egui::pos2(2.0, 2.0), &concave));
        assert!(point_in_polygon(egui::pos2(2.0, 10.0), &concave));
        assert!(!point_in_polygon(egui::pos2(10.0, 10.0), &concave));
        assert!(segment_in_polygon(
            egui::pos2(1.0, 1.0),
            egui::pos2(3.0, 3.0),
            &concave
        ));
        assert!(!valid_lasso(&[
            egui::pos2(1.0, 1.0),
            egui::pos2(2.0, 2.0),
            egui::pos2(3.0, 3.0),
        ]));
        assert!(!valid_lasso(&[
            egui::pos2(1.0, 1.0),
            egui::pos2(1.0, 1.0),
            egui::pos2(1.0, 1.0),
        ]));
        assert!(!valid_lasso(&[
            egui::pos2(0.0, 0.0),
            egui::pos2(12.0, 12.0),
            egui::pos2(0.0, 12.0),
            egui::pos2(12.0, 0.0),
        ]));
        let repeated = vec![
            concave[0], concave[0], concave[1], concave[2], concave[3], concave[4], concave[5],
            concave[0],
        ];
        assert_eq!(normalized_lasso(&repeated), concave);
        assert!(valid_lasso(&normalized_lasso(&repeated)));
        let u_shape = [
            egui::pos2(0.0, 0.0),
            egui::pos2(20.0, 0.0),
            egui::pos2(20.0, 20.0),
            egui::pos2(14.0, 20.0),
            egui::pos2(14.0, 6.0),
            egui::pos2(6.0, 6.0),
            egui::pos2(6.0, 20.0),
            egui::pos2(0.0, 20.0),
        ];
        assert!(valid_lasso(&u_shape));
        assert!(point_in_polygon(egui::pos2(3.0, 15.0), &u_shape));
        assert!(point_in_polygon(egui::pos2(17.0, 15.0), &u_shape));
        assert!(!segment_in_polygon(
            egui::pos2(3.0, 15.0),
            egui::pos2(17.0, 15.0),
            &u_shape
        ));
        assert!(segment_in_polygon(
            egui::pos2(0.0, 0.0),
            egui::pos2(20.0, 0.0),
            &u_shape
        ));
        assert!(!valid_lasso(&[
            egui::pos2(0.0, 0.0),
            egui::pos2(f32::NAN, 10.0),
            egui::pos2(10.0, 10.0),
        ]));
    }

    #[test]
    fn lasso_gestures_select_visible_or_through_in_every_profile_and_component_mode() {
        for profile in ["3ds Max", "Blender", "Maya", "EZEE"] {
            for (mode, visible_count, through_count) in [
                (SelectionMode::Vertex, 7, 8),
                (SelectionMode::Edge, 9, 12),
                (SelectionMode::Face, 3, 6),
            ] {
                for through in [false, true] {
                    let mut h = Harness::new(profile);
                    h.mode = mode;
                    h.tool = Action::LassoSelect;
                    h.box_selection.through = through;
                    let before = h.scene.summary().unwrap();
                    let area = h.rect.shrink(20.0);
                    let path = [
                        area.left_top(),
                        area.right_top(),
                        area.right_bottom(),
                        area.left_bottom(),
                        area.left_top(),
                    ];
                    h.pointer(path[0], None, Modifiers::NONE);
                    h.pointer(
                        path[0],
                        Some((PointerButton::Primary, true)),
                        Modifiers::NONE,
                    );
                    for point in &path[1..] {
                        h.pointer(*point, None, Modifiers::NONE);
                    }
                    assert!(h.box_selection.lasso_drag.is_some(), "{profile} {mode:?}");
                    assert_eq!(h.scene.summary().unwrap(), before);
                    h.pointer(
                        path[4],
                        Some((PointerButton::Primary, false)),
                        Modifiers::NONE,
                    );
                    assert!(!h.box_selection.is_dragging());
                    assert_eq!(h.commits, 1, "{profile} {mode:?}");
                    let selection = h.scene.selection();
                    let count =
                        selection.vertices.len() + selection.edges.len() + selection.faces.len();
                    assert_eq!(
                        count,
                        if through {
                            through_count
                        } else {
                            visible_count
                        },
                        "{profile} {mode:?} through={through}"
                    );
                    let selected = h.scene.digest().unwrap();
                    h.scene.undo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), before["digest"]);
                    h.scene.redo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), selected);
                    let before_noop = h.scene.summary().unwrap();
                    h.lasso(&path, Modifiers::SHIFT);
                    assert_eq!(h.scene.summary().unwrap(), before_noop);
                    assert_eq!(
                        h.commits, 1,
                        "repeating an additive lasso must not add an undo step"
                    );
                    h.lasso(&path, Modifiers::CTRL);
                    assert_eq!(h.commits, 2);
                    let selection = h.scene.selection();
                    assert!(
                        selection.vertices.is_empty()
                            && selection.edges.is_empty()
                            && selection.faces.is_empty()
                    );
                }
            }
        }
    }

    #[test]
    fn lasso_gesture_cancellation_and_invalid_paths_preserve_selection_and_history() {
        for reason in [
            "escape", "focus", "mode", "revision", "camera", "through", "tool", "preview",
            "project", "viewport",
        ] {
            let mut h = Harness::new("Maya");
            h.mode = SelectionMode::Vertex;
            h.tool = Action::LassoSelect;
            let area = h.rect.shrink(10.0);
            let first = area.left_top();
            let second = area.right_top();
            h.pointer(first, None, Modifiers::NONE);
            h.pointer(first, Some((PointerButton::Primary, true)), Modifiers::NONE);
            h.pointer(second, None, Modifiers::NONE);
            assert!(h.box_selection.lasso_drag.is_some());
            match reason {
                "escape" => h.key(Key::Escape),
                "focus" => h.frame(vec![Event::WindowFocused(false)], Modifiers::NONE, false),
                "mode" => {
                    h.mode = SelectionMode::Face;
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "revision" => {
                    h.scene
                        .execute(Command::Rename {
                            object_id: ObjectId(1),
                            name: "Concurrent edit".into(),
                        })
                        .unwrap();
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "camera" => {
                    h.camera.yaw += 0.2;
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "through" => {
                    h.box_selection.through = true;
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "tool" => h.key(Key::W),
                "preview" => {
                    h.preview = Some(Transform {
                        translation: [0., 0., 2.],
                        ..Default::default()
                    });
                    h.frame(vec![], Modifiers::NONE, true);
                }
                "project" => {
                    h.scene = Scene::default();
                    h.frame(vec![], Modifiers::NONE, true);
                }
                _ => {
                    h.screen_size.x += 100.0;
                    h.frame(vec![], Modifiers::NONE, true);
                }
            }
            let before = h.scene.summary().unwrap();
            assert!(!h.box_selection.is_dragging(), "{reason}");
            h.pointer(
                area.right_bottom(),
                Some((PointerButton::Primary, false)),
                Modifiers::NONE,
            );
            assert_eq!(h.scene.summary().unwrap(), before, "{reason}");
            assert_eq!(h.commits, 0, "{reason}");
        }
        let mut h = Harness::new("Blender");
        h.mode = SelectionMode::Vertex;
        h.tool = Action::LassoSelect;
        let before = h.scene.summary().unwrap();
        let center = h.rect.center();
        for path in [
            vec![
                center,
                center + egui::vec2(30.0, 0.0),
                center + egui::vec2(60.0, 0.0),
            ],
            vec![
                center + egui::vec2(-40., -40.),
                center + egui::vec2(40., 40.),
                center + egui::vec2(-40., 40.),
                center + egui::vec2(40., -40.),
            ],
        ] {
            h.lasso(&path, Modifiers::NONE);
            assert_eq!(h.scene.summary().unwrap(), before);
            assert_eq!(h.commits, 0);
            assert!(!h.box_selection.is_dragging());
        }
    }

    #[test]
    fn lasso_respects_active_target_occlusion_hidden_objects_and_displayed_transforms() {
        let mut h = Harness::new("3ds Max");
        h.mode = SelectionMode::Vertex;
        h.camera.set_named_view(crate::viewport::NamedView::Top);
        let full = [
            h.rect.left_top(),
            h.rect.right_top(),
            h.rect.right_bottom(),
            h.rect.left_bottom(),
        ];
        h.scene
            .execute(Command::CreateCube {
                name: "Blocker".into(),
                size: 4.0,
            })
            .unwrap();
        h.scene
            .execute(Command::Transform {
                object_id: ObjectId(2),
                transform: Transform {
                    translation: [0., 0., 3.],
                    ..Default::default()
                },
            })
            .unwrap();
        h.scene
            .execute(Command::SelectObject { id: ObjectId(1) })
            .unwrap();
        let before = h.scene.summary().unwrap();
        assert!(lasso_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            &full,
            h.mode,
            None,
            (SelectionCombine::Replace, false),
        )
        .is_none());
        assert_eq!(h.scene.summary().unwrap(), before);
        let command = lasso_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            &full,
            h.mode,
            None,
            (SelectionCombine::Replace, true),
        )
        .unwrap();
        h.scene.execute(command).unwrap();
        assert_eq!(h.scene.selection().active_object, Some(ObjectId(1)));
        assert_eq!(h.scene.selection().vertices.len(), 8);
        h.scene
            .execute(Command::Hide {
                object_id: ObjectId(1),
                hidden: true,
            })
            .unwrap();
        assert!(lasso_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            &full,
            h.mode,
            None,
            (SelectionCombine::Replace, true),
        )
        .is_none());
        h.scene
            .execute(Command::Hide {
                object_id: ObjectId(1),
                hidden: false,
            })
            .unwrap();
        h.scene
            .execute(Command::Hide {
                object_id: ObjectId(2),
                hidden: true,
            })
            .unwrap();
        h.scene
            .execute(Command::SelectObject { id: ObjectId(1) })
            .unwrap();
        h.camera.target = Vec3::new(6., 0., 0.);
        let transform = Transform {
            translation: [6., 0., 0.],
            ..Default::default()
        };
        let projected = h.camera.project(Vec3::new(7., -1., 1.), h.rect).unwrap();
        let area = egui::Rect::from_center_size(projected, egui::vec2(12., 12.));
        let shifted = [
            area.left_top(),
            area.right_top(),
            area.right_bottom(),
            area.left_bottom(),
        ];
        let selected = lasso_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            &shifted,
            h.mode,
            Some(&transform),
            (SelectionCombine::Replace, true),
        )
        .unwrap();
        assert!(
            matches!(selected, Command::SelectVertices { ref vertex_ids, .. } if vertex_ids.len() == 2)
        );
        assert!(lasso_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            &shifted,
            h.mode,
            None,
            (SelectionCombine::Replace, true),
        )
        .is_none());
        h.scene.execute(Command::ClearSelection).unwrap();
        assert!(lasso_selection_command(
            &h.scene,
            &h.camera,
            h.rect,
            &full,
            h.mode,
            None,
            (SelectionCombine::Replace, true),
        )
        .is_none());
    }

    #[test]
    fn component_gizmo_tools_commit_once_and_undo_in_every_input_profile() {
        use ezee_core::ComponentId as Id;
        for profile in ["3ds Max", "Blender", "Maya", "EZEE"] {
            for mode in [
                SelectionMode::Vertex,
                SelectionMode::Edge,
                SelectionMode::Face,
            ] {
                for tool in [Action::Move, Action::Rotate, Action::Scale] {
                    let mut h = Harness::new(profile);
                    h.components_enabled = true;
                    h.mode = mode;
                    let command = match mode {
                        SelectionMode::Vertex => Command::SelectVertices {
                            object_id: ObjectId(1),
                            vertex_ids: vec![Id(5), Id(6), Id(7), Id(8)],
                        },
                        SelectionMode::Edge => Command::SelectEdges {
                            object_id: ObjectId(1),
                            edges: vec![
                                ezee_core::EdgeRef::new(Id(5), Id(6)).unwrap(),
                                ezee_core::EdgeRef::new(Id(7), Id(8)).unwrap(),
                            ],
                        },
                        _ => Command::SelectFaces {
                            object_id: ObjectId(1),
                            face_ids: vec![Id(10)],
                        },
                    };
                    h.scene.execute(command).unwrap();
                    h.key(match (profile, tool) {
                        ("Blender", Action::Move) => Key::G,
                        ("Blender", Action::Rotate) => Key::R,
                        ("Blender", Action::Scale) => Key::S,
                        (_, Action::Move) => Key::W,
                        (_, Action::Rotate) => Key::E,
                        _ => Key::R,
                    });
                    let before = h.scene.summary().unwrap();
                    let selection = h.scene.selection().clone();
                    let base = h.scene.object(ObjectId(1)).unwrap().clone();
                    let (start, unit) = h.drag_start();
                    let end = start + unit * 0.25;
                    h.pointer(end, None, Modifiers::NONE);
                    assert_eq!(
                        h.scene.summary().unwrap(),
                        before,
                        "{profile} {mode:?} {tool:?}"
                    );
                    h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
                    assert_eq!(h.commits, 1, "{profile} {mode:?} {tool:?}");
                    let edited = h.scene.object(ObjectId(1)).unwrap().clone();
                    assert_ne!(edited.mesh.vertices, base.mesh.vertices);
                    assert_eq!(edited.transform, base.transform);
                    assert_eq!(edited.mesh.faces, base.mesh.faces);
                    assert_eq!(h.scene.selection(), &selection);
                    assert_eq!(h.scene.revision, before["revision"].as_u64().unwrap() + 1);
                    h.scene.undo().unwrap();
                    assert_eq!(h.scene.object(ObjectId(1)).unwrap(), &base);
                    h.scene.redo().unwrap();
                    assert_eq!(h.scene.object(ObjectId(1)).unwrap(), &edited);
                }
            }
        }
    }

    #[test]
    fn component_drags_restore_numeric_drafts_on_escape_or_focus_loss() {
        for cancel in ["escape", "focus", "zero"] {
            let mut h = Harness::new("Maya");
            h.components_enabled = true;
            h.mode = SelectionMode::Face;
            h.tool = Action::Move;
            h.scene
                .execute(Command::SelectFaces {
                    object_id: ObjectId(1),
                    face_ids: vec![ezee_core::ComponentId(10)],
                })
                .unwrap();
            h.preview = Some(Transform {
                translation: [0., 0., 0.2],
                ..Default::default()
            });
            let draft = h.preview.clone();
            let before = h.scene.summary().unwrap();
            let (start, unit) = h.drag_start();
            match cancel {
                "escape" => h.key(Key::Escape),
                "focus" => h.frame(vec![Event::WindowFocused(false)], Modifiers::NONE, false),
                _ => h.pointer(
                    start,
                    Some((PointerButton::Primary, false)),
                    Modifiers::NONE,
                ),
            }
            assert_eq!(h.preview, draft);
            assert!(h.drag.is_none());
            h.pointer(
                start + unit,
                Some((PointerButton::Primary, false)),
                Modifiers::NONE,
            );
            assert_eq!(h.scene.summary().unwrap(), before);
            assert_eq!(h.commits, 0);
        }
    }

    #[test]
    fn component_click_shift_toggle_empty_and_undo_use_the_real_egui_pointer_path() {
        for profile in ["3ds Max", "Blender", "Maya", "EZEE"] {
            for (mode, first, second) in [
                (
                    SelectionMode::Vertex,
                    Vec3::new(1.0, -1.0, 1.0),
                    Vec3::new(1.0, -1.0, -1.0),
                ),
                (
                    SelectionMode::Edge,
                    Vec3::new(1.0, -1.0, 0.0),
                    Vec3::new(0.0, -1.0, 1.0),
                ),
                (
                    SelectionMode::Face,
                    Vec3::new(1.0, 0.0, 0.0),
                    Vec3::new(0.0, 0.0, 1.0),
                ),
            ] {
                let mut h = Harness::new(profile);
                h.mode = mode;
                let count = |h: &Harness| match h.mode {
                    SelectionMode::Vertex => h.scene.selection().vertices.len(),
                    SelectionMode::Edge => h.scene.selection().edges.len(),
                    _ => h.scene.selection().faces.len(),
                };
                let first = h.camera.project(first, h.rect).unwrap();
                let second = h.camera.project(second, h.rect).unwrap();
                h.click(first, false);
                assert_eq!(count(&h), 1, "{profile} {mode:?}");
                h.click(second, true);
                assert_eq!(count(&h), 2, "{profile} {mode:?}");
                h.click(first, true);
                assert_eq!(count(&h), 1);
                let before = h.scene.summary().unwrap();
                h.click(h.rect.min + egui::vec2(10.0, 10.0), true);
                assert_eq!(
                    h.scene.summary().unwrap(),
                    before,
                    "Shift-empty must preserve revision/history"
                );
                h.click(h.rect.min + egui::vec2(10.0, 10.0), false);
                assert!(h.scene.selection().active_object.is_none());
                h.scene.undo().unwrap();
                assert_eq!(h.scene.digest().unwrap(), before["digest"]);
            }
        }
    }

    #[test]
    fn preset_hotkeys_and_axis_drags_commit_one_command_with_undo_redo() {
        for (profile, keys) in [
            ("3ds Max", [Key::W, Key::E, Key::R]),
            ("Blender", [Key::G, Key::R, Key::S]),
            ("Maya", [Key::W, Key::E, Key::R]),
            ("EZEE", [Key::W, Key::E, Key::R]),
        ] {
            for (tool, key) in [Action::Move, Action::Rotate, Action::Scale]
                .into_iter()
                .zip(keys)
            {
                let mut h = Harness::new(profile);
                h.key(key);
                assert_eq!(h.tool, tool);
                let before = h.scene.summary().unwrap();
                let (start, unit) = h.drag_start();
                h.pointer(start + unit * 0.8, None, Modifiers::NONE);
                assert_eq!(
                    h.scene.summary().unwrap(),
                    before,
                    "preview must not mutate source or history"
                );
                let end = start + unit * 1.25;
                h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
                assert!(h.drag.is_none());
                assert!(h.preview.is_none());
                assert_eq!(h.scene.revision, before["revision"].as_u64().unwrap() + 1);
                assert_eq!(h.commits, 1);
                let value = h.scene.object(ObjectId(1)).unwrap().transform.clone();
                let expected = match tool {
                    Action::Move => Transform {
                        translation: [1.25, 0.0, 0.0],
                        ..Default::default()
                    },
                    Action::Scale => Transform {
                        scale: [2.25, 1.0, 1.0],
                        ..Default::default()
                    },
                    _ => Transform {
                        rotation_degrees: [(end.x - start.x - end.y + start.y) * 0.5, 0.0, 0.0],
                        ..Default::default()
                    },
                };
                for (actual, expected) in value
                    .translation
                    .iter()
                    .chain(&value.rotation_degrees)
                    .chain(&value.scale)
                    .zip(
                        expected
                            .translation
                            .iter()
                            .chain(&expected.rotation_degrees)
                            .chain(&expected.scale),
                    )
                {
                    assert!(
                        (actual - expected).abs() < 1.0e-4,
                        "{profile} {tool:?}: {value:?}"
                    );
                }
                h.scene.undo().unwrap();
                assert_eq!(h.scene.digest().unwrap(), before["digest"]);
                h.scene.redo().unwrap();
                assert_eq!(h.scene.object(ObjectId(1)).unwrap().transform, value);
            }
        }
    }

    fn assert_transform_close(actual: &Transform, expected: &Transform) {
        for (actual, expected) in actual
            .translation
            .iter()
            .chain(&actual.rotation_degrees)
            .chain(&actual.scale)
            .zip(
                expected
                    .translation
                    .iter()
                    .chain(&expected.rotation_degrees)
                    .chain(&expected.scale),
            )
        {
            assert!((actual - expected).abs() < 1.0e-4, "{actual} != {expected}");
        }
    }

    fn snapped_delta(tool: Action, unit: egui::Vec2) -> egui::Vec2 {
        if tool == Action::Rotate {
            // 31 horizontal points produce 15.5 degrees, snapping to 20.
            egui::vec2(31.0, 0.0)
        } else {
            // 0.34 units snap to 0.25 m or a 0.4 scale-factor change.
            unit * 0.34
        }
    }

    fn test_snap_settings() -> SnapSettings {
        SnapSettings {
            enabled: true,
            move_increment: 0.25,
            rotation_increment: 10.0,
            scale_increment: 0.2,
            ..Default::default()
        }
    }

    #[test]
    fn snapped_object_drags_use_fixed_origin_and_repeat_without_resnapping_exact_values() {
        for (profile, keys) in [
            ("3ds Max", [Key::W, Key::E, Key::R]),
            ("Blender", [Key::G, Key::R, Key::S]),
            ("Maya", [Key::W, Key::E, Key::R]),
            ("EZEE", [Key::W, Key::E, Key::R]),
        ] {
            for (tool, key) in [Action::Move, Action::Rotate, Action::Scale]
                .into_iter()
                .zip(keys)
            {
                let mut h = Harness::new(profile);
                let mut expected = Transform {
                    translation: [0.13, -0.27, 0.39],
                    rotation_degrees: [7.0, 11.0, 13.0],
                    scale: [2.0, 3.0, 4.0],
                };
                h.scene
                    .execute(Command::Transform {
                        object_id: ObjectId(1),
                        transform: expected.clone(),
                    })
                    .unwrap();
                h.snap = test_snap_settings();
                h.key(key);
                for drag_number in 1..=2 {
                    let before = h.scene.summary().unwrap();
                    let (start, unit) = h.drag_start();
                    let delta = snapped_delta(tool, unit);
                    for factor in [0.2, 1.6, -1.2, 1.0] {
                        h.pointer(start + delta * factor, None, Modifiers::NONE);
                    }
                    match tool {
                        Action::Move => expected.translation[0] += 0.25,
                        Action::Rotate => expected.rotation_degrees[0] += 20.0,
                        Action::Scale => expected.scale[0] *= 1.4,
                        _ => unreachable!(),
                    }
                    assert_transform_close(h.preview.as_ref().unwrap(), &expected);
                    assert_eq!(h.scene.summary().unwrap(), before);
                    h.pointer(
                        start + delta,
                        Some((PointerButton::Primary, false)),
                        Modifiers::NONE,
                    );
                    assert_eq!(h.commits, drag_number, "{profile} {tool:?}");
                    assert_eq!(h.scene.revision, before["revision"].as_u64().unwrap() + 1);
                    assert_transform_close(
                        &h.scene.object(ObjectId(1)).unwrap().transform,
                        &expected,
                    );
                    let after = h.scene.digest().unwrap();
                    h.scene.undo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), before["digest"]);
                    h.scene.redo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), after);
                }
            }
        }
    }

    #[test]
    fn snapped_component_drags_match_commands_in_world_and_local_axes_for_every_mode() {
        use ezee_core::{ComponentId as Id, TransformSpace};
        for space in [TransformSpace::World, TransformSpace::Local] {
            for mode in [
                SelectionMode::Vertex,
                SelectionMode::Edge,
                SelectionMode::Face,
            ] {
                for tool in [Action::Move, Action::Rotate, Action::Scale] {
                    let mut h = Harness::new("Maya");
                    h.components_enabled = true;
                    h.component_space = space;
                    h.mode = mode;
                    h.tool = tool;
                    h.snap = test_snap_settings();
                    h.scene
                        .execute(Command::Transform {
                            object_id: ObjectId(1),
                            transform: Transform {
                                translation: [0.15, 0.25, -0.3],
                                rotation_degrees: [10.0, 25.0, 35.0],
                                scale: [2.0, 1.0, 0.75],
                            },
                        })
                        .unwrap();
                    h.scene
                        .execute(match mode {
                            SelectionMode::Vertex => Command::SelectVertices {
                                object_id: ObjectId(1),
                                vertex_ids: vec![Id(5), Id(6)],
                            },
                            SelectionMode::Edge => Command::SelectEdges {
                                object_id: ObjectId(1),
                                edges: vec![ezee_core::EdgeRef::new(Id(5), Id(6)).unwrap()],
                            },
                            _ => Command::SelectFaces {
                                object_id: ObjectId(1),
                                face_ids: vec![Id(10)],
                            },
                        })
                        .unwrap();
                    let before = h.scene.clone();
                    let before_digest = h.scene.digest().unwrap();
                    let (start, unit) = h.drag_start();
                    let end = start + snapped_delta(tool, unit);
                    h.pointer(end, None, Modifiers::NONE);
                    assert_eq!(h.scene.digest().unwrap(), before_digest);
                    h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
                    assert_eq!(h.commits, 1, "{space:?} {mode:?} {tool:?}");
                    let transform = match tool {
                        Action::Move => Transform {
                            translation: [0.25, 0.0, 0.0],
                            ..Default::default()
                        },
                        Action::Rotate => Transform {
                            rotation_degrees: [20.0, 0.0, 0.0],
                            ..Default::default()
                        },
                        _ => Transform {
                            scale: [1.4, 1.0, 1.0],
                            ..Default::default()
                        },
                    };
                    let mut expected = before;
                    expected.validate().unwrap();
                    expected
                        .execute(Command::TransformComponents {
                            object_id: ObjectId(1),
                            targets: crate::component_transform::targets(&expected, mode),
                            transform,
                            space,
                            pivot: None,
                        })
                        .unwrap();
                    assert_eq!(
                        h.scene.object(ObjectId(1)).unwrap(),
                        expected.object(ObjectId(1)).unwrap(),
                        "{space:?} {mode:?} {tool:?}"
                    );
                    assert_eq!(h.scene.selection(), expected.selection());
                    let after_digest = h.scene.digest().unwrap();
                    h.scene.undo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), before_digest);
                    h.scene.redo().unwrap();
                    assert_eq!(h.scene.digest().unwrap(), after_digest);
                }
            }
        }
    }

    #[test]
    fn snapped_zero_delta_escape_and_focus_loss_restore_exact_numeric_drafts() {
        for component in [false, true] {
            for cancel in ["zero", "escape", "focus"] {
                let mut h = Harness::new("Blender");
                h.snap = test_snap_settings();
                h.tool = Action::Move;
                h.components_enabled = component;
                if component {
                    h.mode = SelectionMode::Face;
                    h.scene
                        .execute(Command::SelectFaces {
                            object_id: ObjectId(1),
                            face_ids: vec![ezee_core::ComponentId(10)],
                        })
                        .unwrap();
                }
                h.preview = Some(Transform {
                    translation: [0.13, 0.0, 0.37],
                    ..Default::default()
                });
                let numeric = h.preview.clone();
                let before = h.scene.summary().unwrap();
                let (start, unit) = h.drag_start();
                match cancel {
                    "escape" => h.key(Key::Escape),
                    "focus" => h.frame(vec![Event::WindowFocused(false)], Modifiers::NONE, false),
                    _ => h.pointer(
                        start + unit * 0.04,
                        Some((PointerButton::Primary, false)),
                        Modifiers::NONE,
                    ),
                }
                assert!(h.drag.is_none());
                assert_eq!(h.preview, numeric, "component={component} {cancel}");
                h.pointer(
                    start + unit,
                    Some((PointerButton::Primary, false)),
                    Modifiers::NONE,
                );
                assert_eq!(h.commits, 0);
                assert_eq!(h.scene.summary().unwrap(), before);
            }
        }
    }

    #[test]
    fn snapped_auto_key_drag_uses_evaluated_pose_and_creates_one_undoable_key() {
        let mut h = Harness::new("Blender");
        h.auto_key = true;
        h.snap = test_snap_settings();
        h.tool = Action::Move;
        for (frame, x) in [(1.0, 0.13), (11.0, 2.13)] {
            h.scene
                .execute(Command::SetTransformKeyframe {
                    object_id: ObjectId(1),
                    keyframe: ezee_core::TransformKeyframe {
                        frame,
                        transform: Transform {
                            translation: [x, 0.0, 0.0],
                            ..Default::default()
                        },
                        interpolation: ezee_core::Interpolation::Linear,
                    },
                })
                .unwrap();
        }
        h.scene.execute(Command::SetFrame { frame: 6.0 }).unwrap();
        let base = h.scene.object(ObjectId(1)).unwrap().transform.clone();
        let mut expected = h
            .scene
            .object(ObjectId(1))
            .unwrap()
            .transform_at(6.0)
            .unwrap();
        h.preview = Some(expected.clone());
        let before = h.scene.digest().unwrap();
        let (start, unit) = h.drag_start();
        let end = start + unit * 0.34;
        h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
        expected.translation[0] += 0.25;
        assert_eq!(h.commits, 1);
        let object = h.scene.object(ObjectId(1)).unwrap();
        assert_eq!(object.transform, base);
        assert_eq!(object.transform_keyframes.len(), 3);
        assert_transform_close(&object.transform_at(6.0).unwrap(), &expected);
        let after = h.scene.digest().unwrap();
        h.scene.undo().unwrap();
        assert_eq!(h.scene.digest().unwrap(), before);
        h.scene.redo().unwrap();
        assert_eq!(h.scene.digest().unwrap(), after);
    }

    #[test]
    fn snapping_settings_are_captured_at_drag_start_and_scale_keeps_positive_floor() {
        let mut h = Harness::new("Blender");
        h.snap = test_snap_settings();
        h.tool = Action::Move;
        let (start, unit) = h.drag_start();
        h.snap.enabled = false;
        h.snap.move_increment = 1.0;
        let end = start + unit * 0.34;
        h.pointer(end, Some((PointerButton::Primary, false)), Modifiers::NONE);
        assert_eq!(
            h.scene.object(ObjectId(1)).unwrap().transform.translation[0],
            0.25
        );
        h.snap = test_snap_settings();
        h.tool = Action::Scale;
        let (start, unit) = h.drag_start();
        h.pointer(
            start - unit * 10.0,
            Some((PointerButton::Primary, false)),
            Modifiers::NONE,
        );
        assert_eq!(
            h.scene.object(ObjectId(1)).unwrap().transform.scale,
            [0.01, 1.0, 1.0]
        );
        assert_eq!(h.commits, 2);
    }

    #[test]
    fn escape_focus_loss_and_zero_net_drags_preserve_scene_and_numeric_preview() {
        for cancel in ["escape", "focus", "zero"] {
            let mut h = Harness::new("Blender");
            h.tool = Action::Move;
            h.preview = Some(Transform {
                translation: [0.0, 0.0, 0.3],
                ..Default::default()
            });
            let original = h.preview.clone();
            let before = h.scene.summary().unwrap();
            let (start, unit) = h.drag_start();
            match cancel {
                "escape" => h.key(Key::Escape),
                "focus" => h.frame(vec![Event::WindowFocused(false)], Modifiers::NONE, false),
                _ => h.pointer(
                    start,
                    Some((PointerButton::Primary, false)),
                    Modifiers::NONE,
                ),
            }
            assert!(h.drag.is_none(), "{cancel}");
            assert_eq!(h.preview, original, "{cancel}");
            assert_eq!(h.scene.summary().unwrap(), before);
            h.pointer(
                start + unit,
                Some((PointerButton::Primary, false)),
                Modifiers::NONE,
            );
            assert_eq!(h.commits, 0, "release after cancellation must not commit");
        }
    }

    #[test]
    fn stale_gestures_cancel_and_releasing_outside_the_viewport_commits_once() {
        let mut h = Harness::new("Maya");
        h.tool = Action::Move;
        let (start, unit) = h.drag_start();
        h.scene
            .execute(Command::Rename {
                object_id: ObjectId(1),
                name: "Concurrent edit".into(),
            })
            .unwrap();
        let before = h.scene.summary().unwrap();
        h.pointer(start + unit, None, Modifiers::NONE);
        assert!(h.drag.is_none());
        assert!(h.preview.is_none());
        h.pointer(
            start + unit,
            Some((PointerButton::Primary, false)),
            Modifiers::NONE,
        );
        assert_eq!(h.scene.summary().unwrap(), before);
        let (start, _) = h.drag_start();
        let outside = egui::pos2(h.rect.right() + 80.0, start.y);
        h.pointer(outside, None, Modifiers::NONE);
        h.pointer(
            outside,
            Some((PointerButton::Primary, false)),
            Modifiers::NONE,
        );
        assert!(h.drag.is_none());
        assert_eq!(h.commits, 1);
        assert_eq!(h.scene.revision, before["revision"].as_u64().unwrap() + 1);
    }

    #[test]
    fn preset_orbit_pan_and_zoom_change_only_the_camera() {
        for (profile, orbit_button, orbit_modifiers, pan_modifiers) in [
            (
                "3ds Max",
                PointerButton::Middle,
                Modifiers::ALT,
                Modifiers::NONE,
            ),
            (
                "Blender",
                PointerButton::Middle,
                Modifiers::NONE,
                Modifiers::SHIFT,
            ),
            (
                "EZEE",
                PointerButton::Middle,
                Modifiers::NONE,
                Modifiers::SHIFT,
            ),
            (
                "Maya",
                PointerButton::Primary,
                Modifiers::ALT,
                Modifiers::ALT,
            ),
        ] {
            let mut h = Harness::new(profile);
            let before = h.scene.summary().unwrap();
            let center = h.rect.center();
            let yaw = h.camera.yaw;
            h.pointer(center, None, orbit_modifiers);
            h.pointer(center, Some((orbit_button, true)), orbit_modifiers);
            h.pointer(center + egui::vec2(30.0, 20.0), None, orbit_modifiers);
            h.pointer(
                center + egui::vec2(30.0, 20.0),
                Some((orbit_button, false)),
                orbit_modifiers,
            );
            assert_ne!(h.camera.yaw, yaw, "{profile}");
            let target = h.camera.target;
            let yaw = h.camera.yaw;
            h.pointer(center, Some((PointerButton::Middle, true)), pan_modifiers);
            h.pointer(center + egui::vec2(40.0, -20.0), None, pan_modifiers);
            h.pointer(
                center + egui::vec2(40.0, -20.0),
                Some((PointerButton::Middle, false)),
                pan_modifiers,
            );
            assert_ne!(h.camera.target, target, "{profile}");
            assert_eq!(h.camera.yaw, yaw, "panning must not orbit");
            let distance = h.camera.distance;
            h.frame(
                vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, 100.0),
                    modifiers: Modifiers::NONE,
                }],
                Modifiers::NONE,
                true,
            );
            assert!(h.camera.distance < distance);
            assert_eq!(h.scene.summary().unwrap(), before);
            assert_eq!(h.commits, 0);
        }
    }

    #[test]
    fn custom_mouse_mapping_changes_orbit_without_changing_keyboard_action() {
        let mut h = Harness::new("Blender");
        let original_move_key = h.profile.shortcut_text(Action::Move);
        h.profile.mouse_navigation_config = Some(crate::keymap::MouseNavigationConfig {
            orbit: crate::keymap::MouseGesture::new(
                crate::keymap::MouseButton::Primary,
                false,
                false,
                false,
            ),
            pan: crate::keymap::MouseGesture::new(
                crate::keymap::MouseButton::Secondary,
                false,
                false,
                false,
            ),
            invert_wheel: false,
        });
        let center = h.rect.center();
        let yaw = h.camera.yaw;
        h.pointer(center, None, eframe::egui::Modifiers::NONE);
        h.pointer(
            center,
            Some((PointerButton::Primary, true)),
            eframe::egui::Modifiers::NONE,
        );
        h.pointer(
            center + egui::vec2(30.0, 20.0),
            None,
            eframe::egui::Modifiers::NONE,
        );
        h.pointer(
            center + egui::vec2(30.0, 20.0),
            Some((PointerButton::Primary, false)),
            eframe::egui::Modifiers::NONE,
        );
        assert_ne!(h.camera.yaw, yaw);
        assert_eq!(h.profile.shortcut_text(Action::Move), original_move_key);
    }

    #[test]
    fn end_on_axes_and_the_gizmo_center_do_not_capture_selection() {
        let mut h = Harness::new("3ds Max");
        h.tool = Action::Move;
        h.camera.yaw = 0.0;
        h.camera.pitch = 0.0;
        let handles = handles(&h.scene, &h.camera, h.rect, h.mode, h.tool, None);
        assert!(!handles.iter().any(|handle| handle.axis == 0));
        assert!(handle_at(&handles, h.rect.center()).is_none());
        h.click(h.rect.center(), false);
        assert_eq!(h.scene.selection().active_object, Some(ObjectId(1)));
    }

    #[test]
    fn picking_and_vertex_markers_follow_the_uncommitted_transform_preview() {
        use ezee_core::{ComponentId, EdgeRef};
        for mode in [
            SelectionMode::Object,
            SelectionMode::Vertex,
            SelectionMode::Edge,
            SelectionMode::Face,
        ] {
            let mut h = Harness::new("Blender");
            h.mode = mode;
            h.camera.target = Vec3::new(0.0, 0.0, 6.0);
            h.preview = Some(Transform {
                translation: [0.0, 0.0, 6.0],
                ..Default::default()
            });
            let source = match mode {
                SelectionMode::Vertex => Vec3::new(1.0, -1.0, 1.0),
                SelectionMode::Edge => Vec3::new(1.0, -1.0, 0.0),
                SelectionMode::Face => Vec3::new(1.0, 0.0, 0.0),
                SelectionMode::Object => Vec3::ZERO,
            };
            let pos = h
                .camera
                .project(source + Vec3::new(0.0, 0.0, 6.0), h.rect)
                .unwrap();
            if mode == SelectionMode::Vertex {
                let markers = h.camera.visible_vertices(
                    &h.scene,
                    h.rect,
                    Some((ObjectId(1), h.preview.as_ref().unwrap())),
                );
                assert!(markers
                    .iter()
                    .any(|(_, vertex, point, _)| *vertex == ComponentId(6)
                        && point.distance(pos) < 1.0e-4));
                assert!(h.camera.pick_vertex(&h.scene, h.rect, pos, None).is_none());
            }
            let before = h.scene.object(ObjectId(1)).unwrap().transform.clone();
            h.click(pos, false);
            assert_eq!(
                h.scene.selection().active_object,
                Some(ObjectId(1)),
                "{mode:?}"
            );
            match mode {
                SelectionMode::Vertex => {
                    assert_eq!(h.scene.selection().vertices, vec![ComponentId(6)])
                }
                SelectionMode::Edge => assert_eq!(
                    h.scene.selection().edges,
                    vec![EdgeRef::new(ComponentId(2), ComponentId(6)).unwrap()]
                ),
                SelectionMode::Face => assert_eq!(h.scene.selection().faces, vec![ComponentId(14)]),
                _ => {}
            }
            assert_eq!(h.scene.object(ObjectId(1)).unwrap().transform, before);
        }
    }

    #[test]
    fn scale_drag_clamps_before_zero_and_keeps_other_axes_unchanged() {
        let mut h = Harness::new("Blender");
        h.key(Key::S);
        let (start, unit) = h.drag_start();
        h.pointer(start - unit * 10.0, None, Modifiers::NONE);
        h.pointer(
            start - unit * 10.0,
            Some((PointerButton::Primary, false)),
            Modifiers::NONE,
        );
        assert_eq!(
            h.scene.object(ObjectId(1)).unwrap().transform.scale,
            [0.01, 1.0, 1.0]
        );
        assert_eq!(h.commits, 1);
    }
}
