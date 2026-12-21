//! Absolute origin-aligned world grid, preserving captured Move constraints.
use crate::{vertex_snap::Constraint, viewport::Camera};
use eframe::egui;
use glam::{DVec3, Vec3};

// Leave ample integer precision for rounding and the neighboring ±1 search.
const MAX_GRID_TICK: f64 = 1_125_899_906_842_624.0; // 2^50

#[derive(Clone, Debug)]
pub(crate) struct GridSnapWitness {
    #[cfg(test)]
    pub world: Vec3,
    pub screen: egui::Pos2,
    /// World dimensions constrained to grid coordinates; other dimensions
    /// stay on the captured line/plane and may remain off the world lattice.
    pub dimensions: Vec<usize>,
    pub ticks: Vec<i64>,
    pub step: f32,
}

#[derive(Clone, Debug)]
pub(crate) enum GridSnapFeedback {
    Snapped(GridSnapWitness),
    Unavailable(&'static str),
}

impl GridSnapFeedback {
    pub fn status(&self) -> String {
        match self {
            Self::Snapped(w) => format!(
                "World grid: {} = {} × {} m; remaining coordinates follow the Move constraint",
                w.dimensions
                    .iter()
                    .map(|axis| ["X", "Y", "Z"][*axis])
                    .collect::<Vec<_>>()
                    .join("/"),
                w.ticks
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("/"),
                w.step
            ),
            Self::Unavailable(reason) => {
                format!("World grid unavailable: {reason}; using increment/free movement")
            }
        }
    }

    pub fn paint(&self, painter: &egui::Painter) {
        if let Self::Snapped(w) = self {
            let color = egui::Color32::from_rgb(110, 220, 255);
            painter.circle_stroke(w.screen, 8.0, egui::Stroke::new(1.5, color));
            painter.line_segment(
                [
                    w.screen - egui::vec2(11.0, 0.0),
                    w.screen + egui::vec2(11.0, 0.0),
                ],
                egui::Stroke::new(1.0, color),
            );
            painter.line_segment(
                [
                    w.screen - egui::vec2(0.0, 11.0),
                    w.screen + egui::vec2(0.0, 11.0),
                ],
                egui::Stroke::new(1.0, color),
            );
        }
    }
}

pub(crate) struct GridSnapSession {
    camera: Camera,
    rect: egui::Rect,
    origin: Vec3,
    constraint: Constraint,
    step: f32,
}

impl GridSnapSession {
    pub fn capture(
        camera: &Camera,
        rect: egui::Rect,
        origin: Vec3,
        constraint: Constraint,
        step: f32,
    ) -> Self {
        Self {
            camera: camera.clone(),
            rect,
            origin,
            constraint,
            step,
        }
    }

    pub fn matches(&self, camera: &Camera, rect: egui::Rect) -> bool {
        self.rect == rect
            && self.camera.distance.to_bits() == camera.distance.to_bits()
            && self
                .camera
                .matrix(rect.aspect_ratio())
                .to_cols_array()
                .map(f32::to_bits)
                == camera
                    .matrix(rect.aspect_ratio())
                    .to_cols_array()
                    .map(f32::to_bits)
    }

