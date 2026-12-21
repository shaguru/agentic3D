use ezee_core::{Command, EzeeError, ObjImportOptions, ObjUpAxis, ObjectId, Scene, Transform};
use glam::Vec3;
use serde_json::json;
use std::{fs, path::Path};

fn write_fixture(directory: &Path) -> std::path::PathBuf {
    let path = directory.join("source.obj");
    fs::write(
        directory.join("source.mtl"),
        "newmtl Paint\nKd 0.2 0.4 0.8\nNs 98\n",
    )
    .unwrap();
    fs::write(
        &path,
        concat!(
            "mtllib source.mtl\no Source\n",
            "v 1 2 3\nv 5 2 3\nv 5 6 3\nv 1 6 3\n",
            "vt 0.125 0.25\nvt 1.125 0.25\nvt 1.125 1.25\nvt 0.125 1.25\n",
            "vn -0 0 1\nusemtl Paint\nf 1/1/1 2/2/1 3/3/1 4/4/1\n",
        ),
    )
    .unwrap();
    path
}

#[test]
fn options_defaults_enum_and_unknown_fields_are_explicit() {
    assert_eq!(
        serde_json::from_value::<ObjImportOptions>(json!({})).unwrap(),
        ObjImportOptions::default()
    );
    assert_eq!(
        serde_json::to_value(ObjImportOptions::default()).unwrap(),
        json!({"meters_per_unit":1.0,"up_axis":"z"})
    );
    for axis in ["x", "y", "z"] {
        let options: ObjImportOptions = serde_json::from_value(json!({"up_axis":axis})).unwrap();
        assert_eq!(options.meters_per_unit, 1.0);
        options.validate().unwrap();
    }
    for invalid in [
        json!({"up_axis":"Y"}),
        json!({"up_axis":"-z"}),
        json!({"up_axis":"left"}),
        json!({"meters_per_unit":null}),
        json!({"unknown":1}),
    ] {
        assert!(serde_json::from_value::<ObjImportOptions>(invalid).is_err());
    }
    for scale in [1e-8_f32, 0.001, 0.01, 0.0254, 1.0, 1e8] {
        ObjImportOptions {
            meters_per_unit: scale,
            up_axis: ObjUpAxis::Z,
        }
        .validate()
        .unwrap();
    }
}

#[test]
fn legacy_and_explicit_defaults_preserve_identical_mesh_data_warnings_and_journal() {
    let directory = tempfile::tempdir().unwrap();
    let path = write_fixture(directory.path());
    let mut legacy = Scene::default();
    let mut explicit = legacy.clone();
    let first = legacy.import_obj(&path).unwrap();
    let second = explicit
        .import_obj_with_options(&path, &ObjImportOptions::default())
        .unwrap();
    assert_eq!(legacy.objects(), explicit.objects());
    assert_eq!(legacy.summary().unwrap(), explicit.summary().unwrap());
    assert_eq!(
        serde_json::to_value(legacy.command_log_file().unwrap()).unwrap(),
        serde_json::to_value(explicit.command_log_file().unwrap()).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&first).unwrap(),
        serde_json::to_value(second).unwrap()
    );
    assert_eq!(first.warnings[0], "OBJ has no unit/up-axis metadata; authored coordinates are interpreted as meters in EZEE's Z-up world");
    assert!(!first.conversion.applied);
    assert_eq!(
        first.conversion.bounds_before,
        first.conversion.bounds_after
    );
    let mesh = &legacy.object(ObjectId(1)).unwrap().mesh;
    assert_eq!(mesh.vertices[0].position, [1.0, 2.0, 3.0]);
    let stored = mesh.corner_normals.values().next().unwrap()[0];
    let expected = Vec3::new(-0.0, 0.0, 1.0).normalize().to_array();
    assert_eq!(stored.map(f32::to_bits), expected.map(f32::to_bits));
    let (fresh, report) = Scene::from_obj_with_options(path, &ObjImportOptions::default()).unwrap();
    assert_eq!(fresh.objects(), legacy.objects());
    assert!(!report.conversion.applied);
}

