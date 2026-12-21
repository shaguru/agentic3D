use ezee_core::{ComponentId, Mesh};
use serde_json::json;

fn polygon(points: &[[f32; 3]]) -> Mesh {
    let vertices: Vec<_> = points
        .iter()
        .enumerate()
        .map(|(index, position)| json!({"id":101 + index as u64 * 137,"position":position}))
        .collect();
    let corners: Vec<_> = (0..points.len())
        .map(|index| 101 + index as u64 * 137)
        .collect();
    serde_json::from_value(json!({
        "name":"Sparse polygon", "vertices":vertices,
        "faces":[{"id":10001,"vertices":corners}], "next_component_id":10002
    }))
    .unwrap()
}

fn quad() -> Mesh {
    polygon(&[
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
    ])
}

fn rejects_both(mesh: &Mesh, code: &str, message: &str) {
    for result in [mesh.validate(), mesh.validate_renderable()] {
        let error = result.unwrap_err().info();
        assert_eq!(error.code, code);
        assert_eq!(error.message, message);
    }
}

#[test]
fn sparse_reordered_grid_keeps_topology_attributes_and_normals() {
    let side = 8_usize;
    let width = side + 1;
    let component = |index: usize| 10_000_000_000_u64 + index as u64 * 137;
    let vertices: Vec<_> = (0..width * width)
        .rev()
        .map(|index| {
            json!({"id":component(index),
                "position":[(index % width) as f32,(index / width) as f32,0.0]})
        })
        .collect();
    let faces: Vec<_> = (0..side * side)
        .rev()
        .map(|index| {
            let first = index / side * width + index % side;
            json!({"id":component(width * width + index),"vertices":[
                component(first),component(first+1),component(first+width+1),component(first+width)
            ]})
        })
        .collect();
    let mut mesh: Mesh = serde_json::from_value(json!({
        "name":"Imported sparse grid", "vertices":vertices,"faces":faces,
        "next_component_id":component(width * width + side * side)
    }))
    .unwrap();
    for face in &mesh.faces {
        mesh.uv0.insert(
            face.id,
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        );
        mesh.corner_normals
            .insert(face.id, vec![[0.0, 0.0, 1.0]; 4]);
    }
    let before = serde_json::to_value(&mesh).unwrap();
    for stats in [
        mesh.validate().unwrap(),
        mesh.validate_renderable().unwrap(),
    ] {
        assert_eq!(stats.vertices, width * width);
        assert_eq!(stats.faces, side * side);
        assert_eq!(stats.edges, 2 * side * width);
        assert_eq!(stats.triangles, 2 * side * side);
        assert_eq!(stats.boundary_edges, 4 * side);
    }
    for face in &mesh.faces {
        assert_eq!(mesh.normal(face).unwrap().to_array(), [0.0, 0.0, 1.0]);
    }
    assert_eq!(serde_json::to_value(&mesh).unwrap(), before);
}

#[test]
fn invalid_ids_and_references_keep_their_errors_and_precedence() {
    let mut mesh = quad();
    mesh.vertices[0].id = ComponentId(0);
    mesh.vertices[0].position[0] = f32::NAN;
    rejects_both(
        &mesh,
        "invalid_mesh",
        "invalid mesh: duplicate or zero component ID",
    );

    mesh.vertices[0].id = ComponentId(101);
    mesh.vertices[1].id = ComponentId(101);
    rejects_both(
        &mesh,
        "invalid_mesh",
        "invalid mesh: vertex 101 is not finite",
    );
    mesh.vertices[0].position[0] = 0.0;
    rejects_both(
        &mesh,
        "invalid_mesh",
        "invalid mesh: duplicate or zero component ID",
    );

    let mut mesh = quad();
    mesh.faces[0].id = mesh.vertices[0].id;
    mesh.faces[0].vertices = vec![ComponentId(77); 2];
    rejects_both(
        &mesh,
        "invalid_mesh",
        "invalid mesh: duplicate or zero component ID",
    );
    mesh.faces[0].id = ComponentId(10001);
    rejects_both(
        &mesh,
        "invalid_mesh",
        "invalid mesh: face 10001 needs at least three distinct vertices",
    );
    mesh.faces[0].vertices = vec![ComponentId(101), ComponentId(77), ComponentId(238)];
    rejects_both(
        &mesh,
        "invalid_mesh",
        "invalid mesh: face 10001 references a missing vertex",
    );
}

