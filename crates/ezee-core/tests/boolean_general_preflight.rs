use ezee_core::{
    boolean_union_disjoint, general_boolean_ledger, general_boolean_source_audit, ComponentId,
    EzeeError, GeneralBooleanLedger, GeneralBooleanLimits, GeneralBooleanOperand,
    GeneralBooleanPairClass, GeneralBooleanSelfIntersectionAudit, GeneralBooleanSourceAuditLimits,
    GeneralBooleanSourceAuditPolicy, Mesh,
};

fn cube(name: &str) -> Mesh {
    Mesh::cube(name, 2.0).unwrap()
}

fn translated(mut mesh: Mesh, offset: [f32; 3]) -> Mesh {
    for vertex in &mut mesh.vertices {
        for (coordinate, delta) in vertex.position.iter_mut().zip(offset) {
            *coordinate += delta;
        }
    }
    mesh
}

fn ledger(left: &Mesh, right: &Mesh) -> GeneralBooleanLedger {
    general_boolean_ledger(left, right, GeneralBooleanLimits::default()).unwrap()
}

fn audit(mesh: &Mesh) -> GeneralBooleanSelfIntersectionAudit {
    general_boolean_source_audit(
        mesh,
        GeneralBooleanOperand::Left,
        GeneralBooleanSourceAuditLimits::default(),
        GeneralBooleanSourceAuditPolicy::ReportFindings,
    )
    .unwrap()
}

fn overlapping_disconnected_shells() -> Mesh {
    let left = cube("left");
    let right = translated(cube("right"), [4.0, 0.0, 0.0]);
    let mut combined = boolean_union_disjoint(&left, &right).unwrap();
    for vertex in &mut combined.vertices {
        if vertex.position[0] > 1.0 {
            vertex.position[0] -= 3.5;
        }
    }
    combined.validate().unwrap();
    combined
}

fn rotated_overlap() -> (Mesh, Mesh) {
    let left = cube("left");
    let mut right = cube("right");
    let (sine, cosine) = 0.5_f32.sin_cos();
    for vertex in &mut right.vertices {
        let [x, y, z] = vertex.position;
        vertex.position = [
            x * cosine - y * sine + 0.75,
            x * sine + y * cosine + 0.25,
            z + 0.25,
        ];
    }
    right.validate().unwrap();
    (left, right)
}

#[test]
fn source_fans_keep_corner_uv_material_provenance_without_mutation() {
    let mut left = cube("left");
    left.project_uv0_box(1.0).unwrap();
    left.weighted_normals().unwrap();
    for face in &mut left.faces {
        face.material_slot = Some(3);
    }
    let right = translated(cube("right"), [4.0, 0.0, 0.0]);
    let before_left = serde_json::to_vec(&left).unwrap();
    let before_right = serde_json::to_vec(&right).unwrap();
    let result = ledger(&left, &right);
    assert_eq!(result.left.triangles.len(), 12);
    assert_eq!(result.right.triangles.len(), 12);
    assert!(result.candidates.is_empty());
    assert!(result.pairs.is_empty());
    assert_eq!(result.event_count, 0);
    assert_eq!(result.aabb_tests, 0);
    assert!(!result.left.self_intersections_checked);
    assert!(!result.right.self_intersections_checked);
    assert!((result.left.signed_volume - 8.0).abs() < 1.0e-12);
    assert!((result.right.signed_volume - 8.0).abs() < 1.0e-12);
    for triangle in &result.left.triangles {
        let source = left.face(triangle.source_face_id).unwrap();
        let index = triangle.triangle_index as usize + 1;
        assert_eq!(triangle.operand, GeneralBooleanOperand::Left);
        assert_eq!(
            triangle.corner_ids,
            [
                source.vertices[0],
                source.vertices[index],
                source.vertices[index + 1]
            ]
        );
        assert_eq!(
            triangle.uv0,
            Some([
                left.uv0[&source.id][0],
                left.uv0[&source.id][index],
                left.uv0[&source.id][index + 1]
            ])
        );
        assert_eq!(triangle.material_slot, Some(3));
        for (id, point) in triangle.corner_ids.iter().zip(triangle.positions) {
            assert_eq!(point, left.vertex(*id).unwrap().position.map(f64::from));
        }
    }
    let restored: GeneralBooleanLedger =
        serde_json::from_slice(&serde_json::to_vec(&result).unwrap()).unwrap();
    assert_eq!(restored.left.triangles, result.left.triangles);
    assert_eq!(restored.right.triangles, result.right.triangles);
    assert_eq!(restored.pairs, result.pairs);
    assert!((restored.tolerance - result.tolerance).abs() <= result.tolerance * f64::EPSILON);
    assert_eq!(serde_json::to_vec(&left).unwrap(), before_left);
    assert_eq!(serde_json::to_vec(&right).unwrap(), before_right);
}

