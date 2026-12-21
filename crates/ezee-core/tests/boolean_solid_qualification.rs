use ezee_core::{
    boolean_union_disjoint, general_boolean_solid_qualification, ComponentId, Face,
    GeneralBooleanOperand, GeneralBooleanSolidLimits, Mesh, Vertex,
};

fn qualify(mesh: &Mesh) -> ezee_core::GeneralBooleanSolidQualification {
    general_boolean_solid_qualification(
        mesh,
        GeneralBooleanOperand::Left,
        GeneralBooleanSolidLimits::default(),
    )
    .unwrap()
}

fn translated(mut mesh: Mesh, offset: [f32; 3]) -> Mesh {
    for vertex in &mut mesh.vertices {
        for (value, delta) in vertex.position.iter_mut().zip(offset) {
            *value += delta;
        }
    }
    mesh
}

#[test]
fn one_cube_is_one_outward_shell() {
    let result = qualify(&Mesh::cube("cube", 2.0).unwrap());
    assert!(result.complete);
    assert!(result.shell_containment_checked);
    assert_eq!(result.shells.len(), 1);
    assert_eq!(result.shells[0].containment_depth, 0);
    assert!(result.shells[0].outward);
    assert!(result.shells[0].parent_shell.is_none());
    assert!((result.occupied_volume - 8.0).abs() < 1.0e-9);
    assert!(result.source_audit.no_self_intersections_found);
}

#[test]
fn disjoint_cubes_are_independent_outer_shells() {
    let left = Mesh::cube("left", 2.0).unwrap();
    let right = translated(Mesh::cube("right", 2.0).unwrap(), [5.0, 0.0, 0.0]);
    let mesh = boolean_union_disjoint(&left, &right).unwrap();
    let result = qualify(&mesh);
    assert_eq!(result.shells.len(), 2);
    assert!(result
        .shells
        .iter()
        .all(|shell| shell.containment_depth == 0 && shell.outward));
    assert!(result
        .shells
        .iter()
        .all(|shell| shell.parent_shell.is_none()));
    assert!((result.occupied_volume - 16.0).abs() < 1.0e-9);
}

