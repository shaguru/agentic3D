use super::*;
use ezee_core::Command;

fn viewport_rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))
}

fn scaled_cube(scale: f32) -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Clipping target".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::Transform {
            object_id: ObjectId(1),
            transform: Transform {
                scale: [scale; 3],
                ..Transform::default()
            },
        })
        .unwrap();
    scene
}

#[test]
fn manual_clip_validation_is_atomic_and_invalid_state_has_a_finite_fallback() {
    let mut camera = Camera::default();
    camera.set_manual_clipping(0.1, 100.0).unwrap();
    assert_eq!(camera.clip_planes(), (0.1, 100.0));
    let valid = camera.clipping;
    for (near, far) in [
        (f32::NAN, 10.0),
        (0.1, f32::INFINITY),
        (0.0, 10.0),
        (-1.0, 10.0),
        (1.0, 1.0),
        (10.0, 1.0),
        (1.0, 1.001),
        (1.0e-10, 1.0),
        (1.0, 1.0e16),
        (0.001, 1.0e6),
    ] {
        assert!(camera.set_manual_clipping(near, far).is_err());
        assert_eq!(camera.clipping, valid);
    }
    camera.clipping.near = f32::NAN;
    let (near, far) = camera.clip_planes();
    assert!(near.is_finite() && far.is_finite() && near > 0.0 && far > near);
    assert!(camera.matrix(4.0 / 3.0).is_finite());
}

#[test]
fn clipped_surfaces_cannot_be_picked_in_either_projection() {
    let scene = scaled_cube(1.0);
    let rect = viewport_rect();
    for orthographic in [false, true] {
        let mut camera = Camera {
            yaw: 0.0,
            pitch: 0.0,
            distance: 5.0,
            orthographic,
            ..Camera::default()
        };
        assert!(camera.pick(&scene, rect, rect.center(), None).is_some());
        for (near, far) in [(0.1, 3.0), (7.0, 10.0)] {
            camera.set_manual_clipping(near, far).unwrap();
            assert!(camera.project(Vec3::ZERO, rect).is_none());
            assert!(camera.pick(&scene, rect, rect.center(), None).is_none());
            assert!(camera
                .pick_face(&scene, rect, rect.center(), None)
                .is_none());
            assert!(camera.visible_vertices(&scene, rect, None).is_empty());
            assert!(camera
                .pick_edge(&scene, rect, rect.center(), None)
                .is_none());
        }
        camera.set_manual_clipping(0.1, 10.0).unwrap();
        assert_eq!(
            camera.pick(&scene, rect, rect.center(), None).unwrap().0,
            ObjectId(1)
        );
    }
}

#[test]
fn off_axis_pick_ray_stops_at_planar_far_clip_in_both_projections() {
    let rect = viewport_rect();
    for orthographic in [false, true] {
        let mut camera = Camera {
            yaw: 0.0,
            pitch: 0.0,
            distance: 5.0,
            orthographic,
            ..Camera::default()
        };
        camera.set_manual_clipping(0.2, 8.0).unwrap();
        for pos in [rect.center(), rect.right_top(), rect.left_bottom()] {
            let (near, far) = camera.ray_segment(rect, pos).unwrap();
            let eye = camera.eye().as_dvec3();
            let forward = (camera.target.as_dvec3() - eye).normalize();
            if orthographic {
                assert!(((near - eye).dot(forward) - 0.2).abs() < 1.0e-6);
                assert!(((far - eye).dot(forward) - 8.0).abs() < 1.0e-6);
            } else {
                assert!(((near - eye).length() - 0.2).abs() < 1.0e-6);
                assert!(((far - eye).length() - 8.0).abs() < 1.0e-6);
            }
        }
    }
}

#[test]
fn framing_small_and_large_models_restores_visibility_without_scene_edits() {
    let rect = viewport_rect();
    for scale in [1.0e-4, 1.0, 1.0e6] {
        let scene = scaled_cube(scale);
        let before = scene.summary().unwrap();
        for orthographic in [false, true] {
            let mut camera = Camera {
                orthographic,
                ..Camera::default()
            };
            camera.set_manual_clipping(2.0, 3.0).unwrap();
            assert!(camera.frame_all(&scene, false, None).unwrap());
            assert!(camera.clipping.automatic);
            assert!((camera.distance / scale - 12.0_f32.sqrt() * 2.0).abs() < 1.0e-5);
            assert!(camera.matrix(rect.aspect_ratio()).is_finite());
            assert_eq!(
                camera.pick(&scene, rect, rect.center(), None).unwrap().0,
                ObjectId(1)
            );
            for vertex in &scene.object(ObjectId(1)).unwrap().mesh.vertices {
                let world = Vec3::from(vertex.position) * scale;
                let screen = camera.project(world, rect).unwrap();
                assert!(rect.contains(screen));
            }
        }
        assert_eq!(scene.summary().unwrap(), before);
    }
}

#[test]
fn wheel_zoom_covers_small_and_large_ranges_and_rejects_nonfinite_input() {
    let mut camera = Camera::default();
    camera.zoom(1000.0);
    assert!(camera.distance < 7.5);
    camera.zoom(f32::MAX);
    assert_eq!(camera.distance, MIN_CAMERA_DISTANCE);
    assert!(camera.matrix(1.0).is_finite());
    camera.zoom(-f32::MAX);
    assert_eq!(camera.distance, MAX_CAMERA_DISTANCE);
    assert!(camera.matrix(1.0).is_finite());
    for scroll in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        camera.zoom(scroll);
        assert_eq!(camera.distance, MAX_CAMERA_DISTANCE);
    }
    camera.target = Vec3::splat(1.0e8);
    camera.zoom(f32::MAX);
    assert!(camera.distance > MIN_CAMERA_DISTANCE);
    assert_ne!(camera.eye(), camera.target);
    assert!(camera.matrix(1.0).is_finite());
}

#[test]
fn empty_or_unrepresentable_framing_preserves_the_previous_camera() {
    let mut camera = Camera::default();
    camera.set_manual_clipping(0.1, 100.0).unwrap();
    let before = camera.clone();
    assert!(!camera.frame_all(&Scene::default(), false, None).unwrap());
    let scene = scaled_cube(1.0e12);
    assert!(camera.frame_all(&scene, false, None).is_err());
    assert_eq!(camera.target, before.target);
    assert_eq!(camera.distance, before.distance);
    assert_eq!(camera.clipping, before.clipping);
}