#[test]
fn record_reordering_and_sparse_high_ids_do_not_change_extraction_or_pair_order() {
    let (left, right) = rotated_overlap();
    let mut sparse = serde_json::to_value(&left).unwrap();
    let mapping = |value: &mut serde_json::Value| {
        *value = (u64::MAX - 1000 + value.as_u64().unwrap() * 17).into();
    };
    for vertex in sparse["vertices"].as_array_mut().unwrap() {
        mapping(&mut vertex["id"]);
    }
    for face in sparse["faces"].as_array_mut().unwrap() {
        mapping(&mut face["id"]);
        for id in face["vertices"].as_array_mut().unwrap() {
            mapping(id);
        }
    }
    sparse["next_component_id"] = u64::MAX.into();
    let sparse: Mesh = serde_json::from_value(sparse).unwrap();
    let first = ledger(&sparse, &right);
    let mut reordered = sparse.clone();
    reordered.vertices.reverse();
    reordered.faces.reverse();
    let second = ledger(&reordered, &right);
    assert_eq!(first, second);
    assert_eq!(
        serde_json::to_vec(&first).unwrap(),
        serde_json::to_vec(&second).unwrap()
    );
    assert!(first
        .left
        .triangles
        .iter()
        .all(|triangle| triangle.source_face_id.0 > u64::MAX - 1000));
    assert!(first.candidates.windows(2).all(|pair| (
        pair[0].left_triangle,
        pair[0].right_triangle
    ) < (
        pair[1].left_triangle,
        pair[1].right_triangle
    )));
    assert!(first.left.triangles.windows(2).all(|pair| (
        pair[0].source_face_id,
        pair[0].triangle_index
    ) < (
        pair[1].source_face_id,
        pair[1].triangle_index
    )));
}

#[test]
fn rotated_transverse_pairs_and_aabb_false_positives_remain_explicit() {
    let (left, right) = rotated_overlap();
    let result = ledger(&left, &right);
    assert!(!result.candidates.is_empty());
    assert_eq!(result.candidates.len(), result.pairs.len());
    assert!(result
        .pairs
        .iter()
        .any(|pair| pair.class == GeneralBooleanPairClass::Transverse));
    assert!(result
        .pairs
        .iter()
        .any(|pair| pair.class == GeneralBooleanPairClass::Disjoint));
    assert_eq!(
        result.event_count,
        result
            .pairs
            .iter()
            .filter(|pair| pair.class != GeneralBooleanPairClass::Disjoint)
            .count()
    );
    assert_eq!(result, ledger(&left, &right));
}

#[test]
fn exact_coplanar_overlap_and_tangent_contact_are_unsupported_ledger_classes() {
    let left = cube("left");
    let identical = ledger(&left, &left);
    assert!(identical
        .pairs
        .iter()
        .any(|pair| pair.class == GeneralBooleanPairClass::CoplanarOverlap));
    assert!(identical
        .pairs
        .iter()
        .any(|pair| pair.class == GeneralBooleanPairClass::Tangent));
    assert!(!identical
        .pairs
        .iter()
        .any(|pair| pair.class == GeneralBooleanPairClass::Transverse));
    let touching = translated(cube("touching"), [2.0, 0.0, 0.0]);
    let contact = ledger(&left, &touching);
    assert!(contact.event_count > 0);
    assert!(contact
        .pairs
        .iter()
        .all(|pair| pair.class != GeneralBooleanPairClass::Transverse));
}

