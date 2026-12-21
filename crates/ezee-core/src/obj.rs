//! Bounded Wavefront OBJ/MTL convenience importer.
//!
//! OBJ is accepted as a simple interchange format, not a lossless authoring
//! format. The importer keeps object/group boundaries, polygon loops, UV0,
//! optional corner normals, and a small scalar MTL subset. It deliberately
//! rejects unsupported or ambiguous input before changing the scene.

use crate::{
    ComponentId, EzeeError, ImportedGltf, ImportedObject, Material, Mesh, Result, Scene, Transform,
    Vertex,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_LINES: usize = 4_000_000;
const MAX_VERTICES: usize = 2_000_000;
const MAX_FACES: usize = 2_000_000;
const MAX_PARTS: usize = 4096;
const MAX_WARNINGS: usize = 100;

/// Explicit source up-axis. The basis is always a proper right-handed rotation.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum ObjUpAxis {
    X,
    Y,
    #[default]
    Z,
}

#[derive(
    Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(default, deny_unknown_fields)]
pub struct ObjImportOptions {
    #[schemars(range(min = 0.00000001, max = 100000000.0))]
    pub meters_per_unit: f32,
    pub up_axis: ObjUpAxis,
}

impl Default for ObjImportOptions {
    fn default() -> Self {
        Self {
            meters_per_unit: 1.0,
            up_axis: ObjUpAxis::Z,
        }
    }
}

impl ObjImportOptions {
    pub fn validate(&self) -> Result<()> {
        if !self.meters_per_unit.is_finite() || !(1.0e-8..=1.0e8).contains(&self.meters_per_unit) {
            return Err(EzeeError::InvalidArgument(
                "OBJ meters_per_unit must be finite and in [0.00000001,100000000]".into(),
            ));
        }
        Ok(())
    }

    pub fn is_identity(&self) -> bool {
        self.meters_per_unit == 1.0 && self.up_axis == ObjUpAxis::Z
    }

    /// Matrix rows map source coordinates to EZEE before uniform scale.
    /// X-up: [-z,y,x]; Y-up: [x,-z,y]; Z-up: [x,y,z].
    pub fn basis(&self) -> [[i8; 3]; 3] {
        match self.up_axis {
            ObjUpAxis::X => [[0, 0, -1], [0, 1, 0], [1, 0, 0]],
            ObjUpAxis::Y => [[1, 0, 0], [0, 0, -1], [0, 1, 0]],
            ObjUpAxis::Z => [[1, 0, 0], [0, 1, 0], [0, 0, 1]],
        }
    }

    fn rotate(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        match self.up_axis {
            ObjUpAxis::X => [-z, y, x],
            ObjUpAxis::Y => [x, -z, y],
            ObjUpAxis::Z => [x, y, z],
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, schemars::JsonSchema)]
pub struct ObjImportBounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl ObjImportBounds {
    fn include(bounds: &mut Option<Self>, position: [f32; 3]) {
        if let Some(bounds) = bounds {
            for (axis, value) in position.into_iter().enumerate() {
                bounds.min[axis] = bounds.min[axis].min(value);
                bounds.max[axis] = bounds.max[axis].max(value);
            }
        } else {
            *bounds = Some(Self {
                min: position,
                max: position,
            });
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, schemars::JsonSchema)]
pub struct ObjImportConversion {
    pub meters_per_unit: f32,
    pub up_axis: ObjUpAxis,
    /// Exact row-major source-to-EZEE rotation, before meters_per_unit scale.
    pub basis: [[i8; 3]; 3],
    pub applied: bool,
    pub bounds_before: ObjImportBounds,
    pub bounds_after: ObjImportBounds,
}

#[derive(Clone, Debug, serde::Serialize, schemars::JsonSchema)]
pub struct ObjImportReport {
    pub path: String,
    pub object_ids: Vec<crate::ObjectId>,
    pub object_count: usize,
    pub mesh_count: usize,
    pub material_count: usize,
    pub warnings: Vec<String>,
    pub conversion: ObjImportConversion,
}

#[derive(Clone, Debug)]
struct Corner {
    position: usize,
    uv: Option<usize>,
    normal: Option<usize>,
}

#[derive(Clone, Debug)]
struct ObjFace {
    corners: Vec<Corner>,
}

#[derive(Clone, Debug)]
struct Part {
    name: String,
    material: Option<String>,
    faces: Vec<ObjFace>,
}

impl Scene {
    /// Import a bounded OBJ/MTL subset into the current scene as one undoable
    /// transaction. OBJ has no camera, light, or animation representation.
    pub fn import_obj(&mut self, path: impl AsRef<Path>) -> Result<ObjImportReport> {
        self.import_obj_with_options(path, &ObjImportOptions::default())
    }

