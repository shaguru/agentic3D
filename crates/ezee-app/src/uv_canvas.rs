//! Small source/candidate UV layout preview with bounded face selection and drag.
use crate::egui;
use ezee_core::{ComponentId, EdgeRef, Mesh};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Copy, Debug)]
struct LayoutView {
    center: [f64; 2],
    pixels_per_uv: f64,
    rect: egui::Rect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LayoutSelectionOp {
    Replace,
    Add,
    Subtract,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LayoutSelectionMode {
    #[default]
    Islands,
    Corners,
}

/// A face-local handle: shared mesh vertices and coincident UVs stay independent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct UvCorner {
    pub face_id: ComponentId,
    pub index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LayoutGesture {
    pub face_id: ComponentId,
    pub corner: Option<UvCorner>,
    pub delta: [f32; 2],
    pub operation: LayoutSelectionOp,
    pub started: bool,
    pub finished: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct LayoutInteraction {
    drag_face: Option<ComponentId>,
    drag_origin: Option<[f64; 2]>,
    drag_corner: Option<UvCorner>,
    drag_view: Option<LayoutView>,
    drag_operation: Option<LayoutSelectionOp>,
    last_corner: Option<UvCorner>,
}

impl LayoutView {
    fn fit(rect: egui::Rect, points: impl Iterator<Item = [f32; 2]>) -> Self {
        // Always retain the unit tile as a reference, even for partial maps.
        let mut lower = [0.0_f64; 2];
        let mut upper = [1.0_f64; 2];
        for point in points {
            for axis in 0..2 {
                let value = f64::from(point[axis]);
                if value.is_finite() {
                    lower[axis] = lower[axis].min(value);
                    upper[axis] = upper[axis].max(value);
                }
            }
        }
        let available = rect.shrink(16.0);
        let span = [upper[0] - lower[0], upper[1] - lower[1]];
        let scale = (f64::from(available.width()) / span[0])
            .min(f64::from(available.height()) / span[1])
            .max(1.0e-8);
        Self {
            center: [(lower[0] + upper[0]) * 0.5, (lower[1] + upper[1]) * 0.5],
            pixels_per_uv: scale,
            rect,
        }
    }

    fn to_screen(self, point: [f32; 2]) -> egui::Pos2 {
        self.rect.center()
            + egui::vec2(
                ((f64::from(point[0]) - self.center[0]) * self.pixels_per_uv) as f32,
                (-(f64::from(point[1]) - self.center[1]) * self.pixels_per_uv) as f32,
            )
    }

    fn uv_at(self, point: egui::Pos2) -> [f64; 2] {
        let offset = point - self.rect.center();
        [
            self.center[0] + f64::from(offset.x) / self.pixels_per_uv,
            self.center[1] - f64::from(offset.y) / self.pixels_per_uv,
        ]
    }
}

/// UVs are bottom-left oriented; disconnected face corners remain separate.
/// The view is deliberately a diagnostic preview: it makes no implicit edits,
/// welding, selection changes, or projection while the user inspects a draft.
pub(crate) fn draw_uv_layout(
    ui: &mut egui::Ui,
    source: &Mesh,
    candidate: Option<&Mesh>,
    selected: &[ComponentId],
    selected_corners: &[UvCorner],
    mode: LayoutSelectionMode,
    interaction: &mut LayoutInteraction,
) -> Option<LayoutGesture> {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width().max(1.0), 220.0),
        egui::Sense::click_and_drag(),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, egui::Color32::from_rgb(21, 25, 31));
    let fitted_view = LayoutView::fit(
        rect,
        source.uv0.values().flatten().copied().chain(
            candidate
                .into_iter()
                .flat_map(|mesh| mesh.uv0.values().flatten().copied()),
        ),
    );
    // A moving candidate must not change the UV-to-pixel ratio during a drag.
    let view = interaction.drag_view.unwrap_or(fitted_view);
    let tile = egui::Rect::from_two_pos(view.to_screen([0.0, 0.0]), view.to_screen([1.0, 1.0]));
    if tile.width() >= 2.0 {
        // A fixed 8x8 reference grid avoids unbounded work for large UV ranges.
        for row in 0..8 {
            for column in 0..8 {
                let a = view.to_screen([column as f32 / 8.0, row as f32 / 8.0]);
                let b = view.to_screen([(column + 1) as f32 / 8.0, (row + 1) as f32 / 8.0]);
                let color = if (row + column) % 2 == 0 { 37 } else { 45 };
                painter.rect_filled(
                    egui::Rect::from_two_pos(a, b),
                    0.0,
                    egui::Color32::from_gray(color),
                );
            }
        }
    }
    painter.rect_stroke(
        tile,
        0.0,
        egui::Stroke::new(1.0, egui::Color32::from_gray(105)),
        egui::StrokeKind::Inside,
    );
    let selected: BTreeSet<_> = selected.iter().copied().collect();
    let mut truncated = false;
    let mut draw = |mesh: &Mesh, is_candidate: bool| {
        let mut segment_count = 0;
        for (face_id, corners) in &mesh.uv0 {
            if segment_count + corners.len() > 20_000 {
                truncated = true;
                break;
            }
            segment_count += corners.len();
            let chosen = selected.contains(face_id);
            let color = if is_candidate {
                if chosen {
                    egui::Color32::from_rgb(255, 190, 92)
                } else {
                    crate::ACCENT
                }
            } else if candidate.is_some() {
                egui::Color32::from_gray(110)
            } else if chosen {
                egui::Color32::from_rgb(255, 190, 92)
            } else {
                crate::ACCENT
            };
            let points: Vec<_> = corners.iter().map(|point| view.to_screen(*point)).collect();
            if points.len() >= 2 {
                let mut closed = points.clone();
                closed.push(points[0]);
                painter.add(egui::Shape::line(
                    closed,
                    egui::Stroke::new(if chosen { 1.8 } else { 1.0 }, color),
                ));
                if corners.len() <= 64 || mode == LayoutSelectionMode::Corners {
                    for (index, point) in points.into_iter().enumerate() {
                        let corner_selected = mode == LayoutSelectionMode::Corners
                            && (is_candidate || candidate.is_none())
                            && selected_corners.contains(&UvCorner {
                                face_id: *face_id,
                                index,
                            });
                        painter.circle_filled(
                            point,
                            if corner_selected { 4.0 } else { 1.7 },
                            if corner_selected {
                                egui::Color32::from_rgb(255, 190, 92)
                            } else {
                                color
                            },
                        );
                    }
                }
            }
        }
    };
    draw(source, false);
    if let Some(candidate) = candidate {
        draw(candidate, true);
    }
    painter.text(
        rect.left_top() + egui::vec2(6.0, 5.0),
        egui::Align2::LEFT_TOP,
        "UV0 · bottom-left origin",
        egui::FontId::proportional(10.0),
        egui::Color32::LIGHT_GRAY,
    );
    painter.text(
        view.to_screen([0.0, 0.0]) + egui::vec2(3.0, -3.0),
        egui::Align2::LEFT_BOTTOM,
        "0,0",
        egui::FontId::monospace(9.0),
        egui::Color32::GRAY,
    );
    painter.text(
        view.to_screen([1.0, 1.0]) + egui::vec2(-3.0, 3.0),
        egui::Align2::RIGHT_TOP,
        "1,1",
        egui::FontId::monospace(9.0),
        egui::Color32::GRAY,
    );
    let operation = ui.input(|input| {
        if input.modifiers.ctrl {
            LayoutSelectionOp::Subtract
        } else if input.modifiers.shift {
            LayoutSelectionOp::Add
        } else {
            LayoutSelectionOp::Replace
        }
    });
    let mut gesture = None;
    let hit_mesh = if mode == LayoutSelectionMode::Corners {
        candidate.unwrap_or(source)
    } else {
        source
    };
    if response.drag_started() {
        if let Some(pointer) = ui.input(|input| input.pointer.press_origin()) {
            let uv = view.uv_at(pointer);
            let corner = (mode == LayoutSelectionMode::Corners)
                .then(|| {
                    pick_uv_corner(
                        hit_mesh,
                        view,
                        pointer,
                        selected_corners,
                        interaction.last_corner,
                        false,
                    )
                })
                .flatten();
            let face = if mode == LayoutSelectionMode::Corners {
                corner.map(|corner| corner.face_id)
            } else {
                face_at_uv(source, uv)
            };
            if let Some(face_id) = face {
                interaction.drag_face = Some(face_id);
                interaction.drag_origin = Some(uv);
                interaction.drag_corner = corner;
                interaction.drag_view = Some(view);
                interaction.drag_operation = Some(operation);
                if corner.is_some() {
                    interaction.last_corner = corner;
                }
                gesture = Some(LayoutGesture {
                    face_id,
                    corner,
                    delta: [0.0; 2],
                    operation,
                    started: true,
                    finished: false,
                });
            }
        }
    } else if response.dragged() {
        if let (Some(face_id), Some(origin), Some(pointer)) = (
            interaction.drag_face,
            interaction.drag_origin,
            response.interact_pointer_pos(),
        ) {
            let current = view.uv_at(pointer);
            gesture = Some(LayoutGesture {
                face_id,
                corner: interaction.drag_corner,
                delta: [
                    (current[0] - origin[0]) as f32,
                    (current[1] - origin[1]) as f32,
                ],
                operation: interaction.drag_operation.unwrap_or(operation),
                started: false,
                finished: false,
            });
        }
    } else if response.clicked() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let corner = (mode == LayoutSelectionMode::Corners)
                .then(|| {
                    pick_uv_corner(
                        hit_mesh,
                        view,
                        pointer,
                        selected_corners,
                        interaction.last_corner,
                        operation != LayoutSelectionOp::Subtract,
                    )
                })
                .flatten();
            let face = if mode == LayoutSelectionMode::Corners {
                corner.map(|corner| corner.face_id)
            } else {
                face_at_uv(source, view.uv_at(pointer))
            };
            if let Some(face_id) = face {
                if corner.is_some() {
                    interaction.last_corner = corner;
                }
                gesture = Some(LayoutGesture {
                    face_id,
                    corner,
                    delta: [0.0; 2],
                    operation,
                    started: false,
                    finished: true,
                });
            }
        }
    }
    if response.drag_stopped() {
        if let Some(face_id) = interaction.drag_face.take() {
            let delta = interaction
                .drag_origin
                .and_then(|origin| {
                    response.interact_pointer_pos().map(|pointer| {
                        let current = view.uv_at(pointer);
                        [
                            (current[0] - origin[0]) as f32,
                            (current[1] - origin[1]) as f32,
                        ]
                    })
                })
                .unwrap_or([0.0; 2]);
            interaction.drag_origin = None;
            gesture = Some(LayoutGesture {
                face_id,
                corner: interaction.drag_corner.take(),
                delta,
                operation: interaction.drag_operation.take().unwrap_or(operation),
                started: false,
                finished: true,
            });
            interaction.drag_view = None;
        }
    }
    if let Some(pointer) = response.hover_pos() {
        let [u, v] = view.uv_at(pointer);
        let hint = if mode == LayoutSelectionMode::Corners {
            "Click a corner; repeat clicks cycle coincident face-local handles. Drag selected corners. Shift adds, Ctrl subtracts."
        } else {
            "Click a face to select its UV island; drag to translate it. Shift adds, Ctrl subtracts."
        };
        response.on_hover_text(format!(
            "U {u:.4}, V {v:.4}\n{hint}\nGray: source · teal: result · gold: selected"
        ));
    }
    ui.small(if mode == LayoutSelectionMode::Corners {
        "Corner mode · gold: selected handles · repeat clicks cycle overlaps · gray: source"
    } else if candidate.is_some() {
        "Gray: source · teal: candidate · gold: selected · drag an island to translate"
    } else {
        "Teal: mapped UV0 · gold: selected · drag an island to translate"
    });
    if truncated {
        ui.small("Layout drawing capped at 20,000 corners per layer; the command edits all targeted faces.");
    }
    gesture
}

