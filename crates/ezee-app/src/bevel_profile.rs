//! Small, dependency-free normalized profile editor shared by bevel drafts.
use crate::{named_button, named_checkbox, named_number, named_slider};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};

const MIN_STEP: f32 = 0.0001;

/// Seed a convex quarter profile. Factors multiply the two face-setback vectors.
pub(crate) fn rounded_profile(segments: u32, profile: f32) -> Vec<[f32; 2]> {
    let segments = segments.clamp(1, 16);
    let weight = std::f32::consts::FRAC_1_SQRT_2 * profile / (1.0 - profile);
    (0..=segments)
        .map(|index| {
            let t = index as f32 / segments as f32;
            let u = 1.0 - t;
            let denominator = u * u + 2.0 * weight * u * t + t * t;
            [u * u / denominator, t * t / denominator]
        })
        .collect()
}

fn clockwise(points: &[[f32; 2]]) -> bool {
    points
        .windows(2)
        .all(|pair| pair[0][0] - pair[1][0] > 1.0e-6 && pair[1][1] - pair[0][1] > 1.0e-6)
        && points.windows(3).all(|triple| {
            let a = [triple[1][0] - triple[0][0], triple[1][1] - triple[0][1]];
            let b = [triple[2][0] - triple[1][0], triple[2][1] - triple[1][1]];
            a[0] * b[1] - a[1] * b[0] < -1.0e-6
        })
}

/// Insert a real convex bend, rather than a redundant collinear profile plane.
fn insert_point(points: &mut Vec<[f32; 2]>) -> bool {
    if points.len() < 2 || points.len() >= 17 || !clockwise(points) {
        return false;
    }
    let Some((index, pair)) = points.windows(2).enumerate().max_by(|(_, a), (_, b)| {
        let squared = |p: &[[f32; 2]]| (p[1][0] - p[0][0]).powi(2) + (p[1][1] - p[0][1]).powi(2);
        squared(a).total_cmp(&squared(b))
    }) else {
        return false;
    };
    let delta = [pair[1][0] - pair[0][0], pair[1][1] - pair[0][1]];
    let middle = [
        (pair[0][0] + pair[1][0]) * 0.5,
        (pair[0][1] + pair[1][1]) * 0.5,
    ];
    let length = delta[0].hypot(delta[1]);
    let inward = [-delta[1] / length, delta[0] / length];
    let mut distance = (-delta[0]).min(delta[1]) * 0.1;
    for _ in 0..20 {
        let mut candidate = points.clone();
        candidate.insert(
            index + 1,
            [
                middle[0] + inward[0] * distance,
                middle[1] + inward[1] * distance,
            ],
        );
        if clockwise(&candidate) {
            *points = candidate;
            return true;
        }
        distance *= 0.5;
    }
    false
}

fn move_point(points: &mut [[f32; 2]], index: usize, point: [f32; 2]) {
    if index == 0 || index + 1 >= points.len() {
        return;
    }
    let before = points[index - 1];
    let after = points[index + 1];
    // Retain a recoverable monotone draft. Convexity is validated by the core;
    // invalid bends display the same error as the corresponding agent command.
    let x_low = after[0] + MIN_STEP;
    let x_high = before[0] - MIN_STEP;
    let y_low = before[1] + MIN_STEP;
    let y_high = after[1] - MIN_STEP;
    if x_low <= x_high && y_low <= y_high {
        points[index] = [point[0].clamp(x_low, x_high), point[1].clamp(y_low, y_high)];
    }
}

