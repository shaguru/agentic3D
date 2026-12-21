use ezee_core::{Command, EvaluationTarget, Modifier, ObjectId, Scene, WeightedNormalModifier};
use tempfile::tempdir;

fn cube() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Weighted cube".into(),
            size: 2.0,
        })
        .unwrap();
    scene
}

#[test]
fn weighted_normal_creates_corner_shading_without_mutating_source() {
    let mut scene = cube();
    let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
    scene
        .execute(Command::AddWeightedNormal {
            object_id: ObjectId(1),
            name: "Weighted Normal".into(),
            strength: 1.0,
        })
        .unwrap();
    let object = scene.object(ObjectId(1)).unwrap();
    let evaluated = object.evaluate(EvaluationTarget::Viewport).unwrap();

    assert_eq!(object.mesh, source);
    assert!(object.mesh.corner_normals.is_empty());
    assert_eq!(evaluated.corner_normals.len(), evaluated.faces.len());
    let face = evaluated.face(ezee_core::ComponentId(9)).unwrap();
    let normal = evaluated.normal(face).unwrap();
    let corner = evaluated.corner_normals[&face.id][0];
    assert!(glam::Vec3::from(corner).dot(normal) < 0.99);
    assert!((glam::Vec3::from(corner).length() - 1.0).abs() < 1.0e-5);
    let triangle = evaluated
        .triangles_renderable()
        .unwrap()
        .into_iter()
        .find(|triangle| triangle.face == face.id)
        .unwrap();
    assert_eq!(triangle.normals[0], corner);
}

#[test]
fn weighted_normal_strength_zero_preserves_flat_face_normals() {
    let mut scene = cube();
    scene
        .execute(Command::AddWeightedNormal {
            object_id: ObjectId(1),
            name: "Flat".into(),
            strength: 0.0,
        })
        .unwrap();
    let mesh = scene
        .object(ObjectId(1))
        .unwrap()
        .evaluate(EvaluationTarget::Viewport)
        .unwrap();
    for face in &mesh.faces {
        let normal = mesh.normal(face).unwrap().to_array();
        assert!(mesh.corner_normals[&face.id]
            .iter()
            .all(|corner| *corner == normal));
    }
}

#[test]
fn weighted_normal_visibility_and_persistence_are_target_specific() {
    let mut scene = cube();
    scene
        .execute(Command::AddWeightedNormal {
            object_id: ObjectId(1),
            name: "Weighted".into(),
            strength: 1.0,
        })
        .unwrap();
    let Modifier::WeightedNormal(mut modifier) =
        scene.object(ObjectId(1)).unwrap().modifiers[0].clone()
    else {
        panic!("expected weighted normal")
    };
    modifier.show_viewport = false;
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier: Modifier::WeightedNormal(modifier),
        })
        .unwrap();
    assert!(scene
        .object(ObjectId(1))
        .unwrap()
        .evaluate(EvaluationTarget::Viewport)
        .unwrap()
        .corner_normals
        .is_empty());
    assert!(!scene
        .object(ObjectId(1))
        .unwrap()
        .evaluate(EvaluationTarget::Render)
        .unwrap()
        .corner_normals
        .is_empty());

    let dir = tempdir().unwrap();
    let path = dir.path().join("weighted.ezee");
    scene.save_as(&path).unwrap();
    let reopened = Scene::open(&path).unwrap();
    assert_eq!(reopened.schema_version, ezee_core::CURRENT_SCHEMA_VERSION);
    assert!(matches!(
        reopened.object(ObjectId(1)).unwrap().modifiers[0],
        Modifier::WeightedNormal(WeightedNormalModifier { .. })
    ));
}

#[test]
fn invalid_weighted_normal_strength_rolls_back_atomically() {
    let mut scene = cube();
    let before = scene.digest().unwrap();
    let revision = scene.revision;
    assert!(scene
        .execute(Command::AddWeightedNormal {
            object_id: ObjectId(1),
            name: "Invalid".into(),
            strength: 2.0,
        })
        .is_err());
    assert_eq!(scene.digest().unwrap(), before);
    assert_eq!(scene.revision, revision);
}