fn pick_uv_corner(
    mesh: &Mesh,
    view: LayoutView,
    pointer: egui::Pos2,
    selected: &[UvCorner],
    previous: Option<UvCorner>,
    cycle: bool,
) -> Option<UvCorner> {
    let mut hits = Vec::new();
    let mut count = 0;
    for (face_id, corners) in &mesh.uv0 {
        if count + corners.len() > 20_000 {
            break;
        }
        count += corners.len();
        for (index, uv) in corners.iter().enumerate() {
            let distance = view.to_screen(*uv).distance_sq(pointer);
            if distance.is_finite() && distance <= 64.0 {
                hits.push((
                    distance,
                    UvCorner {
                        face_id: *face_id,
                        index,
                    },
                ));
            }
        }
    }
    hits.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let nearest = hits.first()?.1;
    let nearest_point = view.to_screen(mesh.uv0[&nearest.face_id][nearest.index]);
    // Only cycle handles at the same rendered position, not nearby corners.
    let coincident: Vec<_> = hits
        .into_iter()
        .filter(|(_, handle)| {
            view.to_screen(mesh.uv0[&handle.face_id][handle.index])
                .distance_sq(nearest_point)
                <= 0.01
        })
        .map(|(_, handle)| handle)
        .collect();
    if cycle {
        let index = previous
            .and_then(|handle| coincident.iter().position(|hit| *hit == handle))
            .map_or(0, |index| (index + 1) % coincident.len());
        Some(coincident[index])
    } else {
        previous
            .filter(|handle| coincident.contains(handle) && selected.contains(handle))
            .or_else(|| {
                coincident
                    .iter()
                    .find(|handle| selected.contains(handle))
                    .copied()
            })
            .or_else(|| coincident.first().copied())
    }
}

