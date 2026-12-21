//! Independent affine coverage and explicit numerical-refusal boundaries.

use ezee_core::{
    general_boolean_fragment_ledger, GeneralBooleanEventLimits, GeneralBooleanFragmentLimits,
    GeneralBooleanFragmentVertexKind, GeneralBooleanLimits, GeneralBooleanOperand, Mesh,
};
use glam::DVec3;
use serde_json::json;

fn tetrahedron(offset: f32) -> Mesh {
    let points = [
        [offset, offset, offset],
        [offset + 2.0, offset, offset],
        [offset, offset + 2.0, offset],
        [offset, offset, offset + 2.0],
    ];
    let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
    serde_json::from_value(json!({
        "name":"affine-fragment-oracle",
        "vertices":points.iter().enumerate().map(|(i,p)|json!({"id":i+1,"position":p})).collect::<Vec<_>>(),
        "faces":faces.iter().enumerate().map(|(i,c)|json!({"id":i+5,"vertices":c,"material_slot":i})).collect::<Vec<_>>(),
        "uv0":{},"corner_normals":{},"next_component_id":9
    })).unwrap()
}

fn transformed(offset: f32, scale: f32, translation: f32, oblique: bool) -> Mesh {
    let mut mesh = tetrahedron(offset);
    for vertex in &mut mesh.vertices {
        let [x, y, z] = vertex.position;
        let points = if oblique {
            [x + y, y + z, z]
        } else {
            [x, y, z]
        };
        vertex.position = points.map(|value| value * scale + translation);
    }
    mesh
}

fn area(points: [[f64; 3]; 3]) -> f64 {
    let [a, b, c] = points.map(DVec3::from_array);
    (b - a).cross(c - a).length() * 0.5
}

#[test]
fn dyadic_scales_translations_and_oblique_frames_preserve_analytic_source_coverage() {
    for scale in [0.125, 1.0, 16.0, 128.0] {
        for translation in [0.0, 256.0, -256.0] {
            for oblique in [false, true] {
                let left = transformed(0.0, scale, translation, oblique);
                let right = transformed(0.25, scale, translation, oblique);
                let before = serde_json::to_vec(&(&left, &right)).unwrap();
                let result = general_boolean_fragment_ledger(
                    &left,
                    &right,
                    GeneralBooleanLimits::default(),
                    GeneralBooleanEventLimits::default(),
                    GeneralBooleanFragmentLimits::default(),
                )
                .unwrap_or_else(|error| {
                    panic!("scale={scale} translation={translation} oblique={oblique}: {error}")
                });
                assert_eq!(result.triangles.len(), 8);
                assert_eq!(result.fragment_count, 20);
                for record in &result.triangles {
                    let source = if record.operand == GeneralBooleanOperand::Left {
                        &left
                    } else {
                        &right
                    };
                    let face = source.face(record.source_face_id).unwrap();
                    let source_points = std::array::from_fn(|i| {
                        source
                            .vertex(face.vertices[i])
                            .unwrap()
                            .position
                            .map(f64::from)
                    });
                    let source_area = area(source_points);
                    let emitted_area = record
                        .fragments
                        .iter()
                        .map(|fragment| {
                            area(fragment.vertices.map(|i| record.vertices[i as usize].point))
                        })
                        .sum::<f64>();
                    assert!((emitted_area - source_area).abs() <= source_area * 1.0e-10);
                    assert!(record.frame.max_combined_event_error <= result.tolerance * 0.125);
                    assert_eq!(record.material_slot, face.material_slot);
                    assert!(record.vertices.iter().all(|v| v.uv0.is_none()));
                    if record.operand == GeneralBooleanOperand::Left && record.source_face_id.0 == 8
                    {
                        let inner = record
                            .fragments
                            .iter()
                            .find(|fragment| {
                                fragment.vertices.iter().all(|i| {
                                    matches!(
                                        record.vertices[*i as usize].kind,
                                        GeneralBooleanFragmentVertexKind::Event(_)
                                    )
                                })
                            })
                            .unwrap();
                        let inner_area =
                            area(inner.vertices.map(|i| record.vertices[i as usize].point));
                        // Affine maps multiply every area in this plane by the
                        // same factor. The analytic cut's area ratio is 25/64.
                        assert!((inner_area / source_area - 25.0 / 64.0).abs() < 1.0e-10);
                    }
                }
                assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
            }
        }
    }
}

#[test]
fn finite_extreme_scales_retain_raw_coverage_while_collapsed_or_unresolved_sources_reject() {
    for (scale, translation) in [
        (1.0e-20, 0.0),
        (1.0e20, 0.0),
        (f32::MAX * 0.25, 0.0),
        (1.0, 1.0e20),
    ] {
        let left = transformed(0.0, scale, translation, false);
        let right = transformed(0.25, scale, translation, false);
        assert!(left
            .vertices
            .iter()
            .chain(&right.vertices)
            .all(|v| v.position.iter().all(|p| p.is_finite())));
        let before = serde_json::to_vec(&(&left, &right)).unwrap();
        let result = general_boolean_fragment_ledger(
            &left,
            &right,
            GeneralBooleanLimits::default(),
            GeneralBooleanEventLimits::default(),
            GeneralBooleanFragmentLimits::default(),
        );
        if scale < 1.0 || translation > 0.0 {
            // The tiny fixture is far below tau's absolute floor. At 1e20
            // translation, all side-two source corners round to one f32 point.
            assert!(result.is_err(), "scale={scale} translation={translation}");
        } else {
            // Large finite f32 coordinates need not fail: predicate/source
            // arithmetic uses f64. Independently check the accepted raw areas
            // instead of assuming the f32 cross-product range is the limit.
            let ledger = result.unwrap_or_else(|error| {
                panic!("large finite scale={scale} should retain represented geometry: {error}")
            });
            assert!(ledger.complete, "scale={scale} translation={translation}");
            assert_eq!(ledger.triangles.len(), 8);
            assert_eq!(ledger.fragment_count, 20);
            assert!(ledger
                .triangles
                .iter()
                .flat_map(|record| &record.vertices)
                .all(|vertex| {
                    vertex.point.iter().all(|value| value.is_finite())
                        && vertex.barycentric.iter().all(|value| value.is_finite())
                }));
            assert!(ledger.geometry_bytes > 0);
            for record in &ledger.triangles {
                let source = if record.operand == GeneralBooleanOperand::Left {
                    &left
                } else {
                    &right
                };
                let face = source.face(record.source_face_id).unwrap();
                let expected_area = area(std::array::from_fn(|i| {
                    source
                        .vertex(face.vertices[i])
                        .unwrap()
                        .position
                        .map(f64::from)
                }));
                let actual_area = record
                    .fragments
                    .iter()
                    .map(|fragment| {
                        area(fragment.vertices.map(|i| record.vertices[i as usize].point))
                    })
                    .sum::<f64>();
                assert!(expected_area.is_finite() && actual_area.is_finite());
                assert!((actual_area - expected_area).abs() <= expected_area * 1.0e-10);
                assert!(record.frame.max_combined_event_error <= ledger.tolerance * 0.125);
            }
        }
        assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
    }
}