    pub fn query(&self, raw: [f32; 3], start: [f32; 3]) -> (Option<[f32; 3]>, GridSnapFeedback) {
        match solve(self.origin, self.constraint, raw, self.step) {
            Ok(mut solution) => {
                // The existing editor stores absolute f32 channel values.
                // Include addition to a pending draft in the precision check.
                let applied = std::array::from_fn(|axis| {
                    (start[axis] + solution.channels[axis]) - start[axis]
                });
                solution.world = point(self.origin, self.constraint, applied);
                if !accurate(
                    solution.world,
                    &solution.dimensions,
                    &solution.ticks,
                    self.step,
                ) {
                    return (None, GridSnapFeedback::Unavailable("grid point cannot be represented accurately after adding the initial numeric draft"));
                }
                let Some(screen) = self
                    .camera
                    .project(solution.world, self.rect)
                    .filter(|screen| self.rect.contains(*screen))
                else {
                    return (
                        None,
                        GridSnapFeedback::Unavailable(
                            "constrained grid point is outside the viewport or clip segment",
                        ),
                    );
                };
                (
                    Some(solution.channels),
                    GridSnapFeedback::Snapped(GridSnapWitness {
                        #[cfg(test)]
                        world: solution.world,
                        screen,
                        dimensions: solution.dimensions,
                        ticks: solution.ticks,
                        step: self.step,
                    }),
                )
            }
            Err(reason) => (None, GridSnapFeedback::Unavailable(reason)),
        }
    }
}

#[derive(Debug)]
struct Solution {
    channels: [f32; 3],
    world: Vec3,
    dimensions: Vec<usize>,
    ticks: Vec<i64>,
}

fn point(origin: Vec3, constraint: Constraint, channels: [f32; 3]) -> Vec3 {
    match constraint {
        Constraint::Axis { channel, direction } => origin + direction * channels[channel],
        Constraint::Plane {
            channels: axes,
            directions,
        } => origin + directions[0] * channels[axes[0]] + directions[1] * channels[axes[1]],
    }
}

fn accurate(world: Vec3, dimensions: &[usize], ticks: &[i64], step: f32) -> bool {
    world.is_finite()
        && dimensions.iter().zip(ticks).all(|(dimension, tick)| {
            (f64::from(world[*dimension]) - *tick as f64 * f64::from(step)).abs()
                <= f64::from(step) * 0.0001
        })
}

fn tick(value: f64, step: f64) -> Result<i64, &'static str> {
    let tick = value / step;
    if !tick.is_finite() || tick.abs() > MAX_GRID_TICK {
        return Err("world coordinate exceeds the exact grid-index range (2^50 steps)");
    }
    Ok(tick.round() as i64)
}

fn dominant(vector: DVec3) -> usize {
    let mut axis = 0;
    for candidate in 1..3 {
        if vector[candidate].abs() > vector[axis].abs() {
            axis = candidate;
        }
    }
    axis
}

