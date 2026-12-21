use ezee_core::{Command, ComponentId, FaceUv, Mesh, ObjectId, Scene};
use glam::{DVec2, DVec3};
use serde_json::json;
use std::collections::BTreeMap;

fn mesh_from_parts(
    points: Vec<[f32; 3]>,
    polygons: Vec<Vec<usize>>,
    values: Vec<Vec<[f32; 2]>>,
) -> Mesh {
    let n = points.len();
    let faces: Vec<_> = polygons
        .iter()
        .enumerate()
        .map(|(i, corners)| {
            json!({
                "id":n+i+1,"vertices":corners.iter().map(|v| v+1).collect::<Vec<_>>()
            })
        })
        .collect();
    let uv: BTreeMap<_, _> = values
        .into_iter()
        .enumerate()
        .map(|(i, v)| ((n + i + 1).to_string(), v))
        .collect();
    let mesh: Mesh = serde_json::from_value(json!({
        "name":"Conformal fixture", "vertices":points.into_iter().enumerate().map(|(i,p)| json!({"id":i+1,"position":p})).collect::<Vec<_>>(),
        "faces":faces,"uv0":uv,"next_component_id":n+polygons.len()+1
    })).unwrap();
    mesh.validate().unwrap();
    mesh
}

// A wrapped polygonal cylinder with a genuine source-vertex seam. The two
// corners at angle 0 have the same geometric vertex ID and different UVs.
fn cylinder(segments: usize, rows: usize, cut: bool) -> Mesh {
    let points = (0..=rows)
        .flat_map(|row| {
            (0..segments).map(move |i| {
                let angle = std::f64::consts::TAU * i as f64 / segments as f64;
                [
                    angle.cos() as f32,
                    angle.sin() as f32,
                    row as f32 / rows as f32 * 2.0,
                ]
            })
        })
        .collect();
    let mut polygons = Vec::new();
    let mut uv = Vec::new();
    for row in 0..rows {
        for i in 0..segments {
            let next = (i + 1) % segments;
            polygons.push(vec![
                row * segments + i,
                row * segments + next,
                (row + 1) * segments + next,
                (row + 1) * segments + i,
            ]);
            let left = i as f32 / segments as f32;
            let right = if cut {
                (i + 1) as f32 / segments as f32
            } else {
                next as f32 / segments as f32
            };
            let bottom = row as f32 / rows as f32;
            let top = (row + 1) as f32 / rows as f32;
            uv.push(vec![
                [left, bottom],
                [right, bottom],
                [right, top],
                [left, top],
            ]);
        }
    }
    mesh_from_parts(points, polygons, uv)
}

fn strip() -> Mesh {
    let angle = 0.9_f64;
    mesh_from_parts(
        vec![
            [0., 0., 0.],
            [1., 0., 0.],
            [(1. + angle.cos()) as f32, 0., angle.sin() as f32],
            [0., 1., 0.],
            [1., 1., 0.],
            [(1. + angle.cos()) as f32, 1., angle.sin() as f32],
        ],
        vec![vec![0, 1, 4, 3], vec![1, 2, 5, 4]],
        vec![
            vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
            vec![[1., 0.], [2., 0.], [2., 1.], [1., 1.]],
        ],
    )
}

