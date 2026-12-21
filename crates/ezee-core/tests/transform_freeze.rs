use ezee_core::{
    Command, CommandResult, ComponentId as Id, EvaluationTarget, GeneralBooleanResultOperation,
    Interpolation, Mesh, Modifier, ObjectId, Scene, ShapeKeyId, ShapeKeyVertex, SimpleDeformAxis,
    SimpleDeformMode, Transform, TransformChannels, TransformKeyframe, CURRENT_SCHEMA_VERSION,
};
use glam::{DVec2, DVec3, Vec3};

const OBJECT: ObjectId = ObjectId(1);

fn cube() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Transform fixture".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::UvBoxProject {
            object_id: OBJECT,
            tiles_per_meter: 1.0,
        })
        .unwrap();
    scene
}

fn live_boolean_fixture() -> Scene {
    live_boolean_fixture_with_rotation([0.0; 3])
}

fn live_boolean_fixture_with_rotation(rotation_degrees: [f32; 3]) -> Scene {
    let mut scene = Scene::default();
    for name in ["Frozen live target", "Animated cutter"] {
        scene
            .execute(Command::CreateCube {
                name: name.into(),
                size: 2.0,
            })
            .unwrap();
    }
    let mut value = state(&scene);
    for (id, offset) in [("1", 0.0), ("2", 0.25)] {
        let vertices = [
            [offset, offset, offset],
            [offset + 2.0, offset, offset],
            [offset, offset + 2.0, offset],
            [offset, offset, offset + 2.0],
        ];
        let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
        let allocator = value["contents"]["objects"][id]["mesh"]["next_component_id"].clone();
        value["contents"]["objects"][id]["mesh"] = serde_json::json!({
            "name":"Live Freeze tetra", "vertices":vertices.iter().enumerate().map(|(i,p)|
                serde_json::json!({"id":i+1,"position":p})).collect::<Vec<_>>(),
            "faces":faces.iter().enumerate().map(|(i,v)|serde_json::json!({"id":i+5,"vertices":v})).collect::<Vec<_>>(),
            "uv0":{"5":[[0,0],[1,0],[0,1]],"6":[[0,0],[1,0],[0,1]],
                "7":[[0,0],[1,0],[0,1]],"8":[[0,0],[1,0],[0,1]]},
            "next_component_id":allocator});
        value["contents"]["objects"][id]["transform"] = serde_json::to_value(Transform {
            translation: [3.0, -2.0, 1.0],
            rotation_degrees,
            scale: [2.0, 0.5, 1.0],
        })
        .unwrap();
    }
    let mut scene: Scene = serde_json::from_value(value).unwrap();
    scene.validate().unwrap();
    scene
        .execute(Command::AddBoolean {
            object_id: OBJECT,
            name: "Live difference".into(),
            operand_object_id: ObjectId(2),
            operation: GeneralBooleanResultOperation::Difference,
            operand_material_slot: None,
        })
        .unwrap();
    scene
        .execute(Command::AddTransform {
            object_id: OBJECT,
            name: "Existing suffix".into(),
            transform: Transform {
                translation: [0.125, 0.25, -0.125],
                ..Default::default()
            },
        })
        .unwrap();
    scene
}

#[derive(Clone, Debug)]
struct WorldSurfaceTriangle {
    points: [DVec3; 3],
    uv: Option<[DVec2; 3]>,
    material_slot: Option<u32>,
}

fn world_surface_triangles(mesh: &Mesh, matrix: glam::Mat4) -> Vec<WorldSurfaceTriangle> {
    let mut triangles = Vec::new();
    for face in &mesh.faces {
        for index in 1..face.vertices.len() - 1 {
            let corners = [0, index, index + 1];
            triangles.push(WorldSurfaceTriangle {
                points: corners.map(|corner| {
                    matrix
                        .transform_point3(Vec3::from(
                            mesh.vertex(face.vertices[corner]).unwrap().position,
                        ))
                        .as_dvec3()
                }),
                uv: mesh.uv0.get(&face.id).map(|values| {
                    corners.map(|corner| DVec2::from_array(values[corner].map(f64::from)))
                }),
                material_slot: face.material_slot,
            });
        }
    }
    triangles
}

fn cross2(a: DVec2, b: DVec2) -> f64 {
    a.x * b.y - a.y * b.x
}

fn planar_intersection(mut polygon: Vec<DVec2>, clip: [DVec2; 3]) -> Vec<DVec2> {
    // Independent convex polygon clipping in a common orthonormal plane.
    // No production Boolean predicates or triangulation are reused here.
    for edge in 0..3 {
        if polygon.is_empty() {
            break;
        }
        let start = clip[edge];
        let direction = clip[(edge + 1) % 3] - start;
        let mut output = Vec::new();
        let mut previous = *polygon.last().unwrap();
        let mut previous_distance = cross2(direction, previous - start);
        for current in polygon {
            let distance = cross2(direction, current - start);
            if (previous_distance >= 0.0) != (distance >= 0.0) {
                output.push(
                    previous
                        + (current - previous)
                            * (previous_distance / (previous_distance - distance)),
                );
            }
            if distance >= 0.0 {
                output.push(current);
            }
            previous = current;
            previous_distance = distance;
        }
        polygon = output;
    }
    polygon
}

fn polygon_area(polygon: &[DVec2]) -> f64 {
    polygon
        .iter()
        .zip(polygon.iter().cycle().skip(1))
        .map(|(a, b)| cross2(*a, *b))
        .sum::<f64>()
        .abs()
        * 0.5
}