    /// Bake explicit source units/up-axis into positions and authored normals
    /// before the one atomic import transaction. The options are not transforms
    /// on the imported objects, and the journal embeds the converted geometry.
    pub fn import_obj_with_options(
        &mut self,
        path: impl AsRef<Path>,
        options: &ObjImportOptions,
    ) -> Result<ObjImportReport> {
        options.validate()?;
        let path = path.as_ref();
        let (data, mut report) = parse_obj(path, options)?;
        let execution = self.execute(crate::Command::ImportSceneData { data })?;
        if let crate::CommandResult::SceneImported { object_ids } = &execution.results[0] {
            report.object_ids = object_ids.clone();
        }
        Ok(report)
    }

    /// Build a fresh scene from an OBJ file, used by the CLI importer.
    pub fn from_obj(path: impl AsRef<Path>) -> Result<(Self, ObjImportReport)> {
        Self::from_obj_with_options(path, &ObjImportOptions::default())
    }

    pub fn from_obj_with_options(
        path: impl AsRef<Path>,
        options: &ObjImportOptions,
    ) -> Result<(Self, ObjImportReport)> {
        options.validate()?;
        let mut scene = Self::default();
        let report = scene.import_obj_with_options(path, options)?;
        Ok((scene, report))
    }
}

fn parse_obj(path: &Path, options: &ObjImportOptions) -> Result<(ImportedGltf, ObjImportReport)> {
    if !path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("obj"))
    {
        return Err(EzeeError::InvalidArgument(
            "OBJ import requires a .obj input path".into(),
        ));
    }
    let metadata = fs::metadata(path)?;
    if metadata.len() > MAX_FILE_BYTES {
        return Err(EzeeError::InvalidArgument(
            "OBJ file exceeds the 128 MiB import budget".into(),
        ));
    }
    let bytes = fs::read(path)?;
    let text = String::from_utf8(bytes)
        .map_err(|_| EzeeError::InvalidArgument("OBJ must be UTF-8 text".into()))?;
    let base = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut positions = Vec::<[f32; 3]>::new();
    let mut uvs = Vec::<[f32; 2]>::new();
    let mut normals = Vec::<[f32; 3]>::new();
    let mut parts = Vec::<Part>::new();
    let mut current = Part {
        name: path
            .file_stem()
            .and_then(|value| value.to_str())
            .filter(|value| !value.is_empty())
            .unwrap_or("OBJ")
            .to_owned(),
        material: None,
        faces: Vec::new(),
    };
    let mut warnings = vec![if options.is_identity() {
        "OBJ has no unit/up-axis metadata; authored coordinates are interpreted as meters in EZEE's Z-up world".into()
    } else {
        format!("OBJ has no unit/up-axis metadata; explicit {:?}-up source coordinates are converted using {} meters per unit into EZEE's right-handed Z-up world", options.up_axis, options.meters_per_unit)
    }];
    let mut mtllibs = BTreeSet::<PathBuf>::new();
    let mut line_count = 0_usize;
    let mut face_count = 0_usize;