/// Return the deterministic UV island containing `seed`.
///
/// Two source faces are in the same island when they share a mesh edge and
/// the UV corner at each endpoint of that edge has the same coordinate on
/// both faces. A mismatch at either endpoint is a UV seam and stops traversal.
/// The result is session-local: it only contains face IDs and never mutates
/// the mesh or the persisted scene selection.
pub(crate) fn uv_island_faces(mesh: &Mesh, seed: ComponentId) -> Vec<ComponentId> {
    let Some(seed_face) = mesh.faces.iter().find(|face| face.id == seed) else {
        return Vec::new();
    };
    let Some(seed_uv) = mesh.uv0.get(&seed_face.id) else {
        return Vec::new();
    };
    if seed_uv.len() != seed_face.vertices.len() || seed_uv.len() < 3 {
        return Vec::new();
    }

    // Each edge stores the face and UV coordinate associated with each
    // endpoint. Keeping endpoint IDs (rather than relying on winding) makes
    // the comparison robust to opposite face winding.
    type IncidentFace = (ComponentId, [([f32; 2], ComponentId); 2]);
    let mut edges = BTreeMap::<EdgeRef, Vec<IncidentFace>>::new();
    for face in &mesh.faces {
        let Some(uv) = mesh.uv0.get(&face.id) else {
            continue;
        };
        if uv.len() != face.vertices.len() || uv.len() < 3 {
            continue;
        }
        for index in 0..face.vertices.len() {
            let next = (index + 1) % face.vertices.len();
            let Ok(edge) = EdgeRef::new(face.vertices[index], face.vertices[next]) else {
                continue;
            };
            edges.entry(edge).or_default().push((
                face.id,
                [
                    (uv[index], face.vertices[index]),
                    (uv[next], face.vertices[next]),
                ],
            ));
        }
    }

    let mut neighbors: BTreeMap<ComponentId, BTreeSet<ComponentId>> = BTreeMap::new();
    for incidents in edges.values() {
        for (left_index, (left_face, left_corners)) in incidents.iter().enumerate() {
            for (right_face, right_corners) in incidents.iter().skip(left_index + 1) {
                if left_face == right_face {
                    continue;
                }
                let matching = left_corners.iter().all(|(left_uv, left_vertex)| {
                    right_corners.iter().any(|(right_uv, right_vertex)| {
                        left_vertex == right_vertex && uv_corner_matches(*left_uv, *right_uv)
                    })
                });
                if matching {
                    neighbors.entry(*left_face).or_default().insert(*right_face);
                    neighbors.entry(*right_face).or_default().insert(*left_face);
                }
            }
        }
    }

    let mut island = BTreeSet::from([seed]);
    let mut pending = VecDeque::from([seed]);
    while let Some(face) = pending.pop_front() {
        for neighbor in neighbors.get(&face).into_iter().flatten() {
            if island.insert(*neighbor) {
                pending.push_back(*neighbor);
            }
        }
    }
    island.into_iter().collect()
}