fn interpolated_uv(point: DVec2, triangle: [DVec2; 3], uv: [DVec2; 3]) -> DVec2 {
    let denominator = cross2(triangle[1] - triangle[0], triangle[2] - triangle[0]);
    let b = cross2(point - triangle[0], triangle[2] - triangle[0]) / denominator;
    let c = cross2(triangle[1] - triangle[0], point - triangle[0]) / denominator;
    uv[0] * (1.0 - b - c) + uv[1] * b + uv[2] * c
}

fn assert_surface_covered(
    expected: &[WorldSurfaceTriangle],
    actual: &[WorldSurfaceTriangle],
    frame: f32,
    target: EvaluationTarget,
) {
    for triangle in expected {
        let [origin, second, third] = triangle.points;
        let cross = (second - origin).cross(third - origin);
        let area = cross.length() * 0.5;
        assert!(
            area > 1e-10,
            "surface oracle requires nondegenerate triangles"
        );
        let normal = cross.normalize();
        let u = (second - origin).normalize();
        let v = normal.cross(u);
        let project = |point: DVec3| {
            let delta = point - origin;
            DVec2::new(delta.dot(u), delta.dot(v))
        };
        let projected = triangle.points.map(project);
        let mut coverage = 0.0;
        for candidate in actual {
            if candidate.material_slot != triangle.material_slot {
                continue;
            }
            let [a, b, c] = candidate.points;
            if (b - a).cross(c - a).normalize().dot(normal) < 1.0 - 2e-5
                || candidate
                    .points
                    .iter()
                    .any(|point| (*point - origin).dot(normal).abs() > 1e-4)
            {
                continue;
            }
            let candidate_projected = candidate.points.map(project);
            let overlap = planar_intersection(projected.to_vec(), candidate_projected);
            let overlap_area = polygon_area(&overlap);
            if overlap_area < 1e-10 {
                continue;
            }
            coverage += overlap_area;
            match (triangle.uv, candidate.uv) {
                (Some(expected_uv), Some(actual_uv)) => {
                    // Both UV fields are affine inside a triangle. Equality
                    // at every intersection corner proves equality across
                    // the whole overlap, including a changed diagonal.
                    for point in overlap {
                        let expected_uv = interpolated_uv(point, projected, expected_uv);
                        let actual_uv = interpolated_uv(point, candidate_projected, actual_uv);
                        assert!(expected_uv.distance(actual_uv) < 1e-4,
                            "Freeze changed surface UVs frame={frame} target={target:?}: {expected_uv:?} vs {actual_uv:?}");
                    }
                }
                (None, None) => {}
                _ => panic!("Freeze changed Boolean UV presence frame={frame} target={target:?}"),
            }
        }
        assert!((coverage - area).abs() <= (area * 2e-5).max(1e-7),
            "Freeze changed oriented/material surface coverage frame={frame} target={target:?}: area={area} covered={coverage} triangle={triangle:?}");
    }
}

fn assert_live_world_equal(before: &Scene, after: &Scene, frame: f32, target: EvaluationTarget) {
    let a = before.evaluate_object_at(OBJECT, target, frame).unwrap();
    let b = after.evaluate_object_at(OBJECT, target, frame).unwrap();
    assert_eq!(a.validate().unwrap().boundary_edges, 0);
    assert_eq!(b.validate().unwrap().boundary_edges, 0);
    let triangles = |scene: &Scene, mesh: &Mesh| {
        let matrix = scene
            .object(OBJECT)
            .unwrap()
            .transform_at(frame)
            .unwrap()
            .matrix();
        world_surface_triangles(mesh, matrix)
    };
    let a = triangles(before, &a);
    let b = triangles(after, &b);
    assert!(!a.is_empty() && !b.is_empty());
    let volume = |triangles: &[WorldSurfaceTriangle]| {
        triangles
            .iter()
            .map(|triangle| {
                let [a, b, c] = triangle.points;
                a.dot(b.cross(c)) / 6.0
            })
            .sum::<f64>()
    };
    let av = volume(&a);
    let bv = volume(&b);
    assert!(av > 0.0 && bv > 0.0);
    assert!(
        (av - bv).abs() < av * 2e-5,
        "Freeze changed occupied volume frame={frame} target={target:?}: {av} vs {bv}"
    );
    // CDT may choose a different valid diagonal after affine preparation.
    // Require complete oriented area and matching UV/material fields in both
    // directions rather than imposing identity on derived triangles or IDs.
    assert_surface_covered(&a, &b, frame, target);
    assert_surface_covered(&b, &a, frame, target);
}

