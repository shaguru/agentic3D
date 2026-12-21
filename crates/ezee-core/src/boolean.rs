//! Conservative operand checks and a bounded axis-aligned box Boolean kernel.
//!
//! [`boolean_preflight`] and [`boolean_union_disjoint`] retain their original
//! conservative contract. [`boolean_axis_aligned_boxes`] additionally clips
//! verified six-quad axis-aligned boxes into an exact, bounded cell arrangement.
//! Arbitrary polygon intersections and a general triangle-stitching kernel
//! remain outside this module's supported geometry.

use crate::{ComponentId, EzeeError, Face, Mesh, Result, Vertex};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Conservative relation between two validated closed-solid operand bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BooleanOperandRelation {
    /// A separating axis leaves a gap larger than the deterministic tolerance.
    Disjoint,
    /// Bounds meet within tolerance on at least one axis. This includes face,
    /// edge, and point contact as well as coplanar contact.
    Touching,
    /// Bounds overlap on every axis. This deliberately includes nested solids
    /// and true volume overlap until the intersection kernel exists.
    Overlapping,
}

/// Inclusive operand-space bounds and scale used by Boolean preflight.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct BooleanBounds {
    pub min: [f64; 3],
    pub max: [f64; 3],
    /// A deterministic geometric scale used to derive `tolerance`.
    pub diagonal: f64,
}

/// Stable metadata for one closed renderable operand.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct BooleanMeshSummary {
    pub vertices: usize,
    pub edges: usize,
    pub faces: usize,
    pub triangles: usize,
    pub boundary_edges: usize,
    pub bounds: BooleanBounds,
    /// Signed fan-triangulated volume. Positive means the persisted winding is
    /// outward according to the current closed-solid contract.
    pub signed_volume: f64,
    pub volume: f64,
}

/// Result of the conservative, disjoint-only operand preflight.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct BooleanPreflight {
    pub left: BooleanMeshSummary,
    pub right: BooleanMeshSummary,
    pub relation: BooleanOperandRelation,
    pub tolerance: f64,
}

/// The bounded Boolean operation implemented by the axis-aligned box kernel.
///
/// The operation is deliberately separate from `boolean_union_disjoint`: it
/// provides a small, exact solid kernel that can be exposed through the agent
/// API while arbitrary polygon intersection and stitching are still pending.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BooleanBoxOperation {
    Union,
    Intersection,
    Difference,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BooleanOperandSide {
    Left,
    Right,
}

/// Provenance for a generated output face. `reversed` is true for the cut
/// surface of an ordered difference: its geometric winding points inward with
/// respect to the source operand and therefore has been reversed in the
/// result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct BooleanBoxFaceSource {
    pub operand: BooleanOperandSide,
    pub source_face_id: crate::ComponentId,
    pub reversed: bool,
}

/// Output of the exact axis-aligned box Boolean slice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct BooleanBoxResult {
    pub operation: BooleanBoxOperation,
    pub mesh: Mesh,
    pub tolerance: f64,
    pub face_sources: BTreeMap<crate::ComponentId, BooleanBoxFaceSource>,
    /// Box clipping does not preserve source corner normals at newly created
    /// corners. The result intentionally clears them rather than publishing
    /// stale evaluated attributes.
    pub corner_normals_cleared: bool,
}

const RELATIVE_TOLERANCE: f64 = 1.0e-6;
const MIN_VOLUME: f64 = 1.0e-12;
const BOX_COORDINATE_TOLERANCE: f64 = 1.0e-6;