fn solve(
    origin: Vec3,
    constraint: Constraint,
    raw: [f32; 3],
    step: f32,
) -> Result<Solution, &'static str> {
    if !origin.is_finite()
        || raw.iter().any(|value| !value.is_finite())
        || !step.is_finite()
        || !(0.000001..=1_000_000.0).contains(&step)
    {
        return Err("non-finite input or invalid world-grid step");
    }
    let origin64 = origin.as_dvec3();
    let step64 = f64::from(step);
    let (channels, dimensions, ticks, ideal_point) = match constraint {
        Constraint::Axis { channel, direction } => {
            if channel > 2 || !direction.is_finite() || direction.length_squared() < 1.0e-12 {
                return Err("invalid Move axis");
            }
            let direction = direction.as_dvec3();
            let world = origin64 + direction * f64::from(raw[channel]);
            let dimension = dominant(direction);
            let tick = tick(world[dimension], step64)?;
            let delta = (tick as f64 * step64 - origin64[dimension]) / direction[dimension];
            let mut channels = [0.0; 3];
            channels[channel] = delta as f32;
            (
                channels,
                vec![dimension],
                vec![tick],
                origin64 + direction * delta,
            )
        }
        Constraint::Plane {
            channels: axes,
            directions: [u, v],
        } => {
            if axes[0] > 2 || axes[1] > 2 || axes[0] == axes[1] || !u.is_finite() || !v.is_finite()
            {
                return Err("invalid Move plane");
            }
            let (u, v) = (u.as_dvec3(), v.as_dvec3());
            let normal = u.cross(v);
            if u.length_squared() < 1.0e-12
                || v.length_squared() < 1.0e-12
                || normal.length_squared() <= u.length_squared() * v.length_squared() * 1.0e-12
            {
                return Err("singular Move plane");
            }
            let omitted = dominant(normal);
            let dimensions = (0..3)
                .filter(|dimension| *dimension != omitted)
                .collect::<Vec<_>>();
            let (a, b) = (dimensions[0], dimensions[1]);
            let determinant = u[a] * v[b] - u[b] * v[a];
            let world = origin64 + u * f64::from(raw[axes[0]]) + v * f64::from(raw[axes[1]]);
            let rounded = [tick(world[a], step64)?, tick(world[b], step64)?];
            let mut best: Option<(f64, [i64; 2], f64, f64, DVec3)> = None;
            // Best-coordinate projection has graph slopes |n_a/n_c|,|n_b/n_c|
            // <=1, hence metric eigenvalues in [1,3]. Rounded distance² <=
            // 1.5 step²; outside this 3x3 set a coordinate is >=1.5 steps
            // away and distance² >=2.25 step². Thus these9 contain a nearest
            // point on the constrained two-coordinate world lattice.
            for da in -1..=1_i64 {
                for db in -1..=1_i64 {
                    let ticks = [rounded[0] + da, rounded[1] + db];
                    let offset_a = ticks[0] as f64 * step64 - origin64[a];
                    let offset_b = ticks[1] as f64 * step64 - origin64[b];
                    let du = (offset_a * v[b] - offset_b * v[a]) / determinant;
                    let dv = (offset_b * u[a] - offset_a * u[b]) / determinant;
                    let point = origin64 + u * du + v * dv;
                    let distance = point.distance_squared(world);
                    if !distance.is_finite() {
                        continue;
                    }
                    if best.as_ref().is_none_or(|(old, old_ticks, ..)| {
                        distance.total_cmp(old).then(ticks.cmp(old_ticks)).is_lt()
                    }) {
                        best = Some((distance, ticks, du, dv, point));
                    }
                }
            }
            let (_, ticks, du, dv, point) = best.ok_or("world grid solve overflowed")?;
            let mut channels = [0.0; 3];
            channels[axes[0]] = du as f32;
            channels[axes[1]] = dv as f32;
            (channels, dimensions, ticks.to_vec(), point)
        }
    };
    if channels.iter().any(|value| !value.is_finite()) || !ideal_point.is_finite() {
        return Err("grid result exceeds finite transform units");
    }
    // Reconstruct with the same f32 authored channel representation used by
    // Move. Refuse to claim a precise grid hit when f32 cannot represent it.
    let world = point(origin, constraint, channels);
    if !accurate(world, &dimensions, &ticks, step) {
        return Err("grid point cannot be represented accurately in authored transform units");
    }
    Ok(Solution {
        channels,
        world,
        dimensions,
        ticks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_world_axis_snaps_off_grid_origins_and_scaled_local_units() {
        let origin = Vec3::new(0.13, -0.27, 0.39);
        let solution = solve(
            origin,
            Constraint::Axis {
                channel: 0,
                direction: Vec3::X,
            },
            [0.34, 0.0, 0.0],
            0.25,
        )
        .unwrap();
        assert!((solution.channels[0] - 0.37).abs() < 1.0e-6);
        assert_eq!(solution.world, Vec3::new(0.5, -0.27, 0.39));
        let solution = solve(
            origin,
            Constraint::Axis {
                channel: 2,
                direction: Vec3::new(2.0, -3.0, 1.0),
            },
            [0.0, 0.0, 0.34],
            0.25,
        )
        .unwrap();
        assert_eq!(solution.dimensions, [1]);
        assert_eq!(solution.ticks, [-5]);
        assert!((solution.channels[2] - ((-1.25 + 0.27) / -3.0)).abs() < 1.0e-6);
        assert!((solution.world.y + 1.25).abs() < 1.0e-6);
    }

    #[test]
    fn plane_nearest_lattice_search_matches_wide_brute_force_for_oblique_scaled_bases() {
        for omitted in 0..3 {
            for slope in [-1.0, -0.7, 0.0, 0.8, 1.0] {
                let pair = (0..3).filter(|axis| *axis != omitted).collect::<Vec<_>>();
                let mut u = Vec3::ZERO;
                u[pair[0]] = 2.0;
                u[omitted] = slope * 2.0;
                let mut v = Vec3::ZERO;
                v[pair[1]] = 0.75;
                v[omitted] = 0.75;
                // Use a skew basis for this same geometric plane.
                v += u * 0.3;
                let constraint = Constraint::Plane {
                    channels: [0, 2],
                    directions: [u, v],
                };
                let origin = Vec3::new(0.13, -0.27, 0.39);
                for du in [-0.49, 0.0, 0.17, 1.37] {
                    for dv in [-0.51, 0.23, 1.43] {
                        let raw = origin.as_dvec3() + u.as_dvec3() * du + v.as_dvec3() * dv;
                        let solution =
                            solve(origin, constraint, [du as f32, 0.0, dv as f32], 0.5).unwrap();
                        let dimensions = &solution.dimensions;
                        let (a, b) = (dimensions[0], dimensions[1]);
                        let (u, v, origin) = (u.as_dvec3(), v.as_dvec3(), origin.as_dvec3());
                        let det = u[a] * v[b] - u[b] * v[a];
                        let mut closest = f64::INFINITY;
                        for ta in -15..=15 {
                            for tb in -15..=15 {
                                let (x, y) = (
                                    f64::from(ta) * 0.5 - origin[a],
                                    f64::from(tb) * 0.5 - origin[b],
                                );
                                let point = origin
                                    + u * ((x * v[b] - y * v[a]) / det)
                                    + v * ((y * u[a] - x * u[b]) / det);
                                closest = closest.min(point.distance_squared(raw));
                            }
                        }
                        assert!(
                            (solution.world.as_dvec3().distance_squared(raw) - closest).abs()
                                < 1.0e-5
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn half_steps_ties_dimensions_and_invalid_precision_are_deterministic() {
        let axis = Constraint::Axis {
            channel: 0,
            direction: Vec3::new(1.0, -1.0, 0.0),
        };
        let value = solve(Vec3::ZERO, axis, [0.5, 0.0, 0.0], 1.0).unwrap();
        assert_eq!(value.dimensions, [0]);
        assert_eq!(value.ticks, [1]);
        let plane = Constraint::Plane {
            channels: [0, 1],
            directions: [Vec3::X, Vec3::Y],
        };
        let value = solve(Vec3::ZERO, plane, [0.5, 0.5, 0.0], 1.0).unwrap();
        assert_eq!(value.dimensions, [0, 1]);
        assert_eq!(value.ticks, [0, 0]);
        for (origin, constraint, raw, step) in [
            (Vec3::ZERO, axis, [f32::NAN, 0.0, 0.0], 1.0),
            (Vec3::ZERO, axis, [0.0; 3], 0.0),
            (Vec3::ZERO, axis, [0.0; 3], f32::INFINITY),
            (Vec3::splat(f32::INFINITY), axis, [0.0; 3], 1.0),
            (
                Vec3::ZERO,
                Constraint::Axis {
                    channel: 3,
                    direction: Vec3::X,
                },
                [0.0; 3],
                1.0,
            ),
            (
                Vec3::ZERO,
                Constraint::Plane {
                    channels: [0, 1],
                    directions: [Vec3::X, Vec3::X],
                },
                [0.0; 3],
                1.0,
            ),
            (Vec3::new(1.0e20, 0.0, 0.0), axis, [0.0; 3], 1.0),
        ] {
            assert!(solve(origin, constraint, raw, step).is_err());
        }
    }

    #[test]
    fn session_rejects_unrepresentable_pending_drafts_clipped_points_and_changed_views() {
        let camera = Camera::default();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let session = GridSnapSession::capture(
            &camera,
            rect,
            Vec3::new(0.13, 0.0, 0.0),
            Constraint::Axis {
                channel: 0,
                direction: Vec3::X,
            },
            0.25,
        );
        let (channels, feedback) = session.query([0.34, 0.0, 0.0], [0.13, 0.0, 0.0]);
        assert!((channels.unwrap()[0] - 0.37).abs() < 1.0e-6);
        assert!(
            matches!(feedback, GridSnapFeedback::Snapped(ref w) if w.world.x == 0.5 && w.dimensions == [0] && w.ticks == [2])
        );
        let (channels, feedback) = session.query([0.34, 0.0, 0.0], [1.0e20, 0.0, 0.0]);
        assert!(channels.is_none());
        assert!(
            matches!(feedback, GridSnapFeedback::Unavailable(reason) if reason.contains("initial numeric draft"))
        );
        assert!(session
            .query([200.34, 0.0, 0.0], [0.13, 0.0, 0.0])
            .0
            .is_none());
        assert!(session.matches(&camera, rect));
        for cause in [
            "yaw",
            "target",
            "distance",
            "projection",
            "clipping",
            "rect",
        ] {
            let mut changed = camera.clone();
            let mut area = rect;
            match cause {
                "yaw" => changed.yaw += 0.01,
                "target" => changed.target.x += 0.01,
                "distance" => changed.distance += 0.01,
                "projection" => changed.orthographic = true,
                "clipping" => changed.set_manual_clipping(0.1, 30.0).unwrap(),
                "rect" => area.max.x += 1.0,
                _ => unreachable!(),
            }
            assert!(!session.matches(&changed, area), "{cause}");
        }
    }
}