#[test]
fn boolean_surface_oracle_accepts_new_diagonals_and_rejects_surface_attribute_changes() {
    let triangle = |coordinates: [[f64; 2]; 3]| WorldSurfaceTriangle {
        points: coordinates.map(|[x, y]| DVec3::new(x, y, 0.0)),
        uv: Some(coordinates.map(DVec2::from_array)),
        material_slot: Some(0),
    };
    let before = [
        triangle([[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]),
        triangle([[0.0, 0.0], [1.0, 1.0], [0.0, 1.0]]),
    ];
    let after = [
        triangle([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]),
        triangle([[1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]),
    ];
    let target = EvaluationTarget::Viewport;
    assert_surface_covered(&before, &after, 0.0, target);
    assert_surface_covered(&after, &before, 0.0, target);

    let mut changed_uv = after.clone();
    changed_uv[0].uv.as_mut().unwrap()[0].x += 0.25;
    let mut changed_material = after.clone();
    changed_material[0].material_slot = Some(1);
    let mut changed_winding = after.clone();
    changed_winding[0].points.swap(1, 2);
    let mut changed_surface = after.clone();
    for face in &mut changed_surface {
        for point in &mut face.points {
            point.x += 0.01;
        }
    }
    for changed in [
        changed_uv,
        changed_material,
        changed_winding,
        changed_surface,
    ] {
        assert!(std::panic::catch_unwind(|| {
            assert_surface_covered(&before, &changed, 0.0, target)
        })
        .is_err());
    }
    assert!(std::panic::catch_unwind(|| {
        assert_surface_covered(&before, &after[..1], 0.0, target)
    })
    .is_err());
}

#[test]
fn freeze_live_boolean_preserves_world_cut_and_animated_cutter_without_baking() {
    let mut scene = live_boolean_fixture();
    let start = scene.object(ObjectId(2)).unwrap().transform.clone();
    let mut end = start.clone();
    end.translation = [3.25, -1.9375, 1.125];
    for (frame, transform) in [(0.0, start), (24.0, end)] {
        scene
            .execute(Command::SetTransformKeyframe {
                object_id: ObjectId(2),
                keyframe: TransformKeyframe {
                    frame,
                    transform,
                    interpolation: Interpolation::Linear,
                },
            })
            .unwrap();
    }
    let before = scene.clone();
    let source = scene.object(OBJECT).unwrap().mesh.clone();
    let cutter = scene.object(ObjectId(2)).unwrap().clone();
    let existing = scene.object(OBJECT).unwrap().modifiers.clone();
    scene.execute(freeze()).unwrap();
    let after = scene.object(OBJECT).unwrap();
    assert_eq!(after.transform, Transform::default());
    assert_eq!(after.mesh, source);
    assert_eq!(*scene.object(ObjectId(2)).unwrap(), cutter);
    for modifier in existing {
        assert!(after.modifiers.contains(&modifier));
    }
    assert!(
        after
            .modifiers
            .iter()
            .filter(|modifier| matches!(modifier, Modifier::Transform(_)))
            .count()
            >= 3
    );
    for frame in [0.0, 12.0, 24.0] {
        for target in [EvaluationTarget::Viewport, EvaluationTarget::Render] {
            assert_live_world_equal(&before, &scene, frame, target);
        }
    }
    let count = scene.object(OBJECT).unwrap().modifiers.len();
    scene.execute(freeze()).unwrap();
    assert_eq!(scene.object(OBJECT).unwrap().modifiers.len(), count);
    scene.undo().unwrap();
    scene.undo().unwrap();
    assert_eq!(
        scene.object(OBJECT).unwrap().modifiers,
        before.object(OBJECT).unwrap().modifiers
    );
    scene.redo().unwrap();
    assert_live_world_equal(&before, &scene, 12.0, EvaluationTarget::Viewport);
}

#[test]
fn selective_freeze_live_boolean_preserves_unselected_channels_and_world_result() {
    for channels in [
        TransformChannels {
            translation: true,
            rotation: false,
            scale: false,
        },
        TransformChannels {
            translation: false,
            rotation: false,
            scale: true,
        },
        TransformChannels {
            translation: true,
            rotation: false,
            scale: true,
        },
    ] {
        let mut scene = live_boolean_fixture();
        let before = scene.clone();
        scene
            .execute(Command::FreezeTransformChannels {
                object_id: OBJECT,
                channels,
                bake_animation: false,
            })
            .unwrap();
        let transform = &scene.object(OBJECT).unwrap().transform;
        assert_eq!(
            transform.translation,
            if channels.translation {
                [0.0; 3]
            } else {
                [3.0, -2.0, 1.0]
            }
        );
        assert_eq!(
            transform.scale,
            if channels.scale {
                [1.0; 3]
            } else {
                [2.0, 0.5, 1.0]
            }
        );
        for target in [EvaluationTarget::Viewport, EvaluationTarget::Render] {
            assert_live_world_equal(&before, &scene, 0.0, target);
        }
    }
}

#[test]
fn rotation_freeze_live_boolean_retains_nonuniform_scale_without_shear_loss() {
    for rotation in [[0.0, 0.0, 90.0], [17.0, 31.0, -23.0]] {
        let mut scene = live_boolean_fixture_with_rotation(rotation);
        let before = scene.clone();
        let source = scene.object(OBJECT).unwrap().mesh.clone();
        let tool = scene.object(ObjectId(2)).unwrap().clone();
        let existing = scene.object(OBJECT).unwrap().modifiers.clone();
        scene
            .execute(Command::FreezeTransformChannels {
                object_id: OBJECT,
                channels: TransformChannels {
                    translation: false,
                    rotation: true,
                    scale: false,
                },
                bake_animation: false,
            })
            .unwrap();
        let object = scene.object(OBJECT).unwrap();
        assert_eq!(object.transform.translation, [3.0, -2.0, 1.0]);
        assert_eq!(object.transform.rotation_degrees, [0.0; 3]);
        assert_eq!(object.transform.scale, [2.0, 0.5, 1.0]);
        assert_eq!(object.mesh, source);
        assert_eq!(*scene.object(ObjectId(2)).unwrap(), tool);
        for modifier in existing {
            assert!(object.modifiers.contains(&modifier));
        }
        for target in [EvaluationTarget::Viewport, EvaluationTarget::Render] {
            assert_live_world_equal(&before, &scene, 0.0, target);
        }
    }
}

#[test]
fn live_boolean_freeze_rejects_topology_sensitive_suffixes_atomically_in_all_visibility_states() {
    let suffixes = [
        Command::AddSubdivision {
            object_id: OBJECT,
            name: "Topology-dependent suffix".into(),
            levels: 1,
            render_levels: 1,
        },
        Command::AddSimpleDeform {
            object_id: OBJECT,
            name: "Nonlinear suffix".into(),
            mode: SimpleDeformMode::Twist,
            axis: SimpleDeformAxis::Z,
            angle_degrees: 30.0,
            factor: 0.0,
            length: 2.0,
            origin: [0.0; 3],
            limits: None,
            falloff: 0.0,
        },
    ];
    for suffix in suffixes {
        for (enabled, viewport, render) in [
            (true, true, true),
            (false, true, true),
            (true, false, false),
            (true, true, false),
            (true, false, true),
        ] {
            let mut scene = live_boolean_fixture();
            scene.execute(suffix.clone()).unwrap();
            let mut modifier = scene
                .object(OBJECT)
                .unwrap()
                .modifiers
                .last()
                .unwrap()
                .clone();
            match &mut modifier {
                Modifier::Subdivision(settings) => {
                    settings.enabled = enabled;
                    settings.show_viewport = viewport;
                    settings.show_render = render;
                }
                Modifier::SimpleDeform(settings) => {
                    settings.enabled = enabled;
                    settings.show_viewport = viewport;
                    settings.show_render = render;
                }
                _ => unreachable!(),
            }
            scene
                .execute(Command::SetModifier {
                    object_id: OBJECT,
                    modifier,
                })
                .unwrap();
            for command in [
                freeze(),
                Command::FreezeTransformChannels {
                    object_id: OBJECT,
                    channels: TransformChannels {
                        translation: true,
                        rotation: false,
                        scale: false,
                    },
                    bake_animation: false,
                },
            ] {
                let mut reference = scene.clone();
                let before = state(&scene);
                let log = journal(&scene);
                let error = scene.execute(command).unwrap_err().to_string();
                assert!(error.contains("topology-sensitive suffix"), "{error}");
                assert!(error.contains("Apply the stack"), "{error}");
                assert_eq!(state(&scene), before);
                assert_eq!(journal(&scene), log);
                // A rejected command must not add a hidden undo entry.
                scene.undo().unwrap();
                reference.undo().unwrap();
                assert_eq!(state(&scene), state(&reference));
                assert_eq!(journal(&scene), journal(&reference));
                scene.redo().unwrap();
                reference.redo().unwrap();
                assert_eq!(state(&scene), state(&reference));
                assert_eq!(journal(&scene), journal(&reference));
            }
        }
    }
}

#[test]
fn freezing_an_ordinary_cutter_guards_direct_and_transitive_authored_boolean_consumers() {
    for transitive in [false, true] {
        for muted_references in [false, true] {
            let mut scene = live_boolean_fixture();
            let consumer = if transitive {
                scene
                    .execute(Command::CreateCube {
                        name: "Transitive Boolean consumer".into(),
                        size: 2.0,
                    })
                    .unwrap();
                scene
                    .execute(Command::AddBoolean {
                        object_id: ObjectId(3),
                        name: "Consumes intermediate Boolean".into(),
                        operand_object_id: OBJECT,
                        operation: GeneralBooleanResultOperation::Union,
                        operand_material_slot: None,
                    })
                    .unwrap();
                ObjectId(3)
            } else {
                OBJECT
            };
            scene
                .execute(Command::AddSubdivision {
                    object_id: consumer,
                    name: "Consumer topology-sensitive suffix".into(),
                    levels: 1,
                    render_levels: 1,
                })
                .unwrap();
            if muted_references {
                for id in [OBJECT, consumer] {
                    let mut modifier = scene.object(id).unwrap().modifiers[0].clone();
                    let Modifier::Boolean(settings) = &mut modifier else {
                        panic!()
                    };
                    settings.enabled = false;
                    settings.show_viewport = false;
                    settings.show_render = false;
                    scene
                        .execute(Command::SetModifier {
                            object_id: id,
                            modifier,
                        })
                        .unwrap();
                }
            }
            assert!(scene.object(ObjectId(2)).unwrap().modifiers.is_empty());
            for command in [
                Command::FreezeTransforms {
                    object_id: ObjectId(2),
                    bake_animation: false,
                },
                Command::FreezeTransformChannels {
                    object_id: ObjectId(2),
                    channels: TransformChannels {
                        translation: true,
                        rotation: false,
                        scale: false,
                    },
                    bake_animation: false,
                },
            ] {
                let mut reference = scene.clone();
                let before = state(&scene);
                let log = journal(&scene);
                let error = scene.execute(command).unwrap_err().to_string();
                assert!(error.contains("Freeze of object 2"), "{error}");
                assert!(
                    error.contains(&format!("Boolean-dependent object {}", consumer.0)),
                    "{error}"
                );
                assert!(error.contains("Apply the stack"), "{error}");
                assert_eq!(state(&scene), before);
                assert_eq!(journal(&scene), log);
                scene.undo().unwrap();
                reference.undo().unwrap();
                assert_eq!(state(&scene), state(&reference));
                assert_eq!(journal(&scene), journal(&reference));
                scene.redo().unwrap();
                reference.redo().unwrap();
                assert_eq!(state(&scene), state(&reference));
                assert_eq!(journal(&scene), journal(&reference));
            }

            // No coordinate change needs the graph guard. Identity Freeze
            // leaves content and allocation untouched, but a successful
            // command still records its normal revision/journal/undo event.
            let mut identity = state(&scene);
            identity["contents"]["objects"]["2"]["transform"] =
                serde_json::to_value(Transform::default()).unwrap();
            let mut identity: Scene = serde_json::from_value(identity).unwrap();
            identity.validate().unwrap();
            let unchanged = state(&identity);
            let initial_revision = identity.revision;
            let initial_digest = identity.digest().unwrap();
            let initial_entries = identity.command_log_file().unwrap().entries.len();
            let assert_identity_content = |scene: &Scene, transactions: u64| {
                let mut expected = unchanged.clone();
                expected["revision"] = serde_json::json!(initial_revision + transactions);
                // Every other serialized field, including source geometry,
                // modifier lists and allocator watermarks, stays exact.
                assert_eq!(state(scene), expected);
                assert_eq!(scene.digest().unwrap(), initial_digest);
                assert_eq!(
                    scene.command_log_file().unwrap().entries.len(),
                    initial_entries + transactions as usize
                );
            };
            let result = identity
                .execute(Command::FreezeTransforms {
                    object_id: ObjectId(2),
                    bake_animation: false,
                })
                .unwrap();
            assert!(matches!(
                &result.results[0],
                CommandResult::TransformsFrozen {
                    modifier_id: None,
                    ..
                }
            ));
            assert_identity_content(&identity, 1);
            let result = identity
                .execute(Command::FreezeTransformChannels {
                    object_id: ObjectId(2),
                    channels: TransformChannels {
                        translation: true,
                        rotation: false,
                        scale: false,
                    },
                    bake_animation: false,
                })
                .unwrap();
            assert!(matches!(
                &result.results[0],
                CommandResult::TransformChannelsFrozen { modifier_ids, animation_baked:false, .. }
                    if modifier_ids.is_empty()
            ));
            assert_identity_content(&identity, 2);
            // Both identity commands retain the established history behavior.
            identity.undo().unwrap();
            assert_identity_content(&identity, 3);
            identity.undo().unwrap();
            assert_identity_content(&identity, 4);
            identity.redo().unwrap();
            assert_identity_content(&identity, 5);
            identity.redo().unwrap();
            assert_identity_content(&identity, 6);
        }
    }
}

#[test]
fn boolean_freeze_inverse_bounds_refuse_atomically_even_for_muted_modifiers() {
    let mut scene = live_boolean_fixture();
    let mut boolean = scene.object(OBJECT).unwrap().modifiers[0].clone();
    let Modifier::Boolean(settings) = &mut boolean else {
        panic!()
    };
    settings.enabled = false;
    scene
        .execute(Command::SetModifier {
            object_id: OBJECT,
            modifier: boolean,
        })
        .unwrap();
    scene
        .execute(Command::Transform {
            object_id: OBJECT,
            transform: Transform {
                scale: [2_000_000.0, 1.0, 1.0],
                ..Default::default()
            },
        })
        .unwrap();
    let before = state(&scene);
    let log = journal(&scene);
    let error = scene.execute(freeze()).unwrap_err().to_string();
    assert!(error.contains("inverse coordinate compensation"), "{error}");
    assert_eq!(state(&scene), before);
    assert_eq!(journal(&scene), log);
}

fn pose() -> Transform {
    Transform {
        translation: [3.0, -2.0, 1.5],
        rotation_degrees: [17.0, 31.0, -23.0],
        scale: [1.8, 0.7, 1.2],
    }
}

fn freeze() -> Command {
    Command::FreezeTransforms {
        object_id: OBJECT,
        bake_animation: false,
    }
}

fn state(scene: &Scene) -> serde_json::Value {
    serde_json::to_value(scene).unwrap()
}

fn journal(scene: &Scene) -> serde_json::Value {
    serde_json::to_value(scene.command_log_file().unwrap()).unwrap()
}

fn assert_vector(a: [f32; 3], b: [f32; 3]) {
    assert!(
        (Vec3::from(a) - Vec3::from(b)).length() < 5.0e-5,
        "{a:?} != {b:?}"
    );
}

fn assert_transformed_mesh(source: &Mesh, transformed: &Mesh, transform: &Transform) {
    assert_eq!(source.faces, transformed.faces);
    assert_eq!(source.uv0, transformed.uv0);
    assert_eq!(source.vertices.len(), transformed.vertices.len());
    let matrix = transform.matrix();
    let normal_matrix = matrix.inverse().transpose();
    for (a, b) in source.vertices.iter().zip(&transformed.vertices) {
        assert_eq!(a.id, b.id);
        assert_vector(
            matrix.transform_point3(Vec3::from(a.position)).to_array(),
            b.position,
        );
    }
    assert_eq!(
        source.corner_normals.len(),
        transformed.corner_normals.len()
    );
    for (face, normals) in &source.corner_normals {
        let actual = &transformed.corner_normals[face];
        for (a, b) in normals.iter().zip(actual) {
            assert_vector(
                normal_matrix
                    .transform_vector3(Vec3::from(*a))
                    .normalize()
                    .to_array(),
                *b,
            );
        }
    }
}

#[test]
fn transform_modifier_preserves_source_ids_uvs_materials_and_transforms_authored_normals() {
    let mut scene = cube();
    scene
        .execute(Command::AddWeightedNormal {
            object_id: OBJECT,
            name: "Normals".into(),
            strength: 1.0,
        })
        .unwrap();
    let normal_id = scene.object(OBJECT).unwrap().modifiers[0].id();
    scene
        .execute(Command::ApplyModifier {
            object_id: OBJECT,
            modifier_id: normal_id,
            target: EvaluationTarget::Viewport,
        })
        .unwrap();
    let source = scene.object(OBJECT).unwrap().mesh.clone();
    assert!(!source.corner_normals.is_empty());
    let changed = scene
        .execute(Command::AddTransform {
            object_id: OBJECT,
            name: "XForm".into(),
            transform: pose(),
        })
        .unwrap();
    assert_eq!(changed.changed_ids, [OBJECT]);
    let object = scene.object(OBJECT).unwrap();
    assert_eq!(object.mesh, source);
    for target in [EvaluationTarget::Viewport, EvaluationTarget::Render] {
        assert_transformed_mesh(&source, &object.evaluate_at(target, 0.0).unwrap(), &pose());
    }
}

#[test]
fn freeze_appends_after_existing_stack_and_preserves_both_world_evaluations() {
    let mut scene = cube();
    scene
        .execute(Command::AddBevel {
            object_id: OBJECT,
            name: "Render bevel".into(),
            width: 0.12,
            segments: 2,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let mut bevel = scene.object(OBJECT).unwrap().modifiers[0].clone();
    let Modifier::Bevel(settings) = &mut bevel else {
        panic!()
    };
    settings.show_viewport = false;
    scene
        .execute(Command::SetModifier {
            object_id: OBJECT,
            modifier: bevel,
        })
        .unwrap();
    scene
        .execute(Command::AddArray {
            object_id: OBJECT,
            name: "Array".into(),
            count: 2,
            offset: [3.0, 0.0, 0.0],
            object_offset: Transform::default(),
        })
        .unwrap();
    scene
        .execute(Command::AddMirror {
            object_id: OBJECT,
            name: "Mirror".into(),
            axis: ezee_core::MirrorAxis::Y,
            merge: false,
            clipping: false,
            bisect: false,
            merge_distance: 0.001,
        })
        .unwrap();
    scene
        .execute(Command::AddWeightedNormal {
            object_id: OBJECT,
            name: "Smooth".into(),
            strength: 0.8,
        })
        .unwrap();
    scene
        .execute(Command::Transform {
            object_id: OBJECT,
            transform: pose(),
        })
        .unwrap();
    scene
        .execute(Command::SelectFaces {
            object_id: OBJECT,
            face_ids: vec![Id(10)],
        })
        .unwrap();
    let before = scene.object(OBJECT).unwrap().clone();
    let selection = serde_json::to_value(scene.selection()).unwrap();
    let result = scene.execute(freeze()).unwrap();
    let CommandResult::TransformsFrozen {
        modifier_id: Some(id),
        animation_baked: false,
        object_id,
    } = result.results[0]
    else {
        panic!()
    };
    assert_eq!(object_id, OBJECT);
    assert_eq!(result.changed_ids, [OBJECT]);
    let after = scene.object(OBJECT).unwrap();
    assert_eq!(after.mesh, before.mesh);
    assert_eq!(after.transform, Transform::default());
    assert_eq!(
        &after.modifiers[..before.modifiers.len()],
        before.modifiers.as_slice()
    );
    assert_eq!(after.modifiers.last().unwrap().id(), id);
    assert_eq!(serde_json::to_value(scene.selection()).unwrap(), selection);
    for target in [EvaluationTarget::Viewport, EvaluationTarget::Render] {
        assert_transformed_mesh(
            &before.evaluate_at(target, 0.0).unwrap(),
            &after.evaluate_at(target, 0.0).unwrap(),
            &pose(),
        );
    }
}

fn shape(scene: &mut Scene) {
    scene
        .execute(Command::AddShapeKey {
            object_id: OBJECT,
            name: "Lift".into(),
        })
        .unwrap();
    scene
        .execute(Command::SetShapeKeyVertices {
            object_id: OBJECT,
            shape_key_id: ShapeKeyId(1),
            vertices: vec![ShapeKeyVertex {
                vertex_id: Id(7),
                position: [1.0, 1.0, 1.6],
            }],
        })
        .unwrap();
    for (frame, weight) in [(0.0, 0.0), (10.0, 1.0)] {
        scene
            .execute(Command::SetShapeKeyKeyframe {
                object_id: OBJECT,
                shape_key_id: ShapeKeyId(1),
                frame,
                weight,
                interpolation: Interpolation::Linear,
            })
            .unwrap();
    }
}

#[test]
fn freeze_retains_sparse_shape_targets_and_weight_animation_at_every_sample() {
    let mut scene = cube();
    shape(&mut scene);
    scene
        .execute(Command::Transform {
            object_id: OBJECT,
            transform: pose(),
        })
        .unwrap();
    scene.execute(Command::SetFrame { frame: 5.0 }).unwrap();
    let before = scene.object(OBJECT).unwrap().clone();
    scene.execute(freeze()).unwrap();
    let after = scene.object(OBJECT).unwrap();
    assert_eq!(after.shape_keys, before.shape_keys);
    assert_eq!(after.mesh, before.mesh);
    for frame in [0.0, 2.5, 5.0, 10.0] {
        for target in [EvaluationTarget::Viewport, EvaluationTarget::Render] {
            assert_transformed_mesh(
                &before.evaluate_at(target, frame).unwrap(),
                &after.evaluate_at(target, frame).unwrap(),
                &pose(),
            );
        }
    }
}

fn animate(scene: &mut Scene) {
    for (frame, transform) in [(0.0, Transform::default()), (10.0, pose())] {
        scene
            .execute(Command::SetTransformKeyframe {
                object_id: OBJECT,
                keyframe: TransformKeyframe {
                    frame,
                    transform,
                    interpolation: Interpolation::Linear,
                },
            })
            .unwrap();
    }
    scene.execute(Command::SetFrame { frame: 5.0 }).unwrap();
}

#[test]
fn animated_freeze_requires_opt_in_samples_current_frame_and_keeps_shape_animation() {
    let mut scene = cube();
    shape(&mut scene);
    animate(&mut scene);
    let before = state(&scene);
    let log = journal(&scene);
    let error = scene.execute(freeze()).unwrap_err();
    assert!(error.to_string().contains("bake_animation=true"));
    assert_eq!(state(&scene), before);
    assert_eq!(journal(&scene), log);
    let old_object = scene.object(OBJECT).unwrap().clone();
    let sampled = old_object.transform_at(5.0).unwrap();
    let result = scene
        .execute(Command::FreezeTransforms {
            object_id: OBJECT,
            bake_animation: true,
        })
        .unwrap();
    assert!(matches!(
        result.results[0],
        CommandResult::TransformsFrozen {
            animation_baked: true,
            modifier_id: Some(_),
            ..
        }
    ));
    let object = scene.object(OBJECT).unwrap();
    assert!(object.transform_keyframes.is_empty());
    assert_eq!(object.shape_keys, old_object.shape_keys);
    assert_transformed_mesh(
        &old_object
            .evaluate_at(EvaluationTarget::Viewport, 5.0)
            .unwrap(),
        &object.evaluate_at(EvaluationTarget::Viewport, 5.0).unwrap(),
        &sampled,
    );
    assert_eq!(object.transform_at(10.0).unwrap(), Transform::default());
}

#[test]
fn reset_changes_only_object_transform_and_requires_explicit_key_removal() {
    let mut scene = cube();
    shape(&mut scene);
    scene
        .execute(Command::AddTransform {
            object_id: OBJECT,
            name: "Preserved".into(),
            transform: pose(),
        })
        .unwrap();
    scene
        .execute(Command::Transform {
            object_id: OBJECT,
            transform: pose(),
        })
        .unwrap();
    let before = scene.object(OBJECT).unwrap().clone();
    let result = scene
        .execute(Command::ResetTransforms {
            object_id: OBJECT,
            clear_animation: false,
        })
        .unwrap();
    assert!(matches!(
        result.results[0],
        CommandResult::TransformsReset {
            animation_cleared: false,
            ..
        }
    ));
    let after = scene.object(OBJECT).unwrap();
    assert_eq!(after.transform, Transform::default());
    assert_eq!(after.mesh, before.mesh);
    assert_eq!(after.modifiers, before.modifiers);
    assert_eq!(after.shape_keys, before.shape_keys);
    animate(&mut scene);
    let state_before = state(&scene);
    let log = journal(&scene);
    assert!(scene
        .execute(Command::ResetTransforms {
            object_id: OBJECT,
            clear_animation: false
        })
        .unwrap_err()
        .to_string()
        .contains("clear_animation=true"));
    assert_eq!(state(&scene), state_before);
    assert_eq!(journal(&scene), log);
    let result = scene
        .execute(Command::ResetTransforms {
            object_id: OBJECT,
            clear_animation: true,
        })
        .unwrap();
    assert!(matches!(
        result.results[0],
        CommandResult::TransformsReset {
            animation_cleared: true,
            ..
        }
    ));
    assert!(scene.object(OBJECT).unwrap().transform_keyframes.is_empty());
    assert_eq!(scene.object(OBJECT).unwrap().shape_keys, before.shape_keys);
}

#[test]
fn identity_freeze_avoids_a_modifier_and_dry_run_history_save_replay_are_exact() {
    let mut scene = cube();
    let identity = scene.execute(freeze()).unwrap();
    assert!(matches!(
        identity.results[0],
        CommandResult::TransformsFrozen {
            modifier_id: None,
            animation_baked: false,
            ..
        }
    ));
    assert!(scene.object(OBJECT).unwrap().modifiers.is_empty());
    scene
        .execute(Command::Transform {
            object_id: OBJECT,
            transform: pose(),
        })
        .unwrap();
    let before = state(&scene);
    let log_before = journal(&scene);
    let dry = scene
        .execute_batch(scene.project_id, scene.revision, vec![freeze()], true)
        .unwrap();
    assert_eq!(state(&scene), before);
    assert_eq!(journal(&scene), log_before);
    assert_eq!(dry.changed_ids, [OBJECT]);
    let applied = scene.execute(freeze()).unwrap();
    assert_eq!(
        serde_json::to_value(&dry.results).unwrap(),
        serde_json::to_value(&applied.results).unwrap()
    );
    let frozen = scene.digest().unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.object(OBJECT).unwrap().transform, pose());
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), frozen);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("frozen.ezee");
    scene.save(&path).unwrap();
    let reopened = Scene::open(path).unwrap();
    assert_eq!(reopened.digest().unwrap(), frozen);
    assert_eq!(reopened.schema_version, CURRENT_SCHEMA_VERSION);
    assert_eq!(
        scene
            .command_log_file()
            .unwrap()
            .replay()
            .unwrap()
            .digest()
            .unwrap(),
        frozen
    );
    scene.undo().unwrap();
    let first_id = match applied.results[0] {
        CommandResult::TransformsFrozen {
            modifier_id: Some(id),
            ..
        } => id,
        _ => panic!(),
    };
    let next = scene.execute(freeze()).unwrap();
    let next_id = match next.results[0] {
        CommandResult::TransformsFrozen {
            modifier_id: Some(id),
            ..
        } => id,
        _ => panic!(),
    };
    assert!(next_id > first_id);
}

#[test]
fn transform_visibility_reorder_apply_and_failed_settings_follow_modifier_contract() {
    let mut scene = cube();
    let source = scene.object(OBJECT).unwrap().mesh.clone();
    scene
        .execute(Command::AddTransform {
            object_id: OBJECT,
            name: "XForm".into(),
            transform: pose(),
        })
        .unwrap();
    let id = scene.object(OBJECT).unwrap().modifiers[0].id();
    let mut modifier = scene.object(OBJECT).unwrap().modifiers[0].clone();
    let Modifier::Transform(settings) = &mut modifier else {
        panic!()
    };
    settings.show_viewport = false;
    scene
        .execute(Command::SetModifier {
            object_id: OBJECT,
            modifier: modifier.clone(),
        })
        .unwrap();
    assert_eq!(
        scene
            .object(OBJECT)
            .unwrap()
            .evaluate(EvaluationTarget::Viewport)
            .unwrap(),
        source
    );
    assert_transformed_mesh(
        &source,
        &scene
            .object(OBJECT)
            .unwrap()
            .evaluate(EvaluationTarget::Render)
            .unwrap(),
        &pose(),
    );
    let before = state(&scene);
    let log = journal(&scene);
    let Modifier::Transform(settings) = &mut modifier else {
        panic!()
    };
    settings.transform.scale[0] = 0.0;
    assert!(scene
        .execute(Command::SetModifier {
            object_id: OBJECT,
            modifier
        })
        .is_err());
    assert_eq!(state(&scene), before);
    assert_eq!(journal(&scene), log);
    scene
        .execute(Command::AddArray {
            object_id: OBJECT,
            name: "Array".into(),
            count: 2,
            offset: [4.0, 0.0, 0.0],
            object_offset: Transform::default(),
        })
        .unwrap();
    scene
        .execute(Command::MoveModifier {
            object_id: OBJECT,
            modifier_id: id,
            index: 1,
        })
        .unwrap();
    let expected = scene
        .object(OBJECT)
        .unwrap()
        .evaluate(EvaluationTarget::Render)
        .unwrap();
    scene
        .execute(Command::ApplyModifier {
            object_id: OBJECT,
            modifier_id: id,
            target: EvaluationTarget::Render,
        })
        .unwrap();
    assert!(scene.object(OBJECT).unwrap().modifiers.is_empty());
    assert_eq!(scene.object(OBJECT).unwrap().mesh, expected);
}

#[test]
fn exhausted_modifier_ids_invalid_geometry_and_missing_objects_rollback_atomically() {
    let mut scene = cube();
    scene
        .execute(Command::Transform {
            object_id: OBJECT,
            transform: pose(),
        })
        .unwrap();
    let mut value = state(&scene);
    value["contents"]["objects"]["1"]["next_modifier_id"] = serde_json::json!(u64::MAX);
    let mut exhausted: Scene = serde_json::from_value(value).unwrap();
    exhausted.validate().unwrap();
    let before = state(&exhausted);
    let log = journal(&exhausted);
    assert!(exhausted
        .execute(freeze())
        .unwrap_err()
        .to_string()
        .contains("modifier ID space exhausted"));
    assert_eq!(state(&exhausted), before);
    assert_eq!(journal(&exhausted), log);

    let before = state(&scene);
    let log = journal(&scene);
    let invalid = Transform {
        translation: [0.0; 3],
        rotation_degrees: [0.0; 3],
        scale: [2.0e-6; 3],
    };
    assert!(scene
        .execute(Command::AddTransform {
            object_id: OBJECT,
            name: "Collapsed".into(),
            transform: invalid
        })
        .is_err());
    assert_eq!(state(&scene), before);
    assert_eq!(journal(&scene), log);
    assert!(scene
        .execute(Command::FreezeTransforms {
            object_id: ObjectId(999),
            bake_animation: false
        })
        .is_err());
    assert!(scene
        .execute(Command::ResetTransforms {
            object_id: ObjectId(999),
            clear_animation: false
        })
        .is_err());
    assert_eq!(state(&scene), before);
}

#[test]
fn schema_eighteen_migrates_in_memory_and_xform_keeps_gltf_morph_export() {
    let mut scene = cube();
    shape(&mut scene);
    scene
        .execute(Command::Transform {
            object_id: OBJECT,
            transform: pose(),
        })
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let old_path = dir.path().join("legacy.ezee");
    let mut legacy = state(&scene);
    legacy["schema_version"] = 18.into();
    let bytes = serde_json::to_vec_pretty(&legacy).unwrap();
    std::fs::write(&old_path, &bytes).unwrap();
    let mut migrated = Scene::open(&old_path).unwrap();
    assert_eq!(migrated.schema_version, CURRENT_SCHEMA_VERSION);
    assert_eq!(std::fs::read(&old_path).unwrap(), bytes);
    migrated.execute(freeze()).unwrap();
    let gltf_path = dir.path().join("frozen.gltf");
    let report = migrated.export_gltf(&gltf_path).unwrap();
    assert!(report
        .warnings
        .iter()
        .all(|warning| !warning.contains("cannot preserve linear morph")));
    let gltf: serde_json::Value =
        serde_json::from_slice(&std::fs::read(gltf_path).unwrap()).unwrap();
    assert_eq!(
        gltf["meshes"][0]["primitives"][0]["targets"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(gltf["animations"]
        .as_array()
        .is_some_and(|animations| !animations.is_empty()));
}