/// Validate one operand and derive deterministic metadata for a future Boolean
/// operation. The renderable validator is used deliberately: evaluated source
/// faces may be non-planar, while topology, IDs, references, and finite output
/// still have to satisfy the render contract.
pub fn boolean_mesh_summary(mesh: &Mesh) -> Result<BooleanMeshSummary> {
    let stats = mesh.validate_renderable()?;
    if mesh.vertices.is_empty() || mesh.faces.is_empty() {
        return Err(EzeeError::InvalidArgument(
            "boolean preflight requires non-empty operands".into(),
        ));
    }
    if stats.boundary_edges != 0 {
        return Err(EzeeError::InvalidArgument(
            "boolean preflight requires closed manifold operands".into(),
        ));
    }

    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = DVec3::splat(f64::NEG_INFINITY);
    for vertex in &mesh.vertices {
        let position = DVec3::from_array(vertex.position.map(f64::from));
        if !position.is_finite() {
            return Err(EzeeError::InvalidMesh(format!(
                "vertex {} is not finite",
                vertex.id.0
            )));
        }
        min = min.min(position);
        max = max.max(position);
    }
    let diagonal = min.distance(max);
    if !diagonal.is_finite() || diagonal <= 0.0 {
        return Err(EzeeError::InvalidArgument(
            "boolean preflight requires finite non-zero bounds".into(),
        ));
    }

    let reference = DVec3::from_array(mesh.vertices[0].position.map(f64::from));
    let mut signed_volume = 0.0_f64;
    for face in &mesh.faces {
        let points = mesh
            .positions(face)?
            .into_iter()
            .map(|point| DVec3::from_array(point.to_array().map(f64::from)))
            .collect::<Vec<_>>();
        // Use a point on the operand instead of the global origin. This keeps
        // the signed volume translation-invariant for large but finite scene
        // coordinates and avoids avoidable f64 cancellation.
        for index in 1..points.len().saturating_sub(1) {
            signed_volume += (points[0] - reference)
                .dot((points[index] - reference).cross(points[index + 1] - reference))
                / 6.0;
        }
    }
    let volume = signed_volume.abs();
    let volume_tolerance = (diagonal.powi(3) * RELATIVE_TOLERANCE).max(MIN_VOLUME);
    if !signed_volume.is_finite() || volume <= volume_tolerance {
        return Err(EzeeError::InvalidArgument(
            "boolean preflight requires a non-zero-volume closed solid".into(),
        ));
    }
    if signed_volume < 0.0 {
        return Err(EzeeError::InvalidArgument(
            "boolean preflight requires outward-oriented operands".into(),
        ));
    }

    Ok(BooleanMeshSummary {
        vertices: stats.vertices,
        edges: stats.edges,
        faces: stats.faces,
        triangles: stats.triangles,
        boundary_edges: stats.boundary_edges,
        bounds: BooleanBounds {
            min: min.to_array(),
            max: max.to_array(),
            diagonal,
        },
        signed_volume,
        volume,
    })
}

/// Validate both operands and classify their conservative bound relation.
pub fn classify_boolean_operands(
    left: &Mesh,
    right: &Mesh,
) -> Result<(
    BooleanMeshSummary,
    BooleanMeshSummary,
    BooleanOperandRelation,
    f64,
)> {
    let left = boolean_mesh_summary(left)?;
    let right = boolean_mesh_summary(right)?;
    let scale = left.bounds.diagonal.max(right.bounds.diagonal).max(1.0);
    let tolerance = scale * RELATIVE_TOLERANCE;
    let mut touching = false;
    for axis in 0..3 {
        let gap_left = right.bounds.min[axis] - left.bounds.max[axis];
        let gap_right = left.bounds.min[axis] - right.bounds.max[axis];
        if gap_left > tolerance || gap_right > tolerance {
            return Ok((left, right, BooleanOperandRelation::Disjoint, tolerance));
        }
        if gap_left.abs() <= tolerance || gap_right.abs() <= tolerance {
            touching = true;
        }
    }
    let relation = if touching {
        BooleanOperandRelation::Touching
    } else {
        BooleanOperandRelation::Overlapping
    };
    Ok((left, right, relation, tolerance))
}

/// Conservative preflight for a future Boolean operation.
///
/// Only separated solids pass today. Bounds that touch or overlap are returned
/// as a stable `invalid_argument` error so a caller cannot mistake this
/// groundwork for a completed intersection/stitching kernel.
pub fn boolean_preflight(left: &Mesh, right: &Mesh) -> Result<BooleanPreflight> {
    let (left, right, relation, tolerance) = classify_boolean_operands(left, right)?;
    if relation != BooleanOperandRelation::Disjoint {
        return Err(EzeeError::InvalidArgument(format!(
            "boolean preflight rejects {} operands until the intersection kernel is implemented",
            match relation {
                BooleanOperandRelation::Touching => "touching",
                BooleanOperandRelation::Overlapping => "overlapping",
                BooleanOperandRelation::Disjoint => unreachable!(),
            }
        )));
    }
    Ok(BooleanPreflight {
        left,
        right,
        relation,
        tolerance,
    })
}