#[test]
fn uv_and_corner_normal_validation_keep_their_existing_order() {
    let mut mesh = quad();
    mesh.vertices[0].id = ComponentId(0);
    mesh.uv0.insert(ComponentId(10001), vec![[0.0, 0.0]]);
    rejects_both(
        &mesh,
        "invalid_argument",
        "invalid argument: UV0 face 10001 needs one finite UV per corner, each in [-1000000,1000000]",
    );
    mesh.uv0.clear();
    mesh.uv0.insert(ComponentId(77), vec![]);
    rejects_both(&mesh, "face_not_found", "face not found: 77");

    let mut mesh = quad();
    mesh.corner_normals
        .insert(ComponentId(10001), vec![[0.0, 0.0, 0.0]; 4]);
    rejects_both(
        &mesh,
        "invalid_mesh",
        "invalid mesh: corner normals for face 10001 are invalid",
    );
    mesh.faces[0].vertices[0] = ComponentId(77);
    rejects_both(
        &mesh,
        "invalid_mesh",
        "invalid mesh: face 10001 references a missing vertex",
    );

    let mut mesh = quad();
    mesh.corner_normals.insert(ComponentId(77), vec![]);
    rejects_both(&mesh, "face_not_found", "face not found: 77");

    let mut value = serde_json::to_value(quad()).unwrap();
    value["next_component_id"] = json!(10001);
    let mut mesh: Mesh = serde_json::from_value(value).unwrap();
    rejects_both(
        &mesh,
        "invalid_mesh",
        "invalid mesh: component allocator would reuse an ID",
    );
    mesh.corner_normals.insert(ComponentId(77), vec![]);
    rejects_both(&mesh, "face_not_found", "face not found: 77");

    // UV validation follows Mesh::face's first-match behavior for malformed
    // duplicate face IDs. The first record has four corners, so four UVs are
    // accepted by the UV phase and the duplicate-ID error remains next.
    let mut duplicate_first = quad();
    let mut short_duplicate = duplicate_first.faces[0].clone();
    short_duplicate.vertices.pop();
    duplicate_first.faces.push(short_duplicate);
    duplicate_first.uv0.insert(
        ComponentId(10001),
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    );
    rejects_both(
        &duplicate_first,
        "invalid_mesh",
        "invalid mesh: duplicate or zero component ID",
    );

    // If the shorter duplicate is first, the UV error must precede duplicate
    // face validation, just as it did before the index was introduced.
    let mut duplicate_short_first = quad();
    let original = duplicate_short_first.faces[0].clone();
    let mut short_first = original.clone();
    short_first.vertices.pop();
    duplicate_short_first.faces[0] = short_first;
    duplicate_short_first.faces.push(original);
    duplicate_short_first.uv0.insert(
        ComponentId(10001),
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    );
    rejects_both(
        &duplicate_short_first,
        "invalid_argument",
        "invalid argument: UV0 face 10001 needs one finite UV per corner, each in [-1000000,1000000]",
    );

    // A stale UV face is reported before an unrelated malformed vertex.
    let mut stale_uv = quad();
    stale_uv.uv0.insert(ComponentId(777777), vec![[0.0, 0.0]]);
    stale_uv.vertices[0].position[0] = f32::NAN;
    rejects_both(&stale_uv, "face_not_found", "face not found: 777777");

    // An invalid existing face's lower-ID UV record still wins over a later
    // missing-face record, even when the geometry itself is also malformed.
    stale_uv.uv0.insert(ComponentId(10001), vec![[0.0, 0.0]]);
    rejects_both(
        &stale_uv,
        "invalid_argument",
        "invalid argument: UV0 face 10001 needs one finite UV per corner, each in [-1000000,1000000]",
    );
}