fn metrics(source: &Mesh, mapped: &Mesh) -> (f64, f64, f64, f64) {
    let mut max_edge_error: f64 = 0.0;
    let mut max_angle_error: f64 = 0.0;
    let mut geometry_area = 0.0;
    let mut uv_area = 0.0;
    for face in &source.faces {
        for i in 1..face.vertices.len() - 1 {
            let indices = [0, i, i + 1];
            let p = indices.map(|corner| {
                DVec3::from_array(
                    source
                        .vertex(face.vertices[corner])
                        .unwrap()
                        .position
                        .map(f64::from),
                )
            });
            let q = indices
                .map(|corner| DVec2::from_array(mapped.uv0[&face.id][corner].map(f64::from)));
            let area = (q[1] - q[0]).perp_dot(q[2] - q[0]);
            assert!(
                area > 0.0,
                "every stored triangle must keep orientation and positive area"
            );
            geometry_area += (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5;
            uv_area += area * 0.5;
            for k in 0..3 {
                let j = (k + 1) % 3;
                let m = (k + 2) % 3;
                max_edge_error = max_edge_error
                    .max(((q[j] - q[k]).length() / (p[j] - p[k]).length() - 1.0).abs());
                let angle3 = (p[j] - p[k])
                    .normalize()
                    .dot((p[m] - p[k]).normalize())
                    .clamp(-1.0, 1.0)
                    .acos();
                let angle2 = (q[j] - q[k])
                    .normalize()
                    .dot((q[m] - q[k]).normalize())
                    .clamp(-1.0, 1.0)
                    .acos();
                max_angle_error = max_angle_error.max((angle3 - angle2).abs());
            }
        }
    }
    (max_edge_error, max_angle_error, geometry_area, uv_area)
}

fn unchanged_except_uv(a: &Mesh, b: &Mesh) {
    let mut a = a.clone();
    let mut b = b.clone();
    a.uv0.clear();
    b.uv0.clear();
    // UV0 seams are the persisted chart-boundary index derived from the
    // per-corner coordinates. A conformal unwrap is allowed to rebuild that
    // index while preserving every non-UV attribute and topology field.
    a.uv0_seams.clear();
    b.uv0_seams.clear();
    assert_eq!(a, b);
}

#[test]
fn conformal_unfolds_bent_strip_isometrically_and_keeps_corner_attributes() {
    let mut source = strip();
    for face in &mut source.faces {
        face.material_slot = Some((face.id.0 % 2) as u32);
    }
    source.corner_normals = source
        .faces
        .iter()
        .map(|f| (f.id, vec![[0., 0., 1.]; f.vertices.len()]))
        .collect();
    let mut mapped = source.clone();
    mapped.unwrap_uv0_conformal(&[]).unwrap();
    let (length, angle, area, uv_area) = metrics(&source, &mapped);
    assert!(
        length < 2e-6,
        "intrinsic edge lengths must survive unbending: {length}"
    );
    assert!(
        angle < 2e-6,
        "triangle angles must survive unbending: {angle}"
    );
    assert!((area - uv_area).abs() / area < 2e-6);
    unchanged_except_uv(&source, &mapped);
    assert_ne!(source.uv0, mapped.uv0);
}

#[test]
fn conformal_cut_cylinder_opens_shared_vertex_wedges_without_projection_collapse() {
    let source = cylinder(16, 4, true);
    let mut mapped = source.clone();
    mapped.unwrap_uv0_conformal(&[]).unwrap();
    let (length, angle, area, uv_area) = metrics(&source, &mapped);
    assert!(
        length < 2e-4,
        "cylinder develops to an isometric rectangle: {length}"
    );
    assert!(
        angle < 2e-4,
        "curved chart requires actual intrinsic flattening: {angle}"
    );
    assert!((area - uv_area).abs() / area < 2e-6);
    let first = &source.faces[0];
    let last = &source.faces[15];
    assert_eq!(first.vertices[0], last.vertices[1]);
    let distance = DVec2::from_array(mapped.uv0[&first.id][0].map(f64::from))
        .distance(DVec2::from_array(mapped.uv0[&last.id][1].map(f64::from)));
    assert!(
        (distance - 32.0 * (std::f64::consts::PI / 16.0).sin()).abs() < 1e-3,
        "the seam copies must separate by polygonal circumference: {distance}"
    );
    unchanged_except_uv(&source, &mapped);
}

#[test]
fn conformal_curved_cap_has_positive_angles_and_normalized_surface_area() {
    let count = 16;
    let mut points = vec![[0., 0., 0.35]];
    for i in 0..count {
        let a = std::f64::consts::TAU * i as f64 / count as f64;
        points.push([a.cos() as f32, a.sin() as f32, 0.]);
    }
    let polygons: Vec<_> = (0..count)
        .map(|i| vec![0, i + 1, (i + 1) % count + 1])
        .collect();
    let uv = polygons
        .iter()
        .map(|p| p.iter().map(|i| [points[*i][0], points[*i][1]]).collect())
        .collect();
    let source = mesh_from_parts(points, polygons, uv);
    let mut mapped = source.clone();
    mapped.unwrap_uv0_conformal(&[]).unwrap();
    let (length, angle, area, uv_area) = metrics(&source, &mapped);
    assert!(
        angle < 0.09,
        "shallow positive curvature distributes bounded angle distortion: {angle}"
    );
    assert!(
        length < 0.09,
        "shallow cap should not acquire large stretch: {length}"
    );
    assert!((area - uv_area).abs() / area < 2e-6);
    unchanged_except_uv(&source, &mapped);
}

#[test]
fn conformal_is_deterministic_across_scopes_storage_order_and_prior_uv_distortion() {
    let source = cylinder(12, 2, true);
    let ids: Vec<_> = source.faces.iter().map(|f| f.id).collect();
    let mut a = source.clone();
    a.unwrap_uv0_conformal(&ids).unwrap();
    let mut b = source.clone();
    b.faces.reverse();
    b.vertices.reverse();
    for uv in b.uv0.values_mut() {
        for p in uv {
            p[0] = p[0] * 3.0 + 10.0;
            p[1] = p[1] * 0.5 - 2.0;
        }
    }
    let reverse: Vec<_> = ids.iter().rev().copied().collect();
    b.unwrap_uv0_conformal(&reverse).unwrap();
    assert_eq!(
        a.uv0, b.uv0,
        "geometry and seam topology determine the solution"
    );
    let mut c = source.clone();
    c.unwrap_uv0_conformal(&[]).unwrap();
    assert_eq!(a.uv0, c.uv0);
}

#[test]
fn conformal_rejects_partial_closed_annular_duplicate_and_unmapped_scopes_atomically() {
    let source = strip();
    for ids in [
        vec![source.faces[0].id],
        vec![source.faces[0].id; 2],
        vec![ComponentId(u64::MAX)],
    ] {
        let mut mesh = source.clone();
        let error = mesh.unwrap_uv0_conformal(&ids).unwrap_err();
        if ids.len() == 1 && ids[0] == source.faces[0].id {
            assert!(error.to_string().contains("whole-chart"));
        }
        assert_eq!(mesh, source);
    }
    let mut unmapped = source.clone();
    let id = unmapped.faces[0].id;
    unmapped.uv0.remove(&id);
    let before = unmapped.clone();
    assert!(unmapped.unwrap_uv0_conformal(&[id]).is_err());
    assert_eq!(unmapped, before);
    let mut annulus = cylinder(12, 2, false);
    let before = annulus.clone();
    let error = annulus.unwrap_uv0_conformal(&[]).unwrap_err().to_string();
    assert!(error.contains("seams") && error.contains("hole"), "{error}");
    assert_eq!(annulus, before);
    let mut closed = Mesh::cube("Closed chart", 2.0).unwrap();
    // Continuous corners deliberately carry a collapsed source layout: the
    // source UV values describe chart connectivity, not the solve's geometry.
    let all: Vec<_> = closed
        .faces
        .iter()
        .map(|f| FaceUv {
            face_id: f.id,
            corners: vec![[0., 0.]; f.vertices.len()],
        })
        .collect();
    closed.set_uv0(&all).unwrap();
    let before = closed.clone();
    let error = closed.unwrap_uv0_conformal(&[]).unwrap_err().to_string();
    assert!(
        error.contains("closed") && error.contains("seams"),
        "{error}"
    );
    assert_eq!(closed, before);
}

#[test]
fn conformal_subset_preserves_other_charts_and_is_atomic_when_later_chart_is_unusable() {
    let mut source = Mesh::cube("Separate charts", 2.0).unwrap();
    source.project_uv0_box(1.0).unwrap();
    for (face, corners) in &mut source.uv0 {
        for uv in corners {
            uv[0] += face.0 as f32 * 10.0;
        }
    }
    let selected = source.faces[0].id;
    let mut mapped = source.clone();
    mapped.unwrap_uv0_conformal(&[selected]).unwrap();
    for (id, uv) in &source.uv0 {
        if *id != selected {
            assert_eq!(&mapped.uv0[id], uv);
        }
    }
    unchanged_except_uv(&source, &mapped);
    // Detach the bottom row of a cylinder as a valid disk, leaving the upper
    // source chart annular. The first chart must not publish before the second
    // chart's topological rejection.
    let mut mixed = cylinder(12, 3, false);
    for face in mixed.faces.iter().take(12) {
        for uv in mixed.uv0.get_mut(&face.id).unwrap() {
            uv[0] += 20.0;
        }
    }
    let last = mixed.faces[11].id;
    mixed.uv0.get_mut(&last).unwrap()[1][0] = 21.0;
    mixed.uv0.get_mut(&last).unwrap()[2][0] = 21.0;
    let before = mixed.clone();
    assert!(mixed.unwrap_uv0_conformal(&[]).is_err());
    assert_eq!(mixed, before);
}

#[test]
fn conformal_chart_vertex_and_command_triangle_budgets_reject_before_mutation() {
    let mut chart = cylinder(64, 32, true);
    let before = chart.clone();
    let error = chart.unwrap_uv0_conformal(&[]).unwrap_err().to_string();
    assert!(error.contains("2048"), "{error}");
    assert_eq!(chart, before);
    let mut total = cylinder(128, 33, true);
    let before = total.clone();
    let error = total.unwrap_uv0_conformal(&[]).unwrap_err().to_string();
    assert!(error.contains("8192"), "{error}");
    assert_eq!(total, before);
}

#[test]
fn conformal_command_preview_history_save_replay_and_failed_batch_agree() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreatePlane {
            name: "Conformal history".into(),
            width: 2.,
            length: 2.,
            segments_x: 3,
            segments_y: 2,
        })
        .unwrap();
    let before = scene.summary().unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let command = Command::UvUnwrapConformal {
        object_id: ObjectId(1),
        face_ids: vec![],
    };
    let preview = scene.preview_commands(vec![command.clone()]).unwrap();
    let expected = preview.digest().unwrap();
    assert_eq!(scene.summary().unwrap(), before);
    assert!(scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![
                command.clone(),
                Command::Rename {
                    object_id: ObjectId(999),
                    name: "Fail".into()
                }
            ],
            false
        )
        .is_err());
    assert_eq!(scene.summary().unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
    scene.execute(command).unwrap();
    assert_eq!(scene.digest().unwrap(), expected);
    scene.undo().unwrap();
    assert_eq!(scene.summary().unwrap()["digest"], before["digest"]);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), expected);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("conformal.ezee");
    scene.save(&path).unwrap();
    assert_eq!(Scene::open(path).unwrap().digest().unwrap(), expected);
    assert_eq!(
        scene
            .command_log_file()
            .unwrap()
            .replay()
            .unwrap()
            .digest()
            .unwrap(),
        expected
    );
}