    for raw_line in text.lines() {
        let raw_line = raw_line.trim_start_matches('\u{feff}');
        line_count = line_count.saturating_add(1);
        if line_count > MAX_LINES {
            return Err(EzeeError::InvalidArgument(
                "OBJ exceeds the 4 million line import budget".into(),
            ));
        }
        let line = raw_line
            .split_once('#')
            .map_or(raw_line, |(line, _)| line)
            .trim();
        if line.is_empty() {
            continue;
        }
        let mut fields = line.split_whitespace();
        let keyword = fields.next().unwrap_or_default();
        match keyword {
            "v" => {
                let values = parse_values(fields, 3, 4, "vertex")?;
                let w = values.get(3).copied().unwrap_or(1.0);
                if w.abs() < 1.0e-8 {
                    return Err(obj_error(
                        line_count,
                        "vertex homogeneous coordinate cannot be zero",
                    ));
                }
                let position = [values[0] / w, values[1] / w, values[2] / w];
                if position.iter().any(|value| !value.is_finite()) {
                    return Err(obj_error(line_count, "vertex must be finite"));
                }
                positions.push(position);
                if positions.len() > MAX_VERTICES {
                    return Err(EzeeError::InvalidArgument(
                        "OBJ exceeds the 2 million vertex import budget".into(),
                    ));
                }
            }
            "vt" => {
                let values = parse_values(fields, 1, 3, "texture coordinate")?;
                let uv = [values[0], values.get(1).copied().unwrap_or(0.0)];
                if uv.iter().any(|value| !value.is_finite()) {
                    return Err(obj_error(line_count, "texture coordinate must be finite"));
                }
                uvs.push(uv);
                if uvs.len() > MAX_VERTICES {
                    return Err(obj_error(
                        line_count,
                        "too many texture coordinates (limit 2 million)",
                    ));
                }
                if values.get(2).is_some_and(|value| *value != 0.0) {
                    warn(
                        &mut warnings,
                        "OBJ texture W coordinates are ignored; UV0 uses U/V only".into(),
                    );
                }
            }
            "vn" => {
                let values = parse_values(fields, 3, 3, "normal")?;
                let normal = glam::Vec3::new(values[0], values[1], values[2]);
                if !normal.is_finite()
                    || !normal.length_squared().is_finite()
                    || normal.length_squared() < 1.0e-10
                {
                    return Err(obj_error(line_count, "normal must be finite and nonzero"));
                }
                normals.push(normal.normalize().to_array());
                if normals.len() > MAX_VERTICES {
                    return Err(obj_error(line_count, "too many normals (limit 2 million)"));
                }
            }
            "f" => {
                let mut corners = Vec::new();
                for token in fields {
                    if corners.len() >= 1024 {
                        return Err(obj_error(
                            line_count,
                            "a polygon may contain at most 1024 corners",
                        ));
                    }
                    corners.push(parse_corner(
                        token,
                        positions.len(),
                        uvs.len(),
                        normals.len(),
                        line_count,
                    )?);
                }
                if corners.len() < 3 {
                    return Err(obj_error(line_count, "face needs at least three corners"));
                }
                current.faces.push(ObjFace { corners });
                face_count = face_count.saturating_add(1);
                if face_count > MAX_FACES {
                    return Err(EzeeError::InvalidArgument(
                        "OBJ exceeds the 2 million face import budget".into(),
                    ));
                }
            }
            "o" | "g" => {
                let name = fields.collect::<Vec<_>>().join(" ");
                let material = current.material.clone();
                if !current.faces.is_empty() {
                    parts.push(current);
                }
                current = Part {
                    name: if name.is_empty() {
                        format!("Object {}", parts.len() + 1)
                    } else {
                        name
                    },
                    material,
                    faces: Vec::new(),
                };
            }
            "usemtl" => {
                let material = fields.collect::<Vec<_>>().join(" ");
                if material.is_empty() {
                    return Err(obj_error(line_count, "usemtl requires a material name"));
                }
                if !current.faces.is_empty() && current.material.as_deref() != Some(&material) {
                    let name = current.name.clone();
                    parts.push(current);
                    current = Part {
                        name,
                        material: Some(material),
                        faces: Vec::new(),
                    };
                } else {
                    current.material = Some(material);
                }
            }
            "mtllib" => {
                let mut count = 0;
                for library in fields {
                    count += 1;
                    mtllibs.insert(resolve_local_path(base, library, line_count)?);
                    if mtllibs.len() > 32 {
                        return Err(obj_error(
                            line_count,
                            "at most 32 material libraries are supported",
                        ));
                    }
                }
                if count == 0 {
                    return Err(obj_error(
                        line_count,
                        "mtllib requires a relative file path",
                    ));
                }
            }
            "s" | "vp" | "l" | "p" => {
                warn(
                    &mut warnings,
                    format!(
                        "OBJ {keyword} records are ignored; smoothing requires explicit vn normals"
                    ),
                );
            }
            _ => {
                return Err(obj_error(
                    line_count,
                    format!("unsupported record {keyword:?}"),
                ));
            }
        }
        if parts.len() >= MAX_PARTS {
            return Err(obj_error(
                line_count,
                "at most 4096 mesh parts are supported",
            ));
        }
    }
    if !current.faces.is_empty() {
        parts.push(current);
    }
    if parts.is_empty() {
        return Err(EzeeError::InvalidArgument(
            "OBJ document contains no faces".into(),
        ));
    }