#[test]
fn indexed_positions_keep_planarity_collinearity_and_area_boundaries() {
    let mut warped = quad();
    warped.vertices[2].position[2] = 0.4;
    assert_eq!(
        warped.validate().unwrap_err().to_string(),
        "invalid mesh: face 10001 is not planar"
    );
    assert_eq!(warped.validate_renderable().unwrap().triangles, 2);

    let collinear_corner = polygon(&[
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
    ]);
    rejects_both(
        &collinear_corner,
        "invalid_mesh",
        "invalid mesh: face 10001 must be convex without collinear corners",
    );
    let zero_area = polygon(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]]);
    rejects_both(
        &zero_area,
        "invalid_mesh",
        "invalid mesh: face 10001 has zero area",
    );
}

#[test]
fn translated_thin_faces_retain_precise_normals_in_both_windings() {
    let mut mesh = polygon(&[
        [1_000_000.0, -1_000_000.0, 100.0],
        [1_000_000.0 + 0.125, -1_000_000.0, 100.0],
        [1_000_000.0 + 0.125, -999_936.0, 100.0],
        [1_000_000.0, -999_936.0, 100.0],
    ]);
    mesh.vertices.rotate_left(2);
    for expected in [[0.0, 0.0, 1.0], [0.0, 0.0, -1.0]] {
        assert_eq!(mesh.normal(&mesh.faces[0]).unwrap().to_array(), expected);
        assert_eq!(mesh.validate().unwrap().triangles, 2);
        assert_eq!(mesh.validate_renderable().unwrap().boundary_edges, 4);
        mesh.faces[0].vertices.reverse();
    }
}

#[test]
fn public_position_and_normal_queries_preserve_invalid_mesh_behavior() {
    let mut mesh = quad();
    let mut duplicate = mesh.vertices[0].clone();
    duplicate.position = [20.0, 20.0, 20.0];
    mesh.vertices.push(duplicate);
    assert_eq!(
        mesh.positions(&mesh.faces[0]).unwrap()[0].to_array(),
        [0.0; 3]
    );
    assert_eq!(
        mesh.normal(&mesh.faces[0]).unwrap().to_array(),
        [0.0, 0.0, 1.0]
    );
    mesh.faces[0].vertices[0] = ComponentId(77);
    assert_eq!(
        mesh.positions(&mesh.faces[0]).unwrap_err().to_string(),
        "invalid mesh: missing vertex 77"
    );
    assert_eq!(
        mesh.normal(&mesh.faces[0]).unwrap_err().to_string(),
        "invalid mesh: missing vertex 77"
    );
    mesh.faces[0].vertices.clear();
    assert_eq!(
        mesh.normal(&mesh.faces[0]).unwrap_err().to_string(),
        "invalid mesh: face 10001 has zero area"
    );
}