fn allocate_component_id(next: &mut u64) -> Result<crate::ComponentId> {
    let id = *next;
    *next = next.checked_add(1).ok_or_else(|| {
        EzeeError::InvalidArgument("boolean union component ID space exhausted".into())
    })?;
    Ok(crate::ComponentId(id))
}

/// Build the conservative disjoint union groundwork mesh.
///
/// This operation deliberately accepts only operands whose bounds are
/// separated by more than the preflight tolerance. It concatenates the two
/// closed surfaces as disconnected components; it does not split or stitch
/// intersecting solids and therefore is not a completed CSG union. The left
/// operand's IDs are retained. Every right-hand vertex and face receives a
/// fresh ID from the left allocator, while UV0, corner normals, face loops,
/// and material slots are remapped together. Records are emitted in ascending
/// source-ID order for deterministic serialization.
pub fn boolean_union_disjoint(left: &Mesh, right: &Mesh) -> Result<Mesh> {
    boolean_preflight(left, right)?;

    let mut next_component_id = left.next_component_id;
    let mut right_vertices = right.vertices.clone();
    right_vertices.sort_by_key(|vertex| vertex.id);
    let mut right_faces = right.faces.clone();
    right_faces.sort_by_key(|face| face.id);

    let mut remap = BTreeMap::new();
    for vertex in &right_vertices {
        remap.insert(vertex.id, allocate_component_id(&mut next_component_id)?);
    }
    for face in &right_faces {
        remap.insert(face.id, allocate_component_id(&mut next_component_id)?);
    }

    let mut vertices = left.vertices.clone();
    vertices.sort_by_key(|vertex| vertex.id);
    vertices.extend(right_vertices.into_iter().map(|mut vertex| {
        vertex.id = remap[&vertex.id];
        vertex
    }));

    let mut faces = left.faces.clone();
    faces.sort_by_key(|face| face.id);
    faces.extend(right_faces.into_iter().map(|mut face| {
        face.id = remap[&face.id];
        face.vertices = face.vertices.into_iter().map(|id| remap[&id]).collect();
        face
    }));

    let mut uv0 = left.uv0.clone();
    for (face_id, corners) in &right.uv0 {
        uv0.insert(remap[face_id], corners.clone());
    }
    let mut corner_normals = left.corner_normals.clone();
    for (face_id, normals) in &right.corner_normals {
        corner_normals.insert(remap[face_id], normals.clone());
    }

    let result = Mesh {
        name: format!("{} Union {}", left.name, right.name),
        vertices,
        faces,
        uv0,
        uv0_seams: BTreeSet::new(),
        uv_sets: BTreeMap::new(),
        corner_normals,
        next_component_id,
    };
    result.validate_renderable()?;
    Ok(result)
}

#[derive(Clone, Copy, Debug)]
struct BoxFaceInfo {
    id: ComponentId,
}

#[derive(Clone, Debug)]
struct AxisAlignedBox {
    min: [f64; 3],
    max: [f64; 3],
    faces: [[Option<BoxFaceInfo>; 2]; 3],
}

fn coordinate_side(value: f64, min: f64, max: f64) -> Option<usize> {
    let low = value == min;
    let high = value == max;
    match (low, high) {
        (true, false) => Some(0),
        (false, true) => Some(1),
        _ => None,
    }
}

fn expected_box_normal(axis: usize, high: bool) -> glam::Vec3 {
    let mut normal = [0.0; 3];
    normal[axis] = if high { 1.0 } else { -1.0 };
    glam::Vec3::from_array(normal)
}