    let conversion = convert_referenced_geometry(&parts, &mut positions, &mut normals, options)?;

    let mut materials = BTreeMap::<String, Material>::new();
    if !mtllibs.is_empty() {
        warn(&mut warnings, "MTL colors are interpreted as scene-linear RGB; unsupported texture and shading properties use documented fallbacks".into());
    }
    for library in mtllibs {
        parse_mtl(&library, &mut materials, &mut warnings)?;
    }
    let material_names = parts
        .iter()
        .filter_map(|part| part.material.as_deref())
        .collect::<BTreeSet<_>>();
    for name in material_names {
        if !materials.contains_key(name) {
            warn(
                &mut warnings,
                format!(
                    "OBJ material {name:?} has no supported MTL definition; default gray was used"
                ),
            );
            materials.insert(
                name.to_owned(),
                Material {
                    name: name.to_owned(),
                    ..Material::default()
                },
            );
        }
    }

    let objects = parts
        .iter()
        .map(|part| build_object(part, &positions, &uvs, &normals))
        .collect::<Result<Vec<_>>>()?;
    let object_count = objects.len();
    let material_count = materials.len();
    Ok((
        ImportedGltf {
            objects,
            materials: materials.into_values().collect(),
            managed_images: BTreeMap::new(),
            render_camera: None,
            lights: Vec::new(),
            frame_rate: None,
            current_frame: None,
        },
        ObjImportReport {
            path: path.to_string_lossy().into_owned(),
            object_ids: Vec::new(),
            object_count,
            mesh_count: object_count,
            material_count,
            warnings,
            conversion,
        },
    ))
}

fn convert_referenced_geometry(
    parts: &[Part],
    positions: &mut [[f32; 3]],
    normals: &mut [[f32; 3]],
    options: &ObjImportOptions,
) -> Result<ObjImportConversion> {
    let mut referenced = vec![false; positions.len()];
    for face in parts.iter().flat_map(|part| &part.faces) {
        for corner in &face.corners {
            referenced[corner.position] = true;
        }
    }
    let mut before = None;
    let mut after = None;
    let mut source_by_converted = BTreeMap::<[u32; 3], [f32; 3]>::new();
    for (index, position) in positions.iter_mut().enumerate() {
        if !referenced[index] {
            continue;
        }
        let source = *position;
        ObjImportBounds::include(&mut before, source);
        if !options.is_identity() {
            let rotated = options.rotate(source);
            let converted =
                rotated.map(|value| (f64::from(value) * f64::from(options.meters_per_unit)) as f32);
            if converted.iter().any(|value| !value.is_finite()) {
                return Err(EzeeError::InvalidArgument(format!(
                    "OBJ unit conversion overflows position {} at f32 precision",
                    index + 1
                )));
            }
            if rotated
                .iter()
                .zip(converted)
                .any(|(source, converted)| *source != 0.0 && converted == 0.0)
            {
                return Err(EzeeError::InvalidArgument(format!(
                    "OBJ unit conversion underflows position {} at f32 precision",
                    index + 1
                )));
            }
            // Existing coincident source positions remain legal; only newly
            // merged distinct positions constitute conversion precision loss.
            let key = converted.map(|value| if value == 0.0 { 0 } else { value.to_bits() });
            if let Some(previous) = source_by_converted.insert(key, source) {
                if previous != source {
                    return Err(EzeeError::InvalidArgument(
                        "OBJ unit conversion collapses distinct source positions at f32 precision"
                            .into(),
                    ));
                }
            }
            *position = converted;
        }
        ObjImportBounds::include(&mut after, *position);
    }
    // Defaults bypass rewriting entirely, including the sign bits of zero in
    // authored normalized corner normals. Positive uniform scale does not
    // change their direction; the exact basis rotation is sufficient.
    if options.up_axis != ObjUpAxis::Z {
        for normal in normals {
            *normal = options.rotate(*normal);
        }
    }
    Ok(ObjImportConversion {
        meters_per_unit: options.meters_per_unit,
        up_axis: options.up_axis,
        basis: options.basis(),
        applied: !options.is_identity(),
        bounds_before: before.expect("OBJ faces reference positions"),
        bounds_after: after.expect("OBJ faces reference positions"),
    })
}

fn build_object(
    part: &Part,
    positions: &[[f32; 3]],
    uvs: &[[f32; 2]],
    normals: &[[f32; 3]],
) -> Result<ImportedObject> {
    let mut position_ids = BTreeMap::<usize, ComponentId>::new();
    for face in &part.faces {
        for corner in &face.corners {
            let next = position_ids.len() as u64 + 1;
            position_ids
                .entry(corner.position)
                .or_insert(ComponentId(next));
        }
    }
    let vertices = position_ids
        .iter()
        .map(|(source, id)| Vertex {
            id: *id,
            position: positions[*source],
        })
        .collect::<Vec<_>>();
    let vertex_count = vertices.len() as u64;
    let mut faces = Vec::with_capacity(part.faces.len());
    let mut uv0 = BTreeMap::new();
    let mut corner_normals = BTreeMap::new();
    for (face_index, source_face) in part.faces.iter().enumerate() {
        let face_id = ComponentId(vertex_count + face_index as u64 + 1);
        let mut face_vertices = Vec::with_capacity(source_face.corners.len());
        let mut face_uvs = Vec::with_capacity(source_face.corners.len());
        let mut face_normals = Vec::with_capacity(source_face.corners.len());
        let has_uv = source_face.corners.iter().any(|corner| corner.uv.is_some());
        let has_normal = source_face
            .corners
            .iter()
            .any(|corner| corner.normal.is_some());
        if has_uv && source_face.corners.iter().any(|corner| corner.uv.is_none()) {
            return Err(EzeeError::InvalidMesh(format!(
                "OBJ object {:?} has a face with incomplete UV corners",
                part.name
            )));
        }
        if has_normal
            && source_face
                .corners
                .iter()
                .any(|corner| corner.normal.is_none())
        {
            return Err(EzeeError::InvalidMesh(format!(
                "OBJ object {:?} has a face with incomplete normal corners",
                part.name
            )));
        }
        for corner in &source_face.corners {
            face_vertices.push(position_ids[&corner.position]);
            if let Some(uv) = corner.uv {
                face_uvs.push(uvs[uv]);
            }
            if let Some(normal) = corner.normal {
                face_normals.push(normals[normal]);
            }
        }
        faces.push(crate::Face {
            id: face_id,
            vertices: face_vertices,
            material_slot: None,
        });
        if has_uv {
            uv0.insert(face_id, face_uvs);
        }
        if has_normal {
            corner_normals.insert(face_id, face_normals);
        }
    }
    let mesh = Mesh {
        name: part.name.clone(),
        vertices,
        faces,
        uv0,
        uv0_seams: std::collections::BTreeSet::new(),
        uv_sets: BTreeMap::new(),
        corner_normals,
        next_component_id: vertex_count + part.faces.len() as u64 + 1,
    };
    mesh.validate()?;
    Ok(ImportedObject {
        name: part.name.clone(),
        mesh,
        transform: Transform::default(),
        material: part.material.clone(),
        material_slots: part.material.clone().into_iter().collect(),
        transform_keyframes: Vec::new(),
        shape_keys: Vec::new(),
    })
}

fn parse_corner(
    token: &str,
    positions: usize,
    uvs: usize,
    normals: usize,
    line: usize,
) -> Result<Corner> {
    if token.ends_with('/') || token.contains("///") {
        return Err(obj_error(
            line,
            "face corner must use v, v/vt, v//vn, or v/vt/vn syntax",
        ));
    }
    let mut fields = token.split('/');
    let position = parse_index(fields.next(), positions, line, "position")?;
    let uv = match fields.next() {
        Some(value) if !value.is_empty() => Some(parse_index(Some(value), uvs, line, "UV")?),
        Some(_) => None,
        None => None,
    };
    let normal = match fields.next() {
        Some(value) if !value.is_empty() => {
            Some(parse_index(Some(value), normals, line, "normal")?)
        }
        Some(_) => None,
        None => None,
    };
    if fields.next().is_some() {
        return Err(obj_error(
            line,
            "face corner has too many slash-separated fields",
        ));
    }
    Ok(Corner {
        position,
        uv,
        normal,
    })
}

fn parse_index(value: Option<&str>, length: usize, line: usize, label: &str) -> Result<usize> {
    let value =
        value.ok_or_else(|| obj_error(line, format!("face corner needs a {label} index")))?;
    let index = value
        .parse::<isize>()
        .map_err(|_| obj_error(line, format!("{label} index must be an integer")))?;
    if index == 0 {
        return Err(obj_error(line, format!("{label} index cannot be zero")));
    }
    let resolved = if index < 0 {
        length as isize + index
    } else {
        index - 1
    };
    if !(0..length as isize).contains(&resolved) {
        return Err(obj_error(
            line,
            format!("{label} index is outside the defined data"),
        ));
    }
    Ok(resolved as usize)
}

fn parse_values<'a>(
    fields: impl Iterator<Item = &'a str>,
    min: usize,
    max: usize,
    label: &str,
) -> Result<Vec<f32>> {
    let values = fields
        .map(|value| {
            value.parse::<f32>().map_err(|_| {
                EzeeError::InvalidArgument(format!("OBJ {label} contains a non-number"))
            })
        })
        .collect::<Result<Vec<_>>>()?;
    if values.len() < min || values.len() > max || values.iter().any(|value| !value.is_finite()) {
        return Err(EzeeError::InvalidArgument(format!(
            "OBJ {label} needs {min}..={max} finite values"
        )));
    }
    Ok(values)
}

