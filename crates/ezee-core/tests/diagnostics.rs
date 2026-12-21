use ezee_core::{ComponentId, Mesh};

fn codes(mesh: &Mesh) -> Vec<String> {
    mesh.diagnostics()
        .issues
        .into_iter()
        .map(|issue| issue.code)
        .collect()
}

#[test]
fn closed_cube_is_editable_without_findings() {
    let mesh = Mesh::cube("Cube", 2.0).unwrap();
    let report = mesh.diagnostics();
    assert!(report.valid_editable);
    assert!(report.valid_renderable);
    assert_eq!(report.stats.boundary_edges, 0);
    assert!(report.issues.is_empty(), "{report:?}");
}

#[test]
fn boundary_and_isolated_vertices_are_located_as_warnings() {
    let mut mesh = Mesh::cube("Open", 2.0).unwrap();
    mesh.faces.truncate(1);
    let report = mesh.diagnostics();
    assert!(report.valid_editable);
    assert!(report.valid_renderable);
    assert_eq!(report.stats.boundary_edges, 4);
    assert!(report.issues.iter().any(|issue| {
        issue.code == "boundary_edge"
            && issue.edges.len() == 1
            && issue.face_ids == vec![ComponentId(9)]
    }));
    assert!(report.issues.iter().any(|issue| {
        issue.code == "isolated_vertex" && issue.vertex_ids == vec![ComponentId(5)]
    }));
    assert_eq!(report.error_count(), 0);
}

#[test]
fn warped_face_is_renderable_but_explains_editable_tool_limit() {
    let mut mesh = Mesh::cube("Warped", 2.0).unwrap();
    mesh.vertices
        .iter_mut()
        .find(|vertex| vertex.id == ComponentId(6))
        .unwrap()
        .position[2] += 0.4;
    let report = mesh.diagnostics();
    assert!(!report.valid_editable);
    assert!(report.valid_renderable);
    let issue = report
        .issues
        .iter()
        .find(|issue| issue.code == "non_planar_face")
        .unwrap();
    assert_eq!(issue.face_ids, vec![ComponentId(10)]);
    assert!(issue.suggestion.contains("Flatten"));
}

#[test]
fn duplicate_face_reports_winding_and_affected_ids() {
    let mut mesh = Mesh::cube("Broken", 2.0).unwrap();
    let mut duplicate = mesh.faces[0].clone();
    duplicate.id = ComponentId(15);
    mesh.faces.push(duplicate);
    let report = mesh.diagnostics();
    assert!(!report.valid_editable);
    assert!(!report.valid_renderable);
    let issue = report
        .issues
        .iter()
        .find(|issue| issue.code == "non_manifold_edge")
        .unwrap();
    assert_eq!(issue.edges.len(), 1);
    assert_eq!(issue.face_ids.len(), 3);
    assert!(codes(&mesh).contains(&"allocator_reuse".to_string()));
}

fn fixture(name: &str) -> Mesh {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/mesh-fixtures")
        .join(format!("{name}.json"));
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn fixture_reports_locate_degeneracy_nonmanifold_edges_and_disconnected_vertex_fans() {
    for (name, code, editable) in [
        ("triangle", "boundary_edge", true),
        ("ngon", "boundary_edge", true),
        ("pole", "boundary_edge", true),
        ("open-box", "boundary_edge", true),
        ("degenerate-face", "degenerate_face", false),
        ("non-manifold-edge", "non_manifold_edge", false),
        ("bow-tie-vertex", "non_manifold_vertex", false),
    ] {
        let mesh = fixture(name);
        let before = serde_json::to_value(&mesh).unwrap();
        let report = mesh.diagnostics();
        assert_eq!(report.valid_editable, editable, "{name}: {report:?}");
        assert!(
            report.issues.iter().any(|issue| issue.code == code),
            "{name}: {report:?}"
        );
        assert_eq!(before, serde_json::to_value(&mesh).unwrap());
        assert_eq!(
            serde_json::to_value(mesh.diagnostics()).unwrap(),
            serde_json::to_value(report).unwrap()
        );
    }
    let report = fixture("non-manifold-edge").diagnostics();
    let issue = report
        .issues
        .iter()
        .find(|issue| issue.code == "non_manifold_edge")
        .unwrap();
    assert_eq!(issue.vertex_ids, vec![ComponentId(1), ComponentId(2)]);
    let report = fixture("bow-tie-vertex").diagnostics();
    let issue = report
        .issues
        .iter()
        .find(|issue| issue.code == "non_manifold_vertex")
        .unwrap();
    assert_eq!(issue.vertex_ids, vec![ComponentId(1)]);
}

#[test]
fn collects_multiple_independent_attribute_and_reference_failures() {
    let mut mesh = fixture("open-box");
    mesh.uv0.insert(ComponentId(999), vec![]);
    mesh.corner_normals
        .insert(mesh.faces[0].id, vec![[0.; 3]; 4]);
    mesh.faces[1].vertices[0] = ComponentId(777);
    let report = mesh.diagnostics();
    assert!(!report.valid_renderable);
    for code in ["stale_uv_face", "invalid_corner_normals", "missing_vertex"] {
        assert!(
            report.issues.iter().any(|issue| issue.code == code),
            "{report:?}"
        );
    }
}

#[test]
fn object_queries_match_evaluated_targets_and_keep_revision_selection_and_journal() {
    use ezee_core::{Command, DiagnosticsTarget, ObjectId, Scene};
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Cube".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::AddSubdivision {
            object_id: ObjectId(1),
            name: "Subdivision".into(),
            levels: 1,
            render_levels: 2,
        })
        .unwrap();
    let before = scene.summary().unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    for (target, faces) in [
        (DiagnosticsTarget::Source, 6),
        (DiagnosticsTarget::Viewport, 24),
        (DiagnosticsTarget::Render, 96),
    ] {
        let report = scene.mesh_diagnostics(ObjectId(1), target, None).unwrap();
        assert_eq!(report.diagnostics.stats.faces, faces);
        assert!(report.diagnostics.valid_renderable);
    }
    assert_eq!(scene.summary().unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
    assert!(scene
        .mesh_diagnostics(ObjectId(1), DiagnosticsTarget::Source, Some(3.))
        .is_err());
    assert!(scene
        .mesh_diagnostics(ObjectId(1), DiagnosticsTarget::Render, Some(f32::NAN))
        .is_err());
}

#[test]
fn raw_and_object_rpc_contracts_reject_ambiguous_inputs_without_mutation() {
    use ezee_core::{protocol, Command, Scene};
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Cube".into(),
            size: 2.,
        })
        .unwrap();
    let before = scene.summary().unwrap();
    for params in [
        serde_json::json!({}),
        serde_json::json!({"object_id":1,"mesh":fixture("triangle")}),
        serde_json::json!({"mesh":fixture("triangle"),"target":"render"}),
        serde_json::json!({"object_id":1,"unknown":true}),
    ] {
        let response = protocol::handle_line(&mut scene, &serde_json::json!({"jsonrpc":"2.0","id":1,"method":"mesh.diagnostics","params":params}).to_string());
        assert!(response.error.is_some());
        assert_eq!(scene.summary().unwrap(), before);
    }
    let response = protocol::handle_line(&mut scene, &serde_json::json!({"jsonrpc":"2.0","id":1,"method":"mesh.diagnostics","params":{"mesh":fixture("degenerate-face")}}).to_string());
    assert!(response.error.is_none());
    assert_eq!(
        response.result.unwrap()["diagnostics"]["valid_renderable"],
        false
    );
    assert_eq!(scene.summary().unwrap(), before);
}