#[test]
fn near_contact_constructions_remain_ambiguous_instead_of_becoming_disjoint() {
    let mut left = cube("left");
    let mut right = cube("near");
    for vertex in &mut left.vertices {
        vertex.position[0] += 1.0;
    }
    for vertex in &mut right.vertices {
        vertex.position[0] = if vertex.position[0] < 0.0 {
            -2.0
        } else {
            1.0e-10
        };
        vertex.position[1] += 0.25;
        vertex.position[2] += 0.25;
    }
    let result = ledger(&left, &right);
    assert!(result
        .pairs
        .iter()
        .any(|pair| pair.class == GeneralBooleanPairClass::Ambiguous));
}

#[test]
fn malformed_nonplanar_degenerate_open_and_reversed_sources_reject_atomically() {
    let valid = cube("valid");
    let right = translated(cube("right"), [4.0, 0.0, 0.0]);
    let mut bad_sources = Vec::new();
    let mut nonfinite = valid.clone();
    nonfinite.vertices[0].position[0] = f32::NAN;
    bad_sources.push(nonfinite);
    let mut nonplanar = valid.clone();
    nonplanar.vertices[0].position[2] -= 0.25;
    bad_sources.push(nonplanar);
    let mut degenerate = valid.clone();
    degenerate.vertices[1].position = degenerate.vertices[0].position;
    bad_sources.push(degenerate);
    let mut missing = valid.clone();
    missing.faces[0].vertices[0] = ComponentId(999);
    bad_sources.push(missing);
    let mut duplicate = valid.clone();
    duplicate.vertices[1].id = duplicate.vertices[0].id;
    bad_sources.push(duplicate);
    let mut reversed = valid.clone();
    for face in &mut reversed.faces {
        face.vertices.reverse();
    }
    bad_sources.push(reversed);
    bad_sources.push(Mesh::plane("open", 2.0, 2.0, 1, 1).unwrap());
    for bad in bad_sources {
        let before = serde_json::to_vec(&bad).unwrap();
        assert!(general_boolean_ledger(&bad, &right, GeneralBooleanLimits::default()).is_err());
        assert_eq!(serde_json::to_vec(&bad).unwrap(), before);
    }
}

#[test]
fn triangle_aabb_candidate_and_event_caps_fail_before_partial_results_escape() {
    let left = cube("left");
    let right = cube("right");
    let before_left = serde_json::to_vec(&left).unwrap();
    let before_right = serde_json::to_vec(&right).unwrap();
    for (limits, finding) in [
        (
            GeneralBooleanLimits {
                max_triangles_per_operand: 11,
                ..GeneralBooleanLimits::default()
            },
            "triangle limit",
        ),
        (
            GeneralBooleanLimits {
                max_aabb_tests: 1,
                ..GeneralBooleanLimits::default()
            },
            "AABB-test limit",
        ),
        (
            GeneralBooleanLimits {
                max_candidate_pairs: 1,
                ..GeneralBooleanLimits::default()
            },
            "candidate-pair limit",
        ),
        (
            GeneralBooleanLimits {
                max_ledger_events: 1,
                ..GeneralBooleanLimits::default()
            },
            "ledger event limit",
        ),
        (
            GeneralBooleanLimits {
                max_aabb_tests: 0,
                ..GeneralBooleanLimits::default()
            },
            "work limits",
        ),
        (
            GeneralBooleanLimits {
                max_triangles_per_operand: usize::MAX,
                ..GeneralBooleanLimits::default()
            },
            "work limits",
        ),
    ] {
        let error = general_boolean_ledger(&left, &right, limits).unwrap_err();
        assert!(matches!(error, EzeeError::InvalidArgument(_)));
        assert!(error.to_string().contains(finding), "{error}");
        assert_eq!(serde_json::to_vec(&left).unwrap(), before_left);
        assert_eq!(serde_json::to_vec(&right).unwrap(), before_right);
    }
    let full = ledger(&left, &right);
    let exact = GeneralBooleanLimits {
        max_triangles_per_operand: 12,
        max_aabb_tests: full.aabb_tests,
        max_candidate_pairs: full.candidates.len(),
        max_ledger_events: full.event_count,
    };
    assert_eq!(general_boolean_ledger(&left, &right, exact).unwrap(), full);
}