#[test]
fn hashed_validation_indexes_preserve_fan_and_directed_edge_diagnostics() {
    // Two boundary triangles touch only at vertex 900. The edge incidence is
    // valid, but the vertex fan is disconnected and must remain a stable
    // non-manifold diagnostic even though fan traversal now uses hash tables.
    let bow_tie: Mesh = serde_json::from_value(json!({
        "name":"Sparse bow tie",
        "vertices":[
            {"id":900,"position":[0.0,0.0,0.0]},
            {"id":1001,"position":[1.0,0.0,0.0]},
            {"id":2003,"position":[0.0,1.0,0.0]},
            {"id":4007,"position":[-1.0,0.0,0.0]},
            {"id":8011,"position":[0.0,-1.0,0.0]}
        ],
        "faces":[
            {"id":100003,"vertices":[900,1001,2003]},
            {"id":700009,"vertices":[900,4007,8011]}
        ],
        "next_component_id":700010
    }))
    .unwrap();
    for result in [bow_tie.validate(), bow_tie.validate_renderable()] {
        assert_eq!(
            result.unwrap_err().to_string(),
            "invalid mesh: non-manifold vertex 900"
        );
    }
    let mut multiple = serde_json::to_value(&bow_tie).unwrap();
    let mut second = multiple.clone();
    for vertex in second["vertices"].as_array_mut().unwrap() {
        vertex["id"] = json!(vertex["id"].as_u64().unwrap() + 1_000_000);
        vertex["position"][0] = json!(vertex["position"][0].as_f64().unwrap() + 10.0);
    }
    for face in second["faces"].as_array_mut().unwrap() {
        face["id"] = json!(face["id"].as_u64().unwrap() + 1_000_000);
        for id in face["vertices"].as_array_mut().unwrap() {
            *id = json!(id.as_u64().unwrap() + 1_000_000);
        }
    }
    multiple["vertices"]
        .as_array_mut()
        .unwrap()
        .extend(second["vertices"].as_array().unwrap().clone());
    multiple["faces"]
        .as_array_mut()
        .unwrap()
        .extend(second["faces"].as_array().unwrap().clone());
    multiple["vertices"].as_array_mut().unwrap().reverse();
    multiple["faces"].as_array_mut().unwrap().reverse();
    multiple["next_component_id"] = json!(1_700_010);
    let multiple: Mesh = serde_json::from_value(multiple).unwrap();
    // Each validation pass uses freshly seeded hash tables. Even with two
    // invalid fans in reversed storage, the lowest vertex diagnostic wins.
    for _ in 0..16 {
        assert_eq!(
            multiple.validate_renderable().unwrap_err().to_string(),
            "invalid mesh: non-manifold vertex 900"
        );
    }

    // Duplicate directed edges are diagnosed during half-edge construction;
    // source face order, rather than hash iteration, controls the message.
    let duplicate_directed: Mesh = serde_json::from_value(json!({
        "name":"Directed edge duplicate",
        "vertices":[
            {"id":101,"position":[0.0,0.0,0.0]},
            {"id":238,"position":[1.0,0.0,0.0]},
            {"id":375,"position":[0.0,1.0,0.0]},
            {"id":512,"position":[1.0,1.0,0.0]}
        ],
        "faces":[
            {"id":10001,"vertices":[101,238,375]},
            {"id":10002,"vertices":[101,238,512]}
        ],
        "next_component_id":10003
    }))
    .unwrap();
    for result in [
        duplicate_directed.validate(),
        duplicate_directed.validate_renderable(),
    ] {
        assert_eq!(
            result.unwrap_err().to_string(),
            "invalid mesh: non-manifold or inconsistently oriented edge 101 -> 238"
        );
    }
}

#[test]
fn hashed_allocator_check_handles_near_u64_max_ids_without_dense_allocation() {
    let mut value = serde_json::to_value(quad()).unwrap();
    let old_id = value["faces"][0]["id"].as_u64().unwrap();
    assert_eq!(old_id, 10001);
    value["faces"][0]["id"] = json!(u64::MAX - 1);
    value["next_component_id"] = json!(u64::MAX);
    let mesh: Mesh = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(mesh.validate().unwrap().boundary_edges, 4);
    assert_eq!(mesh.validate_renderable().unwrap().triangles, 2);
    value["next_component_id"] = json!(u64::MAX - 1);
    let invalid: Mesh = serde_json::from_value(value).unwrap();
    rejects_both(
        &invalid,
        "invalid_mesh",
        "invalid mesh: component allocator would reuse an ID",
    );
}