#[test]
fn all_up_axes_use_exact_proper_rotations_without_reordering_faces_or_corner_channels() {
    let directory = tempfile::tempdir().unwrap();
    let path = write_fixture(directory.path());
    let (source, _) = Scene::from_obj(&path).unwrap();
    let original = source.object(ObjectId(1)).unwrap();
    for (axis, first, last, normal, bounds_min, bounds_max, basis) in [
        (
            ObjUpAxis::Z,
            [2., 4., 6.],
            [2., 12., 6.],
            [0., 0., 1.],
            [2., 4., 6.],
            [10., 12., 6.],
            [[1, 0, 0], [0, 1, 0], [0, 0, 1]],
        ),
        (
            ObjUpAxis::Y,
            [2., -6., 4.],
            [2., -6., 12.],
            [0., -1., 0.],
            [2., -6., 4.],
            [10., -6., 12.],
            [[1, 0, 0], [0, 0, -1], [0, 1, 0]],
        ),
        (
            ObjUpAxis::X,
            [-6., 4., 2.],
            [-6., 12., 2.],
            [-1., 0., 0.],
            [-6., 4., 2.],
            [-6., 12., 10.],
            [[0, 0, -1], [0, 1, 0], [1, 0, 0]],
        ),
    ] {
        let options = ObjImportOptions {
            meters_per_unit: 2.,
            up_axis: axis,
        };
        let (converted, report) = Scene::from_obj_with_options(&path, &options).unwrap();
        let object = converted.object(ObjectId(1)).unwrap();
        assert_eq!(object.transform, Transform::default());
        assert_eq!(object.mesh.vertices[0].position, first);
        assert_eq!(object.mesh.vertices[3].position, last);
        assert_eq!(object.mesh.faces, original.mesh.faces);
        assert_eq!(object.mesh.uv0, original.mesh.uv0);
        assert_eq!(object.material, original.material);
        assert_eq!(object.material_slots, original.material_slots);
        assert_eq!(converted.materials(), source.materials());
        for normals in object.mesh.corner_normals.values() {
            assert!(normals.iter().all(|value| *value == normal));
        }
        let geometric = object.mesh.normal(&object.mesh.faces[0]).unwrap();
        assert!(geometric.dot(Vec3::from(normal)) > 0.99999);
        let rotation = options
            .basis()
            .map(|row| Vec3::from_array(row.map(f32::from)));
        assert_eq!(rotation[0].dot(rotation[1].cross(rotation[2])), 1.0);
        let source_up = match axis {
            ObjUpAxis::X => 0,
            ObjUpAxis::Y => 1,
            ObjUpAxis::Z => 2,
        };
        assert_eq!(rotation.map(|row| row[source_up]), [0., 0., 1.]);
        assert_eq!(report.conversion.basis, basis);
        assert!(report.conversion.applied);
        assert_eq!(report.conversion.bounds_before.min, [1., 2., 3.]);
        assert_eq!(report.conversion.bounds_before.max, [5., 6., 3.]);
        assert_eq!(report.conversion.bounds_after.min, bounds_min);
        assert_eq!(report.conversion.bounds_after.max, bounds_max);
        converted.validate().unwrap();
    }
}

#[test]
fn centimeters_and_homogeneous_positions_convert_once_and_ignore_unused_positions() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("centimeters.obj");
    fs::write(
        &path,
        "v 200 400 600 2\nv 600 400 600 2\nv 200 800 600 2\nv 3.4e38 0 0\nf 1 2 3\n",
    )
    .unwrap();
    let options = ObjImportOptions {
        meters_per_unit: 0.01,
        up_axis: ObjUpAxis::Y,
    };
    let (scene, report) = Scene::from_obj_with_options(&path, &options).unwrap();
    let mesh = &scene.object(ObjectId(1)).unwrap().mesh;
    assert_eq!(mesh.vertices[0].position, [1., -3., 2.]);
    assert_eq!(mesh.vertices[1].position, [3., -3., 2.]);
    assert_eq!(mesh.vertices[2].position, [1., -3., 4.]);
    assert_eq!(report.conversion.bounds_before.min, [100., 200., 300.]);
    assert_eq!(report.conversion.bounds_before.max, [300., 400., 300.]);
    assert_eq!(report.conversion.bounds_after.min, [1., -3., 2.]);
    assert_eq!(report.conversion.bounds_after.max, [3., -3., 4.]);
    assert_eq!(mesh.vertices.len(), 3);
    // An unreferenced large vertex does not make an otherwise valid conversion overflow.
    let (large, _) = Scene::from_obj_with_options(
        &path,
        &ObjImportOptions {
            meters_per_unit: 10.0,
            up_axis: ObjUpAxis::Z,
        },
    )
    .unwrap();
    assert_eq!(large.object(ObjectId(1)).unwrap().mesh.vertices.len(), 3);
}