#[test]
fn malformed_record_counts_cannot_bypass_the_bounded_source_prepass() {
    let valid = cube("source");
    let right = translated(cube("right"), [4.0, 0.0, 0.0]);
    let limits = GeneralBooleanLimits {
        max_triangles_per_operand: 12,
        ..GeneralBooleanLimits::default()
    };
    let mut excess_faces = valid.clone();
    excess_faces.faces = vec![valid.faces[0].clone(); 13];
    for face in &mut excess_faces.faces {
        face.vertices.clear();
    }
    let mut excess_vertices = excess_faces.clone();
    excess_vertices.vertices = vec![valid.vertices[0].clone(); 37];
    let mut excess_uvs = valid.clone();
    let mut excess_normals = valid.clone();
    for index in 0..7 {
        excess_uvs.uv0.insert(ComponentId(index), Vec::new());
        excess_normals
            .corner_normals
            .insert(ComponentId(index), Vec::new());
    }
    for (source, finding) in [
        (excess_faces, "face-record limit"),
        (excess_vertices, "vertex limit"),
        (excess_uvs, "attribute-record limit"),
        (excess_normals, "attribute-record limit"),
    ] {
        let before = serde_json::to_vec(&source).unwrap();
        let error = general_boolean_ledger(&source, &right, limits).unwrap_err();
        assert!(matches!(error, EzeeError::InvalidArgument(_)));
        assert!(error.to_string().contains(finding), "{error}");
        assert_eq!(serde_json::to_vec(&source).unwrap(), before);
    }
    for corner_count in 0..3 {
        let mut too_few_corners = valid.clone();
        too_few_corners.faces[0].vertices.truncate(corner_count);
        let error = general_boolean_ledger(&too_few_corners, &right, limits).unwrap_err();
        assert!(error.to_string().contains("at least three corners"));
    }
}

#[test]
fn bounded_source_audit_distinguishes_prescribed_contacts_from_distant_crossings() {
    let clean = audit(&cube("clean"));
    assert!(clean.complete);
    assert!(clean.no_self_intersections_found);
    assert!(!clean.shell_containment_checked);
    assert_eq!(clean.triangle_count, 12);
    assert_eq!(clean.pair_tests, 66);
    assert!(clean.aabb_candidates > clean.prescribed_contacts);
    assert!(clean.findings.is_empty());
    let repeat = audit(&cube("clean"));
    assert_eq!(clean, repeat);

    let overlap = overlapping_disconnected_shells();
    let report = audit(&overlap);
    assert!(report.complete);
    assert!(!report.no_self_intersections_found);
    assert!(!report.findings.is_empty());
    assert!(report.findings.iter().any(|finding| {
        matches!(
            finding.class,
            GeneralBooleanPairClass::Transverse | GeneralBooleanPairClass::CoplanarOverlap
        )
    }));
    let exact_limit = GeneralBooleanSourceAuditLimits {
        max_findings: report.findings.len(),
        ..GeneralBooleanSourceAuditLimits::default()
    };
    let exact = general_boolean_source_audit(
        &overlap,
        GeneralBooleanOperand::Left,
        exact_limit,
        GeneralBooleanSourceAuditPolicy::ReportFindings,
    )
    .unwrap();
    assert_eq!(exact, report);
    let below_limit = GeneralBooleanSourceAuditLimits {
        max_findings: report.findings.len().saturating_sub(1).max(1),
        ..GeneralBooleanSourceAuditLimits::default()
    };
    let cap_error = general_boolean_source_audit(
        &overlap,
        GeneralBooleanOperand::Left,
        below_limit,
        GeneralBooleanSourceAuditPolicy::ReportFindings,
    )
    .unwrap_err();
    assert!(cap_error.to_string().contains("finding limit"));
    let error = general_boolean_source_audit(
        &overlap,
        GeneralBooleanOperand::Left,
        GeneralBooleanSourceAuditLimits::default(),
        GeneralBooleanSourceAuditPolicy::RejectFindings,
    )
    .unwrap_err();
    assert!(error.to_string().contains("self-intersection audit"));
}