fn uv_corner_matches(left: [f32; 2], right: [f32; 2]) -> bool {
    left[0].is_finite()
        && left[1].is_finite()
        && right[0].is_finite()
        && right[1].is_finite()
        && (left[0] - right[0]).abs() <= 1.0e-6
        && (left[1] - right[1]).abs() <= 1.0e-6
}

fn face_at_uv(mesh: &Mesh, point: [f64; 2]) -> Option<ComponentId> {
    mesh.uv0.iter().find_map(|(face_id, corners)| {
        if corners.len() < 3 {
            return None;
        }
        let mut inside = false;
        for index in 0..corners.len() {
            let a = corners[index];
            let b = corners[(index + 1) % corners.len()];
            let ax = f64::from(a[0]);
            let ay = f64::from(a[1]);
            let bx = f64::from(b[0]);
            let by = f64::from(b[1]);
            if (ay > point[1]) != (by > point[1])
                && point[0] < (bx - ax) * (point[1] - ay) / (by - ay) + ax
            {
                inside = !inside;
            }
        }
        inside.then_some(*face_id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ezee_core::FaceUv;

    #[test]
    fn uv_corner_hits_cycle_coincident_handles_and_use_candidate_coordinates() {
        let source = Mesh::plane("UV corners", 2.0, 1.0, 2, 1).unwrap();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 220.0));
        let view = LayoutView::fit(rect, source.uv0.values().flatten().copied());
        let mut found = None;
        for (face_id, corners) in &source.uv0 {
            for (index, uv) in corners.iter().enumerate() {
                let a = UvCorner {
                    face_id: *face_id,
                    index,
                };
                let first =
                    pick_uv_corner(&source, view, view.to_screen(*uv), &[], None, true).unwrap();
                let next =
                    pick_uv_corner(&source, view, view.to_screen(*uv), &[], Some(first), true)
                        .unwrap();
                if first != next {
                    found = Some((a, first, next));
                    break;
                }
            }
        }
        let (_, a, b) = found.expect("shared corners are independently pickable");
        let pointer = view.to_screen(source.uv0[&a.face_id][a.index]);
        assert_eq!(
            pick_uv_corner(&source, view, pointer, &[], Some(b), true),
            Some(a)
        );
        assert_eq!(
            pick_uv_corner(&source, view, pointer, &[b], Some(a), false),
            Some(b),
            "drag prefers selected independent handle"
        );
        let mut candidate = source.clone();
        candidate.uv0.get_mut(&a.face_id).unwrap()[a.index] = [2.0, 1.75];
        let view = LayoutView::fit(
            rect,
            source
                .uv0
                .values()
                .flatten()
                .chain(candidate.uv0.values().flatten())
                .copied(),
        );
        let moved = view.to_screen([2.0, 1.75]);
        assert_eq!(
            pick_uv_corner(&candidate, view, moved, &[], None, true),
            Some(a)
        );
        assert_eq!(pick_uv_corner(&source, view, moved, &[], None, true), None);
        assert_eq!(
            pick_uv_corner(&candidate, view, rect.left_top(), &[], None, true),
            None
        );
    }

    fn corner_frame(
        context: &egui::Context,
        source: &Mesh,
        candidate: &Mesh,
        selected: &[UvCorner],
        interaction: &mut LayoutInteraction,
        events: Vec<egui::Event>,
    ) -> (Option<LayoutGesture>, LayoutView) {
        let mut gesture = None;
        let mut view = None;
        let _ = context.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(600.0, 450.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let rect = egui::Rect::from_min_size(
                        ui.cursor().min,
                        egui::vec2(ui.available_width(), 220.0),
                    );
                    view = Some(LayoutView::fit(
                        rect,
                        source
                            .uv0
                            .values()
                            .flatten()
                            .chain(candidate.uv0.values().flatten())
                            .copied(),
                    ));
                    gesture = draw_uv_layout(
                        ui,
                        source,
                        Some(candidate),
                        &[],
                        selected,
                        LayoutSelectionMode::Corners,
                        interaction,
                    );
                });
            },
        );
        (gesture, view.unwrap())
    }

    #[test]
    fn uv_corner_canvas_pointer_drag_keeps_candidate_hit_and_frozen_view() {
        let source = Mesh::plane("UV corner drag", 1.0, 1.0, 1, 1).unwrap();
        let handle = UvCorner {
            face_id: source.faces[0].id,
            index: 0,
        };
        let mut candidate = source.clone();
        candidate.uv0.get_mut(&handle.face_id).unwrap()[0] = [1.5, 1.5];
        let context = egui::Context::default();
        let mut interaction = LayoutInteraction::default();
        let (_, view) = corner_frame(
            &context,
            &source,
            &candidate,
            &[handle],
            &mut interaction,
            vec![],
        );
        let start = view.to_screen([1.5, 1.5]);
        let button = |position, pressed| egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        corner_frame(
            &context,
            &source,
            &candidate,
            &[handle],
            &mut interaction,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        let moved = start + egui::vec2(25.0, -12.0);
        let (started, _) = corner_frame(
            &context,
            &source,
            &candidate,
            &[handle],
            &mut interaction,
            vec![egui::Event::PointerMoved(moved)],
        );
        assert_eq!(started.unwrap().corner, Some(handle));
        candidate.uv0.get_mut(&handle.face_id).unwrap()[0] = [10.0, 10.0];
        let (dragged, _) = corner_frame(
            &context,
            &source,
            &candidate,
            &[handle],
            &mut interaction,
            vec![egui::Event::PointerMoved(moved + egui::vec2(10.0, 0.0))],
        );
        let dragged = dragged.unwrap();
        assert_eq!(dragged.corner, Some(handle));
        assert!((dragged.delta[0] - (35.0 / view.pixels_per_uv) as f32).abs() < 1.0e-5);
        assert!((dragged.delta[1] - (12.0 / view.pixels_per_uv) as f32).abs() < 1.0e-5);
        let (finished, _) = corner_frame(
            &context,
            &source,
            &candidate,
            &[handle],
            &mut interaction,
            vec![button(moved, false)],
        );
        assert!(finished.unwrap().finished);
        assert!(interaction.drag_view.is_none());
    }

    #[test]
    fn uv_layout_preserves_bottom_left_orientation_and_round_trips_extreme_ranges() {
        for range in [1.0, 1.0e6] {
            let rect = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(250.0, 220.0));
            let points = [[-range, range], [range, -range]];
            let view = LayoutView::fit(rect, points.into_iter());
            assert!(view.to_screen([0.0, 1.0]).y < view.to_screen([0.0, 0.0]).y);
            for point in points {
                let screen = view.to_screen(point);
                assert!(rect.contains(screen));
                let restored = view.uv_at(screen);
                assert!((restored[0] - f64::from(point[0])).abs() < f64::from(range) * 1.0e-6);
                assert!((restored[1] - f64::from(point[1])).abs() < f64::from(range) * 1.0e-6);
            }
        }
    }

    #[test]
    fn face_hit_testing_is_deterministic_and_rejects_outside_points() {
        let mut mesh = Mesh::plane("UV", 2.0, 2.0, 1, 1).unwrap();
        let face = mesh.faces[0].id;
        assert_eq!(face_at_uv(&mesh, [0.5, 0.5]), Some(face));
        assert_eq!(face_at_uv(&mesh, [-0.1, 0.5]), None);
        mesh.uv0.get_mut(&face).unwrap().reverse();
        assert_eq!(face_at_uv(&mesh, [0.5, 0.5]), Some(face));
    }

    #[test]
    fn uv_islands_follow_matching_shared_corners_and_stop_at_seams() {
        let mut mesh = Mesh::plane("UV", 2.0, 1.0, 2, 1).unwrap();
        let left = mesh.faces[0].id;
        let right = mesh.faces[1].id;
        mesh.set_uv0(&[
            FaceUv {
                face_id: left,
                corners: vec![[0.0, 0.0], [0.5, 0.0], [0.5, 1.0], [0.0, 1.0]],
            },
            FaceUv {
                face_id: right,
                corners: vec![[0.5, 0.0], [1.0, 0.0], [1.0, 1.0], [0.5, 1.0]],
            },
        ])
        .unwrap();
        assert_eq!(uv_island_faces(&mesh, left), vec![left, right]);
        mesh.uv0.get_mut(&right).unwrap()[0][1] += 0.25;
        assert_eq!(uv_island_faces(&mesh, left), vec![left]);
        assert_eq!(uv_island_faces(&mesh, right), vec![right]);
    }

    #[test]
    fn uv_island_selection_is_empty_for_unmapped_or_unknown_faces() {
        let mut mesh = Mesh::plane("UV", 1.0, 1.0, 1, 1).unwrap();
        let face = mesh.faces[0].id;
        mesh.uv0.clear();
        assert!(uv_island_faces(&mesh, face).is_empty());
        assert!(uv_island_faces(&mesh, ComponentId(999_999)).is_empty());
    }
}