#[test]
fn invalid_options_are_rejected_before_file_access_and_leave_all_state_untouched() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Retain".into(),
            size: 2.,
        })
        .unwrap();
    let before = scene.summary().unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    for scale in [
        0.,
        -0.,
        -1.,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        1e-9,
        1e9,
    ] {
        let options = ObjImportOptions {
            meters_per_unit: scale,
            up_axis: ObjUpAxis::Y,
        };
        let result = scene.import_obj_with_options("nonexistent/never-read.obj", &options);
        assert!(
            matches!(result, Err(EzeeError::InvalidArgument(message)) if message.contains("meters_per_unit"))
        );
        assert!(matches!(
            Scene::from_obj_with_options("nonexistent/never-read.obj", &options),
            Err(EzeeError::InvalidArgument(message)) if message.contains("meters_per_unit")
        ));
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
    }
}

#[test]
fn overflow_underflow_position_collapse_and_late_mesh_failure_roll_back_atomically() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("precision.obj");
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Retain".into(),
            size: 2.,
        })
        .unwrap();
    let before = scene.summary().unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    for (text, scale, message) in [
        (
            "v 3e38 0 0\nv 3e38 1 0\nv 3e38 0 1\nf 1 2 3\n",
            10.,
            "overflows",
        ),
        (
            "v 1e-40 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n",
            1e-8,
            "underflows",
        ),
        (
            "v 1.5000001192092896 0 0\nv 1.500000238418579 0 0\nv 1.5000001192092896 1000 0\nf 1 2 3\n",
            0.1,
            "collapses",
        ),
        (
            "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n",
            1e-8,
            "zero area",
        ),
        (
            "o Valid\nv 0 0 0\nv 100 0 0\nv 0 100 0\nf 1 2 3\no Invalid\nv 0 0 0\nv 1 0 0\nv 1 1 1\nv 0 1 0\nf 4 5 6 7\n",
            0.01,
            "not planar",
        ),
    ] {
        fs::write(&path, text).unwrap();
        let error = scene
            .import_obj_with_options(
                &path,
                &ObjImportOptions {
                    meters_per_unit: scale,
                    up_axis: ObjUpAxis::Z,
                },
            )
            .unwrap_err();
        assert!(error.to_string().contains(message), "{error}");
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
    }
}

#[test]
fn existing_coincident_positions_in_distinct_objects_are_not_welded_or_rejected() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("coincident.obj");
    fs::write(
        &path,
        "o A\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\no B\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 4 5 6\n",
    )
    .unwrap();
    let (scene, report) = Scene::from_obj_with_options(
        &path,
        &ObjImportOptions {
            meters_per_unit: 2.,
            up_axis: ObjUpAxis::X,
        },
    )
    .unwrap();
    assert_eq!(report.object_count, 2);
    assert_eq!(
        scene.object(ObjectId(1)).unwrap().mesh.vertices,
        scene.object(ObjectId(2)).unwrap().mesh.vertices
    );
}

#[test]
fn converted_import_preserves_document_settings_and_replays_without_source_files() {
    let directory = tempfile::tempdir().unwrap();
    let path = write_fixture(directory.path());
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Keep".into(),
            size: 2.,
        })
        .unwrap();
    scene.execute(Command::SetFrame { frame: 12.5 }).unwrap();
    scene
        .execute(Command::CreateMaterial {
            material: ezee_core::Material {
                name: "Paint".into(),
                ..Default::default()
            },
        })
        .unwrap();
    let before = scene.digest().unwrap();
    let render = scene.render_settings.clone();
    let animation = scene.animation_settings.clone();
    let report = scene
        .import_obj_with_options(
            &path,
            &ObjImportOptions {
                meters_per_unit: 0.01,
                up_axis: ObjUpAxis::Y,
            },
        )
        .unwrap();
    assert_eq!(scene.render_settings, render);
    assert_eq!(scene.animation_settings, animation);
    assert_eq!(scene.current_frame, 12.5);
    let imported = scene.object(report.object_ids[0]).unwrap();
    assert_eq!(imported.material.as_deref(), Some("Paint (2)"));
    assert_eq!(imported.transform, Transform::default());
    assert_eq!(imported.mesh.vertices[0].position, [0.01, -0.03, 0.02]);
    let after = scene.digest().unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), after);
    let saved = directory.path().join("converted.ezee");
    scene.save(&saved).unwrap();
    assert_eq!(Scene::open(&saved).unwrap().digest().unwrap(), after);
    let log = scene.command_log_file().unwrap();
    fs::remove_file(&path).unwrap();
    fs::remove_file(directory.path().join("source.mtl")).unwrap();
    let replay = log.replay().unwrap();
    assert_eq!(replay.digest().unwrap(), after);
    assert_eq!(replay.objects(), scene.objects());
}