#[test]
fn inverted_component_is_rejected_by_winding_contract() {
    let outer = Mesh::cube("outer", 6.0).unwrap();
    let inner = translated(Mesh::cube("inner", 2.0).unwrap(), [10.0, 0.0, 0.0]);
    let combined = merge_meshes(&outer, &inner, true);
    // The detached shell is reversed but the larger shell remains outward; the
    // total source volume stays positive, so this reaches shell qualification.
    let error = general_boolean_solid_qualification(
        &combined,
        GeneralBooleanOperand::Left,
        GeneralBooleanSolidLimits::default(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("winding") || error.to_string().contains("source"));
}

fn merge_meshes(left: &Mesh, right: &Mesh, reverse_right: bool) -> Mesh {
    let offset = left
        .vertices
        .iter()
        .map(|vertex| vertex.id.0)
        .chain(left.faces.iter().map(|face| face.id.0))
        .max()
        .unwrap()
        + 1;
    let mut vertices = left.vertices.clone();
    vertices.extend(right.vertices.iter().map(|vertex| Vertex {
        id: ComponentId(vertex.id.0 + offset),
        position: vertex.position,
    }));
    let mut faces = left.faces.clone();
    faces.extend(right.faces.iter().map(|face| {
        let mut corners = face
            .vertices
            .iter()
            .map(|id| ComponentId(id.0 + offset))
            .collect::<Vec<_>>();
        if reverse_right {
            corners.reverse();
        }
        Face {
            id: ComponentId(face.id.0 + offset),
            vertices: corners,
            material_slot: face.material_slot,
        }
    }));
    let mut value = serde_json::to_value(left).unwrap();
    value["name"] = "merged-shells".into();
    value["vertices"] = serde_json::to_value(&vertices).unwrap();
    value["faces"] = serde_json::to_value(&faces).unwrap();
    value["uv0"] = serde_json::json!({});
    value["corner_normals"] = serde_json::json!({});
    let next = vertices
        .iter()
        .map(|vertex| vertex.id.0)
        .chain(faces.iter().map(|face| face.id.0))
        .max()
        .unwrap()
        + 1;
    value["next_component_id"] = next.into();
    serde_json::from_value(value).unwrap()
}

#[test]
fn nested_cavity_and_depth_two_island_have_analytic_occupied_volume() {
    let outer = Mesh::cube("outer", 6.0).unwrap();
    let cavity = Mesh::cube("cavity", 4.0).unwrap();
    let island = Mesh::cube("island", 2.0).unwrap();
    let with_cavity = merge_meshes(&outer, &cavity, true);
    let shell = qualify(&with_cavity);
    assert_eq!(
        shell
            .shells
            .iter()
            .map(|s| s.containment_depth)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
    assert_eq!(shell.shells[1].parent_shell, Some(0));
    assert!((shell.occupied_volume - (216.0 - 64.0)).abs() < 1.0e-10);
    assert!(shell.ray_attempts >= shell.containment_tests);
    let three = merge_meshes(&with_cavity, &island, false);
    let before = serde_json::to_vec(&three).unwrap();
    let result = qualify(&three);
    assert_eq!(
        result
            .shells
            .iter()
            .map(|s| s.containment_depth)
            .collect::<Vec<_>>(),
        vec![0, 1, 2]
    );
    assert_eq!(result.shells[2].parent_shell, Some(1));
    assert!(result.shells[0].outward && !result.shells[1].outward && result.shells[2].outward);
    assert!((result.occupied_volume - (216.0 - 64.0 + 8.0)).abs() < 1.0e-10);
    assert_eq!(serde_json::to_vec(&three).unwrap(), before);
    assert!(result
        .shells
        .iter()
        .all(|shell| shell.volume_error_bound < 1.0e-8));
}

#[test]
fn nested_outward_inner_shell_is_not_a_valid_cavity() {
    let mesh = merge_meshes(
        &Mesh::cube("outer", 6.0).unwrap(),
        &Mesh::cube("inner", 2.0).unwrap(),
        false,
    );
    mesh.validate().unwrap();
    let error = general_boolean_solid_qualification(
        &mesh,
        GeneralBooleanOperand::Left,
        GeneralBooleanSolidLimits::default(),
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("winding disagrees with containment depth 1"),
        "{error}"
    );
}

#[test]
fn surface_crossing_and_touching_shells_reject_before_containment() {
    let left = Mesh::cube("left", 2.0).unwrap();
    for offset in [1.0, 2.0] {
        let right = translated(Mesh::cube("right", 2.0).unwrap(), [offset, 0.0, 0.0]);
        let mesh = merge_meshes(&left, &right, false);
        mesh.validate().unwrap();
        let before = serde_json::to_vec(&mesh).unwrap();
        let error = general_boolean_solid_qualification(
            &mesh,
            GeneralBooleanOperand::Left,
            GeneralBooleanSolidLimits::default(),
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("self-intersection audit"),
            "{error}"
        );
        assert_eq!(serde_json::to_vec(&mesh).unwrap(), before);
    }
}

#[test]
fn sparse_reordered_sources_keep_identical_qualified_records() {
    let outer = Mesh::cube("outer", 6.0).unwrap();
    let mesh = merge_meshes(&outer, &Mesh::cube("inner", 2.0).unwrap(), true);
    let mut sparse = serde_json::to_value(&mesh).unwrap();
    let remap = |value: &mut serde_json::Value| {
        *value = (u64::MAX - 10_000 + value.as_u64().unwrap() * 17).into();
    };
    for vertex in sparse["vertices"].as_array_mut().unwrap() {
        remap(&mut vertex["id"]);
    }
    for face in sparse["faces"].as_array_mut().unwrap() {
        remap(&mut face["id"]);
        for corner in face["vertices"].as_array_mut().unwrap() {
            remap(corner);
        }
    }
    sparse["next_component_id"] = u64::MAX.into();
    let source: Mesh = serde_json::from_value(sparse).unwrap();
    let expected = qualify(&source);
    let mut reordered = source.clone();
    reordered.vertices.reverse();
    reordered.faces.reverse();
    let before = serde_json::to_vec(&reordered).unwrap();
    assert_eq!(qualify(&reordered), expected);
    assert_eq!(serde_json::to_vec(&reordered).unwrap(), before);
    assert!(expected.shells[0].first_source_face_id.0 > u64::MAX - 10_000);
}

#[test]
fn separate_shell_containment_ray_and_retry_limits_fail_explicitly() {
    let mesh = merge_meshes(
        &Mesh::cube("outer", 6.0).unwrap(),
        &Mesh::cube("cavity", 2.0).unwrap(),
        true,
    );
    for (limits, expected) in [
        (
            GeneralBooleanSolidLimits {
                max_shells: 1,
                ..GeneralBooleanSolidLimits::default()
            },
            "shell limit",
        ),
        (
            GeneralBooleanSolidLimits {
                max_containment_tests: 1,
                ..GeneralBooleanSolidLimits::default()
            },
            "containment-test limit",
        ),
        (
            GeneralBooleanSolidLimits {
                max_ray_triangle_tests: 1,
                ..GeneralBooleanSolidLimits::default()
            },
            "ray-triangle-test limit",
        ),
        (
            GeneralBooleanSolidLimits {
                max_ray_attempts_per_query: 1,
                ..GeneralBooleanSolidLimits::default()
            },
            "bounded ray retries",
        ),
        (
            GeneralBooleanSolidLimits {
                max_ray_attempts_per_query: 17,
                ..GeneralBooleanSolidLimits::default()
            },
            "at most sixteen",
        ),
    ] {
        let before = serde_json::to_vec(&mesh).unwrap();
        let error = general_boolean_solid_qualification(&mesh, GeneralBooleanOperand::Left, limits)
            .unwrap_err();
        assert!(error.to_string().contains(expected), "{error}");
        assert_eq!(serde_json::to_vec(&mesh).unwrap(), before);
    }
    let result = qualify(&mesh);
    let exact = GeneralBooleanSolidLimits {
        max_shells: result.shells.len(),
        max_containment_tests: result.containment_tests,
        max_ray_triangle_tests: result.ray_triangle_tests,
        ..GeneralBooleanSolidLimits::default()
    };
    assert_eq!(
        general_boolean_solid_qualification(&mesh, GeneralBooleanOperand::Left, exact).unwrap(),
        result
    );
}

fn analytic_tetrahedron() -> Mesh {
    let mut value = serde_json::to_value(Mesh::cube("tetrahedron", 2.0).unwrap()).unwrap();
    value["vertices"] = serde_json::json!([
        { "id": 1, "position": [0.0, 0.0, 0.0] },
        { "id": 2, "position": [6.0, 0.0, 0.0] },
        { "id": 3, "position": [0.0, 6.0, 0.0] },
        { "id": 4, "position": [0.0, 0.0, 6.0] }
    ]);
    value["faces"] = serde_json::json!([
        { "id": 5, "vertices": [1, 3, 2], "material_slot": null },
        { "id": 6, "vertices": [1, 2, 4], "material_slot": null },
        { "id": 7, "vertices": [1, 4, 3], "material_slot": null },
        { "id": 8, "vertices": [2, 3, 4], "material_slot": null }
    ]);
    value["next_component_id"] = 9.into();
    let mesh: Mesh = serde_json::from_value(value).unwrap();
    mesh.validate().unwrap();
    mesh
}

#[test]
fn tetrahedron_uses_solid_membership_instead_of_aabb_membership() {
    let tetrahedron = analytic_tetrahedron();
    // All corners are within [0,6]^3, but x+y+z>6 puts the whole cube
    // outside the tetrahedron. An AABB-only container would get depth wrong.
    let outside = translated(Mesh::cube("outside", 1.0).unwrap(), [4.0, 4.0, 4.0]);
    let disconnected = merge_meshes(&tetrahedron, &outside, false);
    let report = qualify(&disconnected);
    assert_eq!(
        report
            .shells
            .iter()
            .map(|shell| shell.containment_depth)
            .collect::<Vec<_>>(),
        vec![0, 0]
    );
    assert!((report.occupied_volume - (216.0 / 6.0 + 1.0)).abs() < 1.0e-10);
    let inside = translated(Mesh::cube("cavity", 1.0).unwrap(), [1.0, 1.0, 1.0]);
    let cavity = merge_meshes(&tetrahedron, &inside, true);
    let report = qualify(&cavity);
    assert_eq!(report.shells[1].containment_depth, 1);
    assert!((report.occupied_volume - 35.0).abs() < 1.0e-10);
}

#[test]
fn sheared_translated_shells_retain_nested_volume_and_depth() {
    let mesh = merge_meshes(
        &Mesh::cube("outer", 6.0).unwrap(),
        &Mesh::cube("cavity", 2.0).unwrap(),
        true,
    );
    let mut transformed = mesh;
    for vertex in &mut transformed.vertices {
        let [x, y, z] = vertex.position;
        vertex.position = [x + 0.25 * y + 100.0, y + 0.5 * z - 30.0, z + 10.0];
    }
    let report = qualify(&transformed);
    assert_eq!(
        report
            .shells
            .iter()
            .map(|shell| shell.containment_depth)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
    assert!((report.occupied_volume - 208.0).abs() < 1.0e-9);
    assert_eq!(report.shells[1].parent_shell, Some(0));
}

#[test]
fn invalid_limits_nonfinite_sources_and_reversed_whole_solids_reject() {
    let mesh = Mesh::cube("cube", 2.0).unwrap();
    for limits in [
        GeneralBooleanSolidLimits {
            max_shells: 0,
            ..GeneralBooleanSolidLimits::default()
        },
        GeneralBooleanSolidLimits {
            max_containment_tests: 0,
            ..GeneralBooleanSolidLimits::default()
        },
        GeneralBooleanSolidLimits {
            max_ray_triangle_tests: 0,
            ..GeneralBooleanSolidLimits::default()
        },
        GeneralBooleanSolidLimits {
            max_ray_attempts_per_query: 0,
            ..GeneralBooleanSolidLimits::default()
        },
    ] {
        assert!(
            general_boolean_solid_qualification(&mesh, GeneralBooleanOperand::Left, limits)
                .unwrap_err()
                .to_string()
                .contains("limits must be positive")
        );
    }
    let mut nonfinite = mesh.clone();
    nonfinite.vertices[0].position[0] = f32::INFINITY;
    assert!(general_boolean_solid_qualification(
        &nonfinite,
        GeneralBooleanOperand::Left,
        GeneralBooleanSolidLimits::default()
    )
    .is_err());
    assert!(nonfinite.vertices[0].position[0].is_infinite());
    let mut reversed = mesh;
    for face in &mut reversed.faces {
        face.vertices.reverse();
    }
    let before = serde_json::to_vec(&reversed).unwrap();
    assert!(general_boolean_solid_qualification(
        &reversed,
        GeneralBooleanOperand::Left,
        GeneralBooleanSolidLimits::default()
    )
    .is_err());
    assert_eq!(serde_json::to_vec(&reversed).unwrap(), before);
}