fn parse_axis_aligned_box(mesh: &Mesh) -> Result<AxisAlignedBox> {
    if mesh.vertices.len() != 8 || mesh.faces.len() != 6 {
        return Err(EzeeError::InvalidArgument(
            "axis-aligned Boolean kernel requires exactly eight vertices and six faces".into(),
        ));
    }
    mesh.validate_renderable()?;
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for vertex in &mesh.vertices {
        for axis in 0..3 {
            let value = f64::from(vertex.position[axis]);
            if !value.is_finite() {
                return Err(EzeeError::InvalidArgument(
                    "axis-aligned Boolean operands require finite coordinates".into(),
                ));
            }
            min[axis] = min[axis].min(value);
            max[axis] = max[axis].max(value);
        }
    }
    for axis in 0..3 {
        if !min[axis].is_finite()
            || !max[axis].is_finite()
            || max[axis] - min[axis] <= BOX_COORDINATE_TOLERANCE
        {
            return Err(EzeeError::InvalidArgument(
                "axis-aligned Boolean operands require non-zero extents".into(),
            ));
        }
    }

    let mut corners = BTreeSet::new();
    let mut positions = BTreeMap::new();
    for vertex in &mesh.vertices {
        let mut corner = [0usize; 3];
        for axis in 0..3 {
            corner[axis] = coordinate_side(f64::from(vertex.position[axis]), min[axis], max[axis])
                .ok_or_else(|| {
                    EzeeError::InvalidArgument(
                        "axis-aligned Boolean operands require corner-only vertices".into(),
                    )
                })?;
        }
        if !corners.insert((corner[0], corner[1], corner[2])) {
            return Err(EzeeError::InvalidArgument(
                "axis-aligned Boolean operands contain duplicate corners".into(),
            ));
        }
        positions.insert(vertex.id, corner);
    }
    if corners.len() != 8 {
        return Err(EzeeError::InvalidArgument(
            "axis-aligned Boolean operands must contain all eight corners".into(),
        ));
    }

    let mut faces = [[None; 2]; 3];
    for face in &mesh.faces {
        if face.vertices.len() != 4 {
            return Err(EzeeError::InvalidArgument(
                "axis-aligned Boolean operands require quad faces".into(),
            ));
        }
        let mut coords = Vec::with_capacity(4);
        for id in &face.vertices {
            let corner = positions.get(id).ok_or_else(|| {
                EzeeError::InvalidArgument(
                    "axis-aligned Boolean face references unknown vertex".into(),
                )
            })?;
            coords.push(*corner);
        }
        let mut side = None;
        for axis in 0..3 {
            if coords.iter().all(|corner| corner[axis] == coords[0][axis]) {
                let high = coords[0][axis] == 1;
                if side.replace((axis, high)).is_some() {
                    return Err(EzeeError::InvalidArgument(
                        "axis-aligned Boolean face lies on multiple box planes".into(),
                    ));
                }
            }
        }
        let (axis, high) = side.ok_or_else(|| {
            EzeeError::InvalidArgument(
                "axis-aligned Boolean operands contain a face off the box planes".into(),
            )
        })?;
        let normal = mesh.normal(face)?;
        if normal.dot(expected_box_normal(axis, high)) < 0.9 {
            return Err(EzeeError::InvalidArgument(
                "axis-aligned Boolean operands require outward-oriented faces".into(),
            ));
        }
        let slot = &mut faces[axis][usize::from(high)];
        if slot.is_some() {
            return Err(EzeeError::InvalidArgument(
                "axis-aligned Boolean operands contain duplicate side faces".into(),
            ));
        }
        *slot = Some(BoxFaceInfo { id: face.id });
    }
    if faces.iter().flatten().any(Option::is_none) {
        return Err(EzeeError::InvalidArgument(
            "axis-aligned Boolean operands must cover all six box sides".into(),
        ));
    }
    Ok(AxisAlignedBox { min, max, faces })
}

/// Geometry-based backend dispatch; an error from a general evaluation is
/// never used as evidence that an arbitrary solid is a box.
pub(crate) fn is_axis_aligned_box_pair(left: &Mesh, right: &Mesh) -> bool {
    parse_axis_aligned_box(left).is_ok() && parse_axis_aligned_box(right).is_ok()
}

fn unique_box_coordinates(
    left: &AxisAlignedBox,
    right: &AxisAlignedBox,
    tolerance: f64,
) -> Result<[Vec<f64>; 3]> {
    let mut coordinates = [Vec::new(), Vec::new(), Vec::new()];
    for (axis, axis_coordinates) in coordinates.iter_mut().enumerate() {
        axis_coordinates.extend([
            left.min[axis],
            left.max[axis],
            right.min[axis],
            right.max[axis],
        ]);
        axis_coordinates.sort_by(f64::total_cmp);
        let mut unique: Vec<f64> = Vec::with_capacity(4);
        for value in axis_coordinates.drain(..) {
            if let Some(previous) = unique.last().copied() {
                if (value - previous).abs() <= tolerance {
                    if value != previous {
                        return Err(EzeeError::InvalidArgument(
                            "Boolean box boundaries are closer than the operation tolerance".into(),
                        ));
                    }
                    continue;
                }
            }
            unique.push(value);
        }
        if unique.len() < 2 {
            return Err(EzeeError::InvalidArgument(
                "Boolean box boundaries do not define a finite cell".into(),
            ));
        }
        *axis_coordinates = unique;
    }
    Ok(coordinates)
}