fn parse_mtl(
    path: &Path,
    materials: &mut BTreeMap<String, Material>,
    warnings: &mut Vec<String>,
) -> Result<()> {
    let metadata = fs::metadata(path).map_err(|error| {
        EzeeError::InvalidArgument(format!("MTL {} could not be read: {error}", path.display()))
    })?;
    if metadata.len() > 8 * 1024 * 1024 {
        return Err(EzeeError::InvalidArgument(
            "MTL file exceeds the 8 MiB import budget".into(),
        ));
    }
    let text = String::from_utf8(fs::read(path)?)
        .map_err(|_| EzeeError::InvalidArgument("MTL must be UTF-8 text".into()))?;
    let mut current: Option<Material> = None;
    for raw in text.lines() {
        let raw = raw.trim_start_matches('\u{feff}');
        let line = raw.split_once('#').map_or(raw, |(line, _)| line).trim();
        let mut fields = line.split_whitespace();
        match fields.next().unwrap_or_default() {
            "newmtl" => {
                if let Some(material) = current.take() {
                    store_material(materials, material)?;
                }
                let name = fields.collect::<Vec<_>>().join(" ");
                if name.is_empty() {
                    return Err(EzeeError::InvalidArgument(
                        "MTL newmtl requires a name".into(),
                    ));
                }
                current = Some(Material {
                    name,
                    ..Material::default()
                });
            }
            "Kd" => {
                if let Some(material) = current.as_mut() {
                    let values = parse_values(fields, 3, 3, "MTL Kd")?;
                    material.base_color = [values[0], values[1], values[2], material.base_color[3]];
                }
            }
            "d" => {
                if let Some(material) = current.as_mut() {
                    let values = parse_values(fields, 1, 1, "MTL d")?;
                    material.base_color[3] = values[0].clamp(0.0, 1.0);
                    warn(
                        warnings,
                        "MTL opacity is stored but the current renderer is opaque".into(),
                    );
                }
            }
            "Tr" => {
                if let Some(material) = current.as_mut() {
                    let values = parse_values(fields, 1, 1, "MTL Tr")?;
                    material.base_color[3] = (1.0 - values[0]).clamp(0.0, 1.0);
                    warn(
                        warnings,
                        "MTL opacity is stored but the current renderer is opaque".into(),
                    );
                }
            }
            "Ns" => {
                if let Some(material) = current.as_mut() {
                    let values = parse_values(fields, 1, 1, "MTL Ns")?;
                    material.roughness = (2.0 / (values[0].max(0.0) + 2.0)).sqrt().clamp(0.05, 1.0);
                    warn(warnings, "MTL Ns is approximated as PBR roughness; colors are interpreted as scene-linear RGB".into());
                }
            }
            "map_Kd" | "map_Ka" | "map_Ks" | "map_Bump" | "bump" => {
                warn(
                    warnings,
                    format!("MTL {} texture records were ignored", path.display()),
                );
            }
            "" => {}
            keyword => warn(warnings, format!("MTL property {keyword:?} was ignored")),
        }
    }
    if let Some(material) = current {
        store_material(materials, material)?;
    }
    Ok(())
}