#[test]
fn source_audit_is_order_independent_and_has_separate_pair_and_finding_caps() {
    let source = overlapping_disconnected_shells();
    let mut reordered = source.clone();
    reordered.vertices.reverse();
    reordered.faces.reverse();
    let first = audit(&source);
    let second = audit(&reordered);
    assert_eq!(first, second);
    assert_eq!(
        first.triangle_records_digest,
        second.triangle_records_digest
    );
    let pair_limited = GeneralBooleanSourceAuditLimits {
        max_pair_tests: 10,
        ..GeneralBooleanSourceAuditLimits::default()
    };
    let pair_error = general_boolean_source_audit(
        &source,
        GeneralBooleanOperand::Left,
        pair_limited,
        GeneralBooleanSourceAuditPolicy::ReportFindings,
    )
    .unwrap_err();
    assert!(pair_error.to_string().contains("pair-test limit"));
    let candidate_limited = GeneralBooleanSourceAuditLimits {
        max_candidate_pairs: 1,
        ..GeneralBooleanSourceAuditLimits::default()
    };
    let candidate_error = general_boolean_source_audit(
        &source,
        GeneralBooleanOperand::Left,
        candidate_limited,
        GeneralBooleanSourceAuditPolicy::ReportFindings,
    )
    .unwrap_err();
    assert!(candidate_error.to_string().contains("candidate limit"));
    let finding_limited = GeneralBooleanSourceAuditLimits {
        max_findings: 1,
        ..GeneralBooleanSourceAuditLimits::default()
    };
    let limited_error = general_boolean_source_audit(
        &source,
        GeneralBooleanOperand::Left,
        finding_limited,
        GeneralBooleanSourceAuditPolicy::ReportFindings,
    )
    .unwrap_err();
    assert!(limited_error.to_string().contains("finding limit"));
}

#[test]
fn adjacent_triangles_cannot_hide_positive_area_overlap_behind_shared_ids() {
    let mut folded = cube("folded-triangulated-cube");
    let faces = folded.faces.iter().map(|face| face.id).collect::<Vec<_>>();
    folded.triangulate_faces(&faces).unwrap();
    folded
        .vertices
        .iter_mut()
        .find(|vertex| vertex.id == ComponentId(5))
        .unwrap()
        .position = [2.0, -1.0, 0.0];
    // Local triangle geometry and topological edge/fan checks accept this
    // closed surface. It folds two adjacent front-side triangles onto the same
    // side of their shared diagonal and therefore is not a valid solid.
    folded.validate().unwrap();
    let a = folded.vertex(ComponentId(1)).unwrap().position;
    let b = folded.vertex(ComponentId(6)).unwrap().position;
    let c = folded.vertex(ComponentId(2)).unwrap().position;
    let d = folded.vertex(ComponentId(5)).unwrap().position;
    let side =
        |point: [f32; 3]| (b[0] - a[0]) * (point[2] - a[2]) - (b[2] - a[2]) * (point[0] - a[0]);
    assert_eq!(a[1], b[1]);
    assert_eq!(a[1], c[1]);
    assert_eq!(a[1], d[1]);
    assert!(side(c) < 0.0 && side(d) < 0.0);
    let before = serde_json::to_vec(&folded).unwrap();
    let report = audit(&folded);
    assert!(!report.no_self_intersections_found);
    assert!(report.findings.iter().any(|finding| {
        finding.class == GeneralBooleanPairClass::CoplanarOverlap
            && finding.shared_corner_ids == vec![ComponentId(1), ComponentId(6)]
    }));
    let error = general_boolean_source_audit(
        &folded,
        GeneralBooleanOperand::Left,
        GeneralBooleanSourceAuditLimits::default(),
        GeneralBooleanSourceAuditPolicy::RejectFindings,
    )
    .unwrap_err();
    assert!(error.to_string().contains("self-intersection audit"));
    assert_eq!(serde_json::to_vec(&folded).unwrap(), before);
}