/// Draw a scalar/profile-curve switch and edit normalized sample points.
pub(crate) fn controls(
    ui: &mut egui::Ui,
    segments: &mut u32,
    scalar: &mut f32,
    curve: &mut Option<Vec<[f32; 2]>>,
) {
    let mut custom = curve.is_some();
    if named_checkbox(
        ui.checkbox(&mut custom, "Custom profile curve"),
        "Use custom bevel profile curve",
        custom,
    )
    .changed()
    {
        *curve = custom.then(|| rounded_profile((*segments).max(2), *scalar));
    }
    if let Some(points) = curve {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{} segments", points.len().saturating_sub(1)));
            if named_button(
                ui.add_enabled(
                    points.len() < 17 && clockwise(points),
                    egui::Button::new("Add point"),
                ),
                "Add bevel profile point",
            )
            .clicked()
            {
                insert_point(points);
            }
            if named_button(
                ui.button("Rounded")
                    .on_hover_text("Replace the curve with a rounded quarter profile"),
                "Use rounded bevel profile",
            )
            .clicked()
            {
                *points = rounded_profile((points.len().saturating_sub(1) as u32).max(2), 0.5);
            }
            if named_button(ui.button("Chamfer"), "Use chamfer bevel profile").clicked() {
                *points = vec![[1.0, 0.0], [0.0, 1.0]];
            }
        });
        graph(ui, points);
        let mut remove = None;
        egui::Grid::new(ui.id().with("profile-points"))
            .num_columns(4)
            .spacing(Vec2::new(5.0, 3.0))
            .show(ui, |ui| {
                ui.small("Point");
                ui.small("Face 1");
                ui.small("Face 2");
                ui.end_row();
                for index in 0..points.len() {
                    ui.label(format!("{}", index + 1));
                    if index == 0 || index + 1 == points.len() {
                        ui.monospace(format!("{:.3}", points[index][0]));
                        ui.monospace(format!("{:.3}", points[index][1]));
                        ui.small("Fixed");
                    } else {
                        let mut point = points[index];
                        let x = named_number(
                            ui.add(
                                egui::DragValue::new(&mut point[0])
                                    .speed(0.005)
                                    .range(0.0..=1.0)
                                    .max_decimals(4),
                            ),
                            &format!("Bevel profile point {} face 1", index + 1),
                            f64::from(point[0]),
                        );
                        let y = named_number(
                            ui.add(
                                egui::DragValue::new(&mut point[1])
                                    .speed(0.005)
                                    .range(0.0..=1.0)
                                    .max_decimals(4),
                            ),
                            &format!("Bevel profile point {} face 2", index + 1),
                            f64::from(point[1]),
                        );
                        if x.changed() || y.changed() {
                            move_point(points, index, point);
                        }
                        if named_button(
                            ui.small_button("Remove"),
                            &format!("Remove bevel profile point {}", index + 1),
                        )
                        .clicked()
                        {
                            remove = Some(index);
                        }
                    }
                    ui.end_row();
                }
            });
        if let Some(index) = remove {
            points.remove(index);
        }
        *segments = points.len().saturating_sub(1) as u32;
        ui.small("Drag the interior dots or edit setback factors. Points must form a convex curve from Face 1 to Face 2.");
    } else {
        ui.horizontal(|ui| {
            let label = ui.label("Segments");
            let response = ui
                .add(egui::DragValue::new(segments).range(1..=16))
                .labelled_by(label.id);
            named_number(response, "Bevel profile segments", f64::from(*segments));
        });
        named_slider(
            ui.add(egui::Slider::new(scalar, 0.05..=0.95).text("Profile")),
            "Bevel profile",
            f64::from(*scalar),
        );
        ui.small("Profile 0.5 is circular; one segment is flat.");
    }
}