fn store_material(materials: &mut BTreeMap<String, Material>, material: Material) -> Result<()> {
    if materials.contains_key(&material.name) {
        return Err(EzeeError::InvalidArgument(format!(
            "duplicate MTL material {:?}",
            material.name
        )));
    }
    if materials.len() >= 4096 {
        return Err(EzeeError::InvalidArgument(
            "at most 4096 MTL materials are supported".into(),
        ));
    }
    materials.insert(material.name.clone(), material);
    Ok(())
}

fn resolve_local_path(base: &Path, value: &str, line: usize) -> Result<PathBuf> {
    if value.is_empty()
        || value.contains(['\\', ':', '?', '#'])
        || value.chars().any(char::is_control)
    {
        return Err(obj_error(line, "MTL path must be a relative local path"));
    }
    let relative = Path::new(value);
    if relative.components().any(|component| {
        matches!(
            component,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        )
    }) {
        return Err(obj_error(line, "MTL path cannot escape the OBJ directory"));
    }
    let canonical_base = base.canonicalize()?;
    let path = canonical_base.join(relative).canonicalize()?;
    if !path.starts_with(&canonical_base) {
        return Err(obj_error(line, "MTL path cannot escape the OBJ directory"));
    }
    Ok(path)
}

fn obj_error(line: usize, message: impl Into<String>) -> EzeeError {
    EzeeError::InvalidArgument(format!("OBJ line {line}: {}", message.into()))
}