fn inside_box(point: [f64; 3], bbox: &AxisAlignedBox) -> bool {
    (0..3).all(|axis| point[axis] > bbox.min[axis] && point[axis] < bbox.max[axis])
}

fn choose_source_face(
    axis: usize,
    high: bool,
    point: [f64; 3],
    left: &AxisAlignedBox,
    right: &AxisAlignedBox,
    operation: BooleanBoxOperation,
) -> Option<BooleanBoxFaceSource> {
    let on_side = |bbox: &AxisAlignedBox, source_high: bool| {
        let plane = if source_high {
            bbox.max[axis]
        } else {
            bbox.min[axis]
        };
        point[axis] == plane
            && (0..3)
                .filter(|coordinate| *coordinate != axis)
                .all(|coordinate| {
                    point[coordinate] > bbox.min[coordinate]
                        && point[coordinate] < bbox.max[coordinate]
                })
    };
    if on_side(left, high) {
        return left.faces[axis][usize::from(high)].map(|face| BooleanBoxFaceSource {
            operand: BooleanOperandSide::Left,
            source_face_id: face.id,
            reversed: false,
        });
    }
    let source_high = if operation == BooleanBoxOperation::Difference {
        !high
    } else {
        high
    };
    if on_side(right, source_high) {
        return right.faces[axis][usize::from(source_high)].map(|face| BooleanBoxFaceSource {
            operand: BooleanOperandSide::Right,
            source_face_id: face.id,
            reversed: operation == BooleanBoxOperation::Difference,
        });
    }
    None
}

fn box_face_corners<T: Copy>(
    axis: usize,
    high: bool,
    x: [T; 2],
    y: [T; 2],
    z: [T; 2],
) -> [[T; 3]; 4] {
    match (axis, high) {
        (0, false) => [
            [x[0], y[0], z[0]],
            [x[0], y[0], z[1]],
            [x[0], y[1], z[1]],
            [x[0], y[1], z[0]],
        ],
        (0, true) => [
            [x[1], y[0], z[0]],
            [x[1], y[1], z[0]],
            [x[1], y[1], z[1]],
            [x[1], y[0], z[1]],
        ],
        (1, false) => [
            [x[0], y[0], z[0]],
            [x[1], y[0], z[0]],
            [x[1], y[0], z[1]],
            [x[0], y[0], z[1]],
        ],
        (1, true) => [
            [x[0], y[1], z[0]],
            [x[0], y[1], z[1]],
            [x[1], y[1], z[1]],
            [x[1], y[1], z[0]],
        ],
        (2, false) => [
            [x[0], y[0], z[0]],
            [x[0], y[1], z[0]],
            [x[1], y[1], z[0]],
            [x[1], y[0], z[0]],
        ],
        (2, true) => [
            [x[0], y[0], z[1]],
            [x[1], y[0], z[1]],
            [x[1], y[1], z[1]],
            [x[0], y[1], z[1]],
        ],
        _ => unreachable!(),
    }
}

fn interpolate_box_face_uv(
    mesh: &Mesh,
    face_id: ComponentId,
    corners: [[f64; 3]; 4],
) -> Result<Option<Vec<[f32; 2]>>> {
    let Some(source_uvs) = mesh.uv0.get(&face_id) else {
        return Ok(None);
    };
    let face = mesh.face(face_id)?;
    let source_positions = mesh
        .positions(face)?
        .into_iter()
        .map(|position| position.as_dvec3())
        .collect::<Vec<_>>();
    let origin = source_positions[0];
    let u_axis = source_positions[1] - origin;
    let v_axis = source_positions[3] - origin;
    let mut output = Vec::with_capacity(4);
    for point in corners {
        let delta = DVec3::from_array(point) - origin;
        let u = delta.dot(u_axis) / u_axis.length_squared();
        let v = delta.dot(v_axis) / v_axis.length_squared();
        let weights = [(1.0 - u) * (1.0 - v), u * (1.0 - v), u * v, (1.0 - u) * v];
        let mut uv = [0.0_f64; 2];
        for (source, weight) in source_uvs.iter().zip(weights) {
            for axis in 0..2 {
                uv[axis] += f64::from(source[axis]) * weight;
            }
        }
        let uv = uv.map(|coordinate| coordinate as f32);
        if uv.iter().any(|coordinate| !coordinate.is_finite()) {
            return Err(EzeeError::InvalidArgument(
                "Boolean box UV interpolation is not finite".into(),
            ));
        }
        output.push(uv);
    }
    Ok(Some(output))
}