fn graph(ui: &mut egui::Ui, points: &mut [[f32; 2]]) -> Rect {
    let size = Vec2::new(ui.available_width().clamp(120.0, 270.0), 145.0);
    let (outer, _) = ui.allocate_exact_size(size, Sense::hover());
    let rect = Rect::from_min_max(
        outer.min + Vec2::new(26.0, 8.0),
        outer.max - Vec2::new(8.0, 23.0),
    );
    let position = |point: [f32; 2]| {
        Pos2::new(
            rect.left() + point[0] * rect.width(),
            rect.bottom() - point[1] * rect.height(),
        )
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 2.0, Color32::from_gray(27));
    for step in 0..=4 {
        let t = step as f32 / 4.0;
        painter.line_segment(
            [position([t, 0.0]), position([t, 1.0])],
            Stroke::new(1.0, Color32::from_gray(52)),
        );
        painter.line_segment(
            [position([0.0, t]), position([1.0, t])],
            Stroke::new(1.0, Color32::from_gray(52)),
        );
    }
    let text_style = egui::TextStyle::Small.resolve(ui.style());
    painter.text(
        Pos2::new(rect.center().x, outer.bottom() - 3.0),
        egui::Align2::CENTER_BOTTOM,
        "Face 1 setback",
        text_style.clone(),
        Color32::GRAY,
    );
    painter.text(
        Pos2::new(outer.left() + 2.0, rect.top()),
        egui::Align2::LEFT_TOP,
        "1",
        text_style.clone(),
        Color32::GRAY,
    );
    painter.text(
        Pos2::new(rect.left() - 4.0, rect.bottom()),
        egui::Align2::RIGHT_BOTTOM,
        "0",
        text_style.clone(),
        Color32::GRAY,
    );
    painter.text(
        Pos2::new(rect.right(), rect.bottom() + 2.0),
        egui::Align2::RIGHT_TOP,
        "1",
        text_style,
        Color32::GRAY,
    );
    for pair in points.windows(2) {
        painter.line_segment(
            [position(pair[0]), position(pair[1])],
            Stroke::new(2.0, crate::ACCENT),
        );
    }
    for index in 0..points.len() {
        let at = position(points[index]);
        let endpoint = index == 0 || index + 1 == points.len();
        let response = ui.interact(
            Rect::from_center_size(at, Vec2::splat(16.0)),
            ui.id().with(("profile-point", index)),
            if endpoint {
                Sense::hover()
            } else {
                Sense::drag()
            },
        );
        if response.dragged() {
            if let Some(pointer) = response.interact_pointer_pos() {
                move_point(
                    points,
                    index,
                    [
                        (pointer.x - rect.left()) / rect.width(),
                        (rect.bottom() - pointer.y) / rect.height(),
                    ],
                );
            }
        }
        ui.painter().circle_filled(
            position(points[index]),
            if endpoint { 3.0 } else { 4.5 },
            if response.hovered() || response.dragged() {
                Color32::WHITE
            } else {
                crate::ACCENT
            },
        );
        response.on_hover_text(if endpoint {
            "Fixed profile endpoint".into()
        } else {
            format!(
                "Point {}: [{:.4}, {:.4}]",
                index + 1,
                points[index][0],
                points[index][1]
            )
        });
    }
    ui.small("Vertical: Face 2 setback");
    rect
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounded_insert_remove_and_drag_keep_a_bounded_editable_profile() {
        let mut curve = rounded_profile(4, 0.5);
        assert_eq!(curve.first(), Some(&[1.0, 0.0]));
        assert_eq!(curve.last(), Some(&[0.0, 1.0]));
        assert!(clockwise(&curve));
        assert!(insert_point(&mut curve));
        assert_eq!(curve.len(), 6);
        assert!(clockwise(&curve));
        let mut chamfer = vec![[1.0, 0.0], [0.0, 1.0]];
        assert!(insert_point(&mut chamfer));
        assert!(clockwise(&chamfer));
        move_point(&mut curve, 1, [2.0, -2.0]);
        assert!(curve[1][0] < curve[0][0] && curve[1][0] > curve[2][0]);
        assert!(curve[1][1] > curve[0][1] && curve[1][1] < curve[2][1]);
        let original = curve[0];
        move_point(&mut curve, 0, [0.5, 0.5]);
        assert_eq!(curve[0], original);
        while curve.len() > 2 {
            curve.remove(1);
        }
        assert_eq!(curve, vec![[1.0, 0.0], [0.0, 1.0]]);
        let mut maximum = rounded_profile(16, 0.5);
        assert!(!insert_point(&mut maximum));
    }

    #[test]
    fn profile_graph_pointer_drag_edits_only_the_interior_sample() {
        let context = egui::Context::default();
        let mut points = vec![[1.0, 0.0], [0.2, 0.35], [0.0, 1.0]];
        let mut draw = |events| {
            let mut rect = Rect::NOTHING;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 400.0))),
                events,
                ..Default::default()
            };
            let _ = context.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    rect = graph(ui, &mut points);
                });
            });
            rect
        };
        let rect = draw(Vec::new());
        let start = Pos2::new(
            rect.left() + rect.width() * 0.2,
            rect.bottom() - rect.height() * 0.35,
        );
        draw(vec![
            egui::Event::PointerMoved(start),
            egui::Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
        ]);
        let end = start + Vec2::new(18.0, -12.0);
        draw(vec![egui::Event::PointerMoved(end)]);
        draw(vec![egui::Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        }]);
        assert_eq!(points[0], [1.0, 0.0]);
        assert_eq!(points[2], [0.0, 1.0]);
        assert!(points[1][0] > 0.2 && points[1][1] > 0.35);
    }
}