fn warn(warnings: &mut Vec<String>, message: String) {
    if warnings.len() < MAX_WARNINGS && !warnings.contains(&message) {
        warnings.push(message);
    } else if warnings.len() == MAX_WARNINGS {
        warnings.push("Additional import warnings were omitted (limit 100)".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ObjectId;

    #[test]
    fn imports_groups_uv_normals_negative_indices_and_mtl() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("model.mtl"),
            "newmtl Paint\nKd 0.2 0.4 0.8\nNs 98\n",
        )
        .unwrap();
        fs::write(
            dir.path().join("model.obj"),
            concat!(
                "mtllib model.mtl\n",
                "o Panel\n",
                "v -1 -1 0\nv 1 -1 0\nv 1 1 0\nv -1 1 0\n",
                "vt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n",
                "vn 0 0 1\nusemtl Paint\nf -4/1/1 -3/2/1 -2/3/1 -1/4/1\n",
            ),
        )
        .unwrap();
        let mut scene = Scene::default();
        let report = scene.import_obj(dir.path().join("model.obj")).unwrap();
        assert_eq!(report.object_ids, vec![ObjectId(1)]);
        assert_eq!(report.material_count, 1);
        let object = scene.object(ObjectId(1)).unwrap();
        assert_eq!(object.mesh.faces.len(), 1);
        assert_eq!(object.mesh.uv0.len(), 1);
        assert_eq!(object.mesh.corner_normals.len(), 1);
        assert_eq!(object.material.as_deref(), Some("Paint"));
        scene.validate().unwrap();
    }

    #[test]
    fn obj_import_is_one_undoable_transaction() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("triangle.obj");
        fs::write(&path, "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
        let mut scene = Scene::default();
        scene.import_obj(&path).unwrap();
        assert_eq!(scene.revision, 1);
        scene.undo().unwrap();
        assert!(scene.objects().is_empty());
        scene.redo().unwrap();
        assert_eq!(scene.objects().len(), 1);
        assert_eq!(scene.object(ObjectId(1)).unwrap().mesh.faces.len(), 1);
    }

    #[test]
    fn keeps_shared_positions_and_independent_uv_corners() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seam.obj");
        fs::write(
            &path,
            concat!(
                "v 0 0 0\nv 1 0 0\nv 2 0 0\nv 0 1 0\nv 1 1 0\nv 2 1 0\n",
                "vt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n",
                "f 1/1 2/2 5/3 4/4\nf 2/1 3/2 6/3 5/4\n",
            ),
        )
        .unwrap();
        let (scene, _) = Scene::from_obj(path).unwrap();
        let mesh = &scene.object(ObjectId(1)).unwrap().mesh;
        assert_eq!(mesh.vertices.len(), 6);
        assert_eq!(mesh.validate().unwrap().boundary_edges, 6);
        let first = &mesh.faces[0];
        let second = &mesh.faces[1];
        assert_eq!(first.vertices[1], second.vertices[0]);
        assert_eq!(mesh.uv0[&first.id][1], [1.0, 0.0]);
        assert_eq!(mesh.uv0[&second.id][0], [0.0, 0.0]);
    }

    #[test]
    fn group_and_object_changes_keep_the_active_material() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("groups.obj");
        fs::write(
            &path,
            "v 0 0 0\nv 1 0 0\nv 0 1 0\nusemtl Paint\no A\nf 1 2 3\ng B\nf 1 2 3\n",
        )
        .unwrap();
        let (scene, report) = Scene::from_obj(path).unwrap();
        assert_eq!(report.object_count, 2);
        assert_eq!(
            scene.object(ObjectId(1)).unwrap().material.as_deref(),
            Some("Paint")
        );
        assert_eq!(
            scene.object(ObjectId(2)).unwrap().material.as_deref(),
            Some("Paint")
        );
        assert!(report
            .warnings
            .iter()
            .any(|warning| warning.contains("default gray")));
    }

    #[test]
    fn rejects_malformed_geometry_without_any_scene_or_history_change() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad.obj");
        let mut scene = Scene::default();
        scene
            .execute(crate::Command::CreateCube {
                name: "Preserved".into(),
                size: 2.0,
            })
            .unwrap();
        let summary = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        for text in [
            "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 0 2 3\n",
            "v 0 0 0\nv 1 0 0\nv 0 1 0\nf -4 2 3\n",
            "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1/ 2 3\n",
            "v NaN 0 0\n",
            "v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nf 1/1 2 3\n",
            "v 0 0 0\nv 1 0 0\nv 1 1 0.5\nv 0 1 0\nf 1 2 3 4\n",
            "v 0 0 0\nv 2 0 0\nv 1 0.5 0\nv 2 1 0\nv 0 1 0\nf 1 2 3 4 5\n",
            "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\ncurv 0 1 1 2\n",
            "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\nmtllib ../outside.mtl\n",
        ] {
            fs::write(&path, text).unwrap();
            assert!(scene.import_obj(&path).is_err(), "accepted {text}");
            assert_eq!(scene.summary().unwrap(), summary);
            assert_eq!(
                serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
                journal
            );
        }
    }

    #[test]
    fn imports_replay_without_obj_or_mtl_files_and_keep_animation_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("model.obj");
        let mtl = dir.path().join("model.mtl");
        fs::write(&mtl, "newmtl Paint\nKd 0.2 0.4 0.8\n").unwrap();
        fs::write(
            &path,
            "mtllib model.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0 1\nvn 0 0 1\nusemtl Paint\nf 1/1/1 2/2/1 3/3/1\n",
        )
        .unwrap();
        let mut scene = Scene::default();
        scene
            .execute(crate::Command::SetAnimationSettings {
                settings: crate::AnimationSettings {
                    frame_start: 10.0,
                    frame_end: 60.0,
                    frame_rate: 30.0,
                },
            })
            .unwrap();
        scene
            .execute(crate::Command::SetFrame { frame: 30.0 })
            .unwrap();
        scene
            .execute(crate::Command::CreateMaterial {
                material: Material {
                    name: "Paint".into(),
                    ..Material::default()
                },
            })
            .unwrap();
        let settings = scene.animation_settings.clone();
        let report = scene.import_obj(&path).unwrap();
        assert_eq!(scene.animation_settings, settings);
        assert_eq!(scene.current_frame, 30.0);
        assert_eq!(
            scene
                .object(report.object_ids[0])
                .unwrap()
                .material
                .as_deref(),
            Some("Paint (2)")
        );
        let journal: crate::CommandLogFile = serde_json::from_str(
            &serde_json::to_string(&scene.command_log_file().unwrap()).unwrap(),
        )
        .unwrap();
        fs::remove_file(path).unwrap();
        fs::remove_file(mtl).unwrap();
        assert_eq!(
            journal.replay().unwrap().digest().unwrap(),
            scene.digest().unwrap()
        );
        let saved = dir.path().join("model.ezee");
        scene.save(&saved).unwrap();
        assert_eq!(
            Scene::open(saved).unwrap().digest().unwrap(),
            scene.digest().unwrap()
        );
    }
}