/// Exact Boolean clipping for two axis-aligned box meshes.
///
/// The implementation uses the arrangement formed by the two source box
/// planes. Every occupied rectangular cell contributes only faces whose
/// neighboring cell is unoccupied, so internal faces disappear and the output
/// is closed even when an operation yields multiple components. Arbitrary
/// polygonal and rotated operands remain outside this bounded kernel.
///
/// All generated IDs are fresh, starting at the left operand's allocator.
/// Source face material indices and bilinearly interpolated UV0 are retained
/// with explicit operand/face provenance; corner normals are cleared. Empty
/// results and touching/near-contact operands return `invalid_argument`.
/// Exact coincident box planes are supported. Distinct planes separated by no
/// more than the reported tolerance are rejected rather than welded.
pub fn boolean_axis_aligned_boxes(
    left: &Mesh,
    right: &Mesh,
    operation: BooleanBoxOperation,
) -> Result<BooleanBoxResult> {
    let left_box = parse_axis_aligned_box(left)?;
    let right_box = parse_axis_aligned_box(right)?;
    let scale = (0..3)
        .map(|axis| {
            (left_box.max[axis] - left_box.min[axis]).max(right_box.max[axis] - right_box.min[axis])
        })
        .fold(1.0, f64::max);
    let tolerance = (scale * RELATIVE_TOLERANCE).max(BOX_COORDINATE_TOLERANCE);
    let overlap = (0..3)
        .map(|axis| {
            left_box.max[axis].min(right_box.max[axis])
                - left_box.min[axis].max(right_box.min[axis])
        })
        .collect::<Vec<_>>();
    if overlap.iter().all(|extent| *extent >= -tolerance)
        && overlap.iter().any(|extent| extent.abs() <= tolerance)
    {
        return Err(EzeeError::InvalidArgument(
            "Boolean box operation rejects touching or near-contact operands".into(),
        ));
    }
    let coordinates = unique_box_coordinates(&left_box, &right_box, tolerance)?;
    let mut occupied = BTreeSet::new();
    for ix in 0..coordinates[0].len() - 1 {
        for iy in 0..coordinates[1].len() - 1 {
            for iz in 0..coordinates[2].len() - 1 {
                let point = [
                    (coordinates[0][ix] + coordinates[0][ix + 1]) * 0.5,
                    (coordinates[1][iy] + coordinates[1][iy + 1]) * 0.5,
                    (coordinates[2][iz] + coordinates[2][iz + 1]) * 0.5,
                ];
                let in_left = inside_box(point, &left_box);
                let in_right = inside_box(point, &right_box);
                let keep = match operation {
                    BooleanBoxOperation::Union => in_left || in_right,
                    BooleanBoxOperation::Intersection => in_left && in_right,
                    BooleanBoxOperation::Difference => in_left && !in_right,
                };
                if keep {
                    occupied.insert((ix, iy, iz));
                }
            }
        }
    }
    if occupied.is_empty() {
        return Err(EzeeError::InvalidArgument(
            "Boolean box operation produced an empty result".into(),
        ));
    }

    let mut next = left.next_component_id;
    let mut vertex_ids = BTreeMap::<(usize, usize, usize), ComponentId>::new();
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    let mut face_sources = BTreeMap::new();
    let mut uv0 = BTreeMap::new();
    let make_vertex = |key: (usize, usize, usize),
                       next: &mut u64,
                       vertices: &mut Vec<Vertex>,
                       vertex_ids: &mut BTreeMap<(usize, usize, usize), ComponentId>|
     -> Result<ComponentId> {
        if let Some(id) = vertex_ids.get(&key).copied() {
            return Ok(id);
        }
        let id = ComponentId(*next);
        *next = next.checked_add(1).ok_or_else(|| {
            EzeeError::InvalidArgument("Boolean box component ID space exhausted".into())
        })?;
        vertex_ids.insert(key, id);
        vertices.push(Vertex {
            id,
            position: [
                coordinates[0][key.0] as f32,
                coordinates[1][key.1] as f32,
                coordinates[2][key.2] as f32,
            ],
        });
        Ok(id)
    };
    for &(ix, iy, iz) in &occupied {
        let ranges = [
            [coordinates[0][ix], coordinates[0][ix + 1]],
            [coordinates[1][iy], coordinates[1][iy + 1]],
            [coordinates[2][iz], coordinates[2][iz + 1]],
        ];
        for axis in 0..3 {
            for high in [false, true] {
                let neighbor = match (axis, high) {
                    (0, false) if ix > 0 => Some((ix - 1, iy, iz)),
                    (0, true) if ix + 1 < coordinates[0].len() - 1 => Some((ix + 1, iy, iz)),
                    (1, false) if iy > 0 => Some((ix, iy - 1, iz)),
                    (1, true) if iy + 1 < coordinates[1].len() - 1 => Some((ix, iy + 1, iz)),
                    (2, false) if iz > 0 => Some((ix, iy, iz - 1)),
                    (2, true) if iz + 1 < coordinates[2].len() - 1 => Some((ix, iy, iz + 1)),
                    _ => None,
                };
                if neighbor.is_some_and(|cell| occupied.contains(&cell)) {
                    continue;
                }
                let corners = box_face_corners(axis, high, ranges[0], ranges[1], ranges[2]);
                let keys = box_face_corners(axis, high, [ix, ix + 1], [iy, iy + 1], [iz, iz + 1]);
                let vertices_for_face = keys
                    .into_iter()
                    .map(|key| {
                        make_vertex(
                            (key[0], key[1], key[2]),
                            &mut next,
                            &mut vertices,
                            &mut vertex_ids,
                        )
                    })
                    .collect::<Result<Vec<_>>>()?;
                let id = ComponentId(next);
                next = next.checked_add(1).ok_or_else(|| {
                    EzeeError::InvalidArgument("Boolean box component ID space exhausted".into())
                })?;
                let mut face = Face {
                    id,
                    vertices: vertices_for_face,
                    material_slot: None,
                };
                let center = [
                    corners.iter().map(|point| point[0]).sum::<f64>() / 4.0,
                    corners.iter().map(|point| point[1]).sum::<f64>() / 4.0,
                    corners.iter().map(|point| point[2]).sum::<f64>() / 4.0,
                ];
                if let Some(source) =
                    choose_source_face(axis, high, center, &left_box, &right_box, operation)
                {
                    let source_mesh = match source.operand {
                        BooleanOperandSide::Left => left,
                        BooleanOperandSide::Right => right,
                    };
                    face.material_slot = source_mesh.face(source.source_face_id)?.material_slot;
                    if let Some(corners_uv) =
                        interpolate_box_face_uv(source_mesh, source.source_face_id, corners)?
                    {
                        uv0.insert(id, corners_uv);
                    }
                    face_sources.insert(id, source);
                } else {
                    return Err(EzeeError::InvalidArgument(
                        "Boolean box output face lost its source provenance".into(),
                    ));
                }
                faces.push(face);
            }
        }
    }
    let result_mesh = Mesh {
        name: format!("{} {:?} {}", left.name, operation, right.name),
        vertices,
        faces,
        uv0,
        uv0_seams: BTreeSet::new(),
        uv_sets: BTreeMap::new(),
        corner_normals: BTreeMap::new(),
        next_component_id: next,
    };
    let stats = result_mesh.validate()?;
    if stats.boundary_edges != 0 {
        return Err(EzeeError::InvalidArgument(
            "Boolean box output has an open boundary".into(),
        ));
    }
    Ok(BooleanBoxResult {
        operation,
        mesh: result_mesh,
        tolerance,
        face_sources,
        corner_normals_cleared: true,
    })
}

impl Mesh {
    /// Convenience method for the conservative two-operand preflight.
    pub fn boolean_preflight(&self, other: &Mesh) -> Result<BooleanPreflight> {
        boolean_preflight(self, other)
    }

    /// Build a disconnected union for operands that pass the conservative
    /// disjoint-only preflight. This is groundwork, not intersecting CSG.
    pub fn boolean_union_disjoint(&self, other: &Mesh) -> Result<Mesh> {
        boolean_union_disjoint(self, other)
    }

    /// Classify validated operands without enabling Boolean geometry edits.
    pub fn classify_boolean_operands(
        &self,
        other: &Mesh,
    ) -> Result<(
        BooleanMeshSummary,
        BooleanMeshSummary,
        BooleanOperandRelation,
        f64,
    )> {
        classify_boolean_operands(self, other)
    }
}
